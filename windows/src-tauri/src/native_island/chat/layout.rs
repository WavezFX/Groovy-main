// Where everything in the native chat goes (logical px), as one `Frame`: the
// capsules to fill, the text to draw (DirectWrite on Windows, through
// `Measure`), the buttons and links to hit, the code blocks that scroll
// sideways, the window region and the screen reader's names. Pure, so it is
// tested on Linux with a stand-in `Measure`. Right to left (Arabic) mirrors it.
//
// The look is the capsule look (docs/ui/capsules/): a header capsule with the
// model picker, the conversation as floating capsules (yours tinted with the
// look's accent on the far side, his on the near side with his face beside
// the latest), and the input capsule at the bottom.

use std::collections::HashMap;

use super::markdown::{self, Block, Run};
use super::model::{Chat, Models, Who};
use crate::i18n::t;
use crate::native_island::draw::Rect;

pub const W: f32 = 440.0;
pub const H: f32 = 540.0;
pub const PAD: f32 = 10.0;
const GAP: f32 = 8.0;
/// Room for his face beside the replies.
const FACE_ROOM: f32 = 30.0;
pub const FACE_D: f32 = 22.0;
const MINE_MAX: f32 = 300.0;
const CAP_PAD_X: f32 = 14.0;
const CAP_PAD_Y: f32 = 9.0;
pub const R_CAP: f32 = 16.0;
pub const R_BAR: f32 = 22.0;
const CODE_HEAD: f32 = 26.0;
const BUTTON_H: f32 = 26.0;
const PICKER_W: f32 = 300.0;
const PICKER_ROWS: usize = 8;
const ROW_H: f32 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    /// An answer's text: 13 px.
    Body,
    /// A heading in an answer: 16, 15, 14 px, 600.
    Heading(u8),
    /// Code: Cascadia Mono 12 px.
    Mono,
    /// Buttons, the picker, the error line: 11.5 px.
    Small,
    SmallBold,
    /// The empty chat's question: 14 px, 600.
    Title,
    /// Segoe MDL2 Assets, 14 px.
    Icon,
}

impl Style {
    pub fn px(self) -> f32 {
        match self {
            Style::Body => 13.0,
            Style::Heading(1) => 16.0,
            Style::Heading(2) => 15.0,
            Style::Heading(_) | Style::Title | Style::Icon => 14.0,
            Style::Mono => 12.0,
            Style::Small | Style::SmallBold => 11.5,
        }
    }
    pub fn bold(self) -> bool {
        matches!(self, Style::Heading(_) | Style::SmallBold | Style::Title)
    }
    pub fn line(self) -> f32 {
        (self.px() * 1.4).ceil()
    }
}

/// Text to lay out: its styled runs, wrapped at `max_w` (0: one line, never wrapped).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TextSpec {
    pub runs: Vec<Run>,
    pub style: Style,
    pub max_w: u32,
    pub rtl: bool,
}

impl TextSpec {
    pub fn plain(s: &str, style: Style, max_w: f32, rtl: bool) -> TextSpec {
        TextSpec { runs: vec![Run { text: s.to_string(), ..Run::default() }], style, max_w: max_w.max(0.0) as u32, rtl }
    }
    pub fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
}

/// Text measured the way it will be drawn (DirectWrite on Windows), in logical px.
pub trait Measure {
    fn size(&mut self, t: &TextSpec) -> (f32, f32);
    /// Where a caret after the last character goes: x and the top of its line.
    fn end(&mut self, t: &TextSpec) -> (f32, f32);
    /// The link under (x, y), relative to the text's top left.
    fn link_at(&mut self, t: &TextSpec, x: f32, y: f32) -> Option<String>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    /// --cap-bg with its edge.
    Glass,
    /// Your messages: the look's accent.
    Mine,
    /// A failed turn.
    Error,
    /// A code block, darker.
    Code,
    /// A quiet button (a light step over the glass), hovered or not.
    Quiet(bool),
    /// The accent button (Allow once, Send).
    Accent(bool),
    /// A provider chip, its colour; on: picked.
    Chip(u32, bool),
    /// A small dot in a colour (the provider's).
    Dot(u32),
    /// A hairline (a rule, the picker's divider, a quote's bar).
    Line,
    /// The streaming caret, in the accent.
    Caret,
    /// The typing dots.
    Typing,
    /// A call's green: the call button while on a call, the bands, the pill's dot.
    Green(bool),
    /// The call pill: a dark capsule with a green rim.
    CallPill,
    /// End the call: red.
    End(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Cap { r: Rect, rad: f32, fill: Fill },
    /// His face, centred at (cx, cy).
    Face { cx: f32, cy: f32, d: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ink {
    Fg1,
    Fg3,
    /// On the accent (white).
    OnAccent,
    Link,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub spec: TextSpec,
    pub x: f32,
    pub y: f32,
    pub ink: Ink,
    /// Drawn only inside (the conversation's area, a code block's body).
    pub clip: Rect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    ModelButton,
    Close,
    Send,
    /// A suggestion in the empty chat.
    Suggest(usize),
    /// "Fix in Settings" under an error.
    Fix,
    /// A tool's question: (its id, "once" | "always" | "deny").
    Decide(u64, &'static str),
    /// A code block's Copy: its index.
    Copy(usize),
    /// The picker: a provider (its id), a model (its id), Open Settings.
    Provider(&'static str),
    Model(String),
    OpenSettings,
    /// A link in an answer (an http(s) address).
    Link(String),
    /// The bar's phone: start or end a call.
    Call,
    /// The bar's microphone: dictate into the field (or stop).
    Dictate,
    /// The call bar: mute, stop talking, end, the failed stage's fix.
    Mute,
    Interrupt,
    EndCall,
    CallFix,
}

/// A code block whose body scrolls sideways.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeView {
    pub index: usize,
    /// Its body as seen (window px, logical).
    pub view: Rect,
    /// How wide its longest line is.
    pub inner_w: f32,
    pub code: String,
}

/// What a screen reader finds: a role, a name and where.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Text(String, Rect),
    Button(String, Rect, Act),
}

#[derive(Default)]
pub struct Frame {
    pub shapes: Vec<(Shape, Option<Rect>)>,
    pub texts: Vec<Placed>,
    pub buttons: Vec<(Rect, Act)>,
    /// Texts (indices) with links in them.
    pub links: Vec<usize>,
    pub code: Vec<CodeView>,
    /// The conversation's whole height (its scroll range).
    pub content_h: f32,
    /// The window region: capsules and their corner radius.
    pub regions: Vec<(Rect, f32)>,
    pub nodes: Vec<Node>,
}

pub struct View<'a> {
    pub chat: &'a Chat,
    pub rtl: bool,
    /// The model button's text and its provider's colour.
    pub model: (&'a str, u32),
    /// The picker's chips: (provider id, its name, its colour).
    pub providers: &'a [(&'static str, String, u32)],
    pub provider: &'a str,
    pub current_model: &'a str,
    pub scroll: f32,
    pub code_scroll: &'a HashMap<usize, f32>,
    pub hover: Option<&'a Act>,
    /// Whether Windows' animations are on (off: the bands stay still).
    pub motion: bool,
}

pub fn header() -> Rect {
    Rect { x: PAD, y: PAD, w: W - 2.0 * PAD, h: 38.0 }
}

pub fn log() -> Rect {
    let top = header().y + header().h + 6.0;
    Rect { x: 0.0, y: top, w: W, h: bar().y - 6.0 - top }
}

pub fn bar() -> Rect {
    Rect { x: PAD, y: H - PAD - 44.0, w: W - 2.0 * PAD, h: 44.0 }
}

/// The input field (the RichEdit control) inside the bar.
pub fn field() -> Rect {
    let b = bar();
    Rect { x: b.x + 16.0, y: b.y + 12.0, w: b.w - 16.0 - 50.0 - 2.0 * 34.0, h: 20.0 }
}

/// The bar's phone (a call) and microphone (a dictation), before Send.
pub fn call_button() -> Rect {
    let s = send();
    Rect { x: s.x - 34.0, y: s.y + 3.0, w: 28.0, h: 28.0 }
}

pub fn dictate_button() -> Rect {
    let c = call_button();
    Rect { x: c.x - 32.0, ..c }
}

/// The call bar: floats over the end of the conversation, above the input.
pub fn call_bar() -> Rect {
    let b = bar();
    Rect { x: PAD, y: b.y - 6.0 - 40.0, w: W - 2.0 * PAD, h: 40.0 }
}

pub fn send() -> Rect {
    let b = bar();
    Rect { x: b.x + b.w - 39.0, y: b.y + 5.0, w: 34.0, h: 34.0 }
}

fn close_button() -> Rect {
    let h = header();
    Rect { x: h.x + h.w - 34.0, y: h.y + 4.0, w: 30.0, h: 30.0 }
}

fn mirror(r: Rect, rtl: bool) -> Rect {
    if rtl {
        Rect { x: W - r.x - r.w, ..r }
    } else {
        r
    }
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (x1, y1) = ((a.x + a.w).min(b.x + b.w), (a.y + a.h).min(b.y + b.h));
    (x1 > x0 && y1 > y0).then_some(Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
}

/// Builds the frame: the conversation in its own coordinates, moved by the scroll and cut to its area.
struct Build<'m> {
    f: Frame,
    m: &'m mut dyn Measure,
    rtl: bool,
    /// The conversation's: y moves by this, everything is cut to `clip`.
    dy: f32,
    clip: Rect,
    code_index: usize,
}

impl Build<'_> {
    fn shape(&mut self, s: Shape) {
        let (s, bounds) = match s {
            Shape::Cap { r, rad, fill } => {
                let r = mirror(Rect { y: r.y + self.dy, ..r }, self.rtl);
                (Shape::Cap { r, rad, fill }, r)
            }
            Shape::Face { cx, cy, d } => {
                let cx = if self.rtl { W - cx } else { cx };
                (Shape::Face { cx, cy: cy + self.dy, d }, Rect { x: cx - d, y: cy + self.dy - d, w: 2.0 * d, h: 2.0 * d })
            }
        };
        if let Some(seen) = intersect(bounds, self.clip) {
            if let Shape::Cap { r, rad, fill } = s {
                if !matches!(fill, Fill::Line | Fill::Caret | Fill::Dot(_) | Fill::Typing) || rad >= R_CAP {
                    self.f.regions.push((seen, if seen.h < r.h { 4.0 } else { rad }));
                }
            }
            self.f.shapes.push((s, Some(self.clip)));
        }
    }

    /// Text at (x, y) (left to right coordinates); returns its size.
    fn text(&mut self, spec: TextSpec, x: f32, y: f32, ink: Ink, clip: Option<Rect>) -> (f32, f32) {
        let (w, h) = self.m.size(&spec);
        let clip = clip.map(|c| mirror(Rect { y: c.y + self.dy, ..c }, self.rtl)).and_then(|c| intersect(c, self.clip)).unwrap_or(self.clip);
        let r = mirror(Rect { x, y: y + self.dy, w, h }, self.rtl);
        if intersect(r, clip).is_some() {
            if spec.runs.iter().any(|r| r.link.is_some()) {
                self.f.links.push(self.f.texts.len());
            }
            self.f.nodes.push(Node::Text(spec.text(), r));
            self.f.texts.push(Placed { spec, x: r.x, y: r.y, ink, clip });
        }
        (w, h)
    }

    fn button(&mut self, r: Rect, act: Act, label: &str) {
        let r = mirror(Rect { y: r.y + self.dy, ..r }, self.rtl);
        if let Some(seen) = intersect(r, self.clip) {
            self.f.nodes.push(Node::Button(label.to_string(), seen, act.clone()));
            self.f.buttons.push((seen, act));
        }
    }

    /// A button with its label (and a key cap, "N" / "Y"); returns its width.
    fn labelled(&mut self, x: f32, y: f32, label: &str, key: Option<&str>, act: Act, fill: Fill, hover: Option<&Act>) -> f32 {
        let spec = TextSpec::plain(label, Style::SmallBold, 0.0, self.rtl);
        let (tw, th) = self.m.size(&spec);
        let kw = if key.is_some() { 18.0 } else { 0.0 };
        let w = tw + 24.0 + kw;
        let on = hover == Some(&act);
        let fill = match fill {
            Fill::Quiet(_) => Fill::Quiet(on),
            Fill::Accent(_) => Fill::Accent(on),
            f => f,
        };
        self.shape(Shape::Cap { r: Rect { x, y, w, h: BUTTON_H }, rad: BUTTON_H / 2.0, fill });
        let ink = if matches!(fill, Fill::Accent(_)) { Ink::OnAccent } else { Ink::Fg1 };
        self.text(spec, x + 12.0, y + (BUTTON_H - th) / 2.0, ink, None);
        if let Some(k) = key {
            self.shape(Shape::Cap { r: Rect { x: x + 12.0 + tw + 6.0, y: y + 6.0, w: 14.0, h: 14.0 }, rad: 4.0, fill: Fill::Quiet(false) });
            let ks = TextSpec::plain(k, Style::Small, 0.0, self.rtl);
            let (kw2, kh) = self.m.size(&ks);
            self.text(ks, x + 12.0 + tw + 6.0 + (14.0 - kw2) / 2.0, y + 6.0 + (14.0 - kh) / 2.0, ink, None);
        }
        self.button(Rect { x, y, w, h: BUTTON_H }, act, label);
        w
    }
}

/// The x where his replies start, and how wide they may be.
fn reply_x() -> (f32, f32) {
    let x = PAD + FACE_ROOM;
    (x, W - x - PAD - 24.0)
}

/// One answer's blocks at (x, y), `inner` wide; returns (its widest line, its height, the last text) .
fn blocks(b: &mut Build, md: &str, x: f32, y: f32, inner: f32, code_scroll: &HashMap<usize, f32>, hover: Option<&Act>) -> (f32, f32, Option<(TextSpec, f32, f32)>) {
    let rtl = b.rtl;
    let mut cy = y;
    let mut widest: f32 = 0.0;
    let mut last = None;
    let parsed = markdown::parse(md);
    for (n, block) in parsed.iter().enumerate() {
        if n > 0 {
            cy += 6.0;
        }
        match block {
            Block::Paragraph(text) | Block::Heading { text, .. } | Block::Quote(text) => {
                let (style, indent, ink) = match block {
                    Block::Heading { level, .. } => (Style::Heading((*level).min(3)), 0.0, Ink::Fg1),
                    Block::Quote(_) => (Style::Body, 10.0, Ink::Fg3),
                    _ => (Style::Body, 0.0, Ink::Fg1),
                };
                let spec = TextSpec { runs: markdown::runs(&markdown::parse_inline(text)), style, max_w: (inner - indent) as u32, rtl };
                let (w, h) = b.text(spec.clone(), x + indent, cy, ink, None);
                if indent > 0.0 {
                    b.shape(Shape::Cap { r: Rect { x, y: cy + 2.0, w: 2.0, h: h - 4.0 }, rad: 1.0, fill: Fill::Line });
                }
                last = Some((spec, x + indent, cy));
                widest = widest.max(w + indent);
                cy += h.max(style.line());
            }
            Block::Item { prefix, text, indent } => {
                let ix = (*indent as f32).min(4.0) * 14.0;
                let ps = TextSpec::plain(prefix, Style::Body, 0.0, rtl);
                let (pw, _) = b.text(ps, x + ix, cy, Ink::Fg3, None);
                let tx = ix + pw.max(10.0) + 6.0;
                let spec = TextSpec { runs: markdown::runs(&markdown::parse_inline(text)), style: Style::Body, max_w: (inner - tx).max(40.0) as u32, rtl };
                let (w, h) = b.text(spec.clone(), x + tx, cy, Ink::Fg1, None);
                last = Some((spec, x + tx, cy));
                widest = widest.max(tx + w);
                cy += h.max(Style::Body.line());
            }
            Block::Rule => {
                b.shape(Shape::Cap { r: Rect { x, y: cy + 4.0, w: inner, h: 1.0 }, rad: 0.5, fill: Fill::Line });
                cy += 9.0;
            }
            Block::Code { lang, code } => {
                let index = b.code_index;
                b.code_index += 1;
                let body = TextSpec::plain(code, Style::Mono, 0.0, false);
                let (cw, ch) = b.m.size(&body);
                let ch = ch.max(Style::Mono.line());
                let r = Rect { x, y: cy, w: inner, h: CODE_HEAD + ch + 12.0 };
                b.shape(Shape::Cap { r, rad: 10.0, fill: Fill::Code });
                // The header row: its language, and Copy.
                let name = if lang.is_empty() { "code".to_string() } else { lang.clone() };
                b.text(TextSpec::plain(&name, Style::Small, inner / 2.0, false), x + 10.0, cy + 6.0, Ink::Fg3, None);
                b.shape(Shape::Cap { r: Rect { x, y: cy + CODE_HEAD, w: inner, h: 1.0 }, rad: 0.5, fill: Fill::Line });
                let copy = t("Copy");
                let cs = TextSpec::plain(&copy, Style::Small, 0.0, rtl);
                let (copy_w, _) = b.m.size(&cs);
                let copy_r = Rect { x: x + inner - copy_w - 20.0, y: cy + 3.0, w: copy_w + 14.0, h: 20.0 };
                b.shape(Shape::Cap { r: copy_r, rad: 10.0, fill: Fill::Quiet(hover == Some(&Act::Copy(index))) });
                b.text(cs, copy_r.x + 7.0, copy_r.y + 3.0, Ink::Fg1, None);
                b.button(copy_r, Act::Copy(index), &copy);
                // The body: one line per line, scrolled sideways, cut to the block.
                let view = Rect { x: x + 10.0, y: cy + CODE_HEAD + 6.0, w: inner - 20.0, h: ch };
                let sx = code_scroll.get(&index).copied().unwrap_or(0.0).clamp(0.0, (cw - view.w).max(0.0));
                // Code reads left to right in every language: it isn't mirrored.
                let was = b.rtl;
                b.rtl = false;
                let vx = if was { W - view.x - view.w } else { view.x };
                b.text(body.clone(), vx - sx, view.y, Ink::Fg1, Some(Rect { x: vx, ..view }));
                b.rtl = was;
                b.f.code.push(CodeView { index, view: mirror(Rect { y: view.y + b.dy, ..view }, rtl), inner_w: cw, code: code.clone() });
                last = Some((body, vx - sx, view.y));
                widest = inner;
                cy += r.h;
            }
        }
    }
    (widest, cy - y, last)
}

/// The whole frame.
pub fn frame(v: &View, m: &mut dyn Measure) -> Frame {
    let rtl = v.rtl;
    let log = log();
    let mut b = Build { f: Frame::default(), m, rtl, dy: 0.0, clip: Rect { x: 0.0, y: 0.0, w: W, h: H }, code_index: 0 };

    // The header: the model button (the picker), the close button.
    b.shape(Shape::Cap { r: header(), rad: R_BAR - 3.0, fill: Fill::Glass });
    let h = header();
    let label = TextSpec::plain(v.model.0, Style::Small, 260.0, rtl);
    let (lw, lh) = b.m.size(&label);
    let mb = Rect { x: h.x + 6.0, y: h.y + 5.0, w: lw + 46.0, h: 28.0 };
    let call = &v.chat.call;
    if call.on_call() {
        // On a call its pill takes the model chip's place (the web island's badge).
        let words = crate::i18n::t("Talking with Groovy {0}").replace("{0}", &crate::native_island::call::voice::clock(call.secs));
        let spec = TextSpec::plain(&words, Style::SmallBold, 260.0, rtl);
        let (tw, th) = b.m.size(&spec);
        let pill = Rect { x: h.x + 6.0, y: h.y + 5.0, w: tw + 23.0 + 8.0 + 24.0, h: 28.0 };
        b.shape(Shape::Cap { r: pill, rad: 14.0, fill: Fill::CallPill });
        b.shape(Shape::Cap { r: Rect { x: pill.x + 10.0, y: pill.y + 11.0, w: 7.0, h: 7.0 }, rad: 3.5, fill: Fill::Green(false) });
        b.f.nodes.push(Node::Text(words.clone(), mirror(pill, rtl)));
        b.text(spec, pill.x + 23.0, pill.y + (28.0 - th) / 2.0, Ink::Fg1, None);
        let wave = Rect { x: pill.x + pill.w - 26.0, y: pill.y + 3.0, w: 22.0, h: 22.0 };
        b.shape(Shape::Cap { r: wave, rad: 11.0, fill: Fill::Green(true) });
        b.text(TextSpec::plain("\u{E720}", Style::Icon, 0.0, false), wave.x + 4.0, wave.y + 4.0, Ink::OnAccent, None);
    } else {
        b.shape(Shape::Cap { r: mb, rad: 14.0, fill: Fill::Quiet(v.hover == Some(&Act::ModelButton) || v.chat.picker.is_some()) });
        b.shape(Shape::Cap { r: Rect { x: mb.x + 10.0, y: mb.y + 11.0, w: 7.0, h: 7.0 }, rad: 3.5, fill: Fill::Dot(v.model.1) });
        b.text(label, mb.x + 23.0, mb.y + (28.0 - lh) / 2.0, Ink::Fg1, None);
        b.text(TextSpec::plain("\u{E70D}", Style::Icon, 0.0, false), mb.x + 23.0 + lw + 5.0, mb.y + 8.0, Ink::Fg3, None);
        b.button(mb, Act::ModelButton, &t("Switch provider or model"));
    }
    let cb = close_button();
    b.shape(Shape::Cap { r: cb, rad: 15.0, fill: Fill::Quiet(v.hover == Some(&Act::Close)) });
    b.text(TextSpec::plain("\u{E711}", Style::Icon, 0.0, false), cb.x + 8.0, cb.y + 8.0, Ink::Fg3, None);
    b.button(cb, Act::Close, &t("Close"));

    // The conversation, scrolled and cut to its area.
    b.clip = log;
    b.dy = log.y - v.scroll;
    let (rx, rmax) = reply_x();
    let mut y = GAP;
    let chat = v.chat;
    let latest = chat.messages.iter().rposition(|m| m.who == Who::Groovy);
    let face_at_live = chat.sending;
    if chat.messages.is_empty() && !chat.sending {
        // The empty chat: his face, one question, two things to try.
        let q = TextSpec::plain(&t("What can I do for you?"), Style::Title, 300.0, rtl);
        let (qw, qh) = b.m.size(&q);
        let cw = qw + 2.0 * CAP_PAD_X + FACE_D + 10.0;
        let top = (log.h / 2.0 - 70.0).max(GAP);
        let r = Rect { x: (W - cw) / 2.0, y: top, w: cw, h: 48.0 };
        b.shape(Shape::Cap { r, rad: R_CAP, fill: Fill::Glass });
        b.shape(Shape::Face { cx: r.x + CAP_PAD_X + FACE_D / 2.0, cy: r.y + 24.0, d: FACE_D });
        b.text(q, r.x + CAP_PAD_X + FACE_D + 10.0, r.y + (48.0 - qh) / 2.0, Ink::Fg1, None);
        let mut sy = top + 48.0 + 12.0;
        for (i, s) in ["Summarise my unread mail", "Remind me in 10 minutes"].iter().enumerate() {
            let s = t(s);
            let spec = TextSpec::plain(&s, Style::Small, 320.0, rtl);
            let (sw, sh) = b.m.size(&spec);
            let r = Rect { x: (W - sw - 28.0) / 2.0, y: sy, w: sw + 28.0, h: 30.0 };
            b.shape(Shape::Cap { r, rad: 15.0, fill: if v.hover == Some(&Act::Suggest(i)) { Fill::Quiet(true) } else { Fill::Glass } });
            b.text(spec, r.x + 14.0, r.y + (30.0 - sh) / 2.0, Ink::Fg1, None);
            b.button(r, Act::Suggest(i), &s);
            sy += 30.0 + GAP;
        }
        y = sy;
    }
    for (i, msg) in chat.messages.iter().enumerate() {
        match msg.who {
            Who::Me => {
                let spec = TextSpec::plain(&msg.text, Style::Body, MINE_MAX - 2.0 * CAP_PAD_X, rtl);
                let (w, h) = b.m.size(&spec);
                let r = Rect { x: W - PAD - w - 2.0 * CAP_PAD_X, y, w: w + 2.0 * CAP_PAD_X, h: h + 2.0 * CAP_PAD_Y };
                b.shape(Shape::Cap { r, rad: R_CAP, fill: Fill::Mine });
                b.text(spec, r.x + CAP_PAD_X, r.y + CAP_PAD_Y, Ink::OnAccent, None);
                y += r.h + GAP;
            }
            Who::Groovy if msg.error => {
                // A failed turn: a red capsule in the conversation with the one way to fix it.
                let inner = rmax - 2.0 * CAP_PAD_X;
                let title = TextSpec::plain(&t("Groovy couldn't answer"), Style::SmallBold, inner, rtl);
                let line = TextSpec::plain(msg.text.lines().next().unwrap_or(""), Style::Small, inner, rtl);
                let (tw, th) = b.m.size(&title);
                let (lw, lh) = b.m.size(&line);
                let fix = t("Fix in Settings");
                let fw = b.m.size(&TextSpec::plain(&fix, Style::SmallBold, 0.0, rtl)).0 + 24.0;
                let w = tw.max(lw).max(fw) + 2.0 * CAP_PAD_X;
                let r = Rect { x: rx, y, w, h: CAP_PAD_Y + th + 4.0 + lh + 8.0 + BUTTON_H + CAP_PAD_Y };
                b.shape(Shape::Cap { r, rad: R_CAP, fill: Fill::Error });
                b.f.nodes.push(Node::Text(format!("{}: {}", title.text(), msg.text), mirror(Rect { y: r.y + b.dy, ..r }, rtl)));
                b.text(title, rx + CAP_PAD_X, y + CAP_PAD_Y, Ink::Error, None);
                b.text(line, rx + CAP_PAD_X, y + CAP_PAD_Y + th + 4.0, Ink::Fg1, None);
                b.labelled(rx + CAP_PAD_X, y + CAP_PAD_Y + th + 4.0 + lh + 8.0, &fix, None, Act::Fix, Fill::Quiet(false), v.hover);
                if latest == Some(i) && !face_at_live {
                    b.shape(Shape::Face { cx: PAD + FACE_D / 2.0 + 2.0, cy: y + 16.0, d: FACE_D });
                }
                y += r.h + GAP;
            }
            Who::Groovy => {
                let face = latest == Some(i) && !face_at_live;
                y += reply(&mut b, &msg.text, msg.ask.as_ref(), y, face, false, v);
            }
        }
    }
    if chat.sending {
        match &chat.live {
            Some(text) => y += reply(&mut b, text, None, y, true, true, v),
            None => {
                // The dots until text arrives (still: nothing moves at rest).
                let r = Rect { x: rx, y, w: 56.0, h: 30.0 };
                b.shape(Shape::Cap { r, rad: 15.0, fill: Fill::Glass });
                for k in 0..3 {
                    b.shape(Shape::Cap { r: Rect { x: rx + 15.0 + k as f32 * 10.0, y: y + 12.0, w: 6.0, h: 6.0 }, rad: 3.0, fill: Fill::Typing });
                }
                b.shape(Shape::Face { cx: PAD + FACE_D / 2.0 + 2.0, cy: y + 15.0, d: FACE_D });
                b.f.nodes.push(Node::Text(t("Thinking…"), mirror(Rect { y: y + b.dy, ..r }, rtl)));
                y += r.h + GAP;
            }
        }
    }
    // On a call the bar floats over the conversation's end: room to scroll the latest above it.
    b.f.content_h = if call.on_call() { y + call_bar().h + GAP } else { y };

    // The input capsule (the field itself is the RichEdit control) and Send / Stop.
    b.clip = Rect { x: 0.0, y: 0.0, w: W, h: H };
    b.dy = 0.0;
    b.shape(Shape::Cap { r: bar(), rad: R_BAR, fill: Fill::Glass });
    let s = send();
    b.shape(Shape::Cap { r: s, rad: 17.0, fill: Fill::Accent(v.hover == Some(&Act::Send)) });
    let glyph = if chat.sending { "\u{E71A}" } else { "\u{E724}" };
    b.text(TextSpec::plain(glyph, Style::Icon, 0.0, false), s.x + 10.0, s.y + 10.0, Ink::OnAccent, None);
    b.button(s, Act::Send, &t(if chat.sending { "Stop" } else { "Send" }));
    // The phone (green on a call) and, off a call, the microphone for dictation.
    let cbt = call_button();
    let on = call.on_call();
    b.shape(Shape::Cap { r: cbt, rad: 14.0, fill: if on { Fill::Green(v.hover == Some(&Act::Call)) } else { Fill::Quiet(v.hover == Some(&Act::Call)) } });
    b.text(TextSpec::plain("\u{E717}", Style::Icon, 0.0, false), cbt.x + 7.0, cbt.y + 7.0, if on { Ink::OnAccent } else { Ink::Fg1 }, None);
    b.button(cbt, Act::Call, &t(if on { "End the call" } else { "Call" }));
    if !on {
        let d = dictate_button();
        let fill = if call.dictating { Fill::Accent(v.hover == Some(&Act::Dictate)) } else { Fill::Quiet(v.hover == Some(&Act::Dictate)) };
        b.shape(Shape::Cap { r: d, rad: 14.0, fill });
        b.text(TextSpec::plain("\u{E720}", Style::Icon, 0.0, false), d.x + 7.0, d.y + 7.0, if call.dictating { Ink::OnAccent } else { Ink::Fg1 }, None);
        b.button(d, Act::Dictate, &t(if call.dictating { "Stop dictating" } else { "Dictate" }));
    } else {
        call_bar_part(&mut b, v);
    }

    if let Some(models) = &chat.picker {
        picker(&mut b, v, models, mb);
    }
    b.f
}

/// The call bar: the level's bands, what the call is doing (or the words heard
/// so far: the only transcript), the fix of a failed stage, Stop talking, Mute, End.
fn call_bar_part(b: &mut Build, v: &View) {
    let call = &v.chat.call;
    let r = call_bar();
    b.shape(Shape::Cap { r, rad: 20.0, fill: Fill::Glass });
    // Five bands, the middle tallest; still at rest or with animations off.
    let level = if v.motion { call.level.clamp(0.0, 1.0) } else { 0.0 };
    for (i, shape) in [0.55f32, 0.8, 1.0, 0.8, 0.55].iter().enumerate() {
        let hgt = 3.0 + 15.0 * (0.18 + level * shape * 0.82) * shape;
        b.shape(Shape::Cap { r: Rect { x: r.x + 14.0 + i as f32 * 6.0, y: r.y + (r.h - hgt) / 2.0, w: 3.0, h: hgt }, rad: 1.5, fill: Fill::Green(false) });
    }
    // The buttons from the far end, then the words in what is left.
    let mut right = r.x + r.w - 6.0;
    let end = Rect { x: right - 28.0, y: r.y + 6.0, w: 28.0, h: 28.0 };
    b.shape(Shape::Cap { r: end, rad: 14.0, fill: Fill::End(v.hover == Some(&Act::EndCall)) });
    b.text(TextSpec::plain("\u{E711}", Style::Icon, 0.0, false), end.x + 7.0, end.y + 7.0, Ink::Error, None);
    b.button(end, Act::EndCall, &t("End the call"));
    right = end.x - 6.0;
    let muted = call.state == Some(crate::native_island::call::voice::CallState::Muted);
    let mute = Rect { x: right - 28.0, ..end };
    b.shape(Shape::Cap { r: mute, rad: 14.0, fill: if muted { Fill::Accent(v.hover == Some(&Act::Mute)) } else { Fill::Quiet(v.hover == Some(&Act::Mute)) } });
    b.text(TextSpec::plain("\u{E720}", Style::Icon, 0.0, false), mute.x + 7.0, mute.y + 7.0, if muted { Ink::OnAccent } else { Ink::Fg3 }, None);
    b.button(mute, Act::Mute, &t(if muted { "Unmute" } else { "Mute" }));
    right = mute.x - 6.0;
    let mut chips: Vec<(String, Act)> = Vec::new();
    if let Some(fix) = call.fix.filter(|_| call.state == Some(crate::native_island::call::voice::CallState::Error)) {
        chips.push((fix.label(), Act::CallFix));
    }
    if call.speaking {
        chips.push((t("Stop talking"), Act::Interrupt));
    }
    for (label, act) in chips {
        let w = b.m.size(&TextSpec::plain(&label, Style::SmallBold, 0.0, b.rtl)).0 + 24.0;
        right -= w;
        b.labelled(right, r.y + 7.0, &label, None, act, Fill::Quiet(false), v.hover);
        right -= 6.0;
    }
    let x = r.x + 14.0 + 5.0 * 6.0 + 8.0;
    let quoted = call.state == Some(crate::native_island::call::voice::CallState::Listening) && !call.text.is_empty() && call.text != t("Listening…");
    let words = if quoted { format!("\u{201C}{}\u{201D}", call.text) } else { call.text.clone() };
    let spec = TextSpec::plain(&words, Style::Small, (right - x).max(40.0), b.rtl);
    let (_, th) = b.m.size(&spec);
    b.text(spec, x, r.y + (r.h - th) / 2.0, Ink::Fg1, Some(Rect { x, y: r.y, w: (right - x).max(40.0), h: r.h }));
}

/// One answer of his at `y`: its capsule, its blocks, a tool's question, his
/// face beside it, the accent caret while it streams. Returns its height and the gap.
fn reply(b: &mut Build, text: &str, ask: Option<&super::model::Ask>, y: f32, face: bool, live: bool, v: &View) -> f32 {
    let rtl = b.rtl;
    let (rx, rmax) = reply_x();
    let inner = rmax - 2.0 * CAP_PAD_X;
    // Measured first (nothing placed), then drawn inside its capsule.
    let probe_index = b.code_index;
    let mut probe = Build { f: Frame::default(), m: &mut *b.m, rtl, dy: 0.0, clip: Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }, code_index: probe_index };
    let (wide, high, _) = blocks(&mut probe, text, rx + CAP_PAD_X, y + CAP_PAD_Y, inner, v.code_scroll, v.hover);
    let ask_h = ask.map_or(0.0, |_| 10.0 + Style::SmallBold.line() + 4.0 + Style::Mono.line() + 10.0 + BUTTON_H);
    let w = if ask.is_some() { rmax } else { (wide + 2.0 * CAP_PAD_X).clamp(48.0, rmax) };
    let r = Rect { x: rx, y, w, h: high.max(Style::Body.line()) + ask_h + 2.0 * CAP_PAD_Y };
    b.shape(Shape::Cap { r, rad: R_CAP, fill: Fill::Glass });
    let (_, _, last) = blocks(b, text, rx + CAP_PAD_X, y + CAP_PAD_Y, inner, v.code_scroll, v.hover);
    if live {
        // A 2 px caret in the accent after the newest word.
        if let Some((spec, tx, ty)) = last {
            let (ex, ey) = b.m.end(&spec);
            let line = spec.style.line();
            let cx = (tx + ex).min(rx + w - 4.0);
            b.shape(Shape::Cap { r: Rect { x: cx + 1.0, y: ty + ey + 2.0, w: 2.0, h: line - 4.0 }, rad: 1.0, fill: Fill::Caret });
        }
    }
    if let Some(a) = ask {
        // A desktop tool asks first: what will happen, then Deny N, Always allow, Allow once Y.
        let mut ay = y + CAP_PAD_Y + high + 10.0;
        let (_, lh) = b.text(TextSpec::plain(&a.label, Style::SmallBold, inner, rtl), rx + CAP_PAD_X, ay, Ink::Fg1, None);
        ay += lh + 4.0;
        let (_, th) = b.text(TextSpec::plain(&a.tool, Style::Mono, inner, false), rx + CAP_PAD_X, ay, Ink::Fg3, None);
        ay += th + 10.0;
        let mut bx = rx + CAP_PAD_X;
        bx += b.labelled(bx, ay, &t("Deny"), Some("N"), Act::Decide(a.id, "deny"), Fill::Quiet(false), v.hover) + 6.0;
        bx += b.labelled(bx, ay, &t("Always allow"), None, Act::Decide(a.id, "always"), Fill::Quiet(false), v.hover) + 6.0;
        b.labelled(bx, ay, &t("Allow once"), Some("Y"), Act::Decide(a.id, "once"), Fill::Accent(false), v.hover);
    }
    if face {
        b.shape(Shape::Face { cx: PAD + FACE_D / 2.0 + 2.0, cy: y + 16.0, d: FACE_D });
    }
    r.h + GAP
}

/// The model picker: a floating capsule under the model button with the
/// providers' chips, then the chosen provider's models (or why there are none).
fn picker(b: &mut Build, v: &View, models: &Models, anchor: Rect) {
    let rtl = b.rtl;
    let x0 = anchor.x;
    let mut y = anchor.y + anchor.h + 10.0;
    let top = y;
    let inner = PICKER_W - 20.0;
    // Chips, wrapped.
    let mut chips = Vec::new();
    let (mut cx, mut cy) = (0.0f32, 0.0f32);
    for (id, name, color) in v.providers {
        let spec = TextSpec::plain(name, Style::Small, 0.0, rtl);
        let (w, _) = b.m.size(&spec);
        let cw = w + 30.0;
        if cx > 0.0 && cx + cw > inner {
            cx = 0.0;
            cy += 32.0;
        }
        chips.push((Rect { x: x0 + 10.0 + cx, y: y + 10.0 + cy, w: cw, h: 26.0 }, *id, spec, *color));
        cx += cw + 6.0;
    }
    let chips_h = cy + 26.0;
    let rows: Vec<(String, String)> = match models {
        Models::List(list) => list.iter().take(PICKER_ROWS).cloned().collect(),
        _ => Vec::new(),
    };
    let status = match models {
        Models::Loading => Some((t("Loading models…"), false)),
        Models::NoKey => Some((t("No API key — add it in Settings."), true)),
        Models::Failed(why) => Some((why.clone(), true)),
        Models::List(_) => None,
    };
    // A status line can wrap (a long reason): the button goes under all of it.
    let status_h = status.as_ref().map_or(0.0, |(line, _)| b.m.size(&TextSpec::plain(line, Style::Small, inner, rtl)).1);
    let list_h = match &status {
        Some((_, settings)) => 6.0 + status_h + if *settings { 8.0 + BUTTON_H } else { 0.0 } + 4.0,
        None => rows.len().max(1) as f32 * ROW_H,
    };
    let r = Rect { x: x0, y: top, w: PICKER_W, h: 10.0 + chips_h + 10.0 + 1.0 + 6.0 + list_h + 8.0 };
    b.shape(Shape::Cap { r, rad: R_CAP, fill: Fill::Glass });
    for (cr, id, spec, color) in chips {
        let on = v.provider == id;
        b.shape(Shape::Cap { r: cr, rad: 13.0, fill: Fill::Chip(color, on || v.hover == Some(&Act::Provider(id))) });
        b.shape(Shape::Cap { r: Rect { x: cr.x + 9.0, y: cr.y + 10.0, w: 6.0, h: 6.0 }, rad: 3.0, fill: Fill::Dot(color) });
        let label = spec.text();
        b.text(spec, cr.x + 20.0, cr.y + 6.0, Ink::Fg1, None);
        b.button(cr, Act::Provider(id), &label);
    }
    y = top + 10.0 + chips_h + 10.0;
    b.shape(Shape::Cap { r: Rect { x: x0 + 10.0, y, w: inner, h: 1.0 }, rad: 0.5, fill: Fill::Line });
    y += 7.0;
    if let Some((line, settings)) = status {
        b.text(TextSpec::plain(&line, Style::Small, inner, rtl), x0 + 12.0, y + 6.0, Ink::Fg3, None);
        if settings {
            b.labelled(x0 + 10.0, y + 6.0 + status_h + 8.0, &t("Open Settings"), None, Act::OpenSettings, Fill::Quiet(false), v.hover);
        }
        return;
    }
    for (id, label) in rows {
        let row = Rect { x: x0 + 6.0, y, w: PICKER_W - 12.0, h: ROW_H - 2.0 };
        let act = Act::Model(id.clone());
        let on = id == v.current_model;
        if on || v.hover == Some(&act) {
            b.shape(Shape::Cap { r: row, rad: 9.0, fill: Fill::Quiet(on) });
        }
        b.text(TextSpec::plain(&label, if on { Style::SmallBold } else { Style::Small }, inner - 30.0, rtl), row.x + 8.0, row.y + 6.0, Ink::Fg1, None);
        if on {
            b.text(TextSpec::plain("\u{E73E}", Style::Icon, 0.0, false), row.x + row.w - 24.0, row.y + 6.0, Ink::Fg1, None);
        }
        b.button(row, act, &label);
        y += ROW_H;
    }
}

/// What is under (x, y): a button, else a link in an answer.
pub fn hit(f: &Frame, m: &mut dyn Measure, x: f32, y: f32) -> Option<Act> {
    // The picker is drawn last: its buttons win.
    if let Some((_, a)) = f.buttons.iter().rev().find(|(r, _)| r.contains(x, y)) {
        return Some(a.clone());
    }
    for &i in &f.links {
        let p = &f.texts[i];
        let (w, h) = m.size(&p.spec);
        if (Rect { x: p.x, y: p.y, w, h }).contains(x, y) && p.clip.contains(x, y) {
            return m.link_at(&p.spec, x - p.x, y - p.y).map(Act::Link);
        }
    }
    None
}

/// The scroll that keeps the conversation's end in view, and the farthest it goes.
pub fn max_scroll(content_h: f32) -> f32 {
    (content_h - log().h).max(0.0)
}

#[cfg(test)]
pub mod tests {
    use super::super::model::{Ask, Message};
    use super::*;

    /// A stand-in for DirectWrite: 7 px a character (Mono 7.2), lines of `line()`, wrapped by characters.
    pub struct Fake;

    impl Fake {
        fn cw(s: Style) -> f32 {
            if s == Style::Mono {
                7.2
            } else {
                s.px() * 0.54
            }
        }
        fn lines(t: &TextSpec) -> Vec<String> {
            let per = if t.max_w == 0 { usize::MAX } else { ((t.max_w as f32 / Self::cw(t.style)) as usize).max(1) };
            let mut out = Vec::new();
            for line in t.text().split('\n') {
                let chars: Vec<char> = line.chars().collect();
                if chars.is_empty() {
                    out.push(String::new());
                }
                for c in chars.chunks(per.min(chars.len().max(1))) {
                    out.push(c.iter().collect());
                }
            }
            out
        }
    }

    impl Measure for Fake {
        fn size(&mut self, t: &TextSpec) -> (f32, f32) {
            let lines = Self::lines(t);
            let w = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * Self::cw(t.style);
            (w, lines.len() as f32 * t.style.line())
        }
        fn end(&mut self, t: &TextSpec) -> (f32, f32) {
            let lines = Self::lines(t);
            let n = lines.len().max(1);
            (lines.last().map_or(0, |l| l.chars().count()) as f32 * Self::cw(t.style), (n - 1) as f32 * t.style.line())
        }
        fn link_at(&mut self, t: &TextSpec, x: f32, _y: f32) -> Option<String> {
            let at = (x / Self::cw(t.style)) as usize;
            let mut i = 0;
            for r in &t.runs {
                let n = r.text.chars().count();
                if at < i + n {
                    return r.link.clone();
                }
                i += n;
            }
            None
        }
    }

    pub fn view<'a>(chat: &'a Chat, rtl: bool, scroll: &'a HashMap<usize, f32>, providers: &'a [(&'static str, String, u32)]) -> View<'a> {
        View { chat, rtl, model: ("claude-opus-5", 0xE07950), providers, provider: "anthropic", current_model: "claude-opus-5", scroll: 0.0, code_scroll: scroll, hover: None, motion: true }
    }

    fn caps(f: &Frame, fill: Fill) -> Vec<Rect> {
        f.shapes.iter().filter_map(|(s, _)| match s {
            Shape::Cap { r, fill: x, .. } if *x == fill => Some(*r),
            _ => None,
        }).collect()
    }

    fn faces(f: &Frame) -> Vec<f32> {
        f.shapes.iter().filter_map(|(s, _)| if let Shape::Face { cy, .. } = s { Some(*cy) } else { None }).collect()
    }

    #[test]
    fn the_empty_chat_asks_what_he_can_do_and_offers_two_things_to_try() {
        let chat = Chat::default();
        let none = HashMap::new();
        let f = frame(&view(&chat, false, &none, &[]), &mut Fake);
        assert!(f.texts.iter().any(|p| p.spec.text() == "What can I do for you?"));
        let suggest: Vec<_> = f.buttons.iter().filter(|(_, a)| matches!(a, Act::Suggest(_))).collect();
        assert_eq!(suggest.len(), 2);
        assert_eq!(faces(&f).len(), 1, "his face in the empty capsule");
        let (r, _) = suggest[0];
        assert_eq!(hit(&f, &mut Fake, r.x + 2.0, r.y + 2.0), Some(Act::Suggest(0)));
    }

    #[test]
    fn yours_sit_on_the_far_side_in_the_accent_his_on_the_near_side_with_his_face_by_the_latest() {
        let mut chat = Chat::default();
        chat.messages = vec![Message::mine("Hi"), Message::reply("Hello **there**."), Message::mine("And?"), Message::reply("That's all.")];
        let none = HashMap::new();
        let f = frame(&view(&chat, false, &none, &[]), &mut Fake);
        let mine = caps(&f, Fill::Mine);
        assert_eq!(mine.len(), 2);
        assert!((mine[0].x + mine[0].w - (W - PAD)).abs() < 0.5, "yours end at the right edge");
        let glass: Vec<Rect> = caps(&f, Fill::Glass).into_iter().filter(|r| r.y > log().y && r.y < bar().y - 1.0).collect();
        assert!(glass.iter().all(|r| (r.x - reply_x().0).abs() < 0.5), "his start beside his face");
        let fy = faces(&f);
        assert_eq!(fy.len(), 1, "one face, by the latest reply");
        assert!(fy[0] > glass[1].y && fy[0] < glass[1].y + glass[1].h);
        assert!(f.texts.iter().any(|p| p.spec.runs.iter().any(|r| r.bold && r.text == "there")));
        // Right to left: mirrored.
        let r = frame(&view(&chat, true, &none, &[]), &mut Fake);
        let mine_rtl = caps(&r, Fill::Mine);
        assert!((mine_rtl[0].x - PAD).abs() < 0.5, "yours on the left in Arabic");
        assert!(r.texts.iter().filter(|p| p.spec.style == Style::Body).all(|p| p.spec.rtl));
    }

    #[test]
    fn a_streaming_answer_has_the_accent_caret_and_the_dots_come_first() {
        let mut chat = Chat::default();
        chat.submit("hi");
        let none = HashMap::new();
        let f = frame(&view(&chat, false, &none, &[]), &mut Fake);
        assert_eq!(caps(&f, Fill::Typing).len(), 3, "the dots until text arrives");
        assert!(f.nodes.iter().any(|n| matches!(n, Node::Text(t, _) if t == "Thinking…")));
        assert!(f.buttons.iter().any(|(_, a)| *a == Act::Send), "Send is Stop now");
        chat.delta("Hello wor");
        let f = frame(&view(&chat, false, &none, &[]), &mut Fake);
        assert!(caps(&f, Fill::Typing).is_empty());
        let caret = caps(&f, Fill::Caret);
        assert_eq!(caret.len(), 1);
        let text = f.texts.iter().find(|p| p.spec.text() == "Hello wor").unwrap();
        assert!((caret[0].x - (text.x + 9.0 * Style::Body.px() * 0.54 + 1.0)).abs() < 0.5, "after the newest word");
        chat.finish(Ok(("Hello world.".into(), None)));
        let f = frame(&view(&chat, false, &none, &[]), &mut Fake);
        assert!(caps(&f, Fill::Caret).is_empty());
    }

    #[test]
    fn an_error_is_a_red_capsule_with_fix_in_settings_and_a_question_has_its_buttons() {
        let mut chat = Chat::default();
        chat.submit("q");
        chat.finish(Err("No API key for Anthropic.\nmore".into()));
        chat.submit("open notepad");
        chat.finish(Ok(("I can open it.".into(), Some(Ask { id: 4, tool: "open_app(notepad)".into(), label: "Open Notepad".into() }))));
        let none = HashMap::new();
        let f = frame(&view(&chat, false, &none, &[]), &mut Fake);
        assert_eq!(caps(&f, Fill::Error).len(), 1);
        assert!(f.texts.iter().any(|p| p.spec.text() == "No API key for Anthropic."), "its first line");
        let acts: Vec<Act> = f.buttons.iter().map(|b| b.1.clone()).collect();
        assert!(acts.contains(&Act::Fix));
        let order: Vec<&Act> = acts.iter().filter(|a| matches!(a, Act::Decide(..))).collect();
        assert_eq!(order, vec![&Act::Decide(4, "deny"), &Act::Decide(4, "always"), &Act::Decide(4, "once")]);
        assert!(f.texts.iter().any(|p| p.spec.text() == "N") && f.texts.iter().any(|p| p.spec.text() == "Y"), "the keys show");
        assert!(f.nodes.iter().any(|n| matches!(n, Node::Button(l, _, Act::Decide(4, "once")) if l == "Allow once")));
    }

    #[test]
    fn code_blocks_have_a_header_with_copy_and_scroll_sideways_inside_their_capsule() {
        let mut chat = Chat::default();
        let long = "x".repeat(200);
        chat.messages = vec![Message::reply(&format!("Run:\n```rust\nfn main() {{ {long} }}\n```\nThen `cargo run`, see [docs](https://doc.rust-lang.org)."))];
        let mut scroll = HashMap::new();
        let f = frame(&view(&chat, false, &scroll, &[]), &mut Fake);
        assert_eq!(f.code.len(), 1);
        let c = &f.code[0];
        assert!(c.inner_w > c.view.w, "wider than its capsule");
        assert!(f.buttons.iter().any(|(_, a)| *a == Act::Copy(0)));
        assert!(f.texts.iter().any(|p| p.spec.text() == "rust"), "the header row names it");
        let body = f.texts.iter().find(|p| p.spec.style == Style::Mono && p.spec.text().starts_with("fn main")).unwrap();
        assert_eq!(body.clip, c.view, "cut to its body");
        scroll.insert(0, 50.0);
        let g = frame(&view(&chat, false, &scroll, &[]), &mut Fake);
        let moved = g.texts.iter().find(|p| p.spec.style == Style::Mono && p.spec.text().starts_with("fn main")).unwrap();
        assert!((body.x - moved.x - 50.0).abs() < 0.01, "scrolled sideways");
        scroll.insert(0, 1e6);
        let h = frame(&view(&chat, false, &scroll, &[]), &mut Fake);
        let end = h.texts.iter().find(|p| p.spec.style == Style::Mono && p.spec.text().starts_with("fn main")).unwrap();
        assert!((c.view.x - end.x - (c.inner_w - c.view.w)).abs() < 0.01, "no further than its end");
        // The link in the line after it opens; inline code is a run of its own.
        let li = f.links[0];
        let p = &f.texts[li];
        let at = p.spec.text().find("docs").unwrap() as f32 * Style::Body.px() * 0.54 + 2.0;
        assert_eq!(hit(&f, &mut Fake, p.x + at, p.y + 3.0), Some(Act::Link("https://doc.rust-lang.org/".into())));
        assert!(p.spec.runs.iter().any(|r| r.code && r.text == "cargo run"));
    }

    #[test]
    fn the_picker_floats_under_the_model_button_with_chips_then_models() {
        let mut chat = Chat::default();
        let none = HashMap::new();
        let providers = vec![("anthropic", "Anthropic".to_string(), 0xE07950), ("openai", "OpenAI".to_string(), 0x10A37F)];
        chat.picker = Some(Models::Loading);
        let f = frame(&view(&chat, false, &none, &providers), &mut Fake);
        assert!(f.texts.iter().any(|p| p.spec.text() == "Loading models…"));
        chat.picker = Some(Models::Failed("No local model yet: download one in Settings, Models, then pick it here in the chat.".into()));
        let f = frame(&view(&chat, false, &none, &providers), &mut Fake);
        let open = f.buttons.iter().find(|(_, a)| *a == Act::OpenSettings).unwrap().0;
        let line = f.texts.iter().find(|p| p.spec.text().starts_with("No local model")).unwrap();
        let (_, lh) = Fake.size(&line.spec);
        assert!(lh > Style::Small.line(), "the reason wraps");
        assert!(open.y >= line.y + lh, "the button sits under the whole reason");
        let panel = f.shapes.iter().filter_map(|(s, _)| if let Shape::Cap { r, fill: Fill::Glass, .. } = s { Some(*r) } else { None }).last().unwrap();
        assert!(open.y + open.h <= panel.y + panel.h, "inside the picker");
        chat.picker = Some(Models::List(vec![("claude-opus-5".into(), "Claude Opus 5".into()), ("claude-haiku".into(), "Claude Haiku".into())]));
        let f = frame(&view(&chat, false, &none, &providers), &mut Fake);
        let model = f.buttons.iter().find(|(_, a)| *a == Act::Model("claude-haiku".into())).unwrap().0;
        let chip = f.buttons.iter().find(|(_, a)| *a == Act::Provider("openai")).unwrap().0;
        assert!(chip.y < model.y, "chips first");
        assert!(model.y > header().y + header().h, "under the header");
        assert_eq!(hit(&f, &mut Fake, model.x + 4.0, model.y + 4.0), Some(Act::Model("claude-haiku".into())));
        assert!(f.texts.iter().any(|p| p.spec.text() == "\u{E73E}"), "the current one is ticked");
    }

    #[test]
    fn a_long_chat_scrolls_and_nothing_spills_out_of_its_area() {
        let mut chat = Chat::default();
        for i in 0..40 {
            chat.messages.push(Message::mine(&format!("question {i}")));
            chat.messages.push(Message::reply(&format!("answer {i}")));
        }
        let none = HashMap::new();
        let mut v = view(&chat, false, &none, &[]);
        let f = frame(&v, &mut Fake);
        let max = max_scroll(f.content_h);
        assert!(max > 1000.0);
        v.scroll = max;
        let f = frame(&v, &mut Fake);
        assert!(f.texts.iter().any(|p| p.spec.text() == "answer 39"), "the end is in view");
        assert!(!f.texts.iter().any(|p| p.spec.text() == "answer 0"), "the start is out of view");
        let log = log();
        for (s, clip) in &f.shapes {
            if let (Shape::Cap { r, .. }, Some(c)) = (s, clip) {
                if *c == log {
                    assert!(intersect(*r, log).is_some());
                }
            }
        }
        for (r, _) in &f.regions {
            assert!(r.y >= 0.0 && r.y + r.h <= H + 0.01);
        }
    }

    fn on_call(state: crate::native_island::call::voice::CallState, text: &str, speaking: bool) -> Chat {
        let mut chat = Chat::default();
        chat.messages = vec![Message::mine("Can you change the app live?"), Message::reply("I can't do that yet.")];
        chat.call = crate::native_island::call::CallBar { state: Some(state), text: text.into(), level: 0.5, secs: 61, speaking, ..Default::default() };
        chat
    }

    fn acts(f: &Frame) -> Vec<Act> {
        f.buttons.iter().map(|(_, a)| a.clone()).collect()
    }

    // The web fixes (docs/ui/capsules/call/): the pill in the top bar in the model
    // chip's place, the words heard only in the call bar, messages under the floating bar.
    #[test]
    fn on_a_call_its_pill_takes_the_model_chips_place_and_the_call_bar_floats_above_the_field() {
        use crate::native_island::call::voice::CallState;
        let scroll = HashMap::new();
        let chat = on_call(CallState::Listening, "mainly some simple changes", false);
        let f = frame(&view(&chat, false, &scroll, &[]), &mut Fake);
        let a = acts(&f);
        assert!(!a.contains(&Act::ModelButton), "no model chip on a call");
        assert!(f.nodes.iter().any(|n| matches!(n, Node::Text(t, _) if t == "Talking with Groovy 1:01")));
        assert_eq!(caps(&f, Fill::CallPill).len(), 1);
        let pill = caps(&f, Fill::CallPill)[0];
        assert!(pill.y < log().y, "the pill is in the top bar");
        for act in [Act::EndCall, Act::Mute, Act::Call] {
            assert!(a.contains(&act), "{act:?}");
        }
        assert!(!a.contains(&Act::Dictate), "no dictation on a call");
        assert!(!a.contains(&Act::Interrupt), "Stop talking only while he speaks");
        // The words heard are in the call bar, quoted, and only there.
        let heard: Vec<_> = f.texts.iter().filter(|p| p.spec.text().contains("mainly some simple changes")).collect();
        assert_eq!(heard.len(), 1);
        let bar = call_bar();
        assert!(heard[0].y >= bar.y && heard[0].y < bar.y + bar.h);
        assert!(heard[0].spec.text().starts_with('\u{201C}'));
        // It floats over the conversation's end, above the input; the latest can scroll clear of it.
        assert!(bar.y + bar.h <= super::bar().y && bar.y > log().y);
        let off = frame(&view(&Chat { call: Default::default(), ..chat.clone() }, false, &scroll, &[]), &mut Fake);
        assert!((f.content_h - off.content_h - (bar.h + GAP)).abs() < 0.01);
        // No dark panel: the bar is a glass capsule like the others.
        assert!(caps(&f, Fill::Glass).contains(&bar));
    }

    #[test]
    fn speaking_shows_stop_talking_a_failed_stage_its_fix_and_arabic_mirrors_it() {
        use crate::native_island::call::voice::{CallState, Fix};
        let scroll = HashMap::new();
        let f = frame(&view(&on_call(CallState::Speaking, "Speaking\u{2026}", true), false, &scroll, &[]), &mut Fake);
        assert!(acts(&f).contains(&Act::Interrupt));
        let mut failed = on_call(CallState::Error, "Calls need the speech model.", false);
        failed.call.fix = Some(Fix::Speech);
        let f = frame(&view(&failed, false, &scroll, &[]), &mut Fake);
        assert!(acts(&f).contains(&Act::CallFix));
        assert!(f.nodes.iter().any(|n| matches!(n, Node::Button(t, _, Act::CallFix) if t == "Download speech model")));
        // Right to left: End is at the near (left) end, the pill at the right.
        let ltr = frame(&view(&on_call(CallState::Listening, "x", false), false, &scroll, &[]), &mut Fake);
        let rtl = frame(&view(&on_call(CallState::Listening, "x", false), true, &scroll, &[]), &mut Fake);
        let end = |f: &Frame| f.buttons.iter().find(|(_, a)| *a == Act::EndCall).unwrap().0;
        assert!((end(&ltr).x + end(&ltr).w / 2.0 + end(&rtl).x + end(&rtl).w / 2.0 - W).abs() < 0.01);
        let p = caps(&rtl, Fill::CallPill)[0];
        assert!(p.x + p.w / 2.0 > W / 2.0 && p.x + p.w > W - PAD - 7.0, "the pill starts at the right");
    }

    #[test]
    fn off_a_call_the_bar_has_dictate_and_call_and_every_button_has_a_name() {
        let scroll = HashMap::new();
        let mut chat = Chat::default();
        let f = frame(&view(&chat, false, &scroll, &[]), &mut Fake);
        assert!(acts(&f).contains(&Act::Dictate) && acts(&f).contains(&Act::Call));
        assert!(caps(&f, Fill::CallPill).is_empty());
        let named = |f: &Frame, act: Act| f.nodes.iter().find_map(|n| if let Node::Button(t, _, a) = n { (*a == act).then(|| t.clone()) } else { None });
        assert_eq!(named(&f, Act::Dictate).as_deref(), Some("Dictate"));
        assert_eq!(named(&f, Act::Call).as_deref(), Some("Call"));
        chat.call.dictating = true;
        let f = frame(&view(&chat, false, &scroll, &[]), &mut Fake);
        assert_eq!(named(&f, Act::Dictate).as_deref(), Some("Stop dictating"));
        // The field leaves room for both buttons.
        assert!(field().x + field().w <= dictate_button().x);
        // Animations off: the bands stand still whatever the level.
        let c = on_call(crate::native_island::call::voice::CallState::Listening, "x", false);
        let still = View { motion: false, ..view(&c, false, &scroll, &[]) };
        let a = frame(&still, &mut Fake);
        let mut c2 = c.clone();
        c2.call.level = 1.0;
        let b = frame(&View { motion: false, ..view(&c2, false, &scroll, &[]) }, &mut Fake);
        assert_eq!(caps(&a, Fill::Green(false)), caps(&b, Fill::Green(false)));
    }
}
