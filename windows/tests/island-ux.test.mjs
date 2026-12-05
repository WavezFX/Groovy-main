// The owner's island requests (Dec 2026): every page reachable from a grown
// tile, the island's depth, and the little Groovys in the closed island's corner.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { pageKey, turnPage } from "../src/core/home.ts";
import {
  COMPACT_MAX_H, MINI_CAP, NORMAL_MAX_H, NO_ACTIVITY, TALL_CEILING,
  capMinis, isRunning, maxIslandHeight, miniItems, parseDepth, parseMiniPrefs, viewHeight,
} from "../src/core/islandprefs.ts";

const read = (p) => readFileSync(fileURLToPath(new URL(p, import.meta.url)), "utf8");

// ── 1. Paging ────────────────────────────────────────────────────────────────

test("a grown tile (Spotify) never traps the pages: turning folds it and lands on the page", () => {
  // The bug: with a tile grown every turn was refused, so page 2 was out of reach.
  assert.deepEqual(turnPage(0, 2, 1, true), { page: 1, fold: true });
  assert.deepEqual(turnPage(1, 3, 2, true), { page: 2, fold: true });
  // Its own page's dot folds it back to that page.
  assert.deepEqual(turnPage(0, 2, 0, true), { page: 0, fold: true });
  // Not grown: an ordinary turn, wrapping both ways.
  assert.deepEqual(turnPage(0, 2, 1, false), { page: 1, fold: false });
  assert.deepEqual(turnPage(1, 2, 2, false), { page: 0, fold: false });
  assert.deepEqual(turnPage(0, 3, -1, false), { page: 2, fold: false });
  assert.deepEqual(turnPage(0, 1, 1, false), { page: 0, fold: false });
  // A page past the end (tiles were removed) is pulled back in range.
  assert.deepEqual(turnPage(5, 2, 1, false), { page: 1, fold: false });
});

test("← → and Page Up / Page Down turn the pages; other keys don't", () => {
  assert.equal(pageKey("ArrowRight"), 1);
  assert.equal(pageKey("PageDown"), 1);
  assert.equal(pageKey("ArrowLeft"), -1);
  assert.equal(pageKey("PageUp"), -1);
  assert.equal(pageKey("Enter"), 0);
  assert.equal(pageKey("ArrowUp"), 0);
});

test("the home view keeps the dots and every way of turning while a tile is grown", () => {
  const src = read("../src/views/home.ts");
  const turn = src.slice(src.indexOf("const turn = (to: number)"), src.indexOf("const ownsGesture"));
  assert.doesNotMatch(turn, /State\.homeExpanded\)\s*return/, "turn() must not refuse while grown");
  assert.match(turn, /turnPage\(/);
  const wheel = src.slice(src.indexOf('right.addEventListener("wheel"'), src.indexOf('right.addEventListener("pointerdown"'));
  assert.doesNotMatch(wheel, /State\.homeExpanded\)\s*return/, "the wheel must not be dropped while grown");
  const grownBranch = src.slice(src.indexOf("grown(exp).sync?.();"), src.indexOf("if (stripOn) {\n      stripOn = false;"));
  assert.doesNotMatch(grownBranch, /dots\.hidden = true/, "the dots stay while grown");
  assert.match(grownBranch, /drawDots\(\)/);
  assert.match(src, /window\.addEventListener\("keydown"[\s\S]{0,200}pageKey\(/, "keys turn the pages");
});

// ── 2. Island depth ──────────────────────────────────────────────────────────

test("island depth: Compact, Normal and Tall, by the screen the island is on", () => {
  assert.equal(parseDepth("tall"), "tall");
  assert.equal(parseDepth("compact"), "compact");
  assert.equal(parseDepth("huge"), "normal");
  assert.equal(parseDepth(undefined), "normal");
  // 1080p at 100 %, and the same screen at 150 % (720 CSS px high).
  assert.equal(maxIslandHeight("normal", 1080), NORMAL_MAX_H);
  assert.equal(maxIslandHeight("compact", 1080), COMPACT_MAX_H);
  assert.equal(maxIslandHeight("tall", 1080), 540);
  assert.equal(maxIslandHeight("tall", 720), 360);
  // A 4K screen at 100 %: capped, never a wall of glass.
  assert.equal(maxIslandHeight("tall", 2160), TALL_CEILING);
  // A tiny screen: never past 60 % of it, never under Compact.
  assert.equal(maxIslandHeight("tall", 400), COMPACT_MAX_H);
  assert.ok(maxIslandHeight("normal", 450) <= Math.max(COMPACT_MAX_H, 270));
  assert.equal(maxIslandHeight("normal", Number.NaN), NORMAL_MAX_H);
  // Each step is at least as tall as the one before, on every screen.
  for (const h of [500, 768, 900, 1080, 1440, 2160]) {
    assert.ok(maxIslandHeight("compact", h) <= maxIslandHeight("normal", h), `${h}`);
    assert.ok(maxIslandHeight("normal", h) <= maxIslandHeight("tall", h), `${h}`);
  }
});

test("Tall lets the chat and a grown tile use the room; fixed cards keep their height", () => {
  // Normal: nothing changes from before (300 was already the tallest).
  assert.equal(viewHeight(236, 300, "normal"), 236);
  assert.equal(viewHeight(300, 300, "normal", { chat: 9 }), 300);
  // Compact: cut to the cap.
  assert.equal(viewHeight(300, 264, "compact", { grownTile: true }), 264);
  assert.equal(viewHeight(212, 264, "compact"), 212);
  // Tall: the chat grows with the conversation, a grown tile takes it all.
  assert.equal(viewHeight(300, 540, "tall", { chat: 2 }), 320);
  assert.equal(viewHeight(300, 540, "tall", { chat: 20 }), 540);
  assert.equal(viewHeight(300, 540, "tall", { grownTile: true }), 540);
  assert.equal(viewHeight(236, 540, "tall"), 236);
});

test("Rust lets the window be as tall as Tall asks, within 60 % of the screen", () => {
  const rs = read("../src-tauri/src/island.rs");
  assert.match(rs, /pub const PANEL_MAX_H: f64 = 720\.0;/);
  assert.match(rs, /lh\.min\(island_max_h\(/);
  const settings = read("../src-tauri/src/settings.rs");
  assert.match(settings, /island_depth: "normal"\.into\(\)/);
  assert.match(settings, /Self \{ tasks: true, looks: false, alive: true \}/);
});

// ── 3. Little Groovys ────────────────────────────────────────────────────────

const task = (id, state = "working", extra = {}) => ({ id, name: id, color: "#FF0000", state, stepIndex: 0, steps: [], source: "agent", isIntegration: false, ...extra });

test("one mini for every running task; idle service pills don't count", () => {
  assert.equal(isRunning(task("a", "idle")), true, "an agent session is running even when idle");
  assert.equal(isRunning(task("spotify", "idle", { isIntegration: true })), false);
  assert.equal(isRunning(task("github", "working", { isIntegration: true })), true);
  const items = miniItems([task("Claude Code"), task("Codex", "approval"), task("Gemini", "finished"), task("Spotify", "idle", { isIntegration: true })], NO_ACTIVITY, { tasks: true, looks: false }, "night");
  // What needs you comes first.
  assert.deepEqual(items.map((m) => m.key), ["task:Codex", "task:Claude Code", "task:Gemini"]);
  assert.deepEqual(items.map((m) => m.detail), ["Needs you", "Working…", "Done"]);
  assert.equal(items[0].taskId, "Codex");
});

test("calls, dictation, uploads, downloads and timers get a mini each", () => {
  const live = { ...NO_ACTIVITY, call: true, dictating: true, downloading: true, reminder: true, breakDue: true };
  const items = miniItems([], live, { tasks: true, looks: false }, "night");
  assert.deepEqual(items.map((m) => m.key), ["live:call", "live:dictating", "live:downloading", "live:reminder"]);
  assert.ok(items.every((m) => m.nameKey && m.kind === "live"));
});

test("one mini per look, in its colour, only when chosen; tasks can be turned off", () => {
  assert.deepEqual(parseMiniPrefs(undefined), { tasks: true, looks: false, alive: true }, "the default: tasks on, looks off, alive");
  assert.deepEqual(parseMiniPrefs({ looks: true }), { tasks: true, looks: true, alive: true });
  assert.deepEqual(parseMiniPrefs({ alive: false }), { tasks: true, looks: false, alive: false });
  const looks = miniItems([task("a")], NO_ACTIVITY, { tasks: false, looks: true }, "ember");
  assert.deepEqual(looks.map((m) => m.key), ["look:night", "look:ember", "look:frost"]);
  assert.deepEqual(looks.map((m) => m.detail), ["", "Wearing", ""]);
  assert.equal(new Set(looks.map((m) => m.color)).size, 3);
  assert.deepEqual(miniItems([task("a")], NO_ACTIVITY, { tasks: false, looks: false }, "night"), []);
});

test("a cap keeps the island clean: the last cell becomes +N", () => {
  const many = Array.from({ length: 10 }, (_, i) => i);
  assert.deepEqual(capMinis(many.slice(0, MINI_CAP)), { shown: many.slice(0, MINI_CAP), more: 0 });
  const { shown, more } = capMinis(many);
  assert.equal(shown.length, MINI_CAP - 1);
  assert.equal(more, 10 - (MINI_CAP - 1));
  assert.equal(shown.length + 1, MINI_CAP, "never more cells than the corner holds");
});

test("the corner's minis are quiet: drawn once, moving only after a change", () => {
  const src = read("../src/mochi/minibots.ts");
  assert.match(src, /quiet/);
  assert.match(src, /export function miniBotsMoving/);
  const island = read("../src/island/island.ts");
  assert.match(island, /13, undefined, true, alive\)/);
  assert.match(island, /miniBotsMoving\(\)/);
});
