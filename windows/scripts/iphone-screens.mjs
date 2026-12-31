// Screenshots of the iPhone web app at iPhone size (390×844 points, 3× pixels) for docs/ui/iphone/.
// Against the screenshot server (cargo test iphone_screens_server -- --ignored: the real app from
// dist/, a mock brain and a pretend desktop):
//   node scripts/iphone-screens.mjs <file with the pairing link> <out dir>
// Uses playwright-core with $CHROME.

import { mkdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";

const [linkFile, out = "../docs/ui/iphone"] = process.argv.slice(2);
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright-core");
mkdirSync(out, { recursive: true });
const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: "msedge" });
const device = {
  viewport: { width: 390, height: 844 },
  deviceScaleFactor: 3,
  isMobile: true,
  hasTouch: true,
  colorScheme: "dark",
  userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_2 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.2 Mobile/15E148 Safari/604.1",
};
const shot = (page, name) => page.screenshot({ path: join(out, `${name}.png`) });
const link = readFileSync(linkFile, "utf8").trim();
const base = new URL(link).origin;

// 1. Not paired yet: how to pair.
{
  const ctx = await browser.newContext(device);
  const page = await ctx.newPage();
  await page.goto(`${base}/`);
  await page.waitForSelector(".pair");
  await shot(page, "1-pair");
  await ctx.close();
}

const ctx = await browser.newContext(device);
const page = await ctx.newPage();
page.on("pageerror", (e) => console.error("page error:", e.message));
await page.goto(link);
await page.waitForSelector(".dot.on");

// 2. Chat: an answer, and a laptop action waiting for OK.
const say = async (text) => {
  await page.fill(".chat textarea", text);
  await page.press(".chat textarea", "Enter");
};
await say("What's using my RAM right now?");
await page.waitForFunction(() => document.querySelectorAll(".msg.groovy").length >= 1 && document.querySelector(".msg.groovy").textContent.includes("GB"));
await say("close Notepad");
await page.waitForSelector(".card .primary");
await shot(page, "2-chat");

// 3. "Show me my laptop screen": the Screen tab opens with no AI turn.
await say("show me my laptop screen");
await page.waitForFunction(() => !document.querySelector(".view.screen").hidden);
await page.waitForFunction(() => document.querySelector("canvas.live").width > 0);
await page.waitForTimeout(600);
await shot(page, "3-screen");

// 4. Allow control: the keys and the red frame; then "Tell Groovy" over the live view.
await page.click(".tools .toggle");
await page.waitForSelector('.tools .toggle[aria-pressed="true"]');
await page.fill(".tell input", "close this");
await page.press(".tell input", "Enter");
await page.waitForSelector(".toast > div");
await shot(page, "4-screen-control");

// 5. The laptop's status.
await page.click(".tabs button:nth-child(3)");
await page.waitForSelector(".laptop dl");
await shot(page, "5-laptop");

// 6. The laptop asleep: said clearly, nothing queued.
await page.route("**/api/**", (r) => r.abort());
await page.click(".tabs button:nth-child(1)");
await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
await page.waitForSelector(".banner:not([hidden])");
await say("Are you there?");
await page.waitForTimeout(400);
await shot(page, "6-offline");

await browser.close();
console.log(`screenshots in ${out}`);
