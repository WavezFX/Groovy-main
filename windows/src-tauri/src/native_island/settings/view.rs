// The native Settings' layout, painting and screen-reader tree (Rust UI stage
// 5). Pure: laid out with the `Text` trait (GDI on Windows, boxes in tests),
// painted on draw.rs's canvas in the capsule look (the home's colours, Backdrop
// and glass), mirrored for Arabic. Two sizes: the Settings window (sidebar and
// page) and the island's quick settings (one page, the width of a sheet).
// Nothing moves: a frame is drawn only when something changes (a click, a key,
// the cursor onto another control, a scroll), so reduced motion is the only motion.

use accesskit::{Action, Node, NodeId, Rect as AkRect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};

use super::model::{nav_pages, Ctl, Page};
use crate::i18n::t;
use crate::native_island::draw::{Canvas, Rect, Rgba};
use crate::native_island::home::paint::{Font, Look, Text};
use crate::native_island::sheet::view::wrap;

/// The Settings window, logical px.
pub const W: f32 = 860.0;
pub const H: f32 = 600.0;
/// A sidebar page's height: the Studio edition's extra section fits in the same window.
const NAV_STEP: f32 = if cfg!(feature = "studio") { 24.0 } else { 26.0 };
/// The quick settings' width (a sheet's).
pub const QW: f32 = 340.0;
pub const R_PANEL: f32 = 22.0;
const SIDEBAR_W: f32 = 196.0;
const PAD: f32 = 12.0;
const CARD_PAD: f32 = 14.0;
const CHIP_H: f32 = 26.0;
const TOGGLE: (f32, f32) = (36.0, 20.0);
/// A text field's height.
pub const FIELD_H: f32 = 30.0;
/// A QR code's white square (logical px): big enough for a phone's camera at arm's length.
pub const QR_SIDE: f32 = 220.0;
/// The Studio's editor box (Ctl::Editor): about twenty lines of code.
pub const EDITOR_H: f32 = 320.0;
/// The Studio's preview stage (logical px).
pub const FACE_STAGE: f32 = 96.0;
/// Most a quick settings window grows to before it scrolls.
const QUICK_MAX_H: f32 = 420.0;

const FG1: Rgba = Rgba::rgb8(0xf5, 0xf6, 0xf8, 1.0);
const FG2: Rgba = Rgba::rgb8(0xd5, 0xd8, 0xdd, 1.0);
const FG3: Rgba = Rgba::rgb8(0xb8, 0xbd, 0xc5, 1.0);
const FG4: Rgba = Rgba::rgb8(0x8e, 0x93, 0x9c, 1.0);
const EDGE: Rgba = Rgba(1.0, 1.0, 1.0, 0.12);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Full,
    Quick,
}

/// What a box on the screen stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Close,
    /// A sidebar page (index in `nav_pages()`).
    Nav(usize),
    /// A row's control: card, row, and the option of a choice.
    Ctl(usize, usize, Option<usize>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// A meter's track, and its filled part (not a control of its own).
    Gauge,
    Bar,
    /// A text field's capsule (the RichEdit sits in it while it is edited).
    Field,
    Chip,
    ChipOn,
    Primary,
    Track(bool),
    /// A QR code's white square; its modules are the row's (Ctl::Qr), painted over it.
    Qr,
    /// The Studio's preview: a dark stage with Groovy drawn on it (Ctl::Face).
    Face,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub target: Target,
    pub r: Rect,
    pub rad: f32,
    pub fill: Option<Fill>,
    /// In the page's scrolled area (else fixed: the close button, the sidebar).
    pub scroll: bool,
    /// What a screen reader calls it.
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ink {
    Fg1,
    Fg2,
    Fg3,
    Fg4,
    Dark,
    /// A diff's added and removed lines (Ctl::Diff).
    Add,
    Del,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub s: String,
    pub font: Font,
    pub r: Rect,
    pub ink: Ink,
    pub scroll: bool,
    pub centre: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub w: f32,
    pub h: f32,
    /// The fixed backgrounds (sidebar, header) and the scrolled cards.
    pub cards: Vec<(Rect, bool)>,
    pub items: Vec<Item>,
    pub words: Vec<Words>,
    /// The scrolled area (window px) and how tall its content is.
    pub view: Rect,
    pub content_h: f32,
    /// The items Tab stops at, in order (a choice stops once, at its chosen option).
    pub stops: Vec<usize>,
    /// Each QR code's item and its modules (side, dark), painted on its white square.
    pub qr: Vec<(usize, usize, Vec<bool>)>,
    /// Each preview's item, its look and colours (Ctl::Face).
    pub faces: Vec<(usize, String, [String; 4])>,
}

impl Frame {
    pub fn max_scroll(&self) -> f32 {
        (self.content_h - self.view.h).max(0.0)
    }
}

fn mirror(r: Rect, w: f32, rtl: bool) -> Rect {
    if rtl {
        Rect { x: w - r.x - r.w, ..r }
    } else {
        r
    }
}

fn width(text: &mut dyn Text, s: &str, f: Font, k: f32) -> f32 {
    (text.run(s, f, 0, false).w as f32 / k).ceil()
}

/// Lays out `page`. `nav` is the sidebar page shown as current.
pub fn layout(mode: Mode, page: &Page, nav: &str, text: &mut dyn Text, k: f32, rtl: bool) -> Frame {
    let w = if mode == Mode::Full { W } else { QW };
    let zero = Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 };
    let mut f = Frame { w, h: 0.0, cards: Vec::new(), items: Vec::new(), words: Vec::new(), view: zero, content_h: 0.0, stops: Vec::new(), qr: Vec::new(), faces: Vec::new() };
    let push = |f: &mut Frame, it: Item| {
        f.items.push(it);
        f.items.len() - 1
    };
    let mut stops = Vec::new();
    // The close button, top end corner.
    let close = Rect { x: w - PAD - 28.0, y: PAD, w: 28.0, h: 28.0 };
    let i = push(&mut f, Item { target: Target::Close, r: close, rad: 14.0, fill: Some(Fill::Chip), scroll: false, label: t("Close") });
    f.words.push(Words { s: "✕".into(), font: Font::Title, r: close, ink: Ink::Fg2, scroll: false, centre: true });
    let x0 = if mode == Mode::Full {
        // The sidebar.
        f.cards.push((Rect { x: PAD, y: PAD, w: SIDEBAR_W, h: H - 2.0 * PAD }, false));
        let mut y = PAD + 12.0;
        let mut n = 0;
        for s in super::model::sections() {
            f.words.push(Words { s: t(s.title).to_uppercase(), font: Font::Label, r: Rect { x: PAD + 14.0, y, w: SIDEBAR_W - 28.0, h: 16.0 }, ink: Ink::Fg4, scroll: false, centre: false });
            y += 16.0;
            for p in s.pages {
                let r = Rect { x: PAD + 6.0, y, w: SIDEBAR_W - 12.0, h: NAV_STEP - 1.0 };
                let on = p.id == nav;
                let j = push(&mut f, Item { target: Target::Nav(n), r, rad: 12.0, fill: on.then_some(Fill::ChipOn), scroll: false, label: t(p.title) });
                stops.push(j);
                f.words.push(Words { s: t(p.title), font: Font::Title, r: Rect { x: r.x + 10.0, y: r.y + 5.0, w: r.w - 20.0, h: 16.0 }, ink: if on { Ink::Fg1 } else { Ink::Fg3 }, scroll: false, centre: false });
                y += NAV_STEP;
                n += 1;
            }
            y += 6.0;
        }
        PAD + SIDEBAR_W + PAD
    } else {
        PAD
    };
    stops.insert(0, i);
    let x1 = w - PAD;
    let cw = x1 - x0;
    // The header: title and subtitle.
    let mut y = PAD + 4.0;
    f.words.push(Words { s: page.title.clone(), font: Font::Big, r: Rect { x: x0 + 4.0, y, w: cw - 44.0, h: 20.0 }, ink: Ink::Fg1, scroll: false, centre: false });
    y += 22.0;
    if !page.subtitle.is_empty() {
        for line in wrap(text, &page.subtitle, Font::Detail, cw - 44.0, 2, k) {
            f.words.push(Words { s: line, font: Font::Detail, r: Rect { x: x0 + 4.0, y, w: cw - 44.0, h: 16.0 }, ink: Ink::Fg3, scroll: false, centre: false });
            y += 16.0;
        }
    }
    y += 10.0;
    let top = y.max(PAD + 34.0);
    // The cards, in content coordinates (0 at the top of the scrolled area).
    let mut cy = 0.0;
    for (ci, card) in page.cards.iter().enumerate() {
        let start = cy;
        cy += CARD_PAD - 4.0;
        if let Some(title) = &card.title {
            f.words.push(Words { s: title.to_uppercase(), font: Font::Label, r: Rect { x: x0 + CARD_PAD, y: cy, w: cw - 2.0 * CARD_PAD, h: 16.0 }, ink: Ink::Fg4, scroll: true, centre: false });
            cy += 20.0;
        }
        let inner = cw - 2.0 * CARD_PAD;
        for (ri, row) in card.rows.iter().enumerate() {
            // The control's size decides whether it sits beside the words or under them.
            let (ctl_w, chips): (f32, Vec<f32>) = match &row.ctl {
                Ctl::Toggle { .. } => (TOGGLE.0, vec![]),
                Ctl::Choice { options, .. } => {
                    let ws: Vec<f32> = options.iter().map(|(_, l)| width(text, l, Font::Button, k) + 20.0).collect();
                    (ws.iter().sum::<f32>() + 4.0 * ws.len().saturating_sub(1) as f32, ws)
                }
                Ctl::Button { label, .. } => (width(text, label, Font::Button, k) + 24.0, vec![]),
                // A field is as wide as the card, under its words.
                Ctl::Field { .. } => (inner, vec![]),
                Ctl::Meter { .. } => (140.0, vec![]),
                // Under the words, as wide as the card allows (a phone's camera wants it big).
                Ctl::Qr { .. } => (inner, vec![]),
                Ctl::Face { .. } => (FACE_STAGE, vec![]),
                Ctl::Editor { .. } => (inner, vec![]),
                Ctl::Diff { .. } | Ctl::None => (0.0, vec![]),
            };
            let below = ctl_w > inner * 0.5;
            let words_w = if below || ctl_w == 0.0 { inner } else { inner - ctl_w - 16.0 };
            let ry = cy;
            let mut ty = cy + 4.0;
            let most = match row.ctl {
                Ctl::None => 6,
                Ctl::Diff { .. } => 1,
                _ => 2,
            };
            let name_ink = match row.ctl {
                Ctl::Diff { kind: 1 } => Ink::Add,
                Ctl::Diff { kind: -1 } => Ink::Del,
                Ctl::Diff { kind: 2 } => Ink::Fg4,
                Ctl::Diff { .. } => Ink::Fg3,
                Ctl::None if row.detail.is_none() => Ink::Fg3,
                _ => Ink::Fg1,
            };
            // A diff's line is kept as it is, its indent too (wrap() breaks at
            // spaces and would drop it), on one line cut by the ellipsis.
            let lines = if matches!(row.ctl, Ctl::Diff { .. }) { vec![row.name.replace('\t', "    ")] } else { wrap(text, &row.name, Font::Title, words_w, most, k) };
            for line in lines {
                f.words.push(Words { s: line, font: Font::Title, r: Rect { x: x0 + CARD_PAD, y: ty, w: words_w, h: 16.0 }, ink: name_ink, scroll: true, centre: false });
                ty += 17.0;
            }
            if let Some(d) = &row.detail {
                // Each line of it (an install's steps, a list) wrapped on its own.
                for line in d.split('\n').flat_map(|para| wrap(text, para, Font::Sub, words_w, 4, k)).take(10) {
                    f.words.push(Words { s: line, font: Font::Sub, r: Rect { x: x0 + CARD_PAD, y: ty, w: words_w, h: 14.0 }, ink: Ink::Fg4, scroll: true, centre: false });
                    ty += 14.0;
                }
            }
            let words_h = ty - cy;
            let (cx, ctl_y) = if below { (x0 + CARD_PAD, ty + 4.0) } else { (x1 - CARD_PAD - ctl_w, cy + ((words_h - CHIP_H) / 2.0).max(0.0)) };
            let mut bottom = ty;
            match &row.ctl {
                Ctl::Toggle { on, .. } => {
                    let r = Rect { x: x1 - CARD_PAD - TOGGLE.0, y: cy + ((words_h - TOGGLE.1) / 2.0).max(2.0), w: TOGGLE.0, h: TOGGLE.1 };
                    let j = push(&mut f, Item { target: Target::Ctl(ci, ri, None), r, rad: 10.0, fill: Some(Fill::Track(*on)), scroll: true, label: row.name.clone() });
                    stops.push(j);
                    bottom = bottom.max(r.y + r.h);
                }
                Ctl::Choice { options, at, .. } => {
                    let (mut x, mut y) = (cx, ctl_y);
                    for (oi, ((_, label), cwid)) in options.iter().zip(&chips).enumerate() {
                        if x + cwid > x1 - CARD_PAD + 0.5 && x > cx {
                            x = cx;
                            y += CHIP_H + 4.0;
                        }
                        let r = Rect { x, y, w: *cwid, h: CHIP_H };
                        let on = oi == *at;
                        let j = push(&mut f, Item { target: Target::Ctl(ci, ri, Some(oi)), r, rad: 13.0, fill: Some(if on { Fill::ChipOn } else { Fill::Chip }), scroll: true, label: label.clone() });
                        if on {
                            stops.push(j);
                        }
                        f.words.push(Words { s: label.clone(), font: Font::Button, r, ink: if on { Ink::Fg1 } else { Ink::Fg3 }, scroll: true, centre: true });
                        x += cwid + 4.0;
                        bottom = bottom.max(y + CHIP_H);
                    }
                }
                Ctl::Button { label, primary, .. } => {
                    let r = Rect { x: cx, y: ctl_y, w: ctl_w, h: CHIP_H };
                    let j = push(&mut f, Item { target: Target::Ctl(ci, ri, None), r, rad: 13.0, fill: Some(if *primary { Fill::Primary } else { Fill::Chip }), scroll: true, label: label.clone() });
                    stops.push(j);
                    f.words.push(Words { s: label.clone(), font: Font::Button, r, ink: if *primary { Ink::Dark } else { Ink::Fg1 }, scroll: true, centre: true });
                    bottom = bottom.max(r.y + r.h);
                }
                Ctl::Meter { value, label } => {
                    // Its reading above a thin capsule, filled to the value; never a tab stop.
                    let words = Rect { x: cx, y: ctl_y, w: ctl_w, h: 14.0 };
                    f.words.push(Words { s: label.clone(), font: Font::Sub, r: words, ink: Ink::Fg2, scroll: true, centre: false });
                    let track = Rect { x: cx, y: ctl_y + 18.0, w: ctl_w, h: 6.0 };
                    push(&mut f, Item { target: Target::Ctl(ci, ri, None), r: track, rad: 3.0, fill: Some(Fill::Gauge), scroll: true, label: row.name.clone() });
                    let w = (ctl_w * value.clamp(0.0, 1.0)).max(6.0);
                    // Arabic: the whole frame is mirrored at the end, so it fills from the right.
                    let bar = Rect { w, ..track };
                    push(&mut f, Item { target: Target::Ctl(ci, ri, None), r: bar, rad: 3.0, fill: Some(Fill::Bar), scroll: true, label: String::new() });
                    bottom = bottom.max(track.y + track.h);
                }
                Ctl::Face { look, colors } => {
                    let r = Rect { x: cx, y: cy + ((words_h - FACE_STAGE) / 2.0).max(0.0), w: FACE_STAGE, h: FACE_STAGE };
                    let j = push(&mut f, Item { target: Target::Ctl(ci, ri, None), r, rad: 16.0, fill: Some(Fill::Face), scroll: true, label: row.name.clone() });
                    f.faces.push((j, look.clone(), colors.clone()));
                    bottom = bottom.max(r.y + r.h);
                }
                Ctl::Qr { .. } => {
                    let r = Rect { x: x0 + CARD_PAD, y: ty + 6.0, w: QR_SIDE, h: QR_SIDE };
                    let j = push(&mut f, Item { target: Target::Ctl(ci, ri, None), r, rad: 6.0, fill: Some(Fill::Qr), scroll: true, label: row.name.clone() });
                    if let Ctl::Qr { side, dark } = &row.ctl {
                        f.qr.push((j, *side, dark.clone()));
                    }
                    bottom = bottom.max(r.y + r.h);
                }
                Ctl::Field { value, hint, secret, stored, .. } => {
                    let r = Rect { x: x0 + CARD_PAD, y: ty + 4.0, w: inner, h: FIELD_H };
                    let j = push(&mut f, Item { target: Target::Ctl(ci, ri, None), r, rad: 10.0, fill: Some(Fill::Field), scroll: true, label: row.name.clone() });
                    stops.push(j);
                    // What it holds (a secret only that one is kept), else its hint.
                    let (s, ink) = if *secret && *stored {
                        ("••••••••".to_string(), Ink::Fg2)
                    } else if !value.is_empty() {
                        (value.clone(), Ink::Fg1)
                    } else {
                        (hint.clone(), Ink::Fg4)
                    };
                    f.words.push(Words { s, font: Font::Title, r: Rect { x: r.x + 10.0, y: r.y + 7.0, w: r.w - 20.0, h: 16.0 }, ink, scroll: true, centre: false });
                    bottom = bottom.max(r.y + r.h);
                }
                Ctl::Editor { label, .. } => {
                    // The capsule the RichEdit and its line numbers sit in (win.rs's editor).
                    let r = Rect { x: x0 + CARD_PAD, y: ty + 4.0, w: inner, h: EDITOR_H };
                    let j = push(&mut f, Item { target: Target::Ctl(ci, ri, None), r, rad: 10.0, fill: Some(Fill::Field), scroll: true, label: label.clone() });
                    stops.push(j);
                    bottom = bottom.max(r.y + r.h);
                }
                Ctl::Diff { .. } | Ctl::None => {}
            }
            // A diff's lines sit close together, as the web's <pre> does.
            cy = if matches!(row.ctl, Ctl::Diff { .. }) { bottom.max(ry + 15.0) + 1.0 } else { bottom.max(ry + 20.0) + 10.0 };
        }
        cy += CARD_PAD - 10.0;
        f.cards.push((Rect { x: x0, y: start, w: cw, h: cy - start }, true));
        cy += 10.0;
    }
    f.content_h = cy;
    let h = if mode == Mode::Full { H } else { (top + cy + PAD).min(QUICK_MAX_H) };
    f.h = h;
    f.view = Rect { x: x0, y: top, w: cw, h: h - top - PAD + 2.0 };
    // Mirror for Arabic; scrolled boxes keep their content y.
    if rtl {
        for (r, _) in f.cards.iter_mut() {
            *r = mirror(*r, w, true);
        }
        for it in f.items.iter_mut() {
            it.r = mirror(it.r, w, true);
        }
        for wd in f.words.iter_mut() {
            wd.r = mirror(wd.r, w, true);
        }
        f.view = mirror(f.view, w, true);
    }
    f.stops = stops;
    f
}

/// The look's palette with the Studio's colours over it (appearance.ts's styleWith): the body, its
/// bottom (else the body darkened), the glow, the eyes (their ink lightened from it).
pub fn face_palette(look: &str, colors: &[String; 4]) -> crate::native_island::draw::Palette {
    use crate::native_island::draw::hex;
    let mut p = crate::native_island::draw::palette(look);
    if let Some(b) = hex(&colors[0]) {
        p.body_top = b;
        p.body_bottom = hex(&colors[1]).unwrap_or(Rgba(b.0 * 0.86, b.1 * 0.86, b.2 * 0.86, 1.0));
    } else if let Some(b2) = hex(&colors[1]) {
        p.body_bottom = b2;
    }
    if let Some(g) = hex(&colors[2]) {
        p.glow = g.alpha(0.9);
    }
    if let Some(e) = hex(&colors[3]) {
        p.eye = e;
        p.ink = e;
    }
    p
}

/// An item's box in window px, scrolled.
pub fn on_screen(f: &Frame, it: &Item, scroll: f32) -> Rect {
    if it.scroll {
        Rect { y: it.r.y + f.view.y - scroll, ..it.r }
    } else {
        it.r
    }
}

/// The item under (x, y) (logical px), if any.
pub fn hit(f: &Frame, scroll: f32, x: f32, y: f32) -> Option<usize> {
    let inside = |r: Rect| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
    f.items.iter().position(|it| (!it.scroll || inside(f.view)) && inside(on_screen(f, it, scroll)))
}

/// The scroll that shows item `i` whole.
pub fn reveal(f: &Frame, i: usize, scroll: f32) -> f32 {
    let Some(it) = f.items.get(i).filter(|it| it.scroll) else { return scroll };
    let s = if it.r.y < scroll + 4.0 {
        it.r.y - 24.0
    } else if it.r.y + it.r.h > scroll + f.view.h - 4.0 {
        it.r.y + it.r.h - f.view.h + 12.0
    } else {
        scroll
    };
    s.clamp(0.0, f.max_scroll())
}

fn sc(r: Rect, k: f32) -> Rect {
    Rect { x: r.x * k, y: r.y * k, w: r.w * k, h: r.h * k }
}

fn ink(i: Ink) -> Rgba {
    match i {
        Ink::Fg1 => FG1,
        Ink::Fg2 => FG2,
        Ink::Fg3 => FG3,
        Ink::Fg4 => FG4,
        Ink::Dark => Rgba::rgb8(0x10, 0x12, 0x16, 1.0),
        Ink::Add => Rgba::rgb8(0x7e, 0xe2, 0xa0, 1.0),
        Ink::Del => Rgba::rgb8(0xff, 0x8f, 0x8f, 1.0),
    }
}

/// Paints the frame: `hover` and `focus` are item indices.
#[allow(clippy::too_many_arguments)]
pub fn paint(c: &mut Canvas, f: &Frame, look: &Look, k: f32, rtl: bool, scroll: f32, hover: Option<usize>, focus: Option<usize>, text: &mut dyn Text) {
    c.clear();
    c.clip = None;
    // The window's panel: always there (Settings is a window, not loose capsules), see-through over Windows' blur.
    let panel = Rect { x: 0.0, y: 0.0, w: f.w, h: f.h };
    let back = if look.blur { 0.62 } else { 0.94 };
    c.squircle(sc(panel, k), R_PANEL * k, R_PANEL * k, Rgba::rgb8(18, 20, 24, back));
    c.squircle_rim(sc(panel, k), R_PANEL * k, R_PANEL * k, EDGE);
    let card_fill = Rgba(1.0, 1.0, 1.0, if look.blur { 0.07 } else { 0.05 });
    let view = sc(f.view, k);
    let clip = (view.x.max(0.0) as u32, view.y.max(0.0) as u32, (view.x + view.w).ceil() as u32, (view.y + view.h).ceil() as u32);
    for (scrolled, on) in [(false, None), (true, Some(clip))] {
        c.clip = on;
        let dy = if scrolled { f.view.y - scroll } else { 0.0 };
        for (r, s) in f.cards.iter().filter(|(_, s)| *s == scrolled) {
            let r = Rect { y: r.y + if *s { dy } else { 0.0 }, ..*r };
            c.squircle(sc(r, k), 16.0 * k, 16.0 * k, card_fill);
            c.squircle_rim(sc(r, k), 16.0 * k, 16.0 * k, Rgba(1.0, 1.0, 1.0, 0.08));
        }
        for (i, it) in f.items.iter().enumerate().filter(|(_, it)| it.scroll == scrolled) {
            let r = sc(on_screen(f, it, scroll), k);
            let lit = hover == Some(i);
            match it.fill {
                Some(Fill::Gauge) => c.squircle(r, it.rad * k, it.rad * k, Rgba(1.0, 1.0, 1.0, 0.1)),
                Some(Fill::Bar) => c.squircle(r, it.rad * k, it.rad * k, look.accent),
                Some(Fill::Field) => {
                    c.squircle(r, it.rad * k, it.rad * k, Rgba(0.0, 0.0, 0.0, if lit { 0.34 } else { 0.28 }));
                    c.squircle_rim(r, it.rad * k, it.rad * k, Rgba(1.0, 1.0, 1.0, if lit { 0.2 } else { 0.12 }));
                }
                None => {
                    if lit {
                        c.squircle(r, it.rad * k, it.rad * k, Rgba(1.0, 1.0, 1.0, 0.06));
                    }
                }
                Some(Fill::Chip) => {
                    c.squircle(r, it.rad * k, it.rad * k, Rgba(1.0, 1.0, 1.0, if lit { 0.14 } else { 0.08 }));
                    c.squircle_rim(r, it.rad * k, it.rad * k, Rgba(1.0, 1.0, 1.0, 0.1));
                }
                Some(Fill::ChipOn) => {
                    c.squircle(r, it.rad * k, it.rad * k, look.accent.alpha(if lit { 0.42 } else { 0.32 }));
                    c.squircle_rim(r, it.rad * k, it.rad * k, look.accent.alpha(0.6));
                }
                Some(Fill::Primary) => {
                    c.squircle(r, it.rad * k, it.rad * k, if lit { look.accent.mix(Rgba(1.0, 1.0, 1.0, 1.0), 0.15) } else { look.accent });
                }
                Some(Fill::Qr) => {
                    // Black modules on white, a 4-module quiet zone, whole pixels per module (sharp
                    // for the camera); never mirrored, even in Arabic (only its place is).
                    c.squircle(r, it.rad * k, it.rad * k, Rgba(1.0, 1.0, 1.0, 1.0));
                    if let Some((_, side, dark)) = f.qr.iter().find(|q| q.0 == i) {
                        let m = (r.w / (*side as f32 + 8.0)).floor().max(1.0);
                        let ox = (r.x + (r.w - m * *side as f32) / 2.0).round();
                        let oy = (r.y + (r.h - m * *side as f32) / 2.0).round();
                        for (n, d) in dark.iter().enumerate() {
                            if *d {
                                let (col, row) = ((n % side) as f32, (n / side) as f32);
                                c.rounded_rect(Rect { x: ox + col * m, y: oy + row * m, w: m, h: m }, 0.0, 0.0, Rgba(0.0, 0.0, 0.0, 1.0));
                            }
                        }
                    }
                }
                Some(Fill::Face) => {
                    // A still Groovy (no animation: nothing to stop with reduced motion), drawn as
                    // the pill draws him, in the look and the colours chosen (appearance.ts's styleWith).
                    c.squircle(r, it.rad * k, it.rad * k, Rgba(0.0, 0.0, 0.0, 0.35));
                    if let Some((_, look, colors)) = f.faces.iter().find(|q| q.0 == i) {
                        let pal = face_palette(look, colors);
                        let d = r.h * 0.42;
                        crate::native_island::draw::groovy(c, (r.x + r.w / 2.0, r.y + r.h / 2.0), d, &pal, &crate::native_island::draw::Pose::default(), r);
                    }
                }
                Some(Fill::Track(on)) => {
                    let track = if on { look.accent } else { Rgba(1.0, 1.0, 1.0, if lit { 0.24 } else { 0.16 }) };
                    c.squircle(r, r.h / 2.0, r.h / 2.0, track);
                    let d = r.h - 4.0 * k;
                    let left = if on != rtl { r.x + r.w - 2.0 * k - d } else { r.x + 2.0 * k };
                    c.ellipse(left + d / 2.0, r.y + r.h / 2.0, d / 2.0, d / 2.0, Rgba(1.0, 1.0, 1.0, 1.0));
                }
            }
            if focus == Some(i) {
                let g = 2.0 * k;
                let ring = Rect { x: r.x - g, y: r.y - g, w: r.w + 2.0 * g, h: r.h + 2.0 * g };
                c.squircle_rim(ring, it.rad * k + g, it.rad * k + g, look.accent);
                c.squircle_rim(Rect { x: ring.x + 1.0, y: ring.y + 1.0, w: ring.w - 2.0, h: ring.h - 2.0 }, it.rad * k + g - 1.0, it.rad * k + g - 1.0, look.accent);
            }
        }
        for wd in f.words.iter().filter(|w| w.scroll == scrolled) {
            let r = Rect { y: wd.r.y + if wd.scroll { dy } else { 0.0 }, ..wd.r };
            let r = sc(r, k);
            let m = text.run(&wd.s, wd.font, if wd.centre { 0 } else { r.w.max(1.0) as u32 }, rtl);
            let x = if wd.centre { r.x + (r.w - m.w as f32) / 2.0 } else if rtl { r.x + r.w - m.w as f32 } else { r.x };
            let y = if wd.centre { r.y + (r.h - m.h as f32) / 2.0 } else { r.y };
            c.mask(&m, x.round() as i32, y.round() as i32, ink(wd.ink));
        }
    }
    c.clip = None;
    // A thin bar shows where the page is scrolled to.
    if f.max_scroll() > 0.0 {
        let frac = f.view.h / f.content_h;
        let bar_h = (f.view.h * frac).max(24.0);
        let y = f.view.y + (f.view.h - bar_h) * (scroll / f.max_scroll());
        let x = if rtl { f.view.x - 6.0 } else { f.view.x + f.view.w + 2.0 };
        c.squircle(sc(Rect { x, y, w: 3.0, h: bar_h }, k), 1.5 * k, 1.5 * k, Rgba(1.0, 1.0, 1.0, 0.22));
    }
}

// ── The screen reader's tree ──────────────────────────────────────────────────

pub const ROOT: NodeId = NodeId(1);
const NAV: NodeId = NodeId(2);
const PAGE: NodeId = NodeId(3);

pub fn item_id(i: usize) -> NodeId {
    NodeId(100 + i as u64)
}

/// The item a node stands for.
pub fn target(id: NodeId) -> Option<usize> {
    (id.0 >= 100 && id.0 < 100_000).then(|| id.0 as usize - 100)
}

fn bounds(r: Rect, k: f32) -> AkRect {
    AkRect { x0: (r.x * k) as f64, y0: (r.y * k) as f64, x1: ((r.x + r.w) * k) as f64, y1: ((r.y + r.h) * k) as f64 }
}

/// Every control named, its state given (a switch on or off, the chosen option), the focus where the keyboard is.
pub fn tree(page: &Page, f: &Frame, k: f32, scroll: f32, focus: Option<usize>) -> TreeUpdate {
    let mut nodes = Vec::new();
    let mut nav_kids = Vec::new();
    let mut page_kids = Vec::new();
    let mut group: Option<(usize, usize, NodeId, Vec<NodeId>)> = None;
    let mut groups: Vec<(NodeId, Node)> = Vec::new();
    let flush = |group: &mut Option<(usize, usize, NodeId, Vec<NodeId>)>, groups: &mut Vec<(NodeId, Node)>, page_kids: &mut Vec<NodeId>| {
        if let Some((ci, ri, id, kids)) = group.take() {
            let mut g = Node::new(Role::RadioGroup);
            g.set_label(page.cards[ci].rows[ri].name.clone());
            g.set_children(kids);
            groups.push((id, g));
            page_kids.push(id);
        }
    };
    for (i, it) in f.items.iter().enumerate() {
        // A meter's filled part is its track's: one node.
        if it.fill == Some(Fill::Bar) {
            continue;
        }
        let id = item_id(i);
        let mut n = match it.target {
            Target::Close => Node::new(Role::Button),
            Target::Nav(_) => {
                let mut n = Node::new(Role::Tab);
                n.set_selected(it.fill == Some(Fill::ChipOn));
                n
            }
            Target::Ctl(ci, ri, opt) => match &page.cards[ci].rows[ri].ctl {
                Ctl::Toggle { on, .. } => {
                    let mut n = Node::new(Role::Switch);
                    n.set_toggled(if *on { Toggled::True } else { Toggled::False });
                    if let Some(d) = &page.cards[ci].rows[ri].detail {
                        n.set_description(d.clone());
                    }
                    n
                }
                Ctl::Choice { at, .. } => {
                    let mut n = Node::new(Role::RadioButton);
                    n.set_toggled(if opt == Some(*at) { Toggled::True } else { Toggled::False });
                    n
                }
                Ctl::Meter { value, label } => {
                    let mut n = Node::new(Role::Meter);
                    n.set_numeric_value((*value as f64 * 100.0).round());
                    n.set_min_numeric_value(0.0);
                    n.set_max_numeric_value(100.0);
                    n.set_value(label.clone());
                    n
                }
                Ctl::Face { .. } => {
                    // His preview: a picture named Preview, what he wears its description.
                    let mut n = Node::new(Role::Image);
                    if let Some(d) = &page.cards[ci].rows[ri].detail {
                        n.set_description(d.clone());
                    }
                    n
                }
                Ctl::Qr { .. } => {
                    // A picture named by what to do with it; where it connects is its description.
                    let mut n = Node::new(Role::Image);
                    if let Some(d) = &page.cards[ci].rows[ri].detail {
                        n.set_description(d.clone());
                    }
                    n
                }
                Ctl::Editor { .. } => {
                    // The RichEdit itself is the text (its own UI Automation); this names its box.
                    let mut n = Node::new(Role::MultilineTextInput);
                    n.set_description(page.cards[ci].rows[ri].name.clone());
                    n
                }
                Ctl::Field { value, secret, .. } => {
                    let mut n = Node::new(if *secret { Role::PasswordInput } else { Role::TextInput });
                    if !*secret {
                        n.set_value(value.clone());
                    }
                    if let Some(d) = &page.cards[ci].rows[ri].detail {
                        n.set_description(d.clone());
                    }
                    n
                }
                _ => Node::new(Role::Button),
            },
        };
        n.set_label(it.label.clone());
        n.set_bounds(bounds(on_screen(f, it, scroll), k));
        n.add_action(Action::Click);
        n.add_action(Action::Focus);
        nodes.push((id, n));
        match it.target {
            Target::Nav(_) => nav_kids.push(id),
            Target::Ctl(ci, ri, Some(_)) => {
                if group.as_ref().is_some_and(|g| (g.0, g.1) != (ci, ri)) {
                    flush(&mut group, &mut groups, &mut page_kids);
                }
                let gid = NodeId(100_000 + (ci * 100 + ri) as u64);
                group.get_or_insert((ci, ri, gid, Vec::new())).3.push(id);
            }
            _ => {
                flush(&mut group, &mut groups, &mut page_kids);
                page_kids.push(id);
            }
        }
    }
    flush(&mut group, &mut groups, &mut page_kids);
    nodes.extend(groups);
    let mut root_kids = Vec::new();
    if !nav_kids.is_empty() {
        let mut nav = Node::new(Role::TabList);
        nav.set_label(t("Settings"));
        nav.set_children(nav_kids);
        nodes.push((NAV, nav));
        root_kids.push(NAV);
    }
    let mut pg = Node::new(Role::Group);
    pg.set_label(page.title.clone());
    pg.set_children(page_kids);
    nodes.push((PAGE, pg));
    root_kids.push(PAGE);
    let mut root = Node::new(Role::Window);
    root.set_label(format!("Groovy · {}", page.title));
    root.set_bounds(bounds(Rect { x: 0.0, y: 0.0, w: f.w, h: f.h }, k));
    root.set_children(root_kids);
    nodes.push((ROOT, root));
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus: focus.map(item_id).unwrap_or(ROOT) }
}

/// The page index of a sidebar item.
pub fn nav_id(n: usize) -> Option<&'static str> {
    nav_pages().nth(n).map(|p| p.id)
}

#[cfg(test)]
mod tests {
    use super::super::model::{self, Facts};
    use super::*;
    use crate::native_island::draw::palette;
    use crate::native_island::home::paint::{accent, Backdrop, BoxText};
    use crate::settings::Settings;

    fn look() -> Look {
        Look { blur: false, backdrop: Backdrop::Soft, accent: accent("night"), palette: palette("night") }
    }

    fn page(id: &str) -> Page {
        page_with(id, |_| {})
    }

    fn page_with(id: &str, change: impl FnOnce(&mut serde_json::Value)) -> Page {
        let mut s = serde_json::to_value(Settings::default()).unwrap();
        s["_flow"] = serde_json::to_value(crate::flow::store::Prefs::default()).unwrap();
        change(&mut s);
        let f = Facts {
            version: "0.9".into(),
            ai_line: "Claude ✓ connected".into(),
            voice_line: "Groovy speaks with Kokoro, offline.".into(),
            wake_on: true,
            flow: serde_json::json!({ "mics": [{ "name": "Microphone (USB Audio)", "default": true }], "models": { "parakeet": { "state": "ready" } } }),
            tts: serde_json::json!({ "speaking": "kokoro", "kokoro": { "state": "ready" }, "light": { "state": "missing" }, "fishKey": false }),
            ok: serde_json::json!({ "on": true, "listening": true, "speech": true, "mic": "Microphone (USB Audio)", "micError": null, "ai": "Claude" }),
            keys: serde_json::json!({ "anthropic": true }),
            accounts: serde_json::json!([{ "id": "claude-code", "installed": true, "signedIn": true, "account": "me@example.com" }, { "id": "codex", "installed": true }, { "id": "gemini-cli" }]),
            sign_out: None,
            install: serde_json::json!({ "gemini-cli": { "steps": ["Node.js LTS (winget install OpenJS.NodeJS.LTS)", "npm install -g @google/gemini-cli"] } }),
            tools: serde_json::json!([{ "id": "open_url", "label": "Open web pages", "description": "", "permission": "allow", "default": "allow" }, { "id": "close_app", "label": "Close apps", "description": "", "permission": "ask", "default": "allow", "alwaysAsks": true }]),
            log: serde_json::json!([{ "tool": "open_url", "args": "https://example.com", "outcome": "done", "at": 1 }]),
            clear_log: false,
            memory: serde_json::json!({ "memories": [{ "kind": "fact", "content": "Likes Kokoro" }], "conversations": [{ "title": "Plans for Friday" }] }),
            skills: serde_json::json!({ "projects": ["C:\\code\\groovy"], "project": "C:\\code\\groovy", "list": [{ "name": "pdf", "description": "Read and fill PDFs", "source": "anthropics/skills" }] }),
            extra: serde_json::json!({
                "tasks": [{ "id": 1, "text": "Call the dentist", "dueAt": 1_000_600, "done": false }, { "id": 2, "text": "Buy milk", "dueAt": null, "done": true }],
                "now": 1_000_000, "offset": 0, "due": 1, "delete": 2,
                "status": { "cpuName": "AMD Ryzen 7", "cpus": 16, "cpuUsage": 12.5, "memoryTotal": 16_000_000_000u64, "memoryAvailable": 9_000_000_000u64, "groovyMemory": 19_000_000, "groovyPeak": 60_000_000, "groovyCeiling": 400.0 },
                "history": [{ "id": "a", "text": "Send the report to Sam by Friday", "app": "Slack" }],
                "browsers": { "installed": [{ "id": "chrome", "name": "Google Chrome" }, { "id": "edge", "name": "Microsoft Edge" }], "default": "edge", "engines": [{ "id": "duckduckgo", "name": "DuckDuckGo" }, { "id": "google", "name": "Google" }] },
                "agents": [{ "id": "codex", "name": "Codex", "installed": true, "path": "C:\\Users\\me\\.codex\\config.toml", "hookReady": true, "approvals": true }, { "id": "gemini", "name": "Gemini CLI", "installed": false, "path": "C:\\Users\\me\\.gemini\\settings.json", "hookReady": true, "approvals": false }],
                "plan": { "agent": "gemini", "install": true, "diff": "+ \"hooks\": {}", "backup": "", "fingerprint": "x" }
            }),
        };
        model::page(id, &s, &f)
            .or_else(|| Some(model::web_page(id)))
            .unwrap()
    }

    #[test]
    fn everything_fits_the_window_and_nothing_overlaps() {
        let studio: &[&str] = if cfg!(feature = "studio") { &["creator", "skillslib"] } else { &[] };
        for id in model::NATIVE.iter().chain(&["dictation"]).chain(studio) {
            let mode = if *id == "quick" { Mode::Quick } else { Mode::Full };
            for rtl in [false, true] {
                let p = page(id);
                let f = layout(mode, &p, "island", &mut BoxText { scale: 1.0 }, 1.0, rtl);
                for it in &f.items {
                    let r = it.r;
                    assert!(r.x >= 0.0 && r.x + r.w <= f.w + 0.5, "{id}: {:?} out of the window", it.label);
                    if it.scroll {
                        assert!(r.x >= f.view.x - 0.5 && r.x + r.w <= f.view.x + f.view.w + 0.5, "{id}: {:?} out of the page", it.label);
                    }
                }
                for (a, x) in f.items.iter().enumerate() {
                    for y in f.items.iter().skip(a + 1) {
                        // A meter's filled part lies on its track.
                        if y.fill == Some(Fill::Bar) && x.fill == Some(Fill::Gauge) {
                            continue;
                        }
                        let o = x.scroll == y.scroll && x.r.x < y.r.x + y.r.w && y.r.x < x.r.x + x.r.w && x.r.y < y.r.y + y.r.h && y.r.y < x.r.y + x.r.h;
                        assert!(!o, "{id}: {:?} and {:?} overlap", x.label, y.label);
                    }
                }
            }
        }
    }

    #[test]
    fn the_qr_code_is_square_whole_and_never_a_tab_stop() {
        let mut p = page("about");
        p.cards.push(model::Card { title: None, rows: vec![model::Row { name: "Scan".into(), detail: Some("The phone connects to x".into()), ctl: Ctl::Qr { side: 25, dark: vec![true; 625] } }] });
        for rtl in [false, true] {
            let f = layout(Mode::Full, &p, "general", &mut BoxText { scale: 1.0 }, 1.0, rtl);
            let (j, side, _) = &f.qr[0];
            let it = &f.items[*j];
            assert_eq!((it.r.w, it.r.h, *side), (QR_SIDE, QR_SIDE, 25));
            assert!(it.r.x >= f.view.x && it.r.x + it.r.w <= f.view.x + f.view.w, "inside the page");
            assert!(!f.stops.contains(j), "shown, never pressed");
            // Whole pixels per module, the quiet zone left around it.
            assert!((QR_SIDE / (25.0 + 8.0)).floor() >= 6.0);
        }
    }

    #[test]
    fn a_diff_line_keeps_its_indent() {
        let mut p = page("about");
        let line = |name: &str, kind| model::Row { name: name.into(), detail: None, ctl: Ctl::Diff { kind } };
        p.cards.push(model::Card { title: None, rows: vec![line("+     let x = 1;", 1), line("-\tif a  {", -1)] });
        let f = layout(Mode::Full, &p, "general", &mut BoxText { scale: 1.0 }, 1.0, false);
        let shown: Vec<&str> = f.words.iter().map(|w| w.s.as_str()).collect();
        assert!(shown.contains(&"+     let x = 1;"), "{shown:?}");
        assert!(shown.contains(&"-    if a  {"), "a tab as four spaces, inner spaces kept: {shown:?}");
    }

    #[test]
    fn arabic_mirrors_the_window() {
        let p = page("island");
        let ltr = layout(Mode::Full, &p, "island", &mut BoxText { scale: 1.0 }, 1.0, false);
        let rtl = layout(Mode::Full, &p, "island", &mut BoxText { scale: 1.0 }, 1.0, true);
        // The sidebar goes to the right, the close button to the left.
        let nav = |f: &Frame| f.items.iter().find(|i| matches!(i.target, Target::Nav(0))).unwrap().r;
        assert!(nav(&ltr).x < W / 2.0 && nav(&rtl).x > W / 2.0);
        assert!(ltr.items[0].r.x > W / 2.0 && rtl.items[0].r.x < W / 2.0);
        for (a, b) in ltr.items.iter().zip(&rtl.items) {
            assert!((a.r.x - (W - b.r.x - b.r.w)).abs() < 0.01);
        }
    }

    #[test]
    fn tab_stops_once_per_control_and_hits_find_them() {
        let p = page("island");
        let f = layout(Mode::Full, &p, "island", &mut BoxText { scale: 1.0 }, 1.0, false);
        assert_eq!(f.items[f.stops[0]].target, Target::Close);
        let nav = f.stops.iter().filter(|i| matches!(f.items[**i].target, Target::Nav(_))).count();
        assert_eq!(nav, nav_pages().count());
        let controls: usize = p.cards.iter().flat_map(|c| &c.rows).filter(|r| !matches!(r.ctl, Ctl::None | Ctl::Diff { .. })).count();
        assert_eq!(f.stops.len(), 1 + nav + controls);
        for &i in &f.stops {
            let r = on_screen(&f, &f.items[i], 0.0);
            if !f.items[i].scroll || r.y + r.h < f.view.y + f.view.h {
                assert_eq!(hit(&f, 0.0, r.x + r.w / 2.0, r.y + r.h / 2.0), Some(i));
            }
        }
        // Scrolled away under the header: not hit.
        let last = *f.stops.last().unwrap();
        let s = reveal(&f, last, 0.0);
        assert!(s > 0.0 && s <= f.max_scroll());
        let r = on_screen(&f, &f.items[last], s);
        assert!(r.y >= f.view.y && r.y + r.h <= f.view.y + f.view.h);
    }

    /// The native tour's key check clicks the centre UI Automation gives the masked field
    /// (Dictation's Deepgram key, shown with "Cloud speech first" on): that point is the field.
    #[test]
    fn the_masked_fields_screen_reader_bounds_are_where_a_click_hits_it() {
        let p = page_with("dictation", |s| s["_flow"]["cloudSpeech"] = serde_json::json!(true));
        for k in [1.0f32, 1.5] {
            let f = layout(Mode::Full, &p, "dictation", &mut BoxText { scale: k }, k, false);
            let tree = tree(&p, &f, k, 0.0, None);
            let (id, n) = tree.nodes.iter().find(|(_, n)| n.role() == Role::PasswordInput).expect("the Deepgram field is in the tree");
            let b = n.bounds().unwrap();
            let (x, y) = (((b.x0 + b.x1) / 2.0) as f32 / k, ((b.y0 + b.y1) / 2.0) as f32 / k);
            assert_eq!(hit(&f, 0.0, x, y), target(*id), "scale {k}");
            assert!(y < f.view.y + f.view.h, "the field is on screen without scrolling (scale {k})");
        }
    }

    #[test]
    fn the_quick_settings_fit_a_sheet() {
        let p = page("quick");
        let f = layout(Mode::Quick, &p, "", &mut BoxText { scale: 1.0 }, 1.0, false);
        assert_eq!(f.w, QW);
        assert!(f.h <= QUICK_MAX_H && f.h > 150.0);
        assert!(f.items.iter().all(|i| !matches!(i.target, Target::Nav(_))));
    }

    #[test]
    fn every_control_has_its_name_and_state_for_a_screen_reader() {
        let p = page("island");
        let f = layout(Mode::Full, &p, "island", &mut BoxText { scale: 1.0 }, 1.0, false);
        let tree = tree(&p, &f, 1.0, 0.0, Some(f.stops[3]));
        assert_eq!(tree.focus, item_id(f.stops[3]));
        let find = |label: &str, role: Role| tree.nodes.iter().find(|(_, n)| n.role() == role && n.label() == Some(label)).map(|(_, n)| n.clone());
        assert_eq!(find("Native island (preview)", Role::Switch).unwrap().toggled(), Some(Toggled::False));
        assert_eq!(find("None", Role::RadioButton).unwrap().toggled(), Some(Toggled::True));
        assert!(find("Backdrop", Role::RadioGroup).is_some());
        assert!(find("Layout & tiles", Role::Tab).unwrap().is_selected() == Some(true));
        assert!(find("Close", Role::Button).is_some());
        for (_, n) in &tree.nodes {
            assert!(n.label().is_some_and(|l| !l.is_empty()), "{:?} has no name", n.role());
        }
    }

    #[test]
    fn paints_the_capsules_and_leaves_the_corners_clear() {
        let p = page("island");
        let f = layout(Mode::Full, &p, "island", &mut BoxText { scale: 1.0 }, 1.0, false);
        let mut c = Canvas::new(W as u32, H as u32);
        paint(&mut c, &f, &look(), 1.0, false, 0.0, Some(3), Some(f.stops[2]), &mut BoxText { scale: 1.0 });
        assert_eq!(c.alpha(0, 0), 0, "the corner is see-through");
        assert_eq!(c.alpha(W as u32 - 1, H as u32 - 1), 0);
        assert!(c.alpha(W as u32 / 2, H as u32 / 2) > 200);
    }

    /// A local render for the eye (box text over a bright stand-in desktop):
    /// GROOVY_RENDER=/path.png cargo test settings_local_render -- --ignored
    #[test]
    #[ignore]
    fn settings_local_render() {
        let Some(out) = std::env::var_os("GROOVY_RENDER") else { return };
        let page_id = std::env::var("GROOVY_RENDER_PAGE").unwrap_or_else(|_| "island".into());
        let rtl = std::env::var("GROOVY_RENDER_RTL").is_ok();
        let k = 1.0;
        let mode = if page_id == "quick" { Mode::Quick } else { Mode::Full };
        let p = page(&page_id);
        let mut text = BoxText { scale: k };
        let f = layout(mode, &p, super::super::model::sidebar_of(&page_id), &mut text, k, rtl);
        let (w, h) = ((f.w * k) as u32, (f.h * k) as u32);
        let mut c = Canvas::new(w, h);
        paint(&mut c, &f, &look(), k, rtl, 0.0, f.stops.get(5).copied(), f.stops.get(3).copied(), &mut text);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for (i, px) in c.px.chunks(4).enumerate() {
            let a = px[3] as f32 / 255.0;
            let bg = [255.0, 0.0, 255.0];
            rgba[i * 4..i * 4 + 4].copy_from_slice(&[(px[2] as f32 + bg[0] * (1.0 - a)) as u8, (px[1] as f32 + bg[1] * (1.0 - a)) as u8, (px[0] as f32 + bg[2] * (1.0 - a)) as u8, 255]);
        }
        std::fs::write(out, crate::tile_icons::encode_png(w, h, &rgba).unwrap()).unwrap();
    }
}
