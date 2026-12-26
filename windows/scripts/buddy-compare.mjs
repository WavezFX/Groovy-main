// Rust UI stage 6, item 2: desktop Groovy, native beside web. Draws every cell of
// scripts/buddy-compare.json with the web's BotEngine (as wardrobe-sheet.mjs does)
// and lays it beside the same cell of the native sheet the CI tour saved
// (buddy-native.png, drawn by native_island/buddy/sheet.rs with Direct2D):
// buddy-compare.png (native left, web right) and buddy-compare.md (each pair's
// mean difference). Report only: it never fails the step.
//   node scripts/buddy-compare.mjs <base url> <native sheet dir> <out dir>
// Uses playwright-core with the installed Edge (CI) or $CHROME (elsewhere).
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
const [base, nativeDir, out] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const cells = JSON.parse(readFileSync(new URL("./buddy-compare.json", import.meta.url), "utf8"));
const nativePng = join(nativeDir, "buddy-native.png");
if (!existsSync(nativePng)) {
  writeFileSync(join(out, "buddy-compare.md"), "| desktop Groovy, native beside web | the tour saved no native sheet |\n|---|---|\n");
  console.log("no native sheet: nothing to compare");
  process.exit(0);
}
const nativeUrl = `data:image/png;base64,${readFileSync(nativePng).toString("base64")}`;
try {
  const require = createRequire(import.meta.url);
  const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright-core");
  const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: "msedge" });
  const page = await browser.newPage({ viewport: { width: 800, height: 600 } });
  await page.goto(`${base}/index.html`, { waitUntil: "load" });
  await page.waitForFunction(() => window.groovy?.island, null, { timeout: 20000 });
  const res = await page.evaluate(async ([cells, nativeUrl]) => {
    const { BotEngine } = await import("/src/mochi/engine.ts");
    const { DEFAULT_APPEARANCE, combine } = await import("/src/mochi/appearance.ts");
    const S = 160, COLS = 4, LBL = 18;
    const img = new Image();
    img.src = nativeUrl;
    await img.decode();
    const rows = Math.ceil(cells.length / COLS);
    const c = document.createElement("canvas");
    c.width = COLS * S * 2 + (COLS - 1) * 8; c.height = rows * (S + LBL);
    const x = c.getContext("2d");
    x.fillStyle = "#16181d"; x.fillRect(0, 0, c.width, c.height);
    const diffs = [];
    cells.forEach((cell, i) => {
      const col = i % COLS, row = Math.floor(i / COLS);
      const ox = col * (S * 2 + 8), oy = row * (S + LBL);
      // Web: the same still Groovy on the same ground.
      const w = document.createElement("canvas"); w.width = S; w.height = S;
      const wx = w.getContext("2d");
      wx.fillStyle = "#23262d"; wx.fillRect(0, 0, S, S);
      const e = new BotEngine();
      const worn = combine("none", cell.appearance.layers ?? []);
      e.appearance = { ...DEFAULT_APPEARANCE, ...cell.appearance, layers: worn };
      e.setSkin(cell.look, false); e.setStage(cell.stage, false);
      e.setOutfit(worn[0] ?? "none", false); e.layers = worn.slice(1);
      e.yaw = e.tgYaw = cell.yaw ?? 0; e.pitch = e.tgPitch = cell.pitch ?? 0;
      e.draw(wx, S, S);
      const n = document.createElement("canvas"); n.width = S; n.height = S;
      const nx = n.getContext("2d");
      nx.drawImage(img, (i % COLS) * S, Math.floor(i / COLS) * S, S, S, 0, 0, S, S);
      const a = nx.getImageData(0, 0, S, S).data, b = wx.getImageData(0, 0, S, S).data;
      let sum = 0;
      for (let k = 0; k < a.length; k += 4) sum += (Math.abs(a[k] - b[k]) + Math.abs(a[k + 1] - b[k + 1]) + Math.abs(a[k + 2] - b[k + 2])) / 3;
      diffs.push({ name: cell.name, diff: Math.round((sum / (S * S)) * 10) / 10 });
      x.drawImage(n, ox, oy + LBL); x.drawImage(w, ox + S, oy + LBL);
      x.fillStyle = "#ddd"; x.font = "11px sans-serif";
      x.fillText(`${cell.name} — native | web`.slice(0, 52), ox + 4, oy + 13);
    });
    return { url: c.toDataURL("image/png"), diffs };
  }, [cells, nativeUrl]);
  await browser.close();
  writeFileSync(join(out, "buddy-compare.png"), Buffer.from(res.url.split(",")[1], "base64"));
  const md = ["| desktop Groovy cell (native left, web right) | mean difference per pixel (0-255) |", "|---|---|", ...res.diffs.map((d) => `| ${d.name} | ${d.diff} |`)];
  writeFileSync(join(out, "buddy-compare.md"), md.join("\n") + "\n");
  console.log(md.join("\n"));
} catch (err) {
  console.log(`buddy compare: ${err?.message ?? err}`);
}
process.exit(0);
