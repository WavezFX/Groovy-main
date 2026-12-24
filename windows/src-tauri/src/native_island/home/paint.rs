// Draws the native home onto the canvas (premultiplied BGRA, device px):
// every capsule with its own glass and 1 px edge (views/capsules.css), the
// backdrop behind them (None / Soft / Solid), "Up next" with Groovy's face,
// the tiles, the page dots and the tooltip. Text comes through `Text` (GDI on
// Windows, win.rs; a stand-in for tests and local renders), so the drawing has
// no platform code and is rendered and tested on Linux too.

use std::rc::Rc;

use super::face::{Face, Icon};
use super::layout::{self, Hit};
use super::model::{UpNext, UpNextKind};
use crate::native_island::draw::{self, Canvas, Mask, Palette, Pose, Rect, Rgba};

/// The fonts the home uses (tokens.css), in logical px.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Font {
    /// A tile's title: 12 px, 600.
    Title,
    /// A tile's line: --t-meta, 10.5 px.
    Sub,
    /// "UP NEXT": --t-micro, 10 px, 600, caps.
    Label,
    /// Up next's title: --t-title, 14 px, 600.
    Big,
    /// Up next's detail: --t-small, 11.5 px, 400.
    Detail,
    /// A button: --t-small, 11.5 px, 600.
    Button,
    /// An icon (Segoe MDL2 Assets), 14 px.
    Icon,
    /// A big icon (the nav, the add cell), 16 px.
    IconBig,
    /// What an approval authorises (a command, a path): --font-mono, 11.5 px.
    Mono,
}

impl Font {
    pub fn px(self) -> f32 {
        match self {
            Font::Title => 12.0,
            Font::Sub => 10.5,
            Font::Label => 10.0,
            Font::Big => 14.0,
            Font::Detail => 11.5,
            Font::Button => 11.5,
            Font::Icon => 14.0,
            Font::IconBig => 16.0,
            Font::Mono => 11.5,
        }
    }

    pub fn weight(self) -> u16 {
        match self {
            Font::Title | Font::Label | Font::Big | Font::Button => 600,
            Font::Sub | Font::Detail | Font::Mono => 400,
            Font::Icon | Font::IconBig => 400,
        }
    }

    pub fn icon(self) -> bool {
        matches!(self, Font::Icon | Font::IconBig)
    }

    /// The line's height in logical px.
    pub fn line(self) -> f32 {
        (self.px() * 1.36).ceil()
    }
}

/// Text as coverage masks, white on nothing, in device px.
pub trait Text {
    /// `s` in `font`, cut with an ellipsis to `max_w` device px (0: no limit),
    /// right to left when `rtl`. Cached by the implementation.
    fn run(&mut self, s: &str, font: Font, max_w: u32, rtl: bool) -> Rc<Mask>;
    /// Whether `s` fits in `max_w` device px without being cut.
    fn fits(&mut self, s: &str, font: Font, max_w: u32) -> bool {
        self.run(s, font, 0, false).w <= max_w
    }
}

/// What sits behind the capsules (Settings → Island → Backdrop).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backdrop {
    None,
    Soft,
    Solid,
}

impl Backdrop {
    pub fn parse(s: &str) -> Backdrop {
        match s {
            "soft" => Backdrop::Soft,
            "solid" => Backdrop::Solid,
            _ => Backdrop::None,
        }
    }
}

/// The colours of the capsules: the glass style's tint, or solid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Windows' blur is behind the window (glass on): the capsules are see-through.
    pub blur: bool,
    pub backdrop: Backdrop,
    /// --accent for the look he wears.
    pub accent: Rgba,
    pub palette: Palette,
}

const FG1: Rgba = Rgba::rgb8(0xf5, 0xf6, 0xf8, 1.0);
const FG2: Rgba = Rgba::rgb8(0xd5, 0xd8, 0xdd, 1.0);
const FG3: Rgba = Rgba::rgb8(0xb8, 0xbd, 0xc5, 1.0);
const FG4: Rgba = Rgba::rgb8(0x8e, 0x93, 0x9c, 1.0);
const WARN: Rgba = Rgba::rgb8(0xf5, 0xa5, 0x24, 1.0);
const WHITE: Rgba = Rgba(1.0, 1.0, 1.0, 1.0);
const SURFACE_2: Rgba = Rgba(1.0, 1.0, 1.0, 0.08);
const SURFACE_3: Rgba = Rgba(1.0, 1.0, 1.0, 0.14);
const EDGE: Rgba = Rgba(1.0, 1.0, 1.0, 0.14);
const MUSIC_TINT: Rgba = Rgba::rgb8(52, 211, 153, 0.16);
const RECORD: Rgba = Rgba::rgb8(0xff, 0xc2, 0xc7, 1.0);

/// --accent per look (tokens.css: the default, Ember, Frost).
pub fn accent(look: &str) -> Rgba {
    match look {
        "ember" => Rgba::rgb8(0xf2, 0x9b, 0x38, 1.0),
        "frost" => Rgba::rgb8(0x38, 0xbd, 0xf8, 1.0),
        _ => Rgba::rgb8(0x81, 0x8c, 0xf8, 1.0),
    }
}

pub fn rgb(c: u32) -> Rgba {
    Rgba::rgb8((c >> 16) as u8, (c >> 8) as u8, c as u8, 1.0)
}

impl Look {
    /// --cap-bg: the glass tint over Windows' blur, solid without it, a light step on the Solid panel.
    pub(crate) fn cap(&self) -> Rgba {
        match (self.backdrop, self.blur) {
            (Backdrop::Solid, _) => SURFACE_2,
            (_, true) => Rgba::rgb8(20, 22, 28, 0.62),
            (_, false) => Rgba::rgb8(0x14, 0x15, 0x18, 1.0),
        }
    }

    pub(crate) fn edge(&self) -> Rgba {
        match (self.backdrop, self.blur) {
            (Backdrop::Solid, _) => Rgba(1.0, 1.0, 1.0, 0.05),
            (_, true) => EDGE,
            (_, false) => Rgba(1.0, 1.0, 1.0, 0.07),
        }
    }
}

/// One frame of the home.
pub struct Scene<'a> {
    pub scale: f32,
    pub rtl: bool,
    pub look: Look,
    pub face: Pose,
    pub next: &'a UpNext,
    /// Dictate, Call, Record (translated).
    pub actions: &'a [String],
    /// This page's cells, the "+ Add a tile" cell included when it is on it (`add`).
    pub cells: &'a [Face],
    pub add: Option<usize>,
    pub page: usize,
    pub pages: usize,
    pub hover: Hit,
    /// The cell whose tooltip shows (its text was cut).
    pub tooltip: Option<usize>,
    /// Groovy's sounds are off: the nav's speaker is crossed out.
    pub muted: bool,
    /// A tile grown into its card: the card and the page cell it grew from.
    pub grown: Option<(&'a super::card::Card, usize)>,
}

/// Where this page's cells are drawn: their own spots, or beside a grown card.
pub fn spots(cells: usize, grown: Option<(super::model::Grown, usize)>, rtl: bool) -> Vec<(usize, Rect)> {
    match grown {
        None => (0..cells.min(super::model::CELLS)).map(|i| (i, layout::cell(i, rtl))).collect(),
        Some((kind, from)) => {
            let others: Vec<usize> = (0..cells).filter(|&i| i != from).collect();
            super::card::beside(kind, &others, rtl)
        }
    }
}

/// Nav icons (Segoe MDL2 Assets): home, chat, add, settings, sound.
pub const NAV_GLYPHS: [char; 5] = ['\u{E80F}', '\u{E8BD}', '\u{E710}', '\u{E713}', '\u{E767}'];
const MUTED: char = '\u{E74F}';
const PLAY: char = '\u{E768}';
const PAUSE: char = '\u{E769}';

fn sc(r: Rect, k: f32) -> Rect {
    Rect { x: r.x * k, y: r.y * k, w: r.w * k, h: r.h * k }
}

/// A capsule: its glass and its 1 px edge.
fn capsule(c: &mut Canvas, r: Rect, rad: f32, fill: Rgba, edge: Rgba) {
    c.squircle(r, rad, rad, fill);
    c.squircle_rim(r, rad, rad, edge);
}

/// Text placed at its line's top left (or right when `rtl`), within `w`.
fn put(c: &mut Canvas, m: &Mask, x: f32, y: f32, w: f32, rtl: bool, color: Rgba) {
    let left = if rtl { x + w - m.w as f32 } else { x };
    c.mask(m, left.round() as i32, y.round() as i32, color);
}

/// A glyph centred in `r`.
fn centred(c: &mut Canvas, m: &Mask, r: Rect, color: Rgba) {
    c.mask(m, (r.x + (r.w - m.w as f32) / 2.0).round() as i32, (r.y + (r.h - m.h as f32) / 2.0).round() as i32, color);
}

/// The widths of Up next's buttons in logical px (their labels plus padding: --s-4 each side).
pub fn action_widths(text: &mut dyn Text, actions: &[String], scale: f32) -> Vec<f32> {
    actions.iter().map(|a| text.run(a, Font::Button, 0, false).w as f32 / scale + 24.0).collect()
}

/// Draws the home. Returns Up next's buttons and a grown card's buttons as laid out (logical px), for the hit test.
pub fn paint(c: &mut Canvas, s: &Scene, text: &mut dyn Text) -> (Vec<Rect>, Vec<Rect>) {
    c.clear();
    let k = s.scale;
    let look = s.look;
    let cap = look.cap();
    let edge = look.edge();

    // The backdrop behind the capsules.
    let all = sc(Rect { x: 0.0, y: 0.0, w: layout::W, h: layout::H }, k);
    let rp = layout::R_PANEL * k;
    match look.backdrop {
        Backdrop::None => {}
        Backdrop::Soft => capsule(c, all, rp, Rgba::rgb8(20, 22, 28, if look.blur { 0.28 } else { 0.9 }), Rgba(1.0, 1.0, 1.0, 0.1)),
        Backdrop::Solid => capsule(c, all, rp, Rgba::rgb8(0x0b, 0x0c, 0x0e, 1.0), Rgba(1.0, 1.0, 1.0, 0.08)),
    }
    let rc = layout::R_CAP * k;
    let ri = layout::R_IN * k;

    // The nav: home (this view), chat, add, settings, sound.
    capsule(c, sc(layout::nav(), k), rc, cap, edge);
    for (i, g) in NAV_GLYPHS.iter().enumerate() {
        let r = sc(layout::nav_item(i), k);
        if i == 0 || s.hover == Hit::Nav(i) {
            c.squircle(r, ri, ri, if i == 0 { SURFACE_3 } else { SURFACE_2 });
        }
        let g = if i == 4 && s.muted { MUTED } else { *g };
        let m = text.run(&g.to_string(), Font::Icon, 0, false);
        centred(c, &m, r, if i == 0 { FG1 } else { FG2 });
    }

    // Up next: Groovy, the label, the title, the detail, Dictate / Call / Record.
    let n = layout::up_next();
    capsule(c, sc(n, k), rc, cap, edge);
    let face_cx = if s.rtl { n.x + n.w - 16.0 - layout::FACE / 2.0 } else { n.x + 16.0 + layout::FACE / 2.0 };
    let face_at = (face_cx * k, (n.y + 70.0) * k);
    let inside = sc(Rect { x: n.x + 1.0, y: n.y + 1.0, w: n.w - 2.0, h: n.h - 2.0 }, k);
    draw::groovy(c, face_at, layout::FACE * 0.72 * k, &look.palette, &s.face, inside);
    let tx = n.x + 16.0 + layout::FACE + 12.0;
    let tw = n.w - (16.0 + layout::FACE + 12.0) - 12.0;
    let tx = if s.rtl { n.x + 12.0 } else { tx };
    let max = (tw * k) as u32;
    let label_c = if matches!(s.next.kind, UpNextKind::Agent | UpNextKind::Reminder) { WARN } else { look.accent };
    let lines = [
        (s.next.label.to_uppercase(), Font::Label, label_c, 34.0),
        (s.next.title.clone(), Font::Big, FG1, 50.0),
        (s.next.detail.clone(), Font::Detail, FG2, 74.0),
    ];
    for (str_, font, color, y) in lines {
        let m = text.run(&str_, font, max, s.rtl);
        put(c, &m, tx * k, (n.y + y - font.line() / 2.0) * k, tw * k, s.rtl, color);
    }
    let widths = action_widths(text, s.actions, k);
    let buttons = layout::actions(&widths, s.rtl);
    for (i, (r, label)) in buttons.iter().zip(s.actions).enumerate() {
        let rr = sc(*r, k);
        c.squircle(rr, ri, ri, if s.hover == Hit::Action(i) { SURFACE_3 } else { SURFACE_2 });
        let m = text.run(label, Font::Button, 0, s.rtl);
        centred(c, &m, rr, if i == 2 { RECORD } else { FG1 });
    }

    // A grown tile's card.
    let mut card_buttons = Vec::new();
    if let Some((card, _)) = s.grown {
        let p = super::card::panel(card.kind, s.rtl);
        capsule(c, sc(p, k), rc, cap, edge);
        card_buttons = super::card::paint(c, card, p, k, s.rtl, s.hover, text);
    }
    // The tiles.
    for (i, r) in spots(s.cells.len(), s.grown.map(|(card, from)| (card.kind, from)), s.rtl) {
        let Some(f) = s.cells.get(i) else { continue };
        let rr = sc(r, k);
        if s.add == Some(i) {
            c.squircle_rim(rr, rc, rc, EDGE);
            if s.hover == Hit::Cell(i) {
                c.squircle(rr, rc, rc, SURFACE_2);
            }
            let m = text.run(&f.icon.glyph().to_string(), Font::IconBig, 0, false);
            centred(c, &m, rr, FG3);
            continue;
        }
        c.squircle(rr, rc, rc, cap);
        if f.playing.is_some() {
            c.squircle(rr, rc, rc, MUSIC_TINT);
        }
        if s.hover == Hit::Cell(i) || s.hover == Hit::Play(i) {
            c.squircle(rr, rc, rc, SURFACE_2);
        }
        c.squircle_rim(rr, rc, rc, edge);
        // The mark: the icon on its colour.
        let mx = if s.rtl { r.x + r.w - layout::PAD - layout::MARK } else { r.x + layout::PAD };
        let mark = sc(Rect { x: mx, y: r.y + layout::PAD, w: layout::MARK, h: layout::MARK }, k);
        c.squircle(mark, 6.0 * k, 6.0 * k, rgb(f.color));
        let (font, glyph) = match f.icon {
            Icon::Letter(ch) => (Font::Title, ch.to_string()),
            other => (Font::Icon, other.glyph().to_string()),
        };
        let m = text.run(&glyph, font, 0, false);
        centred(c, &m, mark, WHITE);
        if let Some(playing) = f.playing {
            let b = sc(layout::play_button(r), k);
            let b = if s.rtl { Rect { x: (2.0 * r.x + r.w) * k - b.x - b.w, ..b } } else { b };
            c.ellipse(b.x + b.w / 2.0, b.y + b.h / 2.0, b.w / 2.0, b.h / 2.0, if s.hover == Hit::Play(i) { FG2 } else { FG1 });
            let m = text.run(&(if playing { PAUSE } else { PLAY }).to_string(), Font::Icon, 0, false);
            centred(c, &m, b, Rgba(0.04, 0.05, 0.06, 1.0));
        }
        let w = r.w - 2.0 * layout::PAD;
        let max = (w * k) as u32;
        let title = text.run(&f.title, Font::Title, max, s.rtl);
        put(c, &title, (r.x + layout::PAD) * k, (r.y + 40.0) * k, w * k, s.rtl, FG1);
        let sub = text.run(&f.sub, Font::Sub, max, s.rtl);
        put(c, &sub, (r.x + layout::PAD) * k, (r.y + 57.0) * k, w * k, s.rtl, FG3);
    }

    // The page dots.
    if let Some(d) = layout::dots(s.pages) {
        capsule(c, sc(d, k), 8.0 * k, cap, edge);
        for p in 0..s.pages {
            let (x, y) = layout::dot(s.pages, if s.rtl { s.pages - 1 - p } else { p }).unwrap_or_default();
            let on = p == s.page;
            let color = if on { FG1 } else if s.hover == Hit::Dot(p) { FG3 } else { FG4.alpha(0.7) };
            c.ellipse(x * k, y * k, layout::DOT / 2.0 * k, layout::DOT / 2.0 * k, color);
        }
    }

    // The shared capsule tooltip: a cut title and line in full.
    if let Some(i) = s.tooltip {
        if let Some(f) = s.cells.get(i) {
            let t1 = text.run(&f.title, Font::Title, 0, s.rtl);
            let t2 = (!f.sub.is_empty()).then(|| text.run(&f.sub, Font::Sub, ((layout::W - 40.0) * k) as u32, s.rtl));
            let wide = t1.w.max(t2.as_ref().map_or(0, |m| m.w)) as f32 / k + 2.0 * 10.0;
            let tall = 8.0 + Font::Title.line() + if t2.is_some() { Font::Sub.line() } else { 0.0 } + 8.0;
            let at = spots(s.cells.len(), s.grown.map(|(card, from)| (card.kind, from)), s.rtl).into_iter().find(|x| x.0 == i).map_or(layout::cell(i, s.rtl), |x| x.1);
            let tip = layout::tooltip(at, wide, tall);
            capsule(c, sc(tip, k), 12.0 * k, Rgba::rgb8(20, 22, 28, 0.96), EDGE);
            put(c, &t1, (tip.x + 10.0) * k, (tip.y + 8.0) * k, (tip.w - 20.0) * k, s.rtl, FG1);
            if let Some(t2) = t2 {
                put(c, &t2, (tip.x + 10.0) * k, (tip.y + 8.0 + Font::Title.line()) * k, (tip.w - 20.0) * k, s.rtl, FG3);
            }
        }
    }
    (buttons, card_buttons)
}

/// A stand-in for the platform's text: each character a box of roughly its
/// font's advance (for tests and local renders, where there is no GDI).
#[derive(Default)]
pub struct BoxText {
    pub scale: f32,
}

impl Text for BoxText {
    fn run(&mut self, s: &str, font: Font, max_w: u32, _rtl: bool) -> Rc<Mask> {
        let k = if self.scale > 0.0 { self.scale } else { 1.0 };
        let adv = (font.px() * if font.icon() { 1.0 } else { 0.56 } * k).max(1.0);
        let h = (font.px() * k).ceil() as u32;
        let n = s.chars().count();
        let mut w = (adv * n as f32).ceil() as u32;
        if max_w > 0 && w > max_w {
            w = max_w;
        }
        let mut a = vec![0u8; (w * h) as usize];
        for y in (h / 4)..(h * 7 / 8) {
            for x in 0..w {
                let inside = (x as f32 % adv) < adv * 0.8;
                a[(y * w + x) as usize] = if inside { 200 } else { 0 };
            }
        }
        Rc::new(Mask { w, h, a })
    }
}

#[cfg(test)]
mod tests {
    use super::super::face::{add_face, face, Facts};
    use super::super::model::{tile, up_next, Kind, UpNextInput};
    use super::*;

    fn scene_cells() -> Vec<Face> {
        let f = Facts { track: Some(("Midnight City".into(), "M83".into(), true)), ..Default::default() };
        let mut v: Vec<Face> = [Kind::Music, Kind::Reminders, Kind::Mail, Kind::System, Kind::Discord, Kind::Instagram, Kind::Creative]
            .iter()
            .map(|k| face(&tile(*k, "", "", false), &f))
            .collect();
        v.push(add_face());
        v
    }

    fn render(scale: f32, backdrop: Backdrop, rtl: bool, hover: Hit) -> (Canvas, Vec<Rect>) {
        let next = up_next(&UpNextInput { hour: 9, ..Default::default() });
        let cells = scene_cells();
        let actions = ["Dictate".to_string(), "Call".into(), "Record".into()];
        let look = Look { blur: true, backdrop, accent: accent("night"), palette: draw::palette("night") };
        let s = Scene { scale, rtl, look, face: Pose::default(), next: &next, actions: &actions, cells: &cells, add: Some(7), page: 0, pages: 2, hover, tooltip: None, muted: false, grown: None };
        let mut c = Canvas::new((layout::W * scale) as u32, (layout::H * scale) as u32);
        let mut text = BoxText { scale };
        let (b, _) = paint(&mut c, &s, &mut text);
        (c, b)
    }

    #[test]
    fn with_no_backdrop_only_the_capsules_are_drawn_and_the_gaps_stay_clear() {
        let (c, _) = render(1.0, Backdrop::None, false, Hit::Outside);
        assert_eq!(c.alpha(2, 2), 0, "the corner, outside every capsule");
        let gap_x = (layout::cell(0, false).x + layout::cell(0, false).w + layout::GAP / 2.0) as u32;
        assert_eq!(c.alpha(gap_x, 70), 0, "between two tiles");
        let mid = layout::cell(1, false);
        assert!(c.alpha((mid.x + mid.w / 2.0) as u32, (mid.y + 4.0) as u32) > 100, "a tile's glass");
        let (soft, _) = render(1.0, Backdrop::Soft, false, Hit::Outside);
        assert!(soft.alpha(gap_x, 70) > 0, "Soft: the faint panel between them");
    }

    #[test]
    fn hover_lightens_a_tile_and_the_buttons_are_laid_out_for_the_hit_test() {
        let (plain, buttons) = render(1.0, Backdrop::None, false, Hit::Outside);
        let (hovered, _) = render(1.0, Backdrop::None, false, Hit::Cell(3));
        let r = layout::cell(3, false);
        let (x, y) = ((r.x + r.w - 12.0) as u32, (r.y + 30.0) as u32);
        let i = ((y * plain.w + x) * 4) as usize;
        assert!(hovered.px[i] > plain.px[i], "lighter under the cursor");
        assert_eq!(buttons.len(), 3);
        assert!(buttons.iter().all(|b| layout::up_next().contains(b.x, b.y) && layout::up_next().contains(b.x + b.w - 1.0, b.y + b.h - 1.0)));
    }

    #[test]
    fn it_draws_at_any_scale_and_mirrored_for_arabic() {
        let (c2, _) = render(2.0, Backdrop::Solid, false, Hit::Outside);
        assert_eq!((c2.w, c2.h), ((layout::W * 2.0) as u32, (layout::H * 2.0) as u32));
        let (ltr, _) = render(1.0, Backdrop::None, false, Hit::Outside);
        let (rtl, _) = render(1.0, Backdrop::None, true, Hit::Outside);
        // The music tile's green mark: top left of the first cell, or top right in Arabic.
        let first = layout::cell(0, false);
        let at = |c: &Canvas, x: f32, y: f32| c.px[(((y as u32) * c.w + x as u32) * 4 + 1) as usize];
        assert!(at(&ltr, first.x + layout::PAD + 2.0, first.y + layout::PAD + 11.0) > 120);
        let mirrored = layout::cell(0, true);
        assert!(at(&rtl, mirrored.x + mirrored.w - layout::PAD - 3.0, mirrored.y + layout::PAD + 11.0) > 120);
    }

    /// A local render for the eye (box text, a stand-in desktop):
    /// GROOVY_RENDER=/path.png cargo test home_local_render -- --ignored
    #[test]
    #[ignore]
    fn home_local_render() {
        let Some(out) = std::env::var_os("GROOVY_RENDER") else { return };
        let (c, _) = render(2.0, Backdrop::Soft, false, Hit::Cell(2));
        // Onto a dark blue desktop, un-premultiplied to RGBA.
        let mut rgba = Vec::with_capacity(c.px.len());
        for (i, p) in c.px.chunks(4).enumerate() {
            let y = (i as u32 / c.w) as f32 / c.h as f32;
            let bg = [18.0 + 20.0 * y, 32.0 + 10.0 * y, 58.0 - 10.0 * y];
            let a = p[3] as f32 / 255.0;
            rgba.extend_from_slice(&[(p[2] as f32 + bg[0] * (1.0 - a)) as u8, (p[1] as f32 + bg[1] * (1.0 - a)) as u8, (p[0] as f32 + bg[2] * (1.0 - a)) as u8, 255]);
        }
        std::fs::write(out, crate::tile_icons::encode_png(c.w, c.h, &rgba).unwrap()).unwrap();
    }
}
