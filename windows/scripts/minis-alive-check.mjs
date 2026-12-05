// The corner's minis look around by themselves (docs/ui/island/MINIS_ALIVE.md).
// Folds the island with Looks on and "Let them look around" on, then:
//   1. counts the frames and the page's main-thread time over 30 s (no
//      screenshots meanwhile), and the timers set;
//   2. with it off, counts the frames in 5 s (should be 0);
//   3. records the corner at 10 frames a second for 4 s (frame-NN.png, for a
//      GIF) and three frames a second apart (strip-1..3.png).
//   node scripts/minis-alive-check.mjs <base url> <out dir>
// Uses playwright-core with the installed Edge (CI) or $CHROME (elsewhere).

import { mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";

const [base = "http://127.0.0.1:1420", out = "minis-alive"] = process.argv.slice(2);
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright-core");
mkdirSync(join(out, "frames"), { recursive: true });

const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: "msedge" });
const errors = [];
const page = await browser.newPage({ viewport: { width: 600, height: 90 }, deviceScaleFactor: 4 });
page.on("pageerror", (e) => errors.push(e.message));
await page.goto(`${base}/index.html`, { waitUntil: "load" });
await page.waitForFunction(() => window.groovy?.island, null, { timeout: 20000 });
await page.evaluate(() => {
  const { island, State } = window.groovy;
  State.settings.hatchDone = true;
  island.fsm.forcePetit();
});
await page.waitForTimeout(1200);
const setMinis = (alive) => page.evaluate((alive) => {
  const { island, State } = window.groovy;
  State.settings = { ...State.settings, islandMinis: { tasks: true, looks: true, alive } };
  island.applySettings();
}, alive);

/** Frames and timers the page runs over `ms`, and its main-thread busy time (CDP). */
const cdp = await page.context().newCDPSession(page);
await cdp.send("Performance.enable");
const busy = async () => {
  const { metrics } = await cdp.send("Performance.getMetrics");
  const m = Object.fromEntries(metrics.map((x) => [x.name, x.value]));
  return m.TaskDuration;
};
const count = async (ms) => {
  const t0 = await busy();
  const n = await page.evaluate((ms) => new Promise((done) => {
    const c = { frames: 0, timeouts: 0 };
    const raf = window.requestAnimationFrame;
    const st = window.setTimeout;
    window.requestAnimationFrame = (fn) => { c.frames++; return raf(fn); };
    window.setTimeout = (fn, t, ...a) => { c.timeouts++; return st(fn, t, ...a); };
    st(() => { window.requestAnimationFrame = raf; window.setTimeout = st; done(c); }, ms);
  }), ms);
  return { ...n, busyMs: Math.round(((await busy()) - t0) * 1000) };
};

await setMinis(true);
await page.waitForTimeout(2500);
const alive = await count(30_000);
console.log(`alive, three look minis, 30 s: ${alive.frames} frames, ${alive.timeouts} timeouts, main thread ${alive.busyMs} ms (${(alive.busyMs / 300).toFixed(2)} % of one core)`);
console.log(`  turns drawn at 24 fps; on an 8-thread PC that is ${(alive.busyMs / 300 / 8).toFixed(3)} % of the machine`);
if (alive.frames < 60) errors.push(`only ${alive.frames} frames in 30 s: the minis aren't moving`);

await setMinis(false);
await page.waitForTimeout(2500);
const still = await count(5_000);
console.log(`still ("Let them look around" off), 5 s: ${still.frames} frames, ${still.timeouts} timeouts`);
if (still.frames > 0) errors.push(`${still.frames} frames with the minis still`);

// The recording: the corner, 10 frames a second for 4 s, then 3 frames 1 s apart.
await setMinis(true);
await page.waitForTimeout(1500);
const clip = await page.evaluate(() => {
  const r = document.getElementById("island").getBoundingClientRect();
  const g = document.getElementById("mini-grid").getBoundingClientRect();
  const x = Math.max(r.left, g.left - 70);
  return { x, y: 0, width: Math.min(r.right + 4, g.right + 14) - x, height: Math.max(r.bottom, g.bottom) + 4 };
});
for (let i = 0; i < 40; i++) {
  await page.screenshot({ path: join(out, "frames", `frame-${String(i).padStart(2, "0")}.png`), clip });
  await page.waitForTimeout(100);
}
for (let i = 1; i <= 3; i++) {
  await page.screenshot({ path: join(out, `strip-${i}.png`), clip });
  if (i < 3) await page.waitForTimeout(1000);
}

await browser.close();
if (errors.length) {
  console.error(errors.join("\n"));
  process.exit(1);
}
console.log("minis alive: moving in short bursts, still when off");
