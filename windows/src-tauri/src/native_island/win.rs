// The native pill's window on Windows (Rust UI stage 1, "Native island (preview)").
//
// One top-most, non-activating popup, cut to the pill's squircle with a
// window region, its premultiplied pixels (draw.rs) copied in with BitBlt and
// composed by DWM with their alpha (blur-behind with an empty region, as tao
// makes its transparent windows). The frosted glass is Windows' own blur (the
// accent policy, as the web island's), clipped by the same region. Not a
// layered window: Windows' blur ignores a layered window's region and filled
// its whole rectangle (first CI run, 48847251074).
//
// Frames: none at rest. A 42 ms timer runs only while a face is in a burst
// (life.rs) or the pill grows or folds for a notice; ONE life timer is armed
// for the next turn, and none at all while the pill is hidden, away, still
// ("Let them look around" off, Windows' animations off) or resting (a game,
// a full-screen app, battery saver: checked again every 30 s). Lives on the
// main thread (the app's event loop pumps its messages); no Tauri type here.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use serde_json::Value;
use windows::core::{w, PCWSTR};
use windows::core::{s as cstr, BOOL};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePolygonRgn, CreateRectRgn, DeleteDC, DeleteObject, EndPaint, GetDC,
    GetTextExtentPoint32W, ReleaseDC, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, TextOutW, ANTIALIASED_QUALITY, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, HBITMAP, HDC, HFONT, HGDIOBJ, HRGN, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
    SRCCOPY, TRANSPARENT, WINDING,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_MENU};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, GetCursorPos, KillTimer, LoadCursorW, RegisterClassW,
    SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, SystemParametersInfoW, TrackPopupMenuEx, CS_DBLCLKS, HWND_TOPMOST, IDC_ARROW,
    MA_NOACTIVATE, MF_SEPARATOR, MF_STRING, SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_CAPTURECHANGED, WM_ERASEBKGND, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

use super::draw::{self, Anim, Canvas, Hit, Mask, Mini, Palette, Pose, Rgba, Scene};
use super::life::{self, Actor, Clock, Look};
use super::tasks::Tasks;

/// What the user did to the pill.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    /// Open the island (a click, a mini, the cursor resting on it with "open on hover").
    Open(&'static str),
    /// A drag past its threshold: start, move, end (Alt held: no snapping).
    Drag(&'static str, bool),
    /// Double-click: back to the top centre.
    Home,
    /// An item of the right-click menu, by its id (lib.rs on_context_menu).
    Menu(String),
    /// The number of minis changed (a task mini went): the pill's width did too.
    Minis,
    /// A task mini clicked: its task card (stage 6, native).
    Mini(super::tasks::Task),
}

pub struct Config {
    pub look: String,
    pub style: String,
    pub open_on_hover: bool,
    /// Which minis: the running tasks, the looks; and whether they look around.
    pub minis_tasks: bool,
    pub minis_looks: bool,
    pub alive: bool,
    /// The right-click menu's items (id, label); an empty id is a separator.
    pub menu: Vec<(String, String)>,
    /// A game, a full-screen app or battery saver: the faces keep still.
    pub resting: fn() -> bool,
    pub on_input: Box<dyn Fn(Input)>,
}

const WM_MOUSELEAVE: u32 = 0x02A3;
const FRAME: usize = 1;
const LIFE: usize = 2;
const NOTICE: usize = 3;
const HOVER: usize = 4;
const REST: usize = 5;
const EXPIRE: usize = 6;
/// The cursor rests this long on the pill before "open on hover" opens the island.
const HOVER_OPEN_MS: u32 = 280;
/// A press moves this far (logical px) before it is a drag (the web pill's 5 px).
const DRAG_PX: i32 = 5;
const REST_RETRY_MS: u32 = 30_000;

struct Gdi {
    dc: HDC,
    // Selected into `dc` for the window's life (never freed apart from it).
    #[allow(dead_code)]
    bitmap: HBITMAP,
    bits: *mut u8,
    text_dc: HDC,
    #[allow(dead_code)]
    text_bitmap: HBITMAP,
    text_bits: *mut u8,
    text_size: (u32, u32),
    font: HFONT,
}

struct State {
    hwnd: HWND,
    gdi: Gdi,
    canvas: Canvas,
    scale: f32,
    /// The window's top-left (physical) and which end of the pill stays as it grows.
    pos: (i32, i32),
    anchor: f32,
    palette: Palette,
    look: Look,
    style: String,
    blur: bool,
    /// The pill size the region was cut for (physical w, h, x).
    region: Option<(i32, i32, i32)>,
    open_on_hover: bool,
    minis_tasks: bool,
    minis_looks: bool,
    alive: bool,
    menu: Vec<(String, String)>,
    resting: fn() -> bool,
    on_input: Rc<dyn Fn(Input)>,
    origin: Instant,
    face: Actor,
    /// The minis on show: key, actor, colour, state.
    minis: Vec<(String, Actor, Rgba, String)>,
    clock: Clock,
    tasks: Tasks,
    anim: Anim,
    notice: Option<(String, Rgba)>,
    text: Option<(String, Mask)>,
    shown: bool,
    away: bool,
    hovered: bool,
    /// A press: where (physical cursor), and whether it became a drag.
    press: Option<((i32, i32), bool)>,
    frame_timer: bool,
    frames: u64,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub(super) fn dib(w: u32, h: u32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

pub(super) unsafe fn section(w: u32, h: u32) -> Option<(HDC, HBITMAP, *mut u8)> {
    let dc = CreateCompatibleDC(None);
    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let Ok(bitmap) = CreateDIBSection(Some(dc), &dib(w, h), DIB_RGB_COLORS, &mut bits, None, 0) else {
        let _ = DeleteDC(dc);
        return None;
    };
    if bits.is_null() {
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        return None;
    }
    SelectObject(dc, HGDIOBJ(bitmap.0));
    Some((dc, bitmap, bits as *mut u8))
}

unsafe fn font(px: f32) -> HFONT {
    CreateFontW(
        -(px.round() as i32),
        0,
        0,
        0,
        600,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        ANTIALIASED_QUALITY,
        0,
        w!("Segoe UI Variable Text"),
    )
}

#[repr(C)]
struct BlurBehind {
    flags: u32,
    enable: BOOL,
    region: HRGN,
    transition_on_maximized: BOOL,
}

/// DWM composes the window with its pixels' alpha: blur-behind on, with an
/// empty region, so nothing is blurred by it (the accent policy blurs).
pub(super) unsafe fn per_pixel_alpha(hwnd: HWND) {
    let Ok(dwm) = LoadLibraryW(w!("dwmapi.dll")) else { return };
    let Some(f) = GetProcAddress(dwm, cstr!("DwmEnableBlurBehindWindow")) else { return };
    let f: unsafe extern "system" fn(HWND, *const BlurBehind) -> i32 = std::mem::transmute(f);
    let empty = CreateRectRgn(0, 0, -1, -1);
    let bb = BlurBehind { flags: 1 | 2, enable: BOOL(1), region: empty, transition_on_maximized: BOOL(0) };
    f(hwnd, &bb);
    let _ = DeleteObject(HGDIOBJ(empty.0));
    // Windows 11 rounds and shadows some windows itself: none here, the region is the shape
    // (DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_DONOTROUND; ignored before build 22000).
    if let Some(set) = GetProcAddress(dwm, cstr!("DwmSetWindowAttribute")) {
        let set: unsafe extern "system" fn(HWND, u32, *const core::ffi::c_void, u32) -> i32 = std::mem::transmute(set);
        let none: u32 = 1;
        set(hwnd, 33, &none as *const u32 as *const _, 4);
    }
}

/// Windows' "Animation effects" (Settings → Accessibility → Visual effects): off means still.
pub(super) fn animations_on() -> bool {
    let mut on = windows::core::BOOL(1);
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    ok.is_err() || on.as_bool()
}

/// Makes the window, hidden. Main thread only. False when Windows said no.
pub fn create(cfg: Config, scale: f32) -> bool {
    if STATE.with(|s| s.borrow().is_some()) {
        return true;
    }
    unsafe {
        static CLASS: std::sync::Once = std::sync::Once::new();
        CLASS.call_once(|| {
            let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
            let class = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hCursor: cursor, lpszClassName: w!("GroovyNativeIsland"), ..Default::default() };
            RegisterClassW(&class);
        });
        let (w, h) = draw::window_size(scale);
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("GroovyNativeIsland"),
            w!("Groovy"),
            WS_POPUP,
            0,
            0,
            w as i32,
            h as i32,
            None,
            None,
            None,
            None,
        ) else {
            return false;
        };
        let Some((dc, bitmap, bits)) = section(w, h) else {
            let _ = DestroyWindow(hwnd);
            return false;
        };
        // No accent-coloured border from Windows 11 (pill move).
        crate::platform::no_frame_border_hwnd(hwnd.0 as isize);
        per_pixel_alpha(hwnd);
        let text_size = ((draw::NOTICE_W * scale) as u32, (22.0 * scale) as u32);
        let Some((text_dc, text_bitmap, text_bits)) = section(text_size.0, text_size.1) else {
            let _ = DestroyWindow(hwnd);
            return false;
        };
        let font = font(12.5 * scale);
        SetBkMode(text_dc, TRANSPARENT);
        SetTextColor(text_dc, COLORREF(0x00FF_FFFF));
        let look = Look::parse(&cfg.look);
        let seed = Instant::now().elapsed().as_nanos() as u64 ^ (hwnd.0 as u64).rotate_left(17) ^ 0x9E37_79B9_7F4A_7C15;
        let state = State {
            hwnd,
            gdi: Gdi { dc, bitmap, bits, text_dc, text_bitmap, text_bits, text_size, font },
            canvas: Canvas::new(w, h),
            scale,
            pos: (0, 0),
            anchor: 0.5,
            palette: draw::palette(&cfg.look),
            look,
            style: cfg.style,
            blur: false,
            region: None,
            open_on_hover: cfg.open_on_hover,
            minis_tasks: cfg.minis_tasks,
            minis_looks: cfg.minis_looks,
            alive: cfg.alive,
            menu: cfg.menu,
            resting: cfg.resting,
            on_input: Rc::from(cfg.on_input),
            origin: Instant::now(),
            face: Actor::new(Some(look)),
            minis: Vec::new(),
            clock: Clock::new(seed),
            tasks: Tasks::default(),
            anim: Anim::default(),
            notice: None,
            text: None,
            shown: false,
            away: false,
            hovered: false,
            press: None,
            frame_timer: false,
            frames: 0,
        };
        STATE.with(|s| *s.borrow_mut() = Some(state));
        with(|s| {
            rebuild_minis(s);
            s.blur = crate::glass::native_blur(s.hwnd.0 as isize, &s.style);
        });
    }
    true
}

/// Shows (true) or hides the pill. Hidden, no timer runs at all.
pub fn show(on: bool) {
    with(|s| unsafe {
        if s.shown == on {
            return;
        }
        s.shown = on;
        if on && !s.away {
            appear(s);
        } else {
            disappear(s);
        }
    });
}

/// Hidden for a while ("Hide for 1 hour", "Hide until I call Groovy").
pub fn set_away(away: bool) {
    with(|s| unsafe {
        if s.away == away {
            return;
        }
        s.away = away;
        if away {
            disappear(s);
        } else if s.shown {
            appear(s);
        }
    });
}

unsafe fn appear(s: &mut State) {
    s.hovered = false;
    s.press = None;
    s.anim = Anim::default();
    s.notice = None;
    s.region = None;
    render(s);
    let _ = SetWindowPos(s.hwnd, Some(HWND_TOPMOST), s.pos.0, s.pos.1, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
    let _ = ShowWindow(s.hwnd, SW_SHOWNOACTIVATE);
    arm_life(s);
    arm_expiry(s);
}

unsafe fn disappear(s: &mut State) {
    let _ = ShowWindow(s.hwnd, SW_HIDE);
    s.notice = None;
    for id in [FRAME, LIFE, NOTICE, HOVER, REST, EXPIRE] {
        let _ = KillTimer(Some(s.hwnd), id);
    }
    s.frame_timer = false;
    s.clock.arm(false, 0.0);
}

/// The pill's centre (physical) and the work area it is on (x, y, w, h):
/// the window goes there, growing away from the nearer edge.
pub fn place(centre: (f64, f64), area: (f64, f64, f64, f64)) {
    with(|s| unsafe {
        let k = s.scale as f64;
        let half = draw::NOTICE_W as f64 * k / 2.0;
        // Grow from the end nearer an edge when a centred notice wouldn't fit.
        s.anchor = if centre.0 - half < area.0 {
            0.0
        } else if centre.0 + half > area.0 + area.2 {
            1.0
        } else {
            0.5
        };
        let fw = draw::folded_w(s.minis.len()) as f64 * k;
        let pill_left = centre.0 - fw / 2.0;
        let inset = (draw::PAD as f64 + (draw::NOTICE_W as f64 - draw::folded_w(s.minis.len()) as f64) * s.anchor as f64) * k;
        s.pos = ((pill_left - inset).round() as i32, (centre.1 - (draw::PAD + draw::PILL_H / 2.0) as f64 * k).round() as i32);
        s.region = None;
        if s.shown && !s.away {
            render(s);
            let _ = SetWindowPos(s.hwnd, Some(HWND_TOPMOST), s.pos.0, s.pos.1, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
    });
}

/// His look, the glass, the minis or "open on hover" changed in Settings.
pub fn restyle(cfg: &Config) {
    with(|s| unsafe {
        let look = Look::parse(&cfg.look);
        s.palette = draw::palette(&cfg.look);
        s.look = look;
        s.face.look = Some(look);
        s.open_on_hover = cfg.open_on_hover;
        s.alive = cfg.alive;
        s.menu = cfg.menu.clone();
        let minis_changed = s.minis_tasks != cfg.minis_tasks || s.minis_looks != cfg.minis_looks;
        s.minis_tasks = cfg.minis_tasks;
        s.minis_looks = cfg.minis_looks;
        if s.style != cfg.style {
            s.style = cfg.style.clone();
            s.blur = crate::glass::native_blur(s.hwnd.0 as isize, &s.style);
            s.region = None;
        }
        if minis_changed {
            rebuild_minis(s);
        }
        if s.shown && !s.away {
            render(s);
            arm_life(s);
        }
    });
}

/// How many minis the pill shows (the host keeps island::folded() in step).
pub fn minis() -> usize {
    STATE.with(|s| s.borrow().as_ref().map_or(0, |s| s.minis.len()))
}

/// An agent's hook event: its mini's state. True when the minis changed in number.
pub fn hook(payload: &Value) -> bool {
    let mut grew = false;
    with(|s| unsafe {
        let t = now_s(s);
        if !s.tasks.on_hook(payload, t) {
            return;
        }
        let before = s.minis.len();
        rebuild_minis(s);
        grew = before != s.minis.len();
        if s.shown && !s.away {
            render(s);
            arm_life(s);
            arm_expiry(s);
        }
    });
    grew
}

/// The minis on show from the tasks and the looks: urgent tasks first, at most three.
fn rebuild_minis(s: &mut State) {
    let mut want: Vec<(String, Rgba, String, Option<Look>)> = Vec::new();
    if s.minis_tasks {
        for t in s.tasks.ordered() {
            want.push((format!("task:{}", t.id), t.color, t.state.to_string(), None));
        }
    }
    if s.minis_looks {
        for l in ["night", "ember", "frost"] {
            want.push((format!("look:{l}"), draw::look_color(l), "idle".into(), Some(Look::parse(l))));
        }
    }
    want.truncate(draw::MINI_MAX);
    let now = now_ms(s);
    let mut next = Vec::with_capacity(want.len());
    for (key, color, state, look) in want {
        let actor = s.minis.iter().find(|m| m.0 == key).map(|m| m.1.clone()).unwrap_or_else(|| Actor::new(look));
        s.clock.add(&key, &state, now);
        next.push((key, actor, color, state));
    }
    s.minis = next;
    s.clock.add("groovy", "idle", now);
    let keys: Vec<String> = s.minis.iter().map(|m| m.0.clone()).collect();
    s.clock.keep(|k| k == "groovy" || keys.iter().any(|m| m == k));
}

/// A notice on the pill for `seconds`: it grows, shows the dot and the text,
/// Groovy blinks, then it folds back (not while the cursor is on it). A click
/// opens the web island, where the notice and its buttons wait.
pub fn notice(text: &str, tint: &str, seconds: u64) {
    with(|s| unsafe {
        if !s.shown || s.away {
            return;
        }
        s.notice = Some((draw::notice_text(text), draw::hex(tint).unwrap_or(s.palette.glow.alpha(1.0))));
        let t = now_s(s);
        s.anim.set_open(t, true);
        s.face.blink(now_ms(s) + 200.0);
        SetTimer(Some(s.hwnd), NOTICE, (seconds.clamp(3, 60) * 1000) as u32, None);
        start_frames(s);
    });
}

/// How many frames have been drawn since the window was made.
/// One pill's task, as its mini shows it. Main thread.
pub fn task(id: &str) -> Option<super::tasks::Task> {
    STATE.with(|s| s.try_borrow().ok().and_then(|b| b.as_ref().and_then(|s| s.tasks.items.iter().find(|t| t.id == id).cloned())))
}

/// The task most in need of the user (the shortcut's "Open the terminal"). Main thread.
pub fn first_task() -> Option<super::tasks::Task> {
    STATE.with(|s| s.try_borrow().ok().and_then(|b| b.as_ref().and_then(|s| s.tasks.ordered().first().map(|t| (*t).clone()))))
}

/// Every task, most in need of the user first: the native overview card. Main thread.
pub fn all_tasks() -> Vec<super::tasks::Task> {
    STATE.with(|s| s.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.tasks.ordered().into_iter().cloned().collect())).unwrap_or_default())
}

/// The agents at work (their task minis): the native home's Agents tile.
pub fn busy_tasks() -> usize {
    STATE.with(|s| s.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.tasks.ordered().len())).unwrap_or(0))
}

/// The pill's window (files are dropped on it).
pub fn hwnd() -> Option<HWND> {
    STATE.with(|s| s.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.hwnd)))
}

pub fn frames() -> u64 {
    STATE.with(|s| s.borrow().as_ref().map_or(0, |s| s.frames))
}

fn with(f: impl FnOnce(&mut State)) {
    STATE.with(|s| {
        if let Ok(mut b) = s.try_borrow_mut() {
            if let Some(state) = b.as_mut() {
                f(state);
            }
        }
    });
}

fn now_s(s: &State) -> f64 {
    s.origin.elapsed().as_secs_f64()
}

fn now_ms(s: &State) -> f64 {
    s.origin.elapsed().as_secs_f64() * 1000.0
}

/// Whether the faces may move now; when only resting stops them, look again in 30 s.
unsafe fn may_move(s: &State) -> bool {
    if !s.shown || s.away || !s.alive || !animations_on() {
        return false;
    }
    if (s.resting)() {
        SetTimer(Some(s.hwnd), REST, REST_RETRY_MS, None);
        return false;
    }
    true
}

/// The one life timer: armed for the next turn, or cleared.
unsafe fn arm_life(s: &mut State) {
    let allowed = may_move(s);
    match s.clock.arm(allowed, now_ms(s)) {
        Some(ms) => {
            SetTimer(Some(s.hwnd), LIFE, ms.ceil().min(60_000.0) as u32, None);
        }
        None => {
            let _ = KillTimer(Some(s.hwnd), LIFE);
        }
    }
}

/// A timer for the next task mini to expire (a finished one after a minute).
unsafe fn arm_expiry(s: &mut State) {
    match s.tasks.next_expiry() {
        Some(at) => {
            let ms = ((at - now_s(s)).max(0.05) * 1000.0).min(u32::MAX as f64 / 2.0) as u32;
            SetTimer(Some(s.hwnd), EXPIRE, ms, None);
        }
        None => {
            let _ = KillTimer(Some(s.hwnd), EXPIRE);
        }
    }
}

unsafe fn start_frames(s: &mut State) {
    if !s.frame_timer {
        s.frame_timer = true;
        SetTimer(Some(s.hwnd), FRAME, life::FRAME_MS, None);
    }
}

fn moving(s: &State) -> bool {
    let t = now_ms(s);
    s.anim.moving(t / 1000.0) || s.face.busy(t) || s.minis.iter().any(|m| m.1.busy(t))
}

/// Text into the coverage mask, only when it changed.
unsafe fn text_mask(s: &mut State, text: &str) {
    if s.text.as_ref().is_some_and(|(t, _)| t == text) {
        return;
    }
    let (w, h) = s.gdi.text_size;
    std::ptr::write_bytes(s.gdi.text_bits, 0, (w * h * 4) as usize);
    let wide: Vec<u16> = text.encode_utf16().collect();
    let old = SelectObject(s.gdi.text_dc, HGDIOBJ(s.gdi.font.0));
    let mut size = SIZE::default();
    let _ = GetTextExtentPoint32W(s.gdi.text_dc, &wide, &mut size);
    let top = ((h as i32 - size.cy) / 2).max(0);
    let _ = TextOutW(s.gdi.text_dc, 0, top, &wide);
    SelectObject(s.gdi.text_dc, old);
    let used = (size.cx.max(0) as u32 + 2).min(w);
    let mut a = vec![0u8; (used * h) as usize];
    for y in 0..h {
        for x in 0..used {
            // GDI draws grey anti-aliased white on black: green is the coverage.
            a[(y * used + x) as usize] = *s.gdi.text_bits.add(((y * w + x) * 4 + 1) as usize);
        }
    }
    s.text = Some((text.to_string(), Mask { w: used, h, a }));
}

fn pose(a: &Actor, t: f64) -> Pose {
    Pose { gaze: a.gaze(t), shut: a.shut(t), body: a.body(t) }
}

unsafe fn render(s: &mut State) {
    let t = now_ms(s);
    let open = s.anim.open(t / 1000.0);
    if let Some((text, _)) = s.notice.clone() {
        text_mask(s, &text);
    }
    let minis: Vec<Mini> = s.minis.iter().map(|m| Mini { color: m.2, pose: pose(&m.1, t) }).collect();
    let showing_text = s.notice.is_some() || open > 0.02;
    let mask = if showing_text { s.text.as_ref().map(|(_, m)| m) } else { None };
    let scene = Scene {
        palette: s.palette,
        scale: s.scale,
        open,
        anchor: s.anchor,
        face: pose(&s.face, t),
        minis: &minis,
        text: if open > 0.6 { mask } else { None },
        dot: if open > 0.4 { s.notice.as_ref().map(|n| n.1) } else { None },
        glass: if s.blur { 0.5 } else { 0.88 },
        band: false,
    };
    let l = draw::draw(&mut s.canvas, &scene);
    std::ptr::copy_nonoverlapping(s.canvas.px.as_ptr(), s.gdi.bits, s.canvas.px.len());
    // The window (and its blur, and the mouse) is cut to the pill: a region
    // of its squircle, set again only when the pill's size changed.
    let key = (l.pill.w.round() as i32, l.pill.h.round() as i32, l.pill.x.round() as i32);
    if s.region != Some(key) {
        let p = l.pill;
        let steps = ((l.rx.max(l.ry)).ceil() as usize).clamp(8, 48);
        let pts: Vec<POINT> = crate::squircle::points(p.x as f64, p.y as f64, p.w as f64, p.h as f64, l.rx as f64, l.ry as f64, steps)
            .into_iter()
            .map(|(x, y)| POINT { x: x.round() as i32, y: y.round() as i32 })
            .collect();
        let rgn = CreatePolygonRgn(&pts, WINDING);
        // The window owns the region from here (SetWindowRgn).
        SetWindowRgn(s.hwnd, Some(rgn), false);
        s.region = Some(key);
    }
    blit(s);
    s.frames += 1;
}

/// The pixels onto the window.
unsafe fn blit(s: &State) {
    let dc = GetDC(Some(s.hwnd));
    let _ = BitBlt(dc, 0, 0, s.canvas.w as i32, s.canvas.h as i32, Some(s.gdi.dc), 0, 0, SRCCOPY);
    ReleaseDC(Some(s.hwnd), dc);
}

/// The layout as drawn now (for hit testing).
fn layout_now(s: &State) -> draw::Layout {
    draw::layout(s.anim.open(now_s(s)), s.scale, s.minis.len(), s.anchor)
}

fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

/// The right-click menu, at the cursor; the chosen item's id.
unsafe fn popup(hwnd: HWND, items: &[(String, String)]) -> Option<String> {
    let menu = CreatePopupMenu().ok()?;
    for (i, (id, label)) in items.iter().enumerate() {
        if id.is_empty() {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        } else {
            let wide: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            let _ = AppendMenuW(menu, MF_STRING, i + 1, PCWSTR(wide.as_ptr()));
        }
    }
    let (x, y) = cursor();
    // A menu closes on a click elsewhere only when its owner is in front.
    let _ = SetForegroundWindow(hwnd);
    let picked = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, x, y, hwnd, None).0 as usize;
    let _ = DestroyMenu(menu);
    (picked > 0).then(|| items.get(picked - 1).map(|m| m.0.clone())).flatten()
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let mut input = None;
    let mut handled = true;
    let at = || ((lparam.0 & 0xffff) as i16 as f32, ((lparam.0 >> 16) & 0xffff) as i16 as f32);
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        // The pixels are ours: no background erase (it would flash), a repaint is one copy.
        WM_ERASEBKGND => return LRESULT(1),
        // Windows' blur filled the window's corners (glass.rs): our own glass from now on.
        crate::glass::NATIVE_GLASS_OFF => {
            with(|s| {
                s.blur = false;
                render(s);
            });
            return LRESULT(0);
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            with(|s| {
                let _ = BitBlt(dc, 0, 0, s.canvas.w as i32, s.canvas.h as i32, Some(s.gdi.dc), 0, 0, SRCCOPY);
            });
            let _ = EndPaint(hwnd, &ps);
        }
        WM_MOUSEMOVE => with(|s| {
            if let Some((p0, dragging)) = s.press {
                let c = cursor();
                let far = (c.0 - p0.0).abs().max((c.1 - p0.1).abs()) as f32 >= DRAG_PX as f32 * s.scale;
                let free = GetKeyState(VK_MENU.0 as i32) < 0;
                if !dragging && far {
                    s.press = Some((p0, true));
                    let _ = KillTimer(Some(hwnd), HOVER);
                    input = Some(Input::Drag("start", free));
                } else if dragging {
                    input = Some(Input::Drag("move", free));
                }
                return;
            }
            let (x, y) = at();
            let on = draw::hit(&layout_now(s), x, y, false) != Hit::Outside;
            if on && !s.hovered {
                s.hovered = true;
                let mut track = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut track);
                // He notices the cursor: a blink and a glance its way.
                let t = now_ms(s);
                s.face.start(&life::Cue { look: Some((0.0, -0.2)), blink: true, mv: None, ms: 440.0 }, t);
                start_frames(s);
                if s.open_on_hover {
                    SetTimer(Some(hwnd), HOVER, HOVER_OPEN_MS, None);
                }
            } else if !on && s.hovered {
                s.hovered = false;
                let _ = KillTimer(Some(hwnd), HOVER);
            }
        }),
        WM_MOUSELEAVE => with(|s| {
            s.hovered = false;
            let _ = KillTimer(Some(hwnd), HOVER);
            if s.notice.is_none() && s.anim.target() > 0.5 {
                s.anim.set_open(now_s(s), false);
                start_frames(s);
            }
        }),
        WM_LBUTTONDOWN => with(|s| {
            let (x, y) = at();
            match draw::hit(&layout_now(s), x, y, false) {
                Hit::Pill => {
                    s.press = Some((cursor(), false));
                    SetCapture(hwnd);
                }
                Hit::Mini(i) => input = Some(s.tasks.ordered().get(i).map(|t| Input::Mini((*t).clone())).unwrap_or(Input::Open("a mini on the native pill"))),
                Hit::Outside => {}
            }
        }),
        WM_LBUTTONUP => with(|s| {
            if let Some((_, dragging)) = s.press.take() {
                let _ = ReleaseCapture();
                input = Some(if dragging { Input::Drag("end", GetKeyState(VK_MENU.0 as i32) < 0) } else { Input::Open("a click on the native pill") });
            }
        }),
        WM_CAPTURECHANGED => with(|s| {
            if let Some((_, true)) = s.press.take() {
                input = Some(Input::Drag("end", false));
            }
        }),
        WM_LBUTTONDBLCLK => input = Some(Input::Home),
        WM_RBUTTONUP => {
            let menu = STATE.with(|st| st.try_borrow().ok().and_then(|b| b.as_ref().map(|s| (s.hwnd, s.menu.clone()))));
            if let Some((h, items)) = menu {
                if !items.is_empty() {
                    // Run the menu with the state released (it pumps messages).
                    input = popup(h, &items).map(Input::Menu);
                }
            }
        }
        WM_TIMER => with(|s| match wparam.0 {
            FRAME => {
                render(s);
                if !moving(s) {
                    let _ = KillTimer(Some(hwnd), FRAME);
                    s.frame_timer = false;
                    // One last frame at rest, so the end pose is exact.
                    render(s);
                }
            }
            LIFE => {
                let t = now_ms(s);
                for (key, state) in s.clock.fire(t) {
                    let el = if key == "groovy" { Some(s.look) } else { s.minis.iter().find(|m| m.0 == key).and_then(|m| m.1.look) };
                    let target = if key == "groovy" { Some(&mut s.face) } else { s.minis.iter_mut().find(|m| m.0 == key).map(|m| &mut m.1) };
                    if let Some(a) = target {
                        let cue = life::plan_cue(&state, el, a.turn, a.prev_x(), &mut s.clock.rng);
                        if cue.ms > 0.0 {
                            a.start(&cue, t);
                        }
                    }
                }
                arm_life(s);
                if moving(s) {
                    start_frames(s);
                }
            }
            REST => {
                let _ = KillTimer(Some(hwnd), REST);
                arm_life(s);
            }
            HOVER => {
                let _ = KillTimer(Some(hwnd), HOVER);
                if s.hovered && s.press.is_none() {
                    input = Some(Input::Open("the cursor on the native pill"));
                }
            }
            NOTICE => {
                let _ = KillTimer(Some(hwnd), NOTICE);
                s.notice = None;
                if !s.hovered {
                    s.anim.set_open(now_s(s), false);
                }
                start_frames(s);
            }
            EXPIRE => {
                if s.tasks.prune(now_s(s)) {
                    rebuild_minis(s);
                    input = Some(Input::Minis);
                    render(s);
                }
                arm_expiry(s);
            }
            _ => {}
        }),
        _ => handled = false,
    }
    if let Some(i) = input {
        // Called with the state released: the host may show, hide or move the pill.
        let callback = STATE.with(|s| s.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.on_input.clone())));
        if let Some(f) = callback {
            f(i);
        }
        return LRESULT(0);
    }
    if handled {
        LRESULT(0)
    } else {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}
