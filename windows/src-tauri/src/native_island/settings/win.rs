// The native Settings' window (Windows): a DWM-composited popup like the
// sheets' (its pixels' alpha composed, Windows' blur cut by a region to the
// rounded panel), drawn by view.rs with GDI text. Two kinds, one at a time:
// the Settings window (in the taskbar, dragged by its header, Esc closes) and
// the island's quick settings (under the pill, gone when it loses the
// keyboard). Made when opened and destroyed when closed, with its pixels and
// fonts. No timer, no frame at rest: it draws on a click, a key, a scroll or
// the cursor moving onto another control.

use std::cell::RefCell;
use std::rc::Rc;

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreatePolygonRgn, DeleteDC, DeleteObject, EndPaint, GetDC, ReleaseDC, SetWindowRgn, HBITMAP, HDC, HGDIOBJ, PAINTSTRUCT, SRCCOPY,
    WINDING,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_NEXT,
    VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, LoadCursorW, PostMessageW, RegisterClassW, SendMessageW, SetForegroundWindow, SetWindowPos,
    SetWindowTextW, ShowWindow, HTCAPTION, IDC_ARROW, SWP_NOACTIVATE, SWP_NOMOVE, SW_SHOW, WA_INACTIVE, WM_ACTIVATE, WM_CAPTURECHANGED,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCLBUTTONDOWN, WM_PAINT, WNDCLASSW, WS_EX_APPWINDOW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::model::{act_of, Act, Page};
use super::view::{self, Frame, Mode, Target};
use crate::native_island::draw::Canvas;
use crate::native_island::home::paint::Look;
use crate::native_island::home::win::GdiText;

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_GETOBJECT: u32 = 0x003D;
/// A screen reader's click (wparam: the item) or focus (lparam 1), posted from AccessKit's thread.
const WM_A11Y: u32 = 0x8000 + 44;

pub struct Config {
    pub scale: f32,
    pub rtl: bool,
    pub look: Look,
    pub style: String,
    pub on_act: Rc<dyn Fn(Act)>,
}

struct State {
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    canvas: Canvas,
    text: GdiText,
    cfg: Config,
    mode: Mode,
    page: Page,
    nav: &'static str,
    frame: Frame,
    scroll: f32,
    hover: Option<usize>,
    focus: Option<usize>,
    pressed: Option<usize>,
    tracking: bool,
    frames: u64,
    adapter: Option<accesskit_windows::Adapter>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static EVENTS: RefCell<Vec<accesskit_windows::QueuedEvents>> = const { RefCell::new(Vec::new()) };
}

fn raise_events() {
    let queued: Vec<_> = EVENTS.with(|e| e.borrow_mut().drain(..).collect());
    for q in queued {
        q.raise();
    }
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

struct Actions(isize);

impl accesskit::ActionHandler for Actions {
    fn do_action(&mut self, r: accesskit::ActionRequest) {
        let focus = match r.action {
            accesskit::Action::Click => 0,
            accesskit::Action::Focus => 1,
            _ => return,
        };
        if let Some(i) = view::target(r.target_node) {
            unsafe {
                let _ = PostMessageW(Some(HWND(self.0 as _)), WM_A11Y, WPARAM(i), LPARAM(focus));
            }
        }
    }
}

struct Initial(Option<accesskit::TreeUpdate>);

impl accesskit::ActivationHandler for Initial {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        self.0.take()
    }
}

/// The open window's kind.
pub fn open_mode() -> Option<Mode> {
    STATE.with(|s| s.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.mode)))
}

pub fn page_id() -> Option<&'static str> {
    with(|s| s.page.id)
}

/// The page shown, from any thread (the accounts' reader stops when Brains is left).
pub fn page_id_any() -> Option<String> {
    SHOWN.lock().ok().and_then(|g| g.clone())
}

static SHOWN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn frames() -> u64 {
    with(|s| s.frames).unwrap_or(0)
}

/// Opens `page` in a new window of `mode` with its top left at `pos` (physical
/// px), or shows it in the open one. Main thread only. False: no window.
pub fn open(cfg: Config, mode: Mode, page: Page, nav: &'static str, pos: (i32, i32)) -> bool {
    if open_mode() == Some(mode) && with(|s| s.cfg.scale == cfg.scale && s.cfg.rtl == cfg.rtl).unwrap_or(false) {
        with(|s| unsafe {
            s.cfg.on_act = cfg.on_act;
            replace(s, page, nav);
            if mode == Mode::Full {
                let _ = ShowWindow(s.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(s.hwnd);
            }
        });
        raise_events();
        return true;
    }
    close();
    unsafe {
        static CLASS: std::sync::Once = std::sync::Once::new();
        CLASS.call_once(|| {
            let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
            let class = WNDCLASSW { lpfnWndProc: Some(proc), hCursor: cursor, lpszClassName: w!("GroovyNativeSettings"), ..Default::default() };
            RegisterClassW(&class);
        });
        let mut text = GdiText::new(cfg.scale);
        let frame = view::layout(mode, &page, nav, &mut text, cfg.scale, cfg.rtl);
        let (w, h) = ((frame.w * cfg.scale).ceil() as u32, (frame.h * cfg.scale).ceil() as u32);
        let ex = if mode == Mode::Full { WS_EX_APPWINDOW } else { WS_EX_TOPMOST | WS_EX_TOOLWINDOW };
        let Ok(hwnd) = CreateWindowExW(ex, w!("GroovyNativeSettings"), w!("Groovy"), WS_POPUP, pos.0, pos.1, w as i32, h as i32, None, None, None, None) else {
            return false;
        };
        let Some((dc, bitmap, bits)) = crate::native_island::win::section(w, h) else {
            let _ = DestroyWindow(hwnd);
            return false;
        };
        crate::platform::no_frame_border_hwnd(hwnd.0 as isize);
        crate::native_island::win::per_pixel_alpha(hwnd);
        let blur = crate::glass::native_blur(hwnd.0 as isize, &cfg.style);
        let mut cfg = cfg;
        cfg.look.blur = blur;
        let state = State {
            hwnd,
            dc,
            bitmap,
            bits,
            canvas: Canvas::new(w, h),
            text,
            cfg,
            mode,
            page,
            nav,
            frame,
            scroll: 0.0,
            hover: None,
            focus: None,
            pressed: None,
            tracking: false,
            frames: 0,
            adapter: Some(accesskit_windows::Adapter::new(accesskit_windows::HWND(hwnd.0), true, Actions(hwnd.0 as isize))),
        };
        STATE.with(|s| *s.borrow_mut() = Some(state));
        with(|s| {
            title(s);
            region(s);
            render(s);
        });
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
    }
    raise_events();
    true
}

/// Shows another page (or the same one, changed) in the open window.
pub fn show(page: Page, nav: &'static str) {
    with(|s| unsafe { replace(s, page, nav) });
    raise_events();
}

unsafe fn replace(s: &mut State, page: Page, nav: &'static str) {
    let same = s.page.id == page.id;
    // The keyboard stays on the same stop (a changed choice keeps its place).
    let stop = s.focus.and_then(|f| s.frame.stops.iter().position(|&i| i == f));
    s.page = page;
    s.nav = nav;
    s.frame = view::layout(s.mode, &s.page, s.nav, &mut s.text, s.cfg.scale, s.cfg.rtl);
    if !same {
        s.scroll = 0.0;
    }
    s.scroll = s.scroll.clamp(0.0, s.frame.max_scroll());
    s.focus = stop.and_then(|n| s.frame.stops.get(n).copied());
    s.hover = None;
    let (w, h) = ((s.frame.w * s.cfg.scale).ceil() as u32, (s.frame.h * s.cfg.scale).ceil() as u32);
    if (w, h) != (s.canvas.w, s.canvas.h) {
        if let Some((dc, bitmap, bits)) = crate::native_island::win::section(w, h) {
            let _ = DeleteObject(HGDIOBJ(s.bitmap.0));
            let _ = DeleteDC(s.dc);
            (s.dc, s.bitmap, s.bits) = (dc, bitmap, bits);
            s.canvas = Canvas::new(w, h);
        }
        let _ = SetWindowPos(s.hwnd, None, 0, 0, w as i32, h as i32, SWP_NOACTIVATE | SWP_NOMOVE);
        region(s);
    }
    title(s);
    render(s);
}

/// Closes the window: its pixels and fonts go.
pub fn close() {
    let gone = STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut b| b.take()));
    if let Ok(mut g) = SHOWN.lock() {
        *g = None;
    }
    if let Some(s) = gone {
        unsafe {
            let _ = DestroyWindow(s.hwnd);
            let _ = DeleteObject(HGDIOBJ(s.bitmap.0));
            let _ = DeleteDC(s.dc);
        }
        drop(s);
    }
}

unsafe fn title(s: &State) {
    if let Ok(mut g) = SHOWN.lock() {
        *g = Some(s.page.id.to_string());
    }
    let name: Vec<u16> = format!("Groovy · {}", s.page.title).encode_utf16().chain(std::iter::once(0)).collect();
    let _ = SetWindowTextW(s.hwnd, windows::core::PCWSTR(name.as_ptr()));
}

/// The window (its blur and the mouse) is cut to the rounded panel.
unsafe fn region(s: &mut State) {
    let k = s.cfg.scale as f64;
    let r = view::R_PANEL as f64 * k;
    let pts: Vec<POINT> = crate::squircle::points(0.0, 0.0, s.frame.w as f64 * k, s.frame.h as f64 * k, r, r, 16)
        .into_iter()
        .map(|(x, y)| POINT { x: x.round() as i32, y: y.round() as i32 })
        .collect();
    let rgn = CreatePolygonRgn(&pts, WINDING);
    SetWindowRgn(s.hwnd, Some(rgn), true);
}

unsafe fn render(s: &mut State) {
    view::paint(&mut s.canvas, &s.frame, &s.cfg.look, s.cfg.scale, s.cfg.rtl, s.scroll, s.hover, s.focus, &mut s.text);
    let tree = view::tree(&s.page, &s.frame, s.cfg.scale, s.scroll, s.focus);
    if let Some(events) = s.adapter.as_mut().and_then(|a| a.update_if_active(|| tree)) {
        EVENTS.with(|e| e.borrow_mut().push(events));
    }
    std::ptr::copy_nonoverlapping(s.canvas.px.as_ptr(), s.bits, s.canvas.px.len());
    let dc = GetDC(Some(s.hwnd));
    let _ = BitBlt(dc, 0, 0, s.canvas.w as i32, s.canvas.h as i32, Some(s.dc), 0, 0, SRCCOPY);
    ReleaseDC(Some(s.hwnd), dc);
    s.frames += 1;
}

unsafe fn track(s: &mut State) {
    if s.tracking {
        return;
    }
    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: s.hwnd, dwHoverTime: 0 };
    let _ = TrackMouseEvent(&mut t);
    s.tracking = true;
}

/// What using item `i` does.
fn act(s: &State, i: usize) -> Option<Act> {
    match s.frame.items.get(i)?.target {
        Target::Close => Some(Act::Close),
        Target::Nav(n) => view::nav_id(n).map(Act::Go),
        Target::Ctl(ci, ri, opt) => act_of(&s.page.cards.get(ci)?.rows.get(ri)?.ctl, opt),
    }
}

unsafe fn set_focus(s: &mut State, i: Option<usize>) {
    s.focus = i;
    if let Some(i) = i {
        s.scroll = view::reveal(&s.frame, i, s.scroll);
    }
    render(s);
}

/// A key: Tab moves between controls, arrows within a choice or the sidebar, Space / Enter use it.
unsafe fn key(s: &mut State, vk: u16) -> Option<Act> {
    let stops = s.frame.stops.clone();
    let at = s.focus.and_then(|f| stops.iter().position(|&i| i == f));
    let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
    let step = |d: isize| -> Option<usize> {
        let n = stops.len() as isize;
        (n > 0).then(|| stops[(at.map(|a| a as isize + d).unwrap_or(if d > 0 { 0 } else { n - 1 })).rem_euclid(n) as usize])
    };
    let target = s.focus.and_then(|f| s.frame.items.get(f)).map(|it| it.target);
    match vk {
        v if v == VK_TAB.0 => set_focus(s, step(if shift { -1 } else { 1 })),
        v if v == VK_SPACE.0 || v == VK_RETURN.0 => return s.focus.and_then(|f| act(s, f)),
        v if v == VK_LEFT.0 || v == VK_RIGHT.0 => {
            // In a choice: the option before or after (mirrored in Arabic).
            if let Some(Target::Ctl(ci, ri, Some(o))) = target {
                let forward = (v == VK_RIGHT.0) != s.cfg.rtl;
                let n = match &s.page.cards[ci].rows[ri].ctl {
                    super::model::Ctl::Choice { options, .. } => options.len(),
                    _ => 0,
                };
                if n > 0 {
                    let next = if forward { (o + 1) % n } else { (o + n - 1) % n };
                    return act_of(&s.page.cards[ci].rows[ri].ctl, Some(next));
                }
            }
        }
        v if v == VK_UP.0 || v == VK_DOWN.0 => {
            if let Some(Target::Nav(n)) = target {
                let count = super::model::nav_pages().count();
                let next = if v == VK_DOWN.0 { (n + 1) % count } else { (n + count - 1) % count };
                return view::nav_id(next).map(Act::Go);
            }
            set_focus(s, step(if v == VK_UP.0 { -1 } else { 1 }));
        }
        v if v == VK_PRIOR.0 || v == VK_NEXT.0 || v == VK_HOME.0 || v == VK_END.0 => {
            let page = s.frame.view.h - 40.0;
            s.scroll = match v {
                x if x == VK_PRIOR.0 => s.scroll - page,
                x if x == VK_NEXT.0 => s.scroll + page,
                x if x == VK_HOME.0 => 0.0,
                _ => s.frame.max_scroll(),
            }
            .clamp(0.0, s.frame.max_scroll());
            render(s);
        }
        v if v == VK_ESCAPE.0 => return Some(Act::Close),
        _ => {}
    }
    None
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let at = || ((lparam.0 & 0xffff) as i16 as f32, ((lparam.0 >> 16) & 0xffff) as i16 as f32);
    let mut out: Option<Act> = None;
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        // Windows' blur filled the window's corners (glass.rs): our own glass from now on.
        crate::glass::NATIVE_GLASS_OFF => {
            with(|s| {
                s.cfg.look.blur = false;
                render(s);
            });
            return LRESULT(0);
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            with(|s| {
                let _ = BitBlt(dc, 0, 0, s.canvas.w as i32, s.canvas.h as i32, Some(s.dc), 0, 0, SRCCOPY);
            });
            let _ = EndPaint(hwnd, &ps);
        }
        WM_ACTIVATE => {
            // The quick settings go when the keyboard goes elsewhere (a click away).
            if (wparam.0 & 0xffff) as u32 == WA_INACTIVE && open_mode() == Some(Mode::Quick) {
                out = Some(Act::Close);
            } else {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
        }
        WM_MOUSEMOVE => {
            with(|s| {
                track(s);
                let (x, y) = at();
                let h = view::hit(&s.frame, s.scroll, x / s.cfg.scale, y / s.cfg.scale);
                if h != s.hover {
                    s.hover = h;
                    render(s);
                }
            });
        }
        WM_MOUSELEAVE => {
            with(|s| {
                s.tracking = false;
                if s.hover.take().is_some() {
                    render(s);
                }
            });
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xffff) as i16 as f32;
            with(|s| {
                let next = (s.scroll - delta / 120.0 * 48.0).clamp(0.0, s.frame.max_scroll());
                if next != s.scroll {
                    s.scroll = next;
                    s.hover = None;
                    render(s);
                }
            });
        }
        WM_LBUTTONDOWN => {
            let (x, y) = at();
            let drag = with(|s| {
                let h = view::hit(&s.frame, s.scroll, x / s.cfg.scale, y / s.cfg.scale);
                s.pressed = h;
                // The header (outside any control and above the page) moves the Settings window.
                h.is_none() && s.mode == Mode::Full && y / s.cfg.scale < s.frame.view.y
            })
            .unwrap_or(false);
            if drag {
                let _ = ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0)));
            } else {
                SetCapture(hwnd);
            }
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let (x, y) = at();
            out = with(|s| {
                let pressed = s.pressed.take()?;
                let h = view::hit(&s.frame, s.scroll, x / s.cfg.scale, y / s.cfg.scale)?;
                if h != pressed {
                    return None;
                }
                s.focus = Some(h);
                act(s, h)
            })
            .flatten();
        }
        WM_CAPTURECHANGED => {
            with(|s| s.pressed = None);
        }
        WM_A11Y => {
            out = with(|s| {
                if lparam.0 == 1 {
                    set_focus(s, Some(wparam.0).filter(|i| *i < s.frame.items.len()));
                    None
                } else {
                    act(s, wparam.0)
                }
            })
            .flatten();
        }
        WM_KEYDOWN => {
            out = with(|s| key(s, wparam.0 as u16)).flatten();
        }
        WM_GETOBJECT => {
            let mut initial = Initial(None);
            let answer = STATE.with(|st| {
                let mut b = st.try_borrow_mut().ok()?;
                let s = b.as_mut()?;
                initial.0 = Some(view::tree(&s.page, &s.frame, s.cfg.scale, s.scroll, s.focus));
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
    raise_events();
    if let Some(a) = out {
        // With the state released: the act may close the window or show another page.
        let cb = STATE.with(|st| st.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.cfg.on_act.clone())));
        if let Some(cb) = cb {
            cb(a);
        }
    }
    LRESULT(0)
}
