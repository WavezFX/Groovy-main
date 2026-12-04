// Round 8 (FIXES_ROUND8.md items 3-4): the Creative apps tile — untrusted
// state from creative.rs, the compact face, and the tile kind on the island.
import assert from "node:assert/strict";
import { test } from "node:test";
import { EMPTY_CREATIVE, ago, creativeFace, parseCreative } from "../src/core/creative.ts";
import { parseTiles, tile } from "../src/core/tiles.ts";
import { expandsTo } from "../src/core/home.ts";

const apps = [{ id: "filmcraft", name: "FilmCraft", installed: true, allows: "x", projects: true }, { id: "obs", name: "OBS Studio", installed: false }];
const now = 1_000_000;

test("malformed state from Rust becomes the empty state", () => {
  assert.deepEqual(parseCreative(null), EMPTY_CREATIVE);
  const s = parseCreative({ apps: [{ id: "", name: "x" }, 4], exports: [{ name: "a.mp4" }, { path: "/v/b.mp4", name: "b.mp4", at: -5, writing: "yes" }] });
  assert.equal(s.apps.length, 0);
  assert.deepEqual(s.exports.map((e) => [e.name, e.at, e.writing]), [["b.mp4", 0, false]], "no path, no item; bad numbers are 0");
  assert.equal(parseCreative({ exports: Array.from({ length: 20 }, (_, i) => ({ path: `/v/${i}`, name: `${i}` })) }).exports.length, 8);
});

test("the compact face: rendering first, then the last export, then the apps", () => {
  assert.equal(creativeFace(EMPTY_CREATIVE, false).sub, "…");
  assert.match(creativeFace(parseCreative({ apps: [apps[1]] }), true).sub, /No creative apps/);
  const exports = [{ app: "filmcraft", path: "/v/a.mp4", name: "a.mp4", at: now - 120, size: 5 }];
  assert.equal(creativeFace(parseCreative({ apps, exports }), true, now).sub, "a.mp4 · 2 min ago");
  assert.match(creativeFace(parseCreative({ apps, exports: [{ ...exports[0], writing: true }] }), true, now).sub, /Rendering a\.mp4/);
  assert.equal(creativeFace(parseCreative({ apps }), true, now).sub, "FilmCraft");
  assert.equal(ago(now - 3 * 86400, now), "3 days ago");
});

test("the Creative apps tile is one of a kind and grows", () => {
  const t = parseTiles({ tiles: [tile("creative"), tile("creative")] });
  assert.deepEqual(t.tiles.map((x) => x.kind), ["creative"]);
  assert.equal(expandsTo(tile("creative")), "creative");
});
