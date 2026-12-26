// Groovy's character engine, native (Rust UI stage 6): src/mochi/engine.ts's
// BotEngine for the main Groovy on the desktop, ported line for line where it
// draws him there: the pillow body with its glow, the almond eyes and the mood
// glyphs, the mouth, the element wisps, the halo, the state tag on its string,
// the particles, the dance, and every move (acts on springs, glides, blinks,
// pokes, three pokes → dizzy, emotes, the greeting). Every spring snaps to its
// target, so at rest `moving()` is false and nothing asks for a frame.
//
// Also his wardrobe (outfits.rs: what he wears, one item per slot, arriving
// and leaving as the web's do), what grows on him (growth.rs) and the user's
// own colours (appearance.ts styleWith). Not here (the island's own): the
// corner minis and their life scheduler, the drop slot's morph.

use std::f32::consts::PI;

use super::growth::{self, SkinState};
use super::outfits::{self, Head, OutfitState};
use super::paint::{Ctx, Paint, Path, Rgba};
use crate::native_island::life::Rng;

// ── Motion (src/mochi/motion.ts) ──────────────────────────────────────────────

pub fn ease_out(t: f32) -> f32 {
    let u = t.clamp(0.0, 1.0);
    1.0 - (1.0 - u).powi(3)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    pub v: f32,
    pub vel: f32,
}

pub fn step_spring(s: &mut Spring, target: f32, hz: f32, zeta: f32, dt: f32, eps: f32) {
    if s.v == target && s.vel == 0.0 {
        return;
    }
    let w = 2.0 * PI * hz;
    let mut left = dt.min(0.1);
    while left > 0.0 {
        let h = left.min(1.0 / 120.0);
        s.vel += (w * w * (target - s.v) - 2.0 * zeta * w * s.vel) * h;
        s.v += s.vel * h;
        left -= h;
    }
    if (target - s.v).abs() < eps && s.vel.abs() < eps * w {
        s.v = target + 0.0;
        s.vel = 0.0;
    }
}

pub fn breath(t: f32, period: f32) -> f32 {
    let p = ((t % period) + period) % period / period;
    let in_end = 1.6 / 4.2;
    let hold_end = 1.9 / 4.2;
    if p < in_end {
        return 0.5 - 0.5 * (p / in_end * PI).cos();
    }
    if p < hold_end {
        return 1.0;
    }
    0.5 + 0.5 * ((p - hold_end) / (1.0 - hold_end) * PI).cos()
}

pub fn envelope(age: f32, rise: f32, hold: f32, fall: f32) -> f32 {
    if age <= 0.0 {
        return 0.0;
    }
    if age < rise {
        return ease_out(age / rise);
    }
    if age < rise + hold {
        return 1.0;
    }
    let f = age - rise - hold;
    if f >= fall {
        0.0
    } else {
        1.0 - ease_out(f / fall)
    }
}

pub fn flicker(t: f32, seed: f32) -> f32 {
    (t * 7.3 + seed).sin() * 0.5 + (t * 13.1 + seed * 2.1).sin() * 0.3 + (t * 23.7 + seed * 0.7).sin() * 0.2
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

const PILLOW_BOW: f32 = 0.1;
const EYE_P: f32 = -0.12;
pub const WISP_SCALE: f32 = 0.85;
pub const DANCE_BPM: f32 = 104.0;
const INK: Rgba = Rgba(14.0 / 255.0, 22.0 / 255.0, 18.0 / 255.0, 1.0);

// ── Looks (src/mochi/skins.ts) ────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    Leaf,
    Flame,
    Water,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub body_top: Rgba,
    pub body_bottom: Rgba,
    pub rim_glow: Rgba,
    pub eye_ink: Rgba,
    pub eye_glow: Rgba,
    pub iris: Rgba,
    pub iris_core: Rgba,
    pub nature: Element,
}

const fn c(r: u8, g: u8, b: u8, a: f32) -> Rgba {
    Rgba::rgb8(r, g, b, a)
}

const fn f(r: f32, g: f32, b: f32) -> Rgba {
    Rgba(r, g, b, 1.0)
}

fn looks(look: &str) -> (Style, Style) {
    let night = Style {
        body_top: f(0.93, 0.99, 0.94),
        body_bottom: f(0.7, 0.9, 0.76),
        rim_glow: c(70, 240, 130, 1.0),
        eye_ink: c(150, 255, 185, 1.0),
        eye_glow: c(80, 255, 140, 0.95),
        iris: c(70, 235, 120, 1.0),
        iris_core: c(215, 255, 225, 1.0),
        nature: Element::Leaf,
    };
    match look {
        "ember" | "blaze" => {
            let s = Style {
                body_top: f(0.99, 0.975, 0.965),
                body_bottom: f(0.88, 0.82, 0.79),
                rim_glow: c(255, 120, 50, 0.85),
                eye_ink: c(255, 190, 120, 1.0),
                eye_glow: c(255, 120, 40, 0.95),
                iris: c(255, 110, 40, 1.0),
                iris_core: c(255, 230, 190, 1.0),
                nature: Element::Flame,
            };
            (s, Style { body_top: f(0.995, 0.97, 0.94), body_bottom: f(0.93, 0.8, 0.7), ..s })
        }
        "frost" | "tide" => {
            let s = Style {
                body_top: f(0.97, 0.98, 0.995),
                body_bottom: f(0.8, 0.85, 0.93),
                rim_glow: c(80, 170, 255, 0.85),
                eye_ink: c(150, 220, 255, 1.0),
                eye_glow: c(70, 170, 255, 0.95),
                iris: c(60, 160, 255, 1.0),
                iris_core: c(215, 240, 255, 1.0),
                nature: Element::Water,
            };
            (s, Style { body_top: f(0.96, 0.98, 1.0), body_bottom: f(0.82, 0.88, 0.96), ..s })
        }
        _ => (
            night,
            Style {
                body_top: f(0.9, 0.97, 0.86),
                body_bottom: f(0.6, 0.82, 0.56),
                rim_glow: c(110, 225, 95, 0.95),
                eye_ink: c(170, 240, 140, 1.0),
                eye_glow: c(120, 220, 90, 0.9),
                iris: c(110, 215, 90, 1.0),
                iris_core: c(230, 255, 200, 1.0),
                nature: Element::Leaf,
            },
        ),
    }
}

/// styleAt: the look's colours moved toward its grown look's, stage 0…6.
pub fn style_at(look: &str, stage: u32) -> Style {
    let (a, b) = looks(look);
    let k = stage.min(5) as f32 / 5.0;
    Style {
        body_top: a.body_top.mix(b.body_top, k),
        body_bottom: a.body_bottom.mix(b.body_bottom, k),
        rim_glow: a.rim_glow.mix(b.rim_glow, k),
        eye_ink: a.eye_ink.mix(b.eye_ink, k),
        eye_glow: a.eye_glow.mix(b.eye_glow, k),
        iris: a.iris.mix(b.iris, k),
        iris_core: a.iris_core.mix(b.iris_core, k),
        nature: a.nature,
    }
}

/// The user's colours (appearance.ts Appearance); None keeps the look's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Appearance {
    pub body: Option<Rgba>,
    pub body2: Option<Rgba>,
    pub glow: Option<Rgba>,
    pub eyes: Option<Rgba>,
}

impl Appearance {
    /// From the wardrobe's stored appearance ({ body, body2, glow, eyes } as "#rrggbb").
    pub fn from_json(v: &serde_json::Value) -> Appearance {
        let hex = |k: &str| {
            let s = v[k].as_str().unwrap_or("");
            if s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit()) {
                super::art::color(s)
            } else {
                None
            }
        };
        Appearance { body: hex("body"), body2: hex("body2"), glow: hex("glow"), eyes: hex("eyes") }
    }
}

/// appearance.ts lighten, on 0…255 channels rounded as the web rounds them.
fn lighten(c: Rgba, t: f32) -> Rgba {
    let ch = |v: f32| {
        let b = (v * 255.0).round();
        (b + (255.0 - b) * t).round() / 255.0
    };
    Rgba(ch(c.0), ch(c.1), ch(c.2), 1.0)
}

/// styleAt with the board's eye colours for the stage (gems at 6), then styleWith's colours.
pub fn style_full(look: &str, stage: u32, a: &Appearance) -> Style {
    let mut s = style_at(look, stage);
    let (iris, core) = growth::eye_colours(growth::look_of(s.nature), stage.min(6));
    if let Some(i) = iris {
        s.iris = i;
    }
    if let Some(c) = core {
        s.iris_core = c;
    }
    if let Some(b) = a.body {
        s.body_top = b;
        s.body_bottom = a.body2.unwrap_or(Rgba(b.0 * 0.86, b.1 * 0.86, b.2 * 0.86, 1.0));
    } else if let Some(b2) = a.body2 {
        s.body_bottom = b2;
    }
    if let Some(g) = a.glow {
        s.rim_glow = g.alpha(0.9);
    }
    if let Some(e) = a.eyes {
        s.iris = e.alpha(1.0);
        s.eye_ink = lighten(e, 0.45);
        s.eye_glow = e.alpha(0.95);
        s.iris_core = lighten(e, 0.8);
    }
    s
}

/// skins.ts's SHAPE and FACE: one pillow for every look.
const SHAPE_W: f32 = 1.0;
const SHAPE_H: f32 = 1.1;
const SHAPE_EXP: f32 = 3.0;
const FACE_EYE_W: f32 = 3.0;
const FACE_EYE_H: f32 = 1.75;
const FACE_EYE_SP: f32 = 0.47;
const FACE_EYE_Y: f32 = 0.1;
const FACE_EYE_TILT: f32 = -0.22;

// ── States ───────────────────────────────────────────────────────────────────

/// Every mood eye of the engine (dot, star and cup are the island's: drop slot, minis).
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eye {
    Pill,
    Wide,
    Dot,
    Line,
    Flat,
    Happy,
    Closed,
    Spiral,
    Heart,
    Star,
    Tired,
    Wink,
    Cup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeKind {
    Dots,
    Bang,
    Question,
    Dot,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Badge {
    pub kind: BadgeKind,
    pub color: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StateLook {
    pub color: Rgba,
    pub tint: f32,
    pub eye: Eye,
    pub badge: Option<BadgeKind>,
    pub lean: f32,
    pub tilt: f32,
    pub loops: bool,
}

/// BOT_STATES: the colour, tint, eyes, tag, lean and tilt of each state.
pub fn state_look(name: &str) -> StateLook {
    let st = |color: Rgba, tint: f32, eye: Eye, badge: Option<BadgeKind>| StateLook { color, tint, eye, badge, lean: 0.0, tilt: 0.0, loops: false };
    match name {
        "working" => st(f(0.27, 0.66, 0.98), 0.66, Eye::Pill, Some(BadgeKind::Dots)),
        "thinking" => st(f(0.6, 0.42, 0.95), 0.66, Eye::Pill, Some(BadgeKind::Dots)),
        "searching" => StateLook { loops: true, ..st(f(0.36, 0.5, 0.96), 0.66, Eye::Pill, Some(BadgeKind::Dots)) },
        "approval" => StateLook { lean: 0.08, loops: true, ..st(f(0.98, 0.7, 0.2), 0.72, Eye::Wide, Some(BadgeKind::Bang)) },
        "question" => StateLook { tilt: 0.122, ..st(f(0.2, 0.84, 0.86), 0.7, Eye::Pill, Some(BadgeKind::Question)) },
        "error" => st(f(0.95, 0.33, 0.36), 0.74, Eye::Flat, Some(BadgeKind::Dot)),
        "finished" => st(f(0.3, 0.88, 0.55), 0.3, Eye::Happy, Some(BadgeKind::Dot)),
        "ratelimit" => StateLook { loops: true, ..st(f(0.98, 0.56, 0.26), 0.66, Eye::Tired, Some(BadgeKind::Dot)) },
        "sleeping" => StateLook { loops: true, ..st(f(0.55, 0.64, 0.74), 0.3, Eye::Closed, None) },
        "dizzy" => st(f(0.93, 0.5, 0.74), 0.64, Eye::Spiral, None),
        _ => st(f(0.88, 0.95, 0.9), 0.0, Eye::Pill, None),
    }
}

/// The state names BotEngine knows (anything else reads as idle).
pub const STATES: [&str; 11] = ["idle", "working", "thinking", "searching", "approval", "question", "error", "finished", "ratelimit", "sleeping", "dizzy"];

fn state_name(name: &str) -> &'static str {
    STATES.iter().copied().find(|s| *s == name).unwrap_or("idle")
}

pub fn emote_eye(emote: &str) -> Eye {
    match emote {
        "love" | "happy" => Eye::Happy,
        "surprised" => Eye::Wide,
        "wink" => Eye::Wink,
        "yawn" => Eye::Tired,
        "annoyed" => Eye::Line,
        _ => Eye::Pill,
    }
}

// ── Engine ───────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, Default)]
pub struct Offsets {
    pub yaw: f32,
    pub pitch: f32,
    pub tilt: f32,
    pub sx: f32,
    pub sy: f32,
    pub oy: f32,
    pub ox: f32,
    pub es: f32,
    pub bow: f32,
    pub close: f32,
    pub over: f32,
    pub glow: f32,
    pub flare: f32,
    pub drop: f32,
    pub wave: f32,
    pub flick_l: f32,
    pub flick_r: f32,
}

type Fx = Box<dyn Fn(f32, &mut Offsets)>;
type Done = Box<dyn FnOnce(&mut Engine)>;

struct Act {
    id: u64,
    t0: f64,
    dur: f64,
    fx: Fx,
    done: Option<Done>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GlideKey {
    Roll,
    OutfitPresence,
    Hands,
    Blush,
    BadgeS,
    Tint,
}

struct Glide {
    key: GlideKey,
    from: f32,
    to: f32,
    t0: f64,
    dur: f64,
    done: Option<Done>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleKind {
    Fleck,
    Ember,
    Bubble,
    Drop,
    Z,
    Ring,
}

#[derive(Clone, Copy, Debug)]
struct Particle {
    kind: ParticleKind,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    age: f32,
    life: f32,
    seed: f32,
    size: f32,
    spiral: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct WispPose {
    x: Spring,
    y: Spring,
    r: Spring,
}

/// What the engine asks of whoever shows him: sounds, and three pokes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    Sound(&'static str),
    Dizzy,
}

pub struct Engine {
    // What is drawn.
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub tilt: f32,
    pub open: f32,
    pub sx: f32,
    pub sy: f32,
    pub oy: f32,
    pub ox: f32,
    pub tint: f32,
    pub hands: f32,
    pub blush: f32,
    pub es: f32,
    pub badge_s: f32,
    pub look: String,
    pub stage: u32,
    style: Style,
    /// The user's colours (appearance.ts), over the look's.
    appearance: Appearance,
    /// What he wears: the first item, and the others (appearance.ts combine()), as the web's snapshot.
    pub outfit: String,
    outfit_target: String,
    pub outfit_presence: f32,
    pub layers: Vec<String>,
    /// Fewer particles and calmer motion, no breath: Windows' animation effects off.
    pub lite: bool,
    phys_dx: f32,
    soft_x: Spring,
    phys_dy: f32,
    soft_y: Spring,
    swing: f32,
    swing_s: Spring,
    prev_oy: f32,
    prev_yaw: f32,
    prev_roll: f32,
    tg_yaw: f32,
    tg_pitch: f32,
    tg_tilt: f32,
    pub dancing: bool,
    pub dancing_level: f32,
    col: Rgba,
    col_t: Rgba,
    pub state: &'static str,
    cfg: StateLook,
    eye_override: Option<Eye>,
    eye_override_until: f64,
    badge: Option<Badge>,
    badge_key: Option<(BadgeKind, [u8; 3])>,
    badge_swing: Spring,
    vel: [f32; 9],
    bow: f32,
    glides: Vec<Glide>,
    acts: Vec<Act>,
    next_act: u64,
    particles: Vec<Particle>,
    eye_x: Spring,
    eye_y: Spring,
    glow: f32,
    wisp: [WispPose; 2],
    pub look_x: f32,
    pub look_y: f32,
    /// Pointing at a mark on the screen: a unit vector (y down).
    pub point_at: Option<(f32, f32)>,
    last_look: (f32, f32, f32),
    t0: f64,
    next_blink: f64,
    next_gesture: f64,
    next_ambient: f64,
    wave_until: f64,
    wave_start: f64,
    slap_times: Vec<f64>,
    held_breath: f64,
    greet_acts: Vec<u64>,
    roll_total: f32,
    now: f64,
    rng: Rng,
    out: Vec<Out>,
}

// Spring speeds, by value.
const V_YAW: usize = 0;
const V_PITCH: usize = 1;
const V_TILT: usize = 2;
const V_SX: usize = 3;
const V_SY: usize = 4;
const V_OY: usize = 5;
const V_OX: usize = 6;
const V_ES: usize = 7;
const V_BOW: usize = 8;

impl Engine {
    pub fn new(now: f64, seed: u64) -> Engine {
        let mut rng = Rng::new(seed);
        let r = |rng: &mut Rng, a: f64, b: f64| a + rng.next() * (b - a);
        let t0 = now - rng.next() * 5.0;
        let next_blink = now + r(&mut rng, 1.5, 3.5);
        let next_gesture = now + r(&mut rng, 20.0, 40.0);
        let cfg = state_look("idle");
        Engine {
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            tilt: 0.0,
            open: 1.0,
            sx: 1.0,
            sy: 1.0,
            oy: 0.0,
            ox: 0.0,
            tint: 0.0,
            hands: 0.0,
            blush: 0.0,
            es: 1.0,
            badge_s: 0.0,
            look: "night".into(),
            stage: 0,
            style: style_full("night", 0, &Appearance::default()),
            lite: false,
            phys_dx: 0.0,
            soft_x: Spring::default(),
            phys_dy: 0.0,
            soft_y: Spring::default(),
            swing: 0.0,
            swing_s: Spring::default(),
            prev_oy: 0.0,
            appearance: Appearance::default(),
            outfit: String::new(),
            outfit_target: String::new(),
            outfit_presence: 0.0,
            layers: Vec::new(),
            prev_yaw: 0.0,
            prev_roll: 0.0,
            tg_yaw: 0.0,
            tg_pitch: 0.0,
            tg_tilt: 0.0,
            dancing: false,
            dancing_level: 0.0,
            col: cfg.color,
            col_t: cfg.color,
            state: "idle",
            cfg,
            eye_override: None,
            eye_override_until: 0.0,
            badge: None,
            badge_key: None,
            badge_swing: Spring::default(),
            vel: [0.0; 9],
            bow: PILLOW_BOW,
            glides: Vec::new(),
            acts: Vec::new(),
            next_act: 1,
            particles: Vec::new(),
            eye_x: Spring::default(),
            eye_y: Spring::default(),
            glow: 1.0,
            wisp: [
                WispPose { x: Spring { v: -1.08, vel: 0.0 }, y: Spring { v: 0.7, vel: 0.0 }, r: Spring::default() },
                WispPose { x: Spring { v: 1.08, vel: 0.0 }, y: Spring { v: 0.7, vel: 0.0 }, r: Spring::default() },
            ],
            look_x: 0.0,
            look_y: 0.0,
            point_at: None,
            last_look: (0.0, 0.0, 0.0),
            t0,
            next_blink,
            next_gesture,
            next_ambient: 0.0,
            wave_until: 0.0,
            wave_start: 0.0,
            slap_times: Vec::new(),
            held_breath: 0.0,
            greet_acts: Vec::new(),
            roll_total: 0.0,
            now,
            rng,
            out: Vec::new(),
        }
    }

    fn rand(&mut self, a: f64, b: f64) -> f64 {
        a + self.rng.next() * (b - a)
    }

    fn coin(&mut self) -> bool {
        self.rng.next() < 0.5
    }

    /// What it asked for since the last call (sounds, dizzy).
    pub fn take_out(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.out)
    }

    fn sound(&mut self, name: &'static str) {
        self.out.push(Out::Sound(name));
    }

    // ── Building blocks ──────────────────────────────────────────────────────

    fn act(&mut self, dur: f64, fx: impl Fn(f32, &mut Offsets) + 'static, delay: f64, done: Option<Done>) -> u64 {
        let id = self.next_act;
        self.next_act += 1;
        self.acts.push(Act { id, t0: self.now + delay, dur, fx: Box::new(fx), done });
        id
    }

    /// A pause, then `done` (canvas code's `act(0.01, () => {}, delay, done)`).
    fn later(&mut self, delay: f64, done: impl FnOnce(&mut Engine) + 'static) -> u64 {
        self.act(0.01, |_, _| {}, delay, Some(Box::new(done)))
    }

    fn get(&self, k: GlideKey) -> f32 {
        match k {
            GlideKey::Roll => self.roll,
            GlideKey::OutfitPresence => self.outfit_presence,
            GlideKey::Hands => self.hands,
            GlideKey::Blush => self.blush,
            GlideKey::BadgeS => self.badge_s,
            GlideKey::Tint => self.tint,
        }
    }

    fn set(&mut self, k: GlideKey, v: f32) {
        match k {
            GlideKey::Roll => self.roll = v,
            GlideKey::OutfitPresence => self.outfit_presence = v,
            GlideKey::Hands => self.hands = v,
            GlideKey::Blush => self.blush = v,
            GlideKey::BadgeS => self.badge_s = v,
            GlideKey::Tint => self.tint = v,
        }
    }

    pub fn glide(&mut self, key: GlideKey, to: f32, ms: f64, done: Option<Done>) {
        self.glides.retain(|g| g.key != key);
        let from = self.get(key);
        self.glides.push(Glide { key, from, to, t0: self.now, dur: (ms / 1000.0).max(0.001), done });
    }

    fn chase(&mut self, which: usize, target: f32, hz: f32, zeta: f32, dt: f32) {
        let v = match which {
            V_YAW => self.yaw,
            V_PITCH => self.pitch,
            V_TILT => self.tilt,
            V_SX => self.sx,
            V_SY => self.sy,
            V_OY => self.oy,
            V_OX => self.ox,
            _ => self.es,
        };
        let mut s = Spring { v, vel: self.vel[which] };
        step_spring(&mut s, target, hz, zeta, dt, 0.0005);
        self.vel[which] = s.vel;
        match which {
            V_YAW => self.yaw = s.v,
            V_PITCH => self.pitch = s.v,
            V_TILT => self.tilt = s.v,
            V_SX => self.sx = s.v,
            V_SY => self.sy = s.v,
            V_OY => self.oy = s.v,
            V_OX => self.ox = s.v,
            _ => self.es = s.v,
        }
    }

    // ── What he shows ────────────────────────────────────────────────────────

    pub fn set_look(&mut self, look: &str, stage: u32, animated: bool) {
        let stage = stage.min(6);
        if look == self.look && stage == self.stage {
            return;
        }
        self.look = look.to_string();
        self.stage = stage;
        self.style = style_full(look, stage, &self.appearance);
        if animated {
            self.squash();
        }
    }

    /// Turned and nodded at once, with nothing to spring back (the compare sheets' pose).
    pub fn pose(&mut self, yaw: f32, pitch: f32) {
        self.yaw = yaw;
        self.tg_yaw = yaw;
        self.pitch = pitch;
        self.tg_pitch = pitch;
    }

    /// The user's own colours (the wardrobe's), over the look's.
    pub fn set_appearance(&mut self, a: Appearance) {
        if a != self.appearance {
            self.appearance = a;
            self.style = style_full(&self.look.clone(), self.stage, &self.appearance);
        }
    }

    /// Dresses him (BotEngine.setOutfit): the old item lifts off, the new one settles on with a squash.
    pub fn set_outfit(&mut self, next: &str, animated: bool) {
        let next = if next == "none" { "" } else { next };
        if next == self.outfit_target {
            return;
        }
        self.outfit_target = next.to_string();
        self.glides.retain(|g| g.key != GlideKey::OutfitPresence);
        let n = next.to_string();
        let enter = move |e: &mut Engine| {
            e.outfit = n;
            e.glide(GlideKey::OutfitPresence, 1.0, 340.0, Some(Box::new(|e: &mut Engine| e.squash())));
        };
        if !animated {
            self.outfit = next.to_string();
            self.outfit_presence = if next.is_empty() { 0.0 } else { 1.0 };
        } else if next.is_empty() {
            self.glide(GlideKey::OutfitPresence, 0.0, 170.0, Some(Box::new(|e: &mut Engine| e.outfit.clear())));
        } else if self.outfit.is_empty() {
            self.outfit_presence = 0.0;
            enter(self);
        } else {
            self.glide(GlideKey::OutfitPresence, 0.0, 170.0, Some(Box::new(enter)));
        }
    }

    /// Wearing something visible: the body then turns as one piece when it rolls.
    fn rigid_roll(&self) -> bool {
        !self.outfit.is_empty() && self.outfit_presence > 0.05
    }

    pub fn set_state(&mut self, next: &str, force: bool) {
        let next = state_name(next);
        if self.state == next && !force {
            return;
        }
        let prev = self.state;
        self.state = next;
        self.cfg = state_look(next);
        self.col_t = self.cfg.color;
        self.glide(GlideKey::Tint, self.cfg.tint, 320.0, None);
        self.tg_tilt = self.cfg.tilt;
        let badge = self.cfg.badge.map(|kind| Badge { kind, color: self.cfg.color });
        self.set_badge(badge);
        match next {
            "finished" => {
                self.puff();
                self.later(0.25, |e| e.pop(5));
            }
            "error" => self.twitch(3),
            "approval" => {
                self.act(0.5, |a, o| o.oy += 0.05 * envelope(a, 0.12, 0.0, 0.38), 0.0, None);
            }
            "dizzy" => self.do_roll(1400.0, 2.0),
            "question" => {
                self.act(0.6, |a, o| o.flick_r += envelope(a, 0.15, 0.1, 0.35), 0.0, None);
                self.blink();
            }
            "ratelimit" => self.emit(ParticleKind::Drop, 1, false),
            "sleeping" => self.yawn_move(1.2),
            _ => {
                if prev != next {
                    self.blink();
                }
            }
        }
    }

    fn set_badge(&mut self, b: Option<Badge>) {
        let key = b.map(|b| (b.kind, [(b.color.0 * 255.0) as u8, (b.color.1 * 255.0) as u8, (b.color.2 * 255.0) as u8]));
        if key == self.badge_key {
            return;
        }
        self.badge_key = key;
        self.glide(
            GlideKey::BadgeS,
            0.0,
            110.0,
            Some(Box::new(move |e: &mut Engine| {
                e.badge = b;
                if b.is_some() {
                    e.badge_swing.vel += 3.2;
                    e.glide(GlideKey::BadgeS, 1.0, 260.0, None);
                }
            })),
        );
    }

    /// A blink in the look's own manner.
    pub fn blink(&mut self) {
        match self.style.nature {
            Element::Flame => {
                self.act(
                    0.36,
                    |a, o| {
                        o.glow += envelope(a, 0.09, 0.06, 0.2);
                        o.close += envelope(a - 0.09, 0.07, 0.0, 0.12);
                    },
                    0.0,
                    None,
                );
            }
            Element::Water => {
                self.act(
                    0.62,
                    |a, o| {
                        o.close += envelope(a, 0.16, 0.0, 0.22);
                        if a > 0.3 {
                            o.es += 0.04 * ((a - 0.3) * 30.0).sin() * (1.0 - (a - 0.3) / 0.3).max(0.0);
                        }
                    },
                    0.0,
                    None,
                );
            }
            Element::Leaf => {
                self.act(
                    0.26,
                    |a, o| {
                        o.close += envelope(a, 0.07, 0.0, 0.11);
                        if a > 0.15 {
                            o.over += 0.07 * ((a - 0.15) / 0.11 * PI).sin();
                        }
                    },
                    0.0,
                    None,
                );
            }
        }
    }

    pub fn squash(&mut self) {
        self.act(
            0.5,
            |a, o| {
                let k = envelope(a, 0.07, 0.0, 0.3);
                o.sy -= 0.12 * k;
                o.sx += 0.09 * k;
                o.bow += 0.06 * envelope(a, 0.05, 0.02, 0.2) - 0.04 * envelope(a - 0.12, 0.08, 0.0, 0.25);
            },
            0.0,
            None,
        );
    }

    /// A poke: squash, a shove; three inside 1.7 s and he is dizzy.
    pub fn slap(&mut self) {
        self.interrupt_greet();
        if self.state == "dizzy" {
            return;
        }
        let t = self.now;
        self.slap_times.retain(|s| t - s < 1.7);
        self.slap_times.push(t);
        self.sound("slap");
        self.squash();
        let push = if self.coin() { 1.6 } else { -1.6 };
        let shove = if self.coin() { 0.8 } else { -0.8 };
        self.soft_x.vel += shove;
        self.vel[V_OX] += push;
        if self.slap_times.len() >= 3 {
            self.slap_times.clear();
            self.out.push(Out::Dizzy);
        } else {
            self.eye_override = Some(Eye::Line);
            self.eye_override_until = t + 0.8;
            self.later(0.06, |e| e.sound("annoyed"));
        }
    }

    pub fn do_roll(&mut self, ms: f64, turns: f32) {
        self.roll = 0.0;
        self.roll_total = PI * 2.0 * turns;
        self.act(
            0.25,
            |a, o| {
                o.sy -= 0.06 * envelope(a, 0.08, 0.0, 0.17);
                o.sx += 0.04 * envelope(a, 0.08, 0.0, 0.17);
            },
            0.0,
            None,
        );
        self.glide(GlideKey::Roll, PI * 2.0 * turns, ms, Some(Box::new(|e: &mut Engine| e.roll = 0.0)));
    }

    /// Hello: a puff, then a two-beat wisp wave.
    #[allow(dead_code)]
    pub fn greet(&mut self) {
        let t = self.now;
        self.wave_start = t + 0.3;
        self.wave_until = t + 1.5;
        self.eye_override = Some(Eye::Happy);
        self.eye_override_until = t + 1.9;
        self.puff();
        self.glide(GlideKey::Hands, 1.0, 260.0, None);
        let a = self.act(1.2, |a, o| o.wave += envelope(a, 0.18, 0.8, 0.22), 0.3, None);
        let b = self.later(0.25, |e| e.sound("greet"));
        let c = self.later(1.5, |e| e.glide(GlideKey::Hands, 0.0, 220.0, None));
        self.greet_acts = vec![a, b, c];
    }

    fn interrupt_greet(&mut self) {
        if self.hands <= 0.01 && self.now >= self.wave_until {
            return;
        }
        self.wave_until = 0.0;
        self.wave_start = 0.0;
        let gone = std::mem::take(&mut self.greet_acts);
        self.acts.retain(|a| !gone.contains(&a.id));
        self.glide(GlideKey::Hands, 0.0, 150.0, None);
    }

    pub fn trigger_emote(&mut self, emote: &str, duration: f32) {
        let t = self.now;
        self.eye_override = Some(emote_eye(emote));
        self.eye_override_until = t + duration as f64;
        let d = duration.max(0.6);
        match emote {
            "happy" => {
                self.puff();
                self.later(0.12, |e| e.pop(3));
                self.glide(GlideKey::Blush, 0.5, 200.0, Some(Box::new(|e: &mut Engine| e.glide(GlideKey::Blush, 0.0, 600.0, None))));
            }
            "love" => {
                self.glide(
                    GlideKey::Blush,
                    0.9,
                    300.0,
                    Some(Box::new(move |e: &mut Engine| {
                        e.later((d - 0.6) as f64, |e| e.glide(GlideKey::Blush, 0.0, 300.0, None));
                    })),
                );
                let k = self.element_particle();
                self.emit(k, 5, true);
                self.act(
                    d as f64,
                    move |a, o| {
                        o.tilt -= 0.06 * envelope(a, 0.3, d - 0.7, 0.4);
                        o.oy -= 0.03 * envelope(a, 0.3, d - 0.7, 0.4);
                    },
                    0.0,
                    None,
                );
            }
            "surprised" => {
                self.act(
                    0.9,
                    |a, o| {
                        o.es += 0.25 * envelope(a, 0.06, 0.12, 0.6);
                        o.bow -= 0.08 * envelope(a, 0.06, 0.05, 0.35);
                        o.flare += envelope(a, 0.07, 0.15, 0.7);
                        o.oy -= 0.08 * envelope(a, 0.05, 0.05, 0.3);
                    },
                    0.0,
                    None,
                );
            }
            "proud" => {
                self.held_breath = t + d as f64;
                self.act(
                    d as f64,
                    move |a, o| {
                        let k = envelope(a, 0.45, (d - 0.9).max(0.8), 0.45);
                        o.oy -= 0.05 * k;
                        o.sy += 0.035 * k;
                        o.sx += 0.02 * k;
                        o.pitch += 0.06 * k;
                        o.flare += 0.4 * k;
                    },
                    0.0,
                    None,
                );
                self.emit(ParticleKind::Ring, 1, false);
                self.glide(
                    GlideKey::Blush,
                    0.5,
                    250.0,
                    Some(Box::new(move |e: &mut Engine| {
                        e.later((d - 0.5) as f64, |e| e.glide(GlideKey::Blush, 0.0, 300.0, None));
                    })),
                );
            }
            "wink" => {
                self.act(
                    d as f64,
                    move |a, o| {
                        o.tilt += 0.09 * envelope(a, 0.14, d - 0.4, 0.26);
                        o.flick_l += envelope(a - 0.05, 0.08, 0.05, 0.3);
                    },
                    0.0,
                    None,
                );
            }
            "yawn" => self.yawn_move(d),
            "annoyed" => {
                self.eye_override_until = t + d.min(0.9) as f64;
                self.twitch(3);
                self.later(0.06, |e| e.sound("annoyed"));
            }
            _ => {}
        }
    }

    fn element_particle(&self) -> ParticleKind {
        match self.style.nature {
            Element::Flame => ParticleKind::Ember,
            Element::Water => ParticleKind::Bubble,
            Element::Leaf => ParticleKind::Fleck,
        }
    }

    fn puff(&mut self) {
        self.act(
            0.7,
            |a, o| {
                o.bow -= 0.05 * envelope(a, 0.09, 0.08, 0.4);
                o.oy -= 0.06 * envelope(a, 0.09, 0.05, 0.25);
                o.sy += 0.04 * envelope(a, 0.09, 0.0, 0.3);
                o.flare += 0.6 * envelope(a, 0.1, 0.05, 0.4);
            },
            0.0,
            None,
        );
    }

    fn pop(&mut self, count: usize) {
        let kind = self.element_particle();
        let n = match kind {
            ParticleKind::Fleck => 2,
            ParticleKind::Bubble => 3,
            _ => count,
        };
        self.emit(kind, n, false);
    }

    fn twitch(&mut self, n: u32) {
        let step = 0.04 + 0.05;
        let nf = n as f32;
        self.act(
            (nf * step + 0.5) as f64,
            move |a, o| {
                let i = (a / step).floor();
                if i < nf && a - i * step < 0.05 {
                    o.ox += if (i as i32) % 2 == 1 { -1.0 } else { 1.0 } * 0.05;
                }
                o.drop += envelope(a, 0.08, nf * step, 0.4);
            },
            0.0,
            None,
        );
    }

    fn yawn_move(&mut self, d: f32) {
        let sag = (d * 0.66).min(1.2);
        self.act(
            (sag + 1.1) as f64,
            move |a, o| {
                let k = envelope(a, 0.35, sag - 0.35, 1.1);
                o.bow += 0.06 * k;
                o.sy -= 0.05 * k;
                o.sx += 0.035 * k;
                o.drop += k;
                o.pitch -= 0.05 * k;
            },
            0.0,
            None,
        );
        let n = if self.lite { 1 } else { 2 };
        self.later((sag * 0.6) as f64, move |e| e.emit(ParticleKind::Z, n, false));
    }

    pub fn emit(&mut self, kind: ParticleKind, count: usize, spiral: bool) {
        let cap = if self.lite { 12 } else { 24 };
        let n = count.min(if self.lite { count.div_ceil(2) } else { count }).min(cap - self.particles.len().min(cap));
        for i in 0..n {
            let rises = kind != ParticleKind::Drop;
            let x = match kind {
                ParticleKind::Z => 0.55,
                ParticleKind::Ring => 0.0,
                _ => self.rand(-0.45, 0.45) as f32,
            };
            let y = match kind {
                ParticleKind::Ring => 0.0,
                ParticleKind::Drop => -0.55,
                _ => -0.65 - self.rng.next() as f32 * 0.15,
            };
            let vx = match kind {
                ParticleKind::Z => 0.16,
                ParticleKind::Ring => 0.0,
                _ => self.rand(-0.2, 0.2) as f32,
            };
            let vy = if kind == ParticleKind::Ring || !rises {
                0.0
            } else {
                -(match kind {
                    ParticleKind::Ember => self.rand(0.6, 0.9),
                    ParticleKind::Bubble => self.rand(0.35, 0.5),
                    _ => self.rand(0.25, 0.4),
                }) as f32
            };
            let life = match kind {
                ParticleKind::Ring => 0.9,
                ParticleKind::Ember => self.rand(0.8, 1.1) as f32,
                _ => self.rand(1.3, 1.8) as f32,
            };
            let seed = self.rng.next() as f32 * 10.0;
            let size = if kind == ParticleKind::Ember { self.rand(0.05, 0.08) } else { self.rand(0.1, 0.15) } as f32;
            self.particles.push(Particle { kind, x, y, vx, vy, age: -(i as f32) * 0.11, life, seed, size, spiral });
        }
    }

    /// A looping state (the scan, the approval's beat, sleep, the rate-limit drops).
    pub fn ambient(&self) -> bool {
        self.cfg.loops
    }

    /// Something on its way somewhere: a glide, an act, particles, a spring not yet still…
    pub fn moving(&self) -> bool {
        let off = |v: f32, vel: f32, tg: f32| v != tg || vel != 0.0;
        !self.glides.is_empty()
            || !self.acts.is_empty()
            || !self.particles.is_empty()
            || self.dancing
            || self.dancing_level > 0.0
            || off(self.yaw, self.vel[V_YAW], self.tg_yaw)
            || off(self.pitch, self.vel[V_PITCH], self.tg_pitch)
            || off(self.tilt, self.vel[V_TILT], self.tg_tilt)
            || off(self.sx, self.vel[V_SX], 1.0)
            || off(self.sy, self.vel[V_SY], 1.0)
            || off(self.es, self.vel[V_ES], 1.0)
            || self.oy != 0.0
            || self.ox != 0.0
            || self.bow != PILLOW_BOW
            || self.eye_x.vel != 0.0
            || self.eye_y.vel != 0.0
            || self.badge_swing.v != 0.0
            || self.col != self.col_t
            || (!self.outfit.is_empty()
                && (self.soft_x.vel != 0.0 || self.soft_y.vel != 0.0 || self.phys_dx != 0.0 || self.phys_dy != 0.0 || self.swing != 0.0 || self.swing_s.vel != 0.0))
    }

    pub fn busy(&self) -> bool {
        self.ambient() || self.moving()
    }

    #[allow(dead_code)]
    /// When the next timed thing (a blink, the idle gesture, an ambient particle) is due.
    pub fn next_due(&self) -> f64 {
        let mut due = self.next_blink.min(self.next_gesture);
        if self.state == "sleeping" || self.state == "ratelimit" {
            due = due.min(self.next_ambient);
        }
        if self.eye_override.is_some() && self.eye_override_until.is_finite() {
            due = due.min(self.eye_override_until);
        }
        due
    }

    pub fn update(&mut self, now: f64, dt: f32) {
        self.now = now;
        let n = now;
        let dt = dt.clamp(0.0, 0.1);
        // Glides.
        let mut i = 0;
        let mut finished: Vec<Done> = Vec::new();
        while i < self.glides.len() {
            let g = &self.glides[i];
            let k = ((n - g.t0) / g.dur) as f32;
            let (key, from, to) = (g.key, g.from, g.to);
            self.set(key, from + (to - from) * ease_out(k));
            if k >= 1.0 {
                self.set(key, to);
                let g = self.glides.remove(i);
                if let Some(d) = g.done {
                    finished.push(d);
                }
            } else {
                i += 1;
            }
        }
        for d in finished {
            d(self);
        }
        // Acts.
        let mut o = Offsets::default();
        if !self.acts.is_empty() {
            let acts = std::mem::take(&mut self.acts);
            let mut done: Vec<Done> = Vec::new();
            for mut a in acts {
                let age = n - a.t0;
                if age < 0.0 {
                    self.acts.push(a);
                } else if age >= a.dur {
                    if let Some(d) = a.done.take() {
                        done.push(d);
                    }
                } else {
                    (a.fx)(age as f32, &mut o);
                    self.acts.push(a);
                }
            }
            for d in done {
                d(self);
            }
        }
        let t = (n - self.t0) as f32;
        let shown = self.eye_override.unwrap_or(self.cfg.eye);
        let (mut gx, mut gy) = match self.point_at {
            Some(p) => (p.0 * 0.8, p.1 * 0.8),
            None => (self.look_x, self.look_y),
        };
        let moved = (gx - self.last_look.0).abs() + (gy - self.last_look.1).abs() > 0.004;
        self.last_look = (gx, gy, if moved { 0.0 } else { self.last_look.2 + dt });
        match self.state {
            "thinking" => {
                let ph = t / 2.8 * PI * 2.0;
                gx = gx * 0.25 + ph.sin() * 0.35;
                gy = gy * 0.25 - 0.55 + (ph * 2.0).sin() * 0.12;
            }
            "searching" => {
                gx = (t / 2.4 * PI * 2.0).sin() * 0.7;
                gy = -0.08 + (t / 2.4 * PI * 4.0).cos() * 0.05;
            }
            "sleeping" => {
                gx = 0.0;
                gy = -0.3;
            }
            "dizzy" => gx = (t * 7.5).sin() * 0.3,
            _ => {}
        }
        self.tg_yaw = gx * 0.62 + o.yaw;
        self.tg_pitch = gy * 0.5 + self.cfg.lean + o.pitch;
        self.tg_tilt = self.cfg.tilt;
        let head_hz = 1.9;
        self.chase(V_YAW, self.tg_yaw, head_hz, 0.82, dt);
        self.chase(V_PITCH, self.tg_pitch, head_hz, 0.82, dt);
        step_spring(&mut self.eye_x, ((self.tg_yaw - self.yaw) * 0.22).clamp(-0.1, 0.1), 9.0, 0.9, dt, 0.0004);
        step_spring(&mut self.eye_y, ((self.tg_pitch - self.pitch) * 0.18).clamp(-0.08, 0.08), 9.0, 0.9, dt, 0.0004);
        self.chase(V_TILT, self.tg_tilt + o.tilt, 1.5, 0.5, dt);
        self.chase(V_SX, 1.0 + o.sx, 4.2, 0.42, dt);
        self.chase(V_SY, 1.0 + o.sy, 4.2, 0.42, dt);
        self.chase(V_OY, o.oy, 3.4, 0.5, dt);
        self.chase(V_OX, o.ox, 9.0, 0.45, dt);
        self.chase(V_ES, 1.0 + o.es, 5.0, 0.5, dt);
        let mut bow = Spring { v: self.bow, vel: self.vel[V_BOW] };
        step_spring(&mut bow, PILLOW_BOW + o.bow, 3.2, 0.55, dt, 0.0003);
        self.bow = bow.v;
        self.vel[V_BOW] = bow.vel;
        self.open = (1.0 - o.close + o.over).clamp(0.04, 1.08);
        self.glow = 1.0 - 0.75 * o.glow.clamp(0.0, 1.0);
        if self.col != self.col_t {
            let k = 1.0 - (-dt * 3.2).exp();
            let m = self.col.mix(self.col_t, k);
            let d = (m.0 - self.col_t.0).abs() + (m.1 - self.col_t.1).abs() + (m.2 - self.col_t.2).abs();
            self.col = if d < 0.006 { self.col_t } else { m };
        }
        // Blinks (none with animation effects off: he holds still at rest).
        if n > self.next_blink {
            let calm = matches!(shown, Eye::Pill | Eye::Wide | Eye::Tired);
            if !self.lite && calm && self.state != "sleeping" && self.state != "dizzy" {
                self.blink();
                if self.rng.next() < 1.0 / 8.0 {
                    self.later(0.24, |e| e.blink());
                }
            }
            self.next_blink = n + self.rand(3.5, 9.0);
            if breath((self.next_blink - self.t0) as f32, 4.2) > 0.97 {
                self.next_blink += 0.4;
            }
        }
        if self.state == "idle" && n > self.next_gesture {
            self.next_gesture = n + self.rand(20.0, 40.0);
            if !self.lite {
                self.act(
                    1.6,
                    |a, o2| {
                        o2.flick_r += envelope(a, 0.4, 0.5, 0.7);
                        o2.drop -= 0.3 * envelope(a, 0.4, 0.5, 0.7);
                    },
                    0.0,
                    None,
                );
            }
        }
        if self.last_look.2 > 0.6 && self.last_look.2 - dt <= 0.6 && !self.lite {
            self.eye_x.vel += (self.rng.next() as f32 - 0.5) * 0.6;
        }
        if self.eye_override.is_some() && n > self.eye_override_until {
            self.eye_override = None;
        }
        if n > self.next_ambient {
            self.next_ambient = n + 1.6;
            if self.state == "sleeping" {
                self.emit(ParticleKind::Z, 1, false);
            }
            if self.state == "ratelimit" && self.rng.next() < 0.5 {
                self.emit(ParticleKind::Drop, 1, false);
            }
        }
        self.step_particles(dt);
        self.dancing_level = if self.dancing { (self.dancing_level + dt / 0.25).min(1.0) } else { (self.dancing_level - dt / 0.45).max(0.0) };
        let targets = self.wisp_targets(t, &o);
        for (w, tg) in self.wisp.iter_mut().zip(targets) {
            step_spring(&mut w.x, tg.0, 3.4, 0.55, dt, 0.0008);
            step_spring(&mut w.y, tg.1, 3.4, 0.55, dt, 0.0008);
            step_spring(&mut w.r, tg.2, 2.8, 0.5, dt, 0.001);
        }
        let swing_to = if self.badge.is_some() { (-self.phys_dx * 0.5 - self.tilt).clamp(-0.6, 0.6) } else { 0.0 };
        step_spring(&mut self.badge_swing, swing_to, 1.1, 0.25, dt, 0.0008);
        if dt > 0.0 {
            let yaw_vel = (self.yaw - self.prev_yaw) / dt;
            let oy_vel = (self.oy - self.prev_oy) / dt;
            let d_roll = self.roll - self.prev_roll;
            let roll_vel = if d_roll.abs() > PI { 0.0 } else { d_roll / dt };
            let spin = if self.rigid_roll() { roll_vel * 0.16 } else { 0.0 };
            let tdx = (-yaw_vel * 0.32 - self.tilt * 1.8 + spin).clamp(-1.0, 1.0);
            let tdy = (oy_vel * 0.45).clamp(-1.0, 1.0);
            self.soft_x.v = self.phys_dx;
            self.soft_y.v = self.phys_dy;
            step_spring(&mut self.soft_x, tdx, 1.3, 0.55, dt, 0.0004);
            step_spring(&mut self.soft_y, tdy, 1.3, 0.55, dt, 0.0004);
            self.phys_dx = self.soft_x.v;
            self.phys_dy = self.soft_y.v;
            if self.outfit.is_empty() || self.lite {
                self.swing = 0.0;
                self.swing_s.v = 0.0;
                self.swing_s.vel = 0.0;
            } else {
                self.swing_s.v = self.swing;
                step_spring(&mut self.swing_s, (-self.phys_dx * 0.9).clamp(-0.6, 0.6), 0.95, 0.27, dt, 0.0015);
                self.swing = self.swing_s.v;
            }
        }
        self.prev_oy = self.oy;
        self.prev_yaw = self.yaw;
        self.prev_roll = self.roll;
    }

    fn step_particles(&mut self, dt: f32) {
        if self.particles.is_empty() {
            return;
        }
        for p in self.particles.iter_mut() {
            p.age += dt;
            if p.age <= 0.0 {
                continue;
            }
            match p.kind {
                ParticleKind::Drop => p.vy += 1.6 * dt,
                ParticleKind::Bubble => p.vx = (p.age * 5.0 + p.seed).sin() * 0.12,
                ParticleKind::Fleck => p.vx = (p.age * 3.2 + p.seed).sin() * 0.22,
                ParticleKind::Ember => p.vx = flicker(p.age * 0.6, p.seed) * 0.18,
                _ => {}
            }
            p.x += p.vx * dt;
            p.y += p.vy * dt;
        }
        self.particles.retain(|p| p.age < p.life);
    }

    fn wisp_targets(&self, t: f32, o: &Offsets) -> [(f32, f32, f32); 2] {
        let flare = o.flare;
        let drop = o.drop.clamp(-0.5, 1.0);
        let pose = |sd: f32| (sd * (1.08 + 0.14 * flare), 0.7 - 0.35 * flare + 0.12 * drop, -sd * 0.5 * flare + sd * 0.35 * drop);
        let mut w = [pose(-1.0), pose(1.0)];
        match self.state {
            "working" => {
                for (i, sd) in [(0usize, -1.0f32), (1, 1.0)] {
                    let a = t * 7.0 + if sd > 0.0 { PI } else { 0.0 };
                    w[i] = (sd * 0.98 + a.cos() * 0.06, 0.55 + a.sin() * 0.06, sd * 0.25);
                }
            }
            "searching" => {
                let s = (t / 2.4 * PI * 2.0).sin();
                w[1] = (1.15, 0.15 - s.abs() * 0.15, -0.6 + s * 0.5);
            }
            "question" => w[1] = (1.12, -0.2, -1.1),
            "approval" => {
                w[0].0 = -1.0;
                w[1].0 = 1.0;
                w[0].1 = 0.5;
                w[1].1 = 0.5;
            }
            "error" => {
                w[0].1 = 0.85;
                w[1].1 = 0.85;
                w[0].2 = -0.3;
                w[1].2 = 0.3;
            }
            "sleeping" => {
                w[0].1 = 0.82;
                w[1].1 = 0.82;
                w[0].2 = -0.5;
                w[1].2 = 0.5;
            }
            "finished" => {
                w[0].1 = 0.25;
                w[1].1 = 0.25;
                w[0].2 = 0.5;
                w[1].2 = -0.5;
            }
            _ => {}
        }
        if o.flick_l != 0.0 {
            w[0].2 += 0.7 * o.flick_l;
        }
        if o.flick_r != 0.0 {
            w[1].2 -= 0.7 * o.flick_r;
        }
        if o.wave != 0.0 {
            w[1].0 = lerp(w[1].0, 1.25, o.wave);
            w[1].1 = lerp(w[1].1, -0.35, o.wave);
        }
        if let Some(p) = self.point_at {
            let i = usize::from(p.0 >= 0.0);
            w[i] = (if i == 1 { 1.0 } else { -1.0 } * 0.7 + p.0 * 0.75, 0.15 + p.1 * 0.95, p.0.atan2(-p.1));
        }
        w
    }

    // ── Drawing ──────────────────────────────────────────────────────────────

    /// The sway from his base while music plays (applyDance), then everything (draw).
    pub fn paint(&self, x: &mut Ctx, w: f32, h: f32) {
        x.save();
        if self.dancing_level > 0.0 {
            let r = w * 0.3;
            let px = w / 2.0 + self.ox * r;
            let py = h / 2.0 + self.oy * r + r * 0.06 + r * 0.88;
            let beat = self.now as f32 * DANCE_BPM / 60.0;
            let rock = (PI * beat).sin();
            let frac = beat - beat.floor();
            let puff = (1.0 - frac).powi(3);
            let l = self.dancing_level;
            x.translate(px + 0.05 * r * rock * l, py - 0.035 * r * (1.0 - (PI * beat).cos().abs()) * l);
            x.rotate(0.07 * rock * l);
            x.scale(1.0 + 0.02 * puff * l, 1.0 + 0.03 * puff * l);
            x.translate(-px, -py);
        }
        self.draw(x, w, h);
        x.restore();
    }

    fn draw(&self, x: &mut Ctx, w: f32, h: f32) {
        let r = w * 0.3;
        let rx = r * 1.14 * SHAPE_W;
        let ry = r * 0.88 * SHAPE_H;
        let cx = w / 2.0 + self.ox * r;
        let cy = h / 2.0 + self.oy * r + r * 0.06;
        let t = (self.now - self.t0) as f32;
        let held = self.now < self.held_breath;
        let b = if self.lite {
            0.0
        } else if held {
            1.0
        } else {
            breath(t, if self.state == "sleeping" { 6.5 } else { 4.2 })
        };
        x.save();
        if self.rigid_roll() && self.roll.abs() > 0.001 {
            x.translate(cx, cy);
            x.rotate(self.roll);
            x.translate(-cx, -cy);
        }
        self.draw_halo(x, r, rx, ry, cx, cy, b, t);
        self.draw_wisps(x, r, rx, ry, cx, cy, t);
        x.save();
        x.translate(cx, cy);
        x.rotate(self.tilt);
        x.scale(self.sx * (1.0 + 0.008 * b), self.sy * (1.0 + 0.012 * b));
        let dressed = !self.outfit.is_empty();
        let mut head = Head::new(r, self.yaw, self.pitch, self.phys_dx, self.phys_dy);
        head.rx = rx;
        head.ry = ry;
        let skin_head = head;
        head.eyes = Some(self.eye_centres(rx, ry));
        head.swing = self.swing;
        let worn: Vec<String> = if dressed { std::iter::once(self.outfit.clone()).chain(self.layers.iter().filter(|l| **l != self.outfit).cloned()).collect() } else { vec![] };
        let ost = OutfitState { presence: self.outfit_presence, morph: 0.0 };
        let lift = if dressed { outfits::growth_lift(&worn, &head) * self.outfit_presence.min(1.0) } else { 0.0 };
        let skin = SkinState { hatless: 1.0, shown: 1.0, time: self.now as f32, lite: self.lite };
        let (nature, stage) = (self.style.nature, self.stage);
        for item in &worn {
            outfits::draw_behind(x, item, &head, &ost);
        }
        let body = self.body_path(rx, ry);
        growth::draw_behind(x, nature, stage, &skin_head, &skin);
        self.draw_body(x, &body, r, rx, ry);
        growth::draw_body(x, nature, stage, &body, &skin_head, &skin);
        self.draw_cheeks(x, &body, r, rx, ry);
        self.draw_eyes(x, &body, r, rx, ry);
        self.draw_mouth(x, r, rx, ry);
        if lift < 0.5 {
            growth::draw_front(x, nature, stage, &skin_head, &skin);
        }
        for item in &worn {
            outfits::draw_front(x, item, &head, &ost);
        }
        if lift >= 0.5 {
            x.save();
            x.translate(0.0, -lift);
            growth::draw_front(x, nature, stage, &skin_head, &skin);
            x.restore();
        }
        x.restore();
        x.restore();
        if let Some(badge) = self.badge {
            if self.badge_s > 0.01 {
                self.draw_tag(x, badge, r, rx, ry, cx, cy);
            }
        }
        self.draw_particles(x, r, cx, cy);
    }

    fn body_path(&self, rx: f32, ry: f32) -> Path {
        let steps = 72;
        let exp = 2.0 / SHAPE_EXP;
        let bow = self.bow;
        let mut p = Path::new();
        for i in 0..=steps {
            let a = i as f32 / steps as f32 * PI * 2.0;
            let (sa, ca) = a.sin_cos();
            let u = ca.signum() * ca.abs().powf(exp);
            let v = sa.signum() * sa.abs().powf(exp);
            let px = rx * u * (1.0 - bow * (1.0 - v * v));
            let py = ry * v * (1.0 - bow * (1.0 - u * u));
            if i == 0 {
                p.move_to(px, py);
            } else {
                p.line_to(px, py);
            }
        }
        p.close();
        p
    }

    fn draw_body(&self, x: &mut Ctx, body: &Path, r: f32, rx: f32, ry: f32) {
        let sk = &self.style;
        let g = Paint::Linear { from: (rx * 0.7, -ry * 0.85), to: (-rx * 0.8, ry * 0.9), stops: vec![(0.0, sk.body_top), (1.0, sk.body_bottom)] };
        // The two glows (shadowBlur R × 0.6 and R × 0.18), then the body.
        x.glow(body, sk.rim_glow, r * 0.6);
        x.glow(body, sk.rim_glow, r * 0.18);
        x.fill(body, &g);
        let wash = self.tint;
        if wash > 0.01 {
            let c = self.col;
            // createRadialGradient(0, ry·0.9, R·0.1, 0, ry·0.4, R·1.4): one centre between the two.
            let g = Paint::Radial { centre: (0.0, ry * 0.65), r0: r * 0.1, r1: r * 1.4, stops: vec![(0.0, c.alpha(0.62 * wash)), (1.0, c.alpha(0.0))] };
            x.fill(body, &g);
        }
    }

    fn eye_pitch(&self) -> f32 {
        // Rolling with an outfit on, the whole body turns: the eyes must not roll again.
        let p = EYE_P - FACE_EYE_Y + self.pitch + if self.rigid_roll() { 0.0 } else { self.roll };
        ((p + PI) % (PI * 2.0) + PI * 2.0) % (PI * 2.0) - PI
    }

    pub fn eye_centres(&self, rx: f32, ry: f32) -> [(f32, f32); 2] {
        let at = |sd: f32| {
            let yaw = sd * FACE_EYE_SP + self.yaw;
            let p = self.eye_pitch();
            (yaw.sin() * p.cos() * rx, -p.sin() * ry)
        };
        [at(-1.0), at(1.0)]
    }

    fn draw_cheeks(&self, x: &mut Ctx, body: &Path, r: f32, rx: f32, ry: f32) {
        let k = self.blush.max(self.tint * 0.35);
        if k <= 0.02 {
            return;
        }
        x.save();
        x.clip(body);
        let shift = self.yaw.sin() * rx * 0.8;
        let c = if self.blush > self.tint * 0.35 { Rgba(1.0, 0.5, 0.62, 1.0) } else { self.col };
        for sd in [-1.0f32, 1.0] {
            let px = sd * rx * 0.52 + shift;
            let py = ry * 0.22;
            let g = Paint::Radial { centre: (px, py), r0: 0.0, r1: r * 0.2, stops: vec![(0.0, c.alpha(0.45 * k)), (1.0, c.alpha(0.0))] };
            x.fill(&Path::rect(px - r * 0.2, py - r * 0.2, r * 0.4, r * 0.4), &g);
        }
        x.restore();
    }

    fn draw_eyes(&self, x: &mut Ctx, body: &Path, r: f32, rx: f32, ry: f32) {
        let mut shape = self.eye_override.unwrap_or(self.cfg.eye);
        if self.dancing && self.dancing_level > 0.15 && (self.state == "idle" || self.state == "finished") {
            shape = Eye::Happy;
        }
        x.save();
        x.clip(body);
        let sk = &self.style;
        let centres = self.eye_centres(rx, ry);
        let lead = (self.eye_x.v * r, self.eye_y.v * r);
        for (i, sd) in [-1.0f32, 1.0].into_iter().enumerate() {
            let eye_yaw = sd * FACE_EYE_SP + self.yaw;
            let cp = self.eye_pitch().cos();
            if eye_yaw.cos() * cp <= 0.04 {
                continue;
            }
            let (ex, ey) = centres[i];
            let fx = eye_yaw.cos().max(0.18);
            let fy = cp.max(0.18);
            let calm = matches!(shape, Eye::Pill | Eye::Wide) || (shape == Eye::Wink && sd < 0.0);
            let (fw, fh) = if calm { (FACE_EYE_W, FACE_EYE_H) } else { (FACE_EYE_W.min(1.15), FACE_EYE_H.min(1.15)) };
            let wide = if shape == Eye::Wide { (1.12, 1.1) } else { (1.0, 1.0) };
            let ew = r * 0.25 * self.es * fw * wide.0;
            let eh = r * 0.27 * self.es * fh * wide.1;
            x.save();
            x.translate(ex + lead.0, ey + lead.1);
            x.scale(fx, fy);
            if calm {
                x.rotate(sd * FACE_EYE_TILT);
                self.almond_eye(x, sd, ew, eh);
            } else {
                self.glyph(x, shape, ew, eh, sd, sk.eye_glow, r);
            }
            x.restore();
        }
        x.restore();
    }

    /// skins.ts drawAlmondEye: cut into the shell, with a glowing iris.
    fn almond_eye(&self, x: &mut Ctx, sd: f32, w: f32, h: f32) {
        let s = &self.style;
        let hh = (h * self.open).max(w * 0.05);
        let inner = -sd;
        let ox = -inner * w * 0.5;
        let ix = inner * w * 0.5;
        let mut p = Path::new();
        p.move_to(ox, -hh * 0.45);
        p.line_to(ix, -hh * 0.02);
        p.cubic_to(inner * w * 0.2, hh * 0.6, -inner * w * 0.5, hh * 0.62, ox, -hh * 0.45);
        p.close();
        x.save();
        x.stroke(&p, &Paint::Solid(Rgba(1.0, 1.0, 1.0, 0.7)), w * 0.035);
        x.fill(&p, &Paint::Solid(Rgba::rgb8(6, 12, 10, 1.0)));
        x.clip(&p);
        let (cx, cy) = (inner * w * 0.08, hh * 0.2);
        let g = Paint::Radial {
            centre: (cx, cy),
            r0: 0.0,
            r1: w * 0.36,
            stops: vec![(0.0, s.iris_core), (0.22, s.iris), (0.6, s.iris.alpha(0.35)), (1.0, Rgba(0.0, 0.0, 0.0, 0.0))],
        };
        x.fill(&Path::rect(-w, -h * 2.0, w * 2.0, h * 4.0), &g);
        // Stage 6: the eye is a cut gem.
        if self.stage >= 6 && self.open > 0.3 {
            growth::draw_gem_facets(x, growth::look_of(s.nature), w, hh, self.now as f32);
        }
        x.restore();
        if self.open > 0.3 {
            x.save();
            x.lighter();
            let g = Paint::Radial { centre: (cx, cy), r0: 0.0, r1: w * 0.55, stops: vec![(0.0, s.iris.alpha(0.22)), (1.0, Rgba(0.0, 0.0, 0.0, 0.0))] };
            x.fill(&Path::oval(cx, cy, w * 0.55, w * 0.55), &g);
            x.restore();
        }
    }

    /// Eye shapes for moods: crescents, flat lids, sparks (always the dark ink on a look).
    #[allow(clippy::too_many_arguments)]
    fn glyph(&self, x: &mut Ctx, shape: Eye, w: f32, h: f32, sd: f32, glow: Rgba, r: f32) {
        let t = self.now as f32;
        let ink = Paint::Solid(INK);
        let fill = |x: &mut Ctx, p: &Path| {
            x.glow(p, glow, r * 0.16 * self.glow * 0.4);
            x.fill(p, &ink);
        };
        let crescent = |up: bool| {
            let s = if up { 1.0 } else { -1.0 };
            let mut p = Path::new();
            p.move_to(-w * 0.62, h * 0.1 * s);
            p.quad_to(0.0, -h * 0.62 * s, w * 0.62, h * 0.1 * s);
            p.quad_to(0.0, -h * 0.22 * s, -w * 0.62, h * 0.1 * s);
            p.close();
            p
        };
        match shape {
            Eye::Pill | Eye::Wide => fill(x, &Path::capsule(w, (h * self.open).max(w * 0.28))),
            Eye::Wink => {
                if sd < 0.0 {
                    fill(x, &Path::capsule(w, (h * self.open).max(w * 0.28)));
                } else {
                    fill(x, &crescent(true));
                }
            }
            Eye::Dot => fill(x, &Path::oval(0.0, 0.0, w * 0.4, w * 0.46)),
            Eye::Line | Eye::Flat => {
                let slope = if shape == Eye::Line { sd * h * 0.12 } else { 0.0 };
                let mut p = Path::new();
                p.move_to(-w * 0.68, -h * 0.08 - slope);
                p.line_to(w * 0.68, -h * 0.08 + slope);
                p.quad_to(w * 0.5, h * 0.34, 0.0, h * 0.34);
                p.quad_to(-w * 0.5, h * 0.34, -w * 0.68, -h * 0.08 - slope);
                p.close();
                fill(x, &p);
            }
            Eye::Happy => fill(x, &crescent(true)),
            Eye::Closed => fill(x, &crescent(false)),
            Eye::Tired => {
                let mut p = Path::new();
                p.move_to(-w * 0.55, 0.0);
                p.line_to(w * 0.55, 0.0);
                p.quad_to(w * 0.45, h * 0.42, 0.0, h * 0.42);
                p.quad_to(-w * 0.45, h * 0.42, -w * 0.55, 0.0);
                p.close();
                fill(x, &p);
            }
            Eye::Spiral => {
                let mut p = Path::new();
                for i in 0..=40 {
                    let a = i as f32 / 40.0 * PI * 5.0 + t * 7.0 * sd;
                    let rr = i as f32 / 40.0 * w * 0.55;
                    p.line_to(a.cos() * rr, a.sin() * rr);
                }
                x.stroke(&p, &ink, w * 0.18);
            }
            Eye::Heart | Eye::Star => {
                let col = if shape == Eye::Heart { Rgba::rgb8(255, 120, 150, 1.0) } else { Rgba::rgb8(255, 214, 102, 1.0) };
                x.rotate(t * 1.2 * sd);
                let s = w * 0.9;
                let mut p = Path::new();
                for i in 0..8 {
                    let a = i as f32 * PI / 4.0;
                    let rr = if i % 2 == 1 { s * 0.32 } else { s };
                    p.line_to(a.cos() * rr, a.sin() * rr);
                }
                p.close();
                x.fill(&p, &Paint::Solid(col));
            }
            Eye::Cup => {
                let hh = (h * self.open).max(w * 0.3);
                let mut p = Path::new();
                p.move_to(-w / 2.0, -hh / 2.0);
                p.line_to(w / 2.0, -hh / 2.0);
                p.cubic_to(w / 2.0, hh * 0.7, -w / 2.0, hh * 0.7, -w / 2.0, -hh / 2.0);
                p.close();
                fill(x, &p);
            }
        }
    }

    /// Below the eyes, following the head; its mood follows the eyes (none when calm).
    fn draw_mouth(&self, x: &mut Ctx, r: f32, rx: f32, ry: f32) {
        let shape = self.eye_override.unwrap_or(self.cfg.eye);
        let mood = match shape {
            Eye::Happy | Eye::Heart | Eye::Star | Eye::Wink => "happy",
            Eye::Wide | Eye::Spiral => "open",
            _ if self.state == "error" || shape == Eye::Tired || shape == Eye::Line => "sad",
            _ => return,
        };
        let p = EYE_P - 0.42 + self.pitch;
        let cp = p.cos();
        if self.yaw.cos() * cp <= 0.2 {
            return;
        }
        let mx = self.yaw.sin() * cp * rx;
        let my = -p.sin() * ry;
        x.save();
        x.translate(mx, my);
        x.scale(self.yaw.cos().max(0.3), 1.0);
        let ink = Paint::Solid(Rgba::rgb8(14, 20, 18, 1.0));
        let w = r * 0.13;
        match mood {
            "open" => x.fill(&Path::oval(0.0, 0.0, w * 0.45, w * 0.55), &ink),
            "sad" => {
                let mut p = Path::new();
                p.arc(0.0, w * 0.9, w * 0.8, PI * 1.25, PI * 1.75, false);
                x.stroke(&p, &ink, r * 0.05);
            }
            _ => {
                let mut p = Path::new();
                p.move_to(-w * 0.75, -w * 0.15);
                p.quad_to(0.0, -w * 0.05, w * 0.75, -w * 0.15);
                p.quad_to(w * 0.6, w * 0.85, 0.0, w * 0.85);
                p.quad_to(-w * 0.6, w * 0.85, -w * 0.75, -w * 0.15);
                p.close();
                x.fill(&p, &ink);
                x.save();
                x.clip(&p);
                x.fill(&Path::oval(0.0, w * 0.8, w * 0.45, w * 0.35), &Paint::Solid(self.style.iris));
                x.restore();
            }
        }
        x.restore();
    }

    /// The halo: follows the breath, beats twice every 2 s in approval, orbiting dots while thinking.
    #[allow(clippy::too_many_arguments)]
    fn draw_halo(&self, x: &mut Ctx, r: f32, rx: f32, ry: f32, cx: f32, cy: f32, b: f32, t: f32) {
        if r <= 14.0 {
            return;
        }
        let sk = &self.style;
        let mut k = 0.1 * b;
        if self.state == "approval" {
            let ph = t % 2.0;
            k += 0.35 * (envelope(ph, 0.08, 0.0, 0.25) + envelope(ph - 0.32, 0.08, 0.0, 0.3));
        }
        if self.state == "thinking" {
            let a0 = t / 4.2 * PI * 2.0;
            x.save();
            for i in 0..3 {
                let a = a0 + i as f32 * PI * 2.0 / 3.0;
                x.set_alpha(0.55 + 0.35 * a.sin());
                x.fill(&Path::oval(cx + a.cos() * rx * 0.75, cy - ry * 1.18 + a.sin() * ry * 0.16, r * 0.05, r * 0.05), &Paint::Solid(sk.rim_glow));
            }
            x.restore();
        }
        if k <= 0.01 {
            return;
        }
        x.save();
        x.set_alpha(k.min(1.0));
        let g = Paint::Radial { centre: (cx, cy), r0: rx.min(ry) * 0.8, r1: rx.max(ry) * 1.35, stops: vec![(0.0, sk.rim_glow), (1.0, Rgba(0.0, 0.0, 0.0, 0.0))] };
        x.fill(&Path::rect(cx - rx * 1.4, cy - ry * 1.4, rx * 2.8, ry * 2.8), &g);
        x.restore();
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_wisps(&self, x: &mut Ctx, r: f32, rx: f32, ry: f32, cx: f32, cy: f32, t: f32) {
        if r <= 14.0 {
            return;
        }
        let shown = self.hands.max(0.85);
        let kind = self.style.nature;
        let size = 0.3 * ry * shown * 1.25 * WISP_SCALE;
        let n = self.now;
        let waving = self.wave_start > 0.0 && n >= self.wave_start && n < self.wave_until;
        let prog = if self.roll_total > 0.0 { (self.roll / self.roll_total).clamp(0.0, 1.0) } else { 0.0 };
        let trail = (if self.rigid_roll() { 0.0 } else { self.roll }) - if self.roll != 0.0 { PI / 2.0 * (PI * prog).sin() } else { 0.0 };
        let beat = if self.dancing_level > 0.0 { ((n as f32 * DANCE_BPM / 60.0) * PI).sin().abs() * self.dancing_level } else { 0.0 };
        for (i, w) in self.wisp.iter().enumerate() {
            let sd = if i == 1 { 1.0 } else { -1.0 };
            let lx = w.x.v * rx * self.sx;
            let mut ly = w.y.v * ry * self.sy - beat * ry * 0.12;
            let mut rot = w.r.v + sd * 0.35;
            let mut sy = 1.0;
            match kind {
                Element::Leaf => rot += (t / 5.5 * PI * 2.0 + sd).sin() * 0.105,
                Element::Flame => {
                    sy = 1.0 + flicker(t / 0.9, sd) * 0.08;
                    rot += flicker(t * 0.7, sd + 3.0) * 0.05;
                }
                Element::Water => ly += (t / 2.4 * PI * 2.0 + sd).sin() * ry * 0.03,
            }
            if waving && sd > 0.0 {
                let wt = (n - self.wave_start) as f32;
                rot += (wt * PI * 2.0 * 1.6).sin() * 0.45 - 0.4;
            }
            let a = self.tilt + trail;
            let (sa, ca) = a.sin_cos();
            x.save();
            x.translate(cx + ca * lx - sa * ly, cy + sa * lx + ca * ly);
            x.rotate(rot);
            x.scale(1.0, sy);
            draw_wisp(x, kind, size, r);
            x.restore();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tag(&self, x: &mut Ctx, badge: Badge, r: f32, rx: f32, ry: f32, cx: f32, cy: f32) {
        let s = self.badge_s;
        let ax = cx + rx * 0.62 * self.sx;
        let ay = cy - ry * 0.86 * self.sy;
        let len = r * 0.3;
        let a = self.badge_swing.v + 0.35;
        x.save();
        x.translate(ax, ay);
        x.rotate(-a);
        let mut string = Path::new();
        string.move_to(0.0, 0.0).line_to(0.0, -len * s);
        x.stroke(&string, &Paint::Solid(badge.color.alpha(0.7 * s)), (r * 0.025).max(1.0));
        x.translate(0.0, -len * s);
        x.rotate(a);
        x.scale(s, s);
        let (w, h) = (r * 0.34, r * 0.3);
        x.fill(&Path::round_rect(-w / 2.0, -h, w, h, r * 0.09), &Paint::Solid(badge.color.alpha(1.0)));
        let white = Paint::Solid(Rgba(1.0, 1.0, 1.0, 0.95));
        let gy = -h / 2.0;
        let tt = self.now as f32;
        match badge.kind {
            BadgeKind::Dots => {
                for i in -1..=1 {
                    let k = 0.5 + 0.5 * (tt * 6.0 - i as f32 * 0.9).sin();
                    x.set_alpha(0.45 + 0.55 * k);
                    x.fill(&Path::oval(i as f32 * w * 0.24, gy - k * h * 0.06, r * 0.03, r * 0.03), &white);
                }
                x.set_alpha(1.0);
            }
            BadgeKind::Bang | BadgeKind::Question => {
                x.translate(0.0, gy + h * 0.04);
                x.text(if badge.kind == BadgeKind::Bang { "!" } else { "?" }, h * 0.78, 800, Rgba(1.0, 1.0, 1.0, 0.95));
            }
            BadgeKind::Dot => x.fill(&Path::oval(0.0, gy, r * 0.055, r * 0.055), &white),
        }
        x.restore();
    }

    fn draw_particles(&self, x: &mut Ctx, r: f32, cx: f32, cy: f32) {
        let u = r * 1.3;
        for p in &self.particles {
            if p.age <= 0.0 {
                continue;
            }
            let k = p.age / p.life;
            let fade = if k < 0.15 { k / 0.15 } else { 1.0 - ease_out((k - 0.15) / 0.85) };
            let mut px = p.x;
            if p.spiral {
                px += (p.age * 4.0 + p.seed).sin() * 0.32 * (1.0 - k * 0.6);
            }
            let sz = r * p.size;
            x.save();
            x.translate(cx + px * u, cy + p.y * u);
            x.set_alpha(fade.clamp(0.0, 1.0));
            match p.kind {
                ParticleKind::Fleck => {
                    x.rotate((p.age * 3.0 + p.seed).sin() * 0.9);
                    x.fill(&wisp_path(Element::Leaf, sz), &Paint::Solid(Rgba::rgb8(110, 220, 140, 1.0)));
                }
                ParticleKind::Ember => {
                    let g = Paint::Radial {
                        centre: (0.0, 0.0),
                        r0: 0.0,
                        r1: sz * 1.6,
                        stops: vec![(0.0, Rgba::rgb8(255, 240, 180, 1.0)), (0.4, Rgba::rgb8(255, 150, 50, 0.9)), (1.0, Rgba::rgb8(255, 90, 20, 0.0))],
                    };
                    x.fill(&Path::rect(-sz * 1.6, -sz * 1.6, sz * 3.2, sz * 3.2), &g);
                }
                ParticleKind::Bubble => {
                    x.stroke(&Path::oval(0.0, 0.0, sz * 0.6, sz * 0.6), &Paint::Solid(Rgba::rgb8(170, 225, 255, 0.95)), (sz * 0.14).max(1.0));
                    x.fill(&Path::oval(-sz * 0.22, -sz * 0.22, sz * 0.14, sz * 0.14), &Paint::Solid(Rgba(1.0, 1.0, 1.0, 0.8)));
                }
                ParticleKind::Drop => x.fill(&wisp_path(Element::Water, sz * 0.8), &Paint::Solid(Rgba::rgb8(140, 205, 255, 1.0))),
                ParticleKind::Z => {
                    x.rotate(-0.2 + (p.age * 2.0).sin() * 0.15);
                    x.text("z", sz * (1.6 + k), 700, Rgba::rgb8(200, 225, 215, 1.0));
                }
                ParticleKind::Ring => {
                    let e = ease_out(k);
                    x.stroke(&Path::oval(0.0, 0.0, r * (1.05 + 0.6 * e), r * (0.95 + 0.5 * e)), &Paint::Solid(self.style.rim_glow), (r * 0.04 * (1.0 - k)).max(1.0));
                }
            }
            x.restore();
        }
    }
}

/// The element wisp's outline, pointing up, `s` tall from its centre (wispPath).
pub fn wisp_path(kind: Element, s: f32) -> Path {
    let mut p = Path::new();
    p.move_to(0.0, -s);
    match kind {
        Element::Leaf => {
            p.cubic_to(s * 0.62, -s * 0.45, s * 0.62, s * 0.45, 0.0, s);
            p.cubic_to(-s * 0.62, s * 0.45, -s * 0.62, -s * 0.45, 0.0, -s);
        }
        Element::Flame => {
            p.cubic_to(s * 0.2, -s * 0.55, s * 0.75, -s * 0.25, s * 0.6, s * 0.35);
            p.cubic_to(s * 0.5, s * 0.85, -s * 0.5, s * 0.85, -s * 0.6, s * 0.35);
            p.cubic_to(-s * 0.7, -s * 0.05, -s * 0.3, -s * 0.2, -s * 0.15, -s * 0.5);
            p.cubic_to(-s * 0.05, -s * 0.7, -s * 0.05, -s * 0.85, 0.0, -s);
        }
        Element::Water => {
            p.cubic_to(s * 0.25, -s * 0.5, s * 0.68, -s * 0.05, s * 0.68, s * 0.32);
            p.arc(0.0, s * 0.32, s * 0.68, 0.0, PI, false);
            p.cubic_to(-s * 0.68, -s * 0.05, -s * 0.25, -s * 0.5, 0.0, -s);
        }
    }
    p.close();
    p
}

/// One element wisp where a hand used to be (drawWisp).
fn draw_wisp(x: &mut Ctx, kind: Element, s: f32, r: f32) {
    let (top, bottom, glow) = match kind {
        Element::Leaf => (Rgba::rgb8(190, 255, 215, 1.0), Rgba::rgb8(60, 190, 100, 1.0), Rgba::rgb8(70, 240, 130, 0.9)),
        Element::Flame => (Rgba::rgb8(255, 245, 170, 1.0), Rgba::rgb8(255, 140, 40, 1.0), Rgba::rgb8(255, 150, 40, 0.9)),
        Element::Water => (Rgba(1.0, 1.0, 1.0, 1.0), Rgba::rgb8(120, 200, 255, 1.0), Rgba::rgb8(90, 180, 255, 0.9)),
    };
    let path = wisp_path(kind, s);
    x.glow(&path, glow, r * 0.3);
    x.fill(&path, &Paint::Linear { from: (0.0, -s), to: (0.0, s), stops: vec![(0.0, top), (1.0, bottom)] });
    if kind == Element::Leaf {
        let mut vein = Path::new();
        vein.move_to(0.0, -s * 0.8).line_to(0.0, s * 0.8);
        x.stroke(&vein, &Paint::Solid(Rgba::rgb8(30, 120, 60, 0.55)), (s * 0.08).max(0.8));
    }
    let hx = -s * 0.18;
    let hy = if kind == Element::Water { s * 0.15 } else { -s * 0.2 };
    let hg = Paint::Radial { centre: (hx, hy), r0: 0.0, r1: s * 0.3, stops: vec![(0.0, Rgba(1.0, 1.0, 1.0, 0.75)), (1.0, Rgba(1.0, 1.0, 1.0, 0.0))] };
    x.fill(&path, &hg);
}

#[cfg(test)]
mod tests {
    use super::super::paint::{Mat, Recorder};
    use super::*;

    fn run(e: &mut Engine, from: f64, secs: f64) -> f64 {
        let mut t = from;
        while t < from + secs {
            t += 1.0 / 30.0;
            e.update(t, 1.0 / 30.0);
        }
        t
    }

    #[test]
    fn at_rest_nothing_moves() {
        let mut e = Engine::new(0.0, 7);
        e.lite = true;
        let t = run(&mut e, 0.0, 4.0);
        assert!(!e.moving(), "springs snap to their targets");
        assert!(!e.busy());
        e.slap();
        e.update(t + 0.03, 0.03);
        assert!(e.moving(), "a poke moves him");
        run(&mut e, t, 4.0);
        assert!(!e.moving(), "and he settles again");
    }

    #[test]
    fn three_pokes_make_him_dizzy() {
        let mut e = Engine::new(0.0, 3);
        let mut t = 0.0;
        for _ in 0..3 {
            t += 0.3;
            e.update(t, 0.3);
            e.slap();
        }
        let out = e.take_out();
        assert!(out.contains(&Out::Dizzy), "{out:?}");
        assert_eq!(out.iter().filter(|o| **o == Out::Sound("slap")).count(), 3);
        // Two pokes 2 s apart don't.
        let mut e = Engine::new(0.0, 3);
        for k in 0..3 {
            e.update(k as f64 * 2.0, 0.03);
            e.slap();
        }
        assert!(!e.take_out().contains(&Out::Dizzy));
    }

    #[test]
    fn states_set_their_tag_and_looping() {
        let mut e = Engine::new(0.0, 1);
        e.set_state("approval", false);
        assert!(e.ambient());
        let t = run(&mut e, 0.0, 1.0);
        assert_eq!(e.badge.map(|b| b.kind), Some(BadgeKind::Bang));
        assert!((e.badge_s - 1.0).abs() < 1e-3);
        e.set_state("idle", false);
        run(&mut e, t, 1.0);
        assert!(e.badge.is_none() && !e.ambient());
        e.set_state("something new", false);
        assert_eq!(e.state, "idle");
    }

    #[test]
    fn he_draws_inside_his_window_for_every_state_and_look() {
        // At stage 3 what grows is drawn too: the sea and the heat are wide shapes clipped to
        // his body, so only stage 0's points are held to the window.
        for (look, stage) in ["night", "ember", "frost"].into_iter().flat_map(|l| [(l, 0), (l, 3)]) {
            for st in STATES {
                let mut e = Engine::new(0.0, 5);
                e.set_look(look, stage, false);
                e.set_state(st, true);
                e.trigger_emote("love", 1.0);
                let t = run(&mut e, 0.0, 0.8);
                e.update(t, 0.03);
                let mut r = Recorder::default();
                {
                    let mut c = Ctx::new(&mut r, Mat([1.0, 0.0, 0.0, 1.0, 12.0, 0.0]));
                    e.paint(&mut c, 96.0, 120.0);
                }
                assert_eq!(r.clips, 0, "{look} {st}: clips balanced");
                assert!(r.fills > 10, "{look} {st}: {} fills", r.fills);
                for (x, y) in &r.points {
                    assert!(x.is_finite() && y.is_finite(), "{look} {st}");
                    assert!(stage > 0 || (*x > -40.0 && *x < 160.0 && *y > -60.0 && *y < 160.0), "{look} {st}: ({x}, {y})");
                }
                if st == "approval" {
                    assert!(r.texts.contains(&"!".to_string()));
                }
            }
        }
    }

    #[test]
    fn sleep_lets_out_zs_and_looks_change_colour() {
        let mut e = Engine::new(0.0, 9);
        e.set_state("sleeping", false);
        run(&mut e, 0.0, 1.0);
        assert!(e.particles.iter().any(|p| p.kind == ParticleKind::Z));
        assert_ne!(style_at("night", 0).body_bottom, style_at("night", 5).body_bottom);
        assert_eq!(style_at("ember", 0).nature, Element::Flame);
        assert_eq!(style_at("tide", 6).nature, Element::Water);
    }

    #[test]
    fn reduced_motion_holds_still_at_rest() {
        let mut e = Engine::new(0.0, 11);
        e.lite = true;
        let t = run(&mut e, 0.0, 60.0);
        assert!(!e.moving(), "no blinks or idle gestures with animation effects off");
        assert!(e.next_due() > 0.0 && t > 59.0);
    }

    #[test]
    fn dressing_him_arrives_then_rests_and_his_colours_are_the_users() {
        let mut e = Engine::new(0.0, 9);
        e.set_state("idle", true);
        let t = run(&mut e, 0.0, 3.0);
        e.set_outfit("bucketHat", true);
        e.layers = vec!["shades".into()];
        assert!(e.moving(), "the hat is on its way");
        let t = run(&mut e, t, 3.0);
        assert_eq!((e.outfit.as_str(), e.outfit_presence), ("bucketHat", 1.0));
        assert!(!e.moving(), "dressed and still: no frames");
        let mut r = Recorder::default();
        {
            let mut c = Ctx::new(&mut r, Mat::ID);
            e.paint(&mut c, 120.0, 120.0);
        }
        assert_eq!(r.clips, 0);
        e.set_outfit("none", true);
        run(&mut e, t, 1.0);
        assert!(e.outfit.is_empty() && e.outfit_presence == 0.0, "taken off");
        let a = Appearance::from_json(&serde_json::json!({ "body": "#ff0000", "glow": "#00ff00", "eyes": "#0000ff", "body2": "nope" }));
        e.set_appearance(a);
        assert_eq!(e.style.body_top, Rgba::rgb8(255, 0, 0, 1.0));
        assert!((e.style.body_bottom.0 - 0.86).abs() < 1e-4, "body2 from body × 0.86");
        assert_eq!(e.style.rim_glow, Rgba::rgb8(0, 255, 0, 0.9));
        assert_eq!(e.style.iris, Rgba::rgb8(0, 0, 255, 1.0));
        assert_eq!(e.style.iris_core, Rgba::rgb8(204, 204, 255, 1.0));
        e.set_appearance(Appearance::default());
        e.set_look("night", 6, false);
        assert_eq!(e.style.iris, Rgba::rgb8(15, 169, 88, 1.0), "gem eyes at 6");
    }
}
