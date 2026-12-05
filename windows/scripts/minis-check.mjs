// The little Groovys in the closed island's corner (the owner, Dec 2026):
// the folded island with Looks on, off and on again (applied the way
// settings-changed applies it: State.settings merged, island.applySettings()),
// and Settings → Island's switches with the corner's preview. Fails if the
// three look minis aren't drawn with Looks on, if any is left with it off, or
// if the minis keep frames running at rest.
//   node scripts/minis-check.mjs <base url> <out dir>
// Uses playwright-core with the installed Edge (CI) or $CHROME (elsewhere).

import { mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";

const [base = "http://127.0.0.1:1420", out = "minis-screens"] = process.argv.slice(2);
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright-core");

mkdirSync(out, { recursive: true });
const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: "msedge" });
const errors = [];
const page = await browser.newPage({ viewport: { width: 600, height: 90 }, deviceScaleFactor: 2 });
page.on("pageerror", (e) => errors.push(e.message));
await page.goto(`${base}/index.html`, { waitUntil: "load" });
await page.waitForFunction(() => window.groovy?.island, null, { timeout: 20000 });
await page.evaluate(() => {
  const { island, State } = window.groovy;
  State.settings.hatchDone = true;
  island.fsm.forcePetit();
});
await page.waitForTimeout(1200);

/** The corner: how many minis, and how many of their pixels are drawn. */
const corner = () => page.evaluate(() => {
  const g = document.getElementById("mini-grid");
  const lit = [...g.querySelectorAll("canvas")].map((c) => {
    const d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data;
    let n = 0;
    for (let i = 3; i < d.length; i += 4) if (d[i] > 0) n++;
    return n;
  });
  return { shown: g.style.opacity === "1", lit };
});
/** Frames run in one second with nothing changing. */
const framesAtRest = () => page.evaluate(() => new Promise((done) => {
  let n = 0;
  const raf = window.requestAnimationFrame;
  window.requestAnimationFrame = (fn) => { n++; return raf(fn); };
  setTimeout(() => { window.requestAnimationFrame = raf; done(n); }, 1000);
}));
const setLooks = (looks) => page.evaluate((looks) => {
  const { island, State } = window.groovy;
  // Still minis here ("Let them look around" off): scripts/minis-alive-check.mjs checks them alive.
  State.settings = { ...State.settings, islandMinis: { tasks: true, looks, alive: false } };
  island.applySettings();
}, looks);
const box = await page.evaluate(() => {
  const r = document.getElementById("island").getBoundingClientRect();
  return { x: Math.max(0, r.left - 10), y: 0, width: r.width + 20, height: r.height + 10 };
});

for (const [i, looks] of [[1, true], [2, false], [3, true]]) {
  await setLooks(looks);
  await page.waitForTimeout(1300);
  const c = await corner();
  await page.screenshot({ path: join(out, `${i}-folded-looks-${looks ? "on" : "off"}.png`), clip: box });
  const drawn = c.lit.filter((n) => n > 40).length;
  console.log(`looks ${looks ? "on" : "off"}: corner ${c.shown ? "shown" : "hidden"}, ${c.lit.length} minis, ${drawn} drawn (${c.lit.join(", ")} px)`);
  if (looks && (!c.shown || drawn !== 3)) errors.push(`looks on: ${drawn} of 3 minis drawn`);
  if (!looks && c.lit.length) errors.push(`looks off: ${c.lit.length} minis left`);
}
const rest = await framesAtRest();
console.log(`frames in 1 s at rest with three minis: ${rest}`);
if (rest > 0) errors.push(`${rest} frames at rest`);

// Settings → Island: the switches and the corner's preview.
const settings = await browser.newPage({ viewport: { width: 1100, height: 900 }, deviceScaleFactor: 1 });
settings.on("pageerror", (e) => errors.push(`settings: ${e.message}`));
await settings.goto(`${base}/settings.html?page=island`, { waitUntil: "load" });
await settings.evaluate(() => document.body.classList.add("shown"));
await settings.waitForSelector(".hub-i-minis", { timeout: 20000 });
for (const [i, looks] of [[4, false], [5, true]]) {
  if (looks) await settings.click(".hub-i-minis label:nth-child(2) .switch");
  await settings.waitForTimeout(1200);
  const row = await settings.$(".hub-i-minis");
  await row.scrollIntoViewIfNeeded();
  const r = await row.evaluate((el) => { const b = el.closest(".hub-home-row").getBoundingClientRect(); return { x: b.left, y: b.top, width: b.width, height: b.height }; });
  await settings.screenshot({ path: join(out, `${i}-settings-looks-${looks ? "on" : "off"}.png`), clip: r });
  const n = await settings.$$eval(".hub-i-minis-slot .mini", (els) => els.length);
  console.log(`settings, looks ${looks ? "on" : "off"}: preview shows ${n} minis`);
  if (n !== (looks ? 3 : 0)) errors.push(`settings preview: ${n} minis with looks ${looks ? "on" : "off"}`);
}

await browser.close();
if (errors.length) {
  console.error(errors.join("\n"));
  process.exit(1);
}
console.log("minis: drawn with Looks on, gone with it off, still at rest");
