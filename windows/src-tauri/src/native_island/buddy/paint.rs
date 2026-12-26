// The few canvas calls BotEngine's drawing makes (src/mochi/engine.ts), as a
// small retained API: paths of lines and curves, solid or gradient paint,
// save/restore with an affine matrix and an alpha, clips. The engine draws
// into a `Ctx`; a `Painter` turns each fill into pixels (Direct2D on
// Windows, d2d.rs) or, in the tests, just records it.

pub use crate::native_island::draw::Rgba;

/// An affine matrix [a b c d e f], as canvas's setTransform: x' = a x + c y + e.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat(pub [f32; 6]);

impl Mat {
    pub const ID: Mat = Mat([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    /// `self` then `o` applied in `self`'s space (canvas's x.transform(o)).
    pub fn then(&self, o: &Mat) -> Mat {
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = o.0;
        Mat([a * a2 + c * b2, b * a2 + d * b2, a * c2 + c * d2, b * c2 + d * d2, a * e2 + c * f2 + e, b * e2 + d * f2 + f])
    }

    #[cfg(test)]
    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }

}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

/// A path: moves, lines and cubic curves (quadratics and arcs become cubics).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub segs: Vec<Seg>,
    at: Option<(f32, f32)>,
    start: (f32, f32),
    /// Filled and clipped by the even-odd rule (canvas's "evenodd"), not the winding one.
    pub evenodd: bool,
}

impl Path {
    pub fn new() -> Path {
        Path::default()
    }

    pub fn move_to(&mut self, x: f32, y: f32) -> &mut Path {
        self.segs.push(Seg::Move(x, y));
        self.at = Some((x, y));
        self.start = (x, y);
        self
    }

    pub fn line_to(&mut self, x: f32, y: f32) -> &mut Path {
        if self.at.is_none() {
            return self.move_to(x, y);
        }
        self.segs.push(Seg::Line(x, y));
        self.at = Some((x, y));
        self
    }

    pub fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) -> &mut Path {
        if self.at.is_none() {
            self.move_to(x1, y1);
        }
        self.segs.push(Seg::Cubic(x1, y1, x2, y2, x, y));
        self.at = Some((x, y));
        self
    }

    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) -> &mut Path {
        let (x0, y0) = self.at.unwrap_or((cx, cy));
        self.cubic_to(x0 + 2.0 / 3.0 * (cx - x0), y0 + 2.0 / 3.0 * (cy - y0), x + 2.0 / 3.0 * (cx - x), y + 2.0 / 3.0 * (cy - y), x, y)
    }

    /// canvas arc(): a line to its start if the path has a point, then the arc
    /// from `a0` to `a1` (radians, y down), the short way round unless `ccw`.
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, ccw: bool) -> &mut Path {
        self.ellipse(cx, cy, r, r, a0, a1, ccw)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32, ccw: bool) -> &mut Path {
        use std::f32::consts::TAU;
        let mut sweep = a1 - a0;
        if !ccw {
            if sweep >= TAU {
                sweep = TAU;
            } else {
                while sweep < 0.0 {
                    sweep += TAU;
                }
            }
        } else if sweep <= -TAU {
            sweep = -TAU;
        } else {
            while sweep > 0.0 {
                sweep -= TAU;
            }
        }
        let p = |a: f32| (cx + rx * a.cos(), cy + ry * a.sin());
        let s = p(a0);
        if self.at.is_some() {
            self.line_to(s.0, s.1);
        } else {
            self.move_to(s.0, s.1);
        }
        let n = ((sweep.abs() / (std::f32::consts::FRAC_PI_2)).ceil() as usize).max(1);
        let step = sweep / n as f32;
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        let mut a = a0;
        for _ in 0..n {
            let b = a + step;
            let (ca, sa, cb, sb) = (a.cos(), a.sin(), b.cos(), b.sin());
            self.cubic_to(cx + rx * (ca - k * sa), cy + ry * (sa + k * ca), cx + rx * (cb + k * sb), cy + ry * (sb - k * cb), cx + rx * cb, cy + ry * sb);
            a = b;
        }
        self
    }

    /// Path2D addPath: `o`'s figures appended.
    pub fn add(&mut self, o: &Path) -> &mut Path {
        self.segs.extend(o.segs.iter().copied());
        self.at = o.at.or(self.at);
        self.start = o.start;
        self
    }

    pub fn close(&mut self) -> &mut Path {
        if self.at.is_some() {
            self.segs.push(Seg::Close);
            self.at = Some(self.start);
        }
        self
    }

    /// A whole ellipse, its own figure.
    pub fn oval(cx: f32, cy: f32, rx: f32, ry: f32) -> Path {
        let mut p = Path::new();
        p.ellipse(cx, cy, rx, ry, 0.0, std::f32::consts::TAU, false).close();
        p
    }

    pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Path {
        let mut p = Path::new();
        p.move_to(x, y).line_to(x + w, y).line_to(x + w, y + h).line_to(x, y + h).close();
        p
    }

    /// canvas roundRect(x, y, w, h, r) with r at most half of each side.
    pub fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
        use std::f32::consts::{FRAC_PI_2, PI};
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        let mut p = Path::new();
        p.move_to(x + r, y);
        p.line_to(x + w - r, y);
        p.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0, false);
        p.line_to(x + w, y + h - r);
        p.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2, false);
        p.line_to(x + r, y + h);
        p.arc(x + r, y + h - r, r, FRAC_PI_2, PI, false);
        p.line_to(x, y + r);
        p.arc(x + r, y + r, r, PI, PI * 1.5, false);
        p.close();
        p
    }

    /// A capsule centred on 0,0 (engine.ts capsule()).
    pub fn capsule(w: f32, h: f32) -> Path {
        use std::f32::consts::{FRAC_PI_2, PI};
        let r = (w.min(h) / 2.0).max(0.0);
        let mut p = Path::new();
        p.move_to(-w / 2.0 + r, -h / 2.0);
        p.line_to(w / 2.0 - r, -h / 2.0);
        p.arc(w / 2.0 - r, 0.0, r, -FRAC_PI_2, FRAC_PI_2, false);
        p.line_to(-w / 2.0 + r, h / 2.0);
        p.arc(-w / 2.0 + r, 0.0, r, FRAC_PI_2, PI * 1.5, false);
        p.close();
        p
    }

    /// Every point the path passes through or pulls toward (its control box).
    #[cfg(test)]
    pub fn points(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        self.segs.iter().flat_map(|s| match *s {
            Seg::Move(x, y) | Seg::Line(x, y) => vec![(x, y)],
            Seg::Cubic(a, b, c, d, e, f) => vec![(a, b), (c, d), (e, f)],
            Seg::Close => vec![],
        })
    }
}

/// Paint for a fill or a stroke, in the path's own space.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    Solid(Rgba),
    /// From (x0, y0) to (x1, y1).
    Linear { from: (f32, f32), to: (f32, f32), stops: Vec<(f32, Rgba)> },
    /// canvas createRadialGradient with one centre: 0 at `r0`, 1 at `r1`.
    Radial { centre: (f32, f32), r0: f32, r1: f32, stops: Vec<(f32, Rgba)> },
    /// createRadialGradient with two centres: the inner circle at `focus`, the outer at `centre`.
    Focal { focus: (f32, f32), centre: (f32, f32), r0: f32, r1: f32, stops: Vec<(f32, Rgba)> },
}

/// How a stroke ends and whether it is dashed (canvas lineCap and setLineDash; joins are round).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub round: bool,
    /// On and off lengths; [0, 0] is a solid line.
    pub dash: [f32; 2],
}

impl Line {
    pub const ROUND: Line = Line { round: true, dash: [0.0, 0.0] };
}

impl Paint {
    /// The stops as Direct2D needs them (one radius from the centre): `r0` folded in.
    pub fn radial_stops(r0: f32, r1: f32, stops: &[(f32, Rgba)]) -> Vec<(f32, Rgba)> {
        let k = if r1 > 0.0 { (r0 / r1).clamp(0.0, 1.0) } else { 0.0 };
        let mut out: Vec<(f32, Rgba)> = stops.iter().map(|(t, c)| (k + t * (1.0 - k), *c)).collect();
        if k > 0.0 {
            if let Some(first) = stops.first() {
                out.insert(0, (0.0, first.1));
            }
        }
        out
    }
}

/// What actually draws.
pub trait Painter {
    fn fill(&mut self, path: &Path, paint: &Paint, m: &Mat, alpha: f32, add: bool);
    fn stroke(&mut self, path: &Path, paint: &Paint, width: f32, m: &Mat, alpha: f32);
    fn push_clip(&mut self, path: &Path, m: &Mat);
    fn pop_clip(&mut self);
    /// `text` centred on (0, 0), `px` tall, in `color`.
    fn text(&mut self, text: &str, px: f32, weight: u32, color: Rgba, m: &Mat, alpha: f32);
    /// A stroke with its own ends and dashes; by default the round, solid stroke.
    fn stroke_line(&mut self, path: &Path, paint: &Paint, width: f32, m: &Mat, alpha: f32, _line: Line) {
        self.stroke(path, paint, width, m, alpha);
    }
    /// What follows until the matching pop_clip is drawn as one layer at `alpha`
    /// (an item fading as a whole). By default a clip of everything, so pops pair.
    fn push_group(&mut self, alpha: f32, m: &Mat) {
        let _ = alpha;
        self.push_clip(&Path::rect(-1.0e6, -1.0e6, 2.0e6, 2.0e6), m);
    }
}

#[derive(Clone, Copy)]
struct Frame {
    m: Mat,
    alpha: f32,
    clips: usize,
    add: bool,
    line: Line,
}

/// canvas's save/restore state machine over a Painter.
pub struct Ctx<'a> {
    p: &'a mut dyn Painter,
    now: Frame,
    stack: Vec<Frame>,
}

impl<'a> Ctx<'a> {
    pub fn new(p: &'a mut dyn Painter, m: Mat) -> Ctx<'a> {
        Ctx { p, now: Frame { m, alpha: 1.0, clips: 0, add: false, line: Line::ROUND }, stack: Vec::new() }
    }

    pub fn save(&mut self) {
        self.stack.push(self.now);
        self.now.clips = 0;
    }

    pub fn restore(&mut self) {
        for _ in 0..self.now.clips {
            self.p.pop_clip();
        }
        if let Some(f) = self.stack.pop() {
            self.now = f;
        }
    }

    pub fn translate(&mut self, x: f32, y: f32) {
        self.now.m = self.now.m.then(&Mat([1.0, 0.0, 0.0, 1.0, x, y]));
    }

    pub fn rotate(&mut self, a: f32) {
        if a != 0.0 {
            let (s, c) = a.sin_cos();
            self.now.m = self.now.m.then(&Mat([c, s, -s, c, 0.0, 0.0]));
        }
    }

    pub fn scale(&mut self, sx: f32, sy: f32) {
        self.now.m = self.now.m.then(&Mat([sx, 0.0, 0.0, sy, 0.0, 0.0]));
    }

    /// canvas globalAlpha (set, not multiplied: as the engine uses it).
    /// canvas transform(a, b, c, d, e, f).
    pub fn transform(&mut self, m: Mat) {
        self.now.m = self.now.m.then(&m);
    }

    /// canvas lineCap ("round" or "butt") and setLineDash for the strokes that follow.
    pub fn set_line(&mut self, line: Line) {
        self.now.line = line;
    }

    /// Everything drawn until restore() as one layer at `alpha` (outfits.ts withLayer).
    pub fn group(&mut self, alpha: f32) {
        self.p.push_group(alpha.clamp(0.0, 1.0) * self.now.alpha, &self.now.m);
        self.now.clips += 1;
        self.now.alpha = 1.0;
    }

    pub fn set_alpha(&mut self, a: f32) {
        self.now.alpha = a.clamp(0.0, 1.0);
    }

    #[allow(dead_code)]
    pub fn alpha(&self) -> f32 {
        self.now.alpha
    }

    /// canvas globalCompositeOperation = "lighter" (until restore).
    pub fn lighter(&mut self) {
        self.now.add = true;
    }

    #[allow(dead_code)]
    pub fn matrix(&self) -> Mat {
        self.now.m
    }

    pub fn fill(&mut self, path: &Path, paint: &Paint) {
        self.p.fill(path, paint, &self.now.m, self.now.alpha, self.now.add);
    }

    pub fn stroke(&mut self, path: &Path, paint: &Paint, width: f32) {
        if self.now.line == Line::ROUND {
            self.p.stroke(path, paint, width, &self.now.m, self.now.alpha);
        } else {
            self.p.stroke_line(path, paint, width, &self.now.m, self.now.alpha, self.now.line);
        }
    }

    pub fn clip(&mut self, path: &Path) {
        self.p.push_clip(path, &self.now.m);
        self.now.clips += 1;
    }

    pub fn text(&mut self, text: &str, px: f32, weight: u32, color: Rgba) {
        self.p.text(text, px, weight, color, &self.now.m, self.now.alpha);
    }

    /// canvas shadowBlur under a fill, approximated without effects (a DC
    /// render target has none): the outline stroked in five widening, faint
    /// rings of `color`, which pile up into a soft glow toward the edge.
    pub fn glow(&mut self, path: &Path, color: Rgba, blur: f32) {
        if blur <= 0.2 || color.3 <= 0.0 {
            return;
        }
        let a = self.now.alpha;
        for k in [1.0f32, 0.8, 0.6, 0.4, 0.2] {
            self.p.stroke(path, &Paint::Solid(color.alpha(color.3 * 0.16)), blur * 1.6 * k, &self.now.m, a);
        }
    }
}

impl Drop for Ctx<'_> {
    fn drop(&mut self) {
        while !self.stack.is_empty() {
            self.restore();
        }
        for _ in 0..self.now.clips {
            self.p.pop_clip();
        }
    }
}

/// The tests' painter: counts and keeps what was drawn, in window space.
#[cfg(test)]
#[derive(Default)]
pub struct Recorder {
    pub fills: usize,
    pub strokes: usize,
    pub texts: Vec<String>,
    pub clips: i32,
    pub deepest: i32,
    /// Every point drawn, through its matrix.
    pub points: Vec<(f32, f32)>,
    /// Colours of solid fills.
    pub solids: Vec<Rgba>,
}

#[cfg(test)]
impl Painter for Recorder {
    fn fill(&mut self, path: &Path, paint: &Paint, m: &Mat, _alpha: f32, _add: bool) {
        self.fills += 1;
        self.points.extend(path.points().map(|(x, y)| m.apply(x, y)));
        if let Paint::Solid(c) = paint {
            self.solids.push(*c);
        }
    }
    fn stroke(&mut self, path: &Path, _paint: &Paint, _width: f32, m: &Mat, _alpha: f32) {
        self.strokes += 1;
        self.points.extend(path.points().map(|(x, y)| m.apply(x, y)));
    }
    fn push_clip(&mut self, _path: &Path, _m: &Mat) {
        self.clips += 1;
        self.deepest = self.deepest.max(self.clips);
    }
    fn pop_clip(&mut self) {
        self.clips -= 1;
    }
    fn text(&mut self, text: &str, _px: f32, _weight: u32, _color: Rgba, m: &Mat, _alpha: f32) {
        self.texts.push(text.to_string());
        self.points.push(m.apply(0.0, 0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arc_ends_where_canvas_puts_it() {
        let mut p = Path::new();
        p.arc(10.0, 10.0, 5.0, 0.0, std::f32::consts::PI, false);
        let Some(Seg::Cubic(_, _, _, _, x, y)) = p.segs.last().copied() else { panic!("no curve") };
        assert!((x - 5.0).abs() < 1e-4 && (y - 10.0).abs() < 1e-4, "{x},{y}");
        // Through the bottom (y down): the midpoint is below the centre.
        let mid = p.points().map(|q| q.1).fold(f32::MIN, f32::max);
        assert!(mid > 14.0);
    }

    #[test]
    fn save_and_restore_balance_clips_and_matrices() {
        let mut r = Recorder::default();
        {
            let mut c = Ctx::new(&mut r, Mat::ID);
            c.save();
            c.translate(5.0, 0.0);
            c.clip(&Path::rect(0.0, 0.0, 1.0, 1.0));
            c.save();
            c.clip(&Path::rect(0.0, 0.0, 1.0, 1.0));
            c.restore();
            assert_eq!(c.matrix().apply(0.0, 0.0), (5.0, 0.0));
            c.restore();
            assert_eq!(c.matrix(), Mat::ID);
        }
        assert_eq!((r.clips, r.deepest), (0, 2));
    }

    #[test]
    fn radial_stops_fold_in_the_inner_radius() {
        let s = Paint::radial_stops(5.0, 10.0, &[(0.0, Rgba(1.0, 0.0, 0.0, 1.0)), (1.0, Rgba(0.0, 0.0, 0.0, 0.0))]);
        assert_eq!(s.len(), 3);
        assert_eq!(s[1].0, 0.5);
        assert_eq!(s[2].0, 1.0);
    }
}
