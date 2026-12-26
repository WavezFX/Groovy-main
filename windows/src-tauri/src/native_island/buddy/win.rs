// Groovy on the desktop's own window, native (Windows): a layered, top-most,
// never-activated popup the size of the web one (desktop::SIZE logical px),
// drawn by engine.rs through Direct2D into a DIB and handed to Windows with
// UpdateLayeredWindow (per-pixel alpha). Port of src/desktop/main.ts: his
// frames (30 a second awake, 4 asleep, none hidden, resting — Game Mode, a
// full-screen app, battery saver — or still with Windows' animation effects
// off), dozing off and waking, his eyes on the cursor, a click (a poke, once
// it isn't a double click), a double click (home), a drag (handed to
// desktop.rs's poll, as on the web), the right-click menu.
//
// Made on the main thread; desktop.rs moves, shows and hides it from its own
// threads through the HWND (SetWindowPos and friends are fine across threads).

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering};
use std::time::Instant;

use windows::core::{s as cstr, w};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{DeleteDC, DeleteObject, GetDC, ReleaseDC, HBITMAP, HDC, HGDIOBJ};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, GetCursorPos, GetWindowLongPtrW, GetWindowRect, KillTimer,
    LoadCursorW, PostMessageW, RegisterClassW, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TrackPopupMenuEx,
    UpdateLayeredWindow, CS_DBLCLKS, GWL_EXSTYLE, HWND_TOPMOST, IDC_ARROW, MA_NOACTIVATE, MF_SEPARATOR, MF_STRING, SWP_NOACTIVATE, SWP_NOSIZE,
    SW_HIDE, SW_SHOWNOACTIVATE, TPM_RETURNCMD, TPM_RIGHTBUTTON, ULW_ALPHA, WM_APP, WM_GETOBJECT, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};

use super::d2d::D2d;
use super::engine::{Engine, Out};
use super::logic::{self, DOUBLE_CLICK_MS, DRAG_THRESHOLD, PANEL_SIZE};
use super::paint::{Ctx, Mat, Paint, Path, Rgba};

/// What he shows (desktop-logic.ts's DesktopSnapshot, the parts drawn natively).
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub state: String,
    pub look: String,
    pub stage: u32,
    pub paused: bool,
    pub dancing: bool,
    /// What he wears, one per slot (outfits.rs combine): the first, then the rest.
    pub worn: Vec<String>,
    /// The user's own colours.
    pub appearance: super::engine::Appearance,
}

impl Default for Snapshot {
    fn default() -> Self {
        Snapshot { state: "idle".into(), look: "night".into(), stage: 0, paused: false, dancing: false, worn: vec![], appearance: Default::default() }
    }
}

/// Dresses the engine as the snapshot says (desktop/main.ts: setOutfit, setSkin, setStage, layers, appearance).
fn dress(e: &mut super::engine::Engine, snap: &Snapshot, animated: bool) {
    e.set_appearance(snap.appearance);
    e.set_outfit(snap.worn.first().map_or("none", String::as_str), animated);
    e.set_look(&snap.look, snap.stage, animated);
    e.layers = snap.worn.iter().skip(1).cloned().collect();
}

pub enum Input {
    /// Three pokes: dizzy.
    Dizzy,
    /// Double-click (or the screen reader's Home): fly home.
    Home,
    /// Pressed on him and moved: desktop.rs carries him.
    DragBegin,
    /// Asleep or awake: desktop.rs stops or starts its cursor poll.
    Asleep(bool),
    Menu(String),
    Sound(&'static str),
}

pub struct Config {
    pub menu: Vec<(String, String)>,
    pub resting: fn() -> bool,
    pub on_input: Rc<dyn Fn(Input)>,
}

const TIMER_FRAME: usize = 1;
const TIMER_POKE: usize = 2;
const AWAKE_MS: u32 = 1000 / 30;
const ASLEEP_MS: u32 = 250;
/// The draw width inside the window (main.ts DRAW_W) and its side margin.
const DRAW_W: f32 = PANEL_SIZE * 0.8;
const SIDE: f32 = (PANEL_SIZE - DRAW_W) / 2.0;
const WM_A11Y: u32 = WM_APP + 41;

struct State {
    hwnd: HWND,
    cfg: Config,
    d2d: D2d,
    dc: HDC,
    bitmap: HBITMAP,
    px: u32,
    scale: f32,
    engine: Engine,
    epoch: Instant,
    snap: Snapshot,
    visible: bool,
    asleep: bool,
    lite: bool,
    last_agent_active: f64,
    cursor: Option<(f32, f32)>,
    last_draw: f64,
    timer: Option<u32>,
    press: Option<(f32, f32)>,
    dragging: bool,
    frames: u64,
    adapter: Option<accesskit_windows::Adapter>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// His window, for desktop.rs's threads (0: none).
static HWND_RAW: AtomicIsize = AtomicIsize::new(0);
static FRAMES: AtomicU64 = AtomicU64::new(0);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

fn now(s: &State) -> f64 {
    s.epoch.elapsed().as_secs_f64()
}

pub fn exists() -> bool {
    HWND_RAW.load(Ordering::SeqCst) != 0
}

fn raw() -> Option<HWND> {
    match HWND_RAW.load(Ordering::SeqCst) {
        0 => None,
        h => Some(HWND(h as *mut _)),
    }
}

/// Frames drawn since he was made (the CI's quiet check).
pub fn frames() -> u64 {
    FRAMES.load(Ordering::SeqCst)
}

// ── From any thread ──────────────────────────────────────────────────────────

pub fn set_position(x: i32, y: i32) {
    if let Some(h) = raw() {
        unsafe {
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

pub fn position() -> Option<(i32, i32)> {
    let h = raw()?;
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).ok()? };
    Some((r.left, r.top))
}

pub fn scale() -> f64 {
    raw().map_or(1.0, |h| dpi(h) as f64 / 96.0).max(1.0)
}

/// GetDpiForWindow, looked up at run time (Windows 10 1607 and later; 96 before).
fn dpi(h: HWND) -> u32 {
    unsafe {
        let Ok(user) = LoadLibraryW(w!("user32.dll")) else { return 96 };
        let Some(f) = GetProcAddress(user, cstr!("GetDpiForWindow")) else { return 96 };
        let f: unsafe extern "system" fn(HWND) -> u32 = std::mem::transmute(f);
        f(h).max(96)
    }
}

/// His pixels follow the display he is on (WM_DPICHANGED): a new DIB and size.
fn rescale(s: &mut State, dpi: u32) {
    let scale = (dpi.max(96) as f32 / 96.0).max(1.0);
    let px = (PANEL_SIZE * scale).round() as u32;
    if px == s.px {
        return;
    }
    let Some((dc, bitmap, _)) = (unsafe { crate::native_island::win::section(px, px) }) else { return };
    unsafe {
        let _ = DeleteObject(HGDIOBJ(s.bitmap.0));
        let _ = DeleteDC(s.dc);
        let _ = SetWindowPos(s.hwnd, Some(HWND_TOPMOST), 0, 0, px as i32, px as i32, SWP_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE);
    }
    (s.dc, s.bitmap, s.px, s.scale) = (dc, bitmap, px, scale);
    render(s);
}

pub fn show_window(on: bool) {
    if let Some(h) = raw() {
        unsafe {
            let _ = ShowWindow(h, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
}

/// Clicks pass through to what is under him (set_ignore_cursor_events).
pub fn set_click_through(on: bool) {
    if let Some(h) = raw() {
        unsafe {
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let next = if on { ex | WS_EX_TRANSPARENT.0 as isize } else { ex & !(WS_EX_TRANSPARENT.0 as isize) };
            if next != ex {
                SetWindowLongPtrW(h, GWL_EXSTYLE, next);
            }
        }
    }
}

// ── Main thread ──────────────────────────────────────────────────────────────

/// Makes his window, hidden. False when Windows said no.
pub fn create(cfg: Config) -> bool {
    if STATE.with(|s| s.borrow().is_some()) {
        return true;
    }
    let Some(d2d) = D2d::new() else { return false };
    unsafe {
        let class = w!("GroovyNativeDesktop");
        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            class,
            w!("Groovy"),
            WS_POPUP,
            -32000,
            -32000,
            PANEL_SIZE as i32,
            PANEL_SIZE as i32,
            None,
            None,
            None,
            None,
        ) else {
            return false;
        };
        let scale = (dpi(hwnd) as f32 / 96.0).max(1.0f32);
        let px = (PANEL_SIZE * scale).round() as u32;
        let Some((dc, bitmap, _bits)) = crate::native_island::win::section(px, px) else {
            let _ = DestroyWindow(hwnd);
            return false;
        };
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, px as i32, px as i32, SWP_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE);
        let lite = !crate::native_island::win::animations_on();
        let epoch = Instant::now();
        let mut engine = Engine::new(0.0, epoch.elapsed().as_nanos() as u64 ^ 0x9e37_79b9);
        engine.lite = lite;
        engine.set_state("idle", true);
        let adapter = Some(accesskit_windows::Adapter::new(accesskit_windows::HWND(hwnd.0), false, Actions(hwnd.0 as isize)));
        HWND_RAW.store(hwnd.0 as isize, Ordering::SeqCst);
        STATE.with(|s| {
            *s.borrow_mut() = Some(State {
                hwnd,
                cfg,
                d2d,
                dc,
                bitmap,
                px,
                scale,
                engine,
                epoch,
                snap: Snapshot::default(),
                visible: false,
                asleep: false,
                lite,
                last_agent_active: 0.0,
                cursor: None,
                last_draw: 0.0,
                timer: None,
                press: None,
                dragging: false,
                frames: 0,
                adapter,
            })
        });
        crate::log::line(format!("desktop Groovy: native window made ({px} px, Direct2D, no WebView2)"));
        true
    }
}

pub fn destroy() {
    let Some(s) = STATE.with(|s| s.borrow_mut().take()) else { return };
    HWND_RAW.store(0, Ordering::SeqCst);
    crate::log::line(format!("desktop Groovy: native window drew {} frames ({} since start)", s.frames, frames()));
    unsafe {
        let _ = DestroyWindow(s.hwnd);
        let _ = DeleteObject(HGDIOBJ(s.bitmap.0));
        let _ = DeleteDC(s.dc);
    }
    crate::log::line("desktop Groovy: native window closed".to_string());
}

/// On screen or not: he draws only while he is.
pub fn set_visible(on: bool) {
    with(|s| {
        s.visible = on;
        if on {
            let t = now(s);
            s.last_agent_active = t;
            s.asleep = false;
            let snap = s.snap.clone();
            dress(&mut s.engine, &snap, false);
            s.engine.set_state(&snap.state, true);
            schedule(s, 0);
        } else {
            s.press = None;
            s.dragging = false;
            stop(s);
        }
    });
}

pub fn snapshot(snap: Snapshot) {
    with(|s| {
        if s.snap == snap {
            return;
        }
        if s.snap.state != snap.state {
            crate::log::line(format!("desktop Groovy: shows {} (was {}, frames {})", snap.state, s.snap.state, s.frames));
        }
        if s.snap.worn != snap.worn || s.snap.appearance != snap.appearance || s.snap.look != snap.look || s.snap.stage != snap.stage {
            let a = &snap.appearance;
            let set = [a.body, a.body2, a.glow, a.eyes].iter().filter(|c| c.is_some()).count();
            crate::log::line(format!("desktop Groovy: wears [{}], look {} at stage {}, {set} colour(s) of the user's", snap.worn.join(", "), snap.look, snap.stage));
        }
        s.snap = snap.clone();
        let t = now(s);
        if logic::agent_active(&snap.state) {
            s.last_agent_active = t;
        }
        s.engine.update(t, 0.0);
        let visible = s.visible;
        dress(&mut s.engine, &snap, visible);
        if !s.asleep {
            s.engine.set_state(&snap.state, false);
        }
        update_sleep(s);
        schedule(s, 0);
    });
}

pub fn emote(name: &str, duration: f32) {
    with(|s| {
        let t = now(s);
        s.last_agent_active = t;
        wake(s);
        s.engine.update(t, 0.0);
        s.engine.trigger_emote(name, duration);
        schedule(s, 0);
    });
}

/// Pointing at a mark on the screen (a unit vector), or done.
pub fn point(dir: Option<(f32, f32)>) {
    with(|s| {
        s.engine.point_at = dir;
        if dir.is_some() {
            wake(s);
            let t = now(s);
            s.engine.update(t, 0.0);
            s.engine.trigger_emote("happy", 0.6);
        }
        schedule(s, 0);
    });
}

/// The cursor in window coordinates (logical px), from desktop.rs's poll.
pub fn cursor(x: f32, y: f32) {
    with(|s| note_pointer(s, (x, y)));
}

fn note_pointer(s: &mut State, p: (f32, f32)) {
    s.cursor = Some(p);
    if s.asleep {
        wake(s);
    }
    schedule(s, 0);
}

fn wake(s: &mut State) {
    if s.asleep {
        update_sleep(s);
    }
}

fn update_sleep(s: &mut State) {
    if !s.visible {
        return;
    }
    let t = now(s);
    if s.snap.dancing && !s.snap.paused {
        s.last_agent_active = t;
    }
    let half = PANEL_SIZE / 2.0;
    let distance = s.cursor.map_or(f32::INFINITY, |(x, y)| ((x - half).powi(2) + (y - half).powi(2)).sqrt());
    let sleep = !s.dragging && (s.snap.paused || logic::should_sleep(t - s.last_agent_active, distance));
    if sleep == s.asleep {
        return;
    }
    s.asleep = sleep;
    let next = if sleep { "sleeping".to_string() } else { s.snap.state.clone() };
    s.engine.set_state(&next, false);
    (s.cfg.on_input)(Input::Asleep(sleep));
}

fn stop(s: &mut State) {
    if s.timer.take().is_some() {
        unsafe {
            let _ = KillTimer(Some(s.hwnd), TIMER_FRAME);
        }
    }
}

/// The next frame in `wait` ms at most, at the pace he is at (none when he needn't draw).
fn schedule(s: &mut State, wait: u32) {
    if !s.visible || (s.cfg.resting)() {
        stop(s);
        if s.visible && s.frames == 0 {
            // Seen at least once, even when resting.
            render(s);
        }
        return;
    }
    let pace = if s.asleep { ASLEEP_MS } else { AWAKE_MS };
    let ms = if wait == 0 { 1 } else { pace };
    if s.timer == Some(ms) {
        return;
    }
    unsafe {
        SetTimer(Some(s.hwnd), TIMER_FRAME, ms, None);
    }
    s.timer = Some(ms);
}

fn frame(s: &mut State) {
    if !s.visible {
        stop(s);
        return;
    }
    let t = now(s);
    let dt = ((t - s.last_draw) as f32).clamp(0.0, 0.05);
    s.last_draw = t;
    update_sleep(s);
    if !s.asleep {
        // The global cursor (the poll keeps it fresh while he is awake).
        let (gx, gy) = s.cursor.map_or((0.0, 0.0), |c| logic::gaze((PANEL_SIZE / 2.0, PANEL_SIZE / 2.0), c));
        s.engine.look_x = gx;
        s.engine.look_y = gy;
    }
    s.engine.dancing = s.snap.dancing && !s.asleep;
    s.engine.update(t, dt);
    for o in s.engine.take_out() {
        match o {
            Out::Dizzy => (s.cfg.on_input)(Input::Dizzy),
            Out::Sound(n) => (s.cfg.on_input)(Input::Sound(n)),
        }
    }
    render(s);
    // Still, with animation effects off, or resting: no more frames until something changes.
    let still = s.lite && !s.engine.busy();
    if still || (s.cfg.resting)() {
        stop(s);
    } else {
        let pace = if s.asleep { ASLEEP_MS } else { AWAKE_MS };
        if s.timer != Some(pace) {
            unsafe {
                SetTimer(Some(s.hwnd), TIMER_FRAME, pace, None);
            }
            s.timer = Some(pace);
        }
    }
}

fn render(s: &mut State) {
    let (px, k, asleep) = (s.px, s.scale, s.asleep);
    let engine = &s.engine;
    let ok = s.d2d.frame(s.dc, px, px, |p| {
        let mut c = Ctx::new(p, Mat([k, 0.0, 0.0, k, SIDE * k, 0.0]));
        if asleep {
            // Asleep, nothing polls the cursor: his whole little window takes
            // the mouse (alpha 1 of 255, invisible), and the first move over it wakes him.
            c.fill(&Path::rect(-SIDE, 0.0, PANEL_SIZE, PANEL_SIZE), &Paint::Solid(Rgba(0.0, 0.0, 0.0, 1.0 / 255.0)));
        }
        engine.paint(&mut c, DRAW_W, PANEL_SIZE);
    });
    if !ok {
        return;
    }
    unsafe {
        let screen = GetDC(None);
        let size = SIZE { cx: px as i32, cy: px as i32 };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let _ = UpdateLayeredWindow(s.hwnd, Some(screen), None, Some(&size), Some(s.dc), Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA);
        ReleaseDC(None, screen);
    }
    s.frames += 1;
    FRAMES.fetch_add(1, Ordering::SeqCst);
}

fn local(s: &State, lparam: LPARAM) -> (f32, f32) {
    let x = (lparam.0 & 0xffff) as i16 as f32;
    let y = ((lparam.0 >> 16) & 0xffff) as i16 as f32;
    (x / s.scale, y / s.scale)
}

fn over_body(p: (f32, f32)) -> bool {
    let half = PANEL_SIZE / 2.0;
    ((p.0 - half).powi(2) + (p.1 - half).powi(2)).sqrt() <= PANEL_SIZE * 0.24
}

/// CI (the native tour): `n` pokes at once, as clicks on him would.
#[cfg(feature = "ci")]
pub fn ci_poke(n: usize) {
    for _ in 0..n {
        with(poke);
    }
}

fn poke(s: &mut State) {
    let t = now(s);
    s.last_agent_active = t;
    wake(s);
    s.engine.update(t, 0.0);
    s.engine.slap();
    schedule(s, 0);
}

unsafe fn menu(hwnd: HWND, items: &[(String, String)]) -> Option<String> {
    let m = CreatePopupMenu().ok()?;
    let mut wide: Vec<Vec<u16>> = Vec::new();
    for (i, (id, label)) in items.iter().enumerate() {
        if id.is_empty() {
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        } else {
            wide.push(label.encode_utf16().chain(std::iter::once(0)).collect());
            let _ = AppendMenuW(m, MF_STRING, i + 1, windows::core::PCWSTR(wide.last().unwrap().as_ptr()));
        }
    }
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let _ = SetForegroundWindow(hwnd);
    let picked = TrackPopupMenuEx(m, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, p.x, p.y, hwnd, None).0 as usize;
    let _ = DestroyMenu(m);
    (picked > 0).then(|| items.get(picked - 1).map(|(id, _)| id.clone())).flatten()
}

struct Actions(isize);

impl accesskit::ActionHandler for Actions {
    fn do_action(&mut self, r: accesskit::ActionRequest) {
        if r.action != accesskit::Action::Click {
            return;
        }
        let which = if r.target_node == logic::A11Y_HOME { 2 } else { 1 };
        unsafe {
            let _ = PostMessageW(Some(HWND(self.0 as _)), WM_A11Y, WPARAM(which), LPARAM(0));
        }
    }
}

struct Initial(Option<accesskit::TreeUpdate>);

impl accesskit::ActivationHandler for Initial {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        self.0.take()
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let mut input: Option<Input> = None;
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        // WM_DPICHANGED: moved to a display with another scale.
        0x02E0 => {
            with(|s| rescale(s, (wparam.0 & 0xffff) as u32));
        }
        WM_TIMER => {
            if wparam.0 == TIMER_FRAME {
                with(frame);
            } else if wparam.0 == TIMER_POKE {
                let _ = KillTimer(Some(hwnd), TIMER_POKE);
                with(poke);
            }
        }
        WM_LBUTTONDOWN => {
            with(|s| {
                let p = local(s, lparam);
                if over_body(p) {
                    s.press = Some(p);
                    s.dragging = false;
                    SetCapture(hwnd);
                }
            });
        }
        WM_MOUSEMOVE => {
            input = with(|s| {
                let p = local(s, lparam);
                if !s.dragging {
                    note_pointer(s, p);
                }
                let press = s.press?;
                if s.dragging || ((p.0 - press.0).powi(2) + (p.1 - press.1).powi(2)).sqrt() <= DRAG_THRESHOLD {
                    return None;
                }
                s.dragging = true;
                let _ = KillTimer(Some(hwnd), TIMER_POKE);
                // desktop.rs's poll carries him from here, while the button is down.
                let _ = ReleaseCapture();
                Some(Input::DragBegin)
            })
            .flatten();
        }
        WM_LBUTTONUP => {
            with(|s| {
                let _ = ReleaseCapture();
                let pressed = s.press.take().is_some();
                let dragged = std::mem::replace(&mut s.dragging, false);
                if pressed && !dragged {
                    // A poke, once it is clear it isn't a double click.
                    SetTimer(Some(hwnd), TIMER_POKE, DOUBLE_CLICK_MS as u32, None);
                }
            });
        }
        WM_LBUTTONDBLCLK => {
            input = with(|s| {
                let _ = KillTimer(Some(hwnd), TIMER_POKE);
                over_body(local(s, lparam)).then_some(Input::Home)
            })
            .flatten();
        }
        WM_RBUTTONUP => {
            let items = with(|s| over_body(local(s, lparam)).then(|| s.cfg.menu.clone())).flatten();
            if let Some(items) = items {
                input = menu(hwnd, &items).map(Input::Menu);
            }
        }
        WM_A11Y => {
            if wparam.0 == 2 {
                input = Some(Input::Home);
            } else {
                with(poke);
            }
        }
        WM_GETOBJECT => {
            let mut initial = Initial(None);
            let answer = STATE.with(|st| {
                let mut b = st.try_borrow_mut().ok()?;
                let s = b.as_mut()?;
                let state = s.engine.state.to_string();
                initial.0 = Some(logic::a11y_tree(&state, s.px as f64));
                s.adapter.as_mut()?.handle_wm_getobject(accesskit_windows::WPARAM(wparam.0), accesskit_windows::LPARAM(lparam.0), &mut initial)
            });
            if let Some(r) = answer {
                let r: accesskit_windows::LRESULT = r.into();
                return LRESULT(r.0);
            }
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
    }
    if let Some(i) = input {
        // With the state released: the action may close the window.
        let cb = STATE.with(|st| st.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.cfg.on_input.clone())));
        if let Some(cb) = cb {
            cb(i);
        }
    }
    LRESULT(0)
}

