// Groovy for iPhone: the web app the laptop serves (docs/IPHONE_WEB.md). Chat, push-to-talk, the
// laptop's status and its approvals, and the live Screen tab. The AI stays on the laptop.
//
// Light on purpose: plain TS and DOM, no framework, no timers while the app is hidden.

import "./style.css";
import { HttpError, Laptop, parseHash, readLines, toPcm16k, type DeviceCreds, type Line } from "./api";
import { ScreenView } from "./screen";
import { el, clear } from "./dom";

const STORE = "groovy.device";
const LOOKS: Record<string, string> = { night: "#46EB78", ember: "#FF7A2F", frost: "#4AA8FF" };

interface Status {
  online: boolean;
  brain: string;
  local: boolean;
  ramMb: number;
  freeMb?: number;
  models: { id: string; label: string }[];
  look?: string;
  secure: boolean;
  name: string;
  screen: boolean;
  tailscaleUrl?: string;
  approval?: { requestId: string; tool: string; command: string } | null;
}

const saved = (): DeviceCreds | null => {
  try {
    return JSON.parse(localStorage.getItem(STORE) ?? "null") as DeviceCreds | null;
  } catch {
    return null;
  }
};
const keep = (c: DeviceCreds | null) => (c ? localStorage.setItem(STORE, JSON.stringify(c)) : localStorage.removeItem(STORE));

const laptop = new Laptop(location.origin, saved());
const root = document.getElementById("app")!;
let status: Status | null = null;
let offline = false;
let tab: "chat" | "screen" | "laptop" = "chat";
let model = localStorage.getItem("groovy.model") ?? "";
let screen: ScreenView | null = null;
let pollTimer: number | null = null;

function accent(look?: string) {
  document.documentElement.style.setProperty("--accent", LOOKS[look ?? ""] ?? LOOKS.night);
}
accent(localStorage.getItem("groovy.look") ?? "night");

// ── Pairing ──────────────────────────────────────────────────────────────────────────────────────

async function boot() {
  const h = parseHash(location.hash);
  if (h.offer && h.secret) {
    try {
      const c = await laptop.pair(h.offer, h.secret, "iPhone");
      keep(c);
      // Kept in the address for the Home Screen copy of the app (its storage is its own); the
      // part after # is never sent to the laptop.
      history.replaceState(null, "", `/#d=${c.id}.${c.key}`);
    } catch (e) {
      return showPair(String((e as Error).message));
    }
  } else if (h.device && !laptop.creds) {
    laptop.creds = h.device;
    keep(h.device);
  }
  if (!laptop.creds) return showPair();
  if ("serviceWorker" in navigator && window.isSecureContext) void navigator.serviceWorker.register("/sw.js").catch(() => undefined);
  render();
  void refresh();
}

function showPair(error?: string) {
  clear(root);
  const field = el("input", { type: "url", placeholder: "Paste the pairing link", autocomplete: "off" }) as HTMLInputElement;
  const go = el("button", { class: "primary", text: "Pair" });
  go.addEventListener("click", () => {
    const at = field.value.indexOf("#");
    if (at < 0) return;
    location.hash = field.value.slice(at);
    location.reload();
  });
  root.append(
    el("main", { class: "pair" }, [
      el("div", { class: "eyes", "aria-hidden": "true" }, [el("i"), el("i")]),
      el("h1", { text: "Groovy" }),
      el("p", { text: "Your laptop's Groovy, on your iPhone. The AI stays on the laptop." }),
      el("ol", {}, [
        el("li", { text: "On the laptop: Groovy Settings → Phone → iPhone → Show QR code." }),
        el("li", { text: "Scan it with the iPhone Camera. Safari opens Groovy and pairs." }),
        el("li", { text: "In Safari, tap Share → Add to Home Screen." }),
      ]),
      error ? el("p", { class: "error", text: error === "expired" ? "That QR code was used or is too old. Show a new one on the laptop." : `Couldn't pair: ${error}` }) : el("span"),
      el("div", { class: "row" }, [field, go]),
    ]),
  );
}

// ── Status ───────────────────────────────────────────────────────────────────────────────────────

async function refresh() {
  if (document.hidden) return;
  try {
    status = await laptop.json<Status>("GET", "/api/status");
    offline = false;
    if (status.look) {
      localStorage.setItem("groovy.look", status.look);
      accent(status.look);
    }
  } catch (e) {
    if (e instanceof HttpError && e.status === 401 && e.message === "denied") {
      keep(null);
      laptop.creds = null;
      return showPair("this iPhone was removed on the laptop. Pair it again.");
    }
    offline = true;
  }
  drawStatus();
  schedule();
}

function schedule() {
  if (pollTimer !== null) clearTimeout(pollTimer);
  pollTimer = document.hidden ? null : window.setTimeout(() => void refresh(), offline ? 4000 : 8000);
}

document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    if (pollTimer !== null) clearTimeout(pollTimer);
    pollTimer = null;
    screen?.pause();
  } else {
    void refresh();
    if (tab === "screen") screen?.resume();
  }
});

// ── The app ──────────────────────────────────────────────────────────────────────────────────────

const bar = el("header", { class: "bar" });
const banner = el("div", { class: "banner", role: "status" });
const views = { chat: el("section", { class: "view chat" }), screen: el("section", { class: "view screen" }), laptop: el("section", { class: "view laptop" }) };
const tabs = el("nav", { class: "tabs" });
const log = el("div", { class: "log", "aria-live": "polite" });
const field = el("textarea", { rows: "1", placeholder: "Message Groovy", enterkeyhint: "send" }) as HTMLTextAreaElement;
const send = el("button", { class: "send", "aria-label": "Send", text: "↑" }) as HTMLButtonElement;
const mic = el("button", { class: "mic", "aria-label": "Hold to talk" }, [el("span", { class: "mic-dot" })]) as HTMLButtonElement;
const picker = el("select", { class: "model", "aria-label": "Brain" }) as HTMLSelectElement;
const agentBox = el("div", { class: "agent" });

function render() {
  clear(root);
  for (const [id, label] of [["chat", "Chat"], ["screen", "Screen"], ["laptop", "Laptop"]] as const) {
    const b = el("button", { text: label, "aria-selected": String(tab === id) });
    b.addEventListener("click", () => openTab(id));
    tabs.append(b);
  }
  views.chat.append(agentBox, log, el("div", { class: "composer" }, [picker, el("div", { class: "row" }, [mic, field, send])]));
  root.append(bar, banner, views.chat, views.screen, views.laptop, tabs);
  send.addEventListener("click", () => void sendText());
  field.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      void sendText();
    }
  });
  picker.addEventListener("change", () => {
    model = picker.value;
    localStorage.setItem("groovy.model", model);
  });
  setupMic();
  openTab(tab);
  drawStatus();
}

function openTab(id: typeof tab) {
  tab = id;
  for (const [k, v] of Object.entries(views)) v.hidden = k !== id;
  tabs.querySelectorAll("button").forEach((b, i) => b.setAttribute("aria-selected", String(["chat", "screen", "laptop"][i] === id)));
  if (id === "screen") {
    screen ??= new ScreenView(views.screen, laptop, (text) => void askGroovy(text, true), () => holdToTalk);
    screen.resume();
  } else {
    // Capture runs only while the tab is open.
    screen?.pause();
  }
  if (id === "laptop") drawLaptop();
}

function drawStatus() {
  clear(bar);
  const s = status;
  const dot = el("span", { class: `dot ${offline ? "off" : s ? "on" : ""}` });
  const words = offline ? "Laptop asleep or offline" : s ? `${s.brain}${s.local ? " · on the laptop" : ""}` : "Connecting…";
  bar.append(el("div", { class: "eyes small", "aria-hidden": "true" }, [el("i"), el("i")]), el("div", { class: "who" }, [el("b", { text: "Groovy" }), el("small", {}, [dot, document.createTextNode(` ${words}`)])]));
  banner.textContent = offline ? "Your laptop is asleep or offline. Nothing is sent until it's back." : "";
  banner.hidden = !offline;
  send.disabled = offline;
  mic.disabled = offline;
  // The model picker: Groovy's own choice first, then what the owner allowed for phones.
  if (s) {
    const want = model;
    clear(picker);
    picker.append(el("option", { value: "", text: `Groovy's brain (${s.brain})` }));
    for (const m of s.models) picker.append(el("option", { value: m.id, text: m.label }));
    picker.value = s.models.some((m) => m.id === want) ? want : "";
    picker.hidden = s.models.length === 0;
  }
  drawAgent();
  if (tab === "laptop") drawLaptop();
}

function drawAgent() {
  clear(agentBox);
  const a = status?.approval;
  if (!a) return;
  const allow = el("button", { class: "primary", text: "Allow" }) as HTMLButtonElement;
  const deny = el("button", { text: "Deny" }) as HTMLButtonElement;
  const answer = async (ok: boolean) => {
    allow.disabled = deny.disabled = true;
    await laptop.json("POST", "/api/agent", { requestId: a.requestId, allow: ok }).catch(() => undefined);
    void refresh();
  };
  allow.addEventListener("click", () => void answer(true));
  deny.addEventListener("click", () => void answer(false));
  agentBox.append(el("div", { class: "card" }, [el("b", { text: `An agent wants to use ${a.tool}` }), el("code", { text: a.command.slice(0, 400) }), el("div", { class: "row" }, [deny, allow])]));
}

function drawLaptop() {
  const v = views.laptop;
  clear(v);
  const s = status;
  const rows: [string, string][] = s
    ? [
        ["Laptop", offline ? "Asleep or offline" : "Online"],
        ["Brain", `${s.brain}${s.local ? " (on the laptop)" : " (online)"}`],
        ["Groovy's memory", `${s.ramMb} MB`],
        ...(s.freeMb ? ([["Free memory", `${(s.freeMb / 1024).toFixed(1)} GB`]] as [string, string][]) : []),
        ["Connection", s.secure ? "Tailscale (HTTPS): voice and screen work" : "Home Wi-Fi (text only)"],
        ["This iPhone", s.name],
      ]
    : [["Laptop", offline ? "Asleep or offline" : "Connecting…"]];
  v.append(el("dl", {}, rows.flatMap(([k, val]) => [el("dt", { text: k }), el("dd", { text: val })])));
  if (s && !s.secure) {
    v.append(el("p", { class: "hint", text: s.tailscaleUrl ? `For voice and the screen, open ${s.tailscaleUrl} instead.` : "Voice and the screen need the Tailscale address. Set it up on the laptop: Settings → Phone → iPhone." }));
  }
  const looks = el("div", { class: "row looks" });
  for (const k of Object.keys(LOOKS)) {
    const b = el("button", { class: `swatch ${k}`, "aria-label": k });
    b.addEventListener("click", () => {
      localStorage.setItem("groovy.look", k);
      accent(k);
    });
    looks.append(b);
  }
  const forget = el("button", { class: "danger", text: "Unpair this iPhone" });
  forget.addEventListener("click", async () => {
    if (!confirm("Unpair this iPhone? You'll need a new QR code to pair it again.")) return;
    await laptop.json("POST", "/api/forget").catch(() => undefined);
    keep(null);
    laptop.creds = null;
    history.replaceState(null, "", "/");
    showPair();
  });
  const reset = el("button", { text: "New conversation" });
  reset.addEventListener("click", async () => {
    await laptop.json("POST", "/api/reset").catch(() => undefined);
    clear(log);
  });
  v.append(el("h3", { text: "Accent" }), looks, el("div", { class: "row" }, [reset]), forget);
}

// ── Chat ─────────────────────────────────────────────────────────────────────────────────────────

function bubble(who: "me" | "groovy", text: string) {
  const b = el("div", { class: `msg ${who}`, text });
  log.append(b);
  b.scrollIntoView({ block: "end" });
  return b;
}

function actionCard(into: HTMLElement, a: { id: string; label: string }) {
  const card = el("div", { class: "card" }, [el("b", { text: a.label })]);
  const btns: HTMLButtonElement[] = [];
  for (const [d, label] of [["deny", "Don't"], ["always", "Always"], ["once", "Allow once"]] as const) {
    const b = el("button", { class: d === "once" ? "primary" : "", text: label }) as HTMLButtonElement;
    b.addEventListener("click", async () => {
      btns.forEach((x) => (x.disabled = true));
      try {
        const r = await laptop.json<{ text: string }>("POST", "/api/decide", { id: a.id, decision: d }, 30000);
        card.replaceWith(el("div", { class: "msg groovy", text: r.text }));
      } catch (e) {
        card.append(el("small", { class: "error", text: offline ? "Not sent: the laptop is offline." : String((e as Error).message) }));
      }
    });
    btns.push(b);
  }
  card.append(el("div", { class: "row" }, btns));
  into.after(card);
}

/** The phone's own voice for a sentence the laptop can't say (its voice is the system one). */
function sayHere(text: string) {
  if ("speechSynthesis" in window) speechSynthesis.speak(new SpeechSynthesisUtterance(text));
}

let audio: AudioContext | null = null;
let playing: Promise<void> = Promise.resolve();
function play(mime: string, b64: string) {
  const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
  playing = playing.then(async () => {
    if (!audio) return;
    try {
      const buf = await audio.decodeAudioData(bytes.buffer.slice(0));
      const src = audio.createBufferSource();
      src.buffer = buf;
      src.connect(audio.destination);
      await new Promise<void>((res) => {
        src.onended = () => res();
        src.start();
      });
    } catch {
      /* a sentence that can't play is skipped */
    }
  });
  void mime;
}

/** Handles one streamed answer; `overlay` shows it over the Screen tab too. */
function handleLines(target: { el: HTMLElement | null }, overlay: boolean) {
  return (l: Line) => {
    if (l.t === "heard") {
      bubble("me", l.text ?? "");
      return;
    }
    if (l.t === "audio" && l.data) return play(l.mime ?? "", l.data);
    if (l.t === "say" && l.text) return sayHere(l.text);
    target.el ??= bubble("groovy", "");
    if (l.t === "delta" || l.t === "done") target.el.textContent = l.text ?? "";
    if (l.t === "error") {
      target.el.textContent = l.text ?? "Something went wrong.";
      target.el.classList.add("error");
    }
    if (l.t === "done") {
      if (l.action) actionCard(target.el, l.action);
      if (overlay) {
        const a = l.action;
        screen?.toast(
          l.text ?? "",
          a && {
            label: a.label,
            decide: (d) =>
              laptop
                .json<{ text: string }>("POST", "/api/decide", { id: a.id, decision: d }, 30000)
                .then((r) => r.text)
                .catch((e: Error) => e.message),
          },
        );
      }
      if (l.open === "screen") openTab("screen");
    }
    target.el.scrollIntoView({ block: "end" });
  };
}

async function askGroovy(text: string, overlay = false) {
  text = text.trim();
  if (!text) return;
  if (offline) {
    screen?.toast("Not sent: your laptop is asleep or offline.");
    return bubble("groovy", "Not sent: your laptop is asleep or offline.").classList.add("error");
  }
  bubble("me", text);
  const target = { el: null as HTMLElement | null };
  try {
    const r = await laptop.call("POST", "/api/chat", { text, model });
    if (!r.ok) throw new HttpError(r.status, String(r.status));
    await readLines(r, handleLines(target, overlay));
  } catch {
    offline = true;
    drawStatus();
    (target.el ?? bubble("groovy", "")).textContent = "Not sent: the laptop didn't answer. It may be asleep.";
    schedule();
  }
}

async function sendText() {
  const text = field.value;
  field.value = "";
  await askGroovy(text);
}

// ── Push to talk ─────────────────────────────────────────────────────────────────────────────────

function setupMic() {
  let chunks: Float32Array[] = [];
  let stop: (() => void) | null = null;
  let rate = 48000;
  const begin = async () => {
    if (!window.isSecureContext || !navigator.mediaDevices) {
      bubble("groovy", status?.tailscaleUrl ? `Voice needs the Tailscale address: open ${status.tailscaleUrl}` : "Voice needs the Tailscale address (HTTPS). Set it up on the laptop: Settings → Phone → iPhone.");
      return;
    }
    audio ??= new AudioContext();
    await audio.resume();
    try {
      const media = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, channelCount: 1 } });
      const src = audio.createMediaStreamSource(media);
      const proc = audio.createScriptProcessor(4096, 1, 1);
      rate = audio.sampleRate;
      chunks = [];
      proc.onaudioprocess = (e) => chunks.push(new Float32Array(e.inputBuffer.getChannelData(0)));
      src.connect(proc);
      proc.connect(audio.destination);
      mic.classList.add("live");
      stop = () => {
        proc.disconnect();
        src.disconnect();
        media.getTracks().forEach((t) => t.stop());
        mic.classList.remove("live");
      };
    } catch {
      bubble("groovy", "Groovy can't use the microphone. Allow it in Settings → Safari → Microphone.");
    }
  };
  const end = async () => {
    if (!stop) return;
    stop();
    stop = null;
    const pcm = toPcm16k(chunks, rate);
    chunks = [];
    if (pcm.length < 16000) return; // under half a second
    const target = { el: null as HTMLElement | null };
    try {
      const r = await laptop.call("POST", `/api/voice${model ? `?model=${encodeURIComponent(model)}` : ""}`, undefined, pcm);
      if (!r.ok) throw new HttpError(r.status, String(r.status));
      await readLines(r, handleLines(target, tab === "screen"));
    } catch {
      offline = true;
      drawStatus();
      bubble("groovy", "Not sent: the laptop didn't answer. It may be asleep.").classList.add("error");
    }
  };
  for (const b of [mic]) {
    b.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      void begin();
    });
    b.addEventListener("pointerup", () => void end());
    b.addEventListener("pointercancel", () => void end());
    b.addEventListener("pointerleave", () => void end());
  }
  holdToTalk = { begin, end };
}

/** The Screen tab's own mic uses the same recorder. */
let holdToTalk: { begin: () => Promise<void>; end: () => Promise<void> } | null = null;

void boot();
