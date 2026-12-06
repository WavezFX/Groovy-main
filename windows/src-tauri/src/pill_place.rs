// Moving the pill (the owner, 6 Dec 2026): the folded pill can be dragged
// anywhere on any display, snaps gently to the top edge's centre, the
// corners and the edges (within SNAP; Alt places it freely), is remembered
// per display (settings.rs IslandPosition: fractions of the display's work
// area) and is clamped on screen. Opening grows away from the nearest edges,
// so the open island always fits: near the bottom it opens upward, near the
// right edge it grows leftward. island.rs places the window from these; the
// page anchors the island inside the window the same way (island-anchor).
//
// Pure maths in one display's physical pixels; the logical constants are
// multiplied by the display's scale. Tested on every OS.

use serde::Serialize;

/// Between the pill and a screen edge, logical px (the page's PILL_GAP).
pub const EDGE_GAP: f64 = 6.0;
/// How close to an edge, a corner or the top centre the pill snaps, logical px.
pub const SNAP: f64 = 16.0;
/// The folded pill alone (src/core/pill.ts PILL_W_ALONE × PILL_H).
pub const PILL_W: f64 = 62.0;
pub const PILL_H: f64 = 34.0;

/// A display's work area (physical px) and its scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub scale: f64,
}

impl Area {
    pub fn contains(&self, p: (f64, f64)) -> bool {
        p.0 >= self.x && p.0 < self.x + self.w && p.1 >= self.y && p.1 < self.y + self.h
    }
    /// How far `p` is from this area (0 inside).
    pub fn distance(&self, p: (f64, f64)) -> f64 {
        let dx = (self.x - p.0).max(p.0 - (self.x + self.w)).max(0.0);
        let dy = (self.y - p.1).max(p.1 - (self.y + self.h)).max(0.0);
        dx.hypot(dy)
    }
}

/// Which side of the folded pill stays where it is as the island opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// Grows out evenly on both sides.
    #[default]
    Centre,
    /// Its left end stays: grows rightward (near the left edge).
    Left,
    /// Its right end stays: grows leftward (near the right edge).
    Right,
}

/// Which edge of the folded pill stays where it is as the island opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    /// Its top stays: opens downward.
    #[default]
    Top,
    /// Its bottom stays: opens upward (near the bottom of the screen).
    Bottom,
}

/// How the island grows from where the pill is; the default is Classic's and
/// the top-centre pill's (centre, top).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Anchor {
    pub h: Side,
    pub v: Edge,
}

fn half(folded: (f64, f64), a: &Area) -> (f64, f64) {
    (folded.0 * a.scale / 2.0, folded.1 * a.scale / 2.0)
}

/// The centre's allowed range on one axis: the box inside the area with the
/// edge gap; the area's middle when the box doesn't fit.
fn range(lo: f64, size: f64, half: f64, gap: f64) -> (f64, f64) {
    let (a, b) = (lo + gap + half, lo + size - gap - half);
    if b < a {
        let mid = lo + size / 2.0;
        (mid, mid)
    } else {
        (a, b)
    }
}

/// The folded pill (`folded`, logical size) centred at `c`, kept wholly on
/// the area with the edge gap.
pub fn clamp(c: (f64, f64), folded: (f64, f64), a: &Area) -> (f64, f64) {
    let (hw, hh) = half(folded, a);
    let g = EDGE_GAP * a.scale;
    let (x0, x1) = range(a.x, a.w, hw, g);
    let (y0, y1) = range(a.y, a.h, hh, g);
    let x = if c.0.is_finite() { c.0.clamp(x0, x1) } else { a.x + a.w / 2.0 };
    let y = if c.1.is_finite() { c.1.clamp(y0, y1) } else { y0 };
    (x, y)
}

/// Where the folded pill rests at the top centre (where it is by default).
pub fn top_centre(folded: (f64, f64), a: &Area) -> (f64, f64) {
    clamp((a.x + a.w / 2.0, f64::NEG_INFINITY), folded, a)
}

/// The pill dropped at `c`: clamped on screen, then pulled to an edge (left,
/// right, top, bottom) within SNAP, so the corners are where two meet, and
/// along the top edge to its centre. `free` (Alt held): clamped only.
pub fn snap(c: (f64, f64), folded: (f64, f64), a: &Area, free: bool) -> (f64, f64) {
    let c = clamp(c, folded, a);
    if free {
        return c;
    }
    let r = SNAP * a.scale;
    let (hw, hh) = half(folded, a);
    let g = EDGE_GAP * a.scale;
    let (left, right) = range(a.x, a.w, hw, g);
    let (top, bottom) = range(a.y, a.h, hh, g);
    let mid = a.x + a.w / 2.0;
    let mut y = c.1;
    let at_top = (y - top).abs() <= r;
    if at_top {
        y = top;
    } else if (y - bottom).abs() <= r {
        y = bottom;
    }
    let mut x = c.0;
    if (x - left).abs() <= r {
        x = left;
    } else if (x - right).abs() <= r {
        x = right;
    } else if at_top && (x - mid).abs() <= r {
        x = mid;
    }
    (x, y)
}

/// Snapped to the top edge's centre: where "Move to top centre" puts it.
pub fn at_top_centre(c: (f64, f64), folded: (f64, f64), a: &Area) -> bool {
    let t = top_centre(folded, a);
    (c.0 - t.0).abs() < 0.5 && (c.1 - t.1).abs() < 0.5
}

/// How the island grows from a pill centred at `c` so that the open island
/// (`open`, logical, its largest) fits on the area: downward if there is room
/// below, else upward if there is room above, else toward the larger room;
/// centred if half its width fits on each side, else from the end nearer an
/// edge.
pub fn anchor_for(c: (f64, f64), folded: (f64, f64), a: &Area, open: (f64, f64)) -> Anchor {
    let (hw, hh) = half(folded, a);
    let g = EDGE_GAP * a.scale;
    let (ow, oh) = (open.0 * a.scale, open.1 * a.scale);
    let down = a.y + a.h - g - (c.1 - hh);
    let up = (c.1 + hh) - (a.y + g);
    let v = if down >= oh {
        Edge::Top
    } else if up >= oh {
        Edge::Bottom
    } else if down >= up {
        Edge::Top
    } else {
        Edge::Bottom
    };
    let h = if c.0 - ow / 2.0 >= a.x + g && c.0 + ow / 2.0 <= a.x + a.w - g {
        Side::Centre
    } else if c.0 - hw - a.x <= a.x + a.w - (c.0 + hw) {
        Side::Left
    } else {
        Side::Right
    };
    Anchor { h, v }
}

/// The window's top-left (physical) for an island window `win` (physical:
/// the island and the gap above it) grown from the pill at `c` by `anchor`,
/// kept on the area. The page draws the island at the same side of the window.
pub fn window_origin(c: (f64, f64), folded: (f64, f64), anchor: Anchor, win: (f64, f64), a: &Area) -> (i32, i32) {
    let (hw, hh) = half(folded, a);
    let g = EDGE_GAP * a.scale;
    let x = match anchor.h {
        Side::Centre => c.0 - win.0 / 2.0,
        Side::Left => c.0 - hw,
        Side::Right => c.0 + hw - win.0,
    };
    let y = match anchor.v {
        Edge::Top => c.1 - hh - g,
        Edge::Bottom => c.1 + hh - win.1,
    };
    let fit = |v: f64, lo: f64, size: f64, len: f64| if len >= size { lo } else { v.clamp(lo, lo + size - len) };
    (fit(x, a.x, a.w, win.0).round() as i32, fit(y, a.y, a.h, win.1).round() as i32)
}

/// The centre as fractions of the area (what settings keep).
pub fn to_fractions(c: (f64, f64), a: &Area) -> (f64, f64) {
    let f = |v: f64, lo: f64, size: f64| if size > 0.0 { ((v - lo) / size).clamp(0.0, 1.0) } else { 0.5 };
    (f(c.0, a.x, a.w), f(c.1, a.y, a.h))
}

/// A remembered centre on an area (maybe another resolution or display),
/// clamped on screen.
pub fn from_fractions(f: (f64, f64), folded: (f64, f64), a: &Area) -> (f64, f64) {
    let v = |t: f64| if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.5 };
    clamp((a.x + v(f.0) * a.w, a.y + v(f.1) * a.h), folded, a)
}

/// Which area a point is on, else the nearest one.
pub fn area_at(areas: &[Area], p: (f64, f64)) -> Option<usize> {
    if let Some(i) = areas.iter().position(|a| a.contains(p)) {
        return Some(i);
    }
    areas
        .iter()
        .enumerate()
        .min_by(|a, b| a.1.distance(p).total_cmp(&b.1.distance(p)))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FHD: Area = Area { x: 0.0, y: 0.0, w: 1920.0, h: 1040.0, scale: 1.0 };
    const HIDPI: Area = Area { x: 1920.0, y: 0.0, w: 3840.0, h: 2100.0, scale: 2.0 };
    const P: (f64, f64) = (PILL_W, PILL_H);

    #[test]
    fn the_top_centre_is_where_the_pill_was_before_it_moved() {
        // 6 px under the edge, centred: the page's default pill.
        assert_eq!(top_centre(P, &FHD), (960.0, 6.0 + 17.0));
        assert_eq!(top_centre(P, &HIDPI), (1920.0 + 1920.0, 12.0 + 34.0));
        assert!(at_top_centre(snap((955.0, 30.0), P, &FHD, false), P, &FHD));
        // Alt: placed exactly where dropped.
        assert_eq!(snap((955.0, 30.0), P, &FHD, true), (955.0, 30.0));
    }

    #[test]
    fn edges_and_corners_pull_within_sixteen_pixels() {
        // Bottom-right corner: 6 px from both edges.
        assert_eq!(snap((1880.0, 1005.0), P, &FHD, false), (1920.0 - 6.0 - 31.0, 1040.0 - 6.0 - 17.0));
        // Left edge, mid-height: x snaps, y stays.
        assert_eq!(snap((45.0, 500.0), P, &FHD, false), (37.0, 500.0));
        // 17 px away: no pull.
        assert_eq!(snap((37.0 + 17.0, 500.0), P, &FHD, false), (54.0, 500.0));
        // The middle of the screen: nothing pulls, the centre line only along the top.
        assert_eq!(snap((960.0, 500.0), P, &FHD, false), (960.0, 500.0));
        assert_eq!(snap((950.0, 500.0), P, &FHD, false), (950.0, 500.0));
        // At 200 % the range is 32 physical px.
        let right = 1920.0 + 3840.0 - 12.0 - 62.0;
        assert_eq!(snap((right - 30.0, 900.0), P, &HIDPI, false).0, right);
        assert_eq!(snap((right - 34.0, 900.0), P, &HIDPI, false).0, right - 34.0);
    }

    #[test]
    fn the_pill_never_leaves_the_screen() {
        assert_eq!(snap((-500.0, 5000.0), P, &FHD, true), (37.0, 1040.0 - 23.0));
        assert_eq!(clamp((f64::NAN, f64::NAN), P, &FHD), (960.0, 23.0));
        // A wider pill (with minis) is kept on too.
        assert_eq!(clamp((1919.0, 500.0), (112.0, 34.0), &FHD).0, 1920.0 - 6.0 - 56.0);
    }

    #[test]
    fn it_comes_back_at_the_same_place_at_another_resolution_or_display() {
        let c = snap((1880.0, 1005.0), P, &FHD, false);
        let f = to_fractions(c, &FHD);
        // Same display: the same pixel.
        let back = from_fractions(f, P, &FHD);
        assert!((back.0 - c.0).abs() < 1e-9 && (back.1 - c.1).abs() < 1e-9);
        // 1280 × 680 (resolution lowered): still in the bottom-right corner, on screen.
        let small = Area { x: 0.0, y: 0.0, w: 1280.0, h: 680.0, scale: 1.0 };
        let b = from_fractions(f, P, &small);
        assert!(b.0 + 31.0 <= 1280.0 - 6.0 && b.1 + 17.0 <= 680.0 - 6.0);
        assert!(b.0 > 1180.0 && b.1 > 620.0, "{b:?}");
        // The display it was on is gone: the same place on the one left, clamped.
        let b = from_fractions((1.0, 1.0), P, &HIDPI);
        assert_eq!(b, (1920.0 + 3840.0 - 12.0 - 62.0, 2100.0 - 12.0 - 34.0));
        // Nonsense in the file: the middle.
        assert_eq!(from_fractions((f64::NAN, 0.5), P, &FHD).0, 960.0);
    }

    #[test]
    fn opening_grows_away_from_the_nearest_edges() {
        let open = (720.0, 624.0);
        let at = |x: f64, y: f64| anchor_for(snap((x, y), P, &FHD, false), P, &FHD, open);
        assert_eq!(at(960.0, 0.0), Anchor { h: Side::Centre, v: Edge::Top });
        assert_eq!(at(1920.0, 1040.0), Anchor { h: Side::Right, v: Edge::Bottom });
        assert_eq!(at(0.0, 1040.0), Anchor { h: Side::Left, v: Edge::Bottom });
        assert_eq!(at(0.0, 0.0), Anchor { h: Side::Left, v: Edge::Top });
        assert_eq!(at(1700.0, 300.0), Anchor { h: Side::Right, v: Edge::Top });
        assert_eq!(at(960.0, 900.0), Anchor { h: Side::Centre, v: Edge::Bottom });
        // In the middle with no full room either way: the larger room.
        let tall = (720.0, 900.0);
        assert_eq!(anchor_for((960.0, 400.0), P, &FHD, tall).v, Edge::Top);
        assert_eq!(anchor_for((960.0, 700.0), P, &FHD, tall).v, Edge::Bottom);
    }

    #[test]
    fn the_open_window_fits_on_screen_and_keeps_the_pill_where_it_was() {
        let open = (720.0, 624.0);
        for &(x, y) in &[(0.0, 0.0), (1920.0, 1040.0), (0.0, 1040.0), (1920.0, 0.0), (960.0, 520.0), (960.0, 0.0), (300.0, 800.0)] {
            let c = snap((x, y), P, &FHD, false);
            let a = anchor_for(c, P, &FHD, open);
            // The open window (640 × 400 + gap) and the folded one (62 × 40).
            for win in [(640.0, 406.0), (62.0, 40.0), (700.0, 306.0)] {
                let (wx, wy) = window_origin(c, P, a, win, &FHD);
                assert!(wx >= 0 && wy >= 0 && wx as f64 + win.0 <= 1920.0 && wy as f64 + win.1 <= 1040.0, "{x},{y} {win:?}: {wx},{wy}");
                // The pill's fixed side is where it was.
                let island = match a.v { Edge::Top => wy as f64 + 6.0, Edge::Bottom => wy as f64 + win.1 - 34.0 };
                match a.v {
                    Edge::Top => assert!((island - (c.1 - 17.0)).abs() <= 1.0),
                    Edge::Bottom => assert!((island + 34.0 - (c.1 + 17.0)).abs() <= 1.0),
                }
                match a.h {
                    Side::Left => assert!((wx as f64 - (c.0 - 31.0)).abs() <= 1.0),
                    Side::Right => assert!((wx as f64 + win.0 - (c.0 + 31.0)).abs() <= 1.0),
                    Side::Centre => assert!((wx as f64 + win.0 / 2.0 - c.0).abs() <= 1.0),
                }
            }
        }
    }

    #[test]
    fn a_drag_onto_another_display_lands_on_it() {
        let areas = [FHD, HIDPI];
        assert_eq!(area_at(&areas, (100.0, 100.0)), Some(0));
        assert_eq!(area_at(&areas, (2500.0, 100.0)), Some(1));
        // Off every display (below the first): the nearest.
        assert_eq!(area_at(&areas, (100.0, 1500.0)), Some(0));
        assert_eq!(area_at(&[], (0.0, 0.0)), None);
    }

    #[test]
    fn the_anchor_reaches_the_page_as_words() {
        let a = Anchor { h: Side::Right, v: Edge::Bottom };
        assert_eq!(serde_json::to_value(a).unwrap(), serde_json::json!({ "h": "right", "v": "bottom" }));
    }
}
