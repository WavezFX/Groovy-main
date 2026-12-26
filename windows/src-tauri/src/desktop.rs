// Groovy on the desktop: his own small window, wherever the user dropped him.
// Window side of DesktopMochi.swift, plus the geometry half of
// DesktopMochiLogic.swift (`logic` below, with its tests).
//
// The island page runs his life cycle (src/island/desktop.ts): fly out, back to
// the island for an alert, home. This file owns the window — where it is, which
// part of it takes the mouse, the flights, the drag, and the saved spot.
//
// How the window is placed depends on the system (platform::DesktopMode):
//   * Windows: anywhere, in physical desktop pixels. A cursor poll — running
//     only while he is awake on the desktop — makes the window click-through
//     except over his body, feeds his eyes, and carries him during a drag.
//   * Linux X11: the same coordinates; the input region is his body, and the
//     page drives the drag.
//   * Linux layer-shell: a layer surface on the island's display, placed with
//     margins in logical pixels.
//   * GNOME on Wayland: off, nothing is created.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::island::{self, PollGate};
use crate::platform::{self, DesktopMode, MouseShape};
use crate::settings::{self, DesktopSpot};

pub const LABEL: &str = "mochi";

/// Side of the square window, logical pixels (DesktopMochiLogic.panelSize).
pub const SIZE: f64 = 120.0;
/// Kept between him and the edges of the work area (DesktopMochiLogic.clampMargin).
const MARGIN: f64 = 24.0;
/// To and from the island: Groovy's flight, a pull back then a glide (0.52 s).
const FLIGHT_MS: u64 = 520;
/// Settling into his spot after a drop, on a soft spring (0.32 s).
const SNAP_MS: u64 = 320;
const TICK_MS: u64 = 16;

/// Windows never hides his window: it parks it off-screen. tao shows a hidden
/// window again with SW_SHOW, which may take the keyboard focus from whatever
/// the user is typing in each time he flies out; a window created visible
/// (shown without activation) and only ever moved never is. Same as the
/// island, which is never re-shown either.
const PARK: bool = cfg!(windows);
const PARKED: (f64, f64) = (-32000.0, -32000.0);

// ── Pure geometry ─────────────────────────────────────────────────────────────

pub mod logic {
    /// A rectangle, y down, in whatever space the caller works in.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Rect {
        pub x: f64,
        pub y: f64,
        pub w: f64,
        pub h: f64,
    }

    impl Rect {
        pub fn contains(&self, p: (f64, f64)) -> bool {
            p.0 >= self.x && p.0 < self.x + self.w && p.1 >= self.y && p.1 < self.y + self.h
        }

        pub fn center(&self) -> (f64, f64) {
            (self.x + self.w / 2.0, self.y + self.h / 2.0)
        }
    }

    /// A connected display: its whole area, the part windows may use (no
    /// taskbar), and how many of the space's units make one logical pixel.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Display {
        pub frame: Rect,
        pub work: Rect,
        pub scale: f64,
    }

    /// Radius of the clickable body, as a fraction of the window side.
    pub const BODY_RADIUS_FRACTION: f64 = 0.24;

    /// Island panel, logical pixels: dropping Groovy on it brings him home.
    pub const HOME_ZONE_W: f64 = crate::island::PANEL_W;
    pub const HOME_ZONE_H: f64 = crate::island::PANEL_H;

    /// Hit test of the round body inside the square window (window-local).
    pub fn is_over_body(local: (f64, f64), size: f64) -> bool {
        let c = size / 2.0;
        let r = size * BODY_RADIUS_FRACTION;
        let (dx, dy) = (local.0 - c, local.1 - c);
        dx * dx + dy * dy <= r * r
    }

    /// Keeps a window of side `size` inside `work`, `margin` from each edge.
    pub fn clamp_origin(origin: (f64, f64), size: f64, work: Rect, margin: f64) -> (f64, f64) {
        (
            origin.0.max(work.x + margin).min(work.x + work.w - size - margin),
            origin.1.max(work.y + margin).min(work.y + work.h - size - margin),
        )
    }

    /// The display whose frame holds `p`, or else the one whose centre is closest.
    pub fn display_near(p: (f64, f64), displays: &[Display]) -> Option<Display> {
        displays.iter().copied().find(|d| d.frame.contains(p)).or_else(|| {
            displays.iter().copied().min_by(|a, b| {
                let da = dist2(p, a.work.center());
                let db = dist2(p, b.work.center());
                da.total_cmp(&db)
            })
        })
    }

    /// Round 4C item 5: where he sits to point at `target` (desktop pixels), and
    /// which way his wisp points (a unit vector from his centre to it). He sits
    /// just below and to the right, so he never covers what he points at; where
    /// there is no room he moves to the other side, inside the work area.
    pub fn point_spot(target: (f64, f64), size: f64, work: Rect, margin: f64) -> ((f64, f64), (f64, f64)) {
        let gap = size * 0.3;
        let mut o = (target.0 + gap, target.1 + gap);
        if o.0 + size > work.x + work.w - margin {
            o.0 = target.0 - gap - size;
        }
        if o.1 + size > work.y + work.h - margin {
            o.1 = target.1 - gap - size;
        }
        let o = clamp_origin(o, size, work, margin);
        let (dx, dy) = (target.0 - (o.0 + size / 2.0), target.1 - (o.1 + size / 2.0));
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        (o, (dx / len, dy / len))
    }

    fn dist2(a: (f64, f64), b: (f64, f64)) -> f64 {
        (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)
    }

    /// Where a window dropped with its top-left at `origin` settles: inside the
    /// work area of the display under its centre (or the nearest one).
    pub fn settle(origin: (f64, f64), displays: &[Display], size: f64, margin: f64) -> (f64, f64) {
        let Some(first) = displays.first() else { return origin };
        let half = size * first.scale / 2.0;
        let Some(d) = display_near((origin.0 + half, origin.1 + half), displays) else {
            return origin;
        };
        clamp_origin(origin, size * d.scale, d.work, margin * d.scale)
    }

    /// A spot saved at an earlier launch, checked against the displays
    /// connected now: `None` when none of them holds its centre any more (the
    /// monitor was unplugged) — he then stays in the island. A spot that is
    /// still on a display is pulled back inside its work area.
    pub fn restore_spot(
        spot: (f64, f64),
        displays: &[Display],
        size: f64,
        margin: f64,
    ) -> Option<(f64, f64)> {
        displays.iter().find_map(|d| {
            let s = size * d.scale;
            let center = (spot.0 + s / 2.0, spot.1 + s / 2.0);
            d.frame
                .contains(center)
                .then(|| clamp_origin(spot, s, d.work, margin * d.scale))
        })
    }

    /// First visit: the bottom-right corner of the work area, like the Mac.
    pub fn default_spot(d: &Display, size: f64, margin: f64) -> (f64, f64) {
        let s = size * d.scale;
        let m = margin * d.scale;
        (d.work.x + d.work.w - s - m, d.work.y + d.work.h - s - m)
    }

    /// The island's panel: centred on the island, from the top of its display.
    pub fn home_zone(island_center_x: f64, island_top: f64, scale: f64) -> Rect {
        Rect {
            x: island_center_x - HOME_ZONE_W * scale / 2.0,
            y: island_top,
            w: HOME_ZONE_W * scale,
            h: HOME_ZONE_H * scale,
        }
    }

    /// Top-left corner of the window when Groovy sits in the island: centred
    /// under the top edge, where the flights start and end.
    pub fn island_spot(island_center_x: f64, island_top: f64, size: f64, scale: f64) -> (f64, f64) {
        (island_center_x - size * scale / 2.0, island_top)
    }

    /// Groovy's flight (round 4E item 1): a small pull back first (anticipation),
    /// then a sine glide that eases into the destination. Exactly 0 at 0, 1 at 1.
    pub fn ease_in_out(t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        let pi = std::f64::consts::PI;
        0.5 - 0.5 * (pi * t).cos() - 0.08 * (pi * t).sin() * (1.0 - t) * (1.0 - t)
    }

    /// Landing: a soft spring settle (damping 0.55), normalised to end exactly on 1,
    /// so he overshoots his spot once and sinks back into it.
    pub fn ease_out_back(t: f64) -> f64 {
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        let zeta: f64 = 0.55;
        let w = 2.0 * std::f64::consts::PI * 1.1;
        let wd = w * (1.0 - zeta * zeta).sqrt();
        let raw = |t: f64| 1.0 - (-zeta * w * t).exp() * ((wd * t).cos() + (zeta * w / wd) * (wd * t).sin());
        raw(t) / raw(1.0)
    }

    pub fn lerp(a: (f64, f64), b: (f64, f64), t: f64) -> (f64, f64) {
        (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
    }
}

use logic::{Display, Rect};

// ── State ─────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// Dragged out of the island.
    Island,
    /// Picked up where he sat on the desktop.
    Desktop,
}

#[derive(Clone, Copy)]
struct Carry {
    /// Cursor minus the window's top-left at pick-up, physical (Poll mode).
    grab: (f64, f64),
    from: Source,
}

#[derive(Default)]
struct Inner {
    /// The window is on screen.
    shown: bool,
    /// Sitting on the desktop, taking pokes (not flying, not carried).
    landed: bool,
    asleep: bool,
    carry: Option<Carry>,
    /// Layer mode: the surface covers the display while it is dragged.
    overlay: bool,
    /// Top-left corner, in the mode's space.
    pos: (f64, f64),
    /// Layer mode: logical size of the display he lives on.
    display: Option<(f64, f64)>,
    /// Poll mode: the click-through state last applied.
    ignoring: Option<bool>,
}

pub struct Desktop {
    pub mode: DesktopMode,
    gate: PollGate,
    inner: Mutex<Inner>,
    /// Bumped by every flight: an older one still running stops moving him.
    flight: AtomicU64,
}

impl Desktop {
    fn new(mode: DesktopMode) -> Self {
        Self { mode, gate: PollGate::new(), inner: Mutex::new(Inner::default()), flight: AtomicU64::new(0) }
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Dropped {
    from: Source,
    home: bool,
}

#[derive(Serialize, Clone)]
struct Cursor {
    x: f64,
    y: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopInfo {
    /// "poll" | "window" | "layer" | "off".
    mode: &'static str,
    /// He was on the desktop when the app last quit.
    on_desktop: bool,
    /// His window is on screen now: a page made after the `desktop-visible`
    /// event (his window is made on first use) learns it here.
    shown: bool,
    /// Pointing at a mark (round 4C item 5): the unit vector, or None.
    point: Option<(f64, f64)>,
}

/// Whether he is out on the desktop (his window shown).
pub fn shown(app: &AppHandle) -> bool {
    app.try_state::<Arc<Desktop>>().is_some_and(|d| d.inner.lock().unwrap().shown)
}

pub fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

/// Whether he is drawn natively (Rust UI stage 6): with the native island on,
/// his window is native_island/buddy's, drawn with Direct2D, no WebView2.
pub fn native() -> bool {
    #[cfg(windows)]
    {
        crate::native_island::active()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// His window, whichever draws him.
#[derive(Clone)]
enum Surface {
    Web(WebviewWindow),
    #[cfg(windows)]
    Native,
}

fn surface(app: &AppHandle) -> Option<Surface> {
    #[cfg(windows)]
    if native() {
        return crate::native_island::buddy::win::exists().then_some(Surface::Native);
    }
    window(app).map(Surface::Web)
}

impl Surface {
    fn set_position(&self, x: i32, y: i32) {
        match self {
            Surface::Web(w) => {
                let _ = w.set_position(PhysicalPosition::new(x, y));
            }
            #[cfg(windows)]
            Surface::Native => crate::native_island::buddy::win::set_position(x, y),
        }
    }

    fn outer_position(&self) -> Option<(i32, i32)> {
        match self {
            Surface::Web(w) => w.outer_position().ok().map(|p| (p.x, p.y)),
            #[cfg(windows)]
            Surface::Native => crate::native_island::buddy::win::position(),
        }
    }

    fn scale(&self) -> f64 {
        match self {
            Surface::Web(w) => w.scale_factor().unwrap_or(1.0),
            #[cfg(windows)]
            Surface::Native => crate::native_island::buddy::win::scale(),
        }
    }

    fn ignore_cursor(&self, flag: bool) {
        match self {
            Surface::Web(w) => {
                let _ = w.set_ignore_cursor_events(flag);
            }
            #[cfg(windows)]
            Surface::Native => crate::native_island::buddy::win::set_click_through(flag),
        }
    }

    fn destroy(&self, app: &AppHandle) {
        match self {
            Surface::Web(w) => {
                let _ = w.destroy();
            }
            #[cfg(windows)]
            Surface::Native => crate::native_island::buddy::glue::destroy(app),
        }
        let _ = app;
    }
}

/// An event for his page, or for the native window (on the main thread).
fn to_page<S: Serialize + Clone>(app: &AppHandle, event: &'static str, payload: S) {
    #[cfg(windows)]
    if native() {
        crate::native_island::buddy::glue::event(app, event, serde_json::to_value(payload).unwrap_or_default());
        return;
    }
    let _ = app.emit_to(LABEL, event, payload);
}

fn body_disc() -> MouseShape {
    MouseShape::Disc { cx: SIZE / 2.0, cy: SIZE / 2.0, r: SIZE * logic::BODY_RADIUS_FRACTION }
}

// ── Setup ─────────────────────────────────────────────────────────────────────

/// His window is made only when he goes out on the desktop, and destroyed when
/// he is brought home (round 3 §9: a webview less while he lives in the island).
pub fn setup(app: &AppHandle) {
    let mode = platform::desktop_mode();
    crate::log::line(format!("desktop Groovy: {}", mode.as_str()));
    let desktop = Arc::new(Desktop::new(mode));
    app.manage(desktop.clone());
    // Nothing takes the mouse until he is out.
    refresh(app, &desktop);
    if mode == DesktopMode::Poll {
        spawn_poll(app.clone(), desktop);
    }
}

fn page_url(app: &AppHandle) -> WebviewUrl {
    #[cfg(dev)]
    if let Some(mut base) = app.config().build.dev_url.clone() {
        base.set_path("/mochi.html");
        return WebviewUrl::External(base);
    }
    let _ = app;
    WebviewUrl::App("mochi.html".into())
}

/// His window, made now if he has none (from a command's thread, never the
/// event loop's: see lib.rs create_hub_window). False when it can't be made.
fn ensure_window(app: &AppHandle, d: &Desktop) -> bool {
    #[cfg(windows)]
    if native() {
        if crate::native_island::buddy::win::exists() {
            return true;
        }
        if crate::native_island::buddy::glue::create(app) {
            *d.inner.lock().unwrap() = Inner::default();
            return true;
        }
        return false;
    }
    if window(app).is_some() {
        return true;
    }
    crate::resources::ceiling::one_panel(app, LABEL);
    match create_window(app, d.mode) {
        Some(win) if platform::prepare_desktop_window(&win, d.mode) => {
            crate::log::line("desktop Groovy: window made");
            crate::resources::webview::trim(&win);
            *d.inner.lock().unwrap() = Inner::default();
            true
        }
        Some(win) => {
            let _ = win.destroy();
            false
        }
        None => false,
    }
}

fn create_window(app: &AppHandle, _mode: DesktopMode) -> Option<WebviewWindow> {
    crate::log::line("webview: desktop built (Groovy on the desktop)");
    let mut builder = WebviewWindowBuilder::new(app, LABEL, page_url(app))
        .additional_browser_args(&crate::browser_args())
        .title("Groovy")
        .inner_size(SIZE, SIZE)
        // GTK won't size a non-resizable window below its natural size (see
        // island::apply_geometry). Windows would grow resize borders instead.
        .resizable(cfg!(target_os = "linux"))
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible_on_all_workspaces(true)
        .focused(false)
        .maximizable(false)
        .minimizable(false)
        .closable(false)
        .disable_drag_drop_handler()
        .focusable(false)
        .visible(PARK);
    if PARK {
        builder = builder.position(PARKED.0, PARKED.1);
    }
    let built = builder.build();
    match built {
        Ok(win) => {
            // No accent-coloured border from Windows 11 round him (pill move).
            crate::platform::no_frame_border(&win);
            Some(win)
        }
        Err(err) => {
            crate::log::line(format!("desktop Groovy window failed: {err}"));
            None
        }
    }
}

// ── Coordinates ───────────────────────────────────────────────────────────────

/// Connected displays in the mode's space.
fn displays(app: &AppHandle, d: &Desktop) -> Vec<Display> {
    if d.mode == DesktopMode::Layer {
        let (w, h) = d.inner.lock().unwrap().display.unwrap_or((1920.0, 1080.0));
        let frame = Rect { x: 0.0, y: 0.0, w, h };
        return vec![Display { frame, work: frame, scale: 1.0 }];
    }
    let Ok(monitors) = app.available_monitors() else { return Vec::new() };
    monitors
        .iter()
        .map(|m| {
            let (p, s, wa) = (m.position(), m.size(), m.work_area());
            Display {
                frame: Rect { x: p.x as f64, y: p.y as f64, w: s.width as f64, h: s.height as f64 },
                work: Rect {
                    x: wa.position.x as f64,
                    y: wa.position.y as f64,
                    w: wa.size.width as f64,
                    h: wa.size.height as f64,
                },
                scale: m.scale_factor(),
            }
        })
        .collect()
}

/// The island's top-centre point and the scale there, in the mode's space.
fn island_anchor(app: &AppHandle, d: &Desktop) -> Option<(f64, f64, f64)> {
    if d.mode == DesktopMode::Layer {
        let (w, _) = d.inner.lock().unwrap().display?;
        return Some((w / 2.0, 0.0, 1.0));
    }
    #[cfg(windows)]
    if native() && island::window(app).is_none() {
        // The native pill: the top of its centre.
        let (c, _, scale) = island::native_spot(app)?;
        return Some((c.0, c.1 - crate::native_island::draw::PILL_H as f64 / 2.0 * scale, scale));
    }
    let win = island::window(app)?;
    let pos = win.outer_position().ok()?;
    let size = win.outer_size().ok()?;
    let scale = win.scale_factor().unwrap_or(1.0);
    Some((pos.x as f64 + size.width as f64 / 2.0, pos.y as f64, scale))
}

/// The window side in the mode's space.
fn side(app: &AppHandle, d: &Desktop) -> f64 {
    if d.mode == DesktopMode::Layer {
        return SIZE;
    }
    SIZE * surface(app).map(|w| w.scale()).unwrap_or(1.0)
}

/// Asks the GTK main thread for the island's display (layer mode), and waits.
/// Never called from the main thread itself: every caller is a command that
/// runs on Tauri's async pool.
fn refresh_layer_display(app: &AppHandle, d: &Desktop) {
    if d.mode != DesktopMode::Layer {
        return;
    }
    let (Some(island), Some(mochi)) = (island::window(app), window(app)) else { return };
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = app.run_on_main_thread(move || {
        let _ = tx.send(platform::layer_display(&island, &mochi));
    });
    if let Ok(Some(size)) = rx.recv_timeout(Duration::from_secs(1)) {
        d.inner.lock().unwrap().display = Some(size);
    }
}

/// Island-window client coordinates (logical) → the mode's space.
fn from_island_client(app: &AppHandle, d: &Desktop, x: f64, y: f64) -> Option<(f64, f64)> {
    let island = island::window(app)?;
    match d.mode {
        DesktopMode::Layer => {
            // The island is anchored to the top edge and centred.
            let (dw, _) = d.inner.lock().unwrap().display?;
            let scale = island.scale_factor().unwrap_or(1.0);
            let iw = island.inner_size().ok()?.width as f64 / scale;
            Some(((dw - iw) / 2.0 + x, y))
        }
        DesktopMode::Window => {
            let pos = island.outer_position().ok()?;
            let scale = island.scale_factor().unwrap_or(1.0);
            Some((pos.x as f64 + x * scale, pos.y as f64 + y * scale))
        }
        _ => None,
    }
}

// ── Window operations ─────────────────────────────────────────────────────────

fn place(app: &AppHandle, d: &Desktop, pos: (f64, f64)) {
    d.inner.lock().unwrap().pos = pos;
    let Some(surf) = surface(app) else { return };
    match d.mode {
        DesktopMode::Poll | DesktopMode::Window => surf.set_position(pos.0.round() as i32, pos.1.round() as i32),
        DesktopMode::Layer => {
            let Some(win) = window(app) else { return };
            let _ = app.run_on_main_thread(move || platform::set_layer_margins(&win, pos.0, pos.1));
        }
        DesktopMode::Off => {}
    }
}

fn show(app: &AppHandle, d: &Desktop, at: (f64, f64)) {
    place(app, d, at);
    d.inner.lock().unwrap().shown = true;
    #[cfg(windows)]
    if native() {
        crate::native_island::buddy::win::show_window(true);
    }
    if let Some(win) = window(app).filter(|_| !native()) {
        // In a call he keeps the Low memory target while out (resources/webview.rs).
        crate::resources::webview::set_low(&win, crate::resources::webview::in_call());
        if !PARK {
            let _ = win.show();
        }
        let _ = win.set_always_on_top(true);
    }
    refresh(app, d);
    // The page draws only while he is on screen.
    to_page(app, "desktop-visible", true);
}

/// Back into the island with his window gone (round 3D item 7: one panel
/// window at a time besides the island). He stays where he lives, so he
/// comes out again next time he is sent out.
pub fn put_away(app: &AppHandle) {
    let Some(d) = app.try_state::<Arc<Desktop>>().map(|d| d.inner().clone()) else { return };
    if surface(app).is_none() {
        return;
    }
    hide(app, &d);
    if let Some(win) = surface(app) {
        win.destroy(app);
        crate::resources::ceiling::after_window_closed("desktop Groovy");
    }
}

fn hide(app: &AppHandle, d: &Desktop) {
    {
        let mut i = d.inner.lock().unwrap();
        i.shown = false;
        i.landed = false;
        i.carry = None;
        i.asleep = false;
    }
    refresh(app, d);
    #[cfg(windows)]
    if native() {
        crate::native_island::buddy::win::show_window(false);
    }
    if PARK && !native() {
        place(app, d, PARKED);
    } else if let Some(win) = window(app).filter(|_| !native()) {
        let _ = win.hide();
    }
    // Back in the island: his window keeps as little memory as it can, and if
    // he stays home it goes altogether (round 3D item 10: only the island's
    // WebView in Standby); it is made again the next time he goes out.
    if let Some(win) = window(app).filter(|_| !native()) {
        crate::resources::webview::set_low(&win, true);
    }
    to_page(app, "desktop-visible", false);
    let app = app.clone();
    let _ = std::thread::Builder::new().name("groovy-desktop-close".into()).spawn(move || {
        std::thread::sleep(CLOSE_HIDDEN_AFTER);
        let d = app.state::<Arc<Desktop>>().inner().clone();
        if d.inner.lock().unwrap().shown {
            return;
        }
        if let Some(win) = surface(&app) {
            win.destroy(&app);
            crate::log::line("desktop Groovy: window closed (he stayed in the island)");
            crate::resources::ceiling::after_window_closed("desktop Groovy");
        }
    });
}

/// Home in the island this long, his desktop window is destroyed, not kept hidden.
/// Round 4F item 8: 8 s (was 30), so 10 s after he comes home his window is gone.
const CLOSE_HIDDEN_AFTER: Duration = Duration::from_secs(8);

/// Re-derives the poll gate and what takes the mouse from the current state.
fn refresh(app: &AppHandle, d: &Desktop) {
    let (active, ignore, shape) = {
        let mut i = d.inner.lock().unwrap();
        let active = i.shown && (i.carry.is_some() || (i.landed && !i.asleep));
        // Poll mode: Some(flag) is decided here; None leaves it to the poll.
        let ignore = if !i.shown || (!i.landed && i.carry.is_none()) {
            Some(true)
        } else if let Some(c) = i.carry {
            Some(c.from == Source::Island)
        } else if i.asleep {
            // Asleep, nothing polls: the whole little window takes the mouse
            // and acts as his own wake area — the first move over it wakes
            // him, and the poll gives the rest back right away.
            Some(false)
        } else {
            None
        };
        if ignore.is_none() {
            i.ignoring = None;
        }
        let shape = if !i.shown || (!i.landed && i.carry.is_none()) {
            MouseShape::Empty
        } else if i.overlay {
            MouseShape::Whole
        } else if matches!(i.carry, Some(Carry { from: Source::Island, .. })) {
            MouseShape::Empty
        } else {
            body_disc()
        };
        (active, ignore, shape)
    };
    let Some(surf) = surface(app) else { return };
    match d.mode {
        DesktopMode::Poll => {
            if let Some(flag) = ignore {
                d.inner.lock().unwrap().ignoring = Some(flag);
                surf.ignore_cursor(flag);
            }
            d.gate.set_active(active);
        }
        DesktopMode::Window | DesktopMode::Layer => {
            let Some(win) = window(app) else { return };
            let _ = app.run_on_main_thread(move || platform::set_desktop_shape(&win, shape));
        }
        DesktopMode::Off => {}
    }
}

/// Moves him from where he is to `to`, then lands him. False when another
/// flight took over before the end.
async fn fly(app: &AppHandle, d: &Desktop, to: (f64, f64), ms: u64, ease: fn(f64) -> f64) -> bool {
    let token = d.flight.fetch_add(1, Ordering::SeqCst) + 1;
    let from = d.inner.lock().unwrap().pos;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let app2 = app.clone();
    std::thread::spawn(move || {
        let d = app2.state::<Arc<Desktop>>();
        let steps = (ms / TICK_MS).max(1);
        for k in 1..=steps {
            if d.flight.load(Ordering::SeqCst) != token {
                let _ = tx.send(false);
                return;
            }
            let t = k as f64 / steps as f64;
            place(&app2, &d, logic::lerp(from, to, ease(t)));
            std::thread::sleep(Duration::from_millis(TICK_MS));
        }
        let _ = tx.send(d.flight.load(Ordering::SeqCst) == token);
    });
    rx.await.unwrap_or(false)
}

/// Saves what changed about him in the preferences.
fn remember(app: &AppHandle, change: impl FnOnce(&mut settings::DesktopMochiPref)) {
    let Some(shared) = app.try_state::<crate::Shared>() else { return };
    let snapshot = {
        let mut s = shared.settings.lock().unwrap();
        change(&mut s.desktop_mochi);
        s.clone()
    };
    if let Err(err) = settings::save(&snapshot) {
        crate::log::line(format!("could not save settings: {err}"));
    }
}

fn remember_spot(app: &AppHandle, d: &Desktop, pos: (f64, f64), on_desktop: bool) {
    let space = d.mode.space().to_string();
    remember(app, |p| {
        p.on_desktop = on_desktop;
        p.spot = Some(DesktopSpot { x: pos.0, y: pos.1, space });
    });
}

/// Where he lands when he flies out, or `None` when his spot is on a display
/// that is no longer connected — unless `anywhere`, the user sending him out
/// with the desktop shortcut: then the first-visit corner.
fn target_spot(app: &AppHandle, d: &Desktop, anywhere: bool) -> Option<(f64, f64)> {
    let all = displays(app, d);
    let saved = app.try_state::<crate::Shared>().and_then(|s| s.settings.lock().unwrap().desktop_mochi.spot.clone());
    // A fresh start in the corner of the island's display.
    let corner = || {
        let (cx, top, _) = island_anchor(app, d)?;
        let home = logic::display_near((cx, top + 1.0), &all)?;
        Some(logic::default_spot(&home, SIZE, MARGIN))
    };
    match saved {
        Some(spot) if spot.space == d.mode.space() => {
            let restored = logic::restore_spot((spot.x, spot.y), &all, SIZE, MARGIN);
            if anywhere { restored.or_else(corner) } else { restored }
        }
        // Never placed, or placed under another kind of session.
        _ => corner(),
    }
}

/// The drop, wherever it came from: home if it is over the island's panel,
/// otherwise his new spot.
async fn finish_drop(app: &AppHandle, d: &Desktop, pos: (f64, f64), from: Source) {
    let s = side(app, d);
    let center = (pos.0 + s / 2.0, pos.1 + s / 2.0);
    let home = island_anchor(app, d)
        .map(|(cx, top, scale)| logic::home_zone(cx, top, scale).contains(center))
        .unwrap_or(false);
    {
        let mut i = d.inner.lock().unwrap();
        i.carry = None;
        i.landed = !home;
    }
    if home {
        if from == Source::Island {
            // Back where he came from: he simply reappears in the island.
            hide(app, d);
        } else {
            // The island page flies him home (and forgets the spot).
            refresh(app, d);
        }
    } else {
        let spot = logic::settle(pos, &displays(app, d), SIZE, MARGIN);
        refresh(app, d);
        if spot != pos {
            fly(app, d, spot, SNAP_MS, logic::ease_out_back).await;
        }
        remember_spot(app, d, spot, true);
    }
    let _ = app.emit_to(island::WINDOW_LABEL, "desktop-mochi-dropped", Dropped { from, home });
}

// ── Poll (Windows) ────────────────────────────────────────────────────────────

/// Runs only while he is awake on the desktop or being carried: click-through
/// from the body hit test, the cursor for his eyes, and the drag.
fn spawn_poll(app: AppHandle, d: Arc<Desktop>) {
    std::thread::spawn(move || loop {
        d.gate.wait_until_active();
        let mut last = (f64::MIN, f64::MIN);
        while d.gate.is_active() {
            std::thread::sleep(Duration::from_millis(TICK_MS));
            let Some(win) = surface(&app) else { continue };
            let Some((cx, cy)) = platform::cursor_physical() else { continue };
            let carry = d.inner.lock().unwrap().carry;

            if let Some(c) = carry {
                let pos = (cx - c.grab.0, cy - c.grab.1);
                if platform::left_button_down() {
                    if pos != d.inner.lock().unwrap().pos {
                        place(&app, &d, pos);
                    }
                } else {
                    // Released: hand the drop to the async pool, where the
                    // snap animation may wait.
                    d.inner.lock().unwrap().carry = None;
                    let app2 = app.clone();
                    let d2 = d.clone();
                    tauri::async_runtime::spawn(async move { finish_drop(&app2, &d2, pos, c.from).await });
                }
                continue;
            }
            // Between a release and the drop being settled, nothing to decide.
            if !d.inner.lock().unwrap().landed {
                continue;
            }

            let Some(origin) = win.outer_position() else { continue };
            let scale = win.scale();
            let local = ((cx - origin.0 as f64) / scale, (cy - origin.1 as f64) / scale);
            let accept = logic::is_over_body(local, SIZE);
            {
                let mut i = d.inner.lock().unwrap();
                if i.ignoring != Some(!accept) {
                    i.ignoring = Some(!accept);
                    win.ignore_cursor(!accept);
                }
            }
            if (local.0 - last.0).abs() >= 1.0 || (local.1 - last.1).abs() >= 1.0 {
                last = local;
                to_page(&app, "desktop-cursor", Cursor { x: local.0, y: local.1 });
            }
        }
    });
}

// ── Commands ──────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn desktop_mochi_info(app: AppHandle, desktop: State<Arc<Desktop>>) -> DesktopInfo {
    let on_desktop = app
        .try_state::<crate::Shared>()
        .map(|s| s.settings.lock().unwrap().desktop_mochi.on_desktop)
        .unwrap_or(false);
    DesktopInfo {
        mode: desktop.mode.as_str(),
        on_desktop: on_desktop && desktop.mode != DesktopMode::Off,
        shown: desktop.inner.lock().unwrap().shown,
        point: *POINT_DIR.lock().unwrap(),
    }
}

/// Dragging Groovy out of the island: the window appears under the pointer
/// (`x`, `y`: island-window client coordinates) and follows it — the cursor
/// poll carries it on Windows, `desktop_mochi_carry` elsewhere.
#[tauri::command]
pub async fn desktop_mochi_pick_up(app: AppHandle, x: f64, y: f64) -> bool {
    let d = app.state::<Arc<Desktop>>().inner().clone();
    if d.mode == DesktopMode::Off || d.inner.lock().unwrap().shown || !ensure_window(&app, &d) {
        return false;
    }
    refresh_layer_display(&app, &d);
    let s = side(&app, &d);
    let center = match d.mode {
        DesktopMode::Poll => platform::cursor_physical(),
        _ => from_island_client(&app, &d, x, y),
    };
    let Some(center) = center else { return false };
    d.flight.fetch_add(1, Ordering::SeqCst);
    d.inner.lock().unwrap().carry = Some(Carry { grab: (s / 2.0, s / 2.0), from: Source::Island });
    show(&app, &d, (center.0 - s / 2.0, center.1 - s / 2.0));
    true
}

/// Linux: the pointer moved while Groovy is being dragged out of the island.
#[tauri::command]
pub async fn desktop_mochi_carry(app: AppHandle, x: f64, y: f64) {
    let d = app.state::<Arc<Desktop>>().inner().clone();
    if d.mode == DesktopMode::Poll || d.inner.lock().unwrap().carry.is_none() {
        return;
    }
    let s = side(&app, &d);
    if let Some(c) = from_island_client(&app, &d, x, y) {
        place(&app, &d, (c.0 - s / 2.0, c.1 - s / 2.0));
    }
}

/// Linux: the button went up while Groovy was being dragged out of the island.
#[tauri::command]
pub async fn desktop_mochi_carry_end(app: AppHandle, x: f64, y: f64) {
    let d = app.state::<Arc<Desktop>>().inner().clone();
    if d.mode == DesktopMode::Poll || d.inner.lock().unwrap().carry.is_none() {
        return;
    }
    let s = side(&app, &d);
    let pos = from_island_client(&app, &d, x, y)
        .map(|c| (c.0 - s / 2.0, c.1 - s / 2.0))
        .unwrap_or_else(|| d.inner.lock().unwrap().pos);
    finish_drop(&app, &d, pos, Source::Island).await;
}

/// The page saw a drag start on Groovy. Returns his top-left corner in the
/// mode's space, which the page needs to draw him in the overlay (layer mode).
#[tauri::command]
pub async fn desktop_mochi_drag_begin(app: AppHandle) -> Option<(f64, f64)> {
    let d = app.state::<Arc<Desktop>>().inner().clone();
    let pos = {
        let i = d.inner.lock().unwrap();
        if !i.landed || i.carry.is_some() {
            return None;
        }
        i.pos
    };
    // A drag takes over from a snap still settling him.
    d.flight.fetch_add(1, Ordering::SeqCst);
    match d.mode {
        DesktopMode::Poll => {
            let win = surface(&app)?;
            let (cx, cy) = platform::cursor_physical()?;
            let origin = win.outer_position()?;
            let grab = (cx - origin.0 as f64, cy - origin.1 as f64);
            d.inner.lock().unwrap().carry = Some(Carry { grab, from: Source::Desktop });
            refresh(&app, &d);
        }
        DesktopMode::Layer => {
            d.inner.lock().unwrap().overlay = true;
            let win = window(&app)?;
            let _ = app.run_on_main_thread(move || {
                platform::set_layer_overlay(&win, true);
                platform::set_desktop_shape(&win, MouseShape::Whole);
            });
        }
        _ => {}
    }
    Some(pos)
}

/// X11: the page moves the window during its drag (top-left, physical pixels).
#[tauri::command]
pub async fn desktop_mochi_drag_move(app: AppHandle, x: f64, y: f64) {
    let d = app.state::<Arc<Desktop>>().inner().clone();
    if d.mode == DesktopMode::Window && d.inner.lock().unwrap().landed {
        place(&app, &d, (x, y));
    }
}

/// Linux: the page's drag ended with the top-left corner at (`x`, `y`), in the
/// mode's space. On Windows the poll sees the release itself.
#[tauri::command]
pub async fn desktop_mochi_drag_end(app: AppHandle, x: f64, y: f64) {
    let d = app.state::<Arc<Desktop>>().inner().clone();
    if d.mode == DesktopMode::Poll || !d.inner.lock().unwrap().landed {
        return;
    }
    if d.mode == DesktopMode::Layer {
        d.inner.lock().unwrap().overlay = false;
        if let Some(win) = window(&app) {
            let _ = app.run_on_main_thread(move || {
                platform::set_layer_overlay(&win, false);
                platform::set_layer_margins(&win, x, y);
            });
        }
        if let Some(win) = window(&app) {
            let _ = win.set_size(tauri::LogicalSize::new(SIZE, SIZE));
        }
    }
    place(&app, &d, (x, y));
    finish_drop(&app, &d, (x, y), Source::Desktop).await;
}

/// Launch or the end of an alert: from the island to his spot. False when the
/// spot is on a display that is gone — he then stays home, and is forgotten
/// there so the next launch doesn't try again. `anywhere` (the desktop
/// shortcut) lands him in the first-visit corner instead.
#[tauri::command]
pub async fn desktop_mochi_fly_out(app: AppHandle, anywhere: Option<bool>) -> bool {
    let d = app.state::<Arc<Desktop>>().inner().clone();
    if d.mode == DesktopMode::Off || !ensure_window(&app, &d) {
        return false;
    }
    refresh_layer_display(&app, &d);
    let Some(target) = target_spot(&app, &d, anywhere.unwrap_or(false)) else {
        crate::log::line("desktop Groovy: his spot is on a display that is gone — he stays home");
        remember(&app, |p| p.on_desktop = false);
        return false;
    };
    let Some((cx, top, scale)) = island_anchor(&app, &d) else { return false };
    let start = logic::island_spot(cx, top, SIZE, scale);
    {
        let mut i = d.inner.lock().unwrap();
        i.landed = false;
        i.carry = None;
        i.asleep = false;
    }
    show(&app, &d, start);
    to_page(&app, "desktop-flight", "out");
    if !fly(&app, &d, target, FLIGHT_MS, logic::ease_in_out).await {
        return false;
    }
    d.inner.lock().unwrap().landed = true;
    refresh(&app, &d);
    remember_spot(&app, &d, target, true);
    true
}

/// To the island, then hidden. `forget` is the user bringing him home (double
/// click, drop on the island); without it he is only away for an alert and
/// flies back out once it is answered.
#[tauri::command]
pub async fn desktop_mochi_fly_home(app: AppHandle, forget: bool) -> bool {
    let d = app.state::<Arc<Desktop>>().inner().clone();
    if !d.inner.lock().unwrap().shown {
        if forget {
            remember(&app, |p| p.on_desktop = false);
        }
        return true;
    }
    {
        let mut i = d.inner.lock().unwrap();
        i.landed = false;
        i.carry = None;
        i.asleep = false;
    }
    refresh(&app, &d);
    to_page(&app, "desktop-flight", "home");
    let done = match island_anchor(&app, &d) {
        Some((cx, top, scale)) => {
            let to = logic::island_spot(cx, top, SIZE, scale);
            fly(&app, &d, to, FLIGHT_MS, logic::ease_in_out).await
        }
        None => true,
    };
    if done {
        hide(&app, &d);
    }
    if forget {
        remember(&app, |p| p.on_desktop = false);
        // Home for good: his window goes, it is made again next time he goes out.
        if done {
            if let Some(win) = surface(&app) {
                win.destroy(&app);
            }
        }
    }
    done
}

// ── Pointing at a mark (round 4C item 5) ─────────────────────────────────────

/// Where he was before he went to point: `Some(true)` out on the desktop,
/// `Some(false)` home in the island; `None` when he isn't pointing.
static POINTING: Mutex<Option<bool>> = Mutex::new(None);
/// Which way his wisp points while he points (for a page that loads late).
static POINT_DIR: Mutex<Option<(f64, f64)>> = Mutex::new(None);

/// He flies to the mark at `target` (physical desktop pixels) and points at it
/// with his wisp. The same window and flight as always: no new WebView. False
/// where his window can't go there (layer mode, off, being carried).
pub async fn point_at(app: &AppHandle, target: (f64, f64)) -> bool {
    let Some(d) = app.try_state::<Arc<Desktop>>().map(|d| d.inner().clone()) else { return false };
    if !matches!(d.mode, DesktopMode::Poll | DesktopMode::Window) || d.inner.lock().unwrap().carry.is_some() || !ensure_window(app, &d) {
        return false;
    }
    let Some(disp) = logic::display_near(target, &displays(app, &d)) else { return false };
    let (spot, dir) = logic::point_spot(target, SIZE * disp.scale, disp.work, MARGIN * disp.scale);
    let was_out = d.inner.lock().unwrap().shown;
    {
        let mut p = POINTING.lock().unwrap();
        if p.is_none() {
            *p = Some(was_out);
        }
    }
    if !was_out {
        let Some((cx, top, scale)) = island_anchor(app, &d) else { return false };
        let _ = app.emit_to(island::WINDOW_LABEL, "desktop-mochi-pointing", true);
        show(app, &d, logic::island_spot(cx, top, SIZE, scale));
    }
    d.inner.lock().unwrap().landed = false;
    refresh(app, &d);
    to_page(&app, "desktop-flight", "out");
    if !fly(app, &d, spot, FLIGHT_MS, logic::ease_in_out).await {
        return false;
    }
    *POINT_DIR.lock().unwrap() = Some(dir);
    to_page(app, "desktop-point", Some(serde_json::json!({ "x": dir.0, "y": dir.1 })));
    true
}

/// The marks cleared: he stops pointing and goes back where he was.
pub async fn point_done(app: &AppHandle) {
    let Some(was_out) = POINTING.lock().unwrap().take() else { return };
    let Some(d) = app.try_state::<Arc<Desktop>>().map(|d| d.inner().clone()) else { return };
    POINT_DIR.lock().unwrap().take();
    to_page(app, "desktop-point", None::<serde_json::Value>);
    if !was_out {
        desktop_mochi_fly_home(app.clone(), false).await;
        let _ = app.emit_to(island::WINDOW_LABEL, "desktop-mochi-pointing", false);
        return;
    }
    if let Some(spot) = target_spot(app, &d, true) {
        if fly(app, &d, spot, FLIGHT_MS, logic::ease_in_out).await {
            d.inner.lock().unwrap().landed = true;
            refresh(app, &d);
        }
    }
}

/// The page dozed off (or woke up). Asleep, nothing polls.
#[tauri::command]
pub fn desktop_mochi_set_asleep(app: AppHandle, desktop: State<Arc<Desktop>>, asleep: bool) {
    let changed = {
        let mut i = desktop.inner.lock().unwrap();
        let changed = i.asleep != asleep;
        i.asleep = asleep;
        changed
    };
    if changed {
        refresh(&app, &desktop);
    }
}

#[cfg(test)]
mod tests {
    use super::logic::*;

    // Mirrors tests/DesktopMochiTests.swift (isOverBody, clampOrigin), in the
    // y-down coordinates every PC uses.

    #[test]
    fn is_over_body() {
        let s = 120.0;
        let r = s * BODY_RADIUS_FRACTION; // 28.8
        assert!(super::logic::is_over_body((60.0, 60.0), s), "center must be inside body");
        assert!(super::logic::is_over_body((60.0 + r - 0.5, 60.0), s), "inside radius must hit");
        assert!(!super::logic::is_over_body((60.0 + r + 0.5, 60.0), s), "outside radius must miss");
        assert!(!super::logic::is_over_body((0.0, 0.0), s), "corner must miss");
        let diag = r / 2f64.sqrt() - 0.5;
        assert!(super::logic::is_over_body((60.0 + diag, 60.0 + diag), s), "diagonal inside must hit");
        assert!(super::logic::is_over_body((60.0 - diag, 60.0 + diag), s), "every quadrant");
    }

    #[test]
    fn clamp_origin_keeps_him_inside_the_work_area() {
        // A 1440×900 display with a 40 px taskbar at the bottom.
        let work = Rect { x: 0.0, y: 0.0, w: 1440.0, h: 860.0 };
        let (s, m) = (120.0, 24.0);
        assert_eq!(clamp_origin((600.0, 400.0), s, work, m), (600.0, 400.0), "in-bounds origin must be unchanged");
        assert_eq!(clamp_origin((-50.0, 400.0), s, work, m).0, work.x + m, "too-left");
        assert_eq!(clamp_origin((2000.0, 400.0), s, work, m).0, work.x + work.w - s - m, "too-right");
        assert_eq!(clamp_origin((400.0, -50.0), s, work, m).1, work.y + m, "too-high");
        assert_eq!(clamp_origin((400.0, 2000.0), s, work, m).1, work.y + work.h - s - m, "too-low: above the taskbar");
    }

    #[test]
    fn he_points_from_beside_the_mark_and_never_leaves_the_work_area() {
        let work = Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1032.0 };
        let (s, m) = (120.0, 24.0);
        // In the middle: below and to the right, wisp pointing up-left.
        let ((x, y), (dx, dy)) = point_spot((800.0, 400.0), s, work, m);
        assert!(x > 800.0 && y > 400.0);
        assert!(dx < 0.0 && dy < 0.0 && ((dx * dx + dy * dy) - 1.0).abs() < 1e-9);
        // Bottom-right corner: he moves above and to the left, still pointing at it.
        let ((x, y), (dx, dy)) = point_spot((1900.0, 1020.0), s, work, m);
        assert!(x + s <= 1920.0 - m && y + s <= 1032.0 - m);
        assert!(dx > 0.0 && dy > 0.0);
        // A second monitor at 200 % with a negative origin.
        let work2 = Rect { x: -3840.0, y: -200.0, w: 3840.0, h: 2064.0 };
        let ((x, y), _) = point_spot((-3830.0, -190.0), 240.0, work2, 48.0);
        assert!(x >= -3840.0 + 48.0 && y >= -200.0 + 48.0);
    }

    fn two_displays() -> Vec<Display> {
        // A 1920×1080 laptop at 100 %, and a 4K monitor at 200 % on its right,
        // physical pixels; both with a 48 px taskbar at the bottom.
        let a = Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 };
        let b = Rect { x: 1920.0, y: -200.0, w: 3840.0, h: 2160.0 };
        vec![
            Display { frame: a, work: Rect { h: 1032.0, ..a }, scale: 1.0 },
            Display { frame: b, work: Rect { h: 2064.0, ..b }, scale: 2.0 },
        ]
    }

    #[test]
    fn a_spot_on_a_connected_display_is_kept() {
        let d = two_displays();
        assert_eq!(restore_spot((800.0, 600.0), &d, 120.0, 24.0), Some((800.0, 600.0)));
        // On the second display, sized in its own scale.
        assert_eq!(restore_spot((3000.0, 1000.0), &d, 120.0, 24.0), Some((3000.0, 1000.0)));
    }

    #[test]
    fn a_spot_on_a_display_that_is_gone_brings_him_home() {
        let d = two_displays();
        // Left of the laptop: a monitor that has been unplugged.
        assert_eq!(restore_spot((-1500.0, 300.0), &d, 120.0, 24.0), None);
        // Nothing connected at all.
        assert_eq!(restore_spot((800.0, 600.0), &[], 120.0, 24.0), None);
        // Only the first display left: the spot on the second is gone.
        assert_eq!(restore_spot((3000.0, 1000.0), &d[..1], 120.0, 24.0), None);
    }

    #[test]
    fn a_spot_that_a_taller_taskbar_now_covers_moves_up() {
        let d = two_displays();
        let (x, y) = restore_spot((800.0, 1000.0), &d, 120.0, 24.0).unwrap();
        assert_eq!(x, 800.0);
        assert_eq!(y, 1032.0 - 120.0 - 24.0);
        // The 200 % display clamps with its own scale.
        let (_, y) = restore_spot((3000.0, 1700.0), &d, 120.0, 24.0).unwrap();
        assert_eq!(y, -200.0 + 2064.0 - 240.0 - 48.0);
    }

    #[test]
    fn a_drop_settles_on_the_display_under_him() {
        let d = two_displays();
        // Dropped against the right edge of the laptop: stays on the laptop.
        assert_eq!(settle((1800.0, 500.0), &d, 120.0, 24.0), (1920.0 - 120.0 - 24.0, 500.0));
        // His centre already over the next display: he moves onto it.
        assert_eq!(settle((1870.0, 500.0), &d, 120.0, 24.0), (1920.0 + 48.0, 500.0));
        // Dropped in the gap above the laptop, next to the taller monitor:
        // nearest display.
        let (x, y) = settle((1000.0, -150.0), &d, 120.0, 24.0);
        assert_eq!((x, y), (1000.0, 24.0));
    }

    #[test]
    fn first_visit_is_the_bottom_right_corner() {
        let d = two_displays();
        assert_eq!(default_spot(&d[0], 120.0, 24.0), (1920.0 - 144.0, 1032.0 - 144.0));
        assert_eq!(default_spot(&d[1], 120.0, 24.0), (1920.0 + 3840.0 - 288.0, -200.0 + 2064.0 - 288.0));
    }

    #[test]
    fn the_island_panel_is_home() {
        // Island centred on a 1920 px display at 150 %.
        let zone = home_zone(960.0, 0.0, 1.5);
        assert!(zone.contains((960.0, 10.0)), "on the island");
        assert!(zone.contains((960.0 - 359.0 * 1.5, 300.0 * 1.5)), "inside the panel");
        assert!(!zone.contains((960.0, 330.0 * 1.5)), "below the panel");
        assert!(!zone.contains((100.0, 10.0)), "top-left corner of the screen");
    }

    #[test]
    fn he_leaves_and_returns_under_the_top_centre() {
        assert_eq!(island_spot(960.0, 0.0, 120.0, 1.0), (900.0, 0.0));
        assert_eq!(island_spot(2880.0, -200.0, 120.0, 2.0), (2760.0, -200.0));
    }

    #[test]
    fn flights_start_and_end_where_asked() {
        for ease in [ease_in_out as fn(f64) -> f64, ease_out_back] {
            assert!(ease(0.0).abs() < 1e-9);
            assert!((ease(1.0) - 1.0).abs() < 1e-9);
        }
        assert!(ease_out_back(0.55) > 1.0, "the landing overshoots a little");
        assert!(ease_in_out(0.05) < 0.0, "the flight pulls back first");
        assert!(ease_in_out(0.5) > 0.4 && ease_in_out(0.9) > 0.95);
        assert_eq!(lerp((0.0, 10.0), (100.0, 20.0), 0.5), (50.0, 15.0));
    }
}
