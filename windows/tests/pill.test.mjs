// The island's Pill shape (the owner, Dec 2026): a small floating capsule with
// squircle corners that grows into the open island. Checks the geometry and
// the squircle path at several sizes, the hit bounds (the same as Rust's
// island.rs / squircle.rs), the morph's order, the setting's migration
// (Pill for everyone, moved once; a Classic chosen afterwards stays) and the
// Settings row that switches it.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { installFakeDom } from "./fakedom.mjs";
import { sent } from "./tauri.mjs";
import {
  PILL_BOT, PILL_GAP, PILL_H, PILL_HIT_MARGIN, PILL_MINI_INSET, PILL_OPEN_R, PILL_OVERSHOOT, PILL_REST_RX, PILL_W_ALONE, PILL_W_MINIS,
  SQUIRCLE_K, SQUIRCLE_N, cornerShapeSupported, easeOutSoftBack, insideSquircle, morphPlan, parseShape, pillRadii, pillRestSize, squirclePath, squirclePoints,
} from "../src/core/pill.ts";

registerHooks({
  resolve(spec, ctx, next) {
    if (spec.endsWith(".css")) return { url: "data:text/javascript,export default ''", shortCircuit: true };
    return next(spec, ctx);
  },
});

// w, h, corner width, corner height: folded alone and with minis, open,
// a grown tile, the live strip, mid-morph (wide and short, then tall and narrow).
const SIZES = [
  [PILL_W_ALONE, PILL_H, PILL_REST_RX, PILL_H / 2],
  [PILL_W_MINIS, PILL_H, PILL_REST_RX, PILL_H / 2],
  [640, 236, PILL_OPEN_R, PILL_OPEN_R],
  [700, 300, PILL_OPEN_R, PILL_OPEN_R],
  [300, 40, 20, 20],
  [540, 34, 30, 25],
  [40, 300, PILL_OPEN_R, PILL_OPEN_R],
];

test("the folded pill fits Groovy's face and the minis, and floats under the edge", () => {
  assert.deepEqual(pillRestSize(0), { w: PILL_W_ALONE, h: PILL_H, rx: PILL_REST_RX, ry: PILL_H / 2 });
  assert.deepEqual(pillRestSize(3), { w: PILL_W_MINIS, h: PILL_H, rx: PILL_REST_RX, ry: PILL_H / 2 });
  assert.ok(PILL_GAP > 0 && PILL_GAP <= 8, "just below the top edge, not glued to it");
  // Groovy's face (20 px) sits inside the left curve; the minis' corner (45 × 29)
  // inside the straight part, clear of the right curve.
  const face = PILL_BOT.diameter / 2;
  for (let a = 0; a < 2 * Math.PI; a += Math.PI / 8) {
    const [x, y] = [PILL_BOT.cx + face * Math.cos(a), PILL_BOT.cy + face * Math.sin(a)];
    assert.ok(insideSquircle(x, y, PILL_W_ALONE, PILL_H, PILL_REST_RX, PILL_H / 2), `his face fits (${x.toFixed(1)}, ${y.toFixed(1)})`);
  }
  const minisX = PILL_W_MINIS - PILL_MINI_INSET - 45;
  assert.ok(minisX > PILL_BOT.cx + face + 4, "the minis clear his face");
  const minisY = PILL_H / 2 - 14.5;
  for (const [x, y] of [[minisX, minisY], [minisX + 45, minisY], [minisX, minisY + 29], [minisX + 45, minisY + 29]]) {
    assert.ok(insideSquircle(x, y, PILL_W_MINIS, PILL_H, PILL_REST_RX, PILL_H / 2), `the minis' corner (${x}, ${y}) is inside`);
  }
  assert.ok(PILL_W_MINIS < 288 / 2 + 1, "much smaller than Classic's 288 × 32");
});

test("the corners shrink together when a side is too short, as CSS does", () => {
  assert.deepEqual(pillRadii(112, 34, 28, 17), { rx: 28, ry: 17 });
  assert.deepEqual(pillRadii(640, 34, 32, 32), { rx: 17, ry: 17 }, "mid-morph: short and wide");
  assert.deepEqual(pillRadii(40, 300, 32, 32), { rx: 20, ry: 20 });
  assert.deepEqual(pillRadii(0, 34, 28, 17), { rx: 0, ry: 0 });
  assert.deepEqual(pillRadii(100, 34, Number.NaN, 17), { rx: 0, ry: 0 });
});

test("the squircle path runs round the box on the curve at every size, where CSS draws superellipse(1.5)", () => {
  assert.equal(SQUIRCLE_K, 1.5);
  assert.ok(Math.abs(SQUIRCLE_N - 2.828) < 0.001, "exponent 2^1.5: above 2, so the curvature is continuous where it meets the sides");
  for (const [w, h, rx0, ry0] of SIZES) {
    const pts = squirclePoints(w, h, rx0, ry0, 12);
    assert.equal(pts.length, 48);
    for (const [x, y] of pts) assert.ok(x >= -1e-9 && x <= w + 1e-9 && y >= -1e-9 && y <= h + 1e-9, `${x},${y} inside ${w}×${h}`);
    const { rx, ry } = pillRadii(w, h, rx0, ry0);
    for (const [x, y] of pts) {
      const dx = x < rx ? rx - x : x > w - rx ? x - (w - rx) : 0;
      const dy = y < ry ? ry - y : y > h - ry ? y - (h - ry) : 0;
      if (dx > 1e-9 && dy > 1e-9) assert.ok(Math.abs((dx / rx) ** SQUIRCLE_N + (dy / ry) ** SQUIRCLE_N - 1) < 1e-9, `${x},${y} on the curve`);
    }
    // Nearly even steps along each corner (polar sampling).
    for (let c = 0; c < 4; c++) {
      const steps = [];
      for (let i = c * 12 + 1; i < c * 12 + 12; i++) steps.push(Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
      assert.ok(Math.max(...steps) / Math.min(...steps) < 3.5, `even steps at ${w}×${h}`);
    }
    const d = squirclePath(w, h, rx0, ry0);
    assert.match(d, /^M[\d. ]+(L[\d. ]+){47}Z$/, "M, 47 L, Z");
    assert.ok(!/NaN|e[-+]/.test(d));
    const moved = squirclePath(w, h, rx0, ry0, 0.5, 6);
    assert.ok(moved.startsWith(`M${Math.round((w - rx + 0.5) * 100) / 100} 6`));
  }
  // Measured in Chrome 153: a 108 × 34 box, border-radius 28px / 17px,
  // corner-shape superellipse(1.5); its left edge at five rows (± 0.4 px).
  for (const [row, css] of [[1, 11], [3, 6.25], [5, 3.5], [8, 1.5], [12, 0.25]]) {
    let x = 0;
    while (!insideSquircle(x, row + 0.5, 108, 34, 28, 17)) x += 0.01;
    assert.ok(Math.abs(x - css) < 0.4, `row ${row}: ${x.toFixed(2)} against ${css}`);
  }
  assert.equal(squirclePath(0, 30, 10, 10), "");
  assert.equal(squirclePoints(100, 30, 0, 0).length, 4, "no radius: the box");
});

test("hit bounds: the squircle and a small round margin, not the box (as island.rs)", () => {
  // The folded pill in window coordinates: x 0, y PILL_GAP.
  const at = (x, y, m = PILL_HIT_MARGIN) => insideSquircle(x, y - PILL_GAP, PILL_W_MINIS, PILL_H, PILL_REST_RX, PILL_H / 2, m);
  assert.ok(at(56, 23), "its middle");
  assert.ok(at(56, 0), "the gap above it, against the screen's edge");
  assert.ok(!at(0.5, PILL_GAP + 0.5, 0), "the box's corner: outside the curve");
  assert.ok(!at(3, PILL_GAP + 3, 0), "still outside, well into the corner's box");
  assert.ok(!at(56, PILL_GAP + PILL_H + 6.5), "Classic's 14 px margin would take this; the pill's 6 doesn't");
  assert.ok(!at(-8, 23), "beside it");
  assert.ok(!at(-1, 1), "the margin's corner is a curve too");
  assert.ok(!insideSquircle(10, 10, 0, 30, 10, 10, 6), "nothing drawn: nothing takes the mouse");
  // Same numbers as the Rust test the_pill_takes_the_mouse_only_on_its_squircle_and_a_small_margin.
  const rust = readFileSync(new URL("../src-tauri/src/island.rs", import.meta.url), "utf8");
  assert.match(rust, new RegExp(`pub const PILL_HIT_MARGIN: f64 = ${PILL_HIT_MARGIN}\\.0;`));
  const sq = readFileSync(new URL("../src-tauri/src/squircle.rs", import.meta.url), "utf8");
  assert.match(sq, new RegExp(`pub const K: f64 = ${SQUIRCLE_K};`));
  const css = readFileSync(new URL("../src/style.css", import.meta.url), "utf8");
  assert.match(css, new RegExp(`corner-shape: superellipse\\(${SQUIRCLE_K}\\)`));
});

test("the morph: opening the width leads and the content waits; closing the height folds first", () => {
  const open = morphPlan({ w: PILL_W_MINIS, h: PILL_H }, { w: 640, h: 236 }, 400, false);
  assert.equal(open.w.delay, 0);
  assert.ok(open.h.delay > 0 && open.h.delay < open.w.dur, "the height follows, overlapping");
  assert.equal(open.w.ease, "back", "a slight overshoot on the width");
  assert.ok(open.contentDelay >= open.w.dur && open.contentDelay < open.total, "content after the shape has (almost) settled");
  assert.ok(open.h.delay + open.h.dur <= open.total && open.w.delay + open.w.dur <= open.total);
  const close = morphPlan({ w: 640, h: 236 }, { w: PILL_W_MINIS, h: PILL_H }, 400, false);
  assert.equal(close.h.delay, 0);
  assert.ok(close.w.delay > 0, "the width draws in after the height");
  assert.equal(close.contentDelay, 0, "content goes at once");
  assert.equal(close.w.ease, "out", "no overshoot closing");
  // A grown tile: wider and taller, the same order.
  const grow = morphPlan({ w: 640, h: 236 }, { w: 700, h: 300 }, 400, false);
  assert.ok(grow.h.delay > 0 && grow.w.ease === "back");
  // Minis come or go: one soft move.
  const wider = morphPlan({ w: PILL_W_ALONE, h: PILL_H }, { w: PILL_W_MINIS, h: PILL_H }, 400, false);
  assert.equal(wider.w.delay, 0);
  assert.equal(wider.h.delay, 0);
  // Reduced motion: one short move, no stagger, no overshoot.
  const reduced = morphPlan({ w: PILL_W_MINIS, h: PILL_H }, { w: 640, h: 236 }, 120, true);
  for (const leg of [reduced.w, reduced.h, reduced.r]) assert.deepEqual(leg, { delay: 0, dur: 120, ease: "out" });
  assert.equal(reduced.contentDelay, 0);
});

test("the overshoot is small, lands exactly, and the window makes room for it", () => {
  assert.equal(easeOutSoftBack(0), 0);
  assert.ok(Math.abs(easeOutSoftBack(1) - 1) < 1e-12);
  let peak = 0;
  for (let i = 0; i <= 1000; i++) peak = Math.max(peak, easeOutSoftBack(i / 1000));
  assert.ok(peak > 1.01 && peak < 1 + PILL_OVERSHOOT, `peak ${peak}`);
  // The widest open size with its overshoot still fits the 720 px panel.
  assert.ok(700 * (1 + PILL_OVERSHOOT) <= 720);
});

test("the setting: Pill for everyone, Classic only when chosen (pill move)", async () => {
  assert.equal(parseShape(undefined), "pill", "a settings file without a shape: Pill");
  assert.equal(parseShape("classic"), "classic", "chosen in Settings");
  assert.equal(parseShape("round"), "pill");
  assert.equal(parseShape("pill"), "pill");
  const { DEFAULT_SETTINGS } = await import("../src/core/state.ts");
  assert.equal(DEFAULT_SETTINGS.islandShape, "pill");
  // Rust: Settings::default() is pill, a file without the field too, and every
  // install from before is moved to Pill once (pillDefault), so a Classic
  // chosen afterwards stays.
  const rust = readFileSync(new URL("../src-tauri/src/settings.rs", import.meta.url), "utf8");
  assert.doesNotMatch(rust, /classic_shape/);
  assert.match(rust, /island_shape: "pill"\.into\(\)/);
  assert.match(rust, /#\[serde\(default\)\]\s*pub pill_default: bool/);
  const lib = readFileSync(new URL("../src-tauri/src/lib.rs", import.meta.url), "utf8");
  assert.match(lib, /!first_run && settings::make_pill_default\(&mut loaded\)/);
  assert.match(lib, /settings\.pill_default = current\.pill_default \|\| settings\.pill_default/, "a window's older copy never undoes it");
  assert.equal(cornerShapeSupported(), false, "no CSS here: the clip-path fallback would be used");
});

test("Settings → Island → Island shape switches it, with its preview", async () => {
  const { root } = installFakeDom();
  document.addEventListener = () => {};
  document.visibilityState = "visible";
  globalThis.addEventListener ??= () => {};
  globalThis.matchMedia ??= () => ({ matches: false, addEventListener() {} });
  globalThis.requestAnimationFrame ??= () => 0;
  const { Bridge } = await import("../src/core/bridge.ts");
  const { islandPage } = await import("../src/settings/islandpage.ts");
  const { DEFAULT_SETTINGS } = await import("../src/core/state.ts");
  const settings = { ...structuredClone(DEFAULT_SETTINGS), islandShape: undefined };
  const page = await islandPage(settings, () => Bridge.saveSettings(settings), () => {}, () => {});
  root().append(page);
  const btn = (id) => page.find("button").find((b) => b.getAttribute("data-shape") === id);
  const preview = () => page.find(".hub-i-island")[0];
  assert.equal(btn("pill").getAttribute("aria-checked"), "true", "no shape in the file: Pill");
  assert.ok(preview().classList.contains("pill"));
  btn("classic").fire("click");
  assert.equal(settings.islandShape, "classic");
  assert.ok(!preview().classList.contains("pill"));
  btn("pill").fire("click");
  assert.equal(settings.islandShape, "pill");
  assert.equal(sent("save_settings").at(-1).settings.islandShape, "pill", "the save sends it to Rust");
  assert.equal(btn("pill").getAttribute("aria-checked"), "true");
  assert.ok(preview().classList.contains("pill"), "the preview floats with squircle corners");
  btn("classic").fire("click");
  assert.equal(sent("save_settings").at(-1).settings.islandShape, "classic");
});

test("nothing animates at rest: the pill's CSS is static and its morph adds no timer", () => {
  const css = readFileSync(new URL("../src/style.css", import.meta.url), "utf8");
  const block = css.slice(css.indexOf("/* The pill (Settings"), css.indexOf("#bot-canvas,"));
  assert.ok(block.includes("corner-shape: superellipse(1.5)"));
  assert.ok(!/animation|transition/.test(block.replace(/\/\*[\s\S]*?\*\//g, "")), "no animation or transition in the pill's rules");
  const island = readFileSync(new URL("../src/island/island.ts", import.meta.url), "utf8");
  const morph = island.slice(island.indexOf("  private morphPill("), island.indexOf("  private setShape("));
  assert.ok(morph.length > 100);
  assert.ok(!/setTimeout|setInterval|requestAnimationFrame/.test(morph), "the content's wait is a CSS delay");
  assert.match(island, /setIslandRect\(rect\.x, rect\.y, rect\.w, rect\.h, rect\.r, this\.pill \? "pill" : "classic", rect\.ry\)/);
});
