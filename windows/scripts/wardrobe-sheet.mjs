// Looks and layout (2 Dec 2026): the wardrobe fit contact sheets for the owner
// (docs/ui/wardrobe/). Every item on Groovy as the island draws him (the real
// engine), one sheet per look: stages 0-6 facing front, then stage 3 turned
// left and right and nodding. items-check.mjs is the measured test; this is
// what the eye checks.
//   node scripts/wardrobe-sheet.mjs <base url> <out dir> <tag> [item,item] [cell px] [look,look]
// Uses playwright-core with the installed Edge (CI) or $CHROME (elsewhere).
import { mkdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
const [base, out, tag, only = "", size = "120", looksArg = "night,ember,frost"] = process.argv.slice(2);
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright-core");
mkdirSync(out, { recursive: true });
const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: "msedge" });
const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
const errors = [];
page.on("pageerror", (e) => errors.push(e.message));
await page.goto(`${base}/index.html`, { waitUntil: "load" });
await page.waitForFunction(() => window.groovy?.island, null, { timeout: 20000 });
const sheets = await page.evaluate(async ([only, size, looksArg]) => {
  const { BotEngine } = await import("/src/mochi/engine.ts");
  const { ACCESSORIES } = await import("/src/mochi/wardrobe.ts");
  const items = only ? only.split(",") : ["none", ...ACCESSORIES];
  const S = Number(size), LBL = 110;
  const COLS = [0, 1, 2, 3, 4, 5, 6].map((s) => [s, 0, 0]).concat([[3, -0.5, 0], [3, 0.5, 0], [3, 0, -0.25], [3, 0, 0.25]]);
  const out = {};
  for (const look of looksArg.split(",")) {
    const c = document.createElement("canvas");
    c.width = LBL + S * COLS.length; c.height = 24 + S * items.length;
    const x = c.getContext("2d");
    x.fillStyle = "#23262d"; x.fillRect(0, 0, c.width, c.height);
    x.fillStyle = "#ddd"; x.font = "12px sans-serif";
    COLS.forEach(([s, yaw, pitch], k) => x.fillText(`st ${s}${yaw ? ` yaw ${yaw}` : ""}${pitch ? ` pitch ${pitch}` : ""}`, LBL + k * S + 4, 16));
    items.forEach((it, r) => {
      x.fillStyle = r % 2 ? "#23262d" : "#2a2e36"; x.fillRect(0, 24 + r * S, c.width, S);
      x.fillStyle = "#ddd"; x.fillText(it, 6, 24 + r * S + S / 2);
      COLS.forEach(([stage, yaw, pitch], k) => {
        const e = new BotEngine(); e.setSkin(look, false); e.setStage(stage, false); e.setOutfit(it, false);
        e.yaw = e.tgYaw = yaw; e.pitch = e.tgPitch = pitch;
        x.save(); x.translate(LBL + k * S, 24 + r * S); e.draw(x, S, S); x.restore();
      });
    });
    out[look] = c.toDataURL("image/png");
  }
  return out;
}, [only, size, looksArg]);
for (const [look, url] of Object.entries(sheets)) writeFileSync(join(out, `wardrobe-${look}-${tag}.png`), Buffer.from(url.split(",")[1], "base64"));
await browser.close();
if (errors.length) {
  console.error(errors.join("\n"));
  process.exit(1);
}
console.log(`wardrobe sheets written to ${out}`);
