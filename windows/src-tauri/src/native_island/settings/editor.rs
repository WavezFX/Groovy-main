// The Coding Studio's file editor on the native Settings window (Rust UI stage 6,
// item 3): the system's RichEdit (Msftedit.dll, already loaded for the fields),
// many lines, plain text, Consolas, no word wrap, multi-level undo and redo
// (Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z), Tab / Shift+Tab indenting the lines
// selected, Enter keeping the indent, Ctrl+F to the page's Find field, F3 /
// Shift+F3 to the next / previous match, Ctrl+S saving, Esc back to the page.
// Line numbers are a small child window beside it, painted only when the lines
// shown change, with a thin bar for where the file is scrolled to. Made when the
// page shows a file and destroyed when it doesn't, with the window; no timer:
// nothing is drawn at rest. The text never round-trips through the page: the
// page's Ctl::Editor carries a token, and only a new token (a file opened or
// reloaded) puts its text in. Unsaved text survives leaving the page (`DRAFT`).

use std::cell::RefCell;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetTextMetricsW, InvalidateRect, SelectObject, SetBkMode, SetTextColor, TextOutW,
    UpdateWindow, HFONT, HGDIOBJ, PAINTSTRUCT, TEXTMETRICW, TRANSPARENT,
};
use windows::Win32::UI::Controls::RichEdit::{CFM_COLOR, CFM_FACE, CFM_SIZE, CHARFORMAT2W, EM_SETBKGNDCOLOR, EM_SETCHARFORMAT, MSFTEDIT_CLASS, SCF_ALL};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus, VK_CONTROL, VK_ESCAPE, VK_F3, VK_LBUTTON, VK_RETURN, VK_SHIFT, VK_TAB};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetParent, GetWindowTextLengthW, GetWindowTextW, LoadCursorW, PostMessageW, RegisterClassW,
    SendMessageW, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, GWLP_WNDPROC, IDC_ARROW, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNA, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_CHAR, WM_HSCROLL, WM_KEYDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_TIMER, WM_VSCROLL, WNDCLASSW, WNDPROC, WS_CHILD, WS_VISIBLE,
};

use crate::studio_ai;

/// Posted to the Settings window: Ctrl+S, Ctrl+F, and the unsaved mark changing (wparam 1 / 0).
pub const WM_EDITOR_SAVE: u32 = 0x8000 + 46;
pub const WM_EDITOR_FIND: u32 = 0x8000 + 47;
pub const WM_EDITOR_DIRTY: u32 = 0x8000 + 48;
/// The line numbers need another digit (or one fewer): the editor is placed again.
pub const WM_EDITOR_RELAYOUT: u32 = 0x8000 + 49;

const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;
const ES_AUTOHSCROLL: u32 = 0x0080;
const ES_NOHIDESEL: u32 = 0x0100;
const ES_WANTRETURN: u32 = 0x1000;
const EM_SETSEL: u32 = 0x00B1;
const EM_SCROLLCARET: u32 = 0x00B7;
const EM_GETMODIFY: u32 = 0x00B8;
const EM_SETMODIFY: u32 = 0x00B9;
const EM_GETLINECOUNT: u32 = 0x00BA;
const EM_LINEINDEX: u32 = 0x00BB;
const EM_LINELENGTH: u32 = 0x00C1;
const EM_REPLACESEL: u32 = 0x00C2;
const EM_GETLINE: u32 = 0x00C4;
const EM_EMPTYUNDOBUFFER: u32 = 0x00CD;
const EM_GETFIRSTVISIBLELINE: u32 = 0x00CE;
const EM_POSFROMCHAR: u32 = 0x00D6;
const EM_EXGETSEL: u32 = 0x0434;
const EM_EXLIMITTEXT: u32 = 0x0435;
const EM_EXLINEFROMCHAR: u32 = 0x0436;
const EM_EXSETSEL: u32 = 0x0437;
const EM_GETSELTEXT: u32 = 0x043E;
const EM_SETTARGETDEVICE: u32 = 0x0448;
const EM_SETUNDOLIMIT: u32 = 0x0452;
const EM_REDO: u32 = 0x0454;
const EM_SETTEXTMODE: u32 = 0x0459;
const EM_FINDTEXTEXW: u32 = 0x047C;
const TM_PLAINTEXT: usize = 1;
const TM_MULTILEVELUNDO: usize = 8;
const TM_MULTICODEPAGE: usize = 32;
const FR_DOWN: usize = 1;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CharRange {
    min: i32,
    max: i32,
}

#[repr(C)]
struct FindTextEx {
    chrg: CharRange,
    text: *const u16,
    found: CharRange,
}

#[repr(C)]
#[derive(Default)]
struct PointL {
    x: i32,
    y: i32,
}

/// The capsule's colour as it shows (a child window can't be see-through): the fields' own.
pub const BACK: u32 = 0x0010_0E0D;
const INK: u32 = 0x00F8F6F5;
const NUMBERS: u32 = 0x009C938E;

pub struct Editor {
    pub hwnd: HWND,
    gutter: HWND,
    pub token: u64,
    pub item: usize,
    font: HFONT,
    /// What the gutter last showed (first line, line count), and the unsaved mark last sent.
    shown: (i32, i32),
    dirty: bool,
    /// Where it was last put (its box, the page's area), so a repaint that moves nothing moves nothing.
    pub placed: Option<((i32, i32, i32, i32), (i32, i32, i32, i32))>,
}

thread_local! {
    static PROC: RefCell<WNDPROC> = const { RefCell::new(None) };
    /// The unsaved text of the file whose token it is, kept when the page is left.
    static DRAFT: RefCell<Option<(u64, String)>> = const { RefCell::new(None) };
    /// The last thing looked for (F3 looks for it again).
    static FIND: RefCell<String> = const { RefCell::new(String::new()) };
    /// The open editor's gutter, for its paint (the editor is the State's).
    static GUTTER: RefCell<Option<(HWND, HWND, HFONT)>> = const { RefCell::new(None) };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn send(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    SendMessageW(h, msg, Some(WPARAM(w)), Some(LPARAM(l))).0
}

/// The gutter's width in px for `lines` lines at `scale`.
fn gutter_w(lines: i32, scale: f32) -> i32 {
    ((studio_ai::gutter_digits(lines.max(1) as usize) as f32 * 7.4 + 16.0) * scale).round() as i32
}

/// Makes the editor (its gutter too) as a child of `parent`, with `text` (or the draft kept for `token`).
pub unsafe fn make(parent: HWND, item: usize, token: u64, text: &str, scale: f32) -> Option<Editor> {
    static CLASS: std::sync::Once = std::sync::Once::new();
    CLASS.call_once(|| {
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(gutter_proc), hCursor: cursor, lpszClassName: w!("GroovyStudioGutter"), ..Default::default() });
    });
    let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_MULTILINE | ES_AUTOVSCROLL | ES_AUTOHSCROLL | ES_WANTRETURN | ES_NOHIDESEL);
    let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), MSFTEDIT_CLASS, w!(""), style, 0, 0, 10, 10, Some(parent), None, None, None).ok()?;
    let Ok(gutter) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("GroovyStudioGutter"), w!(""), WS_CHILD | WS_VISIBLE, 0, 0, 10, 10, Some(parent), None, None, None) else {
        let _ = DestroyWindow(hwnd);
        return None;
    };
    // Plain text with many undo levels (only while it is empty), no wrap, the save limit.
    send(hwnd, EM_SETTEXTMODE, TM_PLAINTEXT | TM_MULTILEVELUNDO | TM_MULTICODEPAGE, 0);
    send(hwnd, EM_SETUNDOLIMIT, 500, 0);
    send(hwnd, EM_SETTARGETDEVICE, 0, 1);
    send(hwnd, EM_EXLIMITTEXT, 0, studio_ai::SAVE_MAX_BYTES as isize);
    send(hwnd, EM_SETBKGNDCOLOR, 0, BACK as isize);
    let mut cf = CHARFORMAT2W::default();
    cf.Base.cbSize = std::mem::size_of::<CHARFORMAT2W>() as u32;
    cf.Base.dwMask = CFM_COLOR | CFM_FACE | CFM_SIZE;
    cf.Base.crTextColor = COLORREF(INK);
    cf.Base.yHeight = 200; // 10 pt; RichEdit scales it with the window's DPI.
    for (n, c) in "Consolas".encode_utf16().enumerate() {
        cf.Base.szFaceName[n] = c;
    }
    send(hwnd, EM_SETCHARFORMAT, SCF_ALL as usize, &cf as *const _ as isize);
    let draft = DRAFT.with(|d| d.borrow_mut().take()).filter(|(t, _)| *t == token);
    let kept = draft.is_some();
    let body = draft.map(|(_, t)| t).unwrap_or_else(|| text.to_string());
    let v = wide(&body);
    let _ = SetWindowTextW(hwnd, PCWSTR(v.as_ptr()));
    send(hwnd, EM_EMPTYUNDOBUFFER, 0, 0);
    send(hwnd, EM_SETMODIFY, kept as usize, 0);
    send(hwnd, EM_SETSEL, 0, 0);
    let font = CreateFontW((-13.3 * scale).round() as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Consolas"));
    let old = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, edit_proc as *const () as usize as isize);
    PROC.with(|p| *p.borrow_mut() = std::mem::transmute::<isize, WNDPROC>(old));
    GUTTER.with(|g| *g.borrow_mut() = Some((gutter, hwnd, font)));
    crate::log::line(format!("native settings: the Studio's editor made ({} lines{})", send(hwnd, EM_GETLINECOUNT, 0, 0), if kept { ", its unsaved text kept" } else { "" }));
    Some(Editor { hwnd, gutter, token, item, font, shown: (-1, -1), dirty: kept, placed: None })
}

/// Puts the editor in `r` (window px: x, y, w, h), cut to `clip` (the page's scrolled area), hidden outside it.
pub unsafe fn place(e: &mut Editor, r: (i32, i32, i32, i32), clip: (i32, i32, i32, i32), scale: f32) {
    if e.placed == Some((r, clip)) {
        return;
    }
    e.placed = Some((r, clip));
    let lines = send(e.hwnd, EM_GETLINECOUNT, 0, 0) as i32;
    let gw = gutter_w(lines, scale);
    let (x, y, w, h) = r;
    let top = y.max(clip.1);
    let bottom = (y + h).min(clip.1 + clip.3);
    if bottom <= top {
        let _ = ShowWindow(e.hwnd, SW_HIDE);
        let _ = ShowWindow(e.gutter, SW_HIDE);
        return;
    }
    // Only the part inside the page's scrolled area: the windows are cut to it (RichEdit paints
    // past a window region, so none is used), fewer lines showing as the box scrolls away.
    for (hw, (cx, cw)) in [(e.gutter, (x, gw)), (e.hwnd, (x + gw, w - gw))] {
        let _ = SetWindowPos(hw, None, cx, top, cw.max(1), bottom - top, SWP_NOACTIVATE);
        let _ = ShowWindow(hw, SW_SHOWNA);
    }
    crate::native_island::chat::win::opaque(e.hwnd);
    let _ = InvalidateRect(Some(e.gutter), None, true);
}

/// The editor and its gutter go; unsaved text is kept for its token.
pub unsafe fn destroy(e: Editor) {
    if send(e.hwnd, EM_GETMODIFY, 0, 0) != 0 {
        let t = text(e.hwnd);
        DRAFT.with(|d| *d.borrow_mut() = Some((e.token, t)));
    }
    GUTTER.with(|g| *g.borrow_mut() = None);
    let _ = DestroyWindow(e.hwnd);
    let _ = DestroyWindow(e.gutter);
    let _ = DeleteObject(HGDIOBJ(e.font.0));
}

/// A draft no longer wanted (the file saved, reloaded or another opened).
pub fn forget_draft() {
    DRAFT.with(|d| *d.borrow_mut() = None);
}

/// The editor's text as RichEdit holds it (paragraphs end in CR).
pub unsafe fn text(hwnd: HWND) -> String {
    let n = GetWindowTextLengthW(hwnd).max(0) as usize;
    let mut buf = vec![0u16; n + 1];
    let got = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
    String::from_utf16_lossy(&buf[..got])
}

/// Saved: the unsaved mark goes.
pub unsafe fn saved(e: &mut Editor) {
    send(e.hwnd, EM_SETMODIFY, 0, 0);
    e.dirty = false;
    forget_draft();
}

/// Selects the next (or previous) `what` after the selection, round to the start; false: not in the file.
pub unsafe fn find(hwnd: HWND, what: &str, forward: bool) -> bool {
    if what.is_empty() {
        return false;
    }
    FIND.with(|f| *f.borrow_mut() = what.to_string());
    let needle = wide(what);
    let mut sel = CharRange::default();
    send(hwnd, EM_EXGETSEL, 0, &mut sel as *mut _ as isize);
    let tries = if forward { [CharRange { min: sel.max, max: -1 }, CharRange { min: 0, max: -1 }] } else { [CharRange { min: sel.min, max: 0 }, CharRange { min: -1, max: 0 }] };
    for chrg in tries {
        let mut ft = FindTextEx { chrg, text: needle.as_ptr(), found: CharRange::default() };
        let at = send(hwnd, EM_FINDTEXTEXW, if forward { FR_DOWN } else { 0 }, &mut ft as *mut _ as isize);
        if at >= 0 {
            send(hwnd, EM_EXSETSEL, 0, &ft.found as *const _ as isize);
            send(hwnd, EM_SCROLLCARET, 0, 0);
            let _ = SetFocus(Some(hwnd));
            return true;
        }
    }
    false
}

/// CI's tour: types `s` at the end as a person would (one undoable step), the unsaved mark follows.
pub unsafe fn type_at_end(hwnd: HWND, s: &str) {
    let _ = SetFocus(Some(hwnd));
    let end = GetWindowTextLengthW(hwnd).max(0) as usize;
    send(hwnd, EM_SETSEL, end, end as isize);
    let v = wide(s);
    send(hwnd, EM_REPLACESEL, 1, v.as_ptr() as isize);
}

/// Line `n`'s text (RichEdit's EM_GETLINE, without its end).
unsafe fn line(hwnd: HWND, n: i32) -> String {
    let idx = send(hwnd, EM_LINEINDEX, n as usize, 0);
    let len = send(hwnd, EM_LINELENGTH, idx.max(0) as usize, 0).max(0) as usize;
    let mut buf = vec![0u16; len.max(1) + 2];
    buf[0] = buf.len() as u16;
    let got = send(hwnd, EM_GETLINE, n as usize, buf.as_mut_ptr() as isize).max(0) as usize;
    String::from_utf16_lossy(&buf[..got.min(buf.len())]).trim_end_matches(['\r', '\n']).to_string()
}

fn ctrl() -> bool {
    unsafe { GetKeyState(VK_CONTROL.0 as i32) < 0 }
}

fn shift() -> bool {
    unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 }
}

/// Tab / Shift+Tab: two spaces at the caret, or the selected lines indented or outdented in one undo step.
unsafe fn indent(hwnd: HWND, out: bool) {
    let mut sel = CharRange::default();
    send(hwnd, EM_EXGETSEL, 0, &mut sel as *mut _ as isize);
    let l1 = send(hwnd, EM_EXLINEFROMCHAR, 0, sel.min as isize) as i32;
    let mut l2 = send(hwnd, EM_EXLINEFROMCHAR, 0, sel.max as isize) as i32;
    if l2 > l1 && send(hwnd, EM_LINEINDEX, l2 as usize, 0) as i32 == sel.max {
        l2 -= 1;
    }
    if l1 == l2 && !out {
        let v = wide(studio_ai::INDENT);
        send(hwnd, EM_REPLACESEL, 1, v.as_ptr() as isize);
        return;
    }
    let start = send(hwnd, EM_LINEINDEX, l1 as usize, 0) as i32;
    let last = send(hwnd, EM_LINEINDEX, l2 as usize, 0) as i32;
    let end = last + send(hwnd, EM_LINELENGTH, last.max(0) as usize, 0) as i32;
    send(hwnd, EM_EXSETSEL, 0, &CharRange { min: start, max: end } as *const _ as isize);
    let mut buf = vec![0u16; (end - start).max(0) as usize + 1];
    let got = send(hwnd, EM_GETSELTEXT, 0, buf.as_mut_ptr() as isize).max(0) as usize;
    let block = String::from_utf16_lossy(&buf[..got.min(buf.len())]);
    let lines: Vec<String> = block
        .split('\r')
        .map(|l| if out { l.chars().skip(studio_ai::outdent(l)).collect() } else { format!("{}{l}", studio_ai::INDENT) })
        .collect();
    let joined = lines.join("\r");
    let v = wide(&joined);
    send(hwnd, EM_REPLACESEL, 1, v.as_ptr() as isize);
    let n = joined.encode_utf16().count() as i32;
    send(hwnd, EM_EXSETSEL, 0, &CharRange { min: start, max: start + n } as *const _ as isize);
}

/// Enter: a new line with the indent the line before the caret wants.
unsafe fn new_line(hwnd: HWND) {
    let mut sel = CharRange::default();
    send(hwnd, EM_EXGETSEL, 0, &mut sel as *mut _ as isize);
    let n = send(hwnd, EM_EXLINEFROMCHAR, 0, sel.min as isize) as i32;
    let idx = send(hwnd, EM_LINEINDEX, n as usize, 0) as i32;
    let before: String = line(hwnd, n).chars().take((sel.min - idx).max(0) as usize).collect();
    let v = wide(&format!("\r{}", studio_ai::auto_indent(&before)));
    send(hwnd, EM_REPLACESEL, 1, v.as_ptr() as isize);
}

unsafe extern "system" fn edit_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let parent = GetParent(hwnd).unwrap_or_default();
    let post = |m: u32, w: usize| {
        let _ = PostMessageW(Some(parent), m, WPARAM(w), LPARAM(0));
    };
    let vk = wparam.0 as u16;
    let handled = match msg {
        WM_KEYDOWN if vk == VK_TAB.0 && !ctrl() => {
            indent(hwnd, shift());
            true
        }
        WM_KEYDOWN if vk == VK_RETURN.0 && !ctrl() => {
            new_line(hwnd);
            true
        }
        WM_KEYDOWN if vk == VK_ESCAPE.0 => {
            // Back to the page (the window's own Esc closes it from there).
            let _ = SetFocus(Some(parent));
            true
        }
        WM_KEYDOWN if vk == VK_F3.0 => {
            let what = FIND.with(|f| f.borrow().clone());
            if !what.is_empty() {
                find(hwnd, &what, !shift());
            }
            true
        }
        WM_KEYDOWN if ctrl() && vk == b'S' as u16 => {
            post(WM_EDITOR_SAVE, 0);
            true
        }
        WM_KEYDOWN if ctrl() && vk == b'F' as u16 => {
            post(WM_EDITOR_FIND, 0);
            true
        }
        WM_KEYDOWN if ctrl() && (vk == b'Y' as u16 || (vk == b'Z' as u16 && shift())) => {
            send(hwnd, EM_REDO, 0, 0);
            true
        }
        // Their characters (Tab, Enter, Ctrl+S's, Ctrl+F's, Ctrl+Y's, Esc) are done above.
        WM_CHAR if matches!(wparam.0, 0x09 | 0x0D | 0x13 | 0x06 | 0x19 | 0x1A | 0x1B) && (wparam.0 != 0x1A || shift()) => true,
        _ => false,
    };
    let r = if handled {
        LRESULT(0)
    } else {
        let old = PROC.with(|p| *p.borrow());
        CallWindowProcW(old, hwnd, msg, wparam, lparam)
    };
    let dragging = msg == WM_TIMER || msg == WM_MOUSEMOVE;
    if crate::native_island::chat::win::repaints(msg) || matches!(msg, WM_MOUSEWHEEL | WM_VSCROLL | WM_HSCROLL) || (dragging && GetKeyState(VK_LBUTTON.0 as i32) < 0) {
        crate::native_island::chat::win::opaque(hwnd);
        changed(hwnd, &post);
    }
    r
}

/// After a key, a click or a scroll: the gutter follows the lines shown, the page the unsaved mark.
unsafe fn changed(hwnd: HWND, post: &dyn Fn(u32, usize)) {
    let first = send(hwnd, EM_GETFIRSTVISIBLELINE, 0, 0) as i32;
    let count = send(hwnd, EM_GETLINECOUNT, 0, 0) as i32;
    let dirty = send(hwnd, EM_GETMODIFY, 0, 0) != 0;
    let (gutter, moved, mark) = super::win::with_editor(|e| {
        if e.shown.1 >= 0 && studio_ai::gutter_digits(e.shown.1.max(1) as usize) != studio_ai::gutter_digits(count.max(1) as usize) {
            e.placed = None;
            post(WM_EDITOR_RELAYOUT, 0);
        }
        let moved = e.shown != (first, count);
        e.shown = (first, count);
        let mark = (e.dirty != dirty).then_some(dirty);
        e.dirty = dirty;
        (e.gutter, moved, mark)
    })
    .unwrap_or((HWND::default(), false, None));
    if moved && !gutter.is_invalid() {
        let _ = InvalidateRect(Some(gutter), None, true);
        let _ = UpdateWindow(gutter);
    }
    if let Some(d) = mark {
        post(WM_EDITOR_DIRTY, d as usize);
    }
}

/// The line numbers: each line shown, at the height RichEdit puts it, and where the file is scrolled to.
unsafe extern "system" fn gutter_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg != WM_PAINT {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let brush = CreateSolidBrush(COLORREF(BACK));
    FillRect(dc, &rc, brush);
    let _ = DeleteObject(HGDIOBJ(brush.0));
    if let Some((_, edit, font)) = GUTTER.with(|g| *g.borrow()) {
        let old = SelectObject(dc, HGDIOBJ(font.0));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(NUMBERS));
        let first = send(edit, EM_GETFIRSTVISIBLELINE, 0, 0) as i32;
        let count = send(edit, EM_GETLINECOUNT, 0, 0) as i32;
        let digits = studio_ai::gutter_digits(count.max(1) as usize);
        let mut shown = 0;
        let mut tm = TEXTMETRICW::default();
        let _ = GetTextMetricsW(dc, &mut tm);
        let (mut last, mut step) = (i32::MIN, tm.tmHeight.max(1));
        for n in first..count {
            let idx = send(edit, EM_LINEINDEX, n as usize, 0);
            if idx < 0 {
                break;
            }
            let mut pt = PointL::default();
            send(edit, EM_POSFROMCHAR, &mut pt as *mut _ as usize, idx);
            // The empty last line (its index is the text's end) is placed on the line before it.
            if last != i32::MIN && pt.y <= last {
                pt.y = last + step;
            } else if last != i32::MIN {
                step = pt.y - last;
            }
            last = pt.y;
            if pt.y > rc.bottom {
                break;
            }
            let s: Vec<u16> = format!("{:>digits$}", n + 1).encode_utf16().collect();
            let _ = TextOutW(dc, 6, pt.y, &s);
            shown += 1;
        }
        // Where the file is scrolled to: a thin bar at the gutter's edge, when it doesn't all show.
        if count > shown && count > 0 {
            let h = rc.bottom as f32;
            let top = (first as f32 / count as f32 * h) as i32;
            let len = ((shown as f32 / count as f32) * h).max(12.0) as i32;
            let bar = RECT { left: rc.right - 3, top, right: rc.right - 1, bottom: (top + len).min(rc.bottom) };
            let b = CreateSolidBrush(COLORREF(0x00605A56));
            FillRect(dc, &bar, b);
            let _ = DeleteObject(HGDIOBJ(b.0));
        }
        SelectObject(dc, old);
    }
    let _ = EndPaint(hwnd, &ps);
    crate::native_island::chat::win::opaque(hwnd);
    LRESULT(0)
}
