// The floating capsules after the owner's photos (Dec 2026,
// docs/ui/capsules/owner-photos): the open sequence (capsules from the first
// frame, the region set once per morph), the region holding grown cards and
// moving tiles, pages and hidden views that can't paint, the page dots, the
// capsule tooltip, the model picker beside his face, and the drop panel.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { CAPSULE_SELECTOR, CAPSULE_VIEWS, ENTER_STEP_MS, capsPlan, measureParts, restingBox } from "../src/island/capsules.ts";
import { TIP_DELAY_MS, adoptTitle, adoptTitles, placeTip } from "../src/views/tip.ts";

const read = (p) => readFileSync(new URL(p, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const CAPS = read("../src/views/capsules.css");
const STYLE = read("../src/style.css");
const ISLAND = read("../src/island/island.ts");
const LAYER = read("../src/island/capsules.ts");
/** The last rule for exactly `selector` (later rules win). */
const rule = (css, selector) => {
  const at = css.lastIndexOf(`\n${selector} {`) + 1;
  assert.ok(at > 0, `no rule for ${selector}`);
  return css.slice(at, css.indexOf("}", at));
};

// ── 1. The open sequence ──────────────────────────────────────────────────────

test("open: capsules are on from the first frame a capsule view opens, even while the shape still moves", () => {
  // Folded → opening (the shape just started to move): on now, measured now.
  assert.deepEqual(capsPlan({ on: false, settling: false }, { open: true, settling: true }), { on: true, measure: true });
  // Still moving: nothing measured again per frame.
  assert.deepEqual(capsPlan({ on: true, settling: true }, { open: true, settling: true }), { on: true, measure: false });
  // Settled: measured once more.
  assert.deepEqual(capsPlan({ on: true, settling: true }, { open: true, settling: false }), { on: true, measure: true });
  // At rest: nothing.
  assert.deepEqual(capsPlan({ on: true, settling: false }, { open: true, settling: false }), { on: true, measure: false });
  // Folding: off at once.
  assert.deepEqual(capsPlan({ on: true, settling: false }, { open: false, settling: true }), { on: false, measure: false });
  // The island no longer waits for the shape to settle (or 200 ms after it) before the capsules.
  assert.ok(!/!settling && !this\.uploadActive/.test(ISLAND), "caps still wait for the shape");
  assert.ok(!/CAPS_AFTER_MS/.test(LAYER), "the 200 ms wait is back");
  assert.match(LAYER, /this\.islandEl\.classList\.add\("caps"\);\n\s+this\.enter\(\);\n[^\n]*\n\s+this\.measure\(\);/);
  // The content doesn't wait for a panel that isn't drawn.
  assert.match(ISLAND, /opening && !capsules \? `\$\{plan\.contentDelay\}ms` : "0ms"/);
});

test("open: the first frame paints no panel: transparent, nothing clipping the capsules, no clip-path wipe", () => {
  const first = CAPS.indexOf('body[data-backdrop="none"] #island.caps {');
  const none = CAPS.slice(first, CAPS.indexOf("}", first));
  assert.match(rule(CAPS, 'body[data-backdrop="none"] #island.caps'), /clip-path: none !important;/);
  assert.match(none, /background: transparent !important/);
  assert.match(none, /box-shadow: none !important/);
  assert.match(rule(CAPS, 'body[data-backdrop="none"] #island.caps #island-clip'), /overflow: visible/);
  assert.match(CAPS, /#island\.caps \.view,\n#island\.caps \.view\.on \{\n  clip-path: none;/);
  // The window's own background and WebView2's default one are clear (lib.rs).
  const rs = read("../src-tauri/src/lib.rs");
  assert.match(rs, /const ISLAND_BACKGROUND: tauri::window::Color = tauri::window::Color\(0, 0, 0, 0\);/);
  assert.match(rs, /\.background_color\(ISLAND_BACKGROUND\)\.build\(\)/);
});

test("open: the region is set for where the island is going, once per morph, not every frame", () => {
  // applyGeometry pushes the goal rect while capsules are on (pushedRect compare stops repeats).
  assert.match(ISLAND, /const at = caps \? this\.goalRect\(\) : this\.islandRect\(\);/);
  assert.match(ISLAND, /new CapsuleLayer\(this\.islandEl, this\.contentEl, \(\) => this\.goalRect\(\)\)/);
  // A capsule moving from A to B is covered on its whole way, so nothing is cut mid-move.
  const island = { x: 0, y: 0, w: 700, h: 300 };
  const [p] = measureParts(island, [{ x: 400, y: 40, w: 100, h: 90, r: 18, to: { x: 300, y: 40, w: 100, h: 90 } }]);
  assert.deepEqual(p, [300, 40, 200, 90, 18]);
});

test("open: a box's resting place is its box less its own transform", () => {
  assert.equal(restingBox({ x: 10, y: 10, w: 100, h: 50 }, "none"), null);
  assert.deepEqual(restingBox({ x: 40, y: 14, w: 100, h: 50 }, "matrix(1, 0, 0, 1, 30, 4)"), { x: 10, y: 10, w: 100, h: 50 });
  // Scaled 0.5 about its centre: twice as big, same centre.
  assert.deepEqual(restingBox({ x: 25, y: 25, w: 50, h: 50 }, "matrix(0.5, 0, 0, 0.5, 0, 0)"), { x: 0, y: 0, w: 100, h: 100 });
  assert.equal(restingBox({ x: 0, y: 0, w: 1, h: 1 }, "matrix(1, 0, 0, 1, 0.2, 0.1)"), null);
});

test("open: capsules come in 20 ms apart with opacity and transform only, never at rest or with reduced motion", () => {
  assert.equal(ENTER_STEP_MS, 20);
  assert.match(CAPS, /animation: cap-in var\(--d-fast\) var\(--ease-out\) calc\(var\(--cap-i, 0\) \* 20ms\) both;/);
  const keys = CAPS.slice(CAPS.indexOf("@keyframes cap-in"), CAPS.indexOf("}", CAPS.indexOf("}", CAPS.indexOf("@keyframes cap-in")) + 1));
  const props = [...keys.matchAll(/^\s+([a-z-]+):/gm)].map((m) => m[1]);
  assert.deepEqual([...new Set(props)].sort(), ["opacity", "transform"]);
  const reduced = CAPS.slice(CAPS.lastIndexOf("@media (prefers-reduced-motion: reduce)"));
  assert.match(reduced, /#island\.caps \.view\.cap-enter \*/);
  // The grown tile opens by transform, not by a clip-path repainted every frame.
  const home = read("../src/views/home.ts");
  assert.ok(!/clipPath: inset/.test(home));
  assert.match(home, /scale\(\$\{was\.width \/ now\.width\}, \$\{was\.height \/ now\.height\}\)/);
  // The drop frame's dashes march only while a file is over it.
  assert.match(rule(CAPS, "#views .drop-card .drop-frame rect"), /animation: none;/);
});

// ── 2–4. Every view a capsule view; the grown cards and tiles in the region ──

test("capsules: a tile's card, the drop panel and the other cards are capsules too (no panel behind them)", () => {
  for (const v of ["home", "prompt", "settings", "overview", "upload", "choose", "approval", "note"]) assert.ok(CAPSULE_VIEWS.has(v), v);
  // His greeting and hatching are drawn on a canvas, the wardrobe keeps its panel.
  for (const v of ["greeting", "hatch", "wardrobe"]) assert.ok(!CAPSULE_VIEWS.has(v), v);
  // The photos: the grown card was cut out of the region, so the tiles "vanished".
  for (const s of [".view.on .grow-panel", ".view.on .drop-card", ".view.on .detail-card", ".view.on:not(.qs-view):not(.chat-view) > .card", ".cap-tip.on"]) {
    assert.ok(CAPSULE_SELECTOR.includes(s), s);
  }
});

test("grown cards: glass capsules washed with the app's colour, never a solid fill", () => {
  const panel = rule(CAPS, "#views .home-view .grow-panel");
  assert.match(panel, /background: linear-gradient\(rgba\(var\(--app\), var\(--app-a\)\), rgba\(var\(--app\), var\(--app-a\)\)\), var\(--cap-bg\);/);
  for (const [sel, a] of [["#views .home-view .grow-discord", 0.12], ["#views .home-view .grow-strip", 0.1]]) {
    const r = rule(CAPS, sel);
    const alpha = Number(/--app-a: ([\d.]+)/.exec(r)?.[1]);
    assert.equal(alpha, a, sel);
    assert.ok(alpha <= 0.15, `${sel} is a wash, not a fill`);
  }
});

// ── 5–6. Pages and hidden views can't paint; the dots in their own capsule ───

test("pages: a view not shown is hidden once it has faded, and the tiles' track paints only inside itself", () => {
  const off = rule(STYLE, ".view");
  assert.match(off, /visibility: hidden;/);
  assert.match(off, /visibility 0s linear var\(--motion-unfold\)/);
  const on = rule(STYLE, ".view.on");
  assert.match(on, /visibility: visible;/);
  assert.match(on, /visibility 0s;/);
  assert.match(rule(CAPS, "#views .home-view .home-grid"), /contain: paint;/);
  // A hidden capsule is never in the region.
  assert.match(LAYER, /if \(cs\.visibility === "hidden"\) continue;/);
});

test("page dots: their own small capsule under the tiles, with a gap, targets kept at 28 px", () => {
  const dots = CAPS.slice(CAPS.lastIndexOf("#views .home-view .home-dots {"));
  assert.match(dots, /flex: 0 0 20px;/);
  assert.match(dots, /margin-top: var\(--s-1\);/);
  // 28 px buttons in a 20 px capsule: 4 px over the gap, never over a tile (gap 8 + margin 4).
  assert.match(CAPS.slice(CAPS.lastIndexOf("#views .home-view .home-dots button {")), /margin: -4px -4px;/);
  assert.match(CAPS, /#views \.home-view \.home-right \{\n  gap: var\(--s-2\);/);
});

// ── 7. The tooltip ────────────────────────────────────────────────────────────

/** A tiny element for adoptTitle (no DOM in node). */
function fakeEl(attrs) {
  const a = new Map(Object.entries(attrs));
  return {
    getAttribute: (k) => (a.has(k) ? a.get(k) : null),
    setAttribute: (k, v) => a.set(k, String(v)),
    removeAttribute: (k) => a.delete(k),
    hasAttribute: (k) => a.has(k),
    querySelectorAll: () => [],
    attrs: a,
  };
}

test("tooltip: a title becomes Groovy's tooltip and keeps the accessible name", () => {
  const tile = fakeEl({ title: "Spotify — QUEEN" });
  adoptTitle(tile);
  assert.equal(tile.getAttribute("title"), null, "the native tooltip is gone");
  assert.equal(tile.getAttribute("data-tip"), "Spotify — QUEEN");
  assert.equal(tile.getAttribute("aria-label"), "Spotify — QUEEN");
  // A name already there stays.
  const home = fakeEl({ title: "Home", "aria-label": "Home tab" });
  adoptTitle(home);
  assert.equal(home.getAttribute("aria-label"), "Home tab");
  assert.equal(home.getAttribute("data-tip"), "Home");
  // The language changes: the title is written again, and the name it gave follows.
  tile.setAttribute("title", "Spotify — REINA");
  adoptTitle(tile);
  assert.equal(tile.getAttribute("aria-label"), "Spotify — REINA");
  // An empty title is just dropped.
  const empty = fakeEl({ title: "" });
  adoptTitles(empty);
  assert.equal(empty.getAttribute("data-tip"), null);
  assert.equal(empty.getAttribute("title"), null);
});

test("tooltip: one shared capsule, ~400 ms, keyboard focus too, always inside the island", () => {
  assert.equal(TIP_DELAY_MS, 400);
  // Under the element, centred.
  assert.deepEqual(placeTip({ x: 100, y: 40, w: 100, h: 90 }, { w: 80, h: 22 }, { w: 700, h: 300 }), { x: 110, y: 136, above: false });
  // The last row: above it.
  assert.deepEqual(placeTip({ x: 100, y: 200, w: 100, h: 90 }, { w: 80, h: 22 }, { w: 700, h: 300 }), { x: 110, y: 172, above: true });
  // Never past the edges.
  assert.equal(placeTip({ x: 680, y: 10, w: 20, h: 20 }, { w: 120, h: 22 }, { w: 700, h: 300 }).x, 574);
  assert.equal(placeTip({ x: 0, y: 10, w: 20, h: 20 }, { w: 120, h: 22 }, { w: 700, h: 300 }).x, 6);
  const tip = read("../src/views/tip.ts");
  assert.match(tip, /addEventListener\("focusin"/);
  assert.match(tip, /:focus-visible/);
  assert.match(tip, /role: "tooltip"/);
  assert.match(ISLAND, /this\.tips = installTips\(this\.islandEl, \(\) => this\.caps\.refresh\(\)\);/);
  // Styled as a capsule, gone with reduced motion's transitions.
  assert.match(rule(CAPS, ".cap-tip"), /pointer-events: none;/);
});

// ── 8. The model picker beside his face ───────────────────────────────────────

test("chat: the model picker floats over the conversation, right of his column; the conversation stays", () => {
  const picker = rule(CAPS, "#views .chat-view .picker");
  assert.match(picker, /position: absolute;/);
  assert.match(picker, /z-index: 5;/);
  // His column stays clear: the picker keeps the log's left gutter (--face + --s-3).
  assert.match(CAPS.slice(CAPS.indexOf("#views .chat-view .picker {")), /margin-left: calc\(var\(--face\) \+ var\(--s-3\)\);/);
  assert.match(rule(CAPS, "#views .chat-view .chat-body.picking .chat-log"), /display: flex;/);
});

// ── 9. The drop panel ─────────────────────────────────────────────────────────

test("drop panel: a light capsule with a dashed accent outline", () => {
  const card = rule(CAPS, "#island #views .view > .card.drop-card");
  assert.match(card, /calc\(var\(--cap-a, 0\.62\) \* 0\.55\)/);
  assert.match(rule(CAPS, "#views .drop-card .drop-frame rect"), /stroke: rgba\(var\(--accent-rgb\), 0\.6\);/);
});

test("fold: the capsules fade where they are and the folded island is there after them, no panel shrinking", () => {
  assert.equal((await_import_fade()), 200);
  // While they fade, the window keeps its shape and size.
  assert.match(ISLAND, /if \(this\.caps\?\.holding\) return;/);
  assert.match(ISLAND, /if \(!settling && !this\.caps\.holding\) this\.fitWindow/);
  // The geometry jumps (nothing on screen moves: the panel is transparent), then the capsules release.
  assert.match(ISLAND, /if \(this\.caps\?\.active && State\.mode !== "expanded"\) \{\n\s+this\.width\.jump\(w\);/);
  assert.match(LAYER, /if \(folding && this\.backdrop === "none"\) \{/);
  assert.match(ISLAND, /this\.caps\.onReleased = \(\) => \{/);
});

function await_import_fade() {
  return Number(/export const FADE_OUT_MS = (\d+);/.exec(LAYER)?.[1]);
}
