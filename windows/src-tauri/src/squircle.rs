// The pill island's squircle (Settings → Island → Shape → Pill): the same
// curve as the page's src/core/pill.ts and CSS `corner-shape:
// superellipse(1.5)`. Each corner is a quarter superellipse,
// (dx/rx)^n + (dy/ry)^n = 1 with n = 2^1.5, whose curvature falls to zero
// where it meets the straight side (continuous curvature). The radii follow
// CSS's rule: when two corners need more than a side, all shrink by the same
// factor. The window region (glass.rs), the click-through hit test
// (island.rs) and the native island's drawing (native_island/draw.rs) are
// built from it, so the glass, the blur and the mouse follow exactly the
// shape the page draws. Pure, tested on every OS.

/// CSS's `superellipse(K)` parameter; the curve's exponent is 2^K.
pub const K: f64 = 1.5;

/// The curve's exponent, 2^K ≈ 2.83.
pub fn exponent() -> f64 {
    2f64.powf(K)
}

/// The radii actually drawn (CSS's rule); zero for a shape with no size.
pub fn radii(w: f64, h: f64, rx: f64, ry: f64) -> (f64, f64) {
    if !(w > 0.0 && h > 0.0 && rx > 0.0 && ry > 0.0) {
        return (0.0, 0.0);
    }
    let f = (w / (2.0 * rx)).min(h / (2.0 * ry)).min(1.0);
    (rx * f, ry * f)
}

/// The outline of a `w`×`h` squircle at (`x`, `y`), clockwise from the top
/// edge's right end: `steps` points per corner, ends included, sampled by
/// angle from each corner's centre so they are nearly evenly spaced.
pub fn points(x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64, steps: usize) -> Vec<(f64, f64)> {
    if !(w > 0.0 && h > 0.0) {
        return Vec::new();
    }
    let (rx, ry) = radii(w, h, rx, ry);
    if rx <= 0.0 {
        return vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    }
    let n = exponent();
    let steps = steps.max(2);
    let half = std::f64::consts::FRAC_PI_2;
    let corners = [
        (x + w - rx, y + ry, -half),
        (x + w - rx, y + h - ry, 0.0),
        (x + rx, y + h - ry, half),
        (x + rx, y + ry, 2.0 * half),
    ];
    let mut out = Vec::with_capacity(4 * steps);
    for (cx, cy, a0) in corners {
        for i in 0..steps {
            let a = a0 + half * (i as f64 / (steps - 1) as f64);
            let (s, c) = a.sin_cos();
            let k = 1.0 / (c.abs().powf(n) + s.abs().powf(n)).powf(1.0 / n);
            out.push((cx + rx * k * c, cy + ry * k * s));
        }
    }
    out
}

/// (`px`, `py`) lies inside the squircle at (`x`, `y`), or within `margin`
/// of it (the shape grown on every side, its corners grown with it).
#[allow(clippy::too_many_arguments)]
pub fn contains(px: f64, py: f64, x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64, margin: f64) -> bool {
    if !(w > 0.0 && h > 0.0) || !px.is_finite() || !py.is_finite() {
        return false;
    }
    let (bw, bh) = (w + 2.0 * margin, h + 2.0 * margin);
    let (lx, ly) = (px - x + margin, py - y + margin);
    if lx < 0.0 || ly < 0.0 || lx > bw || ly > bh {
        return false;
    }
    let (dx0, dy0) = radii(w, h, rx, ry);
    if dx0 <= 0.0 {
        return true;
    }
    let (rx, ry) = radii(bw, bh, dx0 + margin, dy0 + margin);
    let dx = if lx < rx { rx - lx } else if lx > bw - rx { lx - (bw - rx) } else { 0.0 };
    let dy = if ly < ry { ry - ly } else if ly > bh - ry { ly - (bh - ry) } else { 0.0 };
    if dx == 0.0 || dy == 0.0 {
        return true;
    }
    let n = exponent();
    (dx / rx).powf(n) + (dy / ry).powf(n) <= 1.0
}

/// Approximate signed distance to the squircle's edge (negative inside):
/// exact on the straight sides, the distance along the line from the
/// corner's centre in the corners (good to a fraction of a pixel here).
#[allow(clippy::too_many_arguments)]
pub fn distance(px: f64, py: f64, x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64) -> f64 {
    let (rx, ry) = radii(w, h, rx, ry);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let qx = (px - cx).abs() - (w / 2.0 - rx);
    let qy = (py - cy).abs() - (h / 2.0 - ry);
    if rx <= 0.0 || qx <= 0.0 || qy <= 0.0 {
        // On a straight side (or no corner): the distance to the box.
        let (ex, ey) = (qx - rx, qy - ry);
        let outside = (ex.max(0.0).powi(2) + ey.max(0.0).powi(2)).sqrt();
        return outside + ex.max(ey).min(0.0);
    }
    // In a corner: how far along the line from its centre the curve is.
    let n = exponent();
    let len = (qx * qx + qy * qy).sqrt();
    let (ux, uy) = (qx / len, qy / len);
    let t = 1.0 / ((ux / rx).powf(n) + (uy / ry).powf(n)).powf(1.0 / n);
    len - t
}

/// Coverage (0..1) of the pixel centred at (`px`, `py`): an anti-aliased
/// edge one pixel wide, for software drawing.
#[allow(clippy::too_many_arguments)]
pub fn coverage(px: f64, py: f64, x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64) -> f64 {
    (0.5 - distance(px, py, x, y, w, h, rx, ry)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_radii_shrink_together_as_css_does() {
        assert_eq!(radii(112.0, 34.0, 28.0, 17.0), (28.0, 17.0));
        // Too tall for the height: both shrink by the same factor.
        let (rx, ry) = radii(640.0, 34.0, 32.0, 32.0);
        assert!((ry - 17.0).abs() < 1e-9 && (rx - 17.0).abs() < 1e-9);
        let (rx, ry) = radii(40.0, 300.0, 32.0, 32.0);
        assert!((rx - 20.0).abs() < 1e-9 && (ry - 20.0).abs() < 1e-9);
        assert_eq!(radii(0.0, 34.0, 28.0, 17.0), (0.0, 0.0));
        assert_eq!(radii(100.0, 34.0, f64::NAN, 17.0), (0.0, 0.0));
        assert!((exponent() - 2.828).abs() < 0.001);
    }

    #[test]
    fn the_outline_runs_round_the_box_on_the_curve() {
        for (w, h, rx, ry) in [(62.0, 34.0, 28.0, 17.0), (112.0, 34.0, 28.0, 17.0), (640.0, 236.0, 32.0, 32.0), (700.0, 300.0, 32.0, 32.0), (300.0, 34.0, 32.0, 32.0)] {
            let pts = points(10.0, 6.0, w, h, rx, ry, 12);
            assert_eq!(pts.len(), 48);
            for &(px, py) in &pts {
                assert!(px >= 10.0 - 1e-9 && px <= 10.0 + w + 1e-9 && py >= 6.0 - 1e-9 && py <= 6.0 + h + 1e-9, "{px},{py} in {w}x{h}");
                assert!(distance(px, py, 10.0, 6.0, w, h, rx, ry).abs() < 1e-6, "{px},{py} on the curve");
            }
            assert!((pts[0].1 - 6.0).abs() < 1e-9, "starts on the top edge");
            let max_x = pts.iter().map(|p| p.0).fold(f64::MIN, f64::max);
            assert!((max_x - (10.0 + w)).abs() < 1e-9);
        }
    }

    #[test]
    fn the_curve_is_where_chrome_draws_superellipse_1_5() {
        // Measured in Chrome 153: a 108 x 34 box, border-radius 28px / 17px,
        // corner-shape superellipse(1.5), its left edge at five rows (± 0.4 px).
        for (row, css) in [(1.0, 11.0), (3.0, 6.25), (5.0, 3.5), (8.0, 1.5), (12.0, 0.25)] {
            let y: f64 = row + 0.5;
            let dy: f64 = (17.0 - y) / 17.0;
            let n = exponent();
            let x = 28.0 - (1.0 - dy.powf(n)).powf(1.0 / n) * 28.0;
            assert!((x - css).abs() < 0.4, "row {row}: {x} against {css}");
        }
    }

    #[test]
    fn the_hit_test_is_the_shape_and_its_margin_not_the_box() {
        let (x, y, w, h, rx, ry) = (100.0, 6.0, 112.0, 34.0, 28.0, 17.0);
        assert!(contains(156.0, 23.0, x, y, w, h, rx, ry, 0.0), "the middle");
        assert!(!contains(100.5, 6.5, x, y, w, h, rx, ry, 0.0), "the box's corner is outside the curve");
        assert!(!contains(156.0, 2.0, x, y, w, h, rx, ry, 0.0), "the gap above the pill");
        assert!(contains(156.0, 2.0, x, y, w, h, rx, ry, 6.0), "but within the margin");
        assert!(!contains(95.0, 7.0, x, y, w, h, rx, ry, 6.0), "the margin's corner is a curve too");
        assert!(!contains(156.0, 47.0, x, y, w, h, rx, ry, 6.0), "well below");
        assert!(!contains(f64::NAN, 10.0, x, y, w, h, rx, ry, 6.0));
    }

    #[test]
    fn the_edge_is_anti_aliased() {
        assert_eq!(coverage(56.0, 17.0, 0.0, 0.0, 112.0, 34.0, 28.0, 17.0), 1.0);
        assert_eq!(coverage(0.5, 0.5, 0.0, 0.0, 112.0, 34.0, 28.0, 17.0), 0.0);
        let edge = coverage(56.0, 0.0, 0.0, 0.0, 112.0, 34.0, 28.0, 17.0);
        assert!(edge > 0.4 && edge < 0.6);
    }
}
