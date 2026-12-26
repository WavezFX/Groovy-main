// The wardrobe on the native Groovy (Rust UI stage 6): src/mochi/outfits.ts.
// Items are the boards' shapes (art.rs) placed on named anchors of his live
// pillow outline: face items on his real eyes, hats on the rim (a ring on his
// head turned with his yaw and nod, its far half behind him), neck items on
// the collar, the pool ring round his middle; caps and ring crowns are drawn on
// the head model itself. Hats drop on, glasses slide down, neck items pop in;
// while one fades it is drawn as one layer (Direct2D's layer opacity).

use std::f32::consts::PI;

use super::art::{boards, draw_shapes, Art, Layer, Only, Shape};
use super::paint::{Ctx, Line, Paint, Path, Rgba};

const BODY_EXP: f32 = 3.0;
const PILLOW_BOW: f32 = 0.1;
const RIM_V: f32 = -0.5;
const ART_RIM_V: f32 = -0.72;
const COLLAR_V: f32 = 0.8;
const DEPTH: f32 = 0.8;
const VIEW: f32 = 0.2;

// ── The head model ───────────────────────────────────────────────────────────

/// Head geometry and the spring lag of the soft parts (outfits.ts Head).
#[derive(Clone, Copy, Debug)]
pub struct Head {
    pub r: f32,
    pub rx: f32,
    pub ry: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub phys_dx: f32,
    pub phys_dy: f32,
    pub swing: f32,
    pub eyes: Option<[(f32, f32); 2]>,
}

impl Head {
    /// makeHead.
    pub fn new(r: f32, yaw: f32, pitch: f32, phys_dx: f32, phys_dy: f32) -> Head {
        Head { r, rx: r * 1.14, ry: r * 0.88, yaw, pitch, phys_dx, phys_dy, swing: 0.0, eyes: None }
    }
}

/// pillow.ts pillowXY.
pub fn pillow_xy(a: f32, rx: f32, ry: f32, exp: f32) -> (f32, f32) {
    let n = 2.0 / exp;
    let (sa, ca) = a.sin_cos();
    let px0 = rx * ca.signum() * ca.abs().powf(n);
    let py0 = ry * sa.signum() * sa.abs().powf(n);
    let (u, v) = (px0 / rx, py0 / ry);
    (px0 * (1.0 - PILLOW_BOW * (1.0 - v * v)), py0 * (1.0 - PILLOW_BOW * (1.0 - u * u)))
}

/// pillow.ts halfWidthAt: half the outline's width at height y.
pub fn half_width_at(y: f32, rx: f32, ry: f32, exp: f32) -> f32 {
    let mut best = 0.0f32;
    let mut prev = pillow_xy(-PI / 2.0, rx, ry, exp);
    for i in 1..=180 {
        let p = pillow_xy(-PI / 2.0 + i as f32 / 180.0 * PI, rx, ry, exp);
        if (prev.1 - y) * (p.1 - y) <= 0.0 && p.1 != prev.1 {
            let t = (y - prev.1) / (p.1 - prev.1);
            best = best.max(prev.0 + (p.0 - prev.0) * t);
        }
        prev = p;
    }
    best
}

#[derive(Clone, Copy, Debug)]
pub struct P3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Ring {
    pub cx: f32,
    pub cy: f32,
    pub a: f32,
    pub b: f32,
}

pub struct Anchors {
    pub rim: Ring,
    pub eye_l: (f32, f32),
    pub eye_r: (f32, f32),
    pub eye_line: f32,
    pub collar: Ring,
}

fn ring_tilt(h: &Head) -> f32 {
    VIEW - h.pitch
}

pub fn ring_point(h: &Head, yc: f32, a: f32, t: f32) -> P3 {
    let c = DEPTH * a;
    let (xx, zz) = (a * t.sin(), c * t.cos());
    let (sy, cy) = h.yaw.sin_cos();
    let k = a / (a * cy).hypot(c * sy);
    let x1 = (xx * cy + zz * sy) * k;
    let z1 = -xx * sy + zz * cy;
    let phi = ring_tilt(h);
    P3 { x: x1, y: yc + z1 * phi.sin(), z: z1 * phi.cos() - yc * phi.sin() }
}

pub fn ring_points(h: &Head, yc: f32, a: f32, n: usize) -> Vec<P3> {
    (0..=n).map(|i| ring_point(h, yc, a, i as f32 / n as f32 * PI * 2.0)).collect()
}

/// The ring's runs on one side (z ≥ 0 is the front), the run across the seam joined.
pub fn split_ring(pts: &[P3], front: bool) -> Vec<Vec<P3>> {
    let mut runs = split_path(pts, front);
    if runs.len() > 1 {
        if let (Some(f), Some(l)) = (pts.first(), pts.last()) {
            if (f.z >= 0.0) == front && (l.z >= 0.0) == front {
                let last = runs.pop().unwrap_or_default();
                let first = std::mem::take(&mut runs[0]);
                runs[0] = last.into_iter().chain(first).collect();
            }
        }
    }
    runs
}

fn split_path(pts: &[P3], front: bool) -> Vec<Vec<P3>> {
    let mut runs = vec![];
    let mut cur = vec![];
    for q in pts {
        if (q.z >= 0.0) == front {
            cur.push(*q);
        } else if !cur.is_empty() {
            runs.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        runs.push(cur);
    }
    runs
}

fn ring_at(h: &Head, v: f32) -> (f32, f32) {
    let yc = v * h.ry + h.phys_dy * h.ry * 0.05;
    (yc, half_width_at(yc, h.rx, h.ry, BODY_EXP))
}

fn neck_y(h: &Head) -> f32 {
    let eye_bottom = h.eyes.map_or(h.ry * 0.1, |e| e[0].1.max(e[1].1));
    (h.ry * 0.9).min((COLLAR_V * h.ry).max(eye_bottom + 0.22 * h.ry))
}

fn default_eyes(h: &Head) -> [(f32, f32); 2] {
    let (sx, sy) = (h.rx / 36.0, h.ry / 31.0);
    h.eyes.unwrap_or([(-12.0 * sx, sy), (12.0 * sx, sy)])
}

pub fn head_anchors(h: &Head) -> Anchors {
    let wx = h.phys_dx * h.rx * 0.05;
    let phi = ring_tilt(h);
    let (yc, a) = ring_at(h, RIM_V);
    let rim = Ring { cx: wx, cy: yc, a, b: (DEPTH * a * phi.sin().abs()).max(0.5) };
    let col_y = neck_y(h) + h.phys_dy * h.ry * 0.05;
    let ca = half_width_at(col_y, h.rx, h.ry, BODY_EXP);
    let collar = Ring { cx: wx, cy: col_y, a: ca, b: (DEPTH * ca * phi.sin().abs()).max(0.5) };
    let [eye_l, eye_r] = default_eyes(h);
    Anchors { rim, eye_l, eye_r, eye_line: (eye_l.1 + eye_r.1) / 2.0, collar }
}

// ── The items ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Head,
    Face,
    Neck,
}

pub fn slot_of(item: &str) -> Option<Slot> {
    match crate::native_island::settings::model::item_slot(item)? {
        "head" => Some(Slot::Head),
        "face" => Some(Slot::Face),
        _ => Some(Slot::Neck),
    }
}

/// What is worn, one per slot (the first named wins), head, face, neck (appearance.ts combine).
pub fn combine(layers: &[String]) -> Vec<String> {
    let mut by: [Option<String>; 3] = [None, None, None];
    for l in layers.iter().take(8) {
        let i = match slot_of(l) {
            Some(Slot::Head) => 0,
            Some(Slot::Face) => 1,
            Some(Slot::Neck) => 2,
            None => continue,
        };
        if by[i].is_none() && item_art(l).is_some() {
            by[i] = Some(l.clone());
        }
    }
    by.into_iter().flatten().collect()
}

fn board_eye(s: &Shape) -> bool {
    s.f_hex.to_uppercase() == "#FFFFFF" && (s.d.starts_with("M36 61A2 1.3") || s.d.starts_with("M60 61A2 1.3"))
}

/// outfits.ts BOARD_ARM: "M<n> <n>H14" or "H86" taken out of the glasses' line data.
fn strip_arms(d: &str) -> String {
    let b = d.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'M' {
            let mut j = i + 1;
            let num = |j: &mut usize| {
                let s = *j;
                while *j < b.len() && (b[*j].is_ascii_digit() || b[*j] == b'.') {
                    *j += 1;
                }
                *j > s
            };
            if num(&mut j) && j < b.len() && b[j] == b' ' {
                j += 1;
                if num(&mut j) && (d[j..].starts_with("H14") || d[j..].starts_with("H86")) {
                    let end = j + 3;
                    // Only a whole "H14" / "H86" (not H140).
                    if end >= b.len() || !b[end].is_ascii_digit() && b[end] != b'.' {
                        i = end;
                        continue;
                    }
                }
            }
        }
        out.push(b[i] as char);
        i += 1;
    }
    out.trim().to_string()
}

const PROCEDURAL: [(&str, &[usize]); 5] = [("piratePatch", &[0]), ("pilotGoggles", &[0]), ("headphones", &[0, 1]), ("bunnyEarBand", &[2]), ("batWingBand", &[2])];

fn clean(a: &Art, id: &str, wardrobe: bool) -> Art {
    let armed = wardrobe && ["roundSpecs", "shades", "heartGlasses"].contains(&id);
    let drop: &[usize] = if wardrobe { PROCEDURAL.iter().find(|p| p.0 == id).map_or(&[], |p| p.1) } else { &[] };
    let keep = |list: &[Shape], front: bool| -> Vec<Shape> {
        list.iter()
            .enumerate()
            .filter(|(i, s)| !board_eye(s) && !(front && drop.contains(i)))
            .map(|(_, s)| {
                if armed && s.f.is_none() {
                    let d = strip_arms(&s.d);
                    Shape { path: super::art::parse_path(&d), d, ..s.clone() }
                } else {
                    s.clone()
                }
            })
            .collect()
    };
    Art { behind: keep(&a.behind, false), body: keep(&a.body, false), front: keep(&a.front, true), iris: None, core: None }
}

fn diamond_crown() -> Art {
    let v = serde_json::json!({ "front": [
        { "d": "M30 33L29 19L38 25L44 12L50 21L56 12L62 25L71 19L70 33Z", "f": "#E0B84A", "s": "#B8902A", "w": 0.8 },
        { "d": "M30 29H70V33H30Z", "f": "#C99A2E" },
        { "d": "M36 31A1.2 1.2 0 1 0 38.4 31A1.2 1.2 0 1 0 36 31ZM61.6 31A1.2 1.2 0 1 0 64 31A1.2 1.2 0 1 0 61.6 31Z", "f": "#FFE08A" },
        { "d": "M42.8 12A1.4 1.4 0 1 0 45.6 12A1.4 1.4 0 1 0 42.8 12ZM54.4 12A1.4 1.4 0 1 0 57.2 12A1.4 1.4 0 1 0 54.4 12Z", "f": "#FFE08A" },
        { "d": "M27.8 19A1.3 1.3 0 1 0 30.4 19A1.3 1.3 0 1 0 27.8 19ZM69.6 19A1.3 1.3 0 1 0 72.2 19A1.3 1.3 0 1 0 69.6 19Z", "f": "#FFE08A" },
        { "d": "M50 19L55 25L50 31L45 25Z", "f": "#CFF3FF", "s": "#7FD4FF", "w": 0.6 },
        { "d": "M45 25H55M50 19V31", "s": "#FFFFFF", "w": 0.4, "o": 0.7 },
        { "d": "M47.5 22.5L49 21", "s": "#FFFFFF", "w": 0.7, "cap": 1 }
    ]});
    super::art::art(&v)
}

/// Every item's art, cleaned as outfits.ts's ITEM_ART.
pub fn item_art(item: &str) -> Option<&'static Art> {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static ITEMS: OnceLock<HashMap<String, Art>> = OnceLock::new();
    ITEMS
        .get_or_init(|| {
            let b = boards();
            let seasonal: Vec<&str> = crate::native_island::settings::model::ITEMS.iter().filter(|i| !i.3.is_empty()).map(|i| i.0).collect();
            let mut m: HashMap<String, Art> = b.items.iter().map(|(k, a)| (k.clone(), clean(a, k, !seasonal.contains(&k.as_str())))).collect();
            m.insert("diamondCrown".into(), diamond_crown());
            m
        })
        .get(item)
}

const RIMMED: [&str; 12] = ["leafCrown", "acornCap", "mushroomCap", "flowerCrown", "bucketHat", "backwardsCap", "diamondCrown", "pumpkinCap", "bobbleBeanie", "eggshellHat", "strawSunHat", "watermelonCap"];
const COLLARED: [&str; 11] = ["bandana", "leafScarf", "seedPendant", "neckPhones", "goldChain", "flowerLei", "candyCornScarf", "knitStripeScarf", "jingleBellCollar", "daisyChain", "shellNecklace"];
const LOOSE: [&str; 10] = ["bunnyEarBand", "bobbleBeanie", "acornCap", "antenna", "twigAntlers", "batWingBand", "cloudBuddy", "beretPin", "littleGhostPal", "pastelRibbonBow"];
const HANGING: [&str; 10] = ["necktie", "seedPendant", "goldChain", "jingleBellCollar", "shellNecklace", "leafScarf", "candyCornScarf", "knitStripeScarf", "flowerLei", "bowTie"];
const RING_CROWN: [&str; 2] = ["leafCrown", "flowerCrown"];
const CAP: [&str; 9] = ["acornCap", "pumpkinCap", "mushroomCap", "bucketHat", "bobbleBeanie", "eggshellHat", "watermelonCap", "backwardsCap", "strawSunHat"];

fn seat_drop(item: &str) -> f32 {
    match item {
        "beretPin" => 6.0,
        "miniTopHat" => 5.0,
        "twigAntlers" => -4.0,
        "antenna" => 1.0,
        _ => 0.0,
    }
}

fn seat_shift(item: &str) -> f32 {
    if item == "antenna" {
        17.0
    } else {
        0.0
    }
}

fn hat_half(item: &str) -> Option<f32> {
    match item {
        "acornCap" => Some(28.0),
        "backwardsCap" => Some(26.0),
        "leafCrown" => Some(31.0),
        _ => None,
    }
}

const BOARD_EYES_L: f32 = 38.0;
const BOARD_EYES_R: f32 = 62.0;
const BOARD_EYES_Y: f32 = 62.0;
const FACE_REACH: f32 = 24.0;

fn board_rim() -> (f32, f32) {
    let y = 61.0 + ART_RIM_V * 31.0;
    (y, 14.0 + (22.0f32 * 22.0 - (52.0 - y).powi(2)).sqrt())
}

fn board_collar() -> (f32, f32) {
    let y = 61.0 + COLLAR_V * 31.0;
    (y, 14.0 + (22.0f32 * 22.0 - (y - 70.0).powi(2)).sqrt())
}

/// The item's first fill, darkened (outfits.ts backColour).
fn back_colour(a: &Art) -> Option<Rgba> {
    let f = a.front.iter().chain(&a.body).find(|s| s.f_hex.len() == 7 && s.f_hex.starts_with('#'))?;
    let c = f.f?;
    Some(Rgba((c.0 * 255.0 * 0.62).round() / 255.0, (c.1 * 255.0 * 0.62).round() / 255.0, (c.2 * 255.0 * 0.62).round() / 255.0, 1.0))
}

fn run_path(run: &[P3], dx: f32) -> Path {
    let mut p = Path::new();
    for (i, q) in run.iter().enumerate() {
        if i == 0 {
            p.move_to(q.x + dx, q.y);
        } else {
            p.line_to(q.x + dx, q.y);
        }
    }
    p
}

/// Ease.back: a spring's settle that overshoots once (ζ 0.55, 1.1 cycles).
fn ease_back(t: f32) -> f32 {
    let (zeta, cycles) = (0.55f32, 1.1f32);
    let w = 2.0 * PI * cycles;
    let wd = w * (1.0 - zeta * zeta).sqrt();
    let raw = |t: f32| 1.0 - (-zeta * w * t).exp() * ((wd * t).cos() + (zeta * w) / wd * (wd * t).sin());
    if t <= 0.0 {
        0.0
    } else if t >= 1.0 {
        1.0
    } else {
        raw(t) / raw(1.0)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct OutfitState {
    pub presence: f32,
    pub morph: f32,
}

fn face_turned_away(h: &Head) -> bool {
    h.yaw.cos() < 0.0
}

fn layer_alpha(st: &OutfitState) -> f32 {
    let morph_fade = 1.0 - ((st.morph - 0.3) / 0.2).clamp(0.0, 1.0);
    morph_fade * (st.presence * 2.5).min(1.0)
}

fn arrive(x: &mut Ctx, item: &str, h: &Head, p: f32) {
    let pos = ease_back(p);
    match slot_of(item) {
        Some(Slot::Head) => {
            let s = 0.85 + 0.15 * pos;
            x.translate(0.0, -(1.0 - pos) * h.ry);
            x.scale(s, s);
        }
        Some(Slot::Face) => x.translate(0.0, -(1.0 - p) * 0.25 * h.ry),
        _ => {
            let s = (0.6 + 0.4 * pos).max(0.001);
            x.translate(0.0, h.ry * 0.85);
            x.scale(s, s);
            x.translate(0.0, -h.ry * 0.85);
        }
    }
}

fn draw_back_parts(x: &mut Ctx, item: &str, a: &Art, h: &Head) {
    let slot = slot_of(item);
    let Some(col) = back_colour(a) else { return };
    let an = head_anchors(h);
    let rimmed = slot == Some(Slot::Head) && RIMMED.contains(&item) && !CAP.contains(&item);
    let collared = slot == Some(Slot::Neck) && COLLARED.contains(&item);
    if rimmed || collared {
        let r = if slot == Some(Slot::Head) { an.rim } else { an.collar };
        x.set_line(Line::ROUND);
        let w = (r.b * if slot == Some(Slot::Head) { 0.7 } else { 0.9 }).max(1.0);
        for run in split_ring(&ring_points(h, r.cy, r.a * 1.04, 40), false) {
            x.stroke(&run_path(&run, r.cx), &Paint::Solid(col), w);
        }
    }
    for st in wrap_strokes(item, h, &an, a) {
        if st.back {
            stroke_runs(x, &st, false, true);
        } else if !st.on_top {
            stroke_runs(x, &st, false, false);
        }
    }
    if item == "headphones" {
        draw_cups(x, a, h, &an, false);
    }
}

fn narrowing(yaw: f32, strength: f32) -> f32 {
    (1.0 - (1.0 - yaw.cos().max(0.0)) * strength).max(0.6)
}

struct FaceFit {
    cx: f32,
    cy: f32,
    rot: f32,
    k: f32,
    ky: f32,
    kl: f32,
    kr: f32,
}

fn face_fit(h: &Head) -> FaceFit {
    let sx = h.rx / 36.0;
    let [l, r] = default_eyes(h);
    let front = (12.0 * sx * 2.0).abs().max(f32::MIN_POSITIVE);
    let near = (-0.12 + h.pitch).cos().max(0.55);
    let span = (r.0 - l.0).hypot(r.1 - l.1) / near;
    let full = if h.eyes.is_some() { span / h.yaw.cos().max(0.05) } else { front };
    let half = (BOARD_EYES_R - BOARD_EYES_L) / 2.0;
    let rest = 0.7 * h.rx;
    let k = span.max(full * 0.6).max(rest * h.yaw.cos().max(0.3)) / (BOARD_EYES_R - BOARD_EYES_L);
    let ky = full.max(rest) / (BOARD_EYES_R - BOARD_EYES_L);
    let cx = (l.0 + r.0) / 2.0;
    let cy = (l.1 + r.1) / 2.0;
    let rot = (r.1 - l.1).atan2(r.0 - l.0);
    let hw = half_width_at(cy, h.rx, h.ry, BODY_EXP) * 0.98;
    let side = |room: f32| k.min((0.1 * k).max(room) / FACE_REACH);
    FaceFit { cx, cy, rot, k, ky, kl: side(hw + cx - half * k), kr: side(hw - cx - half * k) }
}

struct Stroke {
    pts: Vec<P3>,
    color: Rgba,
    lw: f32,
    closed: bool,
    on_top: bool,
    clip_body: bool,
    clip_out: bool,
    back: bool,
}

impl Stroke {
    fn new(pts: Vec<P3>, color: Rgba, lw: f32) -> Stroke {
        Stroke { pts, color, lw, closed: false, on_top: false, clip_body: false, clip_out: false, back: false }
    }
}

fn hex(h: &str) -> Rgba {
    super::art::color(h).unwrap_or(Rgba(0.0, 0.0, 0.0, 1.0))
}

fn turn_of(h: &Head, a: &Anchors) -> f32 {
    let mid = (a.eye_l.0 + a.eye_r.0) / 2.0 - a.rim.cx;
    (mid / (0.35 * h.rx)).clamp(-1.0, 1.0)
}

fn curve(x0: f32, y0: f32, cx: f32, cy: f32, x1: f32, y1: f32, n: usize) -> Vec<P3> {
    (0..=n)
        .map(|i| {
            let u = i as f32 / n as f32;
            let (a, b, c) = ((1.0 - u) * (1.0 - u), 2.0 * u * (1.0 - u), u * u);
            P3 { x: a * x0 + b * cx + c * x1, y: a * y0 + b * cy + c * y1, z: 1.0 }
        })
        .collect()
}

/// The pillow's top above `cut` (y ≤ cut), sorted left to right and scaled per side by `k(x)`.
fn top_line(h: &Head, keep: impl Fn(f32, f32) -> Option<(f32, f32)>) -> Vec<(f32, f32)> {
    let mut top: Vec<(f32, f32)> = (0..=120).filter_map(|k| {
        let (x, y) = pillow_xy(k as f32 / 120.0 * PI * 2.0, h.rx, h.ry, BODY_EXP);
        keep(x, y)
    }).collect();
    top.sort_by(|p, q| p.0.total_cmp(&q.0));
    top
}

fn wrap_strokes(item: &str, h: &Head, an: &Anchors, a: &Art) -> Vec<Stroke> {
    let ey = an.eye_line;
    let r = h.r;
    let ry = h.ry;
    let dark = back_colour(a).unwrap_or(hex("#222222"));
    let hw_at = |y: f32| half_width_at(y, h.rx, h.ry, BODY_EXP);
    match item {
        "piratePatch" => {
            let span = (an.eye_r.0 - an.eye_l.0).hypot(an.eye_r.1 - an.eye_l.1);
            let span = if span > 0.0 { span } else { r * 0.8 };
            let rr = span * 0.34;
            let (px, py) = an.eye_r;
            let lx = an.eye_l.0;
            let wx = an.rim.cx;
            let y1 = py - rr * 0.45;
            let hw1 = hw_at(y1);
            let yt = py - rr * 1.6;
            let hwt = hw_at(yt);
            let lw = r * 0.05;
            let c = hex("#1B1F26");
            let mut s1 = Stroke::new(curve(px + rr * 0.8, py - rr * 0.25, (px + wx + hw1) / 2.0, y1 - rr * 0.1, wx + hw1 * 1.05, y1, 14), c, lw);
            let mut s2 = Stroke::new(curve(px - rr * 0.55, py - rr * 0.8, (px + lx) / 2.0, yt, wx - hwt * 1.05, yt, 14), c, lw);
            for s in [&mut s1, &mut s2] {
                s.on_top = true;
                s.clip_body = true;
            }
            vec![s1, s2]
        }
        "glowVisor" => {
            let w = hw_at(ey);
            let mut s = Stroke::new(ring_points(h, ey, w * 0.93, 40), hex("#2FBF5F"), ry * 0.3);
            s.closed = true;
            vec![s]
        }
        "pilotGoggles" => {
            let yc = an.rim.cy - 0.18 * ry;
            let mut s = Stroke::new(ring_points(h, yc, hw_at(yc), 40), hex("#7A5230"), r * 0.07);
            s.closed = true;
            vec![s]
        }
        "headphones" => {
            let u = turn_of(h, an);
            let top = top_line(h, |x, y| {
                if y > ey * 1.06 {
                    return None;
                }
                let far = (x.signum() * u).max(0.0);
                let k2 = 1.06 + 0.02 * (-x.signum() * u).max(0.0) - 0.14 * far;
                Some((x * k2, y * (1.06 - 0.06 * far)))
            });
            let wx = an.rim.cx;
            let mut s = Stroke::new(top.into_iter().map(|(x, y)| P3 { x: x + wx, y, z: 1.0 }).collect(), hex("#2B2F36"), r * 0.11);
            s.on_top = true;
            s.clip_out = true;
            vec![s]
        }
        "bunnyEarBand" | "batWingBand" => {
            let top = top_line(h, |x, y| (y <= -0.42 * h.ry).then_some((x * 0.99, y * 0.99)));
            let wx = an.rim.cx;
            let c = hex(if item == "bunnyEarBand" { "#F2B8D4" } else { "#3A2A4A" });
            vec![Stroke::new(top.into_iter().map(|(x, y)| P3 { x: x + wx, y, z: 1.0 }).collect(), c, r * 0.07)]
        }
        "roundSpecs" | "shades" | "heartGlasses" => {
            let span = (an.eye_r.0 - an.eye_l.0).hypot(an.eye_r.1 - an.eye_l.1);
            let lens = span * 0.42;
            let wx = an.rim.cx;
            let mut out = vec![];
            for (e, sd) in [(an.eye_l, -1.0f32), (an.eye_r, 1.0)] {
                let y0 = e.1 - lens * 0.15;
                let hw = hw_at(y0);
                let x0 = e.0 + sd * lens * 0.95;
                let x1 = wx + sd * hw * 1.05;
                if sd * (x1 - x0) < lens * 0.1 {
                    continue;
                }
                let mut s = Stroke::new(curve(x0, y0, (x0 + x1) / 2.0, y0 - lens * 0.06, x1, y0 - lens * 0.1, 6), dark, (r * 0.045).max(1.0));
                s.on_top = true;
                s.clip_body = true;
                out.push(s);
            }
            out
        }
        _ => vec![],
    }
}

fn stroke_runs(x: &mut Ctx, st: &Stroke, front: bool, whole: bool) {
    let runs = if whole {
        vec![st.pts.clone()]
    } else if st.closed {
        split_ring(&st.pts, front)
    } else {
        split_path(&st.pts, front)
    };
    x.set_line(Line::ROUND);
    for run in runs {
        x.stroke(&run_path(&run, 0.0), &Paint::Solid(st.color), st.lw.max(1.0));
    }
}

fn draw_cups(x: &mut Ctx, a: &Art, h: &Head, an: &Anchors, front: bool) {
    let shapes = &a.front;
    let ax = half_width_at(an.eye_line, h.rx, h.ry, BODY_EXP);
    let (sx, sy) = (h.rx / 36.0, h.ry / 31.0);
    let u = turn_of(h, an);
    for sd in [-1.0f32, 1.0] {
        let far = (sd * u).max(0.0);
        let is_far = far > 0.2;
        if is_far == front {
            continue;
        }
        let pick = if sd < 0.0 { [0, 2] } else { [1, 3] };
        let cup: Vec<Shape> = pick.iter().filter_map(|&i| shapes.get(i).cloned()).collect();
        let cx = an.rim.cx + sd * (ax + sx * (1.5 - 7.0 * far));
        let w = 0.95 * (1.0 + 0.15 * (-sd * u).max(0.0)) * (1.0 - 0.35 * far);
        x.save();
        x.translate(cx, an.eye_line);
        x.scale(sx * w, sy * (1.0 + 0.08 * (-sd * u).max(0.0)));
        x.translate(-(if sd < 0.0 { 13.5 } else { 86.5 }), -60.0);
        draw_shapes(x, &cup, Only::All);
        x.restore();
    }
}

/// Board space for an item, placed on its anchor (outfits.ts placeItem).
pub fn place_item(x: &mut Ctx, item: &str, h: &Head) {
    let (sx, sy) = (h.rx / 36.0, h.ry / 31.0);
    let slot = slot_of(item);
    if slot == Some(Slot::Face) {
        let f = face_fit(h);
        x.translate(f.cx, f.cy);
        x.rotate(f.rot);
        x.scale(f.k, f.ky);
        x.translate(-(BOARD_EYES_L + BOARD_EYES_R) / 2.0, -BOARD_EYES_Y);
        return;
    }
    if item != "poolRing" && matches!(slot, Some(Slot::Head) | Some(Slot::Neck)) {
        let head = slot == Some(Slot::Head);
        let an = head_anchors(h);
        let ring = if head { an.rim } else { an.collar };
        let (seat_y, seat_hw) = if head { board_rim() } else { board_collar() };
        let cap = CAP.contains(&item);
        let kx = narrowing(h.yaw, if head { 0.25 } else { 0.5 });
        let fit = if head { (((if cap { 1.06 } else { 0.92 }) * seat_hw) / hat_half(item).unwrap_or(seat_hw)).max(1.0) } else { 1.0 };
        let f = ring_point(h, ring.cy, ring.a, 0.0);
        let along = if head { if cap { 0.12 } else { 0.5 } } else { 1.0 };
        x.translate(ring.cx + f.x * along, f.y + if item == "neckPhones" { 3.5 * sy } else { 0.0 });
        let sw = h.swing;
        x.rotate(if head { -h.phys_dx * 0.1 - sw * if LOOSE.contains(&item) { 0.9 } else { 0.3 } } else { sw * if HANGING.contains(&item) { 0.5 } else { 0.2 } });
        let hop = if head { 1.0 } else { 1.0 + h.phys_dy * 0.12 };
        x.scale(ring.a / seat_hw * kx * fit, sy * if head { fit.min(1.15) } else { 1.0 } * hop);
        x.translate(-50.0 + if head { seat_shift(item) } else { 0.0 }, -seat_y + if head { seat_drop(item) } else { 0.0 });
        return;
    }
    let (ax, ay) = (50.0, 80.0);
    x.translate(h.yaw.sin() * h.rx * 0.3 + h.phys_dx * h.rx * 0.05, -h.pitch.sin() * h.ry * 0.2 + h.phys_dy * h.ry * 0.05);
    x.translate((ax - 50.0) * sx, (ay - 61.0) * sy);
    x.scale(sx, sy);
    x.translate(-ax, -ay);
}

fn body_outline(h: &Head) -> Path {
    let mut p = Path::new();
    for i in 0..=64 {
        let (x, y) = pillow_xy(i as f32 / 64.0 * PI * 2.0, h.rx, h.ry, BODY_EXP);
        if i == 0 {
            p.move_to(x, y);
        } else {
            p.line_to(x, y);
        }
    }
    p.close();
    p
}

fn outside_body(h: &Head) -> Path {
    let big = (h.rx + h.ry) * 8.0;
    let mut p = Path::rect(-big, -big, big * 2.0, big * 2.0);
    p.add(&body_outline(h));
    p.evenodd = true;
    p
}

fn draw_contact_shadow(x: &mut Ctx, item: &str, h: &Head) {
    if h.r < 14.0 {
        return;
    }
    let slot = slot_of(item);
    if !((slot == Some(Slot::Head) && CAP.contains(&item)) || (slot == Some(Slot::Neck) && COLLARED.contains(&item))) {
        return;
    }
    let an = head_anchors(h);
    let r = if slot == Some(Slot::Head) { an.rim } else { an.collar };
    let off = h.r * 0.025;
    x.save();
    x.clip(&body_outline(h));
    x.set_line(Line::ROUND);
    for run in split_ring(&ring_points(h, r.cy + off, r.a * 0.98, 40), true) {
        let p = run_path(&run, r.cx);
        // shadowBlur R × 0.06: a wider, fainter stroke under the line.
        x.stroke(&p, &Paint::Solid(Rgba::rgb8(10, 30, 20, 0.08)), h.r * 0.12);
        x.stroke(&p, &Paint::Solid(Rgba::rgb8(10, 30, 20, 0.16)), h.r * 0.06);
    }
    x.restore();
}

fn draw_item(x: &mut Ctx, item: &str, a: &Art, h: &Head, layers: &[Layer]) {
    if slot_of(item) == Some(Slot::Face) {
        let f = face_fit(h);
        if f.kl < f.k * 0.99 || f.kr < f.k * 0.99 {
            draw_face_bands(x, a, layers, &f);
            return;
        }
    }
    x.save();
    place_item(x, item, h);
    for l in layers {
        draw_shapes(x, a.layer(*l), Only::All);
    }
    x.restore();
}

fn draw_face_bands(x: &mut Ctx, a: &Art, layers: &[Layer], f: &FaceFit) {
    let hh = (BOARD_EYES_R - BOARD_EYES_L) / 2.0;
    let bands = [
        (-1000.0, BOARD_EYES_L, BOARD_EYES_L, -hh * f.k, f.kl),
        (BOARD_EYES_L - 0.2, BOARD_EYES_R + 0.2, 50.0, 0.0, f.k),
        (BOARD_EYES_R, 1000.0, BOARD_EYES_R, hh * f.k, f.kr),
    ];
    for (from, to, at, off, kx) in bands {
        x.save();
        x.translate(f.cx, f.cy);
        x.rotate(f.rot);
        x.translate(off, 0.0);
        x.scale(kx, f.ky);
        x.translate(-at, -BOARD_EYES_Y);
        x.clip(&Path::rect(from, -1000.0, to - from, 2000.0));
        for l in layers {
            draw_shapes(x, a.layer(*l), Only::All);
        }
        x.restore();
    }
}

/// Starts an item's layer: arrive, then one layer at its alpha (withLayer).
fn begin(x: &mut Ctx, item: &str, h: &Head, st: &OutfitState, alpha: f32) {
    x.save();
    arrive(x, item, h, st.presence);
    if alpha < 0.999 {
        x.group(alpha);
    }
}

/// The parts behind his body; `x` is in body space (outfits.ts drawOutfitBehind).
pub fn draw_behind(x: &mut Ctx, item: &str, h: &Head, st: &OutfitState) {
    let Some(a) = item_art(item) else { return };
    let alpha = layer_alpha(st);
    if alpha <= 0.005 {
        return;
    }
    let face = slot_of(item) == Some(Slot::Face);
    let away = face && face_turned_away(h);
    let layers: &[Layer] = if away { &[Layer::Behind, Layer::Body, Layer::Front] } else { &[Layer::Behind] };
    let back = !away;
    if !back && !layers.iter().any(|l| !a.layer(*l).is_empty()) {
        return;
    }
    begin(x, item, h, st, alpha);
    x.save();
    x.clip(&outside_body(h));
    if RING_CROWN.contains(&item) {
        draw_ring_crown(x, item, h, false);
    } else if CAP.contains(&item) {
        draw_cap_back(x, item, h);
    } else {
        if back {
            x.save();
            draw_back_parts(x, item, a, h);
            x.restore();
        }
        draw_item(x, item, a, h, layers);
    }
    x.restore();
    x.restore();
}

/// The parts in front of him (outfits.ts drawOutfitFront).
pub fn draw_front(x: &mut Ctx, item: &str, h: &Head, st: &OutfitState) {
    let Some(a) = item_art(item) else { return };
    if slot_of(item) == Some(Slot::Face) && face_turned_away(h) {
        return;
    }
    let alpha = layer_alpha(st);
    if alpha <= 0.005 {
        return;
    }
    begin(x, item, h, st, alpha);
    draw_contact_shadow(x, item, h);
    if CAP.contains(&item) {
        draw_cap(x, item, h);
        x.restore();
        return;
    }
    let an = head_anchors(h);
    for s in wrap_strokes(item, h, &an, a) {
        if s.back {
            continue;
        }
        x.save();
        if s.clip_body {
            x.clip(&body_outline(h));
        }
        if s.clip_out {
            x.clip(&outside_body(h));
        }
        stroke_runs(x, &s, true, s.on_top);
        x.restore();
    }
    if item == "headphones" {
        draw_cups(x, a, h, &an, true);
    } else if RING_CROWN.contains(&item) {
        draw_ring_crown(x, item, h, true);
    } else if slot_of(item) == Some(Slot::Face) {
        x.save();
        x.clip(&body_outline(h));
        draw_item(x, item, a, h, &[Layer::Body, Layer::Front]);
        x.restore();
    } else {
        draw_item(x, item, a, h, &[Layer::Body, Layer::Front]);
    }
    x.restore();
}

const PETALS: [&str; 4] = ["#FF9FC6", "#FFD84A", "#FFFFFF", "#B79CFF"];

fn draw_ring_crown(x: &mut Ctx, item: &str, h: &Head, front: bool) {
    let r = head_anchors(h).rim;
    let a = r.a * 1.02;
    let yc = r.cy - h.ry * 0.04;
    let rr = h.r;
    let depth = DEPTH * a;
    let leaf = item == "leafCrown";
    x.save();
    x.set_line(Line::ROUND);
    let vine = hex(if leaf { "#7A5230" } else { "#3A8F4E" });
    for run in split_ring(&ring_points(h, yc, a, 64), front) {
        x.stroke(&run_path(&run, r.cx), &Paint::Solid(vine), rr * if leaf { 0.05 } else { 0.035 });
    }
    let n = if leaf { 18 } else { 11 };
    let mut spots: Vec<(P3, usize)> = (0..n).map(|i| (ring_point(h, yc, a, i as f32 / n as f32 * PI * 2.0), i)).filter(|(q, _)| (q.z >= 0.0) == front).collect();
    spots.sort_by(|p, q| p.0.z.total_cmp(&q.0.z));
    for (q, i) in spots {
        let near = ((q.z / depth + 1.0) / 2.0).clamp(0.0, 1.0);
        let k = rr * (0.7 + 0.3 * near);
        let side = q.x / a;
        x.save();
        x.translate(q.x + r.cx, q.y);
        if leaf {
            x.rotate(side * 0.75 + if i % 2 == 1 { 0.18 } else { -0.18 });
            let g = Paint::Linear { from: (0.0, 0.0), to: (0.0, -k * 0.42), stops: vec![(0.0, hex("#2E9E55")), (1.0, hex("#46EB78"))] };
            let mut p = Path::new();
            p.move_to(0.0, 0.0).quad_to(k * 0.13, -k * 0.21, 0.0, -k * 0.42).quad_to(-k * 0.13, -k * 0.21, 0.0, 0.0);
            x.fill(&p, &g);
            let mut v = Path::new();
            v.move_to(0.0, -k * 0.02).line_to(0.0, -k * 0.35);
            x.stroke(&v, &Paint::Solid(Rgba::rgb8(20, 90, 45, 0.55)), (k * 0.012).max(0.6));
            if i == 0 {
                x.fill(&Path::oval(0.0, k * 0.01, k * 0.05, k * 0.05), &Paint::Solid(hex("#E2564B")));
            }
        } else {
            x.scale(1.0, 0.86);
            let pr = k * 0.1;
            let petal = Paint::Solid(hex(PETALS[i % PETALS.len()]));
            for p in 0..5 {
                let t = p as f32 / 5.0 * PI * 2.0 - PI / 2.0;
                x.fill(&Path::oval(t.cos() * pr * 1.05, t.sin() * pr * 1.05, pr, pr), &petal);
            }
            x.fill(&Path::oval(0.0, 0.0, pr * 0.7, pr * 0.7), &Paint::Solid(hex("#FF8A2F")));
        }
        x.restore();
    }
    x.restore();
}

// ── Caps, drawn on the head model ────────────────────────────────────────────

#[derive(Clone, Copy)]
struct CapForm {
    seat: f32,
    s: f32,
    h: f32,
    lobes: f32,
    brim: f32,
    zig: f32,
    peak: bool,
}

fn cap_form(item: &str) -> Option<CapForm> {
    let c = |seat, s, h| CapForm { seat, s, h, lobes: 0.0, brim: 0.0, zig: 0.0, peak: false };
    Some(match item {
        "acornCap" => c(-0.4, 1.07, 0.78),
        "pumpkinCap" => CapForm { lobes: 7.0, ..c(-0.38, 1.1, 0.82) },
        "mushroomCap" => c(-0.46, 1.34, 0.88),
        "bucketHat" => CapForm { brim: 1.42, ..c(-0.44, 1.06, 0.6) },
        "strawSunHat" => CapForm { brim: 1.55, ..c(-0.5, 1.04, 0.48) },
        "bobbleBeanie" => c(-0.32, 1.08, 0.86),
        "eggshellHat" => CapForm { zig: 11.0, ..c(-0.42, 1.06, 0.74) },
        "watermelonCap" => c(-0.4, 1.08, 0.74),
        "backwardsCap" => CapForm { peak: true, ..c(-0.42, 1.07, 0.7) },
        _ => return None,
    })
}

/// How far above his head's top a hat reaches (px): what grows on top is drawn that much higher.
pub fn growth_lift(items: &[String], h: &Head) -> f32 {
    let mut lift = 0.0f32;
    for it in items {
        if slot_of(it) != Some(Slot::Head) {
            continue;
        }
        let up = match (cap_form(it), it.as_str()) {
            (Some(c), _) => c.h - (1.0 + c.seat) + 0.03,
            (None, "miniTopHat") => 0.4,
            (None, "beretPin") => 0.16,
            (None, "headphones" | "pilotGoggles") => 0.08,
            _ => 0.0,
        };
        lift = lift.max(up * h.ry);
    }
    lift
}

fn cap_col(item: &str) -> [&'static str; 4] {
    match item {
        "acornCap" => ["#C58A4E", "#9A6232", "#6A3F1C", "#5A3417"],
        "pumpkinCap" => ["#FFB25C", "#F57F1F", "#C95A0E", "#B9540C"],
        "mushroomCap" => ["#FF7A6E", "#E2443A", "#A9261F", "#9E231C"],
        "bucketHat" => ["#F4E6C0", "#E0CC98", "#B9A56F", "#8C7A47"],
        "strawSunHat" => ["#F8E7A8", "#E8C774", "#C9A24E", "#A8843A"],
        "bobbleBeanie" => ["#FF7A7E", "#E5484D", "#B02A32", "#8F1F27"],
        "eggshellHat" => ["#FFFFFF", "#F3EEF7", "#D9D0E3", "#B79CFF"],
        "watermelonCap" => ["#FF8A94", "#FF5C6C", "#D63A4C", "#2E7A38"],
        _ => ["#FF7A82", "#F0505A", "#B83640", "#9E2E37"],
    }
}

const CAP_P: f32 = 2.3;

#[allow(clippy::too_many_arguments)]
fn cap_point(h: &Head, cx: f32, seat_y: f32, a: f32, hh: f32, f: f32, t: f32) -> P3 {
    let up = (f * PI / 2.0).sin();
    let y = seat_y - hh * up;
    let ay = a * (1.0 - up.powf(CAP_P)).max(0.0).powf(1.0 / CAP_P);
    let q = ring_point(h, y, ay.max(0.5), t);
    P3 { x: q.x + cx, y: q.y, z: q.z }
}

struct CapShape {
    path: Path,
    front: Vec<P3>,
    seat_y: f32,
    top_y: f32,
    cx: f32,
    a: f32,
    h: f32,
}

fn cap_path(h: &Head, c: &CapForm) -> CapShape {
    let an = head_anchors(h);
    let cx = an.rim.cx;
    let seat_y = c.seat * h.ry + h.phys_dy * h.ry * 0.05;
    let a = half_width_at(seat_y, h.rx, h.ry, BODY_EXP) * c.s;
    let hh = c.h * h.ry;
    let mut front = split_ring(&ring_points(h, seat_y, a, 72), true).into_iter().next().unwrap_or_default();
    front.sort_by(|p, q| p.x.total_cmp(&q.x));
    if c.zig > 0.0 {
        for q in front.iter_mut() {
            let u = ((q.x / a + 1.0) * c.zig) % 2.0;
            q.y -= h.r * 0.09 * if u < 1.0 { u } else { 2.0 - u };
        }
    }
    let mut path = Path::new();
    if let Some(f) = front.first() {
        path.move_to(f.x + cx, f.y);
        for q in &front {
            path.line_to(q.x + cx, q.y);
        }
    }
    let n = 96;
    for k in 0..=n {
        let xv = a * (1.0 - 2.0 * k as f32 / n as f32);
        let mut up = (1.0 - (xv / a).abs().powf(CAP_P)).max(0.0).powf(1.0 / CAP_P);
        let mut xx = xv;
        if c.lobes > 0.0 {
            let bump = 1.0 + 0.04 * (xv / a * c.lobes * 0.5 * PI).sin().abs();
            xx *= bump;
            up *= bump;
        }
        path.line_to(xx + cx, seat_y - hh * up);
    }
    path.close();
    let front = front.into_iter().map(|q| P3 { x: q.x + cx, ..q }).collect();
    CapShape { path, front, seat_y, top_y: seat_y - hh, cx, a, h: hh }
}

fn pts_path(pts: &[P3]) -> Path {
    run_path(pts, 0.0)
}

fn draw_cap(x: &mut Ctx, item: &str, h: &Head) {
    let Some(c) = cap_form(item) else { return };
    let cs = cap_path(h, &c);
    let (cx, seat_y, top_y, a, hh) = (cs.cx, cs.seat_y, cs.top_y, cs.a, cs.h);
    let r = h.r;
    let w = a;
    let turn = h.yaw.sin();
    let [hi, mid, lo, lip] = cap_col(item);
    x.save();
    if c.brim > 0.0 {
        draw_brim(x, h, cx, seat_y, a * c.brim, true, hex(mid), hex(lip));
    }
    let g = Paint::Focal {
        focus: (cx - w * 0.35, top_y + (seat_y - top_y) * 0.25),
        centre: (cx, seat_y),
        r0: r * 0.1,
        r1: w * 1.25,
        stops: vec![(0.0, hex(hi)), (0.58, hex(mid)), (1.0, hex(lo))],
    };
    x.fill(&cs.path, &g);
    x.save();
    x.clip(&cs.path);
    x.set_line(Line::ROUND);
    let pt = |f: f32, t: f32| cap_point(h, cx, seat_y, a, hh, f, t);
    match item {
        "acornCap" => {
            let ink = Paint::Solid(Rgba::rgb8(70, 38, 14, 0.55));
            for row in 0..5 {
                let f0 = 0.08 + row as f32 * 0.18;
                let pts: Vec<P3> = (0..=28)
                    .map(|k| pt(f0 + if k % 2 == 1 { 0.09 } else { 0.0 }, -PI / 2.0 + k as f32 / 28.0 * PI - turn * 0.6))
                    .filter(|q| q.z > 0.0)
                    .collect();
                if pts.len() > 1 {
                    x.stroke(&pts_path(&pts), &ink, (r * 0.03).max(0.8));
                }
            }
        }
        "pumpkinCap" => {
            let ink = Paint::Solid(Rgba::rgb8(170, 70, 10, 0.5));
            for rr in -3..=3 {
                let t = rr as f32 * 0.42 - turn * 0.6;
                let pts: Vec<P3> = (0..=12).map(|k| pt(k as f32 / 12.0, t)).filter(|q| q.z > 0.0).collect();
                if pts.len() > 1 {
                    x.stroke(&pts_path(&pts), &ink, (r * 0.035).max(0.8));
                }
            }
        }
        "mushroomCap" => {
            const SPOTS: [(f32, f32, f32); 10] = [(0.25, 0.0, 1.0), (0.3, 0.9, 0.8), (0.3, -0.95, 0.85), (0.6, 0.45, 0.9), (0.6, -0.5, 0.75), (0.82, 0.05, 0.7), (0.2, 1.7, 0.7), (0.22, -1.75, 0.7), (0.55, 1.4, 0.6), (0.55, -1.4, 0.6)];
            for (f, t0, sz) in SPOTS {
                let q = pt(f, t0 - turn * 0.6);
                if q.z <= 0.05 * w {
                    continue;
                }
                let k = (q.z / (0.8 * w)).min(1.0);
                x.fill(&Path::oval(q.x, q.y, r * 0.14 * sz * (0.45 + 0.55 * k), r * 0.115 * sz), &Paint::Solid(hex("#FFF7F0")));
            }
        }
        _ => draw_cap_details(x, item, h, cx, seat_y, a, hh),
    }
    let hl_c = (cx - w * 0.3, top_y + (seat_y - top_y) * 0.3);
    x.fill(&cs.path, &Paint::Radial { centre: hl_c, r0: 0.0, r1: w * 0.45, stops: vec![(0.0, Rgba(1.0, 1.0, 1.0, 0.28)), (1.0, Rgba(1.0, 1.0, 1.0, 0.0))] });
    x.restore();
    if cs.front.len() > 1 {
        x.set_line(Line::ROUND);
        x.stroke(&pts_path(&cs.front), &Paint::Solid(hex(lip)), r * if item == "mushroomCap" || item == "eggshellHat" { 0.05 } else { 0.07 });
    }
    if item == "bobbleBeanie" {
        let tip = pt(1.0, 0.0);
        let pr = r * 0.2;
        let pg = Paint::Focal {
            focus: (tip.x - pr * 0.4, tip.y - pr * 1.2),
            centre: (tip.x, tip.y - pr * 0.7),
            r0: pr * 0.1,
            r1: pr * 1.2,
            stops: vec![(0.0, hex("#FFFFFF")), (1.0, hex("#D9DCE2"))],
        };
        x.fill(&Path::oval(tip.x, tip.y - pr * 0.7, pr, pr), &pg);
    } else if item == "acornCap" || item == "pumpkinCap" {
        let tip = pt(1.0, 0.0);
        let bx = tip.x + turn * w * 0.12;
        let by = top_y + r * 0.03;
        let mut p = Path::new();
        p.move_to(bx, by).quad_to(bx + r * 0.02, by - r * 0.16, bx + r * 0.1, by - r * 0.24);
        x.set_line(Line { round: false, dash: [0.0, 0.0] });
        x.stroke(&p, &Paint::Solid(hex(if item == "acornCap" { "#6B4423" } else { "#4E7A2E" })), r * if item == "acornCap" { 0.07 } else { 0.1 });
        if item == "pumpkinCap" {
            x.save();
            x.translate(bx + r * 0.2, by - r * 0.12);
            x.rotate(-0.4);
            x.fill(&Path::oval(0.0, 0.0, r * 0.13, r * 0.06), &Paint::Solid(hex("#5FB04A")));
            x.restore();
        }
    }
    x.restore();
}

#[allow(clippy::too_many_arguments)]
fn draw_brim(x: &mut Ctx, h: &Head, cx: f32, seat_y: f32, ab: f32, front: bool, fill: Rgba, edge: Rgba) {
    let y = seat_y + h.ry * 0.03;
    let pts = ring_points(h, y, ab, 72);
    let mut p = if front {
        let mut run = split_ring(&pts, true).into_iter().next().unwrap_or_default();
        if run.len() < 2 {
            return;
        }
        run.sort_by(|a, b| a.x.total_cmp(&b.x));
        run_path(&run, cx)
    } else {
        run_path(&pts, cx)
    };
    p.close();
    x.fill(&p, &Paint::Solid(if front { fill } else { edge }));
    if front {
        x.set_line(Line { round: false, dash: [0.0, 0.0] });
        x.stroke(&p, &Paint::Solid(edge), h.r * 0.035);
    }
}

fn draw_cap_back(x: &mut Ctx, item: &str, h: &Head) {
    let Some(c) = cap_form(item) else { return };
    if c.brim <= 0.0 && !c.peak {
        return;
    }
    let cs = cap_path(h, &c);
    let [_, mid, lo, lip] = cap_col(item);
    if c.brim > 0.0 {
        draw_brim(x, h, cs.cx, cs.seat_y, cs.a * c.brim, false, hex(mid), hex(lo));
    }
    if c.peak {
        let y = cs.seat_y + h.ry * 0.02;
        let inner: Vec<P3> = (0..=16).map(|k| ring_point(h, y, cs.a, PI + (k as f32 / 16.0 - 0.5) * 1.5)).collect();
        let outer: Vec<P3> = (0..=16).map(|k| ring_point(h, y + h.ry * 0.14, cs.a * 1.5, PI + (k as f32 / 16.0 - 0.5) * 1.1)).collect();
        let all: Vec<P3> = inner.into_iter().chain(outer.into_iter().rev()).collect();
        let mut p = run_path(&all, cs.cx);
        p.close();
        x.fill(&p, &Paint::Solid(hex(lo)));
        x.set_line(Line { round: false, dash: [0.0, 0.0] });
        x.stroke(&p, &Paint::Solid(hex(lip)), h.r * 0.035);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_cap_details(x: &mut Ctx, item: &str, h: &Head, cx: f32, seat_y: f32, a: f32, hh: f32) {
    let r = h.r;
    let turn = h.yaw.sin();
    let pt = |f: f32, t: f32| cap_point(h, cx, seat_y, a, hh, f, t - turn * 0.6);
    let round = |f: f32| -> Vec<P3> {
        let all: Vec<P3> = (0..64).map(|k| pt(f, -PI + k as f32 / 64.0 * PI * 2.0)).collect();
        let Some(start) = all.iter().position(|q| q.z <= 0.0) else { return all };
        let ring: Vec<P3> = all[start..].iter().chain(&all[..start]).copied().collect();
        let mut best: Vec<P3> = vec![];
        let mut run: Vec<P3> = vec![];
        for q in ring {
            if q.z > 0.0 {
                run.push(q);
            } else {
                if run.len() > best.len() {
                    best = std::mem::take(&mut run);
                }
                run.clear();
            }
        }
        if run.len() > best.len() {
            best = run;
        }
        best
    };
    let meridian = |t: f32, f0: f32, f1: f32| -> Vec<P3> { (0..=12).map(|k| pt(f0 + (f1 - f0) * k as f32 / 12.0, t)).filter(|q| q.z > 0.0).collect() };
    let spots = |x: &mut Ctx, list: &[(f32, f32, f32)], colour: &str, size: f32| {
        for &(f, t, sz) in list {
            let q = pt(f, t);
            if q.z <= 0.05 * a {
                continue;
            }
            let k = (q.z / (0.8 * a)).min(1.0);
            x.fill(&Path::oval(q.x, q.y, r * size * sz * (0.45 + 0.55 * k), r * size * sz * 1.2), &Paint::Solid(hex(colour)));
        }
    };
    let line = |x: &mut Ctx, pts: &[P3], c: Rgba, w: f32| {
        if pts.len() > 1 {
            x.stroke(&pts_path(pts), &Paint::Solid(c), w);
        }
    };
    x.set_line(Line::ROUND);
    match item {
        "strawSunHat" => {
            line(x, &round(0.1), hex("#3FC1C9"), r * 0.12);
            for f in [0.4, 0.62, 0.82] {
                line(x, &round(f), Rgba::rgb8(160, 120, 40, 0.35), (r * 0.02).max(0.8));
            }
        }
        "bucketHat" => {
            x.set_line(Line { round: true, dash: [r * 0.05, r * 0.05] });
            for f in [0.22, 0.5] {
                line(x, &round(f), Rgba::rgb8(120, 100, 50, 0.6), (r * 0.022).max(0.8));
            }
            x.set_line(Line::ROUND);
        }
        "bobbleBeanie" => {
            for rr in -8..=8 {
                line(x, &meridian(rr as f32 * 0.2, 0.26, 0.97), Rgba::rgb8(120, 10, 20, 0.32), (r * 0.03).max(0.8));
            }
            let (lo, hi) = (round(0.0), round(0.26));
            if lo.len() > 1 && hi.len() > 1 {
                let all: Vec<P3> = lo.iter().copied().chain(hi.iter().rev().copied()).collect();
                let mut p = pts_path(&all);
                p.close();
                x.fill(&p, &Paint::Solid(hex("#F4F5F7")));
                for rr in -12..=12 {
                    line(x, &meridian(rr as f32 * 0.14, 0.02, 0.24), Rgba::rgb8(150, 150, 165, 0.45), (r * 0.025).max(0.8));
                }
            }
        }
        "eggshellHat" => {
            spots(x, &[(0.3, 0.2, 1.0), (0.55, -0.6, 0.9), (0.5, 0.9, 0.8), (0.75, 0.1, 0.8), (0.3, -1.2, 0.8)], "#8FD6C3", 0.07);
            spots(x, &[(0.42, -0.2, 0.9), (0.65, 0.55, 0.8), (0.28, 1.3, 0.7)], "#F7A9C8", 0.07);
            spots(x, &[(0.6, -1.1, 0.8), (0.38, 0.65, 0.7)], "#F2C744", 0.07);
            let crack: Vec<P3> = [pt(0.55, -0.35), pt(0.62, -0.22), pt(0.58, -0.08), pt(0.68, 0.05)].into_iter().filter(|q| q.z > 0.0).collect();
            line(x, &crack, Rgba::rgb8(160, 140, 190, 0.8), (r * 0.025).max(0.8));
        }
        "watermelonCap" => {
            line(x, &round(0.03), hex("#3E9C4A"), r * 0.16);
            line(x, &round(0.16), hex("#F4FFF0"), r * 0.045);
            spots(x, &[(0.4, 0.0, 1.0), (0.45, 0.7, 0.9), (0.45, -0.7, 0.9), (0.7, 0.35, 0.8), (0.7, -0.35, 0.8), (0.35, 1.35, 0.8), (0.35, -1.35, 0.8), (0.9, 0.0, 0.7)], "#22302A", 0.05);
        }
        "backwardsCap" => {
            for t in [-1.05, 0.0, 1.05] {
                line(x, &meridian(t, 0.05, 0.98), Rgba::rgb8(120, 20, 30, 0.45), (r * 0.028).max(0.8));
            }
            let arch: Vec<P3> = (0..=12)
                .map(|k| {
                    let u = k as f32 / 12.0;
                    pt((u * PI).sin() * 0.3, (u - 0.5) * 0.7)
                })
                .filter(|q| q.z > 0.0)
                .collect();
            if arch.len() > 1 {
                let p = pts_path(&arch);
                x.fill(&p, &Paint::Solid(Rgba::rgb8(40, 10, 15, 0.35)));
                x.stroke(&p, &Paint::Solid(hex("#2B2F36")), r * 0.05);
            }
            let top = pt(1.0, 0.0);
            x.fill(&Path::oval(top.x, top.y + r * 0.02, r * 0.06, r * 0.06), &Paint::Solid(hex("#C93C45")));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_island::buddy::paint::{Mat, Recorder};

    fn head(yaw: f32) -> Head {
        let mut h = Head::new(36.0, yaw, 0.0, 0.0, 0.0);
        h.ry *= 1.1;
        h
    }

    #[test]
    fn every_item_draws_behind_and_in_front_with_clips_paired() {
        let ids: Vec<&str> = crate::native_island::settings::model::ITEMS.iter().map(|i| i.0).collect();
        assert_eq!(ids.len(), 45);
        for id in ids {
            assert!(item_art(id).is_some(), "{id} has art");
            for yaw in [-1.2f32, -0.5, 0.0, 0.5, 1.2, 3.0] {
                for presence in [0.3f32, 1.0] {
                    let mut r = Recorder::default();
                    {
                        let mut x = Ctx::new(&mut r, Mat::ID);
                        let st = OutfitState { presence, morph: 0.0 };
                        draw_behind(&mut x, id, &head(yaw), &st);
                        draw_front(&mut x, id, &head(yaw), &st);
                    }
                    assert_eq!(r.clips, 0, "{id} at yaw {yaw}");
                    if yaw.abs() < 1.0 {
                        assert!(r.fills + r.strokes > 0, "{id} shows at yaw {yaw}");
                    }
                }
            }
        }
    }

    #[test]
    fn hats_sit_on_his_head_and_neck_items_under_his_eyes() {
        let h = head(0.0);
        let centre = |id: &str| {
            let mut r = Recorder::default();
            {
                let mut x = Ctx::new(&mut r, Mat::ID);
                draw_front(&mut x, id, &h, &OutfitState { presence: 1.0, morph: 0.0 });
            }
            let n = r.points.len() as f32;
            r.points.iter().map(|p| p.1).sum::<f32>() / n
        };
        assert!(centre("bucketHat") < -h.ry * 0.3, "a hat is on top");
        assert!(centre("bowTie") > h.ry * 0.3, "a bow tie is low");
        let e = centre("roundSpecs");
        assert!(e.abs() < h.ry * 0.4, "glasses at his eyes: {e}");
    }

    #[test]
    fn one_per_slot_head_first_and_the_arms_are_cut_from_the_glasses() {
        let worn = combine(&["shades".into(), "bucketHat".into(), "roundSpecs".into(), "bowTie".into(), "nonsense".into()]);
        assert_eq!(worn, vec!["bucketHat", "shades", "bowTie"]);
        assert_eq!(strip_arms("M48 60Q50 58 52 60M28 59H14M72 59H86"), "M48 60Q50 58 52 60");
        assert!(item_art("roundSpecs").unwrap().front.iter().all(|s| !s.d.contains("H14")));
        assert_eq!(growth_lift(&["bucketHat".into()], &head(0.0)) > 0.0, true);
        assert_eq!(growth_lift(&["bowTie".into()], &head(0.0)), 0.0);
    }

    #[test]
    fn a_ring_turns_its_front_with_his_yaw() {
        let h = head(0.0);
        let front = ring_point(&h, 0.0, 30.0, 0.0);
        assert!(front.z > 0.0 && front.x.abs() < 1e-3);
        let turned = ring_point(&head(0.6), 0.0, 30.0, 0.0);
        assert!(turned.x > 1.0, "turning right moves the front right: {}", turned.x);
        assert!(half_width_at(0.0, 41.0, 34.8, BODY_EXP) > 30.0);
    }
}
