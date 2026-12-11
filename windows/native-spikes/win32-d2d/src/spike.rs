use std::cell::RefCell;
use std::time::Instant;

use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::Ime::{ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow, CFS_POINT, COMPOSITIONFORM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetFocus, VK_BACK, VK_CONTROL, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::{messages, write_stats, CODE, CODE_AFTER};

// Layout in DIPs.
const W: f32 = 440.0;
const H: f32 = 600.0;
const PAD: f32 = 12.0;
const TOP: (f32, f32, f32, f32) = (140.0, 12.0, 300.0, 46.0);
const LOG: (f32, f32, f32, f32) = (PAD, 58.0, W - PAD, H - PAD - 48.0 - 10.0);
const BAR: (f32, f32, f32, f32) = (PAD, H - PAD - 48.0, W - PAD, H - PAD);
const SEND: (f32, f32, f32, f32) = (W - PAD - 76.0, H - PAD - 40.0, W - PAD - 8.0, H - PAD - 8.0);
const FIELD: (f32, f32, f32, f32) = (PAD + 18.0, H - PAD - 40.0, W - PAD - 86.0, H - PAD - 8.0);
const BUBBLE_MAX: f32 = 300.0;
const GAP: f32 = 8.0;

const ACCENT: D2D1_COLOR_F = rgba(0x81, 0x8C, 0xF8, 1.0); // Night
const GLASS: D2D1_COLOR_F = rgba(18, 18, 24, 0.86);
const CODE_BG: D2D1_COLOR_F = rgba(8, 8, 13, 0.92);
const EDGE: D2D1_COLOR_F = rgba(255, 255, 255, 0.12);
const INK: D2D1_COLOR_F = rgba(255, 255, 255, 0.94);
const DIM: D2D1_COLOR_F = rgba(255, 255, 255, 0.5);
/// Not visible, but not alpha 0: the log's gaps still take the wheel.
const CATCH: D2D1_COLOR_F = rgba(0, 0, 0, 1.0 / 255.0);

const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a }
}

const TIMER_SCROLL: usize = 1;
const WM_APP_SEND: u32 = WM_APP + 1;

struct Item {
    mine: bool,
    code: bool,
    layout: IDWriteTextLayout,
    w: f32,
    h: f32,
    y: f32,
}

struct App {
    hwnd: HWND,
    scale: f32,
    d2d: ID2D1Factory,
    rt: ID2D1DCRenderTarget,
    dw: IDWriteFactory,
    body: IDWriteTextFormat,
    body_rtl: IDWriteTextFormat,
    mono: IDWriteTextFormat,
    items: Vec<Item>,
    content_h: f32,
    scroll: f32,
    target: f32,
    input: Vec<u16>,
    typed: String,
    dc: HDC,
    dib: HBITMAP,
    bits: (i32, i32),
    frames: usize,
    frame_ms: Vec<f32>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static ADAPTER: RefCell<Option<accesskit_windows::SubclassingAdapter>> = const { RefCell::new(None) };
    static A11Y: RefCell<(String, f32, u32)> = const { RefCell::new((String::new(), 1.0, 0)) };
}

fn pt(x: f32, y: f32) -> windows_numerics::Vector2 {
    windows_numerics::Vector2 { X: x, Y: y }
}

fn is_rtl(s: &str) -> bool {
    s.chars().find(|c| c.is_alphabetic()).is_some_and(|c| ('\u{0590}'..='\u{08FF}').contains(&c))
}

impl App {
    fn new(hwnd: HWND) -> Result<App> {
        unsafe {
            let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0 * scale,
                dpiY: 96.0 * scale,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let rt = d2d.CreateDCRenderTarget(&props)?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let fmt = |face: PCWSTR, size: f32| dw.CreateTextFormat(face, None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"));
            let body = fmt(w!("Segoe UI"), 13.0)?;
            let body_rtl = fmt(w!("Segoe UI"), 13.0)?;
            body_rtl.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
            let mono = fmt(w!("Cascadia Mono"), 12.0)?;
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            ReleaseDC(None, screen);
            let mut app = App {
                hwnd, scale, d2d, rt, dw, body, body_rtl, mono,
                items: Vec::new(), content_h: 0.0, scroll: 0.0, target: 0.0,
                input: Vec::new(), typed: String::new(), dc, dib: HBITMAP::default(), bits: (0, 0),
                frames: 0, frame_ms: Vec::new(),
            };
            for (i, (mine, text)) in messages().into_iter().enumerate() {
                app.push(mine, false, &text)?;
                if i == CODE_AFTER {
                    app.push(false, true, CODE)?;
                }
            }
            app.scroll = app.max_scroll();
            app.target = app.scroll;
            Ok(app)
        }
    }

    fn push(&mut self, mine: bool, code: bool, text: &str) -> Result<()> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let (fmt, maxw) = if code { (&self.mono, LOG.2 - LOG.0 - 24.0) } else if is_rtl(text) { (&self.body_rtl, BUBBLE_MAX - 24.0) } else { (&self.body, BUBBLE_MAX - 24.0) };
        unsafe {
            let layout = self.dw.CreateTextLayout(&wide, fmt, maxw, 10_000.0)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            // Bubbles shrink to their text; the layout is re-made at that width
            // so RTL text right-aligns inside it.
            let tw = if code { maxw } else { m.widthIncludingTrailingWhitespace.ceil() };
            layout.SetMaxWidth(tw)?;
            let y = self.content_h;
            let (w, h) = (tw + 24.0, m.height.ceil() + if code { 24.0 } else { 16.0 });
            self.items.push(Item { mine, code, layout, w, h, y });
            self.content_h = y + h + GAP;
        }
        Ok(())
    }

    fn max_scroll(&self) -> f32 {
        (self.content_h - (LOG.3 - LOG.1)).max(0.0)
    }

    fn ensure_dib(&mut self) {
        let (pw, ph) = ((W * self.scale).ceil() as i32, (H * self.scale).ceil() as i32);
        if self.bits == (pw, ph) {
            return;
        }
        unsafe {
            if !self.dib.is_invalid() {
                let _ = DeleteObject(self.dib.into());
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: pw,
                    biHeight: -ph,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            self.dib = CreateDIBSection(Some(self.dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default();
            SelectObject(self.dc, self.dib.into());
        }
        self.bits = (pw, ph);
    }

    fn capsule(&self, l: f32, t: f32, r: f32, b: f32, radius: f32) -> Result<ID2D1PathGeometry> {
        // A squircle-ish corner: a cubic whose handles reach further than a
        // circle's (0.92 vs 0.55), over a corner 1.25× the radius.
        let rr = (radius * 1.25).min((r - l) / 2.0).min((b - t) / 2.0);
        let k = 0.92 * rr;
        unsafe {
            let g = self.d2d.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(pt(l + rr, t), D2D1_FIGURE_BEGIN_FILLED);
            s.AddLine(pt(r - rr, t));
            s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: pt(r - rr + k, t), point2: pt(r, t + rr - k), point3: pt(r, t + rr) });
            s.AddLine(pt(r, b - rr));
            s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: pt(r, b - rr + k), point2: pt(r - rr + k, b), point3: pt(r - rr, b) });
            s.AddLine(pt(l + rr, b));
            s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: pt(l + rr - k, b), point2: pt(l, b - rr + k), point3: pt(l, b - rr) });
            s.AddLine(pt(l, t + rr));
            s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: pt(l, t + rr - k), point2: pt(l + rr - k, t), point3: pt(l + rr, t) });
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close()?;
            Ok(g)
        }
    }

    fn fill(&self, rect: (f32, f32, f32, f32), radius: f32, color: &D2D1_COLOR_F, edge: bool) -> Result<()> {
        unsafe {
            let g = self.capsule(rect.0, rect.1, rect.2, rect.3, radius)?;
            let brush = self.rt.CreateSolidColorBrush(color, None)?;
            self.rt.FillGeometry(&g, &brush, None);
            if edge {
                let e = self.rt.CreateSolidColorBrush(&EDGE, None)?;
                self.rt.DrawGeometry(&g, &e, 1.0, None);
            }
        }
        Ok(())
    }

    fn text(&self, s: &str, fmt: &IDWriteTextFormat, x: f32, y: f32, maxw: f32, color: &D2D1_COLOR_F) -> Result<f32> {
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let layout = self.dw.CreateTextLayout(&wide, fmt, maxw, 100.0)?;
            let brush = self.rt.CreateSolidColorBrush(color, None)?;
            self.rt.DrawTextLayout(pt(x, y), &layout, &brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok(m.widthIncludingTrailingWhitespace)
        }
    }

    fn render(&mut self) -> Result<()> {
        let t0 = Instant::now();
        self.ensure_dib();
        let (pw, ph) = self.bits;
        unsafe {
            self.rt.BindDC(self.dc, &RECT { left: 0, top: 0, right: pw, bottom: ph })?;
            self.rt.BeginDraw();
            self.rt.Clear(Some(&D2D1_COLOR_F::default()));
            let catch = self.rt.CreateSolidColorBrush(&CATCH, None)?;
            self.rt.FillRectangle(&D2D_RECT_F { left: LOG.0, top: LOG.1, right: LOG.2, bottom: LOG.3 }, &catch);

            // Top bar.
            self.fill(TOP, 17.0, &GLASS, true)?;
            let tw = 160.0;
            let label = "Groovy · Night";
            let _ = self.text(label, &self.body, TOP.0 + 36.0, TOP.1 + 8.0, tw, &INK)?;

            // The log, clipped, only the visible bubbles.
            self.rt.PushAxisAlignedClip(&D2D_RECT_F { left: LOG.0, top: LOG.1, right: LOG.2, bottom: LOG.3 }, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let ink = self.rt.CreateSolidColorBrush(&INK, None)?;
            for it in &self.items {
                let y = LOG.1 + it.y - self.scroll;
                if y + it.h < LOG.1 || y > LOG.3 {
                    continue;
                }
                let x = if it.mine { LOG.2 - it.w } else { LOG.0 };
                let (color, radius) = if it.code { (CODE_BG, 12.0) } else if it.mine { (ACCENT, 16.0) } else { (GLASS, 16.0) };
                self.fill((x, y, x + it.w, y + it.h), radius, &color, !it.mine)?;
                let pad = if it.code { 12.0 } else { 8.0 };
                self.rt.DrawTextLayout(pt(x + 12.0, y + pad), &it.layout, &ink, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
            }
            self.rt.PopAxisAlignedClip();

            // Input pill, its text (the tail when it overflows), caret, Send.
            self.fill(BAR, 24.0, &GLASS, true)?;
            let field_w = FIELD.2 - FIELD.0;
            self.rt.PushAxisAlignedClip(&D2D_RECT_F { left: FIELD.0, top: FIELD.1, right: FIELD.2, bottom: FIELD.3 }, D2D1_ANTIALIAS_MODE_ALIASED);
            let caret_x = if self.input.is_empty() {
                let _ = self.text("Message Groovy…", &self.body, FIELD.0, FIELD.1 + 7.0, 1000.0, &DIM)?;
                FIELD.0
            } else {
                let s = String::from_utf16_lossy(&self.input);
                let wide = self.measure(&s)?;
                let x = FIELD.0 - (wide - field_w + 4.0).max(0.0);
                self.text(&s, &self.body, x, FIELD.1 + 7.0, 10_000.0, &INK)?;
                x + wide
            };
            self.rt.FillRectangle(&D2D_RECT_F { left: caret_x, top: FIELD.1 + 7.0, right: caret_x + 1.5, bottom: FIELD.3 - 7.0 }, &ink);
            self.rt.PopAxisAlignedClip();
            self.fill(SEND, 16.0, &ACCENT, false)?;
            let _ = self.text("Send", &self.body, SEND.0 + 19.0, SEND.1 + 7.0, 100.0, &INK)?;
            self.rt.EndDraw(None, None)?;

            // Hand the premultiplied pixels to DWM.
            let screen = GetDC(None);
            let mut rc = RECT::default();
            GetWindowRect(self.hwnd, &mut rc)?;
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            UpdateLayeredWindow(
                self.hwnd,
                Some(screen),
                Some(&POINT { x: rc.left, y: rc.top }),
                Some(&SIZE { cx: pw, cy: ph }),
                Some(self.dc),
                Some(&POINT { x: 0, y: 0 }),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
            ReleaseDC(None, screen);
            self.place_ime(caret_x);
        }
        self.frames += 1;
        self.frame_ms.push(t0.elapsed().as_secs_f32() * 1000.0);
        Ok(())
    }

    fn measure(&self, s: &str) -> Result<f32> {
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let layout = self.dw.CreateTextLayout(&wide, &self.body, 10_000.0, 100.0)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok(m.widthIncludingTrailingWhitespace)
        }
    }

    /// Puts the IME's composition and candidate windows at the caret.
    fn place_ime(&self, caret_x: f32) {
        unsafe {
            let himc = ImmGetContext(self.hwnd);
            if himc.is_invalid() {
                return;
            }
            let cf = COMPOSITIONFORM {
                dwStyle: CFS_POINT,
                ptCurrentPos: POINT { x: (caret_x * self.scale) as i32, y: (FIELD.1 * self.scale) as i32 },
                rcArea: RECT::default(),
            };
            let _ = ImmSetCompositionWindow(himc, &cf);
            let _ = ImmReleaseContext(self.hwnd, himc);
        }
    }

    fn send(&mut self) -> Result<()> {
        if self.input.is_empty() {
            return Ok(());
        }
        let s = String::from_utf16_lossy(&std::mem::take(&mut self.input));
        self.typed.push_str(&s);
        write_stats(self.frames, &mut self.frame_ms.clone(), &self.typed);
        self.push(true, false, &s)?;
        self.target = self.max_scroll();
        self.scroll = self.target;
        Ok(())
    }

    fn paste(&mut self) {
        unsafe {
            if OpenClipboard(Some(self.hwnd)).is_err() {
                return;
            }
            if let Ok(h) = GetClipboardData(13 /* CF_UNICODETEXT */) {
                let p = GlobalLock(HGLOBAL(h.0)) as *const u16;
                if !p.is_null() {
                    let mut n = 0;
                    while *p.add(n) != 0 && n < 4096 {
                        n += 1;
                    }
                    self.input.extend_from_slice(std::slice::from_raw_parts(p, n));
                    let _ = GlobalUnlock(HGLOBAL(h.0));
                }
            }
            let _ = CloseClipboard();
        }
    }
}

// ── Accessibility (AccessKit → UI Automation) ────────────────────────────────

const ROOT: NodeId = NodeId(1);
const LOG_ID: NodeId = NodeId(2);
const INPUT_ID: NodeId = NodeId(3);
const SEND_ID: NodeId = NodeId(4);

fn rect(r: (f32, f32, f32, f32), s: f32) -> Rect {
    Rect { x0: (r.0 * s) as f64, y0: (r.1 * s) as f64, x1: (r.2 * s) as f64, y1: (r.3 * s) as f64 }
}

fn tree() -> TreeUpdate {
    A11Y.with(|a| {
        let (input, s, count) = &*a.borrow();
        let mut root = Node::new(Role::Window);
        root.set_label("Groovy spike");
        root.set_children(vec![LOG_ID, INPUT_ID, SEND_ID]);
        let mut log = Node::new(Role::Log);
        log.set_label(format!("Chat, {count} messages"));
        log.set_bounds(rect(LOG, *s));
        let mut field = Node::new(Role::TextInput);
        field.set_label("Message Groovy");
        field.set_value(input.as_str());
        field.set_bounds(rect(FIELD, *s));
        field.add_action(Action::Focus);
        let mut send = Node::new(Role::Button);
        send.set_label("Send");
        send.set_bounds(rect(SEND, *s));
        send.add_action(Action::Click);
        TreeUpdate {
            nodes: vec![(ROOT, root), (LOG_ID, log), (INPUT_ID, field), (SEND_ID, send)],
            tree: Some(TreeInfo::new(ROOT)),
            tree_id: TreeId::ROOT,
            focus: INPUT_ID,
        }
    })
}

struct Activation;
impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        Some(tree())
    }
}

struct Actions(isize);
impl ActionHandler for Actions {
    fn do_action(&mut self, req: ActionRequest) {
        if req.action == Action::Click && req.target_node == SEND_ID {
            unsafe {
                let _ = PostMessageW(Some(HWND(self.0 as *mut _)), WM_APP_SEND, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn sync_a11y() {
    let snap = APP.with(|a| a.borrow().as_ref().map(|a| (String::from_utf16_lossy(&a.input), a.scale, a.items.len() as u32)));
    if let Some(s) = snap {
        A11Y.with(|a| *a.borrow_mut() = s);
    }
    let events = ADAPTER.with(|ad| ad.borrow_mut().as_mut().and_then(|ad| ad.update_if_active(tree)));
    if let Some(e) = events {
        e.raise();
    }
}

// ── Window ───────────────────────────────────────────────────────────────────

fn with_app<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|a| a.borrow_mut().as_mut().map(f))
}

fn redraw() {
    with_app(|a| {
        let _ = a.render();
    });
}

fn finish() {
    with_app(|a| {
        let all = format!("{}{}", a.typed, String::from_utf16_lossy(&a.input));
        write_stats(a.frames, &mut a.frame_ms, &all);
    });
    unsafe { PostQuitMessage(0) };
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled: Option<LRESULT> = match msg {
        WM_MOUSEWHEEL => {
            let delta = (wp.0 >> 16) as i16 as f32 / 120.0;
            with_app(|a| {
                a.target = (a.target - delta * 48.0).clamp(0.0, a.max_scroll());
                unsafe { SetTimer(Some(hwnd), TIMER_SCROLL, 16, None) };
            });
            Some(LRESULT(0))
        }
        WM_TIMER if wp.0 == TIMER_SCROLL => {
            let moving = with_app(|a| {
                let d = a.target - a.scroll;
                a.scroll = if d.abs() < 0.5 { a.target } else { a.scroll + d * 0.35 };
                d.abs() >= 0.5
            });
            if moving != Some(true) {
                unsafe { let _ = KillTimer(Some(hwnd), TIMER_SCROLL); }
            }
            redraw();
            Some(LRESULT(0))
        }
        WM_LBUTTONDOWN => {
            let (x, y) = ((lp.0 & 0xffff) as i16 as f32, ((lp.0 >> 16) & 0xffff) as i16 as f32);
            let scale = with_app(|a| a.scale).unwrap_or(1.0);
            let (x, y) = (x / scale, y / scale);
            let inside = |r: (f32, f32, f32, f32)| x >= r.0 && x <= r.2 && y >= r.1 && y <= r.3;
            unsafe { let _ = SetFocus(Some(hwnd)); }
            if inside(SEND) {
                unsafe { let _ = PostMessageW(Some(hwnd), WM_APP_SEND, WPARAM(0), LPARAM(0)); }
            } else if inside(TOP) {
                // Drag the window by its top capsule.
                unsafe {
                    let _ = ReleaseCapture();
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0)));
                }
            }
            Some(LRESULT(0))
        }
        WM_APP_SEND => {
            with_app(|a| { let _ = a.send(); });
            redraw();
            sync_a11y();
            Some(LRESULT(0))
        }
        WM_KEYDOWN => {
            let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
            let vk = wp.0 as u16;
            if vk == VK_ESCAPE.0 {
                finish();
            } else if vk == VK_RETURN.0 {
                unsafe { let _ = PostMessageW(Some(hwnd), WM_APP_SEND, WPARAM(0), LPARAM(0)); }
            } else if vk == VK_BACK.0 {
                with_app(|a| {
                    // One character back, a surrogate pair as one.
                    if let Some(last) = a.input.pop() {
                        if (0xDC00..0xE000).contains(&last) && a.input.last().is_some_and(|h| (0xD800..0xDC00).contains(h)) {
                            a.input.pop();
                        }
                    }
                });
                redraw();
                sync_a11y();
            } else if ctrl && vk == b'V' as u16 {
                with_app(|a| a.paste());
                redraw();
                sync_a11y();
            }
            Some(LRESULT(0))
        }
        WM_CHAR => {
            // Typed text, IME results (DefWindowProc turns them into WM_CHAR)
            // and emoji (two WM_CHARs, a surrogate pair) all arrive here.
            let c = wp.0 as u16;
            if c >= 0x20 && c != 0x7f {
                with_app(|a| a.input.push(c));
                // Draw once the pair is whole.
                if !(0xD800..0xDC00).contains(&c) {
                    redraw();
                    sync_a11y();
                }
            }
            Some(LRESULT(0))
        }
        WM_DPICHANGED => {
            let suggested = unsafe { &*(lp.0 as *const RECT) };
            with_app(|a| {
                a.scale = (wp.0 & 0xffff) as f32 / 96.0;
                unsafe { a.rt.SetDpi(96.0 * a.scale, 96.0 * a.scale) };
            });
            unsafe {
                let _ = SetWindowPos(hwnd, None, suggested.left, suggested.top, suggested.right - suggested.left, suggested.bottom - suggested.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            redraw();
            Some(LRESULT(0))
        }
        WM_SETCURSOR => {
            unsafe { SetCursor(LoadCursorW(None, IDC_ARROW).ok()) };
            Some(LRESULT(1))
        }
        WM_CLOSE => {
            finish();
            Some(LRESULT(0))
        }
        _ => None,
    };
    handled.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) })
}

pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst = GetModuleHandleW(None).unwrap();
        let class = w!("GroovySpikeD2D");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: class, ..Default::default() };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class,
            w!("Groovy spike"),
            WS_POPUP,
            200, 120, W as i32, H as i32,
            None, None, Some(inst.into()), None,
        )
        .unwrap();
        let app = App::new(hwnd).expect("Direct2D/DirectWrite");
        let s = app.scale;
        let _ = SetWindowPos(hwnd, None, 200, 120, (W * s) as i32, (H * s) as i32, SWP_NOZORDER | SWP_NOACTIVATE);
        APP.with(|a| *a.borrow_mut() = Some(app));
        sync_a11y();
        let adapter = accesskit_windows::SubclassingAdapter::new(hwnd, Activation, Actions(hwnd.0 as isize));
        ADAPTER.with(|a| *a.borrow_mut() = Some(adapter));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        redraw();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        ADAPTER.with(|a| a.borrow_mut().take());
    }
}
