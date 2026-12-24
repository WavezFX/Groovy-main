// The floating capsules after the owner's photos (Dec 2026, docs/ui/capsules/
// owner-photos): the island's opening frame by frame, home, the Spotify and
// Discord cards grown, the chat with the model picker open, and the drop
// panel, all with Backdrop None over a busy "desktop" (lines of text like the
// Explorer window in the photos). Fails if:
//   - the first frames of the opening paint the old panel (anything opaque
//     outside the capsules) or a tile/card is outside the region sent to Rust;
//   - a grown card or a tile is missing from the capsules' region;
//   - text from a page that is not shown is visible (off-page tiles);
//   - the page dots overlap a tile;
//   - any element in the island still has a native `title` tooltip;
//   - his face is covered in the chat (model picker open);
//   - the drop panel is opaque;
//   - on a call: the panel comes back, the call pill is not in the top bar or
//     overlaps it, the transcript shows in the field too, or the newest reply
//     is cut under the bar.
//   node scripts/capsule-screens.mjs <base url> <out dir>
// Uses playwright-core with the installed Edge (CI) or $CHROME (elsewhere).

import { mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";

const [base = "http://127.0.0.1:1420", out = "capsule-screens"] = process.argv.slice(2);
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright-core");

const app = (label, target) => ({ id: `app:${target}`, kind: "app", target, label, size: "compact" });
const TILES = {
  preset: "custom",
  mailApps: [],
  tiles: [
    { id: "agents", kind: "agents", target: "", label: "", size: "compact" },
    { id: "system", kind: "system", target: "", label: "", size: "compact" },
    { id: "svc:integration_claude", kind: "service", target: "integration_claude", label: "", size: "compact" },
    { id: "site:https://github.com", kind: "site", target: "https://github.com", label: "GitHub", size: "compact" },
    { id: "music", kind: "music", target: "", label: "", size: "compact" },
    { id: "discord", kind: "discord", target: "", label: "", size: "compact" },
    { id: "mail", kind: "mail", target: "", label: "", size: "compact" },
    app("ArtCraft", "C:\\Users\\me\\Desktop\\ArtCraft Launcher.lnk"),
    app("", "C:\\Program Files\\Obsidian\\Obsidian.exe"),
    { id: "reminders", kind: "reminders", target: "", label: "", size: "compact" },
  ],
};

mkdirSync(out, { recursive: true });
const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME } : { channel: "msedge" });
const errors = [];
const page = await browser.newPage({ viewport: { width: 1040, height: 460 }, colorScheme: "dark" });
page.on("pageerror", (e) => errors.push(`page: ${e.message}`));
await page.goto(`${base}/index.html`, { waitUntil: "load" });
await page.waitForFunction(() => window.groovy?.island, null, { timeout: 20000 });

// The desktop the owner had behind it: an Explorer-like list of text.
await page.evaluate((tiles) => {
  const desk = document.createElement("div");
  desk.id = "fake-desktop";
  desk.setAttribute("style", "position:fixed;inset:0;z-index:-1;background:#2b2d38;color:#e8e8ee;font:15px/30px Segoe UI,Arial,sans-serif;padding:8px 20px;white-space:pre;overflow:hidden;pointer-events:none");
  const rows = ["Name                              Date modified        Type                          Size"];
  for (let i = 0; i < 14; i++) rows.push(`Groovy-AI-0.6.0-Windows-${i}      09/12/2026 23:08     Windows Installer Package     15,724 KB`);
  desk.textContent = rows.join("\n");
  document.documentElement.style.background = "#2b2d38";
  document.body.prepend(desk);
  // Windows' blur look at Balanced, as on the owner's laptop (main.ts paints these from Rust).
  document.body.classList.add("glass");
  document.body.dataset.glass = "balanced";
  document.body.style.setProperty("--glass-rgb", "20, 22, 28");
  document.body.style.setProperty("--glass-a", "0.48");
  document.body.style.setProperty("--cap-a", "0.62");
  // Stands in for Windows' own blur, which glass.rs cuts to the capsules'
  // region: the same desktop, blurred, shown only inside the region (shot()).
  const blurred = desk.cloneNode(true);
  blurred.id = "fake-blur";
  blurred.style.filter = "blur(9px)";
  blurred.style.clipPath = "inset(100%)";
  desk.after(blurred);
  const { State, Spotify } = window.groovy;
  State.settings.hatchDone = true;
  State.settings.islandBackdrop = "none";
  State.settings.islandTiles = tiles;
  State.settings.activeIntegrations = [...new Set([...(State.settings.activeIntegrations ?? []), "integration_spotify", "integration_discord", "integration_claude"])];
  Spotify.state = { ...Spotify.state, running: true, installed: true, playing: true, position: 10, positionAt: Date.now(), track: { id: "spotify:track:t", title: "QUEEN", artist: "Armaan Gill", album: "", duration: 200, artUrl: null } };
  window.groovy.island.applySettings();
}, TILES);

/**
 * What Windows shows: the island cut to the region last sent to Rust (the
 * capsules' union), or whole while there is none. Only for the shot.
 */
const shot = async (path) => {
  await page.evaluate(() => {
    const el = document.getElementById("island");
    const parts = window.groovy.lastParts;
    el.dataset.shotClip = el.style.clipPath;
    const blur = document.getElementById("fake-blur");
    if (parts && parts.length) {
      const d = parts.map(([x, y, w, h]) => `M${x} ${y}h${w}v${h}h${-w}Z`).join(" ");
      el.style.clipPath = `path("${d}")`;
      const r = el.getBoundingClientRect();
      blur.style.clipPath = `path("${parts.map(([x, y, w, h]) => `M${x + r.left} ${y + r.top}h${w}v${h}h${-w}Z`).join(" ")}")`;
    } else {
      // No capsules: the whole island is the window (the panel, the pill).
      const r = el.getBoundingClientRect();
      blur.style.clipPath = `inset(${r.top}px ${innerWidth - r.right}px ${innerHeight - r.bottom}px ${r.left}px round 16px)`;
    }
  });
  await page.screenshot({ path });
  await page.evaluate(() => {
    const el = document.getElementById("island");
    el.style.clipPath = el.dataset.shotClip ?? "";
  });
};

/** Everything opaque that is not a capsule, inside the island, at this moment. */
const audit = () => page.evaluate(() => {
  const g = window.groovy;
  const island = document.getElementById("island");
  const cs = getComputedStyle(island);
  const parts = g.lastParts ?? null;
  return {
    caps: island.classList.contains("caps"),
    panel: cs.backgroundColor,
    parts,
  };
});

// ── 1. The opening, frame by frame ─────────────────────────────────────────
// The island's frames are stepped by hand (requestAnimationFrame held) and
// every animation in the page is seeked to the same clock, so the shots are
// the first three frames as Windows would paint them.
await page.evaluate(() => {
  const g = window.groovy;
  g.island.setPinned(false);
  g.island.collapse();
});
await page.waitForTimeout(1200);
const folded = await page.evaluate(() => [window.groovy.State.mode, document.getElementById("island").className]);
console.log(`before opening: ${folded.join(" · ")}`);
// The island's own frames are stepped by hand (16.7 ms each), and every
// animation in the page is held and moved on by the same 16.7 ms per frame
// from the frame it began, so each shot is that frame as it would be painted.
await page.evaluate(() => {
  const q = [];
  const age = new WeakMap();
  window.__raf = window.requestAnimationFrame;
  window.__q = q;
  window.requestAnimationFrame = (cb) => (q.push(cb), q.length);
  window.__t = performance.now();
  window.__step = () => {
    window.__t += 1000 / 60;
    for (const cb of q.splice(0)) cb(window.__t);
    void document.body.offsetWidth;
    for (const a of document.getAnimations()) {
      const t = (age.get(a) ?? 0) + 1000 / 60;
      age.set(a, t);
      try {
        a.pause();
        a.currentTime = t;
      } catch { /* not seekable */ }
    }
  };
  window.groovy.island.setPinned(true);
  window.groovy.island.alert("home");
});
const frames = [];
for (let f = 1; f <= 3; f++) {
  await page.evaluate(() => window.__step());
  await shot(join(out, `01-open-frame${f}.png`));
  frames.push(await audit());
}
for (const [i, a] of frames.entries()) {
  const alpha = /rgba?\(([^)]+)\)/.exec(a.panel)?.[1].split(",").map(Number)[3];
  const transparent = a.panel === "transparent" || alpha === 0;
  if (!a.caps || !transparent) errors.push(`opening frame ${i + 1}: the panel is painted (${a.panel}, caps ${a.caps})`);
}
await page.evaluate(() => {
  window.requestAnimationFrame = window.__raf;
  for (const a of document.getAnimations()) if (a.playState === "paused") a.play();
  for (const cb of window.__q.splice(0)) window.__raf(cb);
});
await page.waitForTimeout(1500);

// ── 2. Home ────────────────────────────────────────────────────────────────
await shot(join(out, "02-home.png"));
const home = await page.evaluate(() => {
  const bad = [];
  const island = document.getElementById("island").getBoundingClientRect();
  const parts = (window.groovy.lastParts ?? []).map(([x, y, w, h]) => ({ x: x + island.left, y: y + island.top, w, h }));
  const inside = (r) => parts.some((p) => r.left >= p.x - 1 && r.top >= p.y - 1 && r.right <= p.x + p.w + 1 && r.bottom <= p.y + p.h + 1);
  const cells = [...document.querySelectorAll(".view.on .home-cell")];
  for (const c of cells) if (!inside(c.getBoundingClientRect())) bad.push(`tile "${c.textContent}" is outside the region`);
  const dots = document.querySelector(".view.on .home-dots");
  if (dots && !dots.hidden) {
    const d = dots.getBoundingClientRect();
    for (const c of cells) {
      const r = c.getBoundingClientRect();
      if (d.top < r.bottom - 0.5 && d.bottom > r.top && d.left < r.right && d.right > r.left) bad.push("the page dots overlap a tile");
    }
  }
  // Nothing of a page not shown can paint: every tile drawn is on the shown page.
  for (const el of document.querySelectorAll(".view:not(.on)")) {
    if (getComputedStyle(el).visibility !== "hidden") bad.push(`a hidden view (${el.className}) is still visible`);
  }
  const titled = [...document.querySelectorAll("#island [title]")].map((e) => e.getAttribute("title"));
  if (titled.length) bad.push(`native tooltips left: ${titled.slice(0, 5).join(" | ")}`);
  return { bad, n: cells.length, tiles: cells.map((c) => c.querySelector("b")?.textContent) };
});
console.log(`home: ${home.n} tiles: ${home.tiles.join(" · ")}`);
errors.push(...home.bad.map((b) => `home: ${b}`));

// The capsule tooltip: hover a tile, wait, one shared tooltip appears.
const tile = await page.$(".view.on .home-cell.music");
if (tile) {
  await tile.hover();
  await page.waitForTimeout(650);
  await shot(join(out, "02b-home-tooltip.png"));
  const tip = await page.evaluate(() => {
    const t = document.querySelector(".cap-tip");
    return t && !t.hidden && getComputedStyle(t).opacity !== "0" ? t.textContent : null;
  });
  if (!tip) errors.push("home: no capsule tooltip over the Spotify tile");
  await page.mouse.move(5, 440);
  await page.waitForTimeout(300);
}

// ── 3. The Spotify card and 4. the Discord card ─────────────────────────────
for (const [name, kind] of [["03-spotify", "music"], ["04-discord", "discord"]]) {
  await page.evaluate((k) => {
    window.groovy.State.homeExpanded = k;
    window.groovy.State.notify();
  }, kind);
  await page.waitForTimeout(1400);
  await shot(join(out, `${name}.png`));
  const r = await page.evaluate(() => {
    const bad = [];
    const islandEl = document.getElementById("island");
    const island = islandEl.getBoundingClientRect();
    const cs = getComputedStyle(islandEl);
    if (!islandEl.classList.contains("caps")) bad.push("not in capsule mode");
    if (cs.backgroundColor !== "rgba(0, 0, 0, 0)" && cs.backgroundColor !== "transparent") bad.push(`the panel is painted: ${cs.backgroundColor}`);
    const parts = (window.groovy.lastParts ?? []).map(([x, y, w, h]) => ({ x: x + island.left, y: y + island.top, w, h }));
    const inside = (b) => parts.some((p) => b.left >= p.x - 1 && b.top >= p.y - 1 && b.right <= p.x + p.w + 1 && b.bottom <= p.y + p.h + 1);
    for (const el of document.querySelectorAll(".view.on .grow-panel, .view.on .home-cell")) {
      const b = el.getBoundingClientRect();
      if (b.width && !inside(b)) bad.push(`"${el.className}" [${[b.left - island.left, b.top - island.top, b.width, b.height].map(Math.round)}] is outside the region ${JSON.stringify(window.groovy.lastParts)}`);
    }
    const panel = document.querySelector(".view.on .grow-panel:not(.grow-strip)");
    if (panel) {
      const bg = getComputedStyle(panel).backgroundColor;
      const a = Number(/rgba\([^)]*,\s*([\d.]+)\)/.exec(bg)?.[1] ?? 1);
      if (a > 0.9) bg && bad.push(`the grown card is solid (${bg})`);
    } else bad.push("no grown card");
    return bad;
  });
  errors.push(...r.map((b) => `${name}: ${b}`));
  await page.evaluate(() => {
    window.groovy.State.homeExpanded = null;
    window.groovy.State.notify();
  });
  await page.waitForTimeout(900);
  // Folded again: all eight tiles back, every one inside the region.
  const back = await page.evaluate(() => {
    const island = document.getElementById("island").getBoundingClientRect();
    const parts = (window.groovy.lastParts ?? []).map(([x, y, w, h]) => ({ x: x + island.left, y: y + island.top, w, h }));
    const cells = [...document.querySelectorAll(".view.on .home-cell")];
    const out = cells.filter((c) => {
      const b = c.getBoundingClientRect();
      return !parts.some((p) => b.left >= p.x - 1 && b.top >= p.y - 1 && b.right <= p.x + p.w + 1 && b.bottom <= p.y + p.h + 1);
    });
    return { n: cells.length, out: out.length };
  });
  if (back.n < 8 || back.out) errors.push(`${name} folded: ${back.n} tiles, ${back.out} outside the region`);
}

// ── 5. The chat with the model picker open ─────────────────────────────────
await page.evaluate(() => {
  const { State, island } = window.groovy;
  State.chatHistory = [{ id: 1, role: "user", content: "What's on my calendar?" }, { id: 2, role: "assistant", content: "Nothing urgent tonight. Your next meeting is tomorrow at 10." }];
  island.alert("prompt");
});
await page.waitForTimeout(1200);
await page.click(".model-btn").catch(() => errors.push("chat: no model button"));
await page.waitForTimeout(700);
await shot(join(out, "05-chat-picker.png"));
const chat = await page.evaluate(() => {
  const bad = [];
  const face = document.getElementById("bot-canvas")?.getBoundingClientRect();
  const slot = document.querySelector(".view.on .face-slot:not([hidden])")?.getBoundingClientRect();
  const picker = document.querySelector(".view.on .picker, .picker-pop");
  if (!picker) bad.push("the model picker did not open");
  const covers = (a, b) => a && b && a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;
  const p = picker?.getBoundingClientRect();
  if (slot && covers(p, slot)) bad.push("the model picker covers his face");
  const bar = document.querySelector(".view.on .chat-bar")?.getBoundingClientRect();
  if (slot && covers(bar, slot)) bad.push("the input covers his face");
  if (!slot) bad.push("no face beside the reply");
  return bad;
});
errors.push(...chat.map((b) => `chat: ${b}`));
await page.keyboard.press("Escape");

// ── 5b. A call over a long conversation (owner's photo 15) ──────────────────
// The call's pill in the top bar in the model chip's place, what you say only
// in the call bar (the field stays empty), the conversation scrolling under
// the floating top bar with the newest reply whole, capsules (no panel).
await page.evaluate(() => {
  const { State, island } = window.groovy;
  const said = [
    "Can you help me tidy my downloads?",
    "Sure. Say \"open my downloads\" and I'll open the folder, then tell me what you'd like to keep and I'll help you sort it out.",
    "Okay, and can you change how you look?",
    "I can't do that yet. You can pick another look in the wardrobe, from the gear in my top bar.",
    "What's the weather like later?",
    "I have no internet access right now, so I can't check the weather. Your weather app or a quick search will know.",
    "Okay, are you able to make changes to the app live?",
    "I can't do that yet: I can't change my own app or its code. I can open apps, play music, set reminders and answer questions.",
  ];
  State.chatHistory = said.map((content, i) => ({ id: 100 + i, role: i % 2 ? "assistant" : "user", content }));
  State.voiceCall = true;
  State.callState = "listening";
  State.voiceListening = true;
  State.voiceCaption = "\u201cOkay, yeah, fair enough. Mainly some simple basic changes that I have for you.\u201d";
  island.alert("prompt");
});
await page.waitForTimeout(1600);
await shot(join(out, "09-call.png"));
const call = await page.evaluate(() => {
  const bad = [];
  const islandEl = document.getElementById("island");
  const island = islandEl.getBoundingClientRect();
  const bg = getComputedStyle(islandEl).backgroundColor;
  if (!islandEl.classList.contains("caps")) bad.push("not in capsule mode during the call");
  if (bg !== "rgba(0, 0, 0, 0)" && bg !== "transparent") bad.push(`the panel is painted during the call: ${bg}`);
  const cap = document.querySelector(".top-cap");
  const live = document.getElementById("live");
  if (!live || live.hidden || !cap?.contains(live)) bad.push("the call pill is not in the top bar");
  const lr = live?.getBoundingClientRect();
  const over = (a, b) => a && b && a.width && b.width && a.left < b.right - 0.5 && a.right > b.left + 0.5 && a.top < b.bottom - 0.5 && a.bottom > b.top + 0.5;
  for (const el of cap?.querySelectorAll(".tab, .model-btn, .gear, .sound") ?? []) {
    if (over(lr, el.getBoundingClientRect())) bad.push(`the call pill overlaps ${el.className}`);
  }
  const cr = cap?.getBoundingClientRect();
  if (lr && cr && (lr.left < cr.left - 0.5 || lr.right > cr.right + 0.5)) bad.push("the call pill sticks out of the top bar");
  const input = document.querySelector(".view.on .chat-input");
  if (input?.value) bad.push(`the field holds "${input.value}"`);
  if (input?.placeholder.includes("fair enough")) bad.push("the field shows the transcript too");
  const state = document.querySelector(".view.on .call-state")?.textContent ?? "";
  if (!state.includes("fair enough")) bad.push(`the call bar doesn't show what you said ("${state}")`);
  const log = document.querySelector(".view.on .chat-log");
  const rows = [...(log?.querySelectorAll(".chat-row") ?? [])];
  const last = rows[rows.length - 1]?.getBoundingClientRect();
  const l = log?.getBoundingClientRect();
  if (!last || !l || !cr) bad.push("no conversation");
  else {
    if (last.top < cr.bottom || last.bottom > l.bottom + 0.5) bad.push(`the newest reply is cut [${Math.round(last.top)}–${Math.round(last.bottom)}] (bar ends ${Math.round(cr.bottom)}, log ${Math.round(l.bottom)})`);
    if (l.top > cr.top + 1) bad.push("the conversation does not scroll on under the top bar");
    if (getComputedStyle(log).maskImage === "none") bad.push("no fade at the top of the conversation");
    if (log.scrollHeight <= log.clientHeight) bad.push("the conversation is too short to scroll (test setup)");
  }
  void island;
  return bad;
});
errors.push(...call.map((b) => `call: ${b}`));
// Scrolled up a little: the older messages pass under the bar and fade.
await page.evaluate(() => {
  const log = document.querySelector(".view.on .chat-log");
  if (log) log.scrollTop = Math.max(0, log.scrollHeight - log.clientHeight - 70);
});
await page.waitForTimeout(400);
await shot(join(out, "09b-call-scrolled.png"));
await page.evaluate(() => {
  const { State } = window.groovy;
  State.voiceCall = false;
  State.callState = "idle";
  State.voiceListening = false;
  State.voiceCaption = null;
  State.notify();
});
await page.waitForTimeout(600);

// ── 6. The drop panel ──────────────────────────────────────────────────────
await page.evaluate(() => window.groovy.island.alert("upload"));
await page.waitForTimeout(1200);
await shot(join(out, "06-drop.png"));
const drop = await page.evaluate(() => {
  const bad = [];
  const islandEl = document.getElementById("island");
  const bg = getComputedStyle(islandEl).backgroundColor;
  if (!islandEl.classList.contains("caps")) bad.push("not in capsule mode");
  if (bg !== "rgba(0, 0, 0, 0)" && bg !== "transparent") bad.push(`the panel is painted: ${bg}`);
  const card = document.querySelector(".view.on .drop-card");
  if (!card) bad.push("no drop card");
  else {
    const a = Number(/rgba\([^)]*,\s*([\d.]+)\)/.exec(getComputedStyle(card).backgroundColor)?.[1] ?? 1);
    if (a > 0.6) bad.push(`the drop card is too opaque (${getComputedStyle(card).backgroundColor})`);
  }
  return bad;
});
errors.push(...drop.map((b) => `drop: ${b}`));

// ── 7. A tile's card (Claude Code, the photos' "overview") ──────────────────
await page.evaluate(() => window.groovy.island.alert("overview"));
await page.waitForTimeout(1200);
await shot(join(out, "07-claude-code-card.png"));
const card = await page.evaluate(() => {
  const bad = [];
  const islandEl = document.getElementById("island");
  const island = islandEl.getBoundingClientRect();
  const bg = getComputedStyle(islandEl).backgroundColor;
  if (!islandEl.classList.contains("caps")) bad.push("not in capsule mode");
  if (bg !== "rgba(0, 0, 0, 0)" && bg !== "transparent") bad.push(`the panel is painted: ${bg}`);
  const c = document.querySelector(".view.on .detail-card")?.getBoundingClientRect();
  const parts = (window.groovy.lastParts ?? []).map(([x, y, w, h]) => ({ x: x + island.left, y: y + island.top, w, h }));
  if (!c) bad.push("no card");
  else if (!parts.some((p) => c.left >= p.x - 1 && c.top >= p.y - 1 && c.right <= p.x + p.w + 1 && c.bottom <= p.y + p.h + 1)) bad.push("the card is outside the region");
  return bad;
});
errors.push(...card.map((b) => `card: ${b}`));

// ── 8. Folding: the capsules fade where they are, no panel at the open size ──
await page.evaluate(() => window.groovy.island.alert("home"));
await page.waitForTimeout(1200);
await page.evaluate(() => {
  window.groovy.island.setPinned(false);
  window.groovy.island.collapse();
});
for (const ms of [16, 60, 120]) {
  await page.waitForTimeout(ms === 16 ? 16 : 44);
  const a = await page.evaluate(() => {
    const el = document.getElementById("island");
    const r = el.getBoundingClientRect();
    return { bg: getComputedStyle(el).backgroundColor, caps: el.classList.contains("caps"), w: r.width, h: r.height };
  });
  const painted = a.bg !== "transparent" && !/, 0\)$/.test(a.bg);
  if (painted && a.w > 300) errors.push(`fold +${ms} ms: a ${Math.round(a.w)} × ${Math.round(a.h)} panel is painted (${a.bg})`);
}
await page.waitForTimeout(600);
await shot(join(out, "08-folded.png"));

await browser.close();
if (errors.length) {
  for (const e of errors) console.error(e);
  process.exit(1);
}
console.log("capsules: first frames transparent, every tile and card in the region, tooltips and picker as capsules, the drop panel light");
