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
use windows::Win32::Foundation::{COLORREF, FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::UI::Controls::RichEdit::{CFM_COLOR, CFM_FACE, CFM_SIZE, CHARFORMAT2W, EM_SETBKGNDCOLOR, EM_SETCHARFORMAT, MSFTEDIT_CLASS, SCF_ALL};
use windows::Win32::UI::Controls::EM_SETCUEBANNER;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_NEXT,
    VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowTextLengthW, GetWindowTextW, LoadCursorW, PostMessageW, RegisterClassW, SendMessageW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, GWLP_WNDPROC, HTCAPTION, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CHAR, WNDPROC,
    WS_CHILD, WS_VISIBLE, IDC_ARROW, SWP_NOACTIVATE, SWP_NOMOVE, SW_SHOW, WA_INACTIVE, WM_ACTIVATE, WM_CAPTURECHANGED,
    WM_ERASEBKGND, WM_KEYDOWN, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_SYSCHAR, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCLBUTTONDOWN, WM_PAINT, WNDCLASSW, WS_EX_APPWINDOW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_CLIPCHILDREN,
};

use super::model::{act_of, Act, Ctl, Page};
use super::view::{self, Frame, Mode, Target};
use crate::native_island::draw::Canvas;
use crate::native_island::home::paint::Look;
use crate::native_island::home::win::GdiText;

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_GETOBJECT: u32 = 0x003D;
/// A screen reader's click (wparam: the item) or focus (lparam 1), posted from AccessKit's thread.
const WM_A11Y: u32 = 0x8000 + 44;
/// The field being typed in ends (wparam: what ended it, `Done`).
const WM_FIELD_DONE: u32 = 0x8000 + 45;
const WM_KILLFOCUS: u32 = 0x0008;
const ES_AUTOHSCROLL: u32 = 0x0080;
const ES_PASSWORD: u32 = 0x0020;
const EM_SETPASSWORDCHAR: u32 = 0x00CC;
const EM_SETSEL: u32 = 0x00B1;
const EM_LIMITTEXT: u32 = 0x00C5;

/// How typing in a field ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Done {
    /// Esc: nothing is written.
    Cancel = 0,
    /// Enter: written.
    Enter = 1,
    /// Tab: written, and the keyboard moves on.
    Tab = 2,
    /// The keyboard went elsewhere (a click): a plain field is written, a secret is not.
    Away = 3,
}

/// The RichEdit typed in, over its field's capsule: made when the field is used, gone when it ends.
struct Edit {
    hwnd: HWND,
    item: usize,
    key: String,
    secret: bool,
}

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
    edit: Option<Edit>,
    /// The Coding Studio's editor, while the page shows a file (editor.rs).
    editor: Option<super::editor::Editor>,
    /// Msftedit.dll, loaded on the first field typed in and freed with the window.
    msftedit: HMODULE,
}

thread_local! {
    static EDIT_PROC: RefCell<WNDPROC> = const { RefCell::new(None) };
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

/// The Studio's editor, if the page shows one (and the state isn't already borrowed).
pub(super) fn with_editor<R>(f: impl FnOnce(&mut super::editor::Editor) -> R) -> Option<R> {
    with(|s| s.editor.as_mut().map(f)).flatten()
}

/// The editor's text as written to disk (`crlf`: the file's line ending). Main thread only.
pub fn editor_text(crlf: bool) -> Option<String> {
    with_editor(|e| crate::studio_ai::to_disk(&unsafe { super::editor::text(e.hwnd) }, crlf))
}

/// The editor's text was saved: its unsaved mark goes.
pub fn editor_saved() {
    with_editor(|e| unsafe { super::editor::saved(e) });
}

/// Finds `what` in the editor (selected, scrolled to, the keyboard there); false: not found or no editor.
pub fn editor_find(what: &str, forward: bool) -> bool {
    with_editor(|e| e.hwnd).is_some_and(|h| unsafe { super::editor::find(h, what, forward) })
}

/// CI's tour: types `s` at the end of the open file, as a person would.
#[cfg(feature = "ci")]
pub fn editor_type(s: &str) -> bool {
    let h = with_editor(|e| e.hwnd);
    if let Some(h) = h {
        unsafe { super::editor::type_at_end(h, s) };
    }
    h.is_some()
}

/// CI's tour: scrolls the page to the button or field `id` (the Studio's AI card, its proposals).
#[cfg(feature = "ci")]
pub fn reveal_ctl(id: &str) {
    with(|s| unsafe {
        let at = s.frame.items.iter().position(|it| match it.target {
            Target::Ctl(ci, ri, _) => match s.page.cards.get(ci).and_then(|c| c.rows.get(ri)).map(|r| &r.ctl) {
                Some(Ctl::Button { id: b, .. }) => b == id,
                Some(Ctl::Field { key, .. }) => key == id,
                _ => false,
            },
            _ => false,
        });
        if let Some(i) = at {
            s.scroll = view::reveal(&s.frame, i, s.scroll);
            render(s);
        }
    });
}

/// The page's editor item, its token and text, if it shows one.
fn editor_ctl(s: &State) -> Option<(usize, u64, std::sync::Arc<str>)> {
    s.frame.items.iter().enumerate().find_map(|(i, it)| match it.target {
        Target::Ctl(ci, ri, _) => match s.page.cards.get(ci).and_then(|c| c.rows.get(ri)).map(|r| &r.ctl) {
            Some(Ctl::Editor { token, text, .. }) => Some((i, *token, text.clone())),
            _ => None,
        },
        _ => None,
    })
}

/// The editor made, moved or gone with the page: made for a new file (token), moved as the page
/// scrolls (cut to its scrolled area), gone (its unsaved text kept) when the page has none.
unsafe fn sync_editor(s: &mut State) {
    let want = editor_ctl(s);
    if s.editor.as_ref().is_some_and(|e| want.as_ref().is_none_or(|(_, t, _)| *t != e.token)) {
        if let Some(e) = s.editor.take() {
            super::editor::destroy(e);
            if want.is_some() {
                // Another file (or the same one reloaded): what was typed in the old one isn't kept.
                super::editor::forget_draft();
            }
        }
    }
    let Some((i, token, text)) = want else { return };
    if s.editor.is_none() {
        if s.msftedit.is_invalid() {
            s.msftedit = LoadLibraryW(w!("Msftedit.dll")).unwrap_or_default();
        }
        s.editor = super::editor::make(s.hwnd, i, token, &text, s.cfg.scale);
    }
    let k = s.cfg.scale;
    let r = view::on_screen(&s.frame, &s.frame.items[i], s.scroll);
    let rect = (((r.x + 5.0) * k).round() as i32, ((r.y + 5.0) * k).round() as i32, ((r.w - 10.0) * k).round() as i32, ((r.h - 10.0) * k).round() as i32);
    let v = s.frame.view;
    let clip = ((v.x * k).round() as i32, (v.y * k).round() as i32, (v.w * k).round() as i32, (v.h * k).round() as i32);
    if let Some(e) = s.editor.as_mut() {
        e.item = i;
        super::editor::place(e, rect, clip, k);
    }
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

/// A shortcut is being recorded: key presses go to the glue as "sc:press" (none to the page).
static RECORDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn record(on: bool) {
    RECORDING.store(on, std::sync::atomic::Ordering::Relaxed);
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
        let Ok(hwnd) = CreateWindowExW(ex, w!("GroovyNativeSettings"), w!("Groovy"), WS_POPUP | WS_CLIPCHILDREN, pos.0, pos.1, w as i32, h as i32, None, None, None, None) else {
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
            edit: None,
            editor: None,
            msftedit: HMODULE::default(),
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
    if !same {
        end_edit(s, Done::Cancel);
    }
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
    // The same page drawn again (a sign-in's progress): typing goes on in its field, moved to where it is now.
    if let Some(key) = s.edit.as_ref().map(|e| e.key.clone()) {
        match field_item(s, &key) {
            Some(i) => {
                s.focus = Some(i);
                if let Some(e) = s.edit.as_mut() {
                    e.item = i;
                }
                place_edit(s);
            }
            None => {
                end_edit(s, Done::Cancel);
            }
        }
    }
    title(s);
    render(s);
}

/// The item of the field writing `key`, if the page has it.
fn field_item(s: &State, key: &str) -> Option<usize> {
    s.frame.items.iter().position(|it| match it.target {
        Target::Ctl(ci, ri, _) => matches!(s.page.cards.get(ci).and_then(|c| c.rows.get(ri)).map(|r| &r.ctl), Some(Ctl::Field { key: k, .. }) if k == key),
        _ => false,
    })
}

/// Where the RichEdit sits: inside its field's capsule, as the page is scrolled.
unsafe fn edit_rect(s: &State, i: usize) -> (i32, i32, i32, i32) {
    let k = s.cfg.scale;
    let r = view::on_screen(&s.frame, &s.frame.items[i], s.scroll);
    (((r.x + 9.0) * k).round() as i32, ((r.y + 6.0) * k).round() as i32, ((r.w - 18.0) * k).round() as i32, ((r.h - 11.0) * k).round() as i32)
}

unsafe fn place_edit(s: &State) {
    if let Some(e) = &s.edit {
        let (x, y, w, h) = edit_rect(s, e.item);
        let _ = SetWindowPos(e.hwnd, None, x, y, w, h, SWP_NOACTIVATE);
    }
}

/// Closes the window: its pixels and fonts go.
pub fn close() {
    let gone = STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut b| b.take()));
    if let Ok(mut g) = SHOWN.lock() {
        *g = None;
    }
    if let Some(mut s) = gone {
        unsafe {
            end_edit(&mut s, Done::Cancel);
            if let Some(e) = s.editor.take() {
                super::editor::destroy(e);
            }
            let _ = DestroyWindow(s.hwnd);
            let _ = DeleteObject(HGDIOBJ(s.bitmap.0));
            let _ = DeleteDC(s.dc);
            let lib = s.msftedit;
            drop(s);
            if !lib.is_invalid() {
                let _ = FreeLibrary(lib);
            }
        }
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
    sync_editor(s);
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

/// What using item `i` does (a field: typing in it begins).
unsafe fn act(s: &mut State, i: usize) -> Option<Act> {
    match s.frame.items.get(i)?.target {
        Target::Close => Some(Act::Close),
        Target::Nav(n) => view::nav_id(n).map(Act::Go),
        Target::Ctl(ci, ri, opt) => {
            let ctl = s.page.cards.get(ci)?.rows.get(ri)?.ctl.clone();
            if let Ctl::Field { key, value, hint, secret, .. } = ctl {
                begin_edit(s, i, key, &value, &hint, secret);
                return None;
            }
            if let (Ctl::Editor { .. }, Some(e)) = (&ctl, &s.editor) {
                let _ = SetFocus(Some(e.hwnd));
                return None;
            }
            act_of(&ctl, opt)
        }
    }
}

/// Puts the system's RichEdit over field `i`, its text selected (a secret starts empty, masked).
unsafe fn begin_edit(s: &mut State, i: usize, key: String, value: &str, hint: &str, secret: bool) {
    if s.edit.as_ref().is_some_and(|e| e.item == i) {
        return;
    }
    end_edit(s, Done::Away);
    s.focus = Some(i);
    s.scroll = view::reveal(&s.frame, i, s.scroll);
    render(s);
    if s.msftedit.is_invalid() {
        s.msftedit = LoadLibraryW(w!("Msftedit.dll")).unwrap_or_default();
    }
    let (x, y, w, h) = edit_rect(s, i);
    let mut style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL);
    if secret {
        style |= WINDOW_STYLE(ES_PASSWORD);
    }
    let Ok(edit) = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        MSFTEDIT_CLASS,
        w!(""),
        style,
        x,
        y,
        w,
        h,
        Some(s.hwnd),
        None,
        None,
        None,
    ) else {
        crate::log::line(format!("native settings: typing in {key}: the field could not be made"));
        return;
    };
    // The capsule's colour as it shows (a child window can't be see-through), white text, the UI font.
    let back: u32 = if s.cfg.look.backdrop == crate::native_island::home::paint::Backdrop::Solid { 0x0013_1210 } else { 0x0010_0E0D };
    SendMessageW(edit, EM_SETBKGNDCOLOR, Some(WPARAM(0)), Some(LPARAM(back as isize)));
    let mut cf = CHARFORMAT2W::default();
    cf.Base.cbSize = std::mem::size_of::<CHARFORMAT2W>() as u32;
    cf.Base.dwMask = CFM_COLOR | CFM_FACE | CFM_SIZE;
    cf.Base.crTextColor = COLORREF(0x00F8F6F5);
    cf.Base.yHeight = 195;
    for (n, c) in "Segoe UI".encode_utf16().enumerate() {
        cf.Base.szFaceName[n] = c;
    }
    SendMessageW(edit, EM_SETCHARFORMAT, Some(WPARAM(SCF_ALL as usize)), Some(LPARAM(&cf as *const _ as isize)));
    SendMessageW(edit, EM_LIMITTEXT, Some(WPARAM(2000)), Some(LPARAM(0)));
    if secret {
        SendMessageW(edit, EM_SETPASSWORDCHAR, Some(WPARAM('•' as usize)), Some(LPARAM(0)));
    } else if !value.is_empty() {
        let v: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = SetWindowTextW(edit, windows::core::PCWSTR(v.as_ptr()));
        SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
    }
    let cue: Vec<u16> = hint.encode_utf16().chain(std::iter::once(0)).collect();
    SendMessageW(edit, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(cue.as_ptr() as isize)));
    let old = SetWindowLongPtrW(edit, GWLP_WNDPROC, field_proc as *const () as usize as isize);
    EDIT_PROC.with(|p| *p.borrow_mut() = std::mem::transmute::<isize, WNDPROC>(old));
    let _ = SetFocus(Some(edit));
    // Which field is being typed in and whether the keyboard reached it; never what is typed.
    crate::log::line(format!("native settings: typing in {key} (keyboard there: {}, window in front: {})", GetFocus() == edit, foreground(s.hwnd)));
    s.edit = Some(Edit { hwnd: edit, item: i, key, secret });
    crate::native_island::chat::win::opaque(edit);
}

/// Ends typing: the field's text as its Set (unless cancelled, or a secret left by a click), the RichEdit gone.
unsafe fn end_edit(s: &mut State, how: Done) -> Option<Act> {
    let e = s.edit.take()?;
    let n = GetWindowTextLengthW(e.hwnd).max(0) as usize;
    let mut buf = vec![0u16; n + 1];
    let got = GetWindowTextW(e.hwnd, &mut buf).max(0) as usize;
    let text = String::from_utf16_lossy(&buf[..got]).trim().to_string();
    // A secret's characters don't stay in memory here: the buffer and the control are wiped.
    buf.iter_mut().for_each(|c| *c = 0);
    if e.secret {
        let _ = SetWindowTextW(e.hwnd, w!(""));
    }
    let _ = DestroyWindow(e.hwnd);
    if foreground(s.hwnd) {
        let _ = SetFocus(Some(s.hwnd));
    }
    render(s);
    crate::log::line(format!("native settings: typing in {} ended ({how:?}, empty: {})", e.key, text.is_empty()));
    let write = match how {
        Done::Cancel => false,
        Done::Away => !e.secret,
        Done::Enter | Done::Tab => true,
    };
    // An empty secret writes nothing (removing one is its own button).
    (write && !(e.secret && text.is_empty())).then(|| Act::Set(e.key, serde_json::Value::String(text)))
}

/// Whether the keyboard is in the Settings window (not gone to another app).
unsafe fn foreground(hwnd: HWND) -> bool {
    windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == hwnd
}

/// The field's keys: Enter writes it, Tab writes and moves on, Esc leaves it as it was.
unsafe extern "system" fn field_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let parent = windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd).unwrap_or_default();
    let done = |how: Done| {
        let _ = PostMessageW(Some(parent), WM_FIELD_DONE, WPARAM(how as usize), LPARAM(hwnd.0 as isize));
    };
    match msg {
        WM_KEYDOWN if wparam.0 as u16 == VK_RETURN.0 => {
            done(Done::Enter);
            return LRESULT(0);
        }
        WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
            done(Done::Cancel);
            return LRESULT(0);
        }
        WM_KEYDOWN if wparam.0 as u16 == VK_TAB.0 => {
            done(Done::Tab);
            return LRESULT(0);
        }
        WM_CHAR if matches!(wparam.0, 0x0D | 0x1B | 0x09) => return LRESULT(0),
        WM_KILLFOCUS => done(Done::Away),
        _ => {}
    }
    let old = EDIT_PROC.with(|p| *p.borrow());
    let r = CallWindowProcW(old, hwnd, msg, wparam, lparam);
    if crate::native_island::chat::win::repaints(msg) {
        crate::native_island::chat::win::opaque(hwnd);
    }
    r
}

unsafe fn set_focus(s: &mut State, i: Option<usize>) {
    s.focus = i;
    if let Some(i) = i {
        s.scroll = view::reveal(&s.frame, i, s.scroll);
    }
    render(s);
    // Tabbing onto the editor puts the keyboard in it (Esc gives it back).
    if let Some(e) = s.editor.as_ref().filter(|e| Some(e.item) == i) {
        let _ = SetFocus(Some(e.hwnd));
    }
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
    // What was done, in order (a field left by a click is written before the click's own act).
    let mut out: Vec<Act> = Vec::new();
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
                out.push(Act::Close);
            } else if (wparam.0 & 0xffff) as u32 != WA_INACTIVE && with(|s| s.editor.is_some()).unwrap_or(false) {
                // Back to the Studio: was the open file changed by something else meanwhile?
                out.push(Act::Press("studio:check".into()));
                let _ = DefWindowProcW(hwnd, msg, wparam, lparam);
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
        WM_FIELD_DONE => {
            let how = match wparam.0 {
                1 => Done::Enter,
                2 => Done::Tab,
                3 => Done::Away,
                _ => Done::Cancel,
            };
            out.extend(
                with(|s| {
                // A stale end (the RichEdit before this one, losing the keyboard as it went) is ignored.
                if s.edit.as_ref().map(|e| e.hwnd.0 as isize) != Some(lparam.0) {
                    return None;
                }
                let item = s.edit.as_ref().map(|e| e.item);
                let a = end_edit(s, how);
                if how == Done::Tab {
                    let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                    let stops = &s.frame.stops;
                    if let Some(at) = item.and_then(|i| stops.iter().position(|&x| x == i)) {
                        let n = stops.len();
                        let next = stops[if shift { (at + n - 1) % n } else { (at + 1) % n }];
                        set_focus(s, Some(next));
                    }
                } else if how != Done::Away {
                    s.focus = item;
                    render(s);
                }
                a
            })
            .flatten(),
            );
        }
        super::editor::WM_EDITOR_SAVE => out.push(Act::Press("studio:save".into())),
        super::editor::WM_EDITOR_RELAYOUT => {
            with(|s| sync_editor(s));
        }
        super::editor::WM_EDITOR_DIRTY => out.push(Act::Set("studio:dirty".into(), serde_json::json!(wparam.0 == 1))),
        super::editor::WM_EDITOR_FIND => {
            with(|s| {
                if let Some(i) = field_item(s, "studio:find") {
                    if let Target::Ctl(ci, ri, _) = s.frame.items[i].target {
                        if let Ctl::Field { key, value, hint, secret, .. } = s.page.cards[ci].rows[ri].ctl.clone() {
                            begin_edit(s, i, key, &value, &hint, secret);
                        }
                    }
                }
            });
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xffff) as i16 as f32;
            with(|s| {
                // The field would stay where it was: typing ends (written, as a click away).
                out.extend(end_edit(s, Done::Away));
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
                if s.editor.as_ref().is_some_and(|e| GetFocus() == e.hwnd) {
                    let _ = SetFocus(Some(s.hwnd));
                }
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
            // The press is read before ReleaseCapture: it sends WM_CAPTURECHANGED at once, which
            // clears it (read after, no click in Settings ever did anything).
            let pressed = with(|s| s.pressed.take()).flatten();
            let _ = ReleaseCapture();
            let (x, y) = at();
            if let Some(acts) = with(|s| {
                let mut acts = Vec::new();
                let h = view::hit(&s.frame, s.scroll, x / s.cfg.scale, y / s.cfg.scale);
                // A click anywhere but the field being typed in ends it.
                if s.edit.as_ref().is_some_and(|e| Some(e.item) != h) {
                    acts.extend(end_edit(s, Done::Away));
                }
                if let (Some(p), Some(h)) = (pressed, h) {
                    if p == h {
                        s.focus = Some(h);
                        acts.extend(act(s, h));
                    }
                }
                acts
            }) {
                out.extend(acts);
            }
        }
        WM_CAPTURECHANGED => {
            with(|s| s.pressed = None);
        }
        WM_A11Y => {
            out.extend(
                with(|s| {
                    if lparam.0 == 1 {
                        set_focus(s, Some(wparam.0).filter(|i| *i < s.frame.items.len()));
                        None
                    } else {
                        act(s, wparam.0)
                    }
                })
                .flatten(),
            );
        }
        // Recording a shortcut (General → Shortcuts): the next press, whatever it is, goes to the
        // glue with the modifiers held (model::record_press reads it); Alt's own keys too.
        WM_KEYDOWN | WM_SYSKEYDOWN if RECORDING.load(std::sync::atomic::Ordering::Relaxed) => {
            let held = |vk: u16| GetKeyState(vk as i32) < 0;
            let press = serde_json::json!([wparam.0 as u16, held(VK_CONTROL.0), held(VK_MENU.0), held(VK_SHIFT.0), held(VK_LWIN.0) || held(VK_RWIN.0)]);
            out.push(Act::Set("sc:press".into(), press));
        }
        WM_SYSKEYUP | WM_SYSCHAR if RECORDING.load(std::sync::atomic::Ordering::Relaxed) => {}
        WM_KEYDOWN => {
            out.extend(with(|s| key(s, wparam.0 as u16)).flatten());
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
    for a in out {
        // With the state released: the act may close the window or show another page.
        let cb = STATE.with(|st| st.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.cfg.on_act.clone())));
        if let Some(cb) = cb {
            cb(a);
        }
    }
    LRESULT(0)
}
