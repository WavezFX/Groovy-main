// A sheet: one capsule hanging off the native pill (Rust UI stage 4) for what
// asks for the user outside the chat — an agent's permission request or
// question (approval.rs), a notice with its button (flow/live.rs), the drop
// panel and what follows a drop. What it says, where everything goes, how it
// is drawn and what a screen reader finds. Pure: the window is win.rs.
//
// The capsule look of the web cards (views.ts buildApproval / buildQuestion,
// upload.ts, the island's notice card): a glass capsule, a dot in the card's
// tint, the who line, the text, a row of buttons at the end (Arabic mirrors
// it). Nothing moves: no frame is drawn but on a change or the cursor.

use accesskit::{Action, Node, NodeId, Rect as AkRect, Role, TreeId, TreeInfo, TreeUpdate};

use super::approval::Pending;
use crate::i18n::{t, tf};
use crate::native_island::draw::{Canvas, Mask, Rect, Rgba};
use crate::native_island::home::paint::{Font, Look, Text};

pub const W: f32 = 340.0;
const PAD: f32 = 14.0;
const R_PANEL: f32 = 20.0;
const BUTTON_H: f32 = 28.0;
const GAP: f32 = 8.0;
const CLOSE: f32 = 22.0;
const CODE_H: f32 = 28.0;

const FG1: Rgba = Rgba::rgb8(0xf5, 0xf6, 0xf8, 1.0);
const FG2: Rgba = Rgba::rgb8(0xd5, 0xd8, 0xdd, 1.0);
const FG3: Rgba = Rgba::rgb8(0xb8, 0xbd, 0xc5, 1.0);
const FG4: Rgba = Rgba::rgb8(0x8e, 0x93, 0x9c, 1.0);
/// The web cards' tints (tokens.css --amber, --cyan).
pub const AMBER: Rgba = Rgba::rgb8(0xf5, 0xa5, 0x24, 1.0);
pub const CYAN: Rgba = Rgba::rgb8(0x22, 0xd3, 0xee, 1.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Approval,
    Question,
    Notice,
    /// Files dragged over the pill: "Drop your files here".
    Drop,
    /// A dropped file being copied into the inbox.
    Uploading,
    /// "… is ready. What do you want to do with it?"
    Choose,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Primary,
    Plain,
    /// A quiet text button at the start of the row ("Answer in terminal").
    Link,
    /// The ✕ in the top corner.
    Close,
}

/// What a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Allow,
    Deny,
    /// An option of the question on screen.
    Pick(usize),
    Done,
    Terminal,
    /// The notice's own button.
    Notice,
    Dismiss,
    Ask,
    Cancel,
    /// One of an ask sheet's own buttons (mod.rs's `ask`).
    Choice(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub label: String,
    pub tone: Tone,
    pub act: Act,
    /// Its key, when the sheet has the keyboard (Y / N).
    pub key: Option<char>,
}

fn button(label: String, tone: Tone, act: Act) -> Button {
    Button { label, tone, act, key: None }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub kind: Kind,
    pub tint: Rgba,
    /// The bold name at the start of the who line (an agent, a file).
    pub who: String,
    /// What follows it ("needs permission").
    pub label: String,
    pub body: String,
    /// The body is what an approval authorises: in a code box, one line.
    pub mono: bool,
    pub chips: Vec<String>,
    /// The drop panel's dashed frame (lit while files are over it).
    pub dashed: bool,
    pub buttons: Vec<Button>,
}

impl Sheet {
    fn new(kind: Kind, tint: Rgba) -> Sheet {
        Sheet { kind, tint, who: String::new(), label: String::new(), body: String::new(), mono: false, chips: Vec::new(), dashed: false, buttons: Vec::new() }
    }

    /// What a screen reader says for the sheet itself.
    pub fn spoken(&self) -> String {
        let head = [self.who.trim(), self.label.trim()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ");
        let mut parts: Vec<String> = [head, self.body.clone()].into_iter().filter(|s| !s.is_empty()).collect();
        if !self.chips.is_empty() {
            parts.push(self.chips.join(", "));
        }
        parts.join(": ")
    }
}

/// The name an agent's card shows (island/agents.ts KNOWN_AGENTS; Claude Code: the session's folder).
pub fn agent_name(pill: &str, cwd_folder: &str) -> String {
    let known = [
        ("agent_codex", "Codex"),
        ("agent_copilot", "Copilot CLI"),
        ("agent_muse", "Muse Code"),
    ];
    if let Some((_, n)) = known.iter().find(|(id, _)| *id == pill) {
        return n.to_string();
    }
    if cwd_folder.is_empty() { "Claude Code".into() } else { cwd_folder.to_string() }
}

/// An agent's permission request (views.ts buildApproval): Deny N, Allow Y.
pub fn approval(p: &Pending, name: &str) -> Sheet {
    if let Some(qs) = &p.questions {
        let q = &qs[p.index.min(qs.len() - 1)];
        let mut s = Sheet::new(Kind::Question, CYAN);
        s.who = name.to_string();
        s.label = if qs.len() > 1 { tf("is asking ({index} of {total})", &[("index", &(p.index + 1).to_string()), ("total", &qs.len().to_string())]) } else { t("is asking") };
        s.body = q.question.clone();
        for (i, (label, _)) in q.options.iter().enumerate() {
            s.buttons.push(button(label.clone(), if p.picked.contains(&i) { Tone::Primary } else { Tone::Plain }, Act::Pick(i)));
        }
        if q.multi {
            s.buttons.push(button(t("Done"), Tone::Primary, Act::Done));
        }
        s.buttons.push(button(t("Answer in terminal"), Tone::Link, Act::Terminal));
        return s;
    }
    let mut s = Sheet::new(Kind::Approval, AMBER);
    s.who = name.to_string();
    s.label = t("needs permission");
    s.body = if p.command.is_empty() { p.tool.clone() } else { p.command.clone() };
    s.mono = true;
    s.buttons = vec![Button { key: Some('N'), ..button(t("Deny"), Tone::Plain, Act::Deny) }, Button { key: Some('Y'), ..button(t("Allow"), Tone::Primary, Act::Allow) }];
    s
}

/// A notice with its button (flow/live.rs Notice), and its ✕.
pub fn notice(text: &str, tint: Rgba, action: Option<&str>) -> Sheet {
    let mut s = Sheet::new(Kind::Notice, tint);
    s.body = text.to_string();
    s.buttons = vec![button(t("Dismiss"), Tone::Close, Act::Dismiss)];
    if let Some(a) = action.filter(|a| !a.is_empty()) {
        s.buttons.push(button(a.to_string(), Tone::Primary, Act::Notice));
    }
    s
}

/// Stage 6: something for the user outside the chat (a reminder come due, may he look at the
/// screen, a new mail, an agent's notification or task): the notice's look with a who line,
/// its ✕ and its own buttons (`primary`: the accent one), each `Act::Choice(i)`.
pub fn ask(tint: Rgba, who: &str, label: &str, body: &str, buttons: &[(String, bool)]) -> Sheet {
    let mut s = Sheet::new(Kind::Notice, tint);
    s.who = who.to_string();
    s.label = label.to_string();
    s.body = body.to_string();
    s.buttons = vec![button(t("Dismiss"), Tone::Close, Act::Dismiss)];
    for (i, (label, primary)) in buttons.iter().enumerate() {
        s.buttons.push(button(label.clone(), if *primary { Tone::Primary } else { Tone::Plain }, Act::Choice(i)));
    }
    s
}

/// The drop panel (upload.ts buildUpload).
pub fn drop_panel(over: bool, accent: Rgba) -> Sheet {
    let mut s = Sheet::new(Kind::Drop, accent);
    s.body = t("Drop your files here");
    s.chips = ["PDF", "Images", "Code", "Docs"].iter().map(|c| t(c)).collect();
    s.dashed = over;
    s
}

pub fn uploading(name: &str, accent: Rgba) -> Sheet {
    let mut s = Sheet::new(Kind::Uploading, accent);
    s.body = tf("Uploading {name}", &[("name", name)]);
    s
}

/// What to do with a dropped file (upload.ts buildChoose): Cancel, Ask a question.
pub fn choose(name: &str, accent: Rgba) -> Sheet {
    let mut s = Sheet::new(Kind::Choose, accent);
    s.who = name.to_string();
    s.label = t(" is ready.").trim().to_string();
    s.body = t("What do you want to do with it?");
    s.buttons = vec![button(t("Cancel"), Tone::Plain, Act::Cancel), button(t("Ask a question"), Tone::Primary, Act::Ask)];
    s
}

// ── Layout ───────────────────────────────────────────────────────────────────

/// Where everything goes (logical px, the sheet's top left at 0, 0).
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub h: f32,
    /// The who line's baseline box.
    pub head: Option<Rect>,
    /// The body's lines and their boxes.
    pub lines: Vec<(String, Rect)>,
    pub body_font: Font,
    pub code: Option<Rect>,
    pub chips: Vec<Rect>,
    /// Each button's box, in `Sheet::buttons` order.
    pub buttons: Vec<Rect>,
}

fn width(text: &mut dyn Text, s: &str, f: Font, k: f32) -> f32 {
    text.run(s, f, 0, false).w as f32 / k
}

/// `s` broken at spaces into at most `max` lines of `room` px (the last one cut by the text's ellipsis).
pub fn wrap(text: &mut dyn Text, s: &str, f: Font, room: f32, max: usize, k: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let next = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if cur.is_empty() || width(text, &next, f, k) <= room {
            cur = next;
        } else {
            lines.push(std::mem::replace(&mut cur, word.to_string()));
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.len() > max {
        let rest = lines.split_off(max - 1).join(" ");
        lines.push(rest);
    }
    lines
}

fn mirror(r: Rect, rtl: bool) -> Rect {
    if rtl { Rect { x: W - r.x - r.w, ..r } } else { r }
}

pub fn layout(s: &Sheet, text: &mut dyn Text, k: f32, rtl: bool) -> Frame {
    let inner = W - 2.0 * PAD;
    let close = s.buttons.iter().any(|b| b.tone == Tone::Close);
    let mut y = PAD;
    let head = (!s.who.is_empty() || !s.label.is_empty()).then(|| {
        // Clear of the ✕ in the top corner.
        let r = Rect { x: PAD, y, w: inner - if close { CLOSE + 8.0 } else { 0.0 }, h: 18.0 };
        y += 18.0 + 6.0;
        r
    });
    let body_font = match s.kind {
        Kind::Question | Kind::Drop => Font::Big,
        Kind::Choose => Font::Detail,
        _ => Font::Title,
    };
    let mut code = None;
    let mut lines = Vec::new();
    if s.mono {
        let r = Rect { x: PAD, y, w: inner, h: CODE_H };
        code = Some(mirror(r, rtl));
        lines.push((s.body.clone(), mirror(Rect { x: PAD + 10.0, y: y + (CODE_H - body_font_line(Font::Mono)) / 2.0, w: inner - 20.0, h: body_font_line(Font::Mono) }, rtl)));
        y += CODE_H + 10.0;
    } else if !s.body.is_empty() {
        // A notice's dot before its text, its ✕ after it.
        let (x0, room) = match s.kind {
            Kind::Notice => (PAD + 16.0, inner - 16.0 - if close { CLOSE + 8.0 } else { 0.0 }),
            _ => (PAD, inner),
        };
        let lh = body_font.line();
        let max = if s.kind == Kind::Question { 3 } else { 2 };
        let ls = wrap(text, &s.body, body_font, room, max, k);
        let centred = s.kind == Kind::Drop;
        for l in ls {
            let w = if centred { width(text, &l, body_font, k).min(room) } else { room };
            let x = if centred { (W - w) / 2.0 } else { x0 };
            lines.push((l, mirror(Rect { x, y, w, h: lh }, rtl)));
            y += lh;
        }
        y += 10.0;
    }
    let mut chips = Vec::new();
    if !s.chips.is_empty() {
        let ws: Vec<f32> = s.chips.iter().map(|c| width(text, c, Font::Sub, k) + 16.0).collect();
        let total: f32 = ws.iter().sum::<f32>() + GAP * (ws.len() as f32 - 1.0);
        let mut x = (W - total) / 2.0;
        for w in ws {
            chips.push(mirror(Rect { x, y, w, h: 22.0 }, rtl));
            x += w + GAP;
        }
        y += 22.0 + 10.0;
    }
    // The buttons: the ✕ in the top corner; links at the row's start; the rest at its end, wrapping.
    let mut buttons = vec![Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }; s.buttons.len()];
    let mut row: Vec<(usize, f32)> = Vec::new();
    let mut rows: Vec<Vec<(usize, f32)>> = Vec::new();
    let mut used = 0.0;
    let links: f32 = s.buttons.iter().filter(|b| b.tone == Tone::Link).map(|b| width(text, &b.label, Font::Button, k) + 8.0 + GAP).sum();
    for (i, b) in s.buttons.iter().enumerate() {
        match b.tone {
            Tone::Close => buttons[i] = mirror(Rect { x: W - PAD - CLOSE + 4.0, y: PAD - 4.0, w: CLOSE, h: CLOSE }, rtl),
            Tone::Link => {}
            _ => {
                let w = (width(text, &b.label, Font::Button, k) + 24.0).min(inner);
                if !row.is_empty() && used + GAP + w > inner {
                    rows.push(std::mem::take(&mut row));
                    used = 0.0;
                }
                used += if row.is_empty() { w } else { GAP + w };
                row.push((i, w));
            }
        }
    }
    if !row.is_empty() {
        rows.push(row);
    }
    // The links share the last row, when there is room beside its buttons.
    let last_used = rows.last().map_or(0.0, |r| r.iter().map(|(_, w)| *w).sum::<f32>() + GAP * (r.len() as f32 - 1.0));
    let links_own_row = links > 0.0 && last_used + links > inner;
    let n = rows.len();
    for (ri, r) in rows.iter().enumerate() {
        let total: f32 = r.iter().map(|(_, w)| *w).sum::<f32>() + GAP * (r.len() as f32 - 1.0);
        let mut x = PAD + inner - total;
        for (i, w) in r {
            buttons[*i] = mirror(Rect { x, y, w: *w, h: BUTTON_H }, rtl);
            x += w + GAP;
        }
        if ri + 1 < n || links_own_row {
            y += BUTTON_H + 6.0;
        }
    }
    if links > 0.0 || !rows.is_empty() {
        let mut x = PAD;
        for (i, b) in s.buttons.iter().enumerate().filter(|(_, b)| b.tone == Tone::Link) {
            let w = width(text, &b.label, Font::Button, k) + 8.0;
            buttons[i] = mirror(Rect { x, y, w, h: BUTTON_H }, rtl);
            x += w + GAP;
        }
        y += BUTTON_H + PAD;
    } else {
        y += PAD - 10.0;
    }
    Frame { h: y.ceil().max(56.0), head, lines, body_font, code, chips, buttons }
}

fn body_font_line(f: Font) -> f32 {
    f.line()
}

/// The panel (the window's region).
pub fn panel(f: &Frame) -> Rect {
    Rect { x: 0.0, y: 0.0, w: W, h: f.h }
}

/// The button under (x, y) (logical px).
pub fn hit(f: &Frame, x: f32, y: f32) -> Option<usize> {
    f.buttons.iter().position(|r| r.w > 0.0 && r.contains(x, y))
}

// ── Paint ────────────────────────────────────────────────────────────────────

fn sc(r: Rect, k: f32) -> Rect {
    Rect { x: r.x * k, y: r.y * k, w: r.w * k, h: r.h * k }
}

fn put(c: &mut Canvas, m: &Mask, r: Rect, k: f32, rtl: bool, color: Rgba) {
    let x = if rtl { (r.x + r.w) * k - m.w as f32 } else { r.x * k };
    let y = r.y * k + ((r.h * k) - m.h as f32) / 2.0;
    c.mask(m, x.round() as i32, y.round() as i32, color);
}

fn centred(c: &mut Canvas, m: &Mask, r: Rect, k: f32, color: Rgba) {
    let r = sc(r, k);
    c.mask(m, (r.x + (r.w - m.w as f32) / 2.0).round() as i32, (r.y + (r.h - m.h as f32) / 2.0).round() as i32, color);
}

/// The dashed frame of the drop panel (upload.ts dashedFrame: 6 on, 5 off), straight runs between the corners.
fn dashes(c: &mut Canvas, r: Rect, rad: f32, k: f32, color: Rgba) {
    let (on, off, t): (f32, f32, f32) = (6.0, 5.0, 1.5);
    let mut run = |x0: f32, y0: f32, len: f32, across: bool| {
        let mut p = 0.0;
        while p < len {
            let l = on.min(len - p);
            let d = if across { Rect { x: x0 + p, y: y0, w: l, h: t } } else { Rect { x: x0, y: y0 + p, w: t, h: l } };
            c.rounded_rect(sc(d, k), 0.75 * k, 0.75 * k, color);
            p += on + off;
        }
    };
    run(r.x + rad, r.y, r.w - 2.0 * rad, true);
    run(r.x + rad, r.y + r.h - t, r.w - 2.0 * rad, true);
    run(r.x, r.y + rad, r.h - 2.0 * rad, false);
    run(r.x + r.w - t, r.y + rad, r.h - 2.0 * rad, false);
}

/// Draws the sheet. `hover`: the button under the cursor.
pub fn paint(c: &mut Canvas, s: &Sheet, f: &Frame, look: &Look, k: f32, rtl: bool, hover: Option<usize>, text: &mut dyn Text) {
    c.clip = None;
    c.clear();
    let p = sc(panel(f), k);
    c.squircle(p, R_PANEL * k, R_PANEL * k, look.cap());
    c.squircle_rim(p, R_PANEL * k, R_PANEL * k, look.edge());
    if s.kind == Kind::Drop {
        let inset = Rect { x: 8.0, y: 8.0, w: W - 16.0, h: f.h - 16.0 };
        dashes(c, inset, 14.0, k, if s.dashed { s.tint.alpha(0.9) } else { Rgba(1.0, 1.0, 1.0, 0.28) });
    }
    if let Some(h) = f.head {
        // The dot in the card's tint, the name, then what it does.
        let dot = mirror(Rect { x: h.x, y: h.y + 5.0, w: 8.0, h: 8.0 }, rtl);
        c.squircle(sc(dot, k), 4.0 * k, 4.0 * k, s.tint);
        let mut x = h.x + 14.0;
        if !s.who.is_empty() {
            let m = text.run(&s.who, Font::Title, ((h.w * 0.6) * k) as u32, rtl);
            let w = m.w as f32 / k;
            put(c, &m, mirror(Rect { x, y: h.y, w, h: h.h }, rtl), k, rtl, FG1);
            x += w + 5.0;
        }
        if !s.label.is_empty() {
            let room = (h.x + h.w - x).max(10.0);
            let m = text.run(&s.label, Font::Sub, (room * k) as u32, rtl);
            put(c, &m, mirror(Rect { x, y: h.y, w: m.w as f32 / k, h: h.h }, rtl), k, rtl, FG3);
        }
    }
    if let Some(code) = f.code {
        c.squircle(sc(code, k), 9.0 * k, 9.0 * k, Rgba(0.0, 0.0, 0.0, 0.34));
        c.squircle_rim(sc(code, k), 9.0 * k, 9.0 * k, Rgba(1.0, 1.0, 1.0, 0.07));
    }
    if s.kind == Kind::Notice {
        if let Some((_, first)) = f.lines.first() {
            let dot = mirror(Rect { x: PAD + 2.0, y: first.y + (first.h - 8.0) / 2.0, w: 8.0, h: 8.0 }, rtl);
            c.squircle(sc(dot, k), 4.0 * k, 4.0 * k, s.tint);
        }
    }
    let font = if s.mono { Font::Mono } else { f.body_font };
    let ink = if s.kind == Kind::Choose { FG3 } else { FG1 };
    for (l, r) in &f.lines {
        let m = text.run(l, font, (r.w * k) as u32, rtl);
        put(c, &m, *r, k, rtl, ink);
    }
    for (ch, r) in s.chips.iter().zip(&f.chips) {
        c.squircle(sc(*r, k), 11.0 * k, 11.0 * k, Rgba(1.0, 1.0, 1.0, 0.08));
        let m = text.run(ch, Font::Sub, 0, rtl);
        centred(c, &m, *r, k, FG2);
    }
    for (i, (b, r)) in s.buttons.iter().zip(&f.buttons).enumerate() {
        let on = hover == Some(i);
        match b.tone {
            Tone::Primary => {
                let fill = if on { look.accent.mix(Rgba(1.0, 1.0, 1.0, 1.0), 0.14) } else { look.accent };
                c.squircle(sc(*r, k), 12.0 * k, 12.0 * k, fill);
                let m = text.run(&b.label, Font::Button, (r.w * k) as u32, rtl);
                centred(c, &m, *r, k, Rgba(1.0, 1.0, 1.0, 1.0));
            }
            Tone::Plain => {
                c.squircle(sc(*r, k), 12.0 * k, 12.0 * k, Rgba(1.0, 1.0, 1.0, if on { 0.14 } else { 0.08 }));
                let m = text.run(&b.label, Font::Button, (r.w * k) as u32, rtl);
                centred(c, &m, *r, k, FG1);
            }
            Tone::Link => {
                let m = text.run(&b.label, Font::Button, (r.w * k) as u32, rtl);
                centred(c, &m, *r, k, if on { FG2 } else { FG4 });
            }
            Tone::Close => {
                c.squircle(sc(*r, k), r.w / 2.0 * k, r.h / 2.0 * k, Rgba(1.0, 1.0, 1.0, if on { 0.14 } else { 0.06 }));
                // Segoe MDL2 Assets' ChromeClose.
                let m = text.run("\u{E8BB}", Font::Icon, 0, false);
                let small = Rect { x: r.x + 4.0, y: r.y + 4.0, w: r.w - 8.0, h: r.h - 8.0 };
                centred(c, &m, small, k, if on { FG1 } else { FG3 });
            }
        }
    }
}

// ── What a screen reader finds ───────────────────────────────────────────────

pub const ROOT: NodeId = NodeId(1);
pub const SHEET: NodeId = NodeId(2);

pub fn button_id(i: usize) -> NodeId {
    NodeId(10 + i as u64)
}

/// The button a node stands for.
pub fn target(id: NodeId) -> Option<usize> {
    (10..74).contains(&id.0).then(|| id.0 as usize - 10)
}

fn bounds(r: Rect, k: f32) -> AkRect {
    AkRect { x0: (r.x * k) as f64, y0: (r.y * k) as f64, x1: ((r.x + r.w) * k) as f64, y1: ((r.y + r.h) * k) as f64 }
}

pub fn tree(s: &Sheet, f: &Frame, k: f32) -> TreeUpdate {
    let mut nodes = Vec::new();
    let mut kids = Vec::new();
    for (i, (b, r)) in s.buttons.iter().zip(&f.buttons).enumerate().take(64) {
        let mut n = Node::new(Role::Button);
        n.set_label(b.label.clone());
        n.set_bounds(bounds(*r, k));
        n.add_action(Action::Click);
        if let Some(key) = b.key {
            n.set_keyboard_shortcut(key.to_string());
        }
        if s.kind == Kind::Question && b.tone == Tone::Primary && matches!(b.act, Act::Pick(_)) {
            n.set_toggled(accesskit::Toggled::True);
        }
        nodes.push((button_id(i), n));
        kids.push(button_id(i));
    }
    let mut sheet = Node::new(match s.kind {
        Kind::Approval | Kind::Question => Role::AlertDialog,
        Kind::Notice => Role::Alert,
        _ => Role::Group,
    });
    sheet.set_label(s.spoken());
    sheet.set_bounds(bounds(panel(f), k));
    sheet.set_children(kids);
    nodes.push((SHEET, sheet));
    let mut root = Node::new(Role::Window);
    root.set_label("Groovy".to_string());
    root.set_bounds(bounds(panel(f), k));
    root.set_children(vec![SHEET]);
    nodes.push((ROOT, root));
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus: SHEET }
}

#[cfg(test)]
mod tests {
    use super::super::approval::{Approvals, Effect};
    use super::*;
    use crate::native_island::draw::palette;
    use crate::native_island::home::paint::{accent, Backdrop, BoxText};
    use serde_json::json;

    fn look() -> Look {
        Look { blur: true, backdrop: Backdrop::None, accent: accent("night"), palette: palette("night") }
    }

    fn pending(extra: serde_json::Value) -> Pending {
        let mut a = Approvals::default();
        let mut p = json!({ "hook_event_name": "PermissionRequest", "request_id": "r1", "session_id": "s1", "tool_name": "Bash", "tool_input": { "command": "npm publish --access public" } });
        for (k, v) in extra.as_object().cloned().unwrap_or_default() {
            p[k] = v;
        }
        assert!(a.on_hook(&p, false, 0).contains(&Effect::Show));
        a.pending.unwrap()
    }

    #[test]
    fn an_approval_says_who_asks_what_it_authorises_and_offers_deny_and_allow() {
        let s = approval(&pending(json!({})), &agent_name("integration_claude", "proj"));
        assert_eq!((s.kind, s.who.as_str(), s.label.as_str()), (Kind::Approval, "proj", "needs permission"));
        assert_eq!(s.body, "Bash · npm publish --access public");
        assert!(s.mono);
        assert_eq!(s.buttons.iter().map(|b| (b.act, b.key)).collect::<Vec<_>>(), [(Act::Deny, Some('N')), (Act::Allow, Some('Y'))]);
        assert_eq!(s.spoken(), "proj needs permission: Bash · npm publish --access public");
        assert_eq!(agent_name("agent_codex", "proj"), "Codex");
        assert_eq!(agent_name("integration_claude", ""), "Claude Code");
    }

    #[test]
    fn a_question_offers_its_options_done_for_several_and_the_terminal() {
        let q = json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": [
            { "question": "Which?", "options": [{ "label": "A" }, { "label": "B" }] },
            { "question": "And?", "multiSelect": true, "options": [{ "label": "X" }, { "label": "Y" }] }] } });
        let mut p = pending(q);
        let s = approval(&p, "proj");
        assert_eq!((s.kind, s.body.as_str(), s.label.as_str()), (Kind::Question, "Which?", "is asking (1 of 2)"));
        assert_eq!(s.buttons.iter().map(|b| b.act).collect::<Vec<_>>(), [Act::Pick(0), Act::Pick(1), Act::Terminal]);
        p.index = 1;
        p.picked = vec![1];
        let s = approval(&p, "proj");
        assert_eq!(s.buttons.iter().map(|b| (b.act, b.tone)).collect::<Vec<_>>(), [(Act::Pick(0), Tone::Plain), (Act::Pick(1), Tone::Primary), (Act::Done, Tone::Primary), (Act::Terminal, Tone::Link)]);
    }

    #[test]
    fn the_buttons_sit_at_the_end_inside_the_capsule_and_arabic_mirrors_them() {
        let s = approval(&pending(json!({})), "proj");
        let mut text = BoxText { scale: 1.0 };
        let f = layout(&s, &mut text, 1.0, false);
        let p = panel(&f);
        for r in &f.buttons {
            assert!(p.contains(r.x, r.y) && p.contains(r.x + r.w - 1.0, r.y + r.h - 1.0), "{r:?} inside");
        }
        let (deny, allow) = (f.buttons[0], f.buttons[1]);
        assert!(deny.x < allow.x && (allow.x + allow.w - (W - PAD)).abs() < 0.01, "Allow last, at the end");
        assert_eq!(hit(&f, allow.x + 2.0, allow.y + 2.0), Some(1));
        assert_eq!(hit(&f, 3.0, 3.0), None);
        let r = layout(&s, &mut text, 1.0, true);
        assert!((r.buttons[1].x - PAD).abs() < 0.01, "Arabic: Allow at the left end");
        assert!(r.buttons[0].x > r.buttons[1].x);
        assert_eq!(r.h, f.h);
    }

    #[test]
    fn many_options_wrap_and_the_terminal_link_stays_inside() {
        let opts: Vec<serde_json::Value> = (0..7).map(|i| json!({ "label": format!("Option number {i}") })).collect();
        let p = pending(json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": [{ "question": "Pick one of these long options, please, there are many of them", "options": opts }] } }));
        let s = approval(&p, "proj");
        let mut text = BoxText { scale: 1.0 };
        let f = layout(&s, &mut text, 1.0, false);
        let p = panel(&f);
        for (i, r) in f.buttons.iter().enumerate() {
            assert!(p.contains(r.x, r.y) && p.contains(r.x + r.w - 1.0, r.y + r.h - 1.0), "{i} {r:?} inside {p:?}");
            for (j, o) in f.buttons.iter().enumerate().skip(i + 1) {
                let overlap = r.x < o.x + o.w && o.x < r.x + r.w && r.y < o.y + o.h && o.y < r.y + r.h;
                assert!(!overlap, "{i} and {j} overlap");
            }
        }
        assert!(f.lines.len() >= 2, "the question wraps");
    }

    #[test]
    fn a_notice_has_its_dot_its_text_its_button_and_a_close() {
        let s = notice("Choose Groovy's AI to start chatting", Rgba::rgb8(0x7c, 0x5c, 0xff, 1.0), Some("Choose"));
        let mut text = BoxText { scale: 2.0 };
        let f = layout(&s, &mut text, 2.0, false);
        let close = f.buttons[0];
        assert!(close.x + close.w > W - PAD - 2.0 && close.y < PAD, "the ✕ in the top corner");
        let (_, first) = &f.lines[0];
        assert!(first.x + first.w <= close.x, "the text stops before the ✕");
        let mut c = Canvas::new((W * 2.0) as u32, (f.h * 2.0) as u32);
        paint(&mut c, &s, &f, &look(), 2.0, false, None, &mut text);
        let i = |x: f32, y: f32| (((y * 2.0) as u32 * c.w + (x * 2.0) as u32) * 4) as usize;
        let dot = i(PAD + 6.0, first.y + first.h / 2.0);
        assert!(c.px[dot] > 200 && c.px[dot + 2] > 100, "the notice's violet dot: {:?}", &c.px[dot..dot + 4]);
    }

    #[test]
    fn the_drop_panel_lights_its_frame_while_files_are_over_it_and_reads_its_chips() {
        let mut text = BoxText { scale: 1.0 };
        let still = drop_panel(false, accent("night"));
        let over = drop_panel(true, accent("night"));
        let f = layout(&still, &mut text, 1.0, false);
        assert_eq!(f.chips.len(), 4);
        assert!(f.buttons.is_empty());
        let mut a = Canvas::new(W as u32, f.h as u32);
        let mut b = Canvas::new(W as u32, f.h as u32);
        paint(&mut a, &still, &f, &look(), 1.0, false, None, &mut text);
        paint(&mut b, &over, &f, &look(), 1.0, false, None, &mut text);
        // A dash on the top edge, just past the corner.
        let i = ((8 * a.w + 8 + 14 + 2) * 4) as usize;
        assert!(b.px[i] > a.px[i] + 40, "the accent lights it: {} vs {}", b.px[i], a.px[i]);
        assert_eq!(over.spoken(), "Drop your files here: PDF, Images, Code, Docs");
        let c = choose("report.pdf", accent("night"));
        assert_eq!(c.buttons.iter().map(|b| b.act).collect::<Vec<_>>(), [Act::Cancel, Act::Ask]);
        assert_eq!(c.spoken(), "report.pdf is ready.: What do you want to do with it?");
    }

    #[test]
    fn every_button_has_a_name_a_place_and_acts() {
        let s = approval(&pending(json!({})), "proj");
        let mut text = BoxText { scale: 1.5 };
        let f = layout(&s, &mut text, 1.5, false);
        let u = tree(&s, &f, 1.5);
        let by = |id: NodeId| &u.nodes.iter().find(|(i, _)| *i == id).unwrap().1;
        assert_eq!(by(button_id(1)).label(), Some("Allow"));
        assert_eq!(by(button_id(1)).keyboard_shortcut(), Some("Y"));
        assert_eq!(by(SHEET).role(), Role::AlertDialog);
        assert!(by(SHEET).label().unwrap().contains("npm publish"));
        assert_eq!(target(button_id(0)), Some(0));
        let b = by(button_id(1)).bounds().unwrap();
        assert!((b.x0 - (f.buttons[1].x * 1.5) as f64).abs() < 0.01, "device px");
        for (id, n) in &u.nodes {
            assert!(n.label().is_some_and(|l| !l.is_empty()), "{id:?} has a name");
        }
    }

    #[test]
    fn text_wraps_at_spaces_into_at_most_the_lines_allowed() {
        let mut text = BoxText { scale: 1.0 };
        let w = |s: &str| s.chars().count() as f32 * 12.0 * 0.56;
        let lines = wrap(&mut text, "one two three four five six seven eight nine ten", Font::Title, w("one two three") + 1.0, 2, 1.0);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "one two three");
        assert!(lines[1].ends_with("ten"), "the rest on the last line, cut when drawn");
        assert_eq!(wrap(&mut text, "short", Font::Title, 300.0, 2, 1.0), ["short"]);
    }

    /// A local render for the eye (box text, a stand-in desktop), every sheet one under the other:
    /// GROOVY_RENDER=/path.png cargo test sheet_local_render -- --ignored
    #[test]
    #[ignore]
    fn sheet_local_render() {
        let Some(out) = std::env::var_os("GROOVY_RENDER") else { return };
        let k = 2.0;
        let q = pending(json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": [{ "question": "Which build should I ship?", "options": [{ "label": "Release" }, { "label": "Preview" }, { "label": "Both" }] }] } }));
        let sheets = [
            approval(&pending(json!({})), "groovy"),
            approval(&q, "groovy"),
            notice("You can now give him a name: Settings \u{2192} Groovy", Rgba::rgb8(0x7c, 0x5c, 0xff, 1.0), Some("Name him")),
            drop_panel(true, accent("night")),
            choose("notes.txt", accent("night")),
        ];
        let mut text = BoxText { scale: k };
        let frames: Vec<Frame> = sheets.iter().map(|s| layout(s, &mut text, k, false)).collect();
        let total: f32 = frames.iter().map(|f| f.h + 12.0).sum();
        let (w, h) = ((W * k) as u32, (total * k) as u32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        let mut y0 = 0u32;
        for (s, f) in sheets.iter().zip(&frames) {
            let mut c = Canvas::new(w, (f.h * k) as u32);
            paint(&mut c, s, f, &look(), k, false, Some(1), &mut text);
            for (i, p) in c.px.chunks(4).enumerate() {
                let (x, y) = (i as u32 % w, y0 + i as u32 / w);
                let a = p[3] as f32 / 255.0;
                let bg = [30.0, 44.0, 70.0];
                let o = ((y * w + x) * 4) as usize;
                rgba[o..o + 4].copy_from_slice(&[(p[2] as f32 + bg[0] * (1.0 - a)) as u8, (p[1] as f32 + bg[1] * (1.0 - a)) as u8, (p[0] as f32 + bg[2] * (1.0 - a)) as u8, 255]);
            }
            y0 += ((f.h + 12.0) * k) as u32;
        }
        for (i, p) in rgba.chunks_mut(4).enumerate() {
            if p[3] == 0 {
                let _ = i;
                p.copy_from_slice(&[30, 44, 70, 255]);
            }
        }
        std::fs::write(out, crate::tile_icons::encode_png(w, h, &rgba).unwrap()).unwrap();
    }
}
