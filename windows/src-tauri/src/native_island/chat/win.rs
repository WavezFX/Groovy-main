// The native chat's window (Windows): a DWM-composited popup like the home's,
// cut by a region to its capsules (Backdrop None) or its panel, with Windows'
// blur behind. The capsules are filled by paint.rs into a DIB; the text goes
// on top with DirectWrite through a Direct2D DC render target (colour emoji,
// Arabic shaping and bidi, fallback fonts). The field is the system RichEdit
// control (IME, the emoji panel, paste, selection, undo), a child window.
// Direct2D, DirectWrite and Msftedit.dll exist only while it is open; closing
// drops them. No timer: it draws on input and when the conversation changes.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use windows::core::{w, Interface, BOOL, PCWSTR};
use windows::Win32::Foundation::{COLORREF, FreeLibrary, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_ANTIALIAS_MODE_ALIASED, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_HIT_TEST_METRICS, DWRITE_READING_DIRECTION_RIGHT_TO_LEFT,
    DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BitBlt, BeginPaint, CombineRgn, GdiFlush, CreatePolygonRgn, CreateRectRgn, DeleteDC, DeleteObject, EndPaint, GetDC, ReleaseDC, SetWindowRgn, HBITMAP, HDC, HGDIOBJ, HRGN,
    PAINTSTRUCT, RGN_OR, SRCCOPY, WINDING,
};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::UI::Controls::RichEdit::{CFM_COLOR, CFM_FACE, CFM_SIZE, CHARFORMAT2W, EM_SETBKGNDCOLOR, EM_SETCHARFORMAT, EM_SETEVENTMASK, MSFTEDIT_CLASS, SCF_ALL};
use windows::Win32::UI::Controls::EM_SETCUEBANNER;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE, VK_RETURN, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, LoadCursorW, PostMessageW,
    RegisterClassW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowTextW, ShowWindow, CS_DBLCLKS, GWLP_WNDPROC, IDC_ARROW, SW_SHOW, WA_INACTIVE,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CHAR, WM_COMMAND, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEHWHEEL,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WNDCLASSW, WNDPROC, WS_CHILD, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

use super::layout::{self, Act, Frame, Ink, Measure, Node, Style, TextSpec, H, W};
use super::model::Chat;
use crate::native_island::draw::{Canvas, Rect};
use crate::native_island::home::paint::Look;

/// What the user did in the chat.
pub enum Input {
    /// Enter in the field, or Send: its text.
    Submit(String),
    /// Send while he answers: Stop.
    Stop,
    /// A button or a link.
    Act(Act),
    /// Y or N; `typing`: the field holds text.
    Key(char, bool),
    /// Esc: the picker closes, else the chat.
    Escape,
    /// It lost the focus to somewhere else.
    Closed,
}

pub struct Config {
    pub scale: f32,
    pub rtl: bool,
    pub look: Look,
    pub style: String,
    pub model: (String, u32),
    pub providers: Vec<(&'static str, String, u32)>,
    pub provider: String,
    pub current_model: String,
    pub placeholder: String,
    pub on_input: Rc<dyn Fn(Input)>,
}

const WM_GETOBJECT: u32 = 0x003D;
const WM_A11Y: u32 = 0x8000 + 43;
const EN_CHANGE: u32 = 0x0300;
const ES_MULTILINE: u32 = 0x0004;
const ES_AUTOVSCROLL: u32 = 0x0040;

/// DirectWrite: the text formats by style and direction, the layouts by text (cleared past 600).
struct Dw {
    factory: IDWriteFactory,
    formats: HashMap<(Style, bool), IDWriteTextFormat>,
    layouts: HashMap<TextSpec, (IDWriteTextLayout, f32, f32)>,
}

fn utf16_ranges(spec: &TextSpec) -> Vec<(u32, u32, usize)> {
    let mut at = 0u32;
    spec.runs
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let n = r.text.encode_utf16().count() as u32;
            let range = (at, n, i);
            at += n;
            range
        })
        .collect()
}

impl Dw {
    unsafe fn format(&mut self, style: Style, rtl: bool) -> Option<IDWriteTextFormat> {
        if let Some(f) = self.formats.get(&(style, rtl)) {
            return Some(f.clone());
        }
        let face: PCWSTR = match style {
            Style::Mono => w!("Consolas"),
            Style::Icon => w!("Segoe MDL2 Assets"),
            _ => w!("Segoe UI"),
        };
        let weight = if style.bold() { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        let f = self.factory.CreateTextFormat(face, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, style.px(), w!("")).ok()?;
        if rtl {
            let _ = f.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT);
        }
        self.formats.insert((style, rtl), f.clone());
        Some(f)
    }

    /// The layout of `spec`, its runs styled, and its size (logical px = DIPs).
    unsafe fn layout(&mut self, spec: &TextSpec) -> Option<(IDWriteTextLayout, f32, f32)> {
        if let Some(l) = self.layouts.get(spec) {
            return Some(l.clone());
        }
        let fmt = self.format(spec.style, spec.rtl)?;
        let wide: Vec<u16> = spec.text().encode_utf16().collect();
        let max = if spec.max_w == 0 { 100_000.0 } else { spec.max_w as f32 };
        let l = self.factory.CreateTextLayout(&wide, &fmt, max, 100_000.0).ok()?;
        if spec.max_w == 0 {
            let _ = l.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        }
        for (start, len, i) in utf16_ranges(spec) {
            let r = &spec.runs[i];
            let range = DWRITE_TEXT_RANGE { startPosition: start, length: len };
            if r.bold {
                let _ = l.SetFontWeight(DWRITE_FONT_WEIGHT(600), range);
            }
            if r.italic {
                let _ = l.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range);
            }
            if r.code {
                let _ = l.SetFontFamilyName(w!("Consolas"), range);
                let _ = l.SetFontSize(spec.style.px() * 0.94, range);
            }
            if r.link.is_some() {
                let _ = l.SetUnderline(true, range);
            }
        }
        let mut m = DWRITE_TEXT_METRICS::default();
        let _ = l.GetMetrics(&mut m);
        let (w, h) = (m.widthIncludingTrailingWhitespace.ceil(), m.height.ceil());
        // Laid out at its own width, so right-to-left text sits right inside its box.
        let _ = l.SetMaxWidth(w.max(1.0));
        if self.layouts.len() > 600 {
            self.layouts.clear();
        }
        self.layouts.insert(spec.clone(), (l.clone(), w, h));
        Some((l, w, h))
    }
}

impl Measure for Dw {
    fn size(&mut self, t: &TextSpec) -> (f32, f32) {
        unsafe { self.layout(t).map_or((0.0, t.style.line()), |(_, w, h)| (w, h)) }
    }

    fn end(&mut self, t: &TextSpec) -> (f32, f32) {
        unsafe {
            let Some((l, _, _)) = self.layout(t) else { return (0.0, 0.0) };
            let n = t.text().encode_utf16().count() as u32;
            if n == 0 {
                return (0.0, 0.0);
            }
            let (mut x, mut y) = (0.0f32, 0.0f32);
            let mut m = DWRITE_HIT_TEST_METRICS::default();
            let _ = l.HitTestTextPosition(n - 1, true, &mut x, &mut y, &mut m);
            (x, m.top)
        }
    }

    fn link_at(&mut self, t: &TextSpec, x: f32, y: f32) -> Option<String> {
        unsafe {
            let (l, _, _) = self.layout(t)?;
            let (mut trailing, mut inside) = (BOOL(0), BOOL(0));
            let mut m = DWRITE_HIT_TEST_METRICS::default();
            l.HitTestPoint(x, y, &mut trailing, &mut inside, &mut m).ok()?;
            if !inside.as_bool() {
                return None;
            }
            let at = m.textPosition;
            utf16_ranges(t).into_iter().find(|(s, n, _)| at >= *s && at < s + n).and_then(|(_, _, i)| t.runs[i].link.clone())
        }
    }
}

struct State {
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    canvas: Canvas,
    cfg: Config,
    chat: Chat,
    frame: Frame,
    scroll: f32,
    /// At the end of the conversation: it follows what is added.
    stick: bool,
    code_scroll: HashMap<usize, f32>,
    hover: Option<Act>,
    pressed: bool,
    dw: Dw,
    rt: ID2D1DCRenderTarget,
    _d2d: ID2D1Factory,
    edit: HWND,
    msftedit: HMODULE,
    region: u64,
    frames: u64,
    adapter: Option<accesskit_windows::Adapter>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static EVENTS: RefCell<Vec<accesskit_windows::QueuedEvents>> = const { RefCell::new(Vec::new()) };
    static EDIT_PROC: RefCell<WNDPROC> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

fn raise_events() {
    let queued: Vec<_> = EVENTS.with(|e| e.borrow_mut().drain(..).collect());
    for q in queued {
        q.raise();
    }
}

fn emit(i: Input) {
    let cb = STATE.with(|st| st.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.cfg.on_input.clone())));
    if let Some(cb) = cb {
        cb(i);
    }
}

pub fn is_open() -> bool {
    STATE.with(|s| s.try_borrow().map(|b| b.is_some()).unwrap_or(true))
}

/// A code block's text (its Copy button).
pub fn code_of(i: usize) -> Option<String> {
    with(|s| s.frame.code.iter().find(|c| c.index == i).map(|c| c.code.clone())).flatten()
}

/// The conversation changed: drawn again, at its end if it was there.
pub fn redraw(chat: &Chat) {
    with(|s| {
        s.chat = chat.clone();
        unsafe { render(s) };
    });
    raise_events();
}

/// A dictation's words: into the field, to edit and send by hand (the caret at their end).
pub fn set_field(text: &str) {
    let edit = with(|s| s.edit);
    if let Some(edit) = edit {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let _ = SetWindowTextW(edit, PCWSTR(wide.as_ptr()));
            let n = GetWindowTextLengthW(edit) as usize;
            SendMessageW(edit, 0x00B1 /* EM_SETSEL */, Some(WPARAM(n)), Some(LPARAM(n as isize)));
            let _ = SetFocus(Some(edit));
        }
    }
}

/// Another provider or model: the header and the picker follow.
pub fn set_models(model: (String, u32), providers: Vec<(&'static str, String, u32)>, provider: String, current: String) {
    with(|s| {
        s.cfg.model = model;
        s.cfg.providers = providers;
        s.cfg.provider = provider;
        s.cfg.current_model = current;
        unsafe { render(s) };
    });
    raise_events();
}

fn field_text(edit: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(edit).max(0) as usize;
        let mut buf = vec![0u16; n + 1];
        let got = GetWindowTextW(edit, &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..got]).replace('\r', "\n")
    }
}

/// Opens the chat with its top left at `pos` (physical px), the field focused. Main thread only.
pub fn open(cfg: Config, chat: Chat, pos: (i32, i32)) -> bool {
    if is_open() {
        return true;
    }
    unsafe {
        static CLASS: std::sync::Once = std::sync::Once::new();
        CLASS.call_once(|| {
            let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
            let class = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hCursor: cursor, lpszClassName: w!("GroovyNativeChat"), ..Default::default() };
            RegisterClassW(&class);
        });
        let k = cfg.scale;
        let (w, h) = ((W * k).ceil() as u32, (H * k).ceil() as u32);
        let Ok(hwnd) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("GroovyNativeChat"), w!("Groovy"), WS_POPUP, pos.0, pos.1, w as i32, h as i32, None, None, None, None) else {
            return false;
        };
        let Some((dc, bitmap, bits)) = crate::native_island::win::section(w, h) else {
            let _ = DestroyWindow(hwnd);
            return false;
        };
        crate::platform::no_frame_border_hwnd(hwnd.0 as isize);
        crate::native_island::win::per_pixel_alpha(hwnd);
        // Direct2D and DirectWrite, for as long as it is open.
        let d2d: ID2D1Factory = match D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) {
            Ok(f) => f,
            Err(_) => {
                let _ = DestroyWindow(hwnd);
                return false;
            }
        };
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0 * k,
            dpiY: 96.0 * k,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let (Ok(rt), Ok(factory)) = (d2d.CreateDCRenderTarget(&props), DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED)) else {
            let _ = DestroyWindow(hwnd);
            return false;
        };
        rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        // The field: the system's RichEdit, plain text, skinned to the capsule.
        let msftedit = LoadLibraryW(w!("Msftedit.dll")).unwrap_or_default();
        let f = layout::field();
        let fx = if cfg.rtl { W - f.x - f.w } else { f.x };
        let edit = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            MSFTEDIT_CLASS,
            w!(""),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_MULTILINE | ES_AUTOVSCROLL),
            (fx * k).round() as i32,
            (f.y * k).round() as i32,
            (f.w * k).round() as i32,
            (f.h * k).round() as i32,
            Some(hwnd),
            None,
            None,
            None,
        )
        .unwrap_or_default();
        if !edit.is_invalid() {
            // Its own glass colour (a child window can't be see-through), white text, the UI font.
            // The bar's glass as it shows over the dark backdrop or Windows' blur (BGR).
            let back: u32 = if cfg.look.backdrop == crate::native_island::home::paint::Backdrop::Solid { 0x0022_1E1C } else { 0x001C_1614 };
            SendMessageW(edit, EM_SETBKGNDCOLOR, Some(WPARAM(0)), Some(LPARAM(back as isize)));
            let mut cf = CHARFORMAT2W::default();
            cf.Base.cbSize = std::mem::size_of::<CHARFORMAT2W>() as u32;
            cf.Base.dwMask = CFM_COLOR | CFM_FACE | CFM_SIZE;
            cf.Base.crTextColor = COLORREF(0x00F8F6F5);
            cf.Base.yHeight = 195; // 13 px in twips at 96 dpi; RichEdit scales it with the window's DPI.
            for (i, c) in "Segoe UI".encode_utf16().enumerate() {
                cf.Base.szFaceName[i] = c;
            }
            SendMessageW(edit, EM_SETCHARFORMAT, Some(WPARAM(SCF_ALL as usize)), Some(LPARAM(&cf as *const _ as isize)));
            SendMessageW(edit, EM_SETEVENTMASK, Some(WPARAM(0)), Some(LPARAM(0x0001))); // ENM_CHANGE
            let cue: Vec<u16> = cfg.placeholder.encode_utf16().chain(std::iter::once(0)).collect();
            SendMessageW(edit, EM_SETCUEBANNER, Some(WPARAM(1)), Some(LPARAM(cue.as_ptr() as isize)));
            // Enter sends, Esc and Y / N reach the chat: its keys are read first.
            let old = SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_proc as *const () as usize as isize);
            EDIT_PROC.with(|p| *p.borrow_mut() = std::mem::transmute::<isize, WNDPROC>(old));
        }
        let blur = crate::glass::native_blur(hwnd.0 as isize, &cfg.style);
        let mut cfg = cfg;
        cfg.look.blur = blur;
        let state = State {
            hwnd,
            dc,
            bitmap,
            bits,
            canvas: Canvas::new(w, h),
            cfg,
            chat,
            frame: Frame::default(),
            scroll: 0.0,
            stick: true,
            code_scroll: HashMap::new(),
            hover: None,
            pressed: false,
            dw: Dw { factory, formats: HashMap::new(), layouts: HashMap::new() },
            rt,
            _d2d: d2d,
            edit,
            msftedit,
            region: 0,
            frames: 0,
            adapter: Some(accesskit_windows::Adapter::new(accesskit_windows::HWND(hwnd.0), true, Actions(hwnd.0 as isize))),
        };
        STATE.with(|s| *s.borrow_mut() = Some(state));
        with(|s| render(s));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        if !edit.is_invalid() {
            let _ = SetFocus(Some(edit));
        }
    }
    raise_events();
    true
}

/// Closes the chat: its window, pixels, Direct2D, DirectWrite and RichEdit go.
pub fn close() {
    let gone = STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut b| b.take()));
    if let Some(s) = gone {
        let frames = s.frames;
        unsafe {
            let _ = DestroyWindow(s.hwnd);
            let _ = DeleteObject(HGDIOBJ(s.bitmap.0));
            let _ = DeleteDC(s.dc);
            let lib = s.msftedit;
            drop(s);
            if !lib.is_invalid() {
                let _ = FreeLibrary(lib);
            }
        }
        crate::log::line(format!("native chat: closed after {frames} frames (Direct2D, DirectWrite and RichEdit unloaded)"));
    }
}

fn color(c: crate::native_island::draw::Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: c.3 }
}

unsafe fn render(s: &mut State) {
    fn view<'a>(chat: &'a Chat, cfg: &'a Config, code_scroll: &'a HashMap<usize, f32>, hover: Option<&'a Act>, scroll: f32) -> layout::View<'a> {
        layout::View {
            chat,
            rtl: cfg.rtl,
            model: (&cfg.model.0, cfg.model.1),
            providers: &cfg.providers,
            provider: &cfg.provider,
            current_model: &cfg.current_model,
            scroll,
            code_scroll,
            hover,
            motion: crate::native_island::win::animations_on(),
        }
    }
    // Laid out once to learn its height, again at the scroll that height asks for.
    let mut frame = layout::frame(&view(&s.chat, &s.cfg, &s.code_scroll, s.hover.as_ref(), s.scroll), &mut s.dw);
    let max = layout::max_scroll(frame.content_h);
    let want = if s.stick { max } else { s.scroll.clamp(0.0, max) };
    if (want - s.scroll).abs() > 0.5 {
        s.scroll = want;
        frame = layout::frame(&view(&s.chat, &s.cfg, &s.code_scroll, s.hover.as_ref(), s.scroll), &mut s.dw);
    }
    let k = s.cfg.scale;
    super::paint::paint(&mut s.canvas, &frame, &s.cfg.look, k);
    std::ptr::copy_nonoverlapping(s.canvas.px.as_ptr(), s.bits, s.canvas.px.len());
    // The text on top, with DirectWrite.
    let full = RECT { left: 0, top: 0, right: s.canvas.w as i32, bottom: s.canvas.h as i32 };
    if s.rt.BindDC(s.dc, &full).is_ok() {
        s.rt.BeginDraw();
        let mut brushes: HashMap<Ink, windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush> = HashMap::new();
        for p in &frame.texts {
            let Some((l, _, _)) = s.dw.layout(&p.spec) else { continue };
            let brush = match brushes.get(&p.ink) {
                Some(b) => b.clone(),
                None => {
                    let Ok(b) = s.rt.CreateSolidColorBrush(&color(super::paint::ink(p.ink, &s.cfg.look)), None) else { continue };
                    brushes.insert(p.ink, b.clone());
                    b
                }
            };
            // Links in the accent.
            if p.spec.runs.iter().any(|r| r.link.is_some()) {
                if let Ok(lb) = s.rt.CreateSolidColorBrush(&color(super::paint::ink(Ink::Link, &s.cfg.look)), None) {
                    for (start, len, i) in utf16_ranges(&p.spec) {
                        if p.spec.runs[i].link.is_some() {
                            let _ = l.SetDrawingEffect(&lb.cast::<windows::core::IUnknown>().unwrap(), DWRITE_TEXT_RANGE { startPosition: start, length: len });
                        }
                    }
                }
            }
            let c = p.clip;
            s.rt.PushAxisAlignedClip(&D2D_RECT_F { left: c.x, top: c.y, right: c.x + c.w, bottom: c.y + c.h }, D2D1_ANTIALIAS_MODE_ALIASED);
            s.rt.DrawTextLayout(windows_numerics::Vector2 { X: p.x, Y: p.y }, &l, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            s.rt.PopAxisAlignedClip();
        }
        let _ = s.rt.EndDraw(None, None);
    }
    // The window (its blur and the mouse) is cut to what is drawn.
    let parts: Vec<(Rect, f32)> = match s.cfg.look.backdrop {
        crate::native_island::home::paint::Backdrop::None => frame.regions.clone(),
        _ => vec![(super::paint::panel(), 22.0)],
    };
    let key = parts.iter().fold(1469598103934665603u64, |h, (r, rad)| {
        [r.x, r.y, r.w, r.h, *rad].iter().fold(h, |h, v| (h ^ (v.round() as i64 as u64)).wrapping_mul(1099511628211))
    });
    if key != s.region {
        let rgn = CreateRectRgn(0, 0, 0, 0);
        let mut all = parts;
        // The field (a child window) always shows.
        all.push((layout::bar(), layout::R_BAR));
        for (p, r) in all {
            let r = r.min(p.w / 2.0).min(p.h / 2.0);
            let pts: Vec<POINT> = crate::squircle::points((p.x * k) as f64, (p.y * k) as f64, (p.w * k) as f64, (p.h * k) as f64, (r * k) as f64, (r * k) as f64, 12)
                .into_iter()
                .map(|(x, y)| POINT { x: x.round() as i32, y: y.round() as i32 })
                .collect();
            let one: HRGN = CreatePolygonRgn(&pts, WINDING);
            let _ = CombineRgn(Some(rgn), Some(rgn), Some(one), RGN_OR);
            let _ = DeleteObject(HGDIOBJ(one.0));
        }
        SetWindowRgn(s.hwnd, Some(rgn), false);
        s.region = key;
    }
    s.frame = frame;
    // The screen reader's tree follows what is drawn (only once one has asked).
    let tree = a11y_tree(s);
    if let Some(events) = s.adapter.as_mut().and_then(|a| a.update_if_active(|| tree)) {
        EVENTS.with(|e| e.borrow_mut().push(events));
    }
    let dc = GetDC(Some(s.hwnd));
    let _ = BitBlt(dc, 0, 0, s.canvas.w as i32, s.canvas.h as i32, Some(s.dc), 0, 0, SRCCOPY);
    ReleaseDC(Some(s.hwnd), dc);
    s.frames += 1;
}

// ── Accessibility ─────────────────────────────────────────────────────────────

/// A screen reader's click: posted to the window's thread (wparam: the node's index).
struct Actions(isize);

impl accesskit::ActionHandler for Actions {
    fn do_action(&mut self, r: accesskit::ActionRequest) {
        if r.action == accesskit::Action::Click && r.target_node.0 >= 10 {
            unsafe {
                let _ = PostMessageW(Some(HWND(self.0 as _)), WM_A11Y, WPARAM((r.target_node.0 - 10) as usize), LPARAM(0));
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

/// Every message and button, with the names the web chat gives them; the field is RichEdit's own.
fn a11y_tree(s: &State) -> accesskit::TreeUpdate {
    use accesskit::{Action, Node as AkNode, NodeId, Rect as AkRect, Role, TreeId, TreeInfo, TreeUpdate};
    let k = s.cfg.scale as f64;
    let b = |r: Rect| AkRect { x0: r.x as f64 * k, y0: r.y as f64 * k, x1: (r.x + r.w) as f64 * k, y1: (r.y + r.h) as f64 * k };
    let mut nodes = Vec::new();
    let mut kids = Vec::new();
    for (i, n) in s.frame.nodes.iter().enumerate() {
        let id = NodeId(10 + i as u64);
        let node = match n {
            Node::Text(text, r) => {
                let mut a = AkNode::new(Role::Label);
                a.set_value(text.clone());
                a.set_bounds(b(*r));
                a
            }
            Node::Button(label, r, _) => {
                let mut a = AkNode::new(Role::Button);
                a.set_label(label.clone());
                a.set_bounds(b(*r));
                a.add_action(Action::Click);
                a
            }
        };
        nodes.push((id, node));
        kids.push(id);
    }
    let mut root = AkNode::new(Role::Window);
    root.set_label("Groovy".to_string());
    root.set_bounds(b(Rect { x: 0.0, y: 0.0, w: W, h: H }));
    root.set_children(kids);
    nodes.push((NodeId(1), root));
    TreeUpdate { nodes, tree: Some(TreeInfo::new(NodeId(1))), tree_id: TreeId::ROOT, focus: NodeId(1) }
}

// ── Input ─────────────────────────────────────────────────────────────────────

/// What a click on `act` does here first (scrolling state); then the chat's code acts.
fn click(act: Act) {
    match act {
        Act::Send => {
            let (sending, text, edit) = with(|s| (s.chat.sending, field_text(s.edit), s.edit)).unwrap_or((false, String::new(), HWND::default()));
            if sending {
                emit(Input::Stop);
            } else if !text.trim().is_empty() {
                unsafe {
                    let _ = SetWindowTextW(edit, w!(""));
                }
                with(|s| s.stick = true);
                emit(Input::Submit(text));
            }
        }
        Act::Suggest(_) => {
            with(|s| s.stick = true);
            emit(Input::Act(act));
        }
        a => emit(Input::Act(a)),
    }
}

unsafe extern "system" fn edit_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
    match msg {
        WM_KEYDOWN if wparam.0 as u16 == VK_RETURN.0 && !shift => {
            click(Act::Send);
            return LRESULT(0);
        }
        WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
            emit(Input::Escape);
            return LRESULT(0);
        }
        // Enter and Esc were handled above: their characters don't type.
        WM_CHAR if wparam.0 == 0x0D && !shift || wparam.0 == 0x1B => return LRESULT(0),
        // Y / N answer a tool's question while the field is empty.
        WM_CHAR if matches!(wparam.0 as u8 as char, 'y' | 'Y' | 'n' | 'N') && wparam.0 < 0x80 && GetWindowTextLengthW(hwnd) == 0 => {
            let pending = with(|s| s.chat.pending().is_some()).unwrap_or(false);
            if pending {
                emit(Input::Key(wparam.0 as u8 as char, false));
                return LRESULT(0);
            }
        }
        _ => {}
    }
    let old = EDIT_PROC.with(|p| *p.borrow());
    let r = CallWindowProcW(old, hwnd, msg, wparam, lparam);
    if repaints(msg) || (msg == WM_MOUSEMOVE && wparam.0 & 1 != 0) {
        opaque(hwnd);
    }
    r
}

/// Messages after which RichEdit may have drawn into the field.
pub(crate) fn repaints(msg: u32) -> bool {
    const WM_IME_COMPOSITION: u32 = 0x010F;
    const WM_IME_ENDCOMPOSITION: u32 = 0x010E;
    const WM_SETFOCUS: u32 = 0x0007;
    const WM_KILLFOCUS: u32 = 0x0008;
    const WM_KEYUP: u32 = 0x0101;
    const WM_PASTE: u32 = 0x0302;
    const WM_SETTEXT: u32 = 0x000C;
    matches!(msg, WM_PAINT | WM_CHAR | WM_KEYDOWN | WM_KEYUP | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_SETFOCUS | WM_KILLFOCUS | WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION | WM_PASTE | WM_SETTEXT)
}

/// GDI leaves the field's alpha at 0, and DWM composes the chat with its
/// pixels' alpha: a zero alpha *adds* the field's colour to what is behind
/// the window, so the field showed lighter than the bar around it (the
/// first call shot). Its pixels are read back and made opaque.
pub(crate) unsafe fn opaque(hwnd: HWND) {
    let mut rc = RECT::default();
    if GetClientRect(hwnd, &mut rc).is_err() || rc.right <= 0 || rc.bottom <= 0 {
        return;
    }
    let (w, h) = (rc.right as u32, rc.bottom as u32);
    let Some((mdc, bitmap, bits)) = crate::native_island::win::section(w, h) else { return };
    let dc = GetDC(Some(hwnd));
    let _ = BitBlt(mdc, 0, 0, w as i32, h as i32, Some(dc), 0, 0, SRCCOPY);
    let _ = GdiFlush();
    let px = std::slice::from_raw_parts_mut(bits, (w * h * 4) as usize);
    let mut changed = false;
    for a in px.iter_mut().skip(3).step_by(4) {
        if *a != 255 {
            *a = 255;
            changed = true;
        }
    }
    if changed {
        let _ = BitBlt(dc, 0, 0, w as i32, h as i32, Some(mdc), 0, 0, SRCCOPY);
    }
    ReleaseDC(Some(hwnd), dc);
    let _ = DeleteObject(HGDIOBJ(bitmap.0));
    let _ = DeleteDC(mdc);
}

fn act_at(s: &mut State, x: f32, y: f32) -> Option<Act> {
    let (x, y) = (x / s.cfg.scale, y / s.cfg.scale);
    layout::hit(&s.frame, &mut s.dw, x, y)
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let at = || ((lparam.0 & 0xffff) as i16 as f32, ((lparam.0 >> 16) & 0xffff) as i16 as f32);
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        // Windows' blur filled the window's corners (glass.rs): our own glass from now on.
        crate::glass::NATIVE_GLASS_OFF => {
            with(|s| {
                s.cfg.look.blur = false;
                s.region = 0;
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
        WM_GETOBJECT => {
            let mut initial = Initial(None);
            let answer = STATE.with(|st| {
                let mut b = st.try_borrow_mut().ok()?;
                let s = b.as_mut()?;
                initial.0 = Some(a11y_tree(s));
                s.adapter.as_mut()?.handle_wm_getobject(accesskit_windows::WPARAM(wparam.0), accesskit_windows::LPARAM(lparam.0), &mut initial)
            });
            if let Some(r) = answer {
                let r: accesskit_windows::LRESULT = r.into();
                return LRESULT(r.0);
            }
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        WM_MOUSEMOVE => {
            with(|s| {
                let (x, y) = at();
                let h = act_at(s, x, y);
                if h != s.hover {
                    s.hover = h;
                    render(s);
                }
            });
        }
        WM_LBUTTONDOWN => {
            with(|s| s.pressed = true);
            SetCapture(hwnd);
        }
        WM_LBUTTONUP => {
            let pressed = with(|s| std::mem::take(&mut s.pressed)).unwrap_or(false);
            let _ = ReleaseCapture();
            if pressed {
                let (x, y) = at();
                let act = with(|s| act_at(s, x, y)).flatten();
                if let Some(a) = act {
                    click(a);
                } else if let Some(e) = with(|s| s.edit) {
                    let _ = SetFocus(Some(e));
                }
            }
        }
        WM_CAPTURECHANGED => {
            with(|s| s.pressed = false);
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xffff) as i16 as f32 / 120.0;
            let sideways = msg == WM_MOUSEHWHEEL || GetKeyState(VK_SHIFT.0 as i32) < 0;
            let mut p = POINT::default();
            let mut r = RECT::default();
            let _ = GetCursorPos(&mut p);
            let _ = GetWindowRect(hwnd, &mut r);
            with(|s| {
                let k = s.cfg.scale;
                let (x, y) = ((p.x - r.left) as f32 / k, (p.y - r.top) as f32 / k);
                if sideways {
                    // A code block under the cursor scrolls sideways.
                    if let Some(c) = s.frame.code.iter().find(|c| c.view.contains(x, y)).cloned() {
                        let step = if msg == WM_MOUSEHWHEEL { delta } else { -delta } * 48.0;
                        let v = s.code_scroll.entry(c.index).or_insert(0.0);
                        *v = (*v + step).clamp(0.0, (c.inner_w - c.view.w).max(0.0));
                        render(s);
                    }
                    return;
                }
                let max = layout::max_scroll(s.frame.content_h);
                s.scroll = (s.scroll - delta * 48.0).clamp(0.0, max);
                s.stick = s.scroll >= max - 1.0;
                render(s);
            });
        }
        WM_ACTIVATE => {
            // Clicked away: it folds (a click on Groovy's own pill or a menu reopens it).
            if (wparam.0 & 0xffff) as u32 == WA_INACTIVE {
                let mut p = POINT::default();
                let mut r = RECT::default();
                let _ = GetCursorPos(&mut p);
                let _ = GetWindowRect(hwnd, &mut r);
                let inside = p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
                if !inside {
                    let _ = PostMessageW(Some(hwnd), WM_A11Y, WPARAM(usize::MAX), LPARAM(0));
                }
            }
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        WM_COMMAND => {
            // The field changed: nothing to draw (RichEdit draws itself).
            if (wparam.0 >> 16) as u32 == EN_CHANGE {
                return LRESULT(0);
            }
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        WM_A11Y => {
            if wparam.0 == usize::MAX {
                emit(Input::Closed);
            } else if let Some(act) = with(|s| match s.frame.nodes.get(wparam.0) {
                Some(Node::Button(_, _, a)) => Some(a.clone()),
                _ => None,
            })
            .flatten()
            {
                click(act);
            }
        }
        _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
    }
    raise_events();
    LRESULT(0)
}
