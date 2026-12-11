// The native pill's little Groovys (and Groovy himself) look around by
// themselves: the same behaviour and pausing rules as the web island's
// `core/minilife.ts` (docs/ui/island/MINIS_ALIVE.md), written again in Rust.
//
// Pure: no window, no clock of its own. Every actor has its own due time,
// but the window holds ONE timer, armed for whichever is due first
// (`Clock::arm`). A turn is a short burst (about 0.35–0.8 s of frames at
// 24 fps), then the actor holds its last pose and nothing runs until the next
// turn. Paused (`arm(false)`), no timer is set at all.

// Only the Windows window uses it; elsewhere only the tests do.
#![cfg_attr(not(windows), allow(dead_code))]

/// One step of a small, seedable generator (xorshift64*), so tests are exact.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.max(1))
    }

    /// 0 ≤ x < 1.
    pub fn next(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn between(&mut self, a: f64, b: f64) -> f64 {
        a + self.next() * (b - a)
    }
}

/// No two actors start a turn closer than this (ms), so they never move in step.
pub const MIN_APART_MS: f64 = 420.0;
/// The first turns after the actors appear (or come back from a pause), spread out.
pub const FIRST_MS: f64 = 600.0;
pub const STAGGER_MS: f64 = 900.0;
/// Frames while a burst runs: 24 a second is plenty for a 13 px mini.
pub const FRAME_MS: u32 = 42;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Night,
    Ember,
    Frost,
}

impl Look {
    pub fn parse(s: &str) -> Look {
        match s {
            "ember" | "blaze" => Look::Ember,
            "frost" | "tide" => Look::Frost,
            _ => Look::Night,
        }
    }

    /// The look's own small move: leaf sway, flame flicker, droplet wobble.
    fn element(self) -> Move {
        match self {
            Look::Night => Move::Sway,
            Look::Ember => Move::Flicker,
            Look::Frost => Move::Wobble,
        }
    }

    /// A blink on its own (Frost's slow blink is the longest), ms.
    pub fn blink_ms(self) -> f64 {
        match self {
            Look::Night => 300.0,
            Look::Ember => 400.0,
            Look::Frost => 640.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Hop,
    Squish,
    Puff,
    Bounce,
    Worry,
    Nod,
    Sway,
    Flicker,
    Wobble,
}

impl Move {
    pub fn ms(self) -> f64 {
        match self {
            Move::Hop => 560.0,
            Move::Squish => 460.0,
            Move::Puff => 700.0,
            Move::Bounce => 620.0,
            Move::Worry => 500.0,
            Move::Nod => 360.0,
            Move::Sway => 700.0,
            Move::Flicker => 600.0,
            Move::Wobble => 700.0,
        }
    }

    /// The body at `t` (0…1 through the move): offset (dx, dy) in mini px and
    /// scale (sx, sy). Groovy's own curves; all end at rest.
    pub fn pose(self, t: f32) -> (f32, f32, f32, f32) {
        use std::f32::consts::PI;
        let t = t.clamp(0.0, 1.0);
        let fade = 1.0 - t;
        let s = (PI * t).sin();
        match self {
            Move::Hop => {
                // A little squash before and after the jump.
                let squash = 0.1 * ((PI * (t * 4.0).min(1.0)).sin() + (PI * ((t - 0.75) * 4.0).clamp(0.0, 1.0)).sin());
                (0.0, -3.0 * (PI * ((t - 0.15) / 0.65).clamp(0.0, 1.0)).sin(), 1.0 + squash, 1.0 - squash)
            }
            Move::Bounce => (0.0, -2.0 * (2.0 * PI * t).sin().abs(), 1.0, 1.0),
            Move::Squish => (0.0, 0.0, 1.0 + 0.15 * s, 1.0 - 0.15 * s),
            Move::Puff => (0.0, 0.0, 1.0 + 0.12 * s, 1.0 + 0.12 * s),
            Move::Worry => ((6.0 * PI * t).sin() * fade, 0.0, 1.0, 1.0),
            Move::Nod => (0.0, 1.2 * (2.0 * PI * t).sin().max(0.0), 1.0, 1.0),
            Move::Sway => (1.6 * (2.0 * PI * t).sin() * fade, 0.0, 1.0, 1.0),
            Move::Flicker => {
                let lick = (3.0 * PI * t).sin().abs() * fade;
                (0.0, -0.6 * lick, 1.0, 1.0 + 0.1 * lick)
            }
            Move::Wobble => {
                let w = 0.12 * (2.0 * PI * t).sin() * fade;
                (0.0, 0.0, 1.0 + w, 1.0 - w)
            }
        }
    }
}

/// One turn of one actor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cue {
    /// Where the eyes go, each −1…1 (left…right, up…down); None keeps the gaze.
    pub look: Option<(f32, f32)>,
    pub blink: bool,
    pub mv: Option<Move>,
    /// Frames for this long (ms), then none. 0: nothing to draw.
    pub ms: f64,
}

const SETTLE_MS: f64 = 120.0;
const GLANCE_MS: f64 = 440.0;

fn burst(look: Option<(f32, f32)>, blink: bool, mv: Option<Move>, el: Look) -> Cue {
    let mut ms = if look.is_some() { GLANCE_MS } else { 0.0 };
    if blink {
        ms = ms.max(el.blink_ms());
    }
    if let Some(m) = mv {
        ms = ms.max(m.ms() + SETTLE_MS);
    }
    Cue { look, blink, mv, ms }
}

/// How long an actor in `state` waits before its next turn, ms.
pub fn next_gap(state: &str, r: &mut Rng) -> f64 {
    match state {
        "working" => r.between(1300.0, 2600.0),
        "searching" => r.between(1200.0, 2100.0),
        "approval" | "question" => r.between(1800.0, 2800.0),
        "error" => r.between(2800.0, 4600.0),
        "finished" => r.between(2600.0, 4200.0),
        "thinking" => r.between(2000.0, 3500.0),
        "sleeping" => r.between(7000.0, 11000.0),
        _ => r.between(2400.0, 5200.0),
    }
}

/// A new spot to look at: mostly back the other way, sometimes straight ahead.
fn wander(r: &mut Rng, prev_x: f32, y_lo: f64, y_hi: f64, reach: f64) -> (f32, f32) {
    if r.next() < 0.15 {
        return (0.0, r.between(y_lo, y_hi) as f32);
    }
    let side = if prev_x.abs() > 0.15 && r.next() < 0.72 {
        -prev_x.signum()
    } else if r.next() < 0.5 {
        -1.0
    } else {
        1.0
    };
    (side * r.between(0.3, reach) as f32, r.between(y_lo, y_hi) as f32)
}

/// What an actor does on its turn (`turn` counts from 0, `prev_x` is where it last looked).
pub fn plan_cue(state: &str, look: Option<Look>, turn: u32, prev_x: f32, r: &mut Rng) -> Cue {
    let el = look.unwrap_or(Look::Night);
    let x = r.next();
    match state {
        "sleeping" => Cue { look: None, blink: false, mv: None, ms: 0.0 },
        "working" => {
            let g = wander(r, prev_x, 0.15, 0.45, 0.65);
            burst(Some(g), x < 0.12, (x > 0.6).then_some(Move::Nod), el)
        }
        "searching" => burst(Some(wander(r, prev_x, -0.15, 0.1, 0.9)), false, None, el),
        "thinking" => burst(Some(wander(r, prev_x, -0.6, -0.3, 0.55)), x < 0.2, None, el),
        "approval" | "question" => {
            if turn % 3 == 2 {
                burst(Some((0.0, 0.2)), true, None, el)
            } else {
                burst(Some((r.between(-0.12, 0.12) as f32, 0.22)), false, Some(Move::Bounce), el)
            }
        }
        "error" => {
            let side = if prev_x == 0.0 { 1.0 } else { prev_x.signum() };
            let g = (side * -(r.between(0.15, 0.4) as f32), r.between(0.3, 0.5) as f32);
            burst(Some(g), x < 0.3, (x < 0.65).then_some(Move::Worry), el)
        }
        "finished" => burst(Some((r.between(-0.3, 0.3) as f32, -0.25)), false, Some(if x < 0.55 { Move::Puff } else { Move::Hop }), el),
        _ => {
            if x < 0.52 {
                let g = wander(r, prev_x, -0.45, 0.35, 0.8);
                let b = r.next() < 0.22;
                burst(Some(g), b, None, el)
            } else if x < 0.66 {
                burst(None, true, None, el)
            } else if x < 0.86 {
                let g = if r.next() < 0.5 { Some(wander(r, prev_x, -0.3, 0.2, 0.5)) } else { None };
                burst(g, false, Some(look.map_or(Move::Squish, Look::element)), el)
            } else if x < 0.95 {
                burst(Some((0.0, 0.0)), false, Some(Move::Squish), el)
            } else {
                burst(Some(wander(r, prev_x, -0.3, 0.1, 0.8)), false, Some(Move::Hop), el)
            }
        }
    }
}

/// Pushes `at` later until it is at least MIN_APART_MS from every other due time.
pub fn spread(mut at: f64, others: &[f64]) -> f64 {
    let mut list = others.to_vec();
    list.sort_by(f64::total_cmp);
    let mut moved = true;
    while moved {
        moved = false;
        for &o in &list {
            if (o - at).abs() < MIN_APART_MS {
                at = o + MIN_APART_MS;
                moved = true;
            }
        }
    }
    at
}

/// One clock for every actor: each key has a due time (ms); one timer for the earliest.
#[derive(Debug)]
pub struct Clock {
    due: Vec<(String, f64, String)>,
    paused: bool,
    /// When the one timer fires (ms), while armed.
    timer_at: Option<f64>,
    pub rng: Rng,
}

impl Clock {
    pub fn new(seed: u64) -> Clock {
        Clock { due: Vec::new(), paused: true, timer_at: None, rng: Rng::new(seed) }
    }

    pub fn len(&self) -> usize {
        self.due.len()
    }

    pub fn armed(&self) -> bool {
        self.timer_at.is_some()
    }

    pub fn due_of(&self, key: &str) -> Option<f64> {
        self.due.iter().find(|d| d.0 == key).map(|d| d.1)
    }

    fn others(&self, key: &str) -> Vec<f64> {
        self.due.iter().filter(|d| d.0 != key).map(|d| d.1).collect()
    }

    pub fn add(&mut self, key: &str, state: &str, now: f64) {
        if self.due.iter().any(|d| d.0 == key) {
            return self.set_state(key, state, now);
        }
        let at = now + FIRST_MS + self.due.len() as f64 * STAGGER_MS + self.rng.next() * 600.0;
        let at = spread(at, &self.others(key));
        self.due.push((key.to_string(), at, state.to_string()));
    }

    /// A new state: its next turn comes soon, so the change shows.
    pub fn set_state(&mut self, key: &str, state: &str, now: f64) {
        let Some(i) = self.due.iter().position(|d| d.0 == key) else { return };
        if self.due[i].2 == state {
            return;
        }
        let at = spread(now + 250.0 + self.rng.next() * 350.0, &self.others(key));
        self.due[i].1 = at;
        self.due[i].2 = state.to_string();
    }

    /// Keeps only these keys.
    pub fn keep(&mut self, alive: impl Fn(&str) -> bool) {
        self.due.retain(|d| alive(&d.0));
    }

    /// Sets (Some(delay ms)) or clears (None) the one timer.
    pub fn arm(&mut self, allowed: bool, now: f64) -> Option<f64> {
        if !allowed || self.due.is_empty() {
            self.timer_at = None;
            self.paused = true;
            return None;
        }
        if self.paused {
            self.paused = false;
            // Back from a pause: turns that fell due meanwhile are spread out again.
            for i in 0..self.due.len() {
                if self.due[i].1 < now + FIRST_MS {
                    let others: Vec<f64> = self.due.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, d)| d.1).collect();
                    self.due[i].1 = spread(now + FIRST_MS + i as f64 * STAGGER_MS + self.rng.next() * 500.0, &others);
                }
            }
        }
        let first = self.due.iter().map(|d| d.1).fold(f64::INFINITY, f64::min);
        self.timer_at = Some(first);
        Some((first - now).max(16.0))
    }

    /// The timer fired: the keys whose turn it is (each with its state), their next turns set.
    pub fn fire(&mut self, now: f64) -> Vec<(String, String)> {
        self.timer_at = None;
        let mut out = Vec::new();
        for i in 0..self.due.len() {
            if self.due[i].1 <= now + 20.0 {
                let gap = next_gap(&self.due[i].2, &mut self.rng);
                let others: Vec<f64> = self.due.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, d)| d.1).collect();
                self.due[i].1 = spread(now + gap, &others);
                out.push((self.due[i].0.clone(), self.due[i].2.clone()));
            }
        }
        out
    }
}

/// One face's pose over time: where its eyes are, a blink, a move. Worked
/// out from the time alone (no per-frame state), so a frame can be drawn at
/// any moment and the last one of a burst is exact.
#[derive(Clone, Debug)]
pub struct Actor {
    pub look: Option<Look>,
    from: (f32, f32),
    to: (f32, f32),
    look_t0: f64,
    blink_t0: Option<f64>,
    mv: Option<(Move, f64)>,
    /// Frames are needed until then (ms).
    pub busy_until: f64,
    pub turn: u32,
}

/// The eyes get there quickly (time constant, ms).
const EYES_TAU_MS: f64 = 90.0;

impl Actor {
    pub fn new(look: Option<Look>) -> Actor {
        Actor { look, from: (0.0, 0.0), to: (0.0, 0.0), look_t0: f64::MIN, blink_t0: None, mv: None, busy_until: 0.0, turn: 0 }
    }

    pub fn gaze(&self, now: f64) -> (f32, f32) {
        let k = if now <= self.look_t0 { 0.0 } else { 1.0 - (-(now - self.look_t0) / EYES_TAU_MS).exp() } as f32;
        (self.from.0 + (self.to.0 - self.from.0) * k, self.from.1 + (self.to.1 - self.from.1) * k)
    }

    /// Plays a cue from `now`.
    pub fn start(&mut self, cue: &Cue, now: f64) {
        if let Some(g) = cue.look {
            self.from = self.gaze(now);
            self.to = g;
            self.look_t0 = now;
        }
        if cue.blink {
            self.blink_t0 = Some(now);
        }
        if let Some(m) = cue.mv {
            self.mv = Some((m, now));
        }
        self.busy_until = self.busy_until.max(now + cue.ms);
        self.turn += 1;
    }

    /// A blink now (the cursor arrived, a notice).
    pub fn blink(&mut self, now: f64) {
        let ms = self.look.unwrap_or(Look::Night).blink_ms();
        self.blink_t0 = Some(now);
        self.busy_until = self.busy_until.max(now + ms);
    }

    /// Where it last looked, sideways (for `plan_cue`'s back-and-forth).
    pub fn prev_x(&self) -> f32 {
        self.to.0
    }

    /// 0 open … 1 shut.
    pub fn shut(&self, now: f64) -> f32 {
        let ms = self.look.unwrap_or(Look::Night).blink_ms() * 0.55;
        match self.blink_t0 {
            Some(t0) if now >= t0 && now - t0 < ms => ((now - t0) / ms * std::f64::consts::PI).sin() as f32,
            _ => 0.0,
        }
    }

    /// The body's (dx, dy, sx, sy) from its move; at rest (0, 0, 1, 1).
    pub fn body(&self, now: f64) -> (f32, f32, f32, f32) {
        match self.mv {
            Some((m, t0)) if now >= t0 && now - t0 < m.ms() => m.pose(((now - t0) / m.ms()) as f32),
            _ => (0.0, 0.0, 1.0, 1.0),
        }
    }

    pub fn busy(&self, now: f64) -> bool {
        now < self.busy_until
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_are_staggered_and_never_closer_than_the_minimum() {
        let mut c = Clock::new(7);
        for k in ["groovy", "look:night", "look:ember", "look:frost"] {
            c.add(k, "idle", 0.0);
        }
        let mut due: Vec<f64> = ["groovy", "look:night", "look:ember", "look:frost"].iter().map(|k| c.due_of(k).unwrap()).collect();
        assert!(due[0] >= FIRST_MS, "the first turn waits a little");
        due.sort_by(f64::total_cmp);
        for w in due.windows(2) {
            assert!(w[1] - w[0] >= MIN_APART_MS - 1e-9, "{due:?}");
        }
        // Fired over a minute: every turn of every actor stays apart.
        let mut starts = Vec::new();
        let mut now = 0.0;
        let mut delay = c.arm(true, now);
        while let Some(d) = delay {
            now += d;
            if now > 60_000.0 {
                break;
            }
            for _ in c.fire(now) {
                starts.push(now);
            }
            delay = c.arm(true, now);
        }
        assert!(starts.len() >= 30 && starts.len() <= 120, "{} turns in a minute", starts.len());
    }

    #[test]
    fn one_timer_and_none_at_all_when_paused() {
        let mut c = Clock::new(3);
        assert_eq!(c.arm(true, 0.0), None, "no actors, no timer");
        c.add("a", "idle", 0.0);
        c.add("b", "working", 0.0);
        let d = c.arm(true, 0.0).unwrap();
        assert!(c.armed());
        assert!((d - c.due_of("a").unwrap().min(c.due_of("b").unwrap())).abs() < 1e-9, "armed for the earliest");
        assert_eq!(c.arm(false, 10.0), None);
        assert!(!c.armed(), "paused: no timer");
        // Back after a long pause: the overdue turns are spread out again, not fired together.
        let d = c.arm(true, 100_000.0).unwrap();
        assert!(d >= FIRST_MS - 1.0);
        let (a, b) = (c.due_of("a").unwrap(), c.due_of("b").unwrap());
        assert!((a - b).abs() >= MIN_APART_MS - 1e-9);
    }

    #[test]
    fn each_state_has_its_own_pace_and_manner() {
        let mut r = Rng::new(11);
        for _ in 0..200 {
            let w = next_gap("working", &mut r);
            assert!((1300.0..=2600.0).contains(&w));
            let i = next_gap("idle", &mut r);
            assert!((2400.0..=5200.0).contains(&i));
        }
        assert_eq!(plan_cue("sleeping", None, 0, 0.0, &mut r).ms, 0.0, "asleep: no turns");
        // Needs you: bounces, every third turn a blink instead.
        assert_eq!(plan_cue("approval", None, 0, 0.0, &mut r).mv, Some(Move::Bounce));
        let third = plan_cue("approval", None, 2, 0.0, &mut r);
        assert!(third.blink && third.mv.is_none());
        // Working: eyes down at the work.
        for _ in 0..50 {
            let c = plan_cue("working", None, 0, 0.5, &mut r);
            assert!(c.look.unwrap().1 >= 0.15);
            assert!(c.ms > 0.0 && c.ms <= 820.0, "a burst, not a loop: {}", c.ms);
        }
        // The looks' element moves show up among idle turns.
        let moves: Vec<_> = (0..300).filter_map(|t| plan_cue("idle", Some(Look::Frost), t, 0.3, &mut r).mv).collect();
        assert!(moves.contains(&Move::Wobble));
        assert!(!moves.contains(&Move::Sway), "Frost's element is the droplet");
    }

    #[test]
    fn a_burst_ends_and_the_pose_holds_still() {
        let mut a = Actor::new(Some(Look::Ember));
        let cue = Cue { look: Some((0.8, -0.2)), blink: true, mv: Some(Move::Hop), ms: Move::Hop.ms() + SETTLE_MS };
        a.start(&cue, 1000.0);
        assert!(a.busy(1200.0));
        assert!(a.body(1300.0).1 < 0.0, "in the air mid-hop");
        assert!(a.shut(1100.0) > 0.5, "blinking");
        let end = a.busy_until;
        assert!(!a.busy(end));
        assert_eq!(a.body(end), (0.0, 0.0, 1.0, 1.0), "landed");
        assert_eq!(a.shut(end), 0.0);
        let g = a.gaze(end);
        assert!((g.0 - 0.8).abs() < 0.01 && (g.1 + 0.2).abs() < 0.01, "the eyes got there: {g:?}");
        // Held: the same pose later, no frames needed.
        assert_eq!(a.gaze(end + 5000.0), a.gaze(end + 9000.0));
    }

    #[test]
    fn every_move_ends_at_rest() {
        for m in [Move::Hop, Move::Squish, Move::Puff, Move::Bounce, Move::Worry, Move::Nod, Move::Sway, Move::Flicker, Move::Wobble] {
            let (dx, dy, sx, sy) = m.pose(1.0);
            assert!(dx.abs() < 1e-3 && dy.abs() < 1e-3 && (sx - 1.0).abs() < 1e-3 && (sy - 1.0).abs() < 1e-3, "{m:?}");
        }
    }
}
