// Moving the pill (the owner, 6 Dec 2026): drag it anywhere, double-click or
// its menu to send it back, arrow keys to nudge it; the island opens away
// from the nearest edges. The snapping, the per-display memory and the
// direction maths are Rust's (pill_place.rs, tested there); this checks the
// page's side: a click is not a drag, the island sits at the side it grows
// from, the arrow keys, and that the island wires them up.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  DEFAULT_ANCHOR, PILL_DOUBLE_CLICK_MS, PILL_DRAG_THRESHOLD, anchorStyle, anchoredRect, isDrag, nudgeFor, parseAnchor,
} from "../src/core/pillmove.ts";
import { PILL_GAP } from "../src/core/pill.ts";

test("a press that moves 5 px or less is a click; further is a drag", () => {
  assert.equal(PILL_DRAG_THRESHOLD, 5);
  assert.equal(isDrag(0, 0), false);
  assert.equal(isDrag(3, 4), false, "exactly 5 px: still a click");
  assert.equal(isDrag(5, 0), false);
  assert.equal(isDrag(4, 4), true, "5.7 px diagonally");
  assert.equal(isDrag(0, -6), true);
  assert.ok(PILL_DOUBLE_CLICK_MS >= 300 && PILL_DOUBLE_CLICK_MS <= 600);
});

test("the anchor Rust sends is read safely", () => {
  assert.deepEqual(parseAnchor({ h: "right", v: "bottom" }), { h: "right", v: "bottom" });
  assert.deepEqual(parseAnchor({ h: "left", v: "top" }), { h: "left", v: "top" });
  assert.deepEqual(parseAnchor(null), DEFAULT_ANCHOR);
  assert.deepEqual(parseAnchor({ h: "up", v: 3 }), DEFAULT_ANCHOR);
});

test("the island sits at the side of its window it grows from", () => {
  // Folded (62 × 34 in a 62 × 40 window) and open (640 × 400 in 640 × 406).
  assert.deepEqual(anchoredRect(DEFAULT_ANCHOR, 640, 406, 640, 400), { x: 0, y: PILL_GAP });
  assert.deepEqual(anchoredRect({ h: "centre", v: "top" }, 700, 306, 62, 34), { x: 319, y: PILL_GAP });
  // Near the bottom-right corner: pinned bottom-right, so it grows up and left.
  assert.deepEqual(anchoredRect({ h: "right", v: "bottom" }, 700, 306, 62, 34), { x: 638, y: 272 });
  assert.deepEqual(anchoredRect({ h: "left", v: "bottom" }, 700, 306, 62, 34), { x: 0, y: 272 });
  // Mid-morph the window may still be smaller: never off its left or top.
  assert.deepEqual(anchoredRect({ h: "right", v: "bottom" }, 50, 20, 62, 34), { x: 0, y: 0 });
  // CSS pins the same side, so the browser keeps it there as the window grows.
  assert.deepEqual(anchorStyle({ h: "right", v: "bottom" }), { left: "auto", right: "0px", top: "auto", bottom: "0px", transform: "none" });
  assert.deepEqual(anchorStyle(DEFAULT_ANCHOR), { left: "50%", right: "auto", top: `${PILL_GAP}px`, bottom: "auto", transform: "translateX(-50%)" });
  assert.deepEqual(anchorStyle({ h: "left", v: "top" }).left, "0px");
});

test("the arrow keys nudge it 8 px, 32 with Shift; other keys don't", () => {
  assert.deepEqual(nudgeFor("ArrowLeft", false), [-8, 0]);
  assert.deepEqual(nudgeFor("ArrowRight", true), [32, 0]);
  assert.deepEqual(nudgeFor("ArrowUp", false), [0, -8]);
  assert.deepEqual(nudgeFor("ArrowDown", true), [0, 32]);
  assert.equal(nudgeFor("Enter", false), null);
  // Rust moves it by the same CSS px, clamped on screen, without snapping.
  const lib = readFileSync(new URL("../src-tauri/src/lib.rs", import.meta.url), "utf8");
  assert.match(lib, /island::nudge\(&app, dx\.clamp\(-200\.0, 200\.0\), dy\.clamp\(-200\.0, 200\.0\)\)/);
});

test("the island wires it up: drag, click, double-click, keys, menu, hide and the anchor", () => {
  const island = readFileSync(new URL("../src/island/island.ts", import.meta.url), "utf8");
  // A press on the folded pill (Groovy's face too) may become a drag; no drag-out of Groovy from it.
  assert.match(island, /if \(State\.mode !== "expanded"\) \{\s*this\.botPress = null;\s*this\.fsm\.holdHover\(\);\s*this\.startSlide\(e\.screenX, e\.screenY\);/);
  // Past the threshold: start, then one move per frame, end on release.
  assert.match(island, /if \(!isDrag\(screenX - s\.x0, screenY - s\.y0\)\) return true;/);
  assert.match(island, /if \(free\) \{\s*void Bridge\.pillDrag\("start", false, screenX, screenY\);/, "the press point is where the drag is measured from");
  assert.match(island, /requestAnimationFrame\(\(\) => \{\s*s\.frame = 0;\s*if \(this\.slide === s\) void Bridge\.pillDrag\("move"/);
  assert.match(island, /Bridge\.pillDrag\("end", alt, screenX, screenY\)/);
  // A click without movement still opens it.
  assert.match(island, /if \(s\.folded\) this\.foldedClickAt = performance\.now\(\);\s*this\.fsm\.click\(\);/);
  assert.match(island, /e\.detail >= 2 && performance\.now\(\) - this\.foldedClickAt < PILL_DOUBLE_CLICK_MS/);
  assert.match(island, /void Bridge\.pillHome\(\);/);
  assert.match(island, /nudgeFor\(e\.key, e\.shiftKey\)/);
  assert.match(island, /onEvent<unknown>\("island-anchor"/);
  // Hidden away until called: anything that opens the island brings it back.
  assert.match(island, /if \(mode === "expanded" && this\.away\) \{\s*this\.away = false;\s*void Bridge\.islandBack\(\);/);
  // The island itself is not a "control" (its class is pill).
  assert.match(island, /\.pill:not\(#island\)/);
  const lib = readFileSync(new URL("../src-tauri/src/lib.rs", import.meta.url), "utf8");
  for (const id of ["ctx-pill-home", "ctx-hide-hour", "ctx-hide-call"]) assert.ok(lib.includes(`"${id}"`), id);
  for (const s of ["Move to top centre", "Hide for 1 hour", "Hide until I call Groovy"]) assert.ok(lib.includes(`i18n::n_("${s}")`), s);
});

test("nothing new runs at rest: the drag sends at most one move a frame, only while pressed", () => {
  const island = readFileSync(new URL("../src/island/island.ts", import.meta.url), "utf8");
  const move = island.slice(island.indexOf("  private movePill("), island.indexOf("  private slideFraction("));
  assert.ok(move.length > 100);
  assert.ok(!/setTimeout|setInterval/.test(move));
  const place = island.slice(island.indexOf("  private placeIsland("), island.indexOf("  // ── Window collapse"));
  assert.match(place, /if \(key === this\.placedFor\) return;/, "the CSS is written only when the side changes");
});
