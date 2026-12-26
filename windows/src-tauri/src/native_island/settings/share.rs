// The weekly recap's share picture, native (Rust UI stage 6): recap/share.ts's
// renderShareImage laid out in Rust, 1080 × 1920, as a list of things to draw
// (pure, tested with a stand-in for the font's widths). share_os.rs draws it
// with Direct2D and DirectWrite and writes the PNG where recap.rs saves.

use crate::i18n::t;
use crate::native_island::draw::Rgba;

use super::cards::{count, duration, Week, DAYS};

pub const SHARE_W: f32 = 1080.0;
pub const SHARE_H: f32 = 1920.0;
const BADGE_H: f32 = 66.0;
const BADGE_GAP: f32 = 16.0;

pub const INK: Rgba = Rgba::rgb8(0xF1, 0xF2, 0xF4, 1.0);
pub const DIM: Rgba = Rgba::rgb8(0x8E, 0x93, 0x9C, 1.0);
const INDIGO_TEXT: Rgba = Rgba::rgb8(0x81, 0x8C, 0xF8, 1.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub weight: u32,
    pub mono: bool,
    pub color: Rgba,
    pub align: Align,
    /// The y is the text's middle (canvas's textBaseline "middle"), else its top.
    pub middle: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// The near-black ground with the indigo glow low in the frame.
    Ground,
    Rect { x: f32, y: f32, w: f32, h: f32, color: Rgba },
    RoundRect { x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgba },
    Text(Text),
    /// A still Groovy drawn by the engine into a `size` square from (cx − size/2, top).
    Groovy { cx: f32, top: f32, size: f32 },
}

/// The font's widths (DirectWrite on Windows; a stand-in in the tests).
pub trait Measure {
    fn width(&mut self, text: &str, size: f32, weight: u32, mono: bool) -> f32;
}

/// Letters that join or stack (Arabic, Devanagari, Bengali) are drawn whole, and CJK unspaced.
fn joined(text: &str) -> bool {
    text.chars().any(|c| matches!(c as u32, 0x0590..=0x08FF | 0x0900..=0x0DFF | 0x3000..=0x9FFF | 0xAC00..=0xD7AF | 0xFB1D..=0xFEFF))
}

struct Lay<'a> {
    m: &'a mut dyn Measure,
    ops: Vec<Op>,
}

impl Lay<'_> {
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, text: &str, x: f32, y: f32, size: f32, weight: u32, mono: bool, color: Rgba, align: Align, middle: bool) {
        self.ops.push(Op::Text(Text { text: text.to_string(), x, y, size, weight, mono, color, align, middle }));
    }

    /// fitFont: 2 px smaller at a time until it fits, down to `min_scale`.
    fn fit(&mut self, text: &str, weight: u32, size: f32, max_w: f32, min_scale: f32) -> f32 {
        let mut s = size;
        while self.m.width(text, s, weight, false) > max_w && s > size * min_scale {
            s -= 2.0;
        }
        s
    }

    /// spaced: letter-spaced and centred on `cx` (joined scripts whole), shrunk to fit.
    #[allow(clippy::too_many_arguments)]
    fn spaced(&mut self, text: &str, cx: f32, y: f32, size: f32, weight: u32, spacing: f32, max_w: f32, color: Rgba) {
        let spacing = if joined(text) { 0.0 } else { spacing };
        let extra = spacing * (text.chars().count().max(1) - 1) as f32;
        let mut s = size;
        while self.m.width(text, s, weight, false) + extra > max_w && s > size * 0.6 {
            s -= 1.0;
        }
        if spacing == 0.0 {
            self.text(text, cx, y, s, weight, false, color, Align::Center, false);
            return;
        }
        let widths: Vec<(String, f32)> = text.chars().map(|c| (c.to_string(), self.m.width(&c.to_string(), s, weight, false))).collect();
        let total: f32 = widths.iter().map(|w| w.1).sum::<f32>() + extra;
        let mut at = cx - total / 2.0;
        for (c, w) in widths {
            self.text(&c, at, y, s, weight, false, color, Align::Left, false);
            at += w + spacing;
        }
    }

    fn ellipsize(&mut self, text: &str, size: f32, weight: u32, max_w: f32) -> String {
        if self.m.width(text, size, weight, false) <= max_w {
            return text.to_string();
        }
        let mut chars: Vec<char> = text.chars().collect();
        while chars.len() > 1 && self.m.width(&format!("{}…", chars.iter().collect::<String>()), size, weight, false) > max_w {
            chars.pop();
        }
        format!("{}…", chars.iter().collect::<String>())
    }

    fn badge(&mut self, left: f32, top: f32, w: f32, label: &str, value: &str) {
        self.ops.push(Op::RoundRect { x: left, y: top, w, h: BADGE_H, r: 18.0, color: Rgba(1.0, 1.0, 1.0, 0.05) });
        let mid = top + BADGE_H / 2.0;
        self.text(label, left + 32.0, mid, 24.0, 400, false, DIM, Align::Left, true);
        let label_w = self.m.width(label, 24.0, 400, false);
        let v = self.ellipsize(value, 24.0, 600, w - 64.0 - label_w - 16.0);
        self.text(&v, left + w - 32.0, mid, 24.0, 600, false, INK, Align::Right, true);
    }
}

/// renderShareImage: what to draw, top to bottom. `range` is the week's "d/m – d/m".
pub fn layout(w: &Week, range: &str, hide_projects: bool, m: &mut dyn Measure) -> Vec<Op> {
    let mut l = Lay { m, ops: vec![Op::Ground] };
    let cx = SHARE_W / 2.0;
    let mut badges: Vec<(String, String)> = vec![];
    if let Some(a) = &w.top_agent {
        badges.push((t("Top agent"), a.clone()));
    }
    if let Some(p) = w.top_project.as_ref().filter(|_| !hide_projects) {
        badges.push((t("Top project"), p.clone()));
    }
    if let Some(d) = w.busiest {
        badges.push((t("Busiest day"), t(DAYS[d])));
    }
    if w.longest_minutes > 1 {
        badges.push((t("Longest session"), duration(w.longest_minutes)));
    }
    let decisions = w.allowed + w.denied > 0;
    let rows = badges.len() + usize::from(decisions);
    let has_lines = w.added + w.removed > 0;
    const GROOVY: f32 = 220.0;
    const MOCHI_DRAW: f32 = 320.0;
    let block = GROOVY + 20.0 + 62.0 + 6.0 + 36.0 + 14.0 + 29.0 + 80.0 + 110.0 + 6.0 + 26.0 + 56.0 + 94.0
        + if has_lines { 24.0 + 34.0 } else { 0.0 }
        + if rows > 0 { 56.0 + rows as f32 * BADGE_H + (rows as f32 - 1.0) * BADGE_GAP } else { 0.0 };
    let footer_top = SHARE_H - 60.0 - 24.0;
    let mut y = ((footer_top - block) / 2.0).max(40.0);

    l.ops.push(Op::Groovy { cx, top: y + GROOVY / 2.0 - MOCHI_DRAW / 2.0 - MOCHI_DRAW * 0.02, size: MOCHI_DRAW });
    y += GROOVY + 20.0;
    l.text("Groovy", cx, y, 52.0, 900, false, INK, Align::Center, false);
    y += 62.0 + 6.0;
    let title = t("Weekly recap");
    let s = l.fit(&title, 500, 30.0, SHARE_W - 120.0, 0.6);
    l.text(&title, cx, y, s, 500, false, DIM, Align::Center, false);
    y += 36.0 + 14.0;
    l.text(range, cx, y, 24.0, 400, false, INDIGO_TEXT, Align::Center, false);
    y += 29.0 + 80.0;
    let time = duration(w.total_minutes);
    let s = l.fit(&time, 900, 100.0, SHARE_W - 120.0, 0.4);
    l.text(&time, cx, y, s, 900, false, INK, Align::Center, false);
    y += 110.0 + 6.0;
    l.spaced(&t("TIME CODING"), cx, y, 22.0, 600, 3.0, SHARE_W - 120.0, DIM);
    y += 26.0 + 56.0;
    let mut stats = vec![(count(w.sessions as i64), t("SESSIONS")), (count(w.files), t("FILES"))];
    if w.commands > 0 {
        stats.push((count(w.commands), t("COMMANDS")));
    }
    let row_left = 40.0;
    let col_w = (SHARE_W - row_left * 2.0) / stats.len() as f32;
    for (i, (value, label)) in stats.iter().enumerate() {
        let col_cx = row_left + col_w * (i as f32 + 0.5);
        if i > 0 {
            l.ops.push(Op::Rect { x: row_left + col_w * i as f32, y: y + 7.0, w: 1.0, h: 80.0, color: Rgba(1.0, 1.0, 1.0, 0.08) });
        }
        let s = l.fit(value, 900, 64.0, col_w - 24.0, 0.5);
        l.text(value, col_cx, y, s, 900, false, INK, Align::Center, false);
        l.spaced(label, col_cx, y + 72.0, 18.0, 600, 2.0, col_w - 24.0, DIM);
    }
    y += 94.0;
    if has_lines {
        y += 24.0;
        let plus = format!("+{}", count(w.added));
        let minus = format!("−{}", count(w.removed));
        let pw = l.m.width(&plus, 28.0, 600, true);
        let mw = l.m.width(&minus, 28.0, 600, true);
        let start = cx - (pw + 24.0 + mw) / 2.0;
        l.text(&plus, start, y, 28.0, 600, true, Rgba::rgb8(0x4A, 0xDE, 0x80, 1.0), Align::Left, false);
        l.text(&minus, start + pw + 24.0, y, 28.0, 600, true, Rgba::rgb8(0xF8, 0x71, 0x71, 1.0), Align::Left, false);
        y += 34.0;
    }
    if rows > 0 {
        y += 56.0;
        let left = 60.0;
        let bw = SHARE_W - left * 2.0;
        for (label, value) in &badges {
            l.badge(left, y, bw, label, value);
            y += BADGE_H + BADGE_GAP;
        }
        if decisions {
            let half = (bw - BADGE_GAP) / 2.0;
            l.badge(left, y, half, &t("Approved"), &count(w.allowed as i64));
            l.badge(left + half + BADGE_GAP, y, half, &t("Denied"), &count(w.denied as i64));
        }
    }
    l.text("Groovy · by SSD", cx, footer_top, 20.0, 500, true, Rgba::rgb8(142, 147, 156, 0.6), Align::Center, false);
    l.ops
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake;
    impl Measure for Fake {
        fn width(&mut self, text: &str, size: f32, _weight: u32, _mono: bool) -> f32 {
            text.chars().count() as f32 * size * 0.55
        }
    }

    fn week() -> Week {
        Week {
            total_minutes: 754,
            sessions: 23,
            files: 140,
            added: 3200,
            removed: 900,
            commands: 77,
            questions: 2,
            allowed: 12,
            denied: 1,
            top_agent: Some("Claude Code".into()),
            top_project: Some("a-project-with-a-very-long-name-that-will-not-fit-in-the-badge-at-all-really".into()),
            busiest: Some(2),
            longest_minutes: 95,
        }
    }

    #[test]
    fn the_picture_stays_inside_its_frame_with_every_part() {
        let ops = layout(&week(), "5/1 – 11/1", false, &mut Fake);
        assert_eq!(ops[0], Op::Ground);
        assert!(ops.iter().any(|o| matches!(o, Op::Groovy { .. })));
        let texts: Vec<&Text> = ops.iter().filter_map(|o| if let Op::Text(t) = o { Some(t) } else { None }).collect();
        for t in &texts {
            assert!(t.x >= 0.0 && t.x <= SHARE_W && t.y >= 0.0 && t.y <= SHARE_H, "{t:?}");
        }
        for want in ["Groovy", "5/1 – 11/1", "12h 34m", "Claude Code", "Groovy · by SSD", "+3,200", "−900"] {
            assert!(texts.iter().any(|t| t.text == want), "{want}: {:?}", texts.iter().map(|t| &t.text).collect::<Vec<_>>());
        }
        // The long project is cut with an ellipsis.
        assert!(texts.iter().any(|t| t.text.starts_with("a-project") && t.text.ends_with('…')));
        // Hidden project names stay hidden.
        let hidden = layout(&week(), "", true, &mut Fake);
        assert!(!hidden.iter().any(|o| matches!(o, Op::Text(t) if t.text.starts_with("a-project"))));
    }

    #[test]
    fn joined_scripts_are_drawn_whole() {
        assert!(joined("وقت البرمجة") && joined("कोडिंग") && !joined("TIME CODING"));
        let mut l = Lay { m: &mut Fake, ops: vec![] };
        l.spaced("وقت", 100.0, 0.0, 22.0, 600, 3.0, 500.0, DIM);
        assert_eq!(l.ops.len(), 1);
        l.spaced("ABC", 100.0, 0.0, 22.0, 600, 3.0, 500.0, DIM);
        assert_eq!(l.ops.len(), 4);
    }
}
