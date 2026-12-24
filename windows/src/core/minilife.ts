// The corner's minis look around by themselves (the owner, Dec 2026: "just a
// still image of Night, Ember and Frost"; docs/ui/island/MINIS_ALIVE.md).
//
// Pure planning and one shared clock, no DOM: what each mini does next, and
// when. Every mini has its own personality timer, but all of them share ONE
// page timer, armed for whichever mini is due first. Between cues nothing
// runs at all: a cue is a short burst (about 0.35–0.8 s of frames), then the
// mini holds its last frame until its next turn.

import type { MiniMove } from "../mochi/engine";

export type LifeLook = "night" | "ember" | "frost";

/** One turn of one mini: where it looks, whether it blinks, a small move, how long the burst lasts. */
export interface Cue {
  /** Where the eyes go, each −1…1 (left…right, up…down); null keeps the gaze. */
  look: [number, number] | null;
  blink: boolean;
  move: MiniMove | null;
  /** The burst: frames for this long, then none. 0 means nothing to draw. */
  ms: number;
}

/** No two minis start a turn closer than this, so they never move in step. */
export const MIN_APART_MS = 420;
/** The first turns after the minis appear (or come back from a pause), spread out. */
export const FIRST_MS = 600;
export const STAGGER_MS = 900;

const between = (rnd: () => number, a: number, b: number) => a + rnd() * (b - a);

/** How long a mini in `state` waits before its next turn, in ms. */
export function nextGap(state: string, rnd: () => number = Math.random): number {
  switch (state) {
    case "working":
      return between(rnd, 1300, 2600); // busy: quick little checks
    case "searching":
      return between(rnd, 1200, 2100);
    case "approval":
    case "question":
      return between(rnd, 1800, 2800); // needs you: keeps asking, never frantic
    case "error":
      return between(rnd, 2800, 4600);
    case "finished":
      return between(rnd, 2600, 4200);
    case "thinking":
      return between(rnd, 2000, 3500);
    case "sleeping":
      return between(rnd, 7000, 11000);
    default:
      return between(rnd, 2400, 5200); // idle, and the looks
  }
}

/** The look's element in one small move: leaf sway, flame flicker, droplet wobble. */
export const ELEMENT_MOVE: Record<LifeLook, MiniMove> = { night: "sway", ember: "flicker", frost: "wobble" };

/** How long each move lasts (engine.miniMove), in ms, plus a little for the springs to land. */
const MOVE_MS: Record<MiniMove, number> = { hop: 560, squish: 460, puff: 700, bounce: 620, worry: 500, nod: 360, sway: 700, flicker: 600, wobble: 700 };
const SETTLE_MS = 120;
/** A glance on its own: the eyes are there in ~120 ms, the head in ~350. */
const GLANCE_MS = 440;
/** A blink on its own (Frost's slow blink is the longest). */
const BLINK_MS: Record<LifeLook, number> = { night: 300, ember: 400, frost: 640 };

function burst(look: [number, number] | null, blink: boolean, move: MiniMove | null, el: LifeLook): Cue {
  let ms = look ? GLANCE_MS : 0;
  if (blink) ms = Math.max(ms, BLINK_MS[el]);
  if (move) ms = Math.max(ms, MOVE_MS[move] + SETTLE_MS);
  return { look, blink, move, ms };
}

/**
 * A new spot to look at, mostly on the other side from the last one (people
 * glance back and forth, not at random), sometimes straight ahead.
 */
function wander(rnd: () => number, prevX: number, yLo: number, yHi: number, reach = 0.8): [number, number] {
  if (rnd() < 0.15) return [0, between(rnd, yLo, yHi)];
  const side = Math.abs(prevX) > 0.15 && rnd() < 0.72 ? -Math.sign(prevX) : rnd() < 0.5 ? -1 : 1;
  return [side * between(rnd, 0.3, reach), between(rnd, yLo, yHi)];
}

/**
 * What a mini does on its turn. `turn` counts its turns (0 first), `prevX`
 * is where it last looked. Groovy's own choices, per state.
 */
export function planCue(state: string, lookName: LifeLook | null | undefined, turn: number, prevX: number, rnd: () => number = Math.random): Cue {
  const el: LifeLook = lookName ?? "night";
  const r = rnd();
  switch (state) {
    case "sleeping":
      return { look: null, blink: false, move: null, ms: 0 };
    case "working":
      // Eyes down at the work, flicking side to side; now and then a nod.
      return burst(wander(rnd, prevX, 0.15, 0.45, 0.65), r < 0.12, r > 0.6 ? "nod" : null, el);
    case "searching":
      return burst(wander(rnd, prevX, -0.15, 0.1, 0.9), false, null, el);
    case "thinking":
      return burst(wander(rnd, prevX, -0.6, -0.3, 0.55), r < 0.2, null, el);
    case "approval":
    case "question":
      // Needs you: looks out at the user and bounces; every third turn a blink instead.
      return turn % 3 === 2 ? burst([0, 0.2], true, null, el) : burst([between(rnd, -0.12, 0.12), 0.22], false, "bounce", el);
    case "error":
      // Worried: eyes low and to the side, a small shiver.
      return burst([Math.sign(prevX || 1) * -between(rnd, 0.15, 0.4), between(rnd, 0.3, 0.5)], r < 0.3, r < 0.65 ? "worry" : null, el);
    case "finished":
      // Done: looks up, pleased, and puffs or hops.
      return burst([between(rnd, -0.3, 0.3), -0.25], false, r < 0.55 ? "puff" : "hop", el);
    default: {
      // Idle (and the looks): mostly glances, some blinks, now and then the element or a hop.
      if (r < 0.52) return burst(wander(rnd, prevX, -0.45, 0.35), rnd() < 0.22, null, el);
      if (r < 0.66) return burst(null, true, null, el);
      if (r < 0.86) return burst(rnd() < 0.5 ? wander(rnd, prevX, -0.3, 0.2, 0.5) : null, false, lookName ? ELEMENT_MOVE[lookName] : "squish", el);
      if (r < 0.95) return burst([0, 0], false, "squish", el);
      return burst(wander(rnd, prevX, -0.3, 0.1), false, "hop", el);
    }
  }
}

/** Pushes `at` later until it is at least MIN_APART_MS from every other due time. */
export function spread(at: number, others: Iterable<number>): number {
  // One pass in order: `at` only moves later, so the times already passed stay
  // at least MIN_APART_MS behind it. (A repeat-until-still loop never ended when
  // rounding left `o + MIN_APART_MS - o` a hair under MIN_APART_MS.)
  for (const o of [...others].sort((a, b) => a - b)) {
    if (Math.abs(o - at) < MIN_APART_MS) at = o + MIN_APART_MS;
  }
  return at;
}

export interface LifeTimers {
  now: () => number;
  set: (fn: () => void, ms: number) => unknown;
  clear: (id: unknown) => void;
  rnd?: () => number;
}

/**
 * One clock for every mini: each key has a due time; a single timer is set
 * for the earliest. `arm(false)` (expanded, hidden, asleep, Game Mode…)
 * clears it, so nothing at all runs while paused; `arm(true)` after a pause
 * spreads the turns out again instead of firing them all together.
 */
export class LifeClock<K> {
  private due = new Map<K, number>();
  private states = new Map<K, string>();
  private timer: unknown = null;
  private timerAt = Infinity;
  private paused = true;
  private readonly t: LifeTimers;
  private readonly rnd: () => number;
  /** Called with the minis whose turn it is. */
  onDue: (keys: K[]) => void = () => {};

  constructor(t: LifeTimers) {
    this.t = t;
    this.rnd = t.rnd ?? Math.random;
  }

  get size(): number {
    return this.due.size;
  }

  /** Whether the shared timer is set (for tests and the quiet check). */
  get armed(): boolean {
    return this.timer != null;
  }

  dueOf(key: K): number | undefined {
    return this.due.get(key);
  }

  add(key: K, state: string) {
    if (this.due.has(key)) return this.setState(key, state);
    const at = this.t.now() + FIRST_MS + this.due.size * STAGGER_MS + this.rnd() * 600;
    this.states.set(key, state);
    this.due.set(key, spread(at, this.due.values()));
  }

  /** A new state: its next turn comes soon, so the change shows. */
  setState(key: K, state: string) {
    if (!this.due.has(key) || this.states.get(key) === state) return;
    this.states.set(key, state);
    const others = [...this.due].filter(([k]) => k !== key).map(([, v]) => v);
    this.due.set(key, spread(this.t.now() + 250 + this.rnd() * 350, others));
  }

  remove(key: K) {
    this.due.delete(key);
    this.states.delete(key);
  }

  /** Keeps only these keys (views are rebuilt whole). */
  keep(alive: (key: K) => boolean) {
    for (const k of [...this.due.keys()]) if (!alive(k)) this.remove(k);
  }

  /** Sets (or clears) the one timer. */
  arm(allowed: boolean) {
    if (!allowed || this.due.size === 0) {
      this.disarm();
      this.paused = true;
      return;
    }
    const now = this.t.now();
    if (this.paused) {
      this.paused = false;
      // Back from a pause: turns that fell due meanwhile are spread out again.
      let i = 0;
      for (const k of this.due.keys()) {
        const d = this.due.get(k)!;
        if (d < now + FIRST_MS) {
          const others = [...this.due].filter(([o]) => o !== k).map(([, v]) => v);
          this.due.set(k, spread(now + FIRST_MS + i * STAGGER_MS + this.rnd() * 500, others));
        }
        i++;
      }
    }
    const first = Math.min(...this.due.values());
    if (this.timer != null && this.timerAt <= first) return;
    this.disarm();
    this.timerAt = first;
    this.timer = this.t.set(() => this.fire(), Math.max(16, first - now));
  }

  private disarm() {
    if (this.timer != null) this.t.clear(this.timer);
    this.timer = null;
    this.timerAt = Infinity;
  }

  private fire() {
    this.timer = null;
    this.timerAt = Infinity;
    const now = this.t.now();
    const keys = [...this.due].filter(([, d]) => d <= now + 20).map(([k]) => k);
    for (const k of keys) {
      const others = [...this.due].filter(([o]) => o !== k).map(([, v]) => v);
      this.due.set(k, spread(now + nextGap(this.states.get(k) ?? "idle", this.rnd), others));
    }
    if (keys.length) this.onDue(keys);
    // onDue may have paused us (arm(false)); otherwise the next turn.
    if (!this.paused) this.arm(true);
  }
}
