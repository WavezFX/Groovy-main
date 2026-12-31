// The iPhone app's headless client: the web app's own link code (src/iphone/api.ts), run by node,
// against a Groovy iPhone server. Used by the Rust test (mock brain and screen) and by CI's
// iphone-test.ps1 (the real app). Pairs from the QR link, chats, runs a fast-path action, asks
// "show me my laptop screen", views the screen, turns control on and taps the middle.
//
//   node --experimental-strip-types tests/iphone-client.mjs <pairing link> [--real] [--seconds N]
// Prints one "METRICS {json}" line and "OK headless" when everything worked.

import { Laptop, parseHash, readLines, parsePiece } from "../src/iphone/api.ts";

const link = process.argv[2];
const real = process.argv.includes("--real");
const secondsArg = process.argv.indexOf("--seconds");
const seconds = secondsArg > 0 ? Number(process.argv[secondsArg + 1]) : 2;
const fail = (why) => {
  console.error(`FAIL ${why}`);
  process.exit(1);
};
const url = new URL(link);
const { offer, secret } = parseHash(url.hash);
if (!offer || !secret) fail("no offer in the link");
const laptop = new Laptop(url.origin, null);
await laptop.pair(offer, secret, "Headless iPhone");
console.log("paired", laptop.creds.id);

const status = await laptop.json("GET", "/api/status");
if (!status.online) fail("status not online");
console.log("status", status.brain, status.ramMb);

async function chat(text) {
  const lines = [];
  const r = await laptop.call("POST", "/api/chat", { text });
  if (!r.ok) fail(`chat ${r.status}`);
  await readLines(r, (l) => lines.push(l));
  return lines;
}

// The fast path: answered on the laptop with no AI.
const quick = real ? "what time is it" : "open Notepad";
const q = await chat(quick);
const qd = q.at(-1);
if (qd?.t !== "done" || !qd.text) fail(`fast path: ${JSON.stringify(q)}`);
if (!real) {
  if (!qd.action) fail("no approval asked");
  const d = await laptop.json("POST", "/api/decide", { id: qd.action.id, decision: "once" });
  if (!/Notepad/.test(d.text)) fail(`decide: ${JSON.stringify(d)}`);
  const hi = await chat("hello");
  if (!hi.some((l) => l.t === "delta") || hi.at(-1).t !== "done") fail(`chat: ${JSON.stringify(hi)}`);
}
console.log("fast path:", qd.text);

const s = await chat("show me my laptop screen");
if (s.at(-1)?.open !== "screen") fail(`screen fast path: ${JSON.stringify(s)}`);

// The Screen tab.
const ws = new WebSocket(laptop.wsUrl());
ws.binaryType = "arraybuffer";
const texts = [];
let frames = 0;
let bytes = 0;
let firstFrameAt = 0;
let viewAt = 0;
const waiters = [];
const next = (pred, ms = 15000) =>
  new Promise((res, rej) => {
    const hit = texts.find(pred);
    if (hit) return res(hit);
    const t = setTimeout(() => rej(new Error(`timeout waiting; got ${JSON.stringify(texts)}`)), ms);
    waiters.push({ pred, res: (v) => (clearTimeout(t), res(v)) });
  });
ws.onmessage = (ev) => {
  if (typeof ev.data === "string") {
    const v = JSON.parse(ev.data);
    texts.push(v);
    for (const w of [...waiters]) if (w.pred(v)) waiters.splice(waiters.indexOf(w), 1), w.res(v);
    return;
  }
  const p = parsePiece(ev.data);
  bytes += ev.data.byteLength;
  if (p.last) {
    frames++;
    if (!firstFrameAt) firstFrameAt = Date.now();
    ws.send(JSON.stringify({ t: "ack", seq: p.seq }));
  }
};
await new Promise((res, rej) => ((ws.onopen = res), (ws.onerror = () => rej(new Error("ws failed")))));
await next((v) => v.t === "hello");
viewAt = Date.now();
ws.send(JSON.stringify({ t: "view", w: 1170, monitor: 0 }));
await next((v) => v.t === "viewing" || v.t === "denied" || v.t === "secure" || v.t === "error").then((v) => {
  if (v.t !== "viewing") fail(`view: ${JSON.stringify(v)}`);
});
const t0 = Date.now();
await new Promise((r) => setTimeout(r, seconds * 1000));
ws.send(JSON.stringify({ t: "stats" }));
const stats = await next((v) => v.t === "stats").catch(() => ({}));
const fps = frames / ((Date.now() - t0) / 1000);
ws.send(JSON.stringify({ t: "control", on: true }));
await next((v) => v.t === "control" && v.on === true);
ws.send(JSON.stringify({ t: "tap", x: 0.5, y: 0.5 }));
await next((v) => v.t === "done" && v.kind === "tap");
console.log(`METRICS ${JSON.stringify({ frames, fps: Math.round(fps * 10) / 10, firstFrameMs: firstFrameAt - viewAt, rttMs: Math.round(stats.rtt ?? -1), kb: Math.round(bytes / 1024), quality: stats.quality })}`);
if (frames < 1) fail("no frames");
ws.send(JSON.stringify({ t: "hide" }));
ws.close();
console.log("OK headless");
process.exit(0);
