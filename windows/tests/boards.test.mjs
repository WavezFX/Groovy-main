// Settings boards (docs/ui/settings-boards/NOTES.md): the one shared loop
// runs only while a board is on screen and the window focused, gives a still
// picture with reduced motion, and the boards keep their particles few.

import { test } from "node:test";
import assert from "node:assert/strict";
import { installFakeDom } from "./fakedom.mjs";

installFakeDom();
const frames = [];
let focused = true;
let reduced = false;
let report = null;
globalThis.requestAnimationFrame = (cb) => {
  frames.push(cb);
  return frames.length;
};
globalThis.addEventListener ??= () => {};
document.addEventListener = () => {};
document.visibilityState = "visible";
document.hasFocus = () => focused;
globalThis.IntersectionObserver = class {
  constructor(cb) {
    report = cb;
  }
  observe() {}
  unobserve() {}
};
globalThis.matchMedia = (q) => ({ get matches() { return q.includes("reduced-motion") ? reduced : false; }, addEventListener() {} });

const { animate } = await import("../src/hub/hero.ts");
const { moteCount, phraseEnvelope } = await import("../src/hub/board.ts");

/** Runs the frames waiting now (one loop turn). */
function turn() {
  const now = frames.splice(0);
  for (const f of now) f(performance.now());
  return now.length;
}
const canvas = () => ({ isConnected: true, width: 300, height: 100 });

test("a board on screen in the focused window is drawn every frame", () => {
  const c = canvas();
  let drawn = 0;
  animate(c, () => drawn++);
  assert.equal(turn(), 1);
  assert.equal(drawn, 1);
  assert.equal(frames.length, 1, "the next frame is asked for");
  turn();
  assert.equal(drawn, 2);
  // Left on screen: drop it for the next tests.
  c.isConnected = false;
  turn();
  turn();
  assert.equal(frames.length, 0);
});

test("the loop stops when the window loses the focus, and comes back with a poke", () => {
  const c = canvas();
  let drawn = 0;
  const loop = animate(c, () => drawn++);
  focused = false;
  turn();
  assert.equal(drawn, 1);
  assert.equal(frames.length, 0, "no frame asked for while another window is in front");
  focused = true;
  loop.poke();
  turn();
  assert.equal(drawn, 2);
  c.isConnected = false;
  turn();
  turn();
});

test("scrolled out of view: not drawn, its pixels given back, the loop stops", () => {
  const c = canvas();
  let drawn = 0;
  animate(c, () => drawn++);
  turn();
  assert.equal(drawn, 1);
  report([{ target: c, isIntersecting: false }]);
  assert.equal(c.width, 0, "the backing pixels go");
  turn();
  assert.equal(drawn, 1);
  assert.equal(frames.length, 0);
  report([{ target: c, isIntersecting: true }]);
  turn();
  assert.equal(drawn, 2, "back on screen, drawn again");
  c.isConnected = false;
  turn();
  turn();
});

test("reduced motion: one still picture, drawn again only after a change", () => {
  reduced = true;
  const c = canvas();
  let drawn = 0;
  const loop = animate(c, (dt) => {
    drawn++;
    assert.equal(dt, 0);
  });
  turn();
  assert.equal(drawn, 1);
  assert.equal(frames.length, 0, "nothing more is asked for");
  loop.poke();
  turn();
  assert.equal(drawn, 2);
  assert.equal(frames.length, 0);
  reduced = false;
  c.isConnected = false;
  loop.poke();
  turn();
});

test("boards keep their particles few", () => {
  assert.equal(moteCount(0, 0), 14);
  assert.equal(moteCount(700, 180), 24);
  assert.equal(moteCount(4000, 3000), 32);
});

test("the test phrase's wave: a bump a word, silent at the ends and at a full stop", () => {
  const env = phraseEnvelope("Hi, I'm Groovy. This is how I sound.");
  assert.equal(env(0), 0);
  assert.equal(env(1), 0);
  const samples = Array.from({ length: 200 }, (_, i) => env(i / 200));
  assert.ok(samples.every((v) => v >= 0 && v <= 1));
  assert.ok(Math.max(...samples) > 0.8, "the longest word is loud");
  // Words and rests: the level falls to zero between some words.
  let rests = 0;
  for (let i = 1; i < samples.length; i++) if (samples[i] === 0 && samples[i - 1] > 0) rests++;
  assert.ok(rests >= 3, `rests between words (${rests})`);
  assert.equal(phraseEnvelope("")(0.5), 0);
});
