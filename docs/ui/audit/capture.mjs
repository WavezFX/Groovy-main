// UI audit: every island view as it looks today, Pill shape, over a stand-in
// dark desktop, at real size (1×) and 2×, in Balanced and Solid glass.
// Build first with the audit harness (pretend backend, no app file changed):
//   cd windows && npx vite build --config ../docs/ui/audit/harness.vite.mjs --outDir /tmp/uiaudit-dist
//   python3 -m http.server 4320 --bind 127.0.0.1 -d /tmp/uiaudit-dist &
//   CHROME=/path/to/chrome PLAYWRIGHT_MODULE=/path/to/playwright-core \
//     node ../docs/ui/audit/capture.mjs http://127.0.0.1:4320 ../docs/ui/audit/groovy [only-prefix]
// Pictures: <nn>-<view>-<glass>.png (2×) and <nn>-<view>-<glass>@1x.png.
// Capsules (Dec 2026): GLASSES=balanced,solid BACKDROPS=none,soft,solid SCALES=1
// pick the glass styles, Settings → Island → Backdrop and the scales; with
// BACKDROPS set, the names end in -<glass>-<backdrop>. `only` may list several
// prefixes separated by commas. GIF=<file> also records the chat opening (frames).

import { mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";

const [base = "http://127.0.0.1:4320", out = "groovy", only = ""] = process.argv.slice(2);
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_MODULE || "playwright-core");
mkdirSync(out, { recursive: true });
const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME, args: ["--no-sandbox"] } : { channel: "msedge" });
const W = 820;
const H = 560;
const errors = [];

/** A stand-in dark desktop: a dim wallpaper with some colour for the glass to pick up. */
const DESK = `html, body { background:
  radial-gradient(50% 70% at 18% 40%, #1d3f73 0%, transparent 60%),
  radial-gradient(40% 60% at 85% 25%, #5a2b1a 0%, transparent 55%),
  radial-gradient(60% 80% at 55% 95%, #3b1f5c 0%, transparent 60%),
  linear-gradient(135deg, #0b0f17, #111827 55%, #0d1117) !important; }
body::before { content: ""; position: fixed; inset: 0; pointer-events: none;
  background: repeating-linear-gradient(90deg, rgba(255,255,255,.035) 0 1px, transparent 1px 48px); }`;

/** The pretend backend: answers for the calls the island makes while drawing. */
function installMock() {
  const now = Math.floor(Date.now() / 1000);
  const msg = (account, id, from, subject, snippet, ago, unread) => ({ account, id, from, subject, snippet, at: now - ago, unread, link: null });
  const data = {
    system_status: { os: "Windows 11", cpuName: "Ryzen AI 7 350", cpus: 16, cpuUsage: 23, memoryTotal: 16e9, memoryAvailable: 7.1e9, groovyMemory: 61e6, groovyParts: [{ kind: "main", mb: 22 }, { kind: "webview", mb: 39 }], groovyPeak: 129e6, groovyCeiling: 400, disks: [{ mount: "C:\\", total: 1e12, available: 412e9 }], battery: { percent: 76, charging: false }, uptimeSecs: 19000, netReceived: 1e9, netSent: 2e8 },
    task_list: [
      { id: 1, text: "Send the slides to Sam", dueAt: now + 3600, done: false, notified: false, createdAt: now - 9000 },
      { id: 2, text: "Water the plants", dueAt: now + 7200 * 3, done: false, notified: false, createdAt: now - 9000 },
      { id: 3, text: "Book the dentist", dueAt: null, done: false, notified: false, createdAt: now - 9000 },
      { id: 4, text: "Renew the train pass", dueAt: now + 86400 * 2, done: false, notified: false, createdAt: now - 9000 },
    ],
    clipboard_history: [{ text: "https://github.com/WavezFX/Groovy-main/pull/42", at: now - 60 }, { text: "cargo build --release -p groovy-hook", at: now - 600 }, { text: "Meeting moved to 3 pm", at: now - 4000 }],
    mail_inboxes: [{
      account: { id: 1, kind: "gmail", email: "me@example.com", host: "", port: 0, username: "" }, unread: 3, error: null, checkedAt: now, canModify: true,
      messages: [
        msg(1, "a", "Sam Carter", "Slides for Thursday", "Could you send over the final deck before lunch?", 600, true),
        msg(1, "b", "GitHub", "[Groovy-main] Build passed", "groovy-ai-phase2: all checks have passed", 3600, true),
        msg(1, "c", "Currys", "Your order has shipped", "Your parcel is on its way and should arrive", 7200, true),
        msg(1, "d", "Maya", "Weekend?", "Are we still on for Saturday?", 86400, false),
      ],
    }],
    discord_watch: { status: "ready", message: "", mute: false, deaf: false, channel: { id: "c1", name: "game-night", guildId: "g1" }, members: [
      { id: "1", name: "you", speaking: false, muted: false, deafened: false, me: true },
      { id: "2", name: "Kai", speaking: true, muted: false, deafened: false, me: false },
      { id: "3", name: "Rin", speaking: false, muted: true, deafened: false, me: false },
    ], notes: [{ id: 1, title: "Kai", body: "pushing the fix now", who: "Kai", place: "Builders", channel: "general" }], setUp: true, authorised: true, user: "you", unread: 1, nearby: [{ id: "c2", name: "lounge", guildId: "g1" }] },
    creative_state: { apps: [{ id: "blender", name: "Blender", installed: true, allows: "", projects: true }, { id: "davinci", name: "DaVinci Resolve", installed: true, allows: "", projects: true }],
      projects: [{ app: "blender", path: "C:\\p\\orb.blend", name: "orb.blend", at: now - 3000, size: 4e7, writing: false }, { app: "davinci", path: "C:\\p\\reel.drp", name: "reel.drp", at: now - 9000, size: 2e6, writing: false }],
      exports: [{ app: "davinci", path: "C:\\p\\reel_v3.mp4", name: "reel_v3.mp4", at: now - 1200, size: 9e8, writing: false }], listPath: "" },
    live_state: { phase: "idle", key: "ctrl+win", noteStartedAt: null, enabled: true, voice: null },
    live_notices: [],
  };
  window.__mockData = data;
  window.__mock = async (cmd) => {
    if (window.__mockOverride && cmd in window.__mockOverride) return window.__mockOverride[cmd];
    return data[cmd];
  };
  window.__emit = (name, payload) => { for (const f of window.__on?.[name] ?? []) f(payload); };
}

const TILES = {
  preset: "custom",
  mailApps: [],
  tiles: [
    { id: "music", kind: "music", target: "", label: "", size: "compact" },
    { id: "reminders", kind: "reminders", target: "", label: "", size: "compact" },
    { id: "mail", kind: "mail", target: "", label: "", size: "compact" },
    { id: "system", kind: "system", target: "", label: "", size: "compact" },
    { id: "discord", kind: "discord", target: "", label: "", size: "compact" },
    { id: "instagram", kind: "instagram", target: "", label: "", size: "compact" },
    { id: "creative", kind: "creative", target: "", label: "", size: "compact" },
    { id: "clipboard", kind: "clipboard", target: "", label: "", size: "compact" },
  ],
};

const GLASSES = (process.env.GLASSES || "balanced,solid").split(",");
const BACKDROPS = process.env.BACKDROPS ? process.env.BACKDROPS.split(",") : [null];
const SCALES = (process.env.SCALES || "2,1").split(",").map(Number);

async function open(glass, scale, backdrop = null, video = null) {
  const page = await browser.newPage({ viewport: { width: W, height: H }, deviceScaleFactor: scale, colorScheme: "dark", ...(video ? { recordVideo: { dir: video, size: { width: W, height: H } } } : {}) });
  page.on("pageerror", (e) => errors.push(`${glass}: ${e.message}`));
  await page.addInitScript(installMock);
  await page.goto(`${base}/index.html`, { waitUntil: "load" });
  await page.waitForFunction(() => !!window.groovy?.island, null, { timeout: 20000 });
  await page.addStyleTag({ content: DESK });
  await page.evaluate(([glass, tiles, arg]) => {
    const { island, State, Spotify } = window.groovy;
    State.settings.hatchDone = true;
    State.settings.islandShape = "pill";
    State.settings.islandMinis = { tasks: true, looks: true, alive: true };
    State.settings.openOnHover = false;
    State.settings.keepVisible = true;
    State.settings.islandTiles = tiles;
    State.settings.clipboardHistory = true;
    State.settings.instagram = { on: true, openIn: "auto", typeForMe: false };
    State.settings.activeIntegrations = [...new Set([...(State.settings.activeIntegrations ?? []), "integration_spotify"])];
    Spotify.state = { ...Spotify.state, running: true, installed: true, playing: true, position: 74, positionAt: Date.now(), track: { id: "spotify:track:t", title: "Midnight City", artist: "M83", album: "Hurry Up, We're Dreaming", duration: 243, artUrl: null } };
    if (arg.backdrop) State.settings.islandBackdrop = arg.backdrop;
    if (glass === "solid") document.body.classList.remove("glass");
    else { document.body.classList.add("glass"); document.body.dataset.glass = glass; }
    island.applySettings();
    island.setPinned(true);
  }, [glass, TILES, { backdrop }]);
  await page.waitForTimeout(800);
  return page;
}

/** The island's box plus a margin, so the shadow and the glass edge show. */
async function shoot(page, file) {
  await page.waitForTimeout(900);
  const r = await page.evaluate(() => {
    const b = document.getElementById("island").getBoundingClientRect();
    let { left, right, bottom } = b;
    // A strip or badge hanging just outside the island counts too.
    for (const x of document.querySelectorAll(".live-badge, .live-strip, #island ~ *:not(canvas):not(script):not(style)")) {
      const q = x.getBoundingClientRect();
      if (!q.width || !q.height || q.height > 300 || getComputedStyle(x).visibility === "hidden" || getComputedStyle(x).display === "none") continue;
      left = Math.min(left, q.left); right = Math.max(right, q.right); bottom = Math.max(bottom, q.bottom);
    }
    return { x: left, w: right - left, bottom };
  });
  const x = Math.max(0, Math.floor(r.x - 24));
  const w = Math.min(W - x, Math.ceil(r.w + 48));
  await page.screenshot({ path: join(out, file), clip: { x, y: 0, width: w, height: Math.min(H, Math.ceil(r.bottom + 24)) } });
}

// ── The views ────────────────────────────────────────────────────────────────
const CODE_REPLY = [
  "Here's a tidy way to debounce the resize handler:",
  "",
  "```ts",
  "function debounce<T extends unknown[]>(fn: (...a: T) => void, ms = 150) {",
  "  let id = 0;",
  "  return (...a: T) => {",
  "    clearTimeout(id);",
  "    id = window.setTimeout(() => fn(...a), ms);",
  "  };",
  "}",
  "```",
  "",
  "Why this helps:",
  "",
  "1. **One layout pass** per burst instead of dozens.",
  "2. The last size always wins, so nothing is stale.",
  "3. `ms = 150` feels instant; go lower for drag handles.",
  "",
  "- Works with `ResizeObserver` too",
  "- Remember to clear it on unmount",
].join("\n");

const chat = (history, extra = {}) => async (page) => {
  await page.evaluate(([history, extra]) => {
    const { island, State } = window.groovy;
    State.chatHistory = history;
    if (extra.thinking) State.stateOverride = "thinking";
    island.alert("prompt");
  }, [history, extra]);
  if (extra.stream) {
    await page.waitForTimeout(600);
    // What chat.ts draws on a "chat-delta" while a local model answers.
    await page.evaluate((text) => {
      const log = document.querySelector(".chat-card .chat-log") ?? document.querySelector(".chat-card [class*=log]");
      const row = document.createElement("div");
      row.className = "chat-row";
      const live = document.createElement("div");
      live.className = "reply streaming";
      // His face goes beside the newest reply, as chat.ts places it.
      const face = document.querySelector(".chat-face");
      const p = document.createElement("p");
      p.textContent = text;
      live.append(p);
      row.append(live);
      log?.querySelector(".typing")?.parentElement?.remove();
      log?.append(row);
      if (face) row.prepend(face);
      live.closest(".view")?.dispatchEvent(new CustomEvent("capsules-changed", { bubbles: true }));
    }, extra.stream);
  }
};

const SHORT = [
  { id: 1, role: "user", content: "What's on my calendar this afternoon?" },
  { id: 2, role: "assistant", content: "You've got **two things** after lunch: a design review at 2 pm and a call with Sam at 4:30. Want me to remind you ten minutes before each?" },
  { id: 3, role: "user", content: "Yes please" },
  { id: 4, role: "assistant", content: "Done — I'll ping you at 1:50 and 4:20." },
];
const LONG = [
  { id: 1, role: "user", content: "My window resize handler is janky. Any ideas?" },
  { id: 2, role: "assistant", content: CODE_REPLY },
  { id: 3, role: "user", content: "Nice. Does it need cleanup in React?" },
  { id: 4, role: "assistant", content: "Yes — return a cleanup from `useEffect` that removes the listener and clears the pending timeout." },
];

/** Island state set in the page, then a view opened. */
const state = (fn, arg) => async (page) => {
  await page.evaluate(fn, arg);
};
const TASKS = [
  { id: "integration_claude", name: "Claude Code", color: "#F5F6F8", state: "working", stepIndex: 2, steps: ["Reading src/island.ts", "Editing style.css", "Running npm test"], source: "claudeCode", isIntegration: true, sessionCwd: "C:\\dev\\groovy", sessionId: "s1" },
  { id: "agent_codex", name: "Codex", color: "#2DD4BF", state: "thinking", stepIndex: 0, steps: ["Planning the refactor"], source: "agent", isIntegration: false },
];
/** Agent views: the tasks in State, then a few lines run in the page. */
const agentView = (body, tasks = TASKS) => state((arg) => {
  const { island, State } = window.groovy;
  State.tasks = arg.tasks;
  State.focusId = arg.tasks[0]?.id ?? null;
  new Function("island", "State", "arg", arg.body)(island, State, arg);
  State.notify();
}, { tasks: tasks.map((t) => ({ ...t })), body });
const grownTile = (name) => state((name) => {
  const { island, State } = window.groovy;
  island.alert("home");
  setTimeout(() => { State.homeExpanded = name; State.notify(); }, 400);
}, name);

function MORE_VIEWS() {
  return [
    ["10-home-tiles", state(() => window.groovy.island.alert("home"))],
    ["11-home-tiles-page2", async (page) => {
      await page.evaluate(() => window.groovy.island.alert("home"));
      await page.waitForTimeout(700);
      const dots = await page.$$(".home-dots button");
      if (dots[1]) await dots[1].click();
    }],
    ["12-tile-music", grownTile("music")],
    ["13-tile-mail", grownTile("mail")],
    ["14-tile-reminders-with-music-strip", grownTile("reminders")],
    ["15-tile-system", grownTile("system")],
    ["16-tile-clipboard", grownTile("clipboard")],
    ["17-tile-discord", grownTile("discord")],
    ["18-tile-creative", grownTile("creative")],
    ["19-instagram-on-tiles", state(() => {
      window.__emit("instagram-message", { id: 1, sender: "maya.draws", username: "maya.draws", preview: "omg the orb animation is so smooth", source: "app", appId: "" });
      window.groovy.island.alert("home");
    })],
    ["20-mail-popup", state(() => {
      const { island, State } = window.groovy;
      State.settings.islandTiles = { ...State.settings.islandTiles, mailApps: ["Outlook"] };
      window.__emit("mail-notification", { id: 9, app: "Outlook", title: "Sam Carter", body: "Slides for Thursday — could you send the final deck?", appId: "Microsoft.Outlook" });
      island.alert("notify");
    })],
    ["21-notice", state(() => {
      // Not on top of the greeting: open the tiles first, then the notice.
      window.groovy.island.alert("home");
      window.__emit("island-notice", { id: 5, icon: "copy", tint: "#38BDF8", text: "Copied the meeting link", action: "Open", actionId: "open", seconds: 30 });
    })],
    ["22-reminder-due", state(() => {
      const now = Math.floor(Date.now() / 1000);
      window.__emit("reminder", { id: 1, text: "Send the slides to Sam", dueAt: now, done: false, notified: false, createdAt: now - 9000 });
    })],
    ["23-break-due", state(() => {
      const { island, State } = window.groovy;
      State.breakDue = "water";
      State.noteMessage = "Time for some water.";
      island.alert("note");
    })],
    ["24-agents-overview", agentView("island.alert('overview')")],
    ["25-approval", agentView("State.pendingApproval = { requestId: 'r1', sessionId: 's1', pillId: 'integration_claude', tool: 'Bash', command: 'npm run build && git push origin groovy-ai-phase2' }; island.alert('approval')")],
    ["26-question", agentView("State.pendingApproval = { requestId: 'r2', sessionId: 's1', pillId: 'integration_claude', tool: 'AskUserQuestion', command: '', questions: [{ question: 'Which glass style should the chat use?', multiSelect: false, options: [{ label: 'Balanced', description: 'Soft blur, keeps the desktop visible' }, { label: 'Solid', description: 'Opaque, best contrast' }, { label: 'Frosted', description: 'Heavier blur' }] }] }; island.alert('question')")],
    ["27-agent-error", agentView("arg.tasks[0].state = 'error'; island.alert('error')")],
    ["28-agent-finished", agentView("arg.tasks[0].state = 'finished'; arg.tasks[0].finalLine = 'All 214 tests pass; pushed to groovy-ai-phase2.'; island.alert('finished')")],
    ["29-empty", state(() => { window.groovy.State.tasks = []; window.groovy.island.alert("empty"); })],
    ["30-quick-settings", state(() => window.groovy.island.alert("settings"))],
    ["31-dictation", state(() => {
      const { island } = window.groovy;
      island.setPinned(false); island.collapse();
      window.__emit("live-state", { phase: "listening", key: "ctrl+win", noteStartedAt: null, enabled: true, voice: null });
      window.__emit("live-bands", [0.2, 0.5, 0.8, 0.6, 0.9, 0.4, 0.7, 0.3, 0.5, 0.6, 0.2, 0.4]);
    })],
    ["32-dictation-strip", async (page) => {
      await page.evaluate(() => {
        const { island } = window.groovy;
        island.setPinned(false); island.collapse();
        window.__emit("live-state", { phase: "listening", key: "ctrl+win", noteStartedAt: null, enabled: true, voice: null });
      });
      await page.waitForTimeout(700);
      await page.click(".live-wave").catch(() => {});
    }],
    ["33-call-strip", state(() => {
      const { island, State } = window.groovy;
      State.voiceCall = true; State.callState = "listening"; State.voiceCaption = "so what should I cook tonight";
      State.chatHistory = [];
      island.alert("prompt");
    })],
    ["34-hey-groovy-answer", state(() => {
      const { island } = window.groovy;
      island.setPinned(false); island.collapse();
      window.__emit("live-state", { phase: "idle", key: "", noteStartedAt: null, enabled: true, voice: { phase: "speaking", heard: "what's the weather", answer: "It's 9 degrees and drizzly in London — take a coat." } });
    })],
    ["35-recording", state(() => {
      const { island } = window.groovy;
      island.setPinned(false); island.collapse();
      window.__emit("live-state", { phase: "idle", key: "", noteStartedAt: Date.now() - 95000, enabled: true, voice: null });
    })],
    ["36-folded-minis", agentView("island.setPinned(false); island.collapse()")],
    ["37-brain-offer", state(() => {
      const { island, State } = window.groovy;
      State.brainSetup = "offer";
      State.noteMessage = "To answer offline I need a local brain (Ollama + a small model, about 2 GB). Set it up now?";
      island.alert("note");
    })],
    ["38-upload", state(() => window.groovy.island.alert("upload"))],
    ["39-confused", state(() => window.groovy.island.alert("confused"))],
    ["40-wardrobe", state(() => window.groovy.island.alert("wardrobe"))],
    ["41-model-picker", async (page) => {
      await page.evaluate(() => { window.groovy.State.chatHistory = []; window.groovy.island.alert("prompt"); });
      await page.waitForTimeout(700);
      await page.click(".chat-card .model-btn, .chat-card [class*=model] button, .chat-card button[class*=model]").catch(() => {});
    }],
    ["42-chat-short-look-ember", async (page) => {
      await page.evaluate(() => { window.groovy.State.settings.groovyLook = "ember"; window.groovy.island.applySettings(); });
      await chat(SHORT)(page);
    }],
    ["43-chat-short-look-frost", async (page) => {
      await page.evaluate(() => { window.groovy.State.settings.groovyLook = "frost"; window.groovy.island.applySettings(); });
      await chat(SHORT)(page);
    }],
  ];
}

const VIEWS = [
  ["01-chat-empty", chat([])],
  ["02-chat-short", chat(SHORT)],
  ["03-chat-long", chat(LONG)],
  ["03b-chat-long-code-block", async (page) => {
    await chat(LONG)(page);
    await page.waitForTimeout(700);
    // Scrolled back up to the code block and the list.
    await page.evaluate(() => { const pre = document.querySelector(".chat-log pre"); pre?.scrollIntoView({ block: "start" }); });
  }],
  ["04-chat-thinking", chat(SHORT.slice(0, 3), { thinking: true })],
  ["05-chat-streaming", chat(SHORT.slice(0, 3), { thinking: true, stream: "Done — I'll ping you at 1:50 and" })],
  ["06-chat-error", async (page) => {
    await page.evaluate(() => {
      const { island, State } = window.groovy;
      // Capsules (Dec 2026): an error stays in the conversation (views/chat.ts); before, it was the note view.
      const inline = !!document.querySelector(".chat-logwrap");
      State.chatHistory = [{ id: 1, role: "user", content: "Summarise my unread mail" }];
      const why = "Anthropic said 401: the API key was refused. Check it in Settings → Brains.";
      if (inline) {
        State.chatHistory.push({ id: 2, role: "assistant", content: why, error: true });
        island.alert("prompt");
      } else {
        State.noteMessage = why;
        island.alert("note");
      }
    });
  }],
  ["07-chat-approval", chat([
    { id: 1, role: "user", content: "Open my Downloads folder and tidy the screenshots" },
    { id: 2, role: "assistant", content: "I can move the 14 screenshots into **Downloads\\Screenshots**. Is that OK?", action: { id: 7, tool: "move_files", label: "Move 14 files" } },
  ])],
  ...MORE_VIEWS(),
];

const prefixes = only ? only.split(",") : [""];
const pick = VIEWS.filter(([n]) => prefixes.some((p) => n.startsWith(p)));
for (const glass of GLASSES) {
  for (const backdrop of BACKDROPS) {
    for (const scale of SCALES) {
      for (const [name, run] of pick) {
        const page = await open(glass, scale, backdrop);
        await run(page);
        await shoot(page, `${name}-${glass}${backdrop ? `-${backdrop}` : ""}${scale === 1 && SCALES.length > 1 ? "@1x" : ""}.png`);
        await page.close();
      }
    }
  }
}
if (process.env.GIF) {
  // The chat opening (folded pill → open chat), recorded as a video; the GIF:
  //   ffmpeg -ss 2.3 -i <video>.webm -vf "crop=700:400:60:0,fps=25,scale=560:-1,split[a][b];[a]palettegen=max_colors=128[p];[b][p]paletteuse" chat-opening.gif
  mkdirSync(process.env.GIF, { recursive: true });
  const page = await open(GLASSES[0], 1, BACKDROPS[0], process.env.GIF);
  await page.evaluate((h) => { const { island, State } = window.groovy; island.setPinned(false); island.collapse(); State.chatHistory = h; }, SHORT);
  await page.waitForTimeout(1200);
  await page.evaluate(() => window.groovy.island.alert("prompt"));
  await page.waitForTimeout(1600);
  await page.close();
}
await browser.close();
if (errors.length) console.error([...new Set(errors)].join("\n"));
console.log(`${pick.length} views × 2 glass × 2 scales written to ${out}`);
