// Island window: placement on the chosen display, the two window sizes
// (full panel / invisible wake strip), click-through and the cursor poll.
//
// There is no notch on a PC, so the island is a black shape drawn at the top
// centre of the main display inside a borderless, transparent, always-on-top
// window that never takes focus.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::pill_place::{self, Anchor, Area, Edge, Side};
use crate::platform::{self, cursor_physical, left_button_down};

/// Logical size of the full window — the largest island view, like the macOS panel.
pub const PANEL_W: f64 = 720.0;
pub const PANEL_H: f64 = 320.0;
/// The open island's ceiling with the "Tall" depth (on the largest screens).
pub const PANEL_MAX_H: f64 = 720.0;
/// Logical size of the invisible strip that wakes the island when it is hidden.
pub const STRIP_W: f64 = 240.0;
pub const STRIP_H: f64 = 6.0;

pub const WINDOW_LABEL: &str = "island";

/// Margin around the island that still counts as "on the island", in logical px.
/// Wider than the macOS 6 pt because a click must never be swallowed.
const HIT_MARGIN: f64 = 14.0;
/// The pill's margin (Settings → Island → Shape → Pill): smaller, and round
/// like it, so the space around a small pill doesn't catch the mouse. It
/// still covers the pill's gap to the top edge (6 px), so pushing the cursor
/// against the edge above it reaches it. Same as src/core/pill.ts.
pub const PILL_HIT_MARGIN: f64 = 6.0;

#[derive(Serialize, Clone)]
pub struct CursorPayload {
    pub x: f64,
    pub y: f64,
}

#[derive(Serialize, Clone)]
pub struct ScreenInfo {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
}

/// The island shape in window-logical coordinates, pushed by the front end.
/// The poll thread owns the click-through decision so it lands in the same 16 ms
/// tick as the cursor read — an IPC round trip here loses clicks.
#[derive(Clone, Copy, Default)]
pub struct IslandRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// The pill's squircle (its corners' width and height), or None for Classic's rectangle.
    pub pill: Option<(f64, f64)>,
}

impl IslandRect {
    /// The cursor (window-logical) is on the island, within `margin` of it:
    /// Classic's rectangle grown by the margin, the pill's squircle grown by
    /// its own smaller one (the margin asked for is capped at the pill's).
    pub fn hit(&self, x: f64, y: f64, margin: f64) -> bool {
        if self.w <= 0.0 {
            return false;
        }
        match self.pill {
            Some((rx, ry)) => crate::squircle::contains(x, y, self.x, self.y, self.w, self.h, rx, ry, margin.min(PILL_HIT_MARGIN)),
            None => x >= self.x - margin && x <= self.x + self.w + margin && y >= self.y - margin && y <= self.y + self.h + margin,
        }
    }
}

/// Wakes / parks the cursor poll thread so a hidden island costs literally nothing.
pub struct PollGate {
    active: Mutex<bool>,
    cv: Condvar,
    pub collapsed: AtomicBool,
    pub rect: Mutex<IslandRect>,
    /// Mirrors the window flag so we only call into the OS when it changes.
    ignoring: AtomicBool,
    /// The window's origin, scale and logical size, as last read. Asking
    /// Tauri for them goes through the main thread, so the cursor poll reads
    /// them only after the window moved, resized or changed scale (its events
    /// clear this, round 3F item 4), not on every tick.
    geom: Mutex<Option<Geom>>,
}

#[derive(Clone, Copy)]
struct Geom {
    origin: (i32, i32),
    scale: f64,
    size: (f64, f64),
}

impl PollGate {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(false),
            cv: Condvar::new(),
            collapsed: AtomicBool::new(true),
            rect: Mutex::new(IslandRect::default()),
            ignoring: AtomicBool::new(false),
            geom: Mutex::new(None),
        }
    }

    /// The window moved, resized or changed scale: read it again next tick.
    pub fn geometry_changed(&self) {
        *self.geom.lock().unwrap() = None;
    }

    pub fn set_rect(&self, rect: IslandRect) {
        *self.rect.lock().unwrap() = rect;
    }

    /// Forces the next poll tick to re-apply the flag (after a window resize).
    pub fn forget_ignore_state(&self) {
        self.ignoring.store(false, Ordering::Relaxed);
    }

    pub fn set_active(&self, on: bool) {
        let mut guard = self.active.lock().unwrap();
        *guard = on;
        self.cv.notify_all();
    }

    pub(crate) fn wait_until_active(&self) {
        let mut guard = self.active.lock().unwrap();
        while !*guard {
            guard = self.cv.wait(guard).unwrap();
        }
    }

    pub(crate) fn is_active(&self) -> bool {
        *self.active.lock().unwrap()
    }
}

pub fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(WINDOW_LABEL)
}

fn monitor_contains(m: &Monitor, x: f64, y: f64) -> bool {
    let p = m.position();
    let s = m.size();
    x >= p.x as f64
        && x < (p.x + s.width as i32) as f64
        && y >= p.y as f64
        && y < (p.y + s.height as i32) as f64
}

/// A display's logical origin, the key `at:<x>,<y>` preferences are matched on.
/// Names are no good for that: two monitors of the same model share one.
fn logical_origin(m: &Monitor) -> (i32, i32) {
    let scale = m.scale_factor();
    let p = m.position();
    ((p.x as f64 / scale).round() as i32, (p.y as f64 / scale).round() as i32)
}

/// One entry of the "Island lives on" list in Settings.
#[derive(Serialize, Clone)]
pub struct MonitorChoice {
    pub key: String,
    pub label: String,
}

pub fn monitor_choices(app: &AppHandle) -> Vec<MonitorChoice> {
    let Ok(monitors) = app.available_monitors() else { return Vec::new() };
    monitors
        .iter()
        .map(|m| {
            let d = describe(m);
            MonitorChoice {
                key: d.key(),
                label: crate::i18n::tf(
                    "{name} — {width}×{height} at {x},{y}",
                    &[
                        ("name", &d.name),
                        ("width", &d.w.to_string()),
                        ("height", &d.h.to_string()),
                        ("x", &d.x.to_string()),
                        ("y", &d.y.to_string()),
                    ],
                ),
            }
        })
        .collect()
}

/// What a display is remembered by: its logical origin, plus its name and
/// logical size, so it is still found after the layout is rearranged or the
/// resolution changes (the Mac keeps the display's UUID for the same reason;
/// Tauri has no stable ID).
#[derive(Debug, Clone, PartialEq)]
struct DisplayId {
    name: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl DisplayId {
    /// `at:<x>,<y>` stays first, so a preference saved before still matches.
    fn key(&self) -> String {
        format!("at:{},{}|{}|{}x{}", self.x, self.y, self.name.replace('|', " "), self.w, self.h)
    }
}

fn describe(m: &Monitor) -> DisplayId {
    let (x, y) = logical_origin(m);
    let scale = m.scale_factor();
    let s = m.size();
    DisplayId {
        name: m.name().cloned().unwrap_or_else(|| "Display".into()),
        x,
        y,
        w: (s.width as f64 / scale).round() as i32,
        h: (s.height as f64 / scale).round() as i32,
    }
}

/// Which display a saved `at:` preference points at, best match first: same
/// place and name; the same name and size elsewhere (layout rearranged); the
/// same name alone when unique (resolution changed); the same place. None
/// means unplugged, and the caller falls back to the primary display.
fn pick_display(pref: &str, displays: &[DisplayId]) -> Option<usize> {
    let rest = pref.strip_prefix("at:")?;
    let mut parts = rest.split('|');
    let (x, y) = parts.next()?.split_once(',')?;
    let (x, y) = (x.trim().parse::<i32>().ok()?, y.trim().parse::<i32>().ok()?);
    let name = parts.next();
    let size = parts.next().and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse::<i32>().ok()?, h.parse::<i32>().ok()?))
    });
    let at = |d: &DisplayId| d.x == x && d.y == y;
    if let Some(name) = name {
        if let Some(i) = displays.iter().position(|d| at(d) && d.name == name) {
            return Some(i);
        }
        if let Some((w, h)) = size {
            if let Some(i) = displays.iter().position(|d| d.name == name && d.w == w && d.h == h) {
                return Some(i);
            }
        }
        let mut same_name = displays.iter().enumerate().filter(|(_, d)| d.name == name);
        if let (Some((i, _)), None) = (same_name.next(), same_name.next()) {
            return Some(i);
        }
    }
    displays.iter().position(at)
}

/// The display the island lives on: a chosen one, the primary one, or the one
/// under the cursor.
fn target_monitor(app: &AppHandle, pref: &str) -> Option<Monitor> {
    let monitors = app.available_monitors().ok()?;
    let ids: Vec<DisplayId> = monitors.iter().map(describe).collect();
    if let Some(i) = pick_display(pref, &ids) {
        return Some(monitors[i].clone());
    }
    if pref == "cursor" {
        if let Some((cx, cy)) = cursor_physical() {
            if let Some(m) = monitors.iter().find(|m| monitor_contains(m, cx, cy)) {
                return Some(m.clone());
            }
        }
    }
    app.primary_monitor()
        .ok()
        .flatten()
        .or_else(|| monitors.into_iter().next())
}

#[cfg(test)]
mod display_tests {
    use super::*;

    fn d(name: &str, x: i32, y: i32, w: i32, h: i32) -> DisplayId {
        DisplayId { name: name.into(), x, y, w, h }
    }

    #[test]
    fn a_display_is_found_again_after_changes() {
        let dell = d("DELL U2720Q", 1920, 0, 2560, 1440);
        let lap = d("eDP-1", 0, 0, 1920, 1200);
        let key = dell.key();
        assert_eq!(pick_display(&key, &[lap.clone(), dell.clone()]), Some(1));
        // Rearranged: the Dell moved to the left of the laptop.
        let moved = [d("eDP-1", 2560, 0, 1920, 1200), d("DELL U2720Q", 0, 0, 2560, 1440)];
        assert_eq!(pick_display(&key, &moved), Some(1));
        // Resolution changed, still the only Dell.
        let rescaled = [lap.clone(), d("DELL U2720Q", 1920, 0, 1920, 1080)];
        assert_eq!(pick_display(&key, &rescaled), Some(1));
        // Unplugged: nothing, so the caller falls back to the primary display.
        assert_eq!(pick_display(&key, &[lap.clone()]), None);
    }

    #[test]
    fn two_identical_monitors_are_told_apart_by_place() {
        let a = d("LG 27UL500", 0, 0, 1920, 1080);
        let b = d("LG 27UL500", 1920, 0, 1920, 1080);
        assert_eq!(pick_display(&b.key(), &[a.clone(), b.clone()]), Some(1));
        assert_eq!(pick_display(&a.key(), &[a, b]), Some(0));
    }

    #[test]
    fn the_island_slides_along_the_top_and_stays_on_screen() {
        // 1920 wide, 720 panel, 240 strip.
        assert_eq!(island_left(1920, 720, 720, 0.5), 600);
        assert_eq!(island_left(1920, 720, 720, 0.0), 0);
        assert_eq!(island_left(1920, 720, 720, 1.0), 1200);
        assert_eq!(island_left(1920, 720, 240, 0.0), 240);
        assert_eq!(island_left(1920, 720, 720, 7.0), 1200);
        assert_eq!(island_left(1920, 720, 720, f64::NAN), 600);
    }

    #[test]
    fn the_window_is_the_size_the_island_asked_for_within_the_panel() {
        assert_eq!(fitted_size(None), (PANEL_W, PANEL_H));
        assert_eq!(fitted_size(Some((184.4, 32.0))), (185.0, 32.0));
        // Taller than the usual panel is allowed (Island depth), up to its ceiling.
        assert_eq!(fitted_size(Some((900.0, 500.0))), (PANEL_W, 500.0));
        assert_eq!(fitted_size(Some((900.0, 5000.0))), (PANEL_W, PANEL_MAX_H));
        // Never past 60 % of the screen it is on, nor under the usual panel.
        assert_eq!(island_max_h(1080.0), 648.0);
        assert_eq!(island_max_h(400.0), PANEL_H);
        assert_eq!(island_max_h(2160.0), PANEL_MAX_H);
        assert_eq!(island_max_h(f64::NAN), PANEL_H);
        assert_eq!(fitted_size(Some((0.0, -3.0))), (1.0, 1.0));
        assert_eq!(fitted_size(Some((f64::NAN, 30.0))), (PANEL_W, PANEL_H));
        // A smaller window stays under the middle of where the panel would be.
        assert_eq!(island_left(1920, 720, 185, 0.5), 600 + (720 - 185) / 2);
    }

    #[test]
    fn preferences_saved_before_still_match() {
        let lap = d("eDP-1", 0, 0, 1920, 1200);
        let ext = d("HDMI-1", 1920, 0, 1920, 1080);
        assert_eq!(pick_display("at:1920,0", &[lap.clone(), ext.clone()]), Some(1));
        assert_eq!(pick_display("primary", &[lap, ext]), None);
        assert_eq!(pick_display("at:nonsense", &[]), None);
    }
}

/// Calculates the zoom correction factor so that 1 CSS pixel equals 1 window logical pixel.
/// If WebView2's devicePixelRatio differs from the window's scale factor (e.g. system text
/// scaling or multi-monitor DPI mismatch), adjusting the webview zoom ensures the island
/// canvas (PANEL_W / EXPANDED_W) fits within the window without clipping.
pub fn calculate_zoom_correction(current_zoom: f64, scale: f64, dpr: f64) -> Option<f64> {
    if dpr <= 0.0 || !dpr.is_finite() || scale <= 0.0 || !scale.is_finite() {
        return None;
    }
    if (dpr - scale).abs() / scale < 0.02 {
        return None;
    }
    let new_zoom = (current_zoom * (scale / dpr)).clamp(0.25, 4.0);
    Some(new_zoom)
}

#[cfg(test)]
mod zoom_tests {
    use super::*;

    #[test]
    fn zoom_correction_is_none_when_dpr_matches_window_scale() {
        assert_eq!(calculate_zoom_correction(1.0, 1.0, 1.0), None);
        assert_eq!(calculate_zoom_correction(1.0, 1.25, 1.25), None);
        // Within 2% threshold
        assert_eq!(calculate_zoom_correction(1.0, 1.0, 1.01), None);
    }

    #[test]
    fn zoom_correction_adjusts_for_dpi_mismatch() {
        // Issue #346: 100% scale display (scale 1.0) but WebView2 dpr = 1.25
        let zoom = calculate_zoom_correction(1.0, 1.0, 1.25);
        assert_eq!(zoom, Some(0.8));

        // 125% display with 125% text scale (dpr 1.5625 vs scale 1.25)
        let zoom = calculate_zoom_correction(1.0, 1.25, 1.5625);
        assert_eq!(zoom, Some(0.8));

        // 150% display with 100% webview dpr
        let zoom = calculate_zoom_correction(1.0, 1.5, 1.0);
        assert_eq!(zoom, Some(1.5));
    }

    #[test]
    fn zoom_correction_handles_invalid_inputs() {
        assert_eq!(calculate_zoom_correction(1.0, 0.0, 1.0), None);
        assert_eq!(calculate_zoom_correction(1.0, 1.0, -1.0), None);
        assert_eq!(calculate_zoom_correction(1.0, f64::NAN, 1.0), None);
        assert_eq!(calculate_zoom_correction(1.0, 1.0, f64::INFINITY), None);
    }
}


pub fn screen_info(app: &AppHandle, pref: &str) -> ScreenInfo {
    match target_monitor(app, pref) {
        Some(m) => {
            let scale = m.scale_factor();
            let p = m.position();
            let s = m.size();
            ScreenInfo {
                x: p.x as f64 / scale,
                y: p.y as f64 / scale,
                width: s.width as f64 / scale,
                height: s.height as f64 / scale,
                scale,
            }
        }
        None => ScreenInfo { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0, scale: 1.0 },
    }
}

/// Left edge of the window within a display `screen_w` wide: the panel sits at
/// `fraction` of the free space, and a narrower window (the wake strip) is
/// centred under where the panel would be. All physical pixels.
pub fn island_left(screen_w: i32, panel_w: i32, window_w: i32, fraction: f64) -> i32 {
    let fraction = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.5 };
    let panel_left = ((screen_w - panel_w).max(0) as f64 * fraction).round() as i32;
    (panel_left + (panel_w - window_w) / 2).clamp(0, (screen_w - window_w).max(0))
}

/// The size the island page asked the window to be (logical px): the island
/// itself, so nothing but the island is ever on screen or in the way of a
/// click (round 3 §8 B). None until the page has said: the whole panel.
static FIT: Mutex<Option<(f64, f64)>> = Mutex::new(None);

/// The window's logical size when it is not the wake strip: what the page
/// asked for, within the panel.
/// The tallest the island's window may be on a screen `screen_h` logical
/// pixels high: 60 % of it, never less than the panel's usual height.
pub fn island_max_h(screen_h: f64) -> f64 {
    if !screen_h.is_finite() || screen_h <= 0.0 {
        return PANEL_H;
    }
    (screen_h * 0.6).floor().clamp(PANEL_H, PANEL_MAX_H)
}

pub fn fitted_size(fit: Option<(f64, f64)>) -> (f64, f64) {
    match fit {
        Some((w, h)) if w.is_finite() && h.is_finite() => (w.ceil().clamp(1.0, PANEL_W), h.ceil().clamp(1.0, PANEL_MAX_H)),
        _ => (PANEL_W, PANEL_H),
    }
}

/// Where the window goes and how big it is, in physical pixels.
fn bounds(app: &AppHandle, m: &Monitor, collapsed: bool) -> (i32, i32, u32, u32) {
    // A moved pill (pill move): from where it was put, growing away from the edges.
    if !collapsed {
        if let Some((pm, area, c)) = pill_spot(app) {
            return pill_bounds(app, &pm, &area, c);
        }
    }
    set_anchor(app, Anchor::default());
    let scale = m.scale_factor();
    let mp = *m.position();
    let ms = *m.size();
    let (lw, lh) = if collapsed { (STRIP_W, STRIP_H) } else { fitted_size(*FIT.lock().unwrap()) };
    // A taller island (Settings → Island depth) never reaches past 60 % of this screen.
    let lh = lh.min(island_max_h(ms.height as f64 / scale));
    let pw = (lw * scale).round().max(1.0) as u32;
    let ph = (lh * scale).round().max(1.0) as u32;
    // Along the top edge where the user dragged it (centre by default); a
    // smaller window sits under the middle of where the panel would be.
    let fraction = app
        .try_state::<crate::Shared>()
        .map(|s| s.settings.lock().unwrap().island_x)
        .unwrap_or(0.5);
    let x = mp.x + island_left(ms.width as i32, (PANEL_W * scale).round() as i32, pw as i32, fraction);
    (x, mp.y, pw, ph)
}

// ── Moving the pill (pill move, 6 Dec 2026; pill_place.rs) ───────────────────

/// The folded pill's logical size, as the page last said (with minis or not).
static FOLDED: Mutex<(f64, f64)> = Mutex::new((pill_place::PILL_W, pill_place::PILL_H));
/// How the island grows from the pill now; the page draws it the same way.
static ANCHOR: Mutex<Anchor> = Mutex::new(Anchor { h: Side::Centre, v: Edge::Top });
/// A drag in progress: the pill's centre and the cursor when it started (physical).
static DRAG: Mutex<Option<((f64, f64), (f64, f64))>> = Mutex::new(None);
/// Where the cursor poll last saw the left button go down (physical), and when.
/// A drag is measured from there: the page's "start" arrives a frame or two
/// later, when the pointer may already have moved (CI's quick drag lagged 17 px).
static PRESSED_AT: Mutex<Option<((f64, f64), std::time::Instant)>> = Mutex::new(None);

/// The press a drag starting now began with: the poll's, if recent, else `now`.
fn press_point(now: (f64, f64)) -> (f64, f64) {
    match *PRESSED_AT.lock().unwrap() {
        Some((p, at)) if at.elapsed() < Duration::from_millis(1500) => p,
        _ => now,
    }
}

pub fn anchor() -> Anchor {
    *ANCHOR.lock().unwrap()
}

fn set_anchor(app: &AppHandle, a: Anchor) {
    {
        let mut now = ANCHOR.lock().unwrap();
        if *now == a {
            return;
        }
        *now = a;
    }
    crate::log::line(format!("island: grows from {:?}/{:?}", a.h, a.v).to_lowercase());
    let _ = app.emit_to(WINDOW_LABEL, "island-anchor", a);
}

pub fn folded() -> (f64, f64) {
    *FOLDED.lock().unwrap()
}

/// The page's folded pill size (it changes with the minis).
pub fn set_folded(w: f64, h: f64) {
    if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
        *FOLDED.lock().unwrap() = (w.min(PANEL_W), h.min(PANEL_H));
    }
}

/// A display's work area (the screen less the taskbar), physical.
fn area_of(m: &Monitor) -> Area {
    let wa = m.work_area();
    let (w, h) = (wa.size.width as f64, wa.size.height as f64);
    // Some systems report no work area: the whole display then.
    if w < 1.0 || h < 1.0 {
        let (p, s) = (m.position(), m.size());
        return Area { x: p.x as f64, y: p.y as f64, w: s.width as f64, h: s.height as f64, scale: m.scale_factor() };
    }
    Area { x: wa.position.x as f64, y: wa.position.y as f64, w, h, scale: m.scale_factor() }
}

/// The moved pill: its display (the remembered one, or the island's usual one
/// when that display is gone), that display's work area and the pill's
/// centre there, clamped on screen. None for Classic or a pill at the top
/// centre (never moved, or sent back).
fn pill_spot(app: &AppHandle) -> Option<(Monitor, Area, (f64, f64))> {
    let shared = app.try_state::<crate::Shared>()?;
    let (pill, pos, screen) = {
        let s = shared.settings.lock().unwrap();
        (s.island_shape == "pill", s.island_position.clone(), s.screen.clone())
    };
    let pos = pos.filter(|_| pill)?;
    let monitors = app.available_monitors().ok()?;
    let ids: Vec<DisplayId> = monitors.iter().map(describe).collect();
    let m = match pick_display(&pos.display, &ids) {
        Some(i) => monitors[i].clone(),
        None => target_monitor(app, &screen)?,
    };
    let area = area_of(&m);
    let c = pill_place::from_fractions((pos.x, pos.y), folded(), &area);
    Some((m, area, c))
}

/// The window for a moved pill: the size the page asked for, placed so the
/// pill's fixed side stays put and the island grows away from the edges.
fn pill_bounds(app: &AppHandle, m: &Monitor, area: &Area, c: (f64, f64)) -> (i32, i32, u32, u32) {
    let scale = m.scale_factor();
    let max_h = island_max_h(area.h / scale);
    let (lw, lh) = fitted_size(*FIT.lock().unwrap());
    let pw = (lw * scale).round().max(1.0) as u32;
    let ph = (lh.min(max_h) * scale).round().max(1.0) as u32;
    let folded = folded();
    let anchor = pill_place::anchor_for(c, folded, area, (PANEL_W, max_h));
    set_anchor(app, anchor);
    let (x, y) = pill_place::window_origin(c, folded, anchor, (pw as f64, ph as f64), area);
    (x, y, pw, ph)
}

/// The pill's centre now (physical): where it was moved to, or the top centre.
fn pill_centre(app: &AppHandle) -> Option<(f64, f64)> {
    if let Some((_, _, c)) = pill_spot(app) {
        return Some(c);
    }
    let screen = app.try_state::<crate::Shared>()?.settings.lock().unwrap().screen.clone();
    let m = target_monitor(app, &screen)?;
    let scale = m.scale_factor();
    let (mp, ms) = (*m.position(), *m.size());
    let fraction = app.try_state::<crate::Shared>()?.settings.lock().unwrap().island_x;
    let panel = (PANEL_W * scale).round() as i32;
    // The window's centre (island_left centres it under the panel's place).
    let w = (folded().0 * scale).round() as i32;
    let left = island_left(ms.width as i32, panel, w, fraction);
    Some((mp.x as f64 + left as f64 + w as f64 / 2.0, mp.y as f64 + (pill_place::EDGE_GAP + folded().1 / 2.0) * scale))
}

/// The native pill's place (Rust UI stage 1): its centre now (physical) and
/// the work area it is on (x, y, w, h, physical) with that display's scale.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn native_spot(app: &AppHandle) -> Option<((f64, f64), (f64, f64, f64, f64), f64)> {
    let c = pill_centre(app)?;
    let monitors = app.available_monitors().ok()?;
    let areas: Vec<Area> = monitors.iter().map(area_of).collect();
    let a = areas.get(pill_place::area_at(&areas, c)?)?;
    Some((c, (a.x, a.y, a.w, a.h), a.scale))
}

/// Puts the pill's centre at `c` on display `i` and moves the window there;
/// `save` writes it to the settings file (a drag's end, a nudge).
fn put_pill(app: &AppHandle, monitors: &[Monitor], i: usize, c: (f64, f64), save: bool) {
    let Some(shared) = app.try_state::<crate::Shared>() else { return };
    let area = area_of(&monitors[i]);
    let (fx, fy) = pill_place::to_fractions(c, &area);
    let settings = {
        let mut s = shared.settings.lock().unwrap();
        s.island_position = Some(crate::settings::IslandPosition { display: describe(&monitors[i]).key(), x: fx, y: fy });
        s.clone()
    };
    if !shared.gate.collapsed.load(Ordering::Relaxed) {
        if let Some(win) = window(app) {
            let (x, y, w, h) = bounds(app, &monitors[i], false);
            platform::set_bounds(&win, x, y, w, h);
            crate::glass::refit(app);
        }
    }
    if save {
        crate::log::line(format!("island: pill moved to {:.3},{:.3} on {}", fx, fy, describe(&monitors[i]).key()));
        if let Err(err) = crate::settings::save(&settings) {
            crate::log::line(format!("could not save settings: {err}"));
        }
    }
}

/// Dragging the folded pill (the page sends "start", "move" and "end" once
/// past its drag threshold). The cursor is read here, in physical pixels, so
/// a drag across displays of different scale stays under it; without a
/// cursor to read (Linux) the page's screen position is used. `free` (Alt):
/// no snapping.
pub fn drag(app: &AppHandle, phase: &str, free: bool, page: (f64, f64)) {
    let cursor = cursor_physical().unwrap_or_else(|| {
        let s = window(app).and_then(|w| w.scale_factor().ok()).unwrap_or(1.0);
        (page.0 * s, page.1 * s)
    });
    if phase == "start" {
        let pressed = press_point(cursor);
        *DRAG.lock().unwrap() = pill_centre(app).map(|c| (c, pressed));
        return;
    }
    let Some((c0, k0)) = *DRAG.lock().unwrap() else { return };
    if phase == "end" {
        *DRAG.lock().unwrap() = None;
    }
    let Ok(monitors) = app.available_monitors() else { return };
    let areas: Vec<Area> = monitors.iter().map(area_of).collect();
    let Some(i) = pill_place::area_at(&areas, cursor) else { return };
    let c = pill_place::snap((c0.0 + cursor.0 - k0.0, c0.1 + cursor.1 - k0.1), folded(), &areas[i], free);
    // Dropped at the top centre of the island's usual display: home again,
    // exactly where "Move to top centre" puts it.
    if phase == "end" && pill_place::at_top_centre(c, folded(), &areas[i]) {
        let screen = app.try_state::<crate::Shared>().map(|s| s.settings.lock().unwrap().screen.clone()).unwrap_or_default();
        if target_monitor(app, &screen).is_some_and(|m| describe(&m) == describe(&monitors[i])) {
            pill_home(app);
            return;
        }
    }
    put_pill(app, &monitors, i, c, phase == "end");
}

/// The arrow keys move the pill `dx`, `dy` logical px (clamped on screen, no
/// snapping: a snap would pull a small step back).
pub fn nudge(app: &AppHandle, dx: f64, dy: f64) {
    let Some(c) = pill_centre(app) else { return };
    let Ok(monitors) = app.available_monitors() else { return };
    let areas: Vec<Area> = monitors.iter().map(area_of).collect();
    let Some(i) = pill_place::area_at(&areas, c) else { return };
    let s = areas[i].scale;
    let c = pill_place::clamp((c.0 + dx * s, c.1 + dy * s), folded(), &areas[i]);
    put_pill(app, &monitors, i, c, true);
}

/// Double-click or "Move to top centre": back where it started.
pub fn pill_home(app: &AppHandle) {
    let Some(shared) = app.try_state::<crate::Shared>() else { return };
    let (settings, screen) = {
        let mut s = shared.settings.lock().unwrap();
        if s.island_position.is_none() && s.island_x == 0.5 {
            return;
        }
        s.island_position = None;
        s.island_x = 0.5;
        (s.clone(), s.screen.clone())
    };
    let collapsed = shared.gate.collapsed.load(Ordering::Relaxed);
    apply_geometry(app, &screen, collapsed);
    crate::log::line("island: pill back at the top centre");
    if let Err(err) = crate::settings::save(&settings) {
        crate::log::line(format!("could not save settings: {err}"));
    }
}

// ── Out of the way for a while ("Hide for 1 hour", "Hide until I call Groovy") ──

/// Set while the island is hidden away; the number tells a stale timer apart.
static AWAY: Mutex<Option<u64>> = Mutex::new(None);
static AWAY_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Hides the island window and parks the cursor poll (nothing runs); back
/// after `minutes`, or when Groovy is called (the page asks: wake word,
/// shortcut, tray, a notice that opens it).
pub fn go_away(app: &AppHandle, minutes: Option<u64>) {
    let n = AWAY_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
    *AWAY.lock().unwrap() = Some(n);
    if let Some(shared) = app.try_state::<crate::Shared>() {
        shared.gate.set_active(false);
    }
    if let Some(win) = window(app) {
        let _ = win.hide();
    }
    #[cfg(windows)]
    crate::native_island::away(app, true);
    crate::log::line(format!("island: hidden {}", minutes.map_or("until called".to_string(), |m| format!("for {m} min"))));
    let _ = app.emit_to(WINDOW_LABEL, "island-away", minutes);
    if let Some(m) = minutes {
        let app = app.clone();
        // One sleeping thread, no polling; a newer hide or an earlier return makes it a no-op.
        let _ = std::thread::Builder::new().name("groovy-island-away".into()).spawn(move || {
            std::thread::sleep(Duration::from_secs(m * 60));
            if *AWAY.lock().unwrap() == Some(n) {
                come_back(&app);
            }
        });
    }
}

/// The island shows again (where it was).
pub fn come_back(app: &AppHandle) {
    if AWAY.lock().unwrap().take().is_none() {
        return;
    }
    if let Some(win) = window(app) {
        let _ = win.show();
    }
    #[cfg(windows)]
    crate::native_island::away(app, false);
    if let Some(shared) = app.try_state::<crate::Shared>() {
        shared.gate.set_active(!shared.gate.collapsed.load(Ordering::Relaxed));
    }
    crate::log::line("island: back");
    let _ = app.emit_to(WINDOW_LABEL, "island-back", ());
}

/// The display the island is on: the moved pill's, else the chosen one.
fn island_monitor(app: &AppHandle, pref: &str, collapsed: bool) -> Option<Monitor> {
    if !collapsed {
        if let Some((m, _, _)) = pill_spot(app) {
            return Some(m);
        }
    }
    target_monitor(app, pref)
}

/// The page asks for the window to be the island's size: grown before the
/// island grows, shrunk after it has shrunk. Moved and sized in one step.
pub fn fit(app: &AppHandle, width: f64, height: f64) {
    let size = fitted_size(Some((width, height)));
    {
        let mut fit = FIT.lock().unwrap();
        if *fit == Some(size) {
            return;
        }
        *fit = Some(size);
    }
    let Some(shared) = app.try_state::<crate::Shared>() else { return };
    if shared.gate.collapsed.load(Ordering::Relaxed) {
        return;
    }
    let pref = shared.settings.lock().unwrap().screen.clone();
    let (Some(win), Some(m)) = (window(app), island_monitor(app, &pref, false)) else { return };
    let (x, y, w, h) = bounds(app, &m, false);
    platform::set_bounds(&win, x, y, w, h);
    crate::glass::refit(app);
}

/// Places and sizes the window. `collapsed` picks the wake strip instead of the island.
pub fn apply_geometry(app: &AppHandle, pref: &str, collapsed: bool) {
    let Some(win) = window(app) else { return };
    let Some(m) = island_monitor(app, pref, collapsed) else { return };

    let scale = m.scale_factor();
    let ms = *m.size();
    let (x, y, pw, ph) = bounds(app, &m, collapsed);

    // GTK never sizes a non-resizable window below its natural size (200 px
    // here), so on Linux the 6 px wake strip would stay a 200 px block. tao
    // re-applies the config's `resizable: false` after the first configure, so
    // this is asked every time, just before the resize. Undecorated, the window
    // still offers the user nothing to resize it by. (Found by @YossiYad, #44.)
    #[cfg(target_os = "linux")]
    let _ = win.set_resizable(true);
    let _ = win.set_size(PhysicalSize::new(pw, ph));
    let _ = win.set_position(PhysicalPosition::new(x, y));
    let (lx, ly) = logical_origin(&m);
    platform::pin_to_monitor(&win, lx, ly);
    // Moving across displays can rescale the window: re-assert the physical size.
    let _ = win.set_size(PhysicalSize::new(pw, ph));
    let _ = win.set_always_on_top(true);

    // On Windows, moving across displays or waking from the strip can clamp or lag
    // the resize. If the physical inner size differs from what was requested, retry once.
    if let Ok(got) = win.inner_size() {
        if got.width != pw || got.height != ph {
            crate::log::line(format!(
                "window size mismatch: wanted {pw}x{ph}, got {}x{} (scale {scale}, monitor {}x{})",
                got.width, got.height, ms.width, ms.height
            ));
            let _ = win.set_size(PhysicalSize::new(pw, ph));
            let _ = win.set_position(PhysicalPosition::new(x, y));
        }
    }
}

/// Position, size, work area and scale of every display. Any change here
/// means the island has to be placed again (a moved pill can be on any of
/// them, and its remembered place is fitted to the new layout).
fn current_screen_key(app: &AppHandle) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    let monitors = app.available_monitors().ok()?;
    if monitors.is_empty() {
        return None;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for m in &monitors {
        let (p, s, wa) = (m.position(), m.size(), m.work_area());
        (p.x, p.y, s.width, s.height, wa.position.x, wa.position.y, wa.size.width, wa.size.height, m.scale_factor().to_bits()).hash(&mut h);
    }
    Some(h.finish())
}

/// How far outside the island's window the cursor counts as far away.
const FAR_MARGIN: f64 = 150.0;

/// The cursor (window-logical) is well clear of the window of `size`.
pub(crate) fn cursor_far(x: f64, y: f64, size: (f64, f64)) -> bool {
    x < -FAR_MARGIN || y < -FAR_MARGIN || x > size.0 + FAR_MARGIN || y > size.1 + FAR_MARGIN
}

/// Emits `cursor` (window-logical coordinates) at ~60 Hz while the island is
/// visible. Parked on a condvar the rest of the time.
pub fn spawn_cursor_poll(app: AppHandle, gate: Arc<PollGate>) {
    std::thread::spawn(move || {
        let mut was_down = false;
        let mut pressed_outside = false;
        // A press anywhere but on the island (round 3C: quick settings and the
        // panels close on a click away without taking keyboard focus).
        let mut was_pressed = false;
        // Remembered across wakes so a display change while hidden is noticed the
        // moment the island comes back.
        let mut last_screen: Option<u64> = None;
        // Without a cursor to read (Linux) the loop only watches the display
        // layout, and twice a second is plenty for that: waking at 60 Hz just to
        // find no cursor costs CPU for nothing.
        let (period, screen_every) = if platform::CURSOR_POLL { (16, 120) } else { (500, 4) };
        loop {
            gate.wait_until_active();
            gate.geometry_changed();
            let mut last = (f64::MIN, f64::MIN);
            let mut ticks: u32 = 0;
            let mut wait = period;
            while gate.is_active() {
                std::thread::sleep(Duration::from_millis(wait));

                // Monitors get plugged in, unplugged, rearranged and rescaled, and
                // an island pinned to coordinates that no longer exist is an island
                // nobody can reach. Checked about twice a second — the cursor poll
                // is already running, so this costs one monitor query.
                ticks = ticks.wrapping_add(1);
                if ticks % screen_every == 0 {
                    let now = current_screen_key(&app);
                    if now.is_some() && now != last_screen {
                        let first = last_screen.is_none();
                        last_screen = now;
                        if !first {
                            crate::log::line("display layout changed — repositioning".to_string());
                            let _ = app.emit_to(WINDOW_LABEL, "screen-changed", ());
                        }
                    }
                }

                let Some(win) = window(&app) else { continue };
                let Some((cx, cy)) = cursor_physical() else { continue };
                let known = *gate.geom.lock().unwrap();
                let geom = match known {
                    Some(g) => g,
                    None => {
                        let Ok(origin) = win.outer_position() else { continue };
                        let scale = win.scale_factor().unwrap_or(1.0);
                        let size = match win.inner_size() {
                            Ok(s) => (s.width as f64 / scale, s.height as f64 / scale),
                            Err(_) => (PANEL_W, PANEL_H),
                        };
                        let g = Geom { origin: (origin.x, origin.y), scale, size };
                        *gate.geom.lock().unwrap() = Some(g);
                        g
                    }
                };
                let (scale, size) = (geom.scale, geom.size);
                let x = (cx - geom.origin.0 as f64) / scale;
                let y = (cy - geom.origin.1 as f64) / scale;
                let pressed = left_button_down();
                // Far from the island with no button held, nothing needs 60 Hz:
                // a third of the wake-ups (round 3F item 4), still quick enough
                // to catch a click away.
                wait = if !pressed && cursor_far(x, y, size) { period * 3 } else { period };
                if pressed && !was_pressed {
                    *PRESSED_AT.lock().unwrap() = Some(((cx, cy), std::time::Instant::now()));
                    let r = *gate.rect.lock().unwrap();
                    let on = r.hit(x, y, 0.0);
                    if !on {
                        let _ = win.emit("click-outside", ());
                    }
                }
                was_pressed = pressed;
                if (x - last.0).abs() < 1.0 && (y - last.1).abs() < 1.0 {
                    continue;
                }
                last = (x, y);

                // Click-through: the window only takes the mouse over the island
                // shape. A small entry margin means the flag is already off by the
                // time a moving cursor reaches a button.
                let r = *gate.rect.lock().unwrap();
                let on_island = r.hit(x, y, HIT_MARGIN);

                // A file being dragged has to be able to find us. WS_EX_TRANSPARENT
                // — what click-through is on Windows — hides the window from
                // WindowFromPoint, so OLE finds no drop target and shows the "no
                // drop" cursor. macOS has no such problem: AppKit delivers drags to
                // registered destinations whatever ignoresMouseEvents says. So while
                // a button is held anywhere over the panel, the whole panel takes
                // the mouse, which also makes the drop zone as forgiving as the Mac's.
                // A press may be the start of a drag: make sure the drop target is
                // ours before the file arrives.
                let down = left_button_down();
                let inside = x >= 0.0 && x <= size.0 && y >= 0.0 && y <= size.1;
                if down && !was_down {
                    // Where the press started: a click on whatever sits under the
                    // empty part of the panel (a browser tab) must go through to
                    // it, not be caught halfway by the panel.
                    pressed_outside = !inside;
                    if pressed_outside {
                        let handle = app.clone();
                        let _ = app.run_on_main_thread(move || platform::unblock_webview_drops(&handle));
                    }
                }
                was_down = down;

                // Only something dragged in from elsewhere (a file) makes the
                // whole panel take the mouse.
                let dragging = down && pressed_outside && inside;

                let accept = on_island || dragging;
                if gate.ignoring.load(Ordering::Relaxed) == accept {
                    gate.ignoring.store(!accept, Ordering::Relaxed);
                    let _ = win.set_ignore_cursor_events(!accept);
                }

                let _ = win.emit("cursor", CursorPayload { x, y });
            }
        }
    });
}

/// Re-applies click-through after the window or the island changed shape.
///
/// With the cursor poll (Windows) the window takes the mouse again and the next
/// tick decides from the cursor. Without it (Linux) the input region is set to
/// the island itself, or to the whole wake strip while collapsed.
pub fn refresh_click_through(app: &AppHandle, gate: &PollGate) {
    if platform::CURSOR_POLL {
        set_ignore_cursor(app, false);
        gate.forget_ignore_state();
        return;
    }
    let Some(win) = window(app) else { return };
    let region = if gate.collapsed.load(Ordering::Relaxed) {
        // The wake strip itself, never "the whole window": if the window ever
        // fails to shrink to the strip, the rest of it must not swallow clicks
        // meant for whatever sits under the top of the screen.
        Some((0.0, 0.0, STRIP_W, STRIP_H))
    } else {
        let r = *gate.rect.lock().unwrap();
        if r.w <= 0.0 {
            // Nothing drawn yet: nothing takes the mouse.
            Some((0.0, 0.0, 0.0, 0.0))
        } else {
            let m = if r.pill.is_some() { PILL_HIT_MARGIN } else { HIT_MARGIN };
            let x0 = (r.x - m).max(0.0);
            let y0 = (r.y - m).max(0.0);
            let x1 = r.x + r.w + m;
            let y1 = r.y + r.h + m;
            Some((x0, y0, x1 - x0, y1 - y0))
        }
    };
    platform::set_input_region(&win, region);
}

pub fn set_ignore_cursor(app: &AppHandle, ignore: bool) {
    if let Some(win) = window(app) {
        let _ = win.set_ignore_cursor_events(ignore);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pill_takes_the_mouse_only_on_its_squircle_and_a_small_margin() {
        // The folded pill: 112 x 34, 6 px under the top edge, centred in its window.
        let pill = IslandRect { x: 0.0, y: 6.0, w: 112.0, h: 34.0, pill: Some((28.0, 17.0)) };
        assert!(pill.hit(56.0, 23.0, HIT_MARGIN), "its middle");
        assert!(pill.hit(56.0, 0.0, HIT_MARGIN), "the gap above it, against the screen's edge");
        assert!(!pill.hit(0.5, 6.5, 0.0), "the box's corner, outside the curve: a click goes through");
        assert!(!pill.hit(3.0, 9.0, 0.0), "still outside, well into the corner's box");
        assert!(!pill.hit(56.0, 46.5, HIT_MARGIN), "Classic's 14 px margin would take this; the pill's 6 doesn't");
        assert!(!pill.hit(-8.0, 23.0, HIT_MARGIN), "beside it");
        // Classic keeps its rectangle and 14 px margin.
        let classic = IslandRect { x: 216.0, y: 0.0, w: 288.0, h: 32.0, pill: None };
        assert!(classic.hit(216.0, 0.0, 0.0), "its square top corner");
        assert!(classic.hit(205.0, 44.0, HIT_MARGIN));
        assert!(!classic.hit(205.0, 44.0, 0.0));
        // Open, the pill is the panel's size with squircle corners.
        let open = IslandRect { x: 40.0, y: 6.0, w: 640.0, h: 236.0, pill: Some((32.0, 32.0)) };
        assert!(open.hit(360.0, 200.0, 0.0));
        assert!(!open.hit(40.5, 241.5, 0.0), "its bottom-left box corner");
        assert!(!IslandRect::default().hit(0.0, 0.0, HIT_MARGIN), "nothing drawn: nothing takes the mouse");
    }

    #[test]
    fn the_cursor_is_far_only_well_clear_of_the_window() {
        let size = (700.0, 300.0);
        assert!(!cursor_far(350.0, 150.0, size), "over the island");
        assert!(!cursor_far(-100.0, 400.0, size), "close below and beside it");
        assert!(cursor_far(350.0, 451.0, size));
        assert!(cursor_far(-151.0, 0.0, size));
    }
}
