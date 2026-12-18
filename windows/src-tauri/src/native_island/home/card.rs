// A tile grown in the native home (stage 2; core/home.ts expandedLayout): one
// capsule over three columns (Spotify two), its mark and title, up to five
// rows (a line, a detail, a bar) and a row of buttons. What each kind shows
// comes from the same facts as the tiles; what the full web cards do beyond
// it (reading a mail, editing a reminder) is one "Open" button away.

use std::rc::Rc;

use super::face::{Facts, Icon};
use super::layout::{self, Hit};
use super::model::{grown_layout, Grown};
use super::paint::{rgb, Font, Text};
use crate::i18n::{t, tf};
use crate::native_island::draw::{Canvas, Rect, Rgba};

/// What a card's button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    Previous,
    PlayPause,
    Next,
    /// The web island's full card for this kind (until it is native).
    OpenWeb,
    Fold,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub text: String,
    pub detail: String,
    /// 0…1: a bar under the line (CPU, memory).
    pub bar: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub kind: Grown,
    pub icon: Icon,
    pub color: u32,
    pub title: String,
    pub rows: Vec<Row>,
    pub buttons: Vec<(String, Do)>,
}

fn row(text: impl Into<String>, detail: impl Into<String>) -> Row {
    Row { text: text.into(), detail: detail.into(), bar: None }
}

fn clock(ms: i64, offset_ms: i64) -> String {
    let m = (ms + offset_ms).rem_euclid(86_400_000) / 60_000;
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// The card `kind` grows into, from the facts.
pub fn card(kind: Grown, f: &Facts, offset_ms: i64) -> Card {
    let open = (t("Open"), Do::OpenWeb);
    let (icon, color, title, rows, mut buttons) = match kind {
        Grown::Music => {
            let rows = match &f.track {
                Some((title, artist, playing)) => vec![row(title.clone(), artist.clone()), row(if *playing { t("Playing") } else { t("Paused") }, "")],
                None => vec![row(t("Not playing"), if f.spotify_installed { t("Play something in the Spotify app and it appears here") } else { t("Get Spotify") })],
            };
            let play = if f.track.as_ref().is_some_and(|x| x.2) { t("Pause") } else { t("Play") };
            (Icon::Music, 0x1DB954, t("Spotify"), rows, vec![(t("Previous"), Do::Previous), (play, Do::PlayPause), (t("Next"), Do::Next)])
        }
        Grown::Mail => {
            let rows: Vec<Row> = f.mail_list.iter().take(5).map(|(from, subject)| row(from.clone(), subject.clone())).collect();
            let rows = if rows.is_empty() { vec![row(t("No new emails"), "")] } else { rows };
            let title = match f.inboxes {
                Some((n, _)) if n > 0 => tf("Mail · {n} unread", &[("n", &n.to_string())]),
                _ => t("Mail"),
            };
            (Icon::Mail, 0x3B9EFF, title, rows, vec![open])
        }
        Grown::System => {
            let mut rows = Vec::new();
            if let Some((cpu, mem)) = f.system {
                rows.push(Row { text: "CPU".into(), detail: format!("{cpu} %"), bar: Some(cpu as f32 / 100.0) });
                rows.push(Row { text: t("Memory"), detail: format!("{mem} %"), bar: Some(mem as f32 / 100.0) });
            } else {
                rows.push(row("…", ""));
            }
            if let Some(mb) = f.groovy_mb {
                rows.push(row("Groovy", format!("{mb:.0} MB")));
            }
            (Icon::Pc, 0x34D399, t("This PC"), rows, vec![open])
        }
        Grown::Reminders => {
            let rows: Vec<Row> = f.reminders.iter().take(5).map(|(text, due)| row(text.clone(), clock(*due, offset_ms))).collect();
            (Icon::Clock, 0xF7B32B, t("Reminders"), if rows.is_empty() { vec![row(t("Nothing due"), "")] } else { rows }, vec![open])
        }
        Grown::Clipboard => {
            let rows: Vec<Row> = f.clips.iter().take(5).map(|c| row(c.clone(), "")).collect();
            (Icon::Clipboard, 0x60A5FA, t("Clipboard"), if rows.is_empty() { vec![row(t("Nothing copied yet."), "")] } else { rows }, vec![open])
        }
        Grown::Discord => {
            let (title, sub) = f.discord.clone().unwrap_or_else(|| ("Discord".into(), t("Set up in Settings → Discord")));
            (Icon::Headset, 0x5865F2, title, vec![row(sub, "")], vec![open])
        }
        Grown::Creative => {
            let (title, sub) = f.creative.clone().unwrap_or_else(|| (t("Creative apps"), t("No creative apps found")));
            (Icon::Video, 0xF97316, title, vec![row(sub, "")], vec![open])
        }
    };
    buttons.push((t("Close"), Do::Fold));
    Card { kind, icon, color, title, rows, buttons }
}

/// The card's capsule: its spot in the grid (Spotify 2 × 2, the others 3 × 2), mirrored in Arabic.
pub fn panel(kind: Grown, rtl: bool) -> Rect {
    let s = grown_layout::<()>(kind, &[], false, false).panel;
    let col = if rtl { super::model::COLS - s.col - s.cols } else { s.col };
    layout::spot(col, s.row, s.cols, s.rows)
}

/// The cells still shown beside it (indexes into the page), and where.
pub fn beside(kind: Grown, others: &[usize], rtl: bool) -> Vec<(usize, Rect)> {
    grown_layout(kind, others, false, false)
        .cells
        .into_iter()
        .map(|(i, s)| (i, layout::spot(if rtl { super::model::COLS - s.col - s.cols } else { s.col }, s.row, s.cols, s.rows)))
        .collect()
}

pub const ROW_H: f32 = 26.0;
pub const BUTTON_H: f32 = 26.0;

/// The buttons along the card's foot, laid out from their widths (logical px).
pub fn buttons(p: Rect, widths: &[f32], rtl: bool) -> Vec<Rect> {
    let mut x = p.x + 12.0;
    let y = p.y + p.h - 10.0 - BUTTON_H;
    widths
        .iter()
        .map(|&w| {
            let w = w.max(layout::HIT);
            let r = Rect { x: if rtl { 2.0 * p.x + p.w - x - w } else { x }, y, w, h: BUTTON_H };
            x += w + 6.0;
            r
        })
        .collect()
}

/// A card's hit: one of its buttons, or its body.
pub fn hit(p: Rect, buttons: &[Rect], x: f32, y: f32) -> Option<Hit> {
    if let Some(i) = buttons.iter().position(|b| b.contains(x, y)) {
        return Some(Hit::Action(100 + i));
    }
    p.contains(x, y).then_some(Hit::Home)
}

const FG1: Rgba = Rgba::rgb8(0xf5, 0xf6, 0xf8, 1.0);
const FG3: Rgba = Rgba::rgb8(0xb8, 0xbd, 0xc5, 1.0);

/// Draws the card in its capsule (already filled by the caller). Returns its buttons (logical px).
pub fn paint(c: &mut Canvas, card: &Card, p: Rect, k: f32, rtl: bool, hover: Hit, text: &mut dyn Text) -> Vec<Rect> {
    let sc = |r: Rect| Rect { x: r.x * k, y: r.y * k, w: r.w * k, h: r.h * k };
    let put = |c: &mut Canvas, m: &Rc<crate::native_island::draw::Mask>, x: f32, y: f32, w: f32, color: Rgba| {
        let left = if rtl { x + w - m.w as f32 / k } else { x };
        c.mask(m, (left * k).round() as i32, (y * k).round() as i32, color);
    };
    let inner = p.w - 24.0;
    // The mark and the title.
    let mx = if rtl { p.x + p.w - 12.0 - layout::MARK } else { p.x + 12.0 };
    let mark = sc(Rect { x: mx, y: p.y + 10.0, w: layout::MARK, h: layout::MARK });
    c.squircle(mark, 6.0 * k, 6.0 * k, rgb(card.color));
    let g = text.run(&card.icon.glyph().to_string(), Font::Icon, 0, false);
    c.mask(&g, (mark.x + (mark.w - g.w as f32) / 2.0).round() as i32, (mark.y + (mark.h - g.h as f32) / 2.0).round() as i32, FG1);
    let tw = inner - layout::MARK - 8.0;
    let title = text.run(&card.title, Font::Big, (tw * k) as u32, rtl);
    let tx = if rtl { p.x + 12.0 } else { p.x + 12.0 + layout::MARK + 8.0 };
    put(c, &title, tx, p.y + 12.0, tw, FG1);
    // The rows.
    let room = ((p.h - 44.0 - BUTTON_H - 14.0) / ROW_H).floor().max(1.0) as usize;
    for (i, r) in card.rows.iter().take(room).enumerate() {
        let y = p.y + 42.0 + i as f32 * ROW_H;
        let dw = if r.detail.is_empty() { 0.0 } else { (inner * 0.4).min(120.0) };
        let m = text.run(&r.text, Font::Title, ((inner - dw - 8.0) * k) as u32, rtl);
        put(c, &m, p.x + 12.0 + if rtl { dw + 8.0 } else { 0.0 }, y, inner - dw - 8.0, FG1);
        if dw > 0.0 {
            let d = text.run(&r.detail, Font::Sub, (dw * k) as u32, rtl);
            let dx = if rtl { p.x + 12.0 } else { p.x + 12.0 + inner - d.w as f32 / k };
            c.mask(&d, (dx * k).round() as i32, ((y + 1.5) * k).round() as i32, FG3);
        }
        if let Some(v) = r.bar {
            let bar = Rect { x: p.x + 12.0, y: y + 18.0, w: inner, h: 4.0 };
            c.rounded_rect(sc(bar), 2.0 * k, 2.0 * k, Rgba(1.0, 1.0, 1.0, 0.1));
            let fill = Rect { w: (inner * v.clamp(0.0, 1.0)).max(4.0), x: if rtl { bar.x + inner - (inner * v.clamp(0.0, 1.0)).max(4.0) } else { bar.x }, ..bar };
            c.rounded_rect(sc(fill), 2.0 * k, 2.0 * k, rgb(card.color));
        }
    }
    // The buttons.
    let widths: Vec<f32> = card.buttons.iter().map(|(l, _)| text.run(l, Font::Button, 0, rtl).w as f32 / k + 24.0).collect();
    let bs = buttons(p, &widths, rtl);
    for (i, (b, (label, _))) in bs.iter().zip(&card.buttons).enumerate() {
        let r = sc(*b);
        let on = hover == Hit::Action(100 + i);
        c.squircle(r, layout::R_IN * k, layout::R_IN * k, Rgba(1.0, 1.0, 1.0, if on { 0.14 } else { 0.08 }));
        let m = text.run(label, Font::Button, 0, rtl);
        c.mask(&m, (r.x + (r.w - m.w as f32) / 2.0).round() as i32, (r.y + (r.h - m.h as f32) / 2.0).round() as i32, FG1);
    }
    bs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_card_shows_its_facts_and_can_fold() {
        let f = Facts {
            track: Some(("Midnight City".into(), "M83".into(), true)),
            system: Some((23, 41)),
            groovy_mb: Some(9.4),
            mail_list: vec![("Sam".into(), "Slides".into())],
            reminders: vec![("Water the plants".into(), 9 * 3_600_000)],
            ..Default::default()
        };
        let music = card(Grown::Music, &f, 0);
        assert_eq!(music.rows[0].text, "Midnight City");
        assert_eq!(music.buttons.iter().map(|b| b.1).collect::<Vec<_>>(), [Do::Previous, Do::PlayPause, Do::Next, Do::Fold]);
        assert_eq!(music.buttons[1].0, "Pause");
        let pc = card(Grown::System, &f, 0);
        assert_eq!((pc.rows[0].bar, pc.rows[2].detail.as_str()), (Some(0.23), "9 MB"));
        assert_eq!(card(Grown::Mail, &f, 0).rows[0].detail, "Slides");
        assert_eq!(card(Grown::Reminders, &f, 0).rows[0].detail, "09:00");
        assert_eq!(card(Grown::Clipboard, &f, 0).rows[0].text, "Nothing copied yet.");
        for k in [Grown::Mail, Grown::System, Grown::Reminders, Grown::Clipboard, Grown::Discord, Grown::Creative] {
            let c = card(k, &Facts::default(), 0);
            assert!(c.buttons.iter().any(|b| b.1 == Do::OpenWeb) && c.buttons.last().unwrap().1 == Do::Fold, "{k:?}");
        }
    }

    #[test]
    fn the_card_takes_its_spot_and_the_others_stay_beside_it() {
        let p = panel(Grown::System, false);
        assert_eq!((p.x, p.y), (layout::GRID_X, layout::TOP));
        assert!((p.w - (3.0 * layout::cell_w() + 2.0 * layout::GAP)).abs() < 0.01);
        assert_eq!(panel(Grown::System, true).x, layout::cell(1, false).x, "Arabic: from the right");
        let b = beside(Grown::Music, &[4, 5, 6, 7, 8], false);
        assert_eq!(b.len(), 4);
        assert_eq!(b[0].1, layout::cell(2, false));
        let bs = buttons(p, &[60.0, 50.0], false);
        assert!(bs.iter().all(|r| p.contains(r.x, r.y) && p.contains(r.x + r.w - 1.0, r.y + r.h - 1.0)));
        assert_eq!(hit(p, &bs, bs[1].x + 2.0, bs[1].y + 2.0), Some(Hit::Action(101)));
        assert_eq!(hit(p, &bs, p.x + 5.0, p.y + 5.0), Some(Hit::Home));
    }
}
