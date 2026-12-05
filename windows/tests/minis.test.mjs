// The little Groovys in the closed island's corner (the owner, Dec 2026: "can't
// really be toggled on or off, can't even see them"). Two paths are checked:
//   1. a quiet mini draws its first frame, holds still at rest (no frames), and
//      draws once more after the island wakes (a resumed webview may have
//      dropped its pixels);
//   2. Settings → Island → Looks: the switch shows its state, the save sends
//      islandMinis to Rust, the preview shows the three look minis, and the
//      same payload coming back as settings-changed gives the island three
//      look minis (main.ts → island.applySettings → syncMinis).

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { installFakeDom } from "./fakedom.mjs";
import { sent } from "./tauri.mjs";

// The Settings page imports its stylesheets, which Vite bundles.
registerHooks({
  resolve(spec, ctx, next) {
    if (spec.endsWith(".css")) return { url: "data:text/javascript,export default ''", shortCircuit: true };
    return next(spec, ctx);
  },
});

const { root } = installFakeDom();
document.addEventListener = () => {};
document.visibilityState = "visible";
globalThis.addEventListener ??= () => {};
globalThis.matchMedia ??= () => ({ matches: false, addEventListener() {} });

// Each canvas counts its frames: tickMiniBots clears it once per frame drawn.
let frames = 0;
const anything = new Proxy(function () {}, {
  get: (_, k) => (k === Symbol.toPrimitive ? () => 0 : k === "width" ? 0 : anything),
  apply: () => anything,
  set: () => true,
});
const context = new Proxy({}, {
  get: (_, k) => (k === "clearRect" ? () => frames++ : k === "measureText" ? () => ({ width: 0 }) : typeof k === "symbol" ? undefined : anything),
  set: () => true,
});
const make = document.createElement;
document.createElement = (tag) => {
  const el = make(tag);
  if (tag === "canvas") {
    el.getContext = () => context;
    el.isConnected = true;
  }
  return el;
};

globalThis.Path2D ??= class { constructor() { return anything; } };

// The clock the minis read (performance.now).
let clock = 1000;
Object.defineProperty(globalThis, "performance", { value: { now: () => clock }, configurable: true, writable: true });
// The Settings preview's frames are run by hand.
let queued = [];
globalThis.requestAnimationFrame = (fn) => queued.push(fn);
const runFrames = () => {
  for (let i = 0; i < 200 && queued.length; i++) {
    const q = queued;
    queued = [];
    clock += 16;
    for (const fn of q) fn(clock);
  }
};

const minibots = await import("../src/mochi/minibots.ts");
const { createMiniBot, tickMiniBots, miniBotsMoving, redrawQuietMinis, syncMiniBotStates, pruneMiniBots } = minibots;

test("a quiet mini draws its first frame, then nothing at rest, and once more after a wake", () => {
  const slot = createMiniBot({ id: "look:night", color: "#46EB78", state: "idle" }, 13, undefined, true);
  const canvas = slot.childNodes[0];
  assert.equal(canvas.tagName, "CANVAS");
  frames = 0;
  // Just made: the frame loop must keep going for it, so it gets drawn.
  assert.equal(miniBotsMoving(), true);
  tickMiniBots(0.016);
  assert.equal(frames, 1, "the first frame is drawn on the first tick");

  // Its moment of movement over: one settled frame, then still.
  clock += 1000;
  tickMiniBots(0.016);
  assert.equal(frames, 2);
  assert.equal(miniBotsMoving(), false, "at rest the minis keep no frame loop alive");
  for (let i = 0; i < 10; i++) tickMiniBots(0.016);
  assert.equal(frames, 2, "nothing is drawn at rest");

  // Same state, same colour: still nothing.
  syncMiniBotStates([{ id: "look:night", color: "#46EB78", state: "idle" }]);
  assert.equal(miniBotsMoving(), false);

  // The island woke (island-woke) or the page was shown again: one frame, no movement.
  redrawQuietMinis();
  assert.equal(miniBotsMoving(), true);
  tickMiniBots(0.016);
  assert.equal(frames, 3);
  assert.equal(miniBotsMoving(), false);
  tickMiniBots(0.016);
  assert.equal(frames, 3);

  canvas.isConnected = false;
  pruneMiniBots();
});

test("the island redraws its minis when it wakes or is shown again", () => {
  const island = readFileSync(new URL("../src/island/island.ts", import.meta.url), "utf8");
  const woke = island.slice(island.indexOf('onEvent<number>("island-woke"'), island.indexOf('onEvent<number>("island-woke"') + 200);
  assert.match(woke, /redrawQuietMinis\(\)/);
  assert.match(woke, /ensureRunning\(\)/);
  assert.match(island, /visibilitychange[\s\S]{0,160}redrawQuietMinis\(\)/);
  assert.match(island, /onMiniRedraw\(\(\) => this\.ensureRunning\(\)\)/);
});

test("Settings → Looks: the switch shows its state, the save carries islandMinis, the preview shows three minis", async () => {
  const { Bridge } = await import("../src/core/bridge.ts");
  const { islandPage } = await import("../src/settings/islandpage.ts");
  const { DEFAULT_SETTINGS } = await import("../src/core/state.ts");
  const settings = structuredClone(DEFAULT_SETTINGS);
  const page = await islandPage(settings, () => Bridge.saveSettings(settings), () => {}, () => {});
  root().append(page);
  runFrames();
  const ctl = page.find(".hub-i-minis")[0];
  const [tasks, looks] = ctl.find(".switch");
  const preview = () => ctl.find(".hub-i-minis-slot")[0];
  assert.ok(tasks.classList.contains("on"), "Tasks starts on");
  assert.ok(!looks.classList.contains("on"), "Looks starts off");
  assert.equal(preview().find(".mini").length, 0, "nothing running, no looks: an empty corner");
  assert.ok(preview().find(".hub-b-detail").some((e) => e.textContent === "Task minis appear while something runs."));

  looks.fire("click");
  assert.ok(looks.classList.contains("on"));
  assert.equal(looks.getAttribute("aria-pressed"), "true");
  assert.deepEqual(settings.islandMinis, { tasks: true, looks: true });
  const saved = sent("save_settings").at(-1).settings;
  assert.deepEqual(saved.islandMinis, { tasks: true, looks: true }, "the save sends the choice to Rust");
  assert.equal(preview().find(".mini").length, 3, "the preview shows Night, Ember and Frost");
  frames = 0;
  runFrames();
  assert.ok(frames >= 3, "the preview's minis are drawn");
  assert.equal(miniBotsMoving(), false, "then they hold still");

  // Rust saves it and sends it back to every window as settings-changed
  // (lib.rs save_settings: the whole Settings, camelCase). The island merges
  // it (main.ts) and its corner shows the three look minis.
  const payload = JSON.parse(JSON.stringify(saved));
  const { State } = await import("../src/core/state.ts");
  State.settings = { ...State.settings, ...payload };
  const { miniItems, parseMiniPrefs, NO_ACTIVITY } = await import("../src/core/islandprefs.ts");
  const { parseSkin } = await import("../src/mochi/skins.ts");
  const items = miniItems([], NO_ACTIVITY, parseMiniPrefs(State.settings.islandMinis), parseSkin(State.settings.groovyLook));
  assert.deepEqual(items.map((m) => m.key), ["look:night", "look:ember", "look:frost"]);

  looks.fire("click");
  assert.ok(!looks.classList.contains("on"));
  assert.equal(looks.getAttribute("aria-pressed"), "false");
  assert.deepEqual(sent("save_settings").at(-1).settings.islandMinis, { tasks: true, looks: false });
  assert.equal(preview().find(".mini").length, 0);
  assert.deepEqual(miniItems([], NO_ACTIVITY, parseMiniPrefs({ tasks: true, looks: false }), "night"), []);
});

test("the island applies settings-changed to the corner at once", () => {
  const main = readFileSync(new URL("../src/main.ts", import.meta.url), "utf8");
  const handler = main.slice(main.indexOf('onEvent<Settings>("settings-changed"'), main.indexOf('onEvent<Settings>("settings-changed"') + 600);
  assert.match(handler, /State\.settings = \{ \.\.\.State\.settings, \.\.\.s/);
  assert.match(handler, /island\.applySettings\(\)/);
  const island = readFileSync(new URL("../src/island/island.ts", import.meta.url), "utf8");
  const apply = island.slice(island.indexOf("  applySettings() {"), island.indexOf("  applySettings() {") + 900);
  assert.match(apply, /this\.miniGrid\.dataset\.key = ""/, "the corner is rebuilt");
  assert.match(apply, /State\.notify\(\)/, "and drawn on the next frame");
  assert.match(island, /const showGrid = State\.mode === "compact" && this\.liveShown === null;[\s\S]{0,200}if \(showGrid\) this\.syncMinis\(\)/);
});
