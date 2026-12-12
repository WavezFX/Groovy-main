// Where everything sits on the native home, in logical px (times the display
// scale when drawn), from the web home's capsule CSS (views/capsules.css,
// tokens.css): the nav capsule on top, "Up next" on the left, the tiles in a
// 4 × 2 grid of capsules on the right, the page dots in their slim capsule
// under them. Pure, so the layout and the hit test are tested without a window.

use super::model::{COLS, CELLS};
use crate::native_island::draw::Rect;

/// The whole home (the window's client area).
pub const W: f32 = 636.0;
pub const H: f32 = 246.0;
/// --cap-gap
pub const GAP: f32 = 8.0;
/// --r-cap: every capsule's corners.
pub const R_CAP: f32 = 18.0;
/// --r-cap-in: a control inside a capsule.
pub const R_IN: f32 = 12.0;
/// --r-island: the backdrop panel's corners (Soft and Solid).
pub const R_PANEL: f32 = 32.0;
/// --hit: the smallest target.
pub const HIT: f32 = 28.0;

pub const NAV_W: f32 = 168.0;
pub const NAV_H: f32 = 34.0;
pub const NAV_Y: f32 = 6.0;
pub const NAV_ITEMS: usize = 5;

pub const TOP: f32 = 48.0;
pub const NEXT_X: f32 = 8.0;
pub const NEXT_W: f32 = 248.0;
pub const GRID_X: f32 = NEXT_X + NEXT_W + GAP;
pub const CELL_H: f32 = 80.0;
pub const DOTS_H: f32 = 16.0;
/// The mark (icon on colour) in a tile's top left; its padding (--s-3).
pub const MARK: f32 = 22.0;
pub const PAD: f32 = 8.0;
/// Groovy's face in "Up next".
pub const FACE: f32 = 64.0;

pub fn cell_w() -> f32 {
    (W - GAP - GRID_X - GAP * (COLS as f32 - 1.0)) / COLS as f32
}

pub fn nav() -> Rect {
    Rect { x: (W - NAV_W) / 2.0, y: NAV_Y, w: NAV_W, h: NAV_H }
}

/// Home, chat, add, settings, sound: 28 px targets, the first two then a gap.
pub fn nav_item(i: usize) -> Rect {
    let n = nav();
    let step = (n.w - 6.0) / NAV_ITEMS as f32;
    Rect { x: n.x + 3.0 + step * i as f32 + (step - HIT) / 2.0, y: n.y + (n.h - HIT) / 2.0, w: HIT, h: HIT }
}

pub fn up_next() -> Rect {
    Rect { x: NEXT_X, y: TOP, w: NEXT_W, h: 2.0 * CELL_H + GAP + 6.0 + DOTS_H }
}

/// A grid spot (0-based column and row, with spans) as a rectangle.
pub fn spot(col: usize, row: usize, cols: usize, rows: usize) -> Rect {
    let cw = cell_w();
    Rect {
        x: GRID_X + col as f32 * (cw + GAP),
        y: TOP + row as f32 * (CELL_H + GAP),
        w: cols as f32 * cw + (cols as f32 - 1.0) * GAP,
        h: rows as f32 * CELL_H + (rows as f32 - 1.0) * GAP,
    }
}

/// The n-th cell of a page. In Arabic (RTL) the grid runs right to left.
pub fn cell(i: usize, rtl: bool) -> Rect {
    let (col, row) = (i % COLS, (i / COLS).min(1));
    spot(if rtl { COLS - 1 - col } else { col }, row, 1, 1)
}

pub const DOT: f32 = 6.0;
pub const DOT_STEP: f32 = 16.0;

/// The page dots' capsule (none for a single page).
pub fn dots(pages: usize) -> Option<Rect> {
    if pages < 2 {
        return None;
    }
    let w = pages as f32 * DOT_STEP + 8.0;
    let g = spot(0, 0, COLS, 2);
    Some(Rect { x: g.x + (g.w - w) / 2.0, y: g.y + g.h + 6.0, w, h: DOTS_H })
}

/// The centre of page `p`'s dot.
pub fn dot(pages: usize, p: usize) -> Option<(f32, f32)> {
    dots(pages).map(|d| (d.x + 4.0 + DOT_STEP * (p as f32 + 0.5), d.y + d.h / 2.0))
}

/// The play / pause button on the music tile, top right.
pub fn play_button(c: Rect) -> Rect {
    Rect { x: c.x + c.w - PAD - HIT, y: c.y + PAD - 2.0, w: HIT, h: HIT }
}

/// "Up next"'s buttons (Dictate, Call, Record), laid out in rows from their widths.
pub fn actions(widths: &[f32], rtl: bool) -> Vec<Rect> {
    let n = up_next();
    let left = n.x + 16.0 + FACE + 12.0;
    let right = n.x + n.w - 12.0;
    let (mut x, mut y) = (left, n.y + 104.0);
    let mut out = Vec::new();
    for &w in widths {
        let w = w.max(HIT);
        if x > left && x + w > right {
            x = left;
            y += HIT + 6.0;
        }
        out.push(Rect { x: if rtl { n.x + n.w - (x - n.x) - w } else { x }, y, w, h: HIT });
        x += w + 6.0;
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Nav(usize),
    Action(usize),
    Cell(usize),
    Play(usize),
    Dot(usize),
    /// On the home but on nothing that acts.
    Home,
    Outside,
}

/// What is under (x, y): `cells` on this page, `pages` in all, `music` the cell
/// that shows a play button, `actions` Up next's buttons as laid out.
pub fn hit(x: f32, y: f32, cells: usize, pages: usize, music: Option<usize>, actions: &[Rect], rtl: bool) -> Hit {
    if !(0.0..W).contains(&x) || !(0.0..H).contains(&y) {
        return Hit::Outside;
    }
    if nav().contains(x, y) {
        return (0..NAV_ITEMS).find(|&i| nav_item(i).contains(x, y)).map_or(Hit::Home, Hit::Nav);
    }
    if let Some(i) = actions.iter().position(|r| r.contains(x, y)) {
        return Hit::Action(i);
    }
    for i in 0..cells.min(CELLS) {
        let c = cell(i, rtl);
        if c.contains(x, y) {
            if music == Some(i) && play_button(c).contains(x, y) {
                return Hit::Play(i);
            }
            return Hit::Cell(i);
        }
    }
    if let Some(d) = dots(pages) {
        // 16 px dots in a 16 px capsule: the targets reach 6 px above and below it.
        let grown = Rect { x: d.x, y: d.y - 6.0, w: d.w, h: d.h + 12.0 };
        if grown.contains(x, y) {
            let p = ((x - d.x - 4.0) / DOT_STEP).floor().clamp(0.0, pages as f32 - 1.0) as usize;
            return Hit::Dot(p);
        }
    }
    if up_next().contains(x, y) || spot(0, 0, COLS, 2).contains(x, y) {
        return Hit::Home;
    }
    Hit::Outside
}

/// Every capsule's rectangle (the window region and the blur are cut to their
/// union with Backdrop None): nav, Up next, the cells, the dots.
pub fn capsules(cells: usize, pages: usize, rtl: bool) -> Vec<Rect> {
    let mut v = vec![nav(), up_next()];
    v.extend((0..cells.min(CELLS)).map(|i| cell(i, rtl)));
    v.extend(dots(pages));
    v
}

/// The tooltip under (or over) a cell whose text doesn't fit: kept inside the home.
pub fn tooltip(c: Rect, w: f32, h: f32) -> Rect {
    let w = w.min(W - 2.0 * GAP);
    let x = (c.x + c.w / 2.0 - w / 2.0).clamp(GAP, W - GAP - w);
    let below = c.y + c.h + 4.0;
    let y = if below + h <= H - 2.0 { below } else { c.y - 4.0 - h };
    Rect { x, y, w, h }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_is_four_by_two_inside_the_home_with_the_capsule_gap() {
        let cw = cell_w();
        assert!(cw > 80.0 && cw < 90.0, "{cw}");
        let first = cell(0, false);
        let last = cell(7, false);
        assert_eq!(first.x, GRID_X);
        assert!((last.x + last.w - (W - GAP)).abs() < 0.01, "the last column ends a gap from the edge");
        assert_eq!(cell(1, false).x - (first.x + first.w), GAP);
        assert_eq!(cell(4, false).y - (first.y + first.h), GAP);
        let d = dots(2).unwrap();
        assert!(d.y + d.h <= H - 2.0, "the dots fit");
        assert!((up_next().y + up_next().h - (d.y + d.h)).abs() < 0.01, "Up next ends with the dots");
        assert!(dots(1).is_none(), "one page: no dots");
    }

    #[test]
    fn arabic_runs_the_grid_right_to_left() {
        assert_eq!(cell(0, true), cell(3, false));
        assert_eq!(cell(4, true), cell(7, false));
    }

    #[test]
    fn hits_find_the_nav_the_cells_the_play_button_and_the_dots() {
        let n = nav_item(1);
        assert_eq!(hit(n.x + 14.0, n.y + 14.0, 8, 2, None, &[], false), Hit::Nav(1));
        let c = cell(5, false);
        assert_eq!(hit(c.x + 10.0, c.y + c.h - 10.0, 8, 2, None, &[], false), Hit::Cell(5));
        assert_eq!(hit(c.x + 10.0, c.y + c.h - 10.0, 5, 2, None, &[], false), Hit::Home, "an empty spot");
        let p = play_button(cell(0, false));
        assert_eq!(hit(p.x + 14.0, p.y + 14.0, 8, 2, Some(0), &[], false), Hit::Play(0));
        let (x, y) = dot(3, 2).unwrap();
        assert_eq!(hit(x, y, 8, 3, None, &[], false), Hit::Dot(2));
        assert_eq!(hit(x, y + 7.0, 8, 3, None, &[], false), Hit::Dot(2), "a forgiving target");
        assert_eq!(hit(-1.0, 10.0, 8, 3, None, &[], false), Hit::Outside);
        assert_eq!(hit(2.0, 2.0, 8, 3, None, &[], false), Hit::Outside, "between the capsules");
        let a = actions(&[60.0, 44.0, 60.0], false);
        assert_eq!(hit(a[2].x + 5.0, a[2].y + 5.0, 8, 1, None, &a, false), Hit::Action(2));
    }

    #[test]
    fn up_next_buttons_wrap_into_rows_and_mirror_in_arabic() {
        let a = actions(&[62.0, 44.0, 64.0], false);
        assert_eq!(a[0].y, a[1].y, "Dictate and Call share a row");
        assert!(a[2].y > a[0].y, "Record wraps");
        assert!(a.iter().all(|r| r.x + r.w <= up_next().x + up_next().w - 12.0 + 0.01));
        let r = actions(&[62.0, 44.0, 64.0], true);
        assert!(r[0].x > r[1].x, "right to left");
        assert!(a.iter().all(|r| r.h >= HIT));
    }

    #[test]
    fn the_tooltip_stays_inside_the_home() {
        let c = cell(7, false);
        let t = tooltip(c, 220.0, 40.0);
        assert!(t.x + t.w <= W - GAP + 0.01 && t.x >= GAP);
        assert!(t.y + t.h <= c.y, "no room below the bottom row: above it");
        let top = tooltip(cell(0, false), 200.0, 40.0);
        assert!(top.y >= cell(0, false).y + CELL_H);
    }
}
