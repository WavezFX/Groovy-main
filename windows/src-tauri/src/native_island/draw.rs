// The native island's drawing (Rust UI stage 1, docs/plan/RUST_UI_MIGRATION.md).
//
// A few hundred lines of software rasterising instead of a browser: the
// folded pill in the capsule look (the Pill shape: a squircle, 62 × 34, or
// 112 × 34 with its little Groovys), Groovy's face, the minis and a notice,
// drawn with anti-aliased signed distances into a premultiplied BGRA buffer
// that Windows shows with UpdateLayeredWindow; the frosted glass behind it is
// Windows' own blur (win.rs). Text arrives as a coverage mask (GDI draws it on
// Windows). No platform code here, so it is tested on every OS.

// Only the Windows window draws with it; elsewhere only the tests do.
#![cfg_attr(not(windows), allow(dead_code))]

/// Premultiplied colour, 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub f32, pub f32, pub f32, pub f32);

impl Rgba {
    pub const fn rgb8(r: u8, g: u8, b: u8, a: f32) -> Rgba {
        Rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a)
    }

    /// Mixed toward `o` by `k` (0 … 1).
    pub fn mix(self, o: Rgba, k: f32) -> Rgba {
        Rgba(self.0 + (o.0 - self.0) * k, self.1 + (o.1 - self.1) * k, self.2 + (o.2 - self.2) * k, self.3 + (o.3 - self.3) * k)
    }

    pub fn alpha(self, a: f32) -> Rgba {
        Rgba(self.0, self.1, self.2, a)
    }
}

/// The colours of the look he wears (src/mochi/skins.ts: `bodyTop`,
/// `bodyBottom`, `eyeInk`, `eyeGlow`), and his eyes' dark ink on the pill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub body_top: Rgba,
    pub body_bottom: Rgba,
    pub eye: Rgba,
    pub glow: Rgba,
    pub ink: Rgba,
}

/// "#7C5CFF" (a notice's tint) as a colour; None for anything else.
pub fn hex(tint: &str) -> Option<Rgba> {
    let h = tint.strip_prefix('#')?;
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some(Rgba::rgb8(v(0)?, v(2)?, v(4)?, 1.0))
}

/// A notice's text cut to what the grown pill holds.
pub fn notice_text(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() <= 30 {
        return text.to_string();
    }
    let cut: String = text.chars().take(29).collect();
    format!("{}…", cut.trim_end())
}

pub fn palette(look: &str) -> Palette {
    let f = |r: f32, g: f32, b: f32| Rgba(r, g, b, 1.0);
    match look {
        "ember" | "blaze" => Palette {
            body_top: f(0.99, 0.975, 0.965),
            body_bottom: f(0.88, 0.82, 0.79),
            eye: Rgba::rgb8(255, 190, 120, 1.0),
            glow: Rgba::rgb8(255, 120, 40, 0.95),
            ink: Rgba::rgb8(70, 30, 12, 1.0),
        },
        "frost" | "tide" => Palette {
            body_top: f(0.97, 0.98, 0.995),
            body_bottom: f(0.8, 0.85, 0.93),
            eye: Rgba::rgb8(150, 220, 255, 1.0),
            glow: Rgba::rgb8(70, 170, 255, 0.95),
            ink: Rgba::rgb8(14, 36, 70, 1.0),
        },
        // Night, the default (and Grove), and anything unknown.
        _ => Palette {
            body_top: f(0.93, 0.99, 0.94),
            body_bottom: f(0.7, 0.9, 0.76),
            eye: Rgba::rgb8(150, 255, 185, 1.0),
            glow: Rgba::rgb8(80, 255, 140, 0.95),
            ink: Rgba::rgb8(12, 52, 28, 1.0),
        },
    }
}

/// The look minis' colours (src/core/islandprefs.ts LOOK_COLORS).
pub fn look_color(look: &str) -> Rgba {
    hex(match look {
        "ember" => "#FF6E28",
        "frost" => "#3CA0FF",
        _ => "#46EB78",
    })
    .unwrap_or(Rgba(1.0, 1.0, 1.0, 1.0))
}

/// A coverage mask (text), one byte a pixel.
pub struct Mask {
    pub w: u32,
    pub h: u32,
    pub a: Vec<u8>,
}

/// Premultiplied BGRA pixels, as `UpdateLayeredWindow` takes them.
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Canvas {
        Canvas { w, h, px: vec![0; (w * h * 4) as usize] }
    }

    pub fn clear(&mut self) {
        self.px.iter_mut().for_each(|p| *p = 0);
    }

    /// Alpha (0..255) at a pixel.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn alpha(&self, x: u32, y: u32) -> u8 {
        self.px[((y * self.w + x) * 4 + 3) as usize]
    }

    /// Source-over of `c` at `coverage` (0..1) onto one pixel.
    fn blend(&mut self, x: u32, y: u32, c: Rgba, coverage: f32) {
        let k = (coverage * c.3).clamp(0.0, 1.0);
        if k <= 0.0 {
            return;
        }
        let i = ((y * self.w + x) * 4) as usize;
        let src = [c.2 * k, c.1 * k, c.0 * k, k];
        for (n, s) in src.iter().enumerate() {
            let d = self.px[i + n] as f32 / 255.0;
            self.px[i + n] = ((s + d * (1.0 - k)) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
        }
    }

    /// Paints `c` wherever `coverage(x + 0.5, y + 0.5)` is above zero, inside a box.
    fn paint(&mut self, bx: (f32, f32, f32, f32), c: Rgba, coverage: impl Fn(f32, f32) -> f32) {
        let x0 = bx.0.floor().max(0.0) as u32;
        let y0 = bx.1.floor().max(0.0) as u32;
        let x1 = (bx.2.ceil().max(0.0) as u32).min(self.w);
        let y1 = (bx.3.ceil().max(0.0) as u32).min(self.h);
        for y in y0..y1 {
            for x in x0..x1 {
                let a = coverage(x as f32 + 0.5, y as f32 + 0.5);
                if a > 0.0 {
                    self.blend(x, y, c, a.min(1.0));
                }
            }
        }
    }

    /// A rounded rectangle, its top corners `rt` and bottom corners `rb` round.
    pub fn rounded_rect(&mut self, r: Rect, rt: f32, rb: f32, c: Rgba) {
        self.paint((r.x - 1.0, r.y - 1.0, r.x + r.w + 1.0, r.y + r.h + 1.0), c, |px, py| (0.5 - rect_sdf(r, rt, rb, px, py)).clamp(0.0, 1.0));
    }

    /// A one-pixel line just inside the rounded rectangle's edge.
    pub fn rounded_rim(&mut self, r: Rect, rt: f32, rb: f32, c: Rgba) {
        self.paint((r.x - 1.0, r.y - 1.0, r.x + r.w + 1.0, r.y + r.h + 1.0), c, |px, py| {
            let d = rect_sdf(r, rt, rb, px, py);
            (0.5 - d).clamp(0.0, 1.0) - (0.5 - (d + 1.0)).clamp(0.0, 1.0)
        });
    }

    /// A squircle (squircle.rs: four corners `rx` wide and `ry` tall, continuous curvature).
    pub fn squircle(&mut self, r: Rect, rx: f32, ry: f32, c: Rgba) {
        self.paint((r.x - 1.0, r.y - 1.0, r.x + r.w + 1.0, r.y + r.h + 1.0), c, |px, py| {
            crate::squircle::coverage(px as f64, py as f64, r.x as f64, r.y as f64, r.w as f64, r.h as f64, rx as f64, ry as f64) as f32
        });
    }

    /// A squircle filled from `top` to `bottom` (a vertical gradient).
    pub fn squircle_grad(&mut self, r: Rect, rx: f32, ry: f32, top: Rgba, bottom: Rgba) {
        let x0 = (r.x - 1.0).floor().max(0.0) as u32;
        let y0 = (r.y - 1.0).floor().max(0.0) as u32;
        let x1 = ((r.x + r.w + 1.0).ceil().max(0.0) as u32).min(self.w);
        let y1 = ((r.y + r.h + 1.0).ceil().max(0.0) as u32).min(self.h);
        for y in y0..y1 {
            let k = (((y as f32 + 0.5) - r.y) / r.h.max(1.0)).clamp(0.0, 1.0);
            let c = top.mix(bottom, k);
            for x in x0..x1 {
                let a = crate::squircle::coverage(x as f64 + 0.5, y as f64 + 0.5, r.x as f64, r.y as f64, r.w as f64, r.h as f64, rx as f64, ry as f64) as f32;
                if a > 0.0 {
                    self.blend(x, y, c, a.min(1.0));
                }
            }
        }
    }

    /// A one-pixel line just inside the squircle's edge.
    pub fn squircle_rim(&mut self, r: Rect, rx: f32, ry: f32, c: Rgba) {
        self.paint((r.x - 1.0, r.y - 1.0, r.x + r.w + 1.0, r.y + r.h + 1.0), c, |px, py| {
            let d = crate::squircle::distance(px as f64, py as f64, r.x as f64, r.y as f64, r.w as f64, r.h as f64, rx as f64, ry as f64) as f32;
            (0.5 - d).clamp(0.0, 1.0) - (0.5 - (d + 1.0)).clamp(0.0, 1.0)
        });
    }

    pub fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgba) {
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        self.paint((cx - rx - 1.0, cy - ry - 1.0, cx + rx + 1.0, cy + ry + 1.0), c, |px, py| {
            let (nx, ny) = ((px - cx) / rx, (py - cy) / ry);
            let d = ((nx * nx + ny * ny).sqrt() - 1.0) * rx.min(ry);
            (0.5 - d).clamp(0.0, 1.0)
        });
    }

    /// A soft glow: full at the centre, gone at `radius`, kept inside `clip`.
    pub fn glow(&mut self, cx: f32, cy: f32, radius: f32, c: Rgba, clip: Rect) {
        let bx = (cx - radius, cy - radius, cx + radius, cy + radius);
        let bx = (bx.0.max(clip.x), bx.1.max(clip.y), bx.2.min(clip.x + clip.w), bx.3.min(clip.y + clip.h));
        self.paint(bx, c, |px, py| {
            let t = 1.0 - (((px - cx).powi(2) + (py - cy).powi(2)).sqrt() / radius);
            if t <= 0.0 { 0.0 } else { t * t }
        });
    }

    /// Text (or any mask) in colour `c`, its top left at (`x`, `y`).
    pub fn mask(&mut self, m: &Mask, x: i32, y: i32, c: Rgba) {
        for my in 0..m.h {
            for mx in 0..m.w {
                let (px, py) = (x + mx as i32, y + my as i32);
                if px < 0 || py < 0 || px as u32 >= self.w || py as u32 >= self.h {
                    continue;
                }
                let a = m.a[(my * m.w + mx) as usize];
                if a > 0 {
                    self.blend(px as u32, py as u32, c, a as f32 / 255.0);
                }
            }
        }
    }

    /// `mask`, only its first `max_w` columns (the room there is), faded over the last few.
    pub fn mask_clipped(&mut self, m: &Mask, x: i32, y: i32, c: Rgba, max_w: u32) {
        let fade = 10u32;
        for my in 0..m.h {
            for mx in 0..m.w.min(max_w) {
                let (px, py) = (x + mx as i32, y + my as i32);
                if px < 0 || py < 0 || px as u32 >= self.w || py as u32 >= self.h {
                    continue;
                }
                let a = m.a[(my * m.w + mx) as usize];
                if a > 0 {
                    let edge = if m.w > max_w && mx + fade > max_w { (max_w - mx) as f32 / fade as f32 } else { 1.0 };
                    self.blend(px as u32, py as u32, c, a as f32 / 255.0 * edge);
                }
            }
        }
    }

    /// The faintest alpha a layered window still takes the mouse on: an
    /// invisible hover band around the folded pill.
    pub fn hit_band(&mut self, r: Rect) {
        let x0 = r.x.max(0.0) as u32;
        let y0 = r.y.max(0.0) as u32;
        let x1 = ((r.x + r.w) as u32).min(self.w);
        let y1 = ((r.y + r.h) as u32).min(self.h);
        for y in y0..y1 {
            for x in x0..x1 {
                let i = ((y * self.w + x) * 4 + 3) as usize;
                if self.px[i] == 0 {
                    self.px[i] = 1;
                }
            }
        }
    }
}

/// Signed distance to a rounded rectangle (negative inside).
fn rect_sdf(r: Rect, rt: f32, rb: f32, px: f32, py: f32) -> f32 {
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let rad = if py < cy { rt } else { rb }.min(r.w / 2.0).min(r.h / 2.0);
    let qx = (px - cx).abs() - (r.w / 2.0 - rad);
    let qy = (py - cy).abs() - (r.h / 2.0 - rad);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - rad
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

// ── The pill ─────────────────────────────────────────────────────────────────
// Logical px (src/core/pill.ts), times the display scale.

pub const PILL_H: f32 = 34.0;
pub const PILL_W_ALONE: f32 = 62.0;
pub const PILL_W_MINIS: f32 = 112.0;
/// The pill grown to show a notice.
pub const NOTICE_W: f32 = 300.0;
/// Room around the pill inside the window: the 6 px gap to the screen edge
/// (pill_place::EDGE_GAP), which also takes the mouse when there is no region.
pub const PAD: f32 = 6.0;
/// The web pill's corners: 28 wide, 17 tall on a 34 px pill.
pub const RX: f32 = 28.0;
/// Groovy's face: its centre from the pill's left end, its size.
pub const FACE_CX: f32 = 21.0;
pub const FACE_D: f32 = 20.0;
/// The minis: the rightmost one's centre this far from the pill's right end.
pub const MINI_INSET: f32 = 17.0;
pub const MINI_D: f32 = 13.0;
pub const MINI_STEP: f32 = 15.0;
/// At most this many minis on the pill (urgent tasks first, then the looks).
pub const MINI_MAX: usize = 3;

/// The window, physical px: the grown pill plus the gap all round.
pub fn window_size(scale: f32) -> (u32, u32) {
    (((NOTICE_W + 2.0 * PAD) * scale).round() as u32, ((PILL_H + 2.0 * PAD) * scale).round() as u32)
}

/// The folded pill's width, logical.
pub fn folded_w(minis: usize) -> f32 {
    if minis > 0 { PILL_W_MINIS } else { PILL_W_ALONE }
}

/// Where everything goes, physical px.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub pill: Rect,
    pub rx: f32,
    pub ry: f32,
    pub face: (f32, f32),
    pub face_d: f32,
    pub minis: Vec<(f32, f32)>,
    pub mini_d: f32,
    /// A notice's dot and text start, and the text's room.
    pub dot: (f32, f32),
    pub text: (f32, f32, f32),
    /// Takes the mouse when the window has no region: the pill and the gap round it.
    pub hover: Rect,
}

/// `open`: 0 folded … 1 grown for a notice (a little over 1 while it
/// overshoots). `anchor`: which part of the pill stays put as it grows
/// (0 its left end, 0.5 its centre, 1 its right end).
pub fn layout(open: f32, scale: f32, minis: usize, anchor: f32) -> Layout {
    let minis = minis.min(MINI_MAX);
    let folded = folded_w(minis);
    let w = (folded + (NOTICE_W - folded) * open.clamp(0.0, 1.1)).min(NOTICE_W + 2.0 * PAD - 1.0);
    let x = PAD + (NOTICE_W - w) * anchor.clamp(0.0, 1.0);
    let pill = Rect { x: x * scale, y: PAD * scale, w: w * scale, h: PILL_H * scale };
    let cy = pill.y + pill.h / 2.0;
    let right = pill.x + pill.w;
    let mini_xs: Vec<(f32, f32)> = (0..minis).map(|i| (right - (MINI_INSET + (minis - 1 - i) as f32 * MINI_STEP) * scale, cy)).collect();
    let face = (pill.x + FACE_CX * scale, cy);
    let text_x = pill.x + 44.0 * scale;
    let text_end = mini_xs.first().map_or(right - 14.0 * scale, |m| m.0 - (MINI_D / 2.0 + 8.0) * scale);
    let m = PAD * scale;
    Layout {
        pill,
        rx: RX * scale,
        ry: PILL_H / 2.0 * scale,
        face,
        face_d: FACE_D * scale,
        minis: mini_xs,
        mini_d: MINI_D * scale,
        dot: (pill.x + 38.0 * scale, cy),
        text: (text_x, cy, (text_end - text_x).max(0.0)),
        hover: Rect { x: pill.x - m, y: 0.0, w: pill.w + 2.0 * m, h: pill.y + pill.h + m },
    }
}

/// What a point (physical px, in the window) is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Outside,
    /// The pill's glass, or Groovy's face: a press here can start a drag.
    Pill,
    /// One of the minis (by index): a click opens the island, never a drag.
    Mini(usize),
}

/// Hit testing with the web pill's 6 px margin (PILL_HIT_MARGIN) when
/// `margin`, else the squircle itself (a window region cuts it there).
pub fn hit(l: &Layout, x: f32, y: f32, margin: bool) -> Hit {
    let m = if margin { PAD * l.pill.h / PILL_H } else { 0.0 };
    let p = l.pill;
    if !crate::squircle::contains(x as f64, y as f64, p.x as f64, p.y as f64, p.w as f64, p.h as f64, l.rx as f64, l.ry as f64, m as f64) {
        return Hit::Outside;
    }
    let r = l.mini_d / 2.0 + l.mini_d * 0.12;
    for (i, &(cx, cy)) in l.minis.iter().enumerate() {
        if (x - cx).abs() <= r && (y - cy).abs() <= r + 2.0 {
            return Hit::Mini(i);
        }
    }
    Hit::Pill
}

/// A face's pose (life.rs `Actor`): eyes −1…1, blink 0…1, body (dx, dy, sx, sy) in logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub gaze: (f32, f32),
    pub shut: f32,
    pub body: (f32, f32, f32, f32),
}

impl Default for Pose {
    fn default() -> Self {
        Pose { gaze: (0.0, 0.0), shut: 0.0, body: (0.0, 0.0, 1.0, 1.0) }
    }
}

/// One mini to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mini {
    pub color: Rgba,
    pub pose: Pose,
}

/// Everything one frame shows.
pub struct Scene<'a> {
    pub palette: Palette,
    pub scale: f32,
    pub open: f32,
    pub anchor: f32,
    pub face: Pose,
    pub minis: &'a [Mini],
    pub text: Option<&'a Mask>,
    /// A notice is showing: a dot in its tint before the text.
    pub dot: Option<Rgba>,
    /// The glass's own tint: light over Windows' blur, nearly solid without it.
    pub glass: f32,
    /// No window region: an invisible band round the pill takes the mouse.
    pub band: bool,
}

const GLASS: Rgba = Rgba(0.07, 0.075, 0.085, 1.0);
const RIM: Rgba = Rgba(1.0, 1.0, 1.0, 0.13);
const INK: Rgba = Rgba(0.93, 0.95, 0.96, 0.94);
const MINI_EYES: Rgba = Rgba(0.05, 0.06, 0.08, 0.95);

/// A face's body box, its pose applied around its bottom centre.
fn posed(cx: f32, cy: f32, d: f32, body: (f32, f32, f32, f32), unit: f32) -> Rect {
    let (dx, dy, sx, sy) = body;
    let (w, h) = (d * sx, d * sy);
    let bottom = cy + d / 2.0 + dy * unit;
    Rect { x: cx + dx * unit - w / 2.0, y: bottom - h, w, h }
}

/// Groovy's face, `d` device px tall, centred on `at`: his halo (kept inside
/// `clip`), the pillow body and his eyes, posed. The pill's face is FACE_D
/// logical px; anything bigger (the native home's "Up next") scales with it.
pub fn groovy(c: &mut Canvas, at: (f32, f32), d: f32, palette: &Palette, pose: &Pose, clip: Rect) {
    let (fx, fy) = at;
    let k = d / FACE_D;
    c.glow(fx, fy, d * 0.95, palette.glow.alpha(0.32), clip);
    let b = posed(fx, fy, d, pose.body, k);
    c.squircle_grad(b, b.w * 0.4, b.h * 0.4, palette.body_top, palette.body_bottom);
    let eye_y = b.y + b.h * 0.48 + pose.gaze.1 * 1.6 * k;
    let eye_ry = (2.6 * k * (1.0 - pose.shut)).max(0.3 * k);
    for side in [-1.0f32, 1.0] {
        let ex = b.x + b.w / 2.0 + side * 3.7 * k * pose.body.2 + pose.gaze.0 * 2.2 * k;
        c.ellipse(ex, eye_y, 1.7 * k, eye_ry, palette.ink);
    }
}

pub fn draw(c: &mut Canvas, s: &Scene) -> Layout {
    c.clear();
    let l = layout(s.open, s.scale, s.minis.len(), s.anchor);
    let p = l.pill;
    c.squircle(p, l.rx, l.ry, GLASS.alpha(s.glass));
    c.squircle_rim(p, l.rx, l.ry, RIM);
    let inside = Rect { x: p.x + 1.0, y: p.y + 1.0, w: p.w - 2.0, h: p.h - 2.0 };
    let k = s.scale;

    // Groovy: his halo, the pillow body (top to bottom gradient), his eyes.
    groovy(c, l.face, l.face_d, &s.palette, &s.face, inside);

    // The little Groovys.
    for (m, &(mx, my)) in s.minis.iter().zip(l.minis.iter()) {
        let b = posed(mx, my, l.mini_d, m.pose.body, k);
        c.squircle_grad(b, b.w * 0.36, b.h * 0.36, m.color.mix(Rgba(1.0, 1.0, 1.0, 1.0), 0.22), m.color);
        let ey = b.y + b.h * 0.5 + m.pose.gaze.1 * 1.2 * k;
        let ry = (1.9 * k * (1.0 - m.pose.shut)).max(0.25 * k);
        for side in [-1.0f32, 1.0] {
            let ex = b.x + b.w / 2.0 + side * 2.4 * k * m.pose.body.2 + m.pose.gaze.0 * 1.5 * k;
            c.ellipse(ex, ey, 1.2 * k, ry, MINI_EYES);
        }
    }

    // A notice: its dot and text, cut to the room there is.
    if let Some(d) = s.dot {
        c.ellipse(l.dot.0, l.dot.1, 3.2 * k, 3.2 * k, d);
    }
    if let Some(m) = s.text {
        let y = (l.text.1 - m.h as f32 / 2.0).round() as i32;
        c.mask_clipped(m, l.text.0.round() as i32, y, INK, l.text.2.max(0.0) as u32);
    }
    if s.band {
        c.hit_band(l.hover);
    }
    l
}

/// Growing for a notice and folding back. Between them nothing moves.
#[derive(Clone, Debug)]
pub struct Anim {
    from: f32,
    to: f32,
    t0: f64,
}

pub const OPEN_S: f64 = 0.24;

impl Default for Anim {
    fn default() -> Self {
        Anim { from: 0.0, to: 0.0, t0: f64::MIN }
    }
}

impl Anim {
    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn set_open(&mut self, now: f64, open: bool) {
        let to = if open { 1.0 } else { 0.0 };
        if to == self.to {
            return;
        }
        self.from = self.open(now);
        self.to = to;
        self.t0 = now;
    }

    pub fn open(&self, now: f64) -> f32 {
        let t = ((now - self.t0) / OPEN_S).clamp(0.0, 1.0) as f32;
        let k = if self.to > self.from {
            // Out with a soft overshoot (the web pill's ~2 %).
            let u = t - 1.0;
            1.0 + 2.2 * u * u * u + 1.2 * u * u
        } else {
            1.0 - (1.0 - t).powi(3)
        };
        self.from + (self.to - self.from) * k
    }

    pub fn moving(&self, now: f64) -> bool {
        now - self.t0 < OPEN_S
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(c: &mut Canvas, open: f32, minis: &[Mini], scale: f32, band: bool) -> Layout {
        draw(c, &Scene { palette: palette("night"), scale, open, anchor: 0.5, face: Pose::default(), minis, text: None, dot: None, glass: 0.55, band })
    }

    fn looks() -> Vec<Mini> {
        ["night", "ember", "frost"].iter().map(|l| Mini { color: look_color(l), pose: Pose::default() }).collect()
    }

    #[test]
    fn the_folded_pill_is_the_web_pills_size_and_place() {
        for scale in [1.0f32, 1.25, 2.0] {
            let l = layout(0.0, scale, 0, 0.5);
            assert!((l.pill.w - 62.0 * scale).abs() < 1e-3 && (l.pill.h - 34.0 * scale).abs() < 1e-3);
            assert!((l.pill.y - 6.0 * scale).abs() < 1e-3, "6 px under the top edge");
            let l = layout(0.0, scale, 3, 0.5);
            assert!((l.pill.w - 112.0 * scale).abs() < 1e-3, "with minis: 112 wide");
            assert!(((l.pill.x + l.pill.w) - l.minis[2].0 - 17.0 * scale).abs() < 1e-3, "the last mini 17 px from the end");
            assert!((l.face.0 - l.pill.x - 21.0 * scale).abs() < 1e-3);
            let (w, h) = window_size(scale);
            assert!(l.pill.x + l.pill.w <= w as f32 && l.pill.y + l.pill.h <= h as f32, "it fits the window");
        }
        // More than three minis: three are drawn.
        assert_eq!(layout(0.0, 1.0, 6, 0.5).minis.len(), 3);
    }

    #[test]
    fn growing_keeps_the_anchored_end_still() {
        let (a, b) = (layout(0.0, 1.0, 3, 0.0), layout(1.0, 1.0, 3, 0.0));
        assert_eq!(a.pill.x, b.pill.x, "the left end stays");
        let (a, b) = (layout(0.0, 1.0, 3, 1.0), layout(1.0, 1.0, 3, 1.0));
        assert_eq!(a.pill.x + a.pill.w, b.pill.x + b.pill.w, "the right end stays");
        let (a, b) = (layout(0.0, 1.0, 0, 0.5), layout(1.0, 1.0, 0, 0.5));
        assert!(((a.pill.x + a.pill.w / 2.0) - (b.pill.x + b.pill.w / 2.0)).abs() < 1e-3, "centred");
        assert!((b.pill.w - NOTICE_W).abs() < 1e-3);
    }

    #[test]
    fn hit_testing_follows_the_squircle_and_finds_the_minis() {
        let l = layout(0.0, 1.0, 3, 0.5);
        let p = l.pill;
        assert_eq!(hit(&l, l.face.0, l.face.1, false), Hit::Pill, "his face starts a drag");
        assert_eq!(hit(&l, l.minis[1].0, l.minis[1].1, false), Hit::Mini(1));
        assert_eq!(hit(&l, p.x + 0.5, p.y + 0.5, false), Hit::Outside, "the box's corner is outside the squircle");
        assert_eq!(hit(&l, p.x + p.w / 2.0, p.y - 3.0, false), Hit::Outside);
        assert_eq!(hit(&l, p.x + p.w / 2.0, p.y - 3.0, true), Hit::Pill, "the web pill's 6 px margin");
        assert_eq!(hit(&l, p.x + p.w / 2.0, p.y + p.h + 9.0, true), Hit::Outside);
    }

    #[test]
    fn the_pill_its_face_and_minis_are_drawn_and_the_rest_is_see_through() {
        let (w, h) = window_size(1.0);
        let mut c = Canvas::new(w, h);
        let minis = looks();
        let l = scene(&mut c, 0.0, &minis, 1.0, false);
        let p = l.pill;
        assert!(c.alpha((p.x + p.w / 2.0) as u32, (p.y + p.h / 2.0) as u32) > 100, "glass");
        assert_eq!(c.alpha(1, 1), 0, "the window's corner is clear");
        assert_eq!(c.alpha((p.x + 1.0) as u32, (p.y + 1.0) as u32), 0, "outside the squircle's corner");
        // The face is light, the minis wear their colours.
        let px = |x: f32, y: f32| {
            let i = ((y as u32 * c.w + x as u32) * 4) as usize;
            (c.px[i + 2], c.px[i + 1], c.px[i])
        };
        let (r, g, _) = px(l.face.0, l.face.1 + 6.0);
        assert!(r > 150 && g > 180, "his pale body: {r},{g}");
        let (r, g, b) = px(l.minis[1].0, l.minis[1].1 + 4.0);
        assert!(r > 200 && g > 70 && g < 170 && b < 110, "Ember's orange: {r},{g},{b}");
        let (r, _, b) = px(l.minis[2].0, l.minis[2].1 + 4.0);
        assert!(b > 170 && r < 120, "Frost's blue");
        // Without a region: an invisible band takes the mouse above the pill.
        let mut c2 = Canvas::new(w, h);
        scene(&mut c2, 0.0, &minis, 1.0, true);
        assert_eq!(c2.alpha((p.x + p.w / 2.0) as u32, 1), 1);
    }

    #[test]
    fn a_blink_closes_the_eyes() {
        let (w, h) = window_size(2.0);
        let (mut open, mut shut) = (Canvas::new(w, h), Canvas::new(w, h));
        let mk = |c: &mut Canvas, s: f32| {
            draw(c, &Scene { palette: palette("frost"), scale: 2.0, open: 0.0, anchor: 0.5, face: Pose { shut: s, ..Pose::default() }, minis: &[], text: None, dot: None, glass: 0.55, band: false })
        };
        let l = mk(&mut open, 0.0);
        mk(&mut shut, 1.0);
        // Just above the eye's middle: ink when open, body when shut.
        let (x, y) = (l.face.0 - 3.7 * 2.0, l.face.1 - 2.0 * 2.0 + 1.0);
        let lum = |c: &Canvas| {
            let i = ((y as u32 * c.w + x as u32) * 4) as usize;
            c.px[i] as u32 + c.px[i + 1] as u32 + c.px[i + 2] as u32
        };
        assert!(lum(&shut) > lum(&open) + 150, "open {} shut {}", lum(&open), lum(&shut));
    }

    #[test]
    fn a_notice_grows_the_pill_and_folds_back_with_nothing_moving_after() {
        let mut a = Anim::default();
        assert!(!a.moving(10.0));
        a.set_open(10.0, true);
        assert!(a.moving(10.1));
        assert!(a.open(10.0 + OPEN_S * 0.8) > 0.9);
        assert_eq!(a.open(10.0 + OPEN_S), 1.0);
        assert!(!a.moving(10.0 + OPEN_S));
        a.set_open(20.0, false);
        assert_eq!(a.open(20.0 + OPEN_S), 0.0);
        assert_eq!(notice_text("short"), "short");
        assert!(notice_text(&"x".repeat(80)).ends_with('…'));
        assert_eq!(hex("#3CA0FF"), Some(Rgba::rgb8(0x3C, 0xA0, 0xFF, 1.0)));
        assert_eq!(hex("blue"), None);
    }
}
