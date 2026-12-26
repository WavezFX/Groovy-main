// What grows on the native Groovy (Rust UI stage 6): skins.ts's drawSkinBehind,
// drawSkinBody and drawSkinFront with finish.ts (the soft flame, the heat, the
// embers, the water with its surface, bands and bubbles) and stage6.ts (the
// final forms: the swimmer in the Diamond sea, the petals, gold sparkles and
// diamond flakes, the gem eyes' facets). The boards' shapes come from art.rs.

use std::collections::HashMap;
use std::f32::consts::PI;
use std::sync::OnceLock;

use super::art::{self, boards, draw_shape, draw_shapes, hex_alpha, to_board, Art, Layer, Only, Shape};
use super::engine::Element;
use super::outfits::Head;
use super::paint::{Ctx, Line, Mat, Paint, Path, Rgba};

/// pillow.ts PILLOW_BOW.
const PILLOW_BOW: f32 = 0.1;
const FINAL: u32 = 6;

pub fn look_of(nature: Element) -> &'static str {
    match nature {
        Element::Leaf => "night",
        Element::Flame => "ember",
        Element::Water => "frost",
    }
}

/// skins.ts SIDE_FLAMES: Blaze's stage-4 side flames lick out from his sides (owner, 6 Nov).
const SIDE_FLAMES: [(&str, &str); 4] = [
    ("M24 34C19 31 20 26 23 22C23 27 27 29 24 34Z", "M17 47C12 46 9 43 7 38C11 40 15 41 17 47Z"),
    ("M76 34C81 31 80 26 77 22C77 27 73 29 76 34Z", "M83 47C88 46 91 43 93 38C89 40 85 41 83 47Z"),
    ("M18 46C9 40 11 28 17 22C17 30 24 33 21 42Z", "M18 60C10 57 5 51 4 43C8 47 14 50 19 54Z"),
    ("M82 46C91 40 89 28 83 22C83 30 76 33 79 42Z", "M82 60C90 57 95 51 96 43C92 47 86 50 81 54Z"),
];

const GOLD: &str = "#E0B84A";
const GOLD_HI: &str = "#FFE08A";

/// stage6.ts: one of the board's golden swimmers (left out: one swims at a time).
fn board_swimmer(s: &Shape) -> bool {
    let (f, st) = (s.f_hex.to_uppercase(), s.s_hex.to_uppercase());
    f == GOLD || st == GOLD || f == "#13241A" || (f == "#7FD4FF" && s.s_hex.is_empty() && s.d.contains("A1.3 1.3"))
}

struct Cards {
    growth: HashMap<String, Vec<Art>>,
    last: HashMap<String, Art>,
}

fn cards() -> &'static Cards {
    static C: OnceLock<Cards> = OnceLock::new();
    C.get_or_init(|| {
        let b = boards();
        let mut growth = b.growth.clone();
        if let Some(ember) = growth.get_mut("ember") {
            for a in ember.iter_mut() {
                for s in a.behind.iter_mut().chain(a.body.iter_mut()).chain(a.front.iter_mut()) {
                    if let Some((_, to)) = SIDE_FLAMES.iter().find(|(from, _)| *from == s.d) {
                        s.d = to.to_string();
                        s.path = art::parse_path(to);
                    }
                }
            }
        }
        let mut last = b.stage6.clone();
        if let Some(f) = last.get_mut("frost") {
            f.body.retain(|s| !board_swimmer(s));
        }
        Cards { growth, last }
    })
}

/// The card for a look and stage (skins.ts artFor).
pub fn art_for(look: &str, stage: u32) -> Option<&'static Art> {
    let c = cards();
    if stage >= FINAL {
        c.last.get(look)
    } else {
        c.growth.get(look).and_then(|v| v.get(stage.min(5) as usize))
    }
}

/// stage6.ts GEM_EYES: iris, core, the facets' edge.
pub fn gem_eyes(look: &str) -> (Rgba, Rgba, Rgba) {
    match look {
        "ember" => (Rgba::rgb8(224, 161, 0, 1.0), Rgba::rgb8(255, 216, 74, 1.0), Rgba::rgb8(255, 244, 200, 0.85)),
        "frost" => (Rgba::rgb8(127, 212, 255, 1.0), Rgba::rgb8(207, 243, 255, 1.0), Rgba::rgb8(255, 255, 255, 0.9)),
        _ => (Rgba::rgb8(15, 169, 88, 1.0), Rgba::rgb8(124, 242, 176, 1.0), Rgba::rgb8(210, 255, 228, 0.85)),
    }
}

/// The eyes' colours at a stage (styleAt): the board's for the stage, gems at 6.
pub fn eye_colours(look: &str, stage: u32) -> (Option<Rgba>, Option<Rgba>) {
    if stage >= FINAL {
        let (i, c, _) = gem_eyes(look);
        return (Some(i), Some(c));
    }
    art_for(look, stage).map_or((None, None), |a| (a.iris, a.core))
}

#[derive(Clone, Copy)]
pub struct SkinState {
    /// 1 normally; fades what would clash with a hat.
    pub hatless: f32,
    /// 1 normally; 0 while the body is morphed into the drop box.
    pub shown: f32,
    pub time: f32,
    pub lite: bool,
}

fn phase(st: &SkinState) -> f32 {
    (if st.lite { st.time * 0.5 } else { st.time }) * 1.6
}

/// Behind the body: Blaze's fire round him.
pub fn draw_behind(x: &mut Ctx, nature: Element, stage: u32, h: &Head, st: &SkinState) {
    if st.shown < 0.02 || stage < 1 {
        return;
    }
    draw_layer(x, nature, stage, h, st, Layer::Behind, None);
}

/// On the body: what grows inside it (Tide's water, clipped to his body).
pub fn draw_body(x: &mut Ctx, nature: Element, stage: u32, body: &Path, h: &Head, st: &SkinState) {
    if st.shown < 0.02 || stage < 1 {
        return;
    }
    draw_layer(x, nature, stage, h, st, Layer::Body, Some(body));
    if stage >= FINAL && nature == Element::Water {
        x.save();
        let a = x.alpha();
        x.set_alpha(a * st.shown);
        x.clip(body);
        to_board(x, h.rx, h.ry, h.yaw.sin() * h.rx * 0.8);
        draw_stage6_body(x, st.time);
        x.restore();
    }
}

/// In front: what grows on top (Grove's plant, Blaze's flame, Tide's crest).
pub fn draw_front(x: &mut Ctx, nature: Element, stage: u32, h: &Head, st: &SkinState) {
    if st.shown < 0.02 || stage < 1 {
        return;
    }
    if st.hatless > 0.02 {
        let s2 = SkinState { shown: st.shown * st.hatless, ..*st };
        draw_layer(x, nature, stage, h, &s2, Layer::Front, None);
    }
    if stage >= FINAL {
        x.save();
        let a = x.alpha();
        x.set_alpha(a * st.shown * st.hatless);
        to_board(x, h.rx, h.ry, h.yaw.sin() * h.rx * 0.35);
        draw_stage6_front(x, look_of(nature), st.time, st.lite);
        x.restore();
    }
}

fn animate(x: &mut Ctx, nature: Element, st: &SkinState, layer: Layer) {
    let p = phase(st);
    match (nature, layer) {
        (Element::Leaf, Layer::Front) => {
            x.translate(50.0, 30.0);
            x.rotate(p.sin() * 0.045);
            x.translate(-50.0, -30.0);
        }
        (Element::Flame, l) if l != Layer::Body => sway_flame(x, p, if l == Layer::Behind { 60.0 } else { 31.0 }),
        (Element::Water, Layer::Body) => refract(x, p),
        _ => {}
    }
}

fn draw_layer(x: &mut Ctx, nature: Element, stage: u32, h: &Head, st: &SkinState, layer: Layer, body: Option<&Path>) {
    let look = look_of(nature);
    let shapes: &[Shape] = art_for(look, stage).map_or(&[], |a| a.layer(layer));
    let flame = nature == Element::Flame;
    if shapes.is_empty() && !(flame && layer == Layer::Body && body.is_some() && stage >= 2) {
        return;
    }
    x.save();
    let a = x.alpha();
    x.set_alpha(a * st.shown);
    let shift = h.yaw.sin() * h.rx * if layer == Layer::Body { 0.8 } else { 0.35 };
    match (layer, body) {
        (Layer::Body, Some(body)) => {
            x.save();
            x.clip(body);
            to_board(x, h.rx, h.ry, shift);
            let mut rest: Vec<&Shape> = shapes.iter().collect();
            if flame {
                draw_heat(x, stage);
            } else if nature == Element::Water {
                let (others, deep, fish) = split_sea(shapes);
                draw_water(x, stage, deep, phase(st), st.lite);
                if !fish.is_empty() {
                    draw_pond_fish(x, &fish, phase(st));
                }
                rest = others;
            }
            x.save();
            animate(x, nature, st, layer);
            for s in rest.iter().filter(|s| s.clip) {
                draw_shape(x, s);
            }
            x.restore();
            x.restore();
            to_board(x, h.rx, h.ry, shift);
            for s in rest.iter().filter(|s| !s.clip) {
                draw_shape(x, s);
            }
        }
        _ if flame => {
            if layer == Layer::Front {
                x.translate(0.0, h.ry * PILLOW_BOW);
            }
            to_board(x, h.rx, h.ry, shift);
            x.save();
            animate(x, nature, st, layer);
            draw_flame(x, shapes);
            x.restore();
            if layer == Layer::Front && (2..FINAL).contains(&stage) {
                draw_embers(x, stage, phase(st), st.lite);
            }
        }
        _ => {
            if layer == Layer::Front {
                x.translate(0.0, h.ry * PILLOW_BOW);
            }
            to_board(x, h.rx, h.ry, shift);
            animate(x, nature, st, layer);
            draw_shapes(x, shapes, Only::All);
        }
    }
    x.restore();
}

/// The board's shapes with its flat water, surface and bubbles taken out; the deep colour; the fish.
fn split_sea(shapes: &[Shape]) -> (Vec<&Shape>, &str, Vec<&Shape>) {
    let water = shapes.iter().find(|s| is_water_part(s) && s.f.is_some() && (s.d.contains("V96") || s.d.contains("V98")));
    let fish: Vec<&Shape> = shapes.iter().filter(|s| s.clip && (s.f_hex == "#FFB347" || s.f_hex.to_uppercase() == "#13241A")).collect();
    let rest = shapes.iter().filter(|s| !is_water_part(s) && !fish.iter().any(|f| std::ptr::eq(*f, *s))).collect();
    (rest, water.map_or("#3D9CF5", |w| w.f_hex.as_str()), fish)
}

fn draw_pond_fish(x: &mut Ctx, fish: &[&Shape], t: f32) {
    let k = (t * 0.06) % 2.0;
    let p = if k < 1.0 { k } else { 2.0 - k };
    let e = if p < 0.5 { 2.0 * p * p } else { 1.0 - (-2.0 * p + 2.0).powi(2) / 2.0 };
    x.save();
    let dx = -32.0 * e;
    let turn = if k < 1.0 { 1.0 } else { -1.0 };
    x.translate(62.0 + dx, 80.0 + (t * 0.9).sin() * 1.2);
    x.scale(turn, 1.0);
    x.rotate((t * 2.4).sin() * 0.05);
    x.translate(-62.0, -80.0);
    for s in fish {
        draw_shape(x, s);
    }
    x.restore();
}

// ── finish.ts ────────────────────────────────────────────────────────────────

fn table(i: usize) -> f32 {
    let s = ((i as f64) * 91.17 + 3.7).sin() * 43758.5453;
    (s - s.floor()) as f32
}

/// Smooth value noise in [0, 1).
pub fn noise(t: f32) -> f32 {
    let i = t.floor();
    let f = t - i;
    let i = i as i64;
    let a = table(i.rem_euclid(64) as usize);
    let b = table((i + 1).rem_euclid(64) as usize);
    let k = f * f * (3.0 - 2.0 * f);
    a + (b - a) * k
}

fn is_tongue(s: &Shape) -> bool {
    s.f.is_some() && s.s.is_none() && s.d.contains('C') && !s.d.contains('A')
}

/// finish.ts boundsOf: every second number of the path data is a y.
fn bounds_of(d: &str) -> (f32, f32) {
    let mut ys = vec![];
    let mut n = 0;
    let mut cur = String::new();
    let flush = |cur: &mut String, n: &mut usize, ys: &mut Vec<f32>| {
        if !cur.is_empty() {
            if let Ok(v) = cur.parse::<f32>() {
                if *n % 2 == 1 {
                    ys.push(v);
                }
                *n += 1;
            }
            cur.clear();
        }
    };
    for ch in d.chars() {
        if ch.is_ascii_digit() || (ch == '.' && !cur.contains('.')) {
            cur.push(ch);
        } else {
            flush(&mut cur, &mut n, &mut ys);
            if ch == '-' {
                cur.push('-');
            } else if ch == '.' {
                cur.push('.');
            }
        }
    }
    flush(&mut cur, &mut n, &mut ys);
    let top = ys.iter().copied().fold(f32::MAX, f32::min);
    let bottom = ys.iter().copied().fold(f32::MIN, f32::max);
    (top, bottom)
}

fn sway_flame(x: &mut Ctx, t: f32, base: f32) {
    let lean = (noise(t * 0.55) - 0.5) * 0.16 + (noise(t * 1.7 + 20.0) - 0.5) * 0.05;
    let lift = 1.0 + (noise(t * 1.1 + 40.0) - 0.5) * 0.09;
    x.translate(50.0, base);
    x.transform(Mat([1.0, 0.0, lean, lift, 0.0, 0.0]));
    x.translate(-50.0, -base);
}

fn draw_flame(x: &mut Ctx, shapes: &[Shape]) {
    for s in shapes {
        if !is_tongue(s) {
            draw_shape(x, s);
            continue;
        }
        let (top, bottom) = bounds_of(&s.d);
        let f = &s.f_hex;
        x.save();
        if let Some(o) = s.o {
            let a = x.alpha();
            x.set_alpha(a * o);
        }
        let aura = bottom - top > 50.0;
        if !aura {
            x.set_line(Line::ROUND);
            x.stroke(&s.path, &Paint::Solid(hex_alpha(f, 0.16)), 2.4);
        }
        let paint = if aura {
            Paint::Focal {
                focus: (50.0, 58.0),
                centre: (50.0, 52.0),
                r0: 26.0,
                r1: 40.0 + (58.0 - top) * 0.2,
                stops: vec![(0.0, hex_alpha(f, 0.95)), (0.45, hex_alpha(f, 0.8)), (1.0, hex_alpha(f, 0.0))],
            }
        } else {
            Paint::Linear { from: (0.0, bottom), to: (0.0, top), stops: vec![(0.0, hex_alpha(f, 0.95)), (0.55, hex_alpha(f, 0.85)), (1.0, hex_alpha(f, 0.0))] }
        };
        x.fill(&s.path, &paint);
        x.restore();
    }
}

const SEA_L: f32 = -70.0;
const SEA_R: f32 = 170.0;
const SEA_FLOOR: f32 = 140.0;
const WATER_LEVEL: [Option<f32>; 7] = [None, Some(88.0), Some(77.0), Some(61.0), Some(45.0), Some(34.0), Some(34.0)];

fn draw_heat(x: &mut Ctx, stage: u32) {
    x.save();
    let a = x.alpha();
    x.set_alpha(a * (0.35 + stage as f32 * 0.12).min(1.0));
    let g = Paint::Radial {
        centre: (50.0, 30.0),
        r0: 0.0,
        r1: 42.0,
        stops: vec![(0.0, Rgba::rgb8(255, 150, 60, 0.28)), (0.5, Rgba::rgb8(255, 120, 40, 0.1)), (1.0, Rgba::rgb8(255, 110, 30, 0.0))],
    };
    x.fill(&Path::rect(SEA_L, 0.0, SEA_R - SEA_L, SEA_FLOOR), &g);
    x.restore();
}

fn draw_embers(x: &mut Ctx, stage: u32, t: f32, lite: bool) {
    let n = if lite { 2 } else if stage >= 4 { 5 } else { 3 };
    let height = 10.0 + stage as f32 * 6.0;
    for i in 0..n {
        let life = 2.6 + table(i + 3) * 1.8;
        let k = ((t + table(i + 9) * life) % life) / life;
        let px = 44.0 + table(i) * 12.0 + (noise(t * 0.9 + i as f32 * 7.0) - 0.5) * 6.0 * k;
        let py = 26.0 - k * height;
        let a = (k * PI).sin() * 0.85;
        if a < 0.03 {
            continue;
        }
        let c = if k < 0.5 { Rgba::rgb8(255, 200, 90, a) } else { Rgba::rgb8(255, 140, 50, a) };
        let r = 0.45 + table(i + 5) * 0.4;
        x.fill(&Path::oval(px, py, r, r), &Paint::Solid(c));
    }
}

fn is_water_part(s: &Shape) -> bool {
    if !s.clip {
        return false;
    }
    if s.d.starts_with("M10 ") {
        return true;
    }
    s.f_hex.to_uppercase() == "#FFFFFF" && s.d.contains('A')
}

fn wave(px: f32, t: f32, calm: f32) -> f32 {
    ((px * 0.16 + t * 1.3).sin() * 1.0 + (px * 0.07 - t * 0.8).sin() * 0.6) * calm
}

fn surface(level: f32, t: f32, calm: f32, closed: bool) -> Path {
    let mut p = Path::new();
    p.move_to(SEA_L, level + wave(SEA_L, t, calm));
    let mut px = SEA_L + 6.0;
    while px <= SEA_R {
        p.line_to(px, level + wave(px, t, calm));
        px += 6.0;
    }
    if closed {
        p.line_to(SEA_R, SEA_FLOOR);
        p.line_to(SEA_L, SEA_FLOOR);
        p.close();
    }
    p
}

fn draw_water(x: &mut Ctx, stage: u32, deep: &str, t: f32, lite: bool) {
    let Some(level) = WATER_LEVEL[stage.min(6) as usize] else { return };
    let calm = if stage <= 1 { 0.4 } else { 1.0 };
    let tt = if lite { t * 0.5 } else { t };
    x.save();
    let water = surface(level, tt, calm, true);
    let g = Paint::Linear {
        from: (0.0, level - 2.0),
        to: (0.0, 96.0),
        stops: vec![(0.0, hex_alpha("#8FD0FF", 0.55)), (0.18, hex_alpha(deep, 0.5)), (1.0, hex_alpha(deep, 0.75))],
    };
    x.fill(&water, &g);
    x.save();
    x.clip(&water);
    x.lighter();
    x.set_line(Line::ROUND);
    let bands = if lite { 2 } else { 4 };
    for i in 0..bands {
        let fi = i as f32;
        let y = level + 5.0 + fi * ((96.0 - level) / (bands as f32 + 0.5));
        let sx = (noise(tt * 0.25 + fi * 13.0) - 0.5) * 18.0;
        let mut p = Path::new();
        p.move_to(-50.0 + sx, y);
        p.quad_to(sx, y - 3.0 + (tt * 0.9 + fi).sin() * 2.0, 50.0 + sx, y);
        p.quad_to(100.0 + sx, y + 3.0 - (tt * 0.7 + fi).sin() * 2.0, 150.0 + sx, y);
        x.stroke(&p, &Paint::Solid(Rgba::rgb8(200, 235, 255, 0.13)), 1.2 + table(i + 20) * 1.4);
    }
    x.restore();
    x.stroke(&surface(level, tt, calm, false), &Paint::Solid(Rgba::rgb8(235, 248, 255, 0.7)), 0.9);
    if stage >= 2 {
        draw_bubbles(x, level, tt, if lite { 2 } else { 4 });
    }
    x.restore();
}

fn draw_bubbles(x: &mut Ctx, level: f32, t: f32, n: usize) {
    for i in 0..n {
        let life = 5.0 + table(i + 30) * 4.0;
        let k = ((t + table(i + 34) * life) % life) / life;
        let y = 93.0 - k * (93.0 - level - 2.0);
        let px = 22.0 + table(i + 38) * 56.0 + (t * 1.6 + i as f32 * 2.0).sin() * 1.2;
        let r = 0.7 + table(i + 42) * 0.9;
        let a = (k * 6.0).min((1.0 - k) * 10.0).min(1.0) * 0.75;
        if a < 0.03 {
            continue;
        }
        let o = Path::oval(px, y, r, r);
        x.fill(&o, &Paint::Solid(Rgba(1.0, 1.0, 1.0, a * 0.18)));
        x.stroke(&o, &Paint::Solid(Rgba(1.0, 1.0, 1.0, a)), 0.35);
        x.fill(&Path::oval(px - r * 0.35, y - r * 0.35, r * 0.25, r * 0.25), &Paint::Solid(Rgba(1.0, 1.0, 1.0, a)));
    }
}

fn refract(x: &mut Ctx, t: f32) {
    x.translate((t * 1.1).sin() * 0.35, (t * 0.8).sin() * 0.3);
}

// ── stage6.ts ────────────────────────────────────────────────────────────────

fn hash(i: f64) -> f32 {
    let s = (i * 12.9898 + 78.233).sin() * 43758.5453;
    (s - s.floor()) as f32
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Creature {
    Fish,
    Shark,
    Submarine,
}

fn creature_for(pass: usize) -> Creature {
    let r = hash(pass as f64 * 7.0 + 1.0);
    if r < 0.7 {
        Creature::Fish
    } else if r < 0.9 {
        Creature::Shark
    } else {
        Creature::Submarine
    }
}

const PASS_SECONDS: f32 = 10.0;

/// The creature in his sea at `t`, how far across, and which way; None between passes.
pub fn creature_at(t: f32) -> Option<(Creature, f32, f32)> {
    if t < 0.0 {
        return None;
    }
    let mut start = 2.0f32;
    let mut n = 0usize;
    loop {
        let next = start + PASS_SECONDS + 3.0 + hash(n as f64 * 3.0 + 5.0) * 5.0;
        if next > t {
            break;
        }
        start = next;
        n += 1;
        if n > 1_000_000 {
            return None;
        }
    }
    let into = t - start;
    if start > t || into > PASS_SECONDS {
        return None;
    }
    let dir = if hash(n as f64 * 11.0 + 2.0) < 0.5 { 1.0 } else { -1.0 };
    Some((creature_for(n), into / PASS_SECONDS, dir))
}

fn ease(p: f32) -> f32 {
    if p < 0.5 {
        2.0 * p * p
    } else {
        1.0 - (-2.0 * p + 2.0).powi(2) / 2.0
    }
}

fn gold() -> Paint {
    Paint::Solid(art::color(GOLD).unwrap_or(Rgba(1.0, 0.8, 0.3, 1.0)))
}

fn fish(x: &mut Ctx, wag: f32, big: bool) {
    let (l, h) = if big { (16.0, 5.0) } else { (9.0, 3.6) };
    let mut p = Path::new();
    p.move_to(l * 0.55, 0.0).quad_to(0.0, -h, -l * 0.45, 0.0).quad_to(0.0, h, l * 0.55, 0.0);
    x.fill(&p, &gold());
    let mut tail = Path::new();
    tail.move_to(-l * 0.4, 0.0).line_to(-l * 0.75, -h * 0.8 + wag).line_to(-l * 0.75, h * 0.8 + wag).close();
    x.fill(&tail, &gold());
    if big {
        let mut fin = Path::new();
        fin.move_to(-1.0, -h * 0.85).line_to(2.5, -h * 1.9).line_to(4.0, -h * 0.7);
        x.fill(&fin, &gold());
    }
    x.save();
    let a = x.alpha();
    x.set_alpha(a * 0.6);
    x.fill(&Path::oval(l * 0.05, -h * 0.3, l * 0.28, h * 0.22), &Paint::Solid(art::color(GOLD_HI).unwrap_or(Rgba(1.0, 0.9, 0.5, 1.0))));
    x.restore();
    let r = if big { 0.8 } else { 0.6 };
    x.fill(&Path::oval(l * 0.32, -h * 0.12, r, r), &Paint::Solid(Rgba::rgb8(0x3A, 0x2A, 0x08, 1.0)));
}

fn submarine(x: &mut Ctx, t: f32) {
    x.fill(&Path::oval(0.0, 0.0, 8.0, 3.6), &gold());
    x.fill(&Path::rect(-1.5, -6.5, 4.0, 3.4), &gold());
    let mut p = Path::new();
    p.move_to(1.0, -6.5).line_to(1.0, -8.5).line_to(3.0, -8.5);
    x.set_line(Line { round: false, dash: [0.0, 0.0] });
    x.stroke(&p, &gold(), 0.8);
    for px in [-3.5, 0.0, 3.5] {
        x.fill(&Path::oval(px, 0.0, 1.0, 1.0), &Paint::Solid(Rgba::rgb8(0xCF, 0xF3, 0xFF, 1.0)));
    }
    x.save();
    x.translate(-8.6, 0.0);
    x.scale(1.0, (t * 12.0).sin().abs() + 0.15);
    x.fill(&Path::rect(-0.6, -2.4, 1.2, 4.8), &Paint::Solid(art::color(GOLD_HI).unwrap_or(Rgba(1.0, 0.9, 0.5, 1.0))));
    x.restore();
}

fn draw_stage6_body(x: &mut Ctx, t: f32) {
    let Some((kind, progress, dir)) = creature_at(t) else { return };
    let p = ease(progress);
    let (from, to) = if dir > 0.0 { (6.0, 94.0) } else { (94.0, 6.0) };
    let cx = from + (to - from) * p;
    let cy = 83.0 + (progress * PI * 2.0).sin() * 2.0;
    x.save();
    x.translate(cx, cy);
    x.scale(1.2, 1.2);
    if dir < 0.0 {
        x.scale(-1.0, 1.0);
    }
    x.rotate((progress * PI * 2.0).cos() * 0.12);
    let wag = (t * 9.0).sin() * 1.4;
    match kind {
        Creature::Submarine => submarine(x, t),
        k => fish(x, wag, k == Creature::Shark),
    }
    x.restore();
}

fn draw_stage6_front(x: &mut Ctx, look: &str, t: f32, lite: bool) {
    let n = match look {
        "night" => 5,
        "ember" => 3,
        _ => 4,
    };
    let count = if lite { n.min(2) } else { n };
    let base = match look {
        "night" => 10.0,
        "ember" => 20.0,
        _ => 30.0,
    };
    for i in 0..count {
        let fi = i as f32;
        let seed = hash(i as f64 + base);
        match look {
            "night" => {
                let life = 11.0 + seed * 5.0;
                let k = ((t + seed * life) % life) / life;
                let px = 18.0 + seed * 64.0 + (t * 0.6 + fi).sin() * 6.0;
                let py = 6.0 + k * 70.0;
                x.save();
                let a = x.alpha();
                x.set_alpha(a * (k * 5.0).min((1.0 - k) * 4.0).min(1.0) * 0.9);
                x.translate(px, py);
                x.rotate(t * 0.7 + fi);
                let c = if i % 2 == 1 { Rgba::rgb8(0xFF, 0x9F, 0xC6, 1.0) } else { Rgba::rgb8(0xFF, 0xC1, 0xDA, 1.0) };
                x.fill(&Path::oval(0.0, 0.0, 2.4, 1.3), &Paint::Solid(c));
                x.restore();
            }
            "ember" => {
                let life = 3.0 + seed * 2.0;
                let k = ((t + seed * life) % life) / life;
                let px = 38.0 + seed * 24.0 + (t * 2.0 + fi * 2.0).sin() * 2.0;
                let py = 24.0 - k * 26.0;
                star(x, px, py, 1.4 + seed, (k * PI).sin(), Rgba::rgb8(0xFF, 0xD8, 0x4A, 1.0));
            }
            _ => {
                let life = 4.0 + seed * 3.0;
                let k = ((t + seed * life) % life) / life;
                let px = if i % 2 == 1 { 6.0 + seed * 8.0 } else { 86.0 + seed * 8.0 };
                let py = 30.0 + hash(i as f64 + 40.0) * 50.0;
                star(x, px, py, 1.6 + seed, (k * PI).sin(), Rgba::rgb8(0xCF, 0xF3, 0xFF, 1.0));
            }
        }
    }
}

fn star(x: &mut Ctx, cx: f32, cy: f32, r: f32, a: f32, color: Rgba) {
    if a <= 0.02 {
        return;
    }
    x.save();
    let base = x.alpha();
    x.set_alpha(base * a);
    let mut p = Path::new();
    p.move_to(cx, cy - r * 2.0)
        .line_to(cx + r * 0.5, cy - r * 0.5)
        .line_to(cx + r * 2.0, cy)
        .line_to(cx + r * 0.5, cy + r * 0.5)
        .line_to(cx, cy + r * 2.0)
        .line_to(cx - r * 0.5, cy + r * 0.5)
        .line_to(cx - r * 2.0, cy)
        .line_to(cx - r * 0.5, cy - r * 0.5)
        .close();
    x.fill(&p, &Paint::Solid(color));
    x.restore();
}

/// The facets over a gem eye (the caller clipped to the eye, `w` wide).
pub fn draw_gem_facets(x: &mut Ctx, look: &str, w: f32, h: f32, t: f32) {
    let (_, _, edge) = gem_eyes(look);
    x.save();
    let a = x.alpha();
    x.set_alpha(a * 0.55);
    let mut p = Path::new();
    p.move_to(-w * 0.35, -h * 0.05).line_to(0.0, h * 0.25).line_to(w * 0.35, -h * 0.05);
    p.move_to(0.0, h * 0.25).line_to(0.0, -h * 0.3);
    p.move_to(-w * 0.2, -h * 0.25).line_to(0.0, h * 0.25).line_to(w * 0.2, -h * 0.25);
    x.set_line(Line { round: false, dash: [0.0, 0.0] });
    x.stroke(&p, &Paint::Solid(edge), w * 0.03);
    x.restore();
    let glint = 0.5 + 0.5 * (t * 2.2).sin();
    star(x, -w * 0.12, -h * 0.05, w * 0.05, 0.6 + 0.4 * glint, Rgba(1.0, 1.0, 1.0, 1.0));
    star(x, w * 0.16, h * 0.12, w * 0.035, 0.4 + 0.6 * (1.0 - glint), Rgba(1.0, 1.0, 1.0, 1.0));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_island::buddy::paint::{Mat, Recorder};

    fn head() -> Head {
        Head::new(36.0, 0.0, 0.0, 0.0, 0.0)
    }

    #[test]
    fn every_look_and_stage_draws_something_from_stage_one() {
        for nature in [Element::Leaf, Element::Flame, Element::Water] {
            for stage in 0..=6 {
                let mut r = Recorder::default();
                {
                    let mut x = Ctx::new(&mut r, Mat::ID);
                    let st = SkinState { hatless: 1.0, shown: 1.0, time: 3.0, lite: false };
                    let body = Path::oval(0.0, 0.0, 40.0, 35.0);
                    draw_behind(&mut x, nature, stage, &head(), &st);
                    draw_body(&mut x, nature, stage, &body, &head(), &st);
                    draw_front(&mut x, nature, stage, &head(), &st);
                }
                assert_eq!(r.clips, 0, "clips paired");
                if stage == 0 {
                    assert_eq!(r.fills + r.strokes, 0, "{nature:?} at 0 grows nothing");
                } else {
                    assert!(r.fills > 0, "{nature:?} at {stage} draws");
                }
            }
        }
    }

    #[test]
    fn the_eyes_take_the_boards_colours_and_gems_at_six() {
        assert_eq!(eye_colours("night", 6).0, Some(Rgba::rgb8(15, 169, 88, 1.0)));
        assert_eq!(eye_colours("night", 0).0, art::color("#46EB78"));
        assert!(eye_colours("frost", 3).0.is_some());
    }

    #[test]
    fn blazes_side_flames_are_moved_and_the_boards_swimmers_left_out() {
        let ember = &cards().growth["ember"];
        assert!(ember.iter().flat_map(|a| a.behind.iter().chain(&a.front)).all(|s| SIDE_FLAMES.iter().all(|(from, _)| *from != s.d)));
        assert!(!cards().last["frost"].body.iter().any(board_swimmer));
        assert!(boards().stage6["frost"].body.iter().any(board_swimmer));
    }

    #[test]
    fn a_creature_swims_through_and_the_noise_stays_in_range() {
        assert!(creature_at(1.0).is_none());
        assert!(creature_at(3.0).is_some());
        for i in 0..200 {
            let v = noise(i as f32 * 0.37 - 20.0);
            assert!((0.0..1.0).contains(&v));
        }
        assert_eq!(bounds_of("M10 20L30 -5Z"), (-5.0, 20.0));
    }
}
