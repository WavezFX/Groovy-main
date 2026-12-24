// The corner's minis look around by themselves (docs/ui/island/MINIS_ALIVE.md):
// the shared scheduler (one timer for every mini, staggered turns, paused
// with no timer at all) and what each state does on its turn.

import { test } from "node:test";
import assert from "node:assert/strict";
import { LifeClock, MIN_APART_MS, FIRST_MS, nextGap, planCue, spread, ELEMENT_MOVE } from "../src/core/minilife.ts";

/** A fake clock and timer queue: `live` is how many timers are set right now. */
function fakeTimers() {
  let clock = 0;
  let id = 0;
  const timers = new Map();
  let maxLive = 0;
  const t = {
    now: () => clock,
    set: (fn, ms) => {
      timers.set(++id, { fn, at: clock + ms });
      maxLive = Math.max(maxLive, timers.size);
      return id;
    },
    clear: (i) => timers.delete(i),
    rnd: mulberry(7),
  };
  /** Runs the clock forward to `until`, firing timers in order. */
  const run = (until) => {
    for (;;) {
      const next = [...timers].sort((a, b) => a[1].at - b[1].at)[0];
      if (!next || next[1].at > until) break;
      timers.delete(next[0]);
      clock = next[1].at;
      next[1].fn();
    }
    clock = until;
  };
  return { t, run, get live() { return timers.size; }, get maxLive() { return maxLive; }, get clock() { return clock; } };
}

function mulberry(seed) {
  return () => {
    seed |= 0; seed = (seed + 0x6d2b79f5) | 0;
    let r = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    r = (r + Math.imul(r ^ (r >>> 7), 61 | r)) ^ r;
    return ((r ^ (r >>> 14)) >>> 0) / 4294967296;
  };
}

test("three minis share one timer, and their turns are staggered, never in step", () => {
  const f = fakeTimers();
  const clock = new LifeClock(f.t);
  const turns = [];
  clock.onDue = (keys) => { for (const k of keys) turns.push({ k, at: f.clock }); };
  for (const k of ["night", "ember", "frost"]) clock.add(k, "idle");
  clock.arm(true);
  f.run(60_000);
  assert.equal(f.maxLive, 1, "one page timer for all the minis, never one each");
  for (const k of ["night", "ember", "frost"]) {
    const mine = turns.filter((x) => x.k === k);
    assert.ok(mine.length >= 10 && mine.length <= 26, `${k} takes a turn every few seconds (${mine.length} in 60 s)`);
  }
  const at = turns.map((x) => x.at).sort((a, b) => a - b);
  for (let i = 1; i < at.length; i++) assert.ok(at[i] - at[i - 1] >= MIN_APART_MS - 1, `turns ${at[i - 1]} and ${at[i]} too close`);
  // The first turns come one after the other, not together.
  const firsts = ["night", "ember", "frost"].map((k) => turns.find((x) => x.k === k).at);
  assert.ok(new Set(firsts).size === 3);
});

test("paused (open, hidden, asleep, Game Mode…): no timer at all, and no turns pile up", () => {
  const f = fakeTimers();
  const clock = new LifeClock(f.t);
  let n = 0;
  clock.onDue = (keys) => { n += keys.length; };
  for (const k of ["a", "b", "c"]) clock.add(k, "idle");
  clock.arm(true);
  assert.equal(f.live, 1);
  clock.arm(false);
  assert.equal(f.live, 0, "paused: the timer is cleared");
  assert.equal(clock.armed, false);
  f.run(120_000);
  assert.equal(n, 0, "nothing runs while paused");
  // Back: the turns that fell due are spread out again, from a moment later.
  clock.arm(true);
  const dues = ["a", "b", "c"].map((k) => clock.dueOf(k)).sort((x, y) => x - y);
  assert.ok(dues[0] >= f.clock + FIRST_MS, "no turn fires the moment it comes back");
  for (let i = 1; i < 3; i++) assert.ok(dues[i] - dues[i - 1] >= MIN_APART_MS - 1, "and they are apart");
  f.run(f.clock + 30_000);
  assert.ok(n > 6);
});

test("no minis, no timer; a removed mini takes no more turns", () => {
  const f = fakeTimers();
  const clock = new LifeClock(f.t);
  clock.arm(true);
  assert.equal(f.live, 0, "an empty corner sets no timer");
  const seen = new Set();
  clock.onDue = (keys) => keys.forEach((k) => seen.add(k));
  clock.add("x", "idle");
  clock.add("y", "idle");
  clock.arm(true);
  clock.keep((k) => k === "x");
  f.run(30_000);
  assert.deepEqual([...seen], ["x"]);
  clock.keep(() => false);
  clock.arm(true);
  assert.equal(f.live, 0);
});

test("a state change brings the mini's next turn forward, so it shows", () => {
  const f = fakeTimers();
  const clock = new LifeClock(f.t);
  clock.add("t", "idle");
  clock.arm(true);
  f.run(100);
  clock.setState("t", "approval");
  assert.ok(clock.dueOf("t") <= f.clock + 650);
});

test("each turn is a short burst: 0.3–0.85 s of frames, then nothing until the next", () => {
  const rnd = mulberry(3);
  for (const state of ["idle", "working", "searching", "thinking", "approval", "question", "error", "finished", "ratelimit"]) {
    for (const look of [null, "night", "ember", "frost"]) {
      for (let i = 0; i < 200; i++) {
        const c = planCue(state, look, i, rnd() * 2 - 1, rnd);
        assert.ok(c.ms >= 290 && c.ms <= 850, `${state} ${look}: ${c.ms} ms`);
        if (c.look) for (const v of c.look) assert.ok(v >= -1 && v <= 1);
      }
    }
    for (let i = 0; i < 100; i++) assert.ok(nextGap(state, rnd) >= 1200, "never more often than every 1.2 s");
  }
  assert.equal(planCue("sleeping", null, 0, 0, rnd).ms, 0, "asleep: no turns drawn");
});

test("each state has its own manner", () => {
  const rnd = mulberry(11);
  const many = (state, look = null) => Array.from({ length: 300 }, (_, i) => planCue(state, look, i, i % 2 ? 0.5 : -0.5, rnd));
  // Working: busy little glances down at the work, some nods.
  const work = many("working");
  assert.ok(work.every((c) => c.look && c.look[1] >= 0.15));
  assert.ok(work.some((c) => c.move === "nod"));
  // Needs you: looks out at the user and bounces.
  const ask = many("approval");
  assert.ok(ask.every((c) => c.look && Math.abs(c.look[0]) <= 0.15 && c.look[1] > 0));
  assert.ok(ask.filter((c) => c.move === "bounce").length >= 180);
  // Error: worried, eyes low, a shiver.
  const err = many("error");
  assert.ok(err.every((c) => c.look[1] >= 0.3));
  assert.ok(err.some((c) => c.move === "worry"));
  // Done: happy, looking up, a puff or a hop.
  assert.ok(many("finished").every((c) => (c.move === "puff" || c.move === "hop") && c.look[1] < 0));
  // Idle looks: mostly glances, to both sides, blinks, and the look's own element.
  for (const look of ["night", "ember", "frost"]) {
    const idle = many("idle", look);
    const glances = idle.filter((c) => c.look && !c.move);
    assert.ok(glances.length > 120, "mostly glances");
    assert.ok(glances.some((c) => c.look[0] < -0.2) && glances.some((c) => c.look[0] > 0.2), "left and right");
    assert.ok(glances.some((c) => c.look[1] < -0.2) && glances.some((c) => c.look[1] > 0.2), "up and down");
    assert.ok(idle.some((c) => c.blink));
    assert.ok(idle.some((c) => c.move === ELEMENT_MOVE[look]), `${look}: its element's move`);
    assert.ok(idle.some((c) => c.move === "hop"));
  }
  assert.deepEqual(ELEMENT_MOVE, { night: "sway", ember: "flicker", frost: "wobble" });
});

test("glances mostly go back the other way", () => {
  const rnd = mulberry(5);
  let flips = 0;
  let n = 0;
  for (let i = 0; i < 400; i++) {
    const c = planCue("searching", null, i, 0.6, rnd);
    if (Math.abs(c.look[0]) < 0.01) continue;
    n++;
    if (c.look[0] < 0) flips++;
  }
  assert.ok(flips / n > 0.6);
});

test("spread keeps every turn apart", () => {
  assert.equal(spread(1000, [0, 3000]), 1000);
  assert.equal(spread(1000, [900]), 900 + MIN_APART_MS);
  assert.equal(spread(1000, [900, 1300]), 1300 + MIN_APART_MS);
});

test("spread ends when rounding leaves o + MIN_APART_MS - o a hair short (it used to spin forever)", () => {
  const o = 1988.6043295394131;
  assert.ok(Math.abs(o - (o + MIN_APART_MS)) < MIN_APART_MS, "the rounding case this test needs");
  assert.equal(spread(o, [o]), o + MIN_APART_MS);
  assert.equal(spread(o, [o - 100, o, o + 10]), o + 10 + MIN_APART_MS);
});
