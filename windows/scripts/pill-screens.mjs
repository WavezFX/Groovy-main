// The island pill (Settings → Island → Shape → Pill): before (Classic) and
// after (Pill) pictures over a stand-in desktop, each glass strength, the
// pill folded (with the minis), open and with a tile grown, and frames of the
// open and close morphs every 40 ms. Time is the page's own fake clock
// (performance.now, requestAnimationFrame, timers) stepped by hand, and the
// CSS transitions are paused and stepped with it, so every frame is exact.
// The headless page has no window region, so what the region would clip
// (Groovy's canvas while he moves) can show outside the shape here.
//   node scripts/pill-screens.mjs <base url> <out dir>
// Uses playwright-core with the installed Edge (CI) or $CHROME (elsewhere).

import { mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";

const [base = "http://127.0.0.1:1420", out = "pill-screens"] = process.argv.slice(2);
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright-core");

mkdirSync(out, { recursive: true });
const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME, args: ["--no-sandbox"] } : { channel: "msedge" });
const errors = [];
const W = 760;
const H = 340;

/** A stand-in desktop, so the glass has something to show through. */
const DESK = `html, body { background:
  radial-gradient(60% 80% at 20% 30%, #3a7bd5 0%, transparent 60%),
  radial-gradient(50% 70% at 80% 20%, #f5a524 0%, transparent 55%),
  radial-gradient(70% 90% at 60% 90%, #8e44ad 0%, transparent 60%),
  linear-gradient(120deg, #0f2027, #203a43 50%, #2c5364) !important; }
body::before { content: ""; position: fixed; inset: 0; pointer-events: none;
  background: repeating-linear-gradient(0deg, rgba(255,255,255,.08) 0 2px, transparent 2px 14px); }`;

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
    // CSS transitions and animations follow the same clock.
    for (const a of document.getAnimations()) {
      a.pause();
      a.__t = (a.__t ?? 0) + ms;
      a.currentTime = a.__t;
    }
  };
}

const step = (page, ms) => page.evaluate((ms) => window.__step(ms), ms);

async function open(shape, glass) {
  const page = await browser.newPage({ viewport: { width: W, height: H }, deviceScaleFactor: 2, colorScheme: "dark" });
  page.on("pageerror", (e) => errors.push(`${shape}/${glass}: ${e.message}`));
  await page.addInitScript(fakeClock);
  await page.goto(`${base}/index.html`, { waitUntil: "load" });
  await page.waitForFunction(() => { window.__step(50); return !!window.groovy?.island; }, null, { timeout: 20000, polling: 50 });
  await page.addStyleTag({ content: DESK });
  const info = await page.evaluate(([shape, glass]) => {
    const { island, State } = window.groovy;
    State.settings.hatchDone = true;
    State.settings.islandShape = shape;
    State.settings.islandMinis = { tasks: true, looks: true };
    State.settings.openOnHover = false;
    State.settings.keepVisible = true;
    if (glass === "solid") document.body.classList.remove("glass");
    else {
      document.body.classList.add("glass");
      document.body.dataset.glass = glass;
    }
    island.applySettings();
    island.setPinned(false);
    island.collapse?.();
    return { cornerShape: CSS.supports("corner-shape", "squircle"), ua: navigator.userAgent };
  }, [shape, glass]);
  await step(page, 1500);
  return { page, info };
}

const shot = (page, name, h = 120) => page.screenshot({ path: join(out, `${name}.png`), clip: { x: (W - 720) / 2, y: 0, width: 720, height: h } });

async function setMode(page, what) {
  await page.evaluate((what) => {
    const { island, State } = window.groovy;
    if (what === "folded") {
      island.setPinned(false);
      island.collapse();
    } else if (what === "open") {
      island.setPinned(true);
      island.alert("home");
    } else if (what === "grown") {
      State.homeExpanded = "reminders";
      State.notify();
    } else if (what === "close-grown") {
      State.homeExpanded = null;
      State.notify();
    }
  }, what);
}

// 1. Before and after, each glass.
for (const glass of ["balanced", "clear", "frosted", "solid"]) {
  for (const shape of ["classic", "pill"]) {
    const { page, info } = await open(shape, glass);
    if (glass === "balanced" && shape === "pill") console.log(`corner-shape: ${info.cornerShape} (${info.ua.match(/Chrome\/[\d.]+/)?.[0]})`);
    await setMode(page, "folded");
    await step(page, 1200);
    await shot(page, `${shape}-folded-${glass}`, 70);
    if (glass === "balanced") {
      await setMode(page, "open");
      await step(page, 1500);
      await shot(page, `${shape}-open-${glass}`, H);
      await setMode(page, "grown");
      await step(page, 1500);
      await shot(page, `${shape}-grown-${glass}`, H);
      // Where the pill is and how big: the shape's checks.
      const geo = await page.evaluate(() => {
        const el = document.getElementById("island");
        const r = el.getBoundingClientRect();
        const cs = getComputedStyle(el);
        return { top: r.top, w: r.width, h: r.height, radius: cs.borderTopLeftRadius, corner: cs.getPropertyValue("corner-shape"), clip: cs.clipPath };
      });
      console.log(`${shape} grown: ${JSON.stringify(geo)}`);
    }
    await page.close();
  }
}

// 2. The morph, folded → open → folded, one frame every 40 ms.
{
  const { page } = await open("pill", "balanced");
  await setMode(page, "folded");
  await step(page, 1200);
  const frames = [];
  const grab = async (name) => {
    await shot(page, name, 280);
    frames.push(name);
  };
  await setMode(page, "open");
  for (let i = 0; i <= 14; i++) {
    await grab(`morph-open-${String(i).padStart(2, "0")}`);
    await step(page, 40);
  }
  await step(page, 800);
  await setMode(page, "folded");
  for (let i = 0; i <= 14; i++) {
    await grab(`morph-close-${String(i).padStart(2, "0")}`);
    await step(page, 40);
  }
  // Sizes along the way, from the page itself.
  await setMode(page, "open");
  const sizes = [];
  for (let i = 0; i <= 14; i++) {
    sizes.push(await page.evaluate(() => {
      const r = document.getElementById("island").getBoundingClientRect();
      return `${Math.round(r.width)}×${Math.round(r.height)}`;
    }));
    await step(page, 40);
  }
  console.log(`open, every 40 ms: ${sizes.join(" ")}`);
  await page.close();
}

await browser.close();
if (errors.length) {
  for (const e of errors) console.error(e);
  process.exit(1);
}
console.log(`pill screens written to ${out}`);
