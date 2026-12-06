// Moving the pill (pill move, 6 Dec 2026): frames of the folded pill being
// dragged from the top centre into the bottom-right corner of a stand-in
// screen, snapping there, then clicked open: it grows up and to the left.
// The page is the real island; the window Rust would place is played here by
// #root (a fixed box at the window's place and size), from a copy of
// pill_place.rs's maths (clamp, snap, anchor_for, window_origin; scale 1).
// Time is the page's own clock, stepped by hand (as pill-screens.mjs).
//   node scripts/pill-move-screens.mjs <base url> <out dir>
// Uses playwright-core with $CHROME (or the installed Edge).

import { mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";

const [base = "http://127.0.0.1:1420", out = "pill-move"] = process.argv.slice(2);
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright-core");
mkdirSync(out, { recursive: true });

const W = 960;
const H = 540;
const TASKBAR = 40;
const AREA = { x: 0, y: 0, w: W, h: H - TASKBAR };

const DESK = `html { background:
  radial-gradient(60% 80% at 20% 30%, #3a7bd5 0%, transparent 60%),
  radial-gradient(50% 70% at 80% 20%, #8e44ad 0%, transparent 55%),
  radial-gradient(70% 90% at 60% 90%, #16a085 0%, transparent 60%),
  linear-gradient(120deg, #0f2027, #203a43 50%, #2c5364) !important; }
body { background: transparent !important; }
#stand-in-taskbar { position: fixed; left: 0; right: 0; bottom: 0; height: ${TASKBAR}px; background: rgba(20, 22, 28, 0.86); z-index: 0; }
#stand-in-window { display: none; }
#stand-in-cursor { position: fixed; width: 18px; height: 26px; z-index: 10; pointer-events: none;
  background: no-repeat url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 18 26'%3E%3Cpath d='M1 1v20l5-5 4 9 3-1-4-9h7z' fill='white' stroke='black' stroke-width='1.4' stroke-linejoin='round'/%3E%3C/svg%3E"); }
#stand-in-label { position: fixed; left: 16px; bottom: ${TASKBAR + 12}px; z-index: 10; font: 600 13px system-ui, sans-serif; color: #fff;
  background: rgba(0, 0, 0, 0.55); padding: 6px 10px; border-radius: 8px; }`;

/** The page's clock: frames and timers run only when stepped. */
function fakeClock() {
  let now = 1000;
  let frames = [];
  let timers = [];
  let id = 1;
  performance.now = () => now;
  window.requestAnimationFrame = (fn) => (frames.push([id, fn]), id++);
  window.cancelAnimationFrame = (n) => { frames = frames.filter(([k]) => k !== n); };
  window.setTimeout = (fn, ms = 0, ...args) => (timers.push([id, now + Math.max(0, ms), () => fn(...args)]), id++);
  window.clearTimeout = (n) => { timers = timers.filter(([k]) => k !== n); };
  window.__step = (ms) => {
    const end = now + ms;
    while (now < end) {
      now = Math.min(end, now + 16);
      for (const [, at, fn] of timers.filter(([, at]) => at <= now)) { timers = timers.filter((t) => t[2] !== fn); try { fn(); } catch (e) { console.error(e); } }
      const run = frames;
      frames = [];
      for (const [, fn] of run) fn(now);
    }
    for (const a of document.getAnimations()) {
      a.pause();
      a.__t = (a.__t ?? 0) + ms;
      a.currentTime = a.__t;
    }
  };
}

// ── pill_place.rs, at scale 1 (see its tests for the real thing) ─────────────
const GAP = 6;
const SNAP = 16;
const range = (lo, size, half) => (lo + size - GAP - half < lo + GAP + half ? [lo + size / 2, lo + size / 2] : [lo + GAP + half, lo + size - GAP - half]);
function clamp([x, y], [fw, fh]) {
  const [x0, x1] = range(AREA.x, AREA.w, fw / 2);
  const [y0, y1] = range(AREA.y, AREA.h, fh / 2);
  return [Math.min(x1, Math.max(x0, x)), Math.min(y1, Math.max(y0, y))];
}
function snap(c, folded) {
  let [x, y] = clamp(c, folded);
  const [left, right] = range(AREA.x, AREA.w, folded[0] / 2);
  const [top, bottom] = range(AREA.y, AREA.h, folded[1] / 2);
  const atTop = Math.abs(y - top) <= SNAP;
  if (atTop) y = top;
  else if (Math.abs(y - bottom) <= SNAP) y = bottom;
  if (Math.abs(x - left) <= SNAP) x = left;
  else if (Math.abs(x - right) <= SNAP) x = right;
  else if (atTop && Math.abs(x - (AREA.x + AREA.w / 2)) <= SNAP) x = AREA.x + AREA.w / 2;
  return [x, y];
}
function anchorFor([x, y], [fw, fh], [ow, oh]) {
  const down = AREA.y + AREA.h - GAP - (y - fh / 2);
  const up = y + fh / 2 - (AREA.y + GAP);
  const v = down >= oh ? "top" : up >= oh ? "bottom" : down >= up ? "top" : "bottom";
  const h = x - ow / 2 >= AREA.x + GAP && x + ow / 2 <= AREA.x + AREA.w - GAP ? "centre" : x - fw / 2 - AREA.x <= AREA.x + AREA.w - (x + fw / 2) ? "left" : "right";
  return { h, v };
}
function windowOrigin([x, y], [fw, fh], a, [ww, wh]) {
  let wx = a.h === "centre" ? x - ww / 2 : a.h === "left" ? x - fw / 2 : x + fw / 2 - ww;
  let wy = a.v === "top" ? y - fh / 2 - GAP : y + fh / 2 - wh;
  wx = ww >= AREA.w ? AREA.x : Math.min(AREA.x + AREA.w - ww, Math.max(AREA.x, wx));
  wy = wh >= AREA.h ? AREA.y : Math.min(AREA.y + AREA.h - wh, Math.max(AREA.y, wy));
  return [Math.round(wx), Math.round(wy)];
}

const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME, args: ["--no-sandbox"] } : { channel: "msedge" });
const page = await browser.newPage({ viewport: { width: W, height: H }, deviceScaleFactor: 1, colorScheme: "dark" });
const errors = [];
page.on("pageerror", (e) => errors.push(e.message));
await page.addInitScript(fakeClock);
await page.goto(`${base}/index.html`, { waitUntil: "load" });
await page.waitForFunction(() => { window.__step(50); return !!window.groovy?.island; }, null, { timeout: 20000, polling: 50 });
await page.addStyleTag({ content: DESK });
await page.evaluate(() => {
  const { island, State } = window.groovy;
  State.settings.hatchDone = true;
  State.settings.islandShape = "pill";
  State.settings.islandMinis = { tasks: true, looks: true };
  State.settings.openOnHover = false;
  State.settings.keepVisible = true;
  document.body.classList.add("glass");
  document.body.dataset.glass = "balanced";
  island.applySettings();
  island.setPinned(false);
  island.collapse();
  for (const id of ["stand-in-taskbar", "stand-in-window", "stand-in-cursor", "stand-in-label"]) {
    const el = document.createElement("div");
    el.id = id;
    document.body.append(el);
  }
});
await page.evaluate(() => window.__step(1500));

let centre = null;
let cursor = [0, 0];
let label = "";

/** Rust's side for this frame: the window from the page's fitted size and the pill's centre. */
async function place() {
  const fitted = await page.evaluate(() => ({ ...window.groovy.island.fitted }));
  const folded = await page.evaluate(() => (window.groovy.island.miniShown.length ? [112, 34] : [62, 34]));
  const win = [fitted.w || 62, fitted.h || 40];
  const c = centre ?? [AREA.x + AREA.w / 2, GAP + folded[1] / 2];
  const a = centre ? anchorFor(c, folded, [720, Math.max(320, Math.floor(AREA.h * 0.6))]) : { h: "centre", v: "top" };
  const [x, y] = windowOrigin(c, folded, a, win);
  await page.evaluate(([x, y, w, h, a, cursor, label]) => {
    const root = document.getElementById("root");
    Object.assign(root.style, { inset: "auto", left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${h}px` });
    Object.assign(document.getElementById("stand-in-window").style, { left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${h}px` });
    Object.assign(document.getElementById("stand-in-cursor").style, { left: `${cursor[0]}px`, top: `${cursor[1]}px` });
    const l = document.getElementById("stand-in-label");
    l.textContent = label;
    l.style.display = label ? "" : "none";
    window.groovy.island.setAnchor(a);
  }, [x, y, win[0], win[1], a, cursor, label]);
  return { x, y, w: win[0], h: win[1], a };
}

let n = 0;
const frames = [];
async function frame(ms = 40) {
  await page.evaluate((ms) => window.__step(ms), ms);
  const r = await place();
  await page.evaluate(() => window.__step(1));
  const name = `frame-${String(n++).padStart(2, "0")}.png`;
  await page.screenshot({ path: join(out, name) });
  frames.push(name);
  return r;
}

// 1. At the top centre; the pointer comes to Groovy's face and presses.
label = "Press and drag the pill";
cursor = [W / 2 - 56 + 21, 23];
await frame(200);
await frame(200);
// 2. Dragged to the bottom-right corner (each frame snapped as Rust does).
const folded = [112, 34];
const start = [W / 2, GAP + 17];
const press = [...cursor];
const target = [W - 48, AREA.h - 30];
for (let i = 1; i <= 12; i++) {
  const t = 1 - (1 - i / 12) ** 2;
  cursor = [press[0] + (target[0] - press[0]) * t, press[1] + (target[1] - press[1]) * t];
  centre = snap([start[0] + cursor[0] - press[0], start[1] + cursor[1] - press[1]], folded);
  label = i < 12 ? "Dragging… it snaps to edges and corners (Alt: no snap)" : "Dropped: snapped into the corner";
  await frame(40);
}
const dropped = await frame(300);
await frame(300);
// 3. A click opens it there: up and to the left.
label = "Click: it opens up and to the left, on screen";
cursor = [dropped.x + 21, dropped.y + dropped.h - 17];
await page.evaluate(() => {
  const { island } = window.groovy;
  island.setPinned(true);
  island.alert("home");
});
const sizes = [];
for (let i = 0; i < 12; i++) {
  const r = await frame(40);
  sizes.push(`${r.w}×${r.h}@${r.x},${r.y}`);
}
await frame(400);
const open = await frame(400);
console.log(`dropped: window ${dropped.w}×${dropped.h} at ${dropped.x},${dropped.y} (${JSON.stringify(dropped.a)})`);
console.log(`open: window ${open.w}×${open.h} at ${open.x},${open.y} (${JSON.stringify(open.a)}); on screen: ${open.x >= 0 && open.y >= 0 && open.x + open.w <= W && open.y + open.h <= AREA.h}`);
console.log(`morph: ${sizes.join(" ")}`);
await browser.close();
if (errors.length) {
  for (const e of errors) console.error(e);
  process.exit(1);
}
console.log(`${frames.length} frames in ${out}`);
