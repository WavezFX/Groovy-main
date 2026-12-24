// The native home's window (Windows): a DWM-composited popup like the pill's
// (its pixels' alpha composed, Windows' blur behind it cut by a region to the
// capsules' union with Backdrop None, or to the panel with Soft and Solid),
// drawn by paint.rs with GDI text. It exists only while the home is open:
// closing destroys it, its DIBs and fonts, so a folded island costs nothing.
// No timer at rest: it draws on input and when the facts change.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CombineRgn, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreatePolygonRgn, CreateRectRgn, DeleteDC, DeleteObject,
    DrawTextW, EndPaint, GdiFlush, GetDC, GetTextExtentPoint32W, ReleaseDC, SelectObject, SetBkMode, SetTextColor, SetWindowRgn,
    ANTIALIASED_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_RTLREADING,
    DT_SINGLELINE, HBITMAP, HDC, HFONT, HGDIOBJ, HRGN, OUT_DEFAULT_PRECIS, PAINTSTRUCT, RGN_OR, SRCCOPY, TRANSPARENT, WINDING,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetWindowRect, KillTimer, LoadCursorW, RegisterClassW, SetTimer, SetWindowPos,
    ShowWindow, CS_DBLCLKS, HWND_TOPMOST, IDC_ARROW, SWP_NOACTIVATE, SW_SHOWNOACTIVATE, WM_CAPTURECHANGED, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

use super::face::{add_face, face, Face, Facts};
use super::layout::{self, Hit};
use super::model::{pages_of, page_key, turn_page, Tile, UpNext, CELLS};
use super::paint::{self, Font, Look, Scene, Text};
use crate::native_island::draw::{Canvas, Mask, Pose, Rect};

/// Not in the `windows` crate's WindowsAndMessaging (it is TrackMouseEvent's).
const WM_MOUSELEAVE: u32 = 0x02A3;

/// What the user did on the home.
pub enum Input {
    /// A tile, by its index among all the tiles.
    Tile(usize),
    /// The "+ Add a tile" cell.
    Add,
    /// The music tile's play / pause.
    Play,
    /// The Spotify card's previous / next.
    Spotify(&'static str),
    /// The nav: 1 chat, 2 add, 3 settings, 4 sound (0 is the home itself).
    Nav(usize),
    /// Up next's buttons: 0 Dictate, 1 Call, 2 Record.
    Action(usize),
    /// The cursor left it, or Esc: it folds back to the pill.
    Closed,
}

pub struct Config {
    pub scale: f32,
    pub rtl: bool,
    pub look: Look,
    pub tiles: Vec<Tile>,
    pub next: UpNext,
    pub actions: Vec<String>,
    pub style: String,
    pub muted: bool,
    /// Local time minus UTC (the cards' clocks).
    pub offset_ms: i64,
    pub on_input: Rc<dyn Fn(Input)>,
}

/// Leaving the home folds it after this long (a quick slip of the cursor doesn't).
const LEAVE_MS: u32 = 700;
/// A cut tile's tooltip after the cursor rests this long on it.
const TIP_MS: u32 = 450;
/// A screen reader's click, posted from AccessKit's thread: wparam is the target (`a11y_code`).
const WM_A11Y: u32 = 0x8000 + 41;
const WM_GETOBJECT: u32 = 0x003D;
const LEAVE: usize = 1;
const TIP: usize = 2;

/// GDI text into coverage masks: one font per style, runs cached while the home is open.
pub(crate) struct GdiText {
    dc: HDC,
    scale: f32,
    fonts: HashMap<Font, HFONT>,
    cache: HashMap<(String, Font, u32, bool), Rc<Mask>>,
}

impl GdiText {
    /// Text for a window at `scale`: its DC, fonts and runs live as long as it does.
    pub(crate) fn new(scale: f32) -> GdiText {
        GdiText { dc: unsafe { CreateCompatibleDC(None) }, scale, fonts: HashMap::new(), cache: HashMap::new() }
    }

    unsafe fn font(&mut self, f: Font) -> HFONT {
        if let Some(h) = self.fonts.get(&f) {
            return *h;
        }
        let face: PCWSTR = if f.icon() {
            w!("Segoe MDL2 Assets")
        } else if f == Font::Mono {
            w!("Consolas")
        } else {
            w!("Segoe UI Variable Text")
        };
        let h = CreateFontW(
            -((f.px() * self.scale).round() as i32),
            0,
            0,
            0,
            f.weight() as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            face,
        );
        self.fonts.insert(f, h);
        h
    }

    unsafe fn render(&mut self, s: &str, f: Font, max_w: u32, rtl: bool) -> Mask {
        let font = self.font(f);
        let old = SelectObject(self.dc, HGDIOBJ(font.0));
        let mut wide: Vec<u16> = s.encode_utf16().collect();
        let mut size = windows::Win32::Foundation::SIZE::default();
        let _ = GetTextExtentPoint32W(self.dc, &wide, &mut size);
        let (full, h) = (size.cx.max(1) as u32, size.cy.max(1) as u32);
        let w = if max_w > 0 { full.min(max_w) } else { full };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let empty = Mask { w, h, a: vec![0; (w * h) as usize] };
        let Ok(bmp) = CreateDIBSection(Some(self.dc), &crate::native_island::win::dib(w, h), DIB_RGB_COLORS, &mut bits, None, 0) else {
            SelectObject(self.dc, old);
            return empty;
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            SelectObject(self.dc, old);
            return empty;
        }
        let prev = SelectObject(self.dc, HGDIOBJ(bmp.0));
        SetBkMode(self.dc, TRANSPARENT);
        SetTextColor(self.dc, COLORREF(0x00FF_FFFF));
        let mut r = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
        let align = if rtl { DT_RIGHT | DT_RTLREADING } else { DT_LEFT };
        let _ = DrawTextW(self.dc, &mut wide, &mut r, DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | align);
        let _ = GdiFlush();
        let px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
        // Grey anti-aliased text, white on black: any channel is the coverage.
        let a = px.chunks_exact(4).map(|p| p[0].max(p[1]).max(p[2])).collect();
        SelectObject(self.dc, prev);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        SelectObject(self.dc, old);
        Mask { w, h, a }
    }
}

impl Text for GdiText {
    fn run(&mut self, s: &str, font: Font, max_w: u32, rtl: bool) -> Rc<Mask> {
        let key = (s.to_string(), font, max_w, rtl);
        if let Some(m) = self.cache.get(&key) {
            return m.clone();
        }
        let m = Rc::new(unsafe { self.render(s, font, max_w, rtl) });
        if self.cache.len() > 400 {
            self.cache.clear();
        }
        self.cache.insert(key, m.clone());
        m
    }
}

impl Drop for GdiText {
    fn drop(&mut self) {
        unsafe {
            for (_, f) in self.fonts.drain() {
                let _ = DeleteObject(HGDIOBJ(f.0));
            }
            let _ = DeleteDC(self.dc);
        }
    }
}

struct State {
    hwnd: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    canvas: Canvas,
    text: GdiText,
    cfg: Config,
    facts: Facts,
    page: usize,
    hover: Hit,
    tooltip: Option<usize>,
    buttons: Vec<Rect>,
    /// A tile grown into its card: its kind and the page cell it grew from; the card's buttons.
    grown: Option<(super::model::Grown, usize)>,
    card_buttons: Vec<Rect>,
    region: Option<(usize, usize, Option<usize>)>,
    tracking: bool,
    pressed: bool,
    frames: u64,
    /// UI Automation (AccessKit): made with the window, active once a screen reader asks.
    adapter: Option<accesskit_windows::Adapter>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    /// UI Automation events from the last tree update, raised once the state is released.
    static EVENTS: RefCell<Vec<accesskit_windows::QueuedEvents>> = const { RefCell::new(Vec::new()) };
}

fn raise_events() {
    let queued: Vec<_> = EVENTS.with(|e| e.borrow_mut().drain(..).collect());
    for q in queued {
        q.raise();
    }
}

fn a11y_code(t: super::a11y::Target) -> usize {
    use super::a11y::Target::*;
    match t {
        Nav(i) => 0x100 + i,
        Action(i) => 0x200 + i,
        Cell(i) => 0x300 + i,
        Dot(p) => 0x400 + p,
        // A card's button is Hit::Action(100 + i), as a click on it.
        CardButton(i) => 0x200 + 100 + i,
    }
}

fn a11y_hit(code: usize) -> Hit {
    match code >> 8 {
        1 => Hit::Nav(code & 0xff),
        2 => Hit::Action(code & 0xff),
        3 => Hit::Cell(code & 0xff),
        4 => Hit::Dot(code & 0xff),
        _ => Hit::Outside,
    }
}

/// A screen reader's click: posted to the window's thread, which acts on it as on a mouse click.
struct Actions(isize);

impl accesskit::ActionHandler for Actions {
    fn do_action(&mut self, r: accesskit::ActionRequest) {
        if r.action != accesskit::Action::Click {
            return;
        }
        if let Some(t) = super::a11y::target(r.target_node) {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(HWND(self.0 as _)), WM_A11Y, WPARAM(a11y_code(t)), LPARAM(0));
            }
        }
    }
}

/// The tree as it is now, for the screen reader's first look.
struct Initial(Option<accesskit::TreeUpdate>);

impl accesskit::ActivationHandler for Initial {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        self.0.take()
    }
}

fn a11y_tree(s: &State) -> accesskit::TreeUpdate {
    let (faces, idx, pages) = s.page_cells();
    let add = idx.iter().position(|i| i.is_none());
    let card = s.grown.map(|(kind, _)| {
        let c = super::card::card(kind, &s.facts, s.cfg.offset_ms);
        let buttons: Vec<(String, Rect)> = c.buttons.iter().map(|b| b.0.clone()).zip(s.card_buttons.iter().copied()).collect();
        (c, super::card::panel(kind, s.cfg.rtl), buttons)
    });
    super::a11y::tree(&super::a11y::View {
        scale: s.cfg.scale,
        rtl: s.cfg.rtl,
        muted: s.cfg.muted,
        next: (&s.cfg.next.label, &s.cfg.next.title, &s.cfg.next.detail),
        actions: &s.cfg.actions,
        buttons: &s.buttons,
        cells: &faces,
        add,
        page: s.page.min(pages - 1),
        pages,
        card: card.as_ref().map(|(c, panel, buttons)| super::a11y::GrownView {
            title: &c.title,
            text: c.rows.iter().map(|r| if r.detail.is_empty() { r.text.clone() } else { format!("{}, {}", r.text, r.detail) }).collect::<Vec<_>>().join(". "),
            panel: *panel,
            buttons,
        }),
    })
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

impl State {
    /// This page's faces, the add cell last on the last page; and the index among all tiles of each.
    fn page_cells(&self) -> (Vec<Face>, Vec<Option<usize>>, usize) {
        let idx: Vec<Option<usize>> = (0..self.cfg.tiles.len()).map(Some).collect();
        let pages = pages_of(&idx, CELLS, None);
        let count = pages.len();
        let page = pages.get(self.page.min(count - 1)).cloned().unwrap_or_default();
        let faces = page.iter().map(|i| i.map_or_else(add_face, |i| face(&self.cfg.tiles[i], &self.facts))).collect();
        (faces, page, count)
    }
}

pub fn is_open() -> bool {
    STATE.with(|s| s.try_borrow().map(|b| b.is_some()).unwrap_or(true))
}

/// Frames drawn since it opened (the frame-count check: none at rest).
pub fn frames() -> u64 {
    with(|s| s.frames).unwrap_or(0)
}

/// Opens the home with its top left at `pos` (physical px). Main thread only.
pub fn open(cfg: Config, facts: Facts, pos: (i32, i32)) -> bool {
    if is_open() {
        return true;
    }
    unsafe {
        static CLASS: std::sync::Once = std::sync::Once::new();
        CLASS.call_once(|| {
            let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
            let class = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hCursor: cursor, lpszClassName: w!("GroovyNativeHome"), ..Default::default() };
            RegisterClassW(&class);
        });
        let (w, h) = ((layout::W * cfg.scale).ceil() as u32, (layout::H * cfg.scale).ceil() as u32);
        let Ok(hwnd) =
            CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("GroovyNativeHome"), w!("Groovy"), WS_POPUP, pos.0, pos.1, w as i32, h as i32, None, None, None, None)
        else {
            return false;
        };
        let Some((dc, bitmap, bits)) = crate::native_island::win::section(w, h) else {
            let _ = DestroyWindow(hwnd);
            return false;
        };
        crate::platform::no_frame_border_hwnd(hwnd.0 as isize);
        crate::native_island::win::per_pixel_alpha(hwnd);
        let text = GdiText { dc: CreateCompatibleDC(None), scale: cfg.scale, fonts: HashMap::new(), cache: HashMap::new() };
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
            facts,
            page: 0,
            hover: Hit::Outside,
            tooltip: None,
            buttons: Vec::new(),
            grown: None,
            card_buttons: Vec::new(),
            region: None,
            tracking: false,
            pressed: false,
            frames: 0,
            // Never made inside WM_GETOBJECT (AccessKit's rule): here, with the window.
            adapter: Some(accesskit_windows::Adapter::new(accesskit_windows::HWND(hwnd.0), false, Actions(hwnd.0 as isize))),
        };
        STATE.with(|s| *s.borrow_mut() = Some(state));
        with(|s| render(s));
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE);
        // The cursor is usually on it already (it opened from the pill): a leave is tracked from here.
        with(|s| {
            track(s);
            let _ = SetTimer(Some(s.hwnd), LEAVE, LEAVE_MS * 3, None);
        });
    }
    true
}

/// Closes the home: the window, its pixels and its fonts go.
pub fn close() {
    let gone = STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut b| b.take()));
    if let Some(s) = gone {
        unsafe {
            let _ = DestroyWindow(s.hwnd);
            let _ = DeleteObject(HGDIOBJ(s.bitmap.0));
            let _ = DeleteDC(s.dc);
        }
        drop(s);
    }
}

/// New facts: drawn again only if what the tiles show changed.
pub fn set_facts(f: Facts) {
    with(|s| {
        if s.facts != f {
            s.facts = f;
            unsafe { render(s) };
        }
    });
    raise_events();
}

/// Groovy's sounds were switched on or off from the nav.
pub fn set_muted(muted: bool) {
    with(|s| {
        s.cfg.muted = muted;
        unsafe { render(s) };
    });
    raise_events();
}

unsafe fn track(s: &mut State) {
    if !s.tracking {
        let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: s.hwnd, dwHoverTime: 0 };
        let _ = TrackMouseEvent(&mut t);
        s.tracking = true;
    }
}

unsafe fn render(s: &mut State) {
    let (faces, idx, pages) = s.page_cells();
    let card = s.grown.map(|(kind, _)| super::card::card(kind, &s.facts, s.cfg.offset_ms));
    let add = idx.iter().position(|i| i.is_none());
    let scene = Scene {
        scale: s.cfg.scale,
        rtl: s.cfg.rtl,
        look: s.cfg.look,
        face: Pose::default(),
        next: &s.cfg.next,
        actions: &s.cfg.actions,
        cells: &faces,
        add,
        page: s.page.min(pages - 1),
        pages,
        hover: s.hover,
        tooltip: s.tooltip,
        muted: s.cfg.muted,
        grown: card.as_ref().zip(s.grown).map(|(c, (_, from))| (c, from)),
    };
    (s.buttons, s.card_buttons) = paint::paint(&mut s.canvas, &scene, &mut s.text);
    // The screen reader's tree follows what is drawn (only once one has asked).
    let tree = a11y_tree(s);
    if let Some(events) = s.adapter.as_mut().and_then(|a| a.update_if_active(|| tree)) {
        EVENTS.with(|e| e.borrow_mut().push(events));
    }
    std::ptr::copy_nonoverlapping(s.canvas.px.as_ptr(), s.bits, s.canvas.px.len());
    // The window (its blur and the mouse) is cut to what is drawn.
    let key = (faces.len() + if s.grown.is_some() { 100 } else { 0 }, pages, s.tooltip);
    if s.region != Some(key) {
        let k = s.cfg.scale;
        let mut parts = match s.cfg.look.backdrop {
            paint::Backdrop::None => match s.grown {
                None => layout::capsules(faces.len(), pages, s.cfg.rtl),
                Some((kind, from)) => {
                    let mut v = vec![layout::nav(), layout::up_next(), super::card::panel(kind, s.cfg.rtl)];
                    v.extend(paint::spots(faces.len(), Some((kind, from)), s.cfg.rtl).into_iter().map(|x| x.1));
                    v.extend(layout::dots(pages));
                    v
                }
            },
            _ => vec![Rect { x: 0.0, y: 0.0, w: layout::W, h: layout::H }],
        };
        if let Some(t) = s.tooltip {
            // The tooltip's room (its exact size is paint's; the cell's neighbour row is enough).
            let c = layout::cell(t, s.cfg.rtl);
            parts.push(layout::tooltip(c, layout::W, 40.0));
        }
        let rgn = CreateRectRgn(0, 0, 0, 0);
        for p in parts {
            let r = if p.w >= layout::W { layout::R_PANEL } else if p.h <= layout::DOTS_H { 8.0 } else { layout::R_CAP };
            let pts: Vec<POINT> = crate::squircle::points((p.x * k) as f64, (p.y * k) as f64, (p.w * k) as f64, (p.h * k) as f64, (r * k) as f64, (r * k) as f64, 16)
                .into_iter()
                .map(|(x, y)| POINT { x: x.round() as i32, y: y.round() as i32 })
                .collect();
            let one: HRGN = CreatePolygonRgn(&pts, WINDING);
            let _ = CombineRgn(Some(rgn), Some(rgn), Some(one), RGN_OR);
            let _ = DeleteObject(HGDIOBJ(one.0));
        }
        SetWindowRgn(s.hwnd, Some(rgn), false);
        s.region = Some(key);
    }
    let dc = GetDC(Some(s.hwnd));
    let _ = BitBlt(dc, 0, 0, s.canvas.w as i32, s.canvas.h as i32, Some(s.dc), 0, 0, SRCCOPY);
    ReleaseDC(Some(s.hwnd), dc);
    s.frames += 1;
}

fn hit_at(s: &State, x: f32, y: f32) -> (Hit, Vec<Option<usize>>) {
    let (faces, idx, pages) = s.page_cells();
    let (x, y) = (x / s.cfg.scale, y / s.cfg.scale);
    let music = faces.iter().position(|f| f.playing.is_some());
    if let Some((kind, from)) = s.grown {
        if let Some(h) = super::card::hit(super::card::panel(kind, s.cfg.rtl), &s.card_buttons, x, y) {
            return (h, idx);
        }
        for (i, r) in paint::spots(faces.len(), Some((kind, from)), s.cfg.rtl) {
            if r.contains(x, y) {
                return (if music == Some(i) && layout::play_button(r).contains(x, y) { Hit::Play(i) } else { Hit::Cell(i) }, idx);
            }
        }
        return (layout::hit(x, y, 0, pages, None, &s.buttons, s.cfg.rtl), idx);
    }
    (layout::hit(x, y, faces.len(), pages, music, &s.buttons, s.cfg.rtl), idx)
}

/// Whether a cell's title or line is cut (its tooltip has something to add).
fn cut(s: &mut State, i: usize) -> bool {
    let (faces, _, _) = s.page_cells();
    let Some(f) = faces.get(i) else { return false };
    let room = ((layout::cell_w() - 2.0 * layout::PAD) * s.cfg.scale) as u32;
    !s.text.fits(&f.title, Font::Title, room) || !s.text.fits(&f.sub, Font::Sub, room)
}

fn turn(s: &mut State, to: i64) {
    let (_, _, pages) = s.page_cells();
    let (page, _) = turn_page(s.page, pages, to, false);
    if page != s.page {
        s.page = page;
        s.grown = None;
        s.tooltip = None;
        s.region = None;
        unsafe { render(s) };
    }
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
            with(|s| {
                track(s);
                let _ = KillTimer(Some(hwnd), LEAVE);
                let (x, y) = at();
                let (h, _) = hit_at(s, x, y);
                if h != s.hover {
                    s.hover = h;
                    let _ = KillTimer(Some(hwnd), TIP);
                    if s.tooltip.take().is_some() {
                        s.region = None;
                    }
                    if let Hit::Cell(_) = h {
                        let _ = SetTimer(Some(hwnd), TIP, TIP_MS, None);
                    }
                    render(s);
                }
            });
        }
        WM_MOUSELEAVE => {
            with(|s| {
                s.tracking = false;
                s.hover = Hit::Outside;
                let _ = KillTimer(Some(hwnd), TIP);
                if s.tooltip.take().is_some() {
                    s.region = None;
                }
                render(s);
                let _ = SetTimer(Some(hwnd), LEAVE, LEAVE_MS, None);
            });
        }
        WM_TIMER => {
            let id = wparam.0;
            let _ = KillTimer(Some(hwnd), id);
            if id == LEAVE {
                // Folded only if the cursor really is away (a drag, a menu, a slip back keep it).
                let mut p = POINT::default();
                let mut r = RECT::default();
                let _ = GetCursorPos(&mut p);
                let _ = GetWindowRect(hwnd, &mut r);
                let inside = p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
                let on = inside && with(|s| hit_at(s, (p.x - r.left) as f32, (p.y - r.top) as f32).0 != Hit::Outside).unwrap_or(false);
                if !on {
                    input = Some(Input::Closed);
                } else {
                    with(|s| track(s));
                }
            } else if id == TIP {
                with(|s| {
                    if let Hit::Cell(i) = s.hover {
                        if cut(s, i) {
                            s.tooltip = Some(i);
                            render(s);
                        }
                    }
                });
            }
        }
        WM_LBUTTONDOWN => {
            with(|s| s.pressed = true);
            SetCapture(hwnd);
        }
        WM_LBUTTONUP => {
            // The press is read before ReleaseCapture: it sends WM_CAPTURECHANGED at once, which clears it.
            let pressed = with(|s| std::mem::take(&mut s.pressed)).unwrap_or(false);
            let _ = ReleaseCapture();
            input = with(|s| {
                if !pressed {
                    return None;
                }
                let (x, y) = at();
                let (h, _) = hit_at(s, x, y);
                act(s, h)
            })
            .flatten();
        }
        WM_A11Y => {
            input = with(|s| act(s, a11y_hit(wparam.0))).flatten();
        }
        WM_GETOBJECT => {
            // The tree is built with the state borrowed; UI Automation is answered after it is released.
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
        WM_CAPTURECHANGED => {
            with(|s| s.pressed = false);
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xffff) as i16;
            with(|s| turn(s, s.page as i64 + if delta < 0 { 1 } else { -1 }));
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 {
                input = Some(Input::Closed);
            } else {
                with(|s| {
                    let d = page_key(wparam.0 as u32, s.cfg.rtl);
                    if d != 0 {
                        turn(s, s.page as i64 + d);
                    }
                });
            }
        }
        _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
    }
    raise_events();
    if let Some(i) = input {
        // Run the action with the state released: it may close the home.
        let cb = STATE.with(|st| st.try_borrow().ok().and_then(|b| b.as_ref().map(|s| s.cfg.on_input.clone())));
        if let Some(cb) = cb {
            cb(i);
        }
    }
    LRESULT(0)
}

/// What a click (or a screen reader's) on `h` does.
fn act(s: &mut State, h: Hit) -> Option<Input> {
    let (_, idx, _) = s.page_cells();
    match h {
        // A card's button.
        Hit::Action(n) if n >= 100 => {
            let (kind, from) = s.grown?;
            let card = super::card::card(kind, &s.facts, s.cfg.offset_ms);
            match card.buttons.get(n - 100)?.1 {
                super::card::Do::Fold => {
                    s.grown = None;
                    s.region = None;
                    unsafe { render(s) };
                    None
                }
                super::card::Do::PlayPause => Some(Input::Play),
                super::card::Do::Previous => Some(Input::Spotify("previous")),
                super::card::Do::Next => Some(Input::Spotify("next")),
                super::card::Do::OpenWeb => idx.get(from).copied().flatten().map(Input::Tile),
            }
        }
        // A tile that grows does so here; tapped again it folds.
        Hit::Cell(i) if idx.get(i).copied().flatten().and_then(|t| super::model::grows_to(s.cfg.tiles[t].kind)).is_some() => {
            let kind = super::model::grows_to(s.cfg.tiles[idx[i]?].kind)?;
            s.grown = if s.grown.map(|g| g.1) == Some(i) { None } else { Some((kind, i)) };
            s.tooltip = None;
            s.region = None;
            unsafe { render(s) };
            None
        }
        Hit::Cell(i) => match idx.get(i).copied() {
            Some(Some(t)) => Some(Input::Tile(t)),
            Some(None) => Some(Input::Add),
            None => None,
        },
        Hit::Play(_) => Some(Input::Play),
        Hit::Nav(0) => None,
        Hit::Nav(n) => Some(Input::Nav(n)),
        Hit::Action(a) => Some(Input::Action(a)),
        Hit::Dot(p) => {
            turn(s, p as i64);
            None
        }
        Hit::Home | Hit::Outside => None,
    }
}
