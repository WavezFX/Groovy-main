// A sheet's window (Windows): a DWM-composited popup like the home's (its
// pixels' alpha composed, Windows' blur cut by a region to the capsule),
// drawn by view.rs with GDI text. One at a time; made when a sheet is shown
// and destroyed when it goes, with its pixels and fonts. No timer, no frame
// at rest: it draws when what it shows or the button under the cursor changes.
// It is not activated when it appears (a terminal you are typing in keeps the
// keyboard); clicked, it takes it: Y / N, Enter for its main button, Esc.

use std::cell::RefCell;
use std::rc::Rc;

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreatePolygonRgn, DeleteDC, DeleteObject, EndPaint, GetDC, ReleaseDC, SetWindowRgn, HBITMAP, HDC, HGDIOBJ, PAINTSTRUCT, SRCCOPY,
    WINDING,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, LoadCursorW, RegisterClassW, SetWindowPos, ShowWindow, HWND_TOPMOST, IDC_ARROW, SWP_NOACTIVATE,
    SW_SHOWNOACTIVATE, WM_CAPTURECHANGED, WM_CHAR, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::view::{self, Act, Frame, Sheet, Tone};
use crate::native_island::draw::Canvas;
use crate::native_island::home::paint::Look;
use crate::native_island::home::win::GdiText;

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_GETOBJECT: u32 = 0x003D;
/// A screen reader's click, posted from AccessKit's thread: wparam is the button.
const WM_A11Y: u32 = 0x8000 + 43;

/// What the user did on the sheet.
pub enum Input {
    Act(Act),
    /// Esc: the sheet goes (what that means is the caller's: a card keeps waiting).
    Escape,
    /// The cursor came onto it (true) or left it.
    Hover(bool),
}

pub struct Config {
    pub scale: f32,
    pub rtl: bool,
    pub look: Look,
    pub style: String,
    pub on_input: Rc<dyn Fn(Input)>,
}

struct State {
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    canvas: Canvas,
    text: GdiText,
    cfg: Config,
    sheet: Sheet,
    frame: Frame,
    hover: Option<usize>,
    pressed: bool,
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
        if r.action != accesskit::Action::Click {
            return;
        }
        if let Some(i) = view::target(r.target_node) {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(HWND(self.0 as _)), WM_A11Y, WPARAM(i), LPARAM(0));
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

pub fn is_open() -> bool {
    STATE.with(|s| s.try_borrow().map(|b| b.is_some()).unwrap_or(true))
}

/// The open sheet's kind.
pub fn kind() -> Option<view::Kind> {
    with(|s| s.sheet.kind)
}

/// The window, for the drop target.
pub fn hwnd() -> Option<HWND> {
    with(|s| s.hwnd)
}

pub fn frames() -> u64 {
    with(|s| s.frames).unwrap_or(0)
}

pub fn hovered() -> bool {
    with(|s| s.tracking).unwrap_or(false)
}

/// The height (logical px) `sheet` takes, laid out with this window's text, or GDI's.
pub fn height_of(sheet: &Sheet, scale: f32, rtl: bool) -> f32 {
    let mut text = GdiText::new(scale);
    view::layout(sheet, &mut text, scale, rtl).h
}

/// Shows `sheet` with its top left at `pos` (physical px), in a new window or
/// the open one (resized). Main thread only. False: no window could be made.
pub fn show(cfg: Config, sheet: Sheet, pos: (i32, i32)) -> bool {
    if is_open() {
        let same = with(|s| s.cfg.scale == cfg.scale && s.cfg.rtl == cfg.rtl).unwrap_or(false);
        if same {
            with(|s| unsafe {
                s.cfg.on_input = cfg.on_input;
                s.sheet = sheet;
                relayout(s, pos);
            });
            raise_events();
            return true;
        }
        close();
    }
    unsafe {
        static CLASS: std::sync::Once = std::sync::Once::new();
        CLASS.call_once(|| {
            let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
            let class = WNDCLASSW { lpfnWndProc: Some(proc), hCursor: cursor, lpszClassName: w!("GroovyNativeSheet"), ..Default::default() };
            RegisterClassW(&class);
        });
        let mut text = GdiText::new(cfg.scale);
        let frame = view::layout(&sheet, &mut text, cfg.scale, cfg.rtl);
        let (w, h) = ((view::W * cfg.scale).ceil() as u32, (frame.h * cfg.scale).ceil() as u32);
        let Ok(hwnd) =
            CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("GroovyNativeSheet"), w!("Groovy"), WS_POPUP, pos.0, pos.1, w as i32, h as i32, None, None, None, None)
        else {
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
            sheet,
            frame,
            hover: None,
            pressed: false,
            tracking: false,
            frames: 0,
            adapter: Some(accesskit_windows::Adapter::new(accesskit_windows::HWND(hwnd.0), false, Actions(hwnd.0 as isize))),
        };
        STATE.with(|s| *s.borrow_mut() = Some(state));
        with(|s| {
            region(s);
            render(s);
        });
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE);
    }
    raise_events();
    true
}

/// Closes the sheet: the window, its pixels and its fonts go.
pub fn close() {
    let gone = STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut b| b.take()));
    if let Some(s) = gone {
        unsafe {
            super::dropwin::revoke(s.hwnd);
            let _ = DestroyWindow(s.hwnd);
            let _ = DeleteObject(HGDIOBJ(s.bitmap.0));
            let _ = DeleteDC(s.dc);
        }
        drop(s);
    }
}

/// A new sheet in the open window (its size may change): laid out, cut and drawn again.
unsafe fn relayout(s: &mut State, pos: (i32, i32)) {
    s.frame = view::layout(&s.sheet, &mut s.text, s.cfg.scale, s.cfg.rtl);
    let (w, h) = ((view::W * s.cfg.scale).ceil() as u32, (s.frame.h * s.cfg.scale).ceil() as u32);
    if (w, h) != (s.canvas.w, s.canvas.h) {
        if let Some((dc, bitmap, bits)) = crate::native_island::win::section(w, h) {
            let _ = DeleteObject(HGDIOBJ(s.bitmap.0));
            let _ = DeleteDC(s.dc);
            (s.dc, s.bitmap, s.bits) = (dc, bitmap, bits);
            s.canvas = Canvas::new(w, h);
        }
    }
    let _ = SetWindowPos(s.hwnd, Some(HWND_TOPMOST), pos.0, pos.1, s.canvas.w as i32, s.canvas.h as i32, SWP_NOACTIVATE);
    s.hover = s.hover.filter(|i| *i < s.sheet.buttons.len());
    region(s);
    render(s);
}

/// The window (its blur and the mouse) is cut to the capsule.
unsafe fn region(s: &mut State) {
    let k = s.cfg.scale as f64;
    let p = view::panel(&s.frame);
    let pts: Vec<POINT> = crate::squircle::points(0.0, 0.0, p.w as f64 * k, p.h as f64 * k, 20.0 * k, 20.0 * k, 16)
        .into_iter()
        .map(|(x, y)| POINT { x: x.round() as i32, y: y.round() as i32 })
        .collect();
    let rgn = CreatePolygonRgn(&pts, WINDING);
    SetWindowRgn(s.hwnd, Some(rgn), true);
}

unsafe fn render(s: &mut State) {
    view::paint(&mut s.canvas, &s.sheet, &s.frame, &s.cfg.look, s.cfg.scale, s.cfg.rtl, s.hover, &mut s.text);
    let tree = view::tree(&s.sheet, &s.frame, s.cfg.scale);
    if let Some(events) = s.adapter.as_mut().and_then(|a| a.update_if_active(|| tree)) {
        EVENTS.with(|e| e.borrow_mut().push(events));
    }
    std::ptr::copy_nonoverlapping(s.canvas.px.as_ptr(), s.bits, s.canvas.px.len());
    let dc = GetDC(Some(s.hwnd));
    let _ = BitBlt(dc, 0, 0, s.canvas.w as i32, s.canvas.h as i32, Some(s.dc), 0, 0, SRCCOPY);
    ReleaseDC(Some(s.hwnd), dc);
    s.frames += 1;
}

unsafe fn track(s: &mut State) -> bool {
    if s.tracking {
        return false;
    }
    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: s.hwnd, dwHoverTime: 0 };
    let _ = TrackMouseEvent(&mut t);
    s.tracking = true;
    true
}

/// The act of button `i`, unless it is a question's option that only ticks (the caller redraws).
fn act_of(s: &State, i: usize) -> Option<Act> {
    s.sheet.buttons.get(i).map(|b| b.act)
}

/// A key while the sheet has the keyboard: a button's own key (Y / N), Enter for the main one.
fn key_act(s: &State, ch: char) -> Option<Act> {
    let up = ch.to_ascii_uppercase();
    s.sheet.buttons.iter().find(|b| b.key == Some(up)).map(|b| b.act)
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let at = || ((lparam.0 & 0xffff) as i16 as f32, ((lparam.0 >> 16) & 0xffff) as i16 as f32);
    let mut input: Option<Input> = None;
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
        WM_MOUSEMOVE => {
            let entered = with(|s| {
                let entered = track(s);
                let (x, y) = at();
                let h = view::hit(&s.frame, x / s.cfg.scale, y / s.cfg.scale);
                if h != s.hover {
                    s.hover = h;
                    render(s);
                }
                entered
            })
            .unwrap_or(false);
            if entered {
                input = Some(Input::Hover(true));
            }
        }
        WM_MOUSELEAVE => {
            with(|s| {
                s.tracking = false;
                if s.hover.take().is_some() {
                    render(s);
                }
            });
            input = Some(Input::Hover(false));
        }
        WM_LBUTTONDOWN => {
            with(|s| s.pressed = true);
            SetCapture(hwnd);
        }
        WM_LBUTTONUP => {
            let pressed = with(|s| std::mem::take(&mut s.pressed)).unwrap_or(false);
            let _ = ReleaseCapture();
            input = with(|s| {
                let (x, y) = at();
                let i = view::hit(&s.frame, x / s.cfg.scale, y / s.cfg.scale)?;
                pressed.then(|| act_of(s, i)).flatten().map(Input::Act)
            })
            .flatten();
        }
        WM_CAPTURECHANGED => {
            with(|s| s.pressed = false);
        }
        WM_A11Y => {
            input = with(|s| act_of(s, wparam.0)).flatten().map(Input::Act);
        }
        WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => input = Some(Input::Escape),
        WM_KEYDOWN if wparam.0 as u16 == VK_RETURN.0 => {
            input = with(|s| s.sheet.buttons.iter().rev().find(|b| b.tone == Tone::Primary).map(|b| b.act)).flatten().map(Input::Act);
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                input = with(|s| key_act(s, ch)).flatten().map(Input::Act);
            }
        }
        WM_GETOBJECT => {
            let mut initial = Initial(None);
            let answer = STATE.with(|st| {
                let mut b = st.try_borrow_mut().ok()?;
                let s = b.as_mut()?;
                initial.0 = Some(view::tree(&s.sheet, &s.frame, s.cfg.scale));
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
    if let Some(i) = input {
        // With the state released: the action may close or replace the sheet.
        let cb = STATE.with(|st| st.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.cfg.on_input.clone())));
        if let Some(cb) = cb {
            cb(i);
        }
    }
    LRESULT(0)
}
