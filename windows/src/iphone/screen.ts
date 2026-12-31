// The Screen tab: the laptop's screen live, pinch-zoom and pan, and (once "Allow control" is on
// and the laptop said yes) tap = click, long press = right-click, two-finger drag = scroll,
// drag = mouse drag, the iPhone keyboard and shortcut keys. A bar over it tells Groovy what to do.
//
// The capture runs on the laptop only while this tab is open and the app is in front: leaving
// the tab, locking the phone or switching apps sends "hide" and closes the socket.

import { Laptop, parsePiece } from "./api";
import { el, clear } from "./dom";

type Talk = { begin: () => Promise<void>; end: () => Promise<void> } | null;

const KEYS: [string, string][] = [
  ["esc", "Esc"],
  ["tab", "Tab"],
  ["enter", "Enter"],
  ["backspace", "⌫"],
  ["copy", "Ctrl+C"],
  ["paste", "Ctrl+V"],
  ["undo", "Ctrl+Z"],
  ["selectall", "Ctrl+A"],
  ["alttab", "Alt+Tab"],
  ["win", "Win"],
];

export class ScreenView {
  private ws: WebSocket | null = null;
  private wanted = false;
  private canvas = el("canvas", { class: "live" }) as HTMLCanvasElement;
  private ctx = this.canvas.getContext("2d")!;
  private stage = el("div", { class: "stage" });
  private note = el("div", { class: "note", role: "status" });
  private stats = el("small", { class: "stats" });
  private monitorPick = el("select", { "aria-label": "Monitor" }) as HTMLSelectElement;
  private controlBtn = el("button", { class: "toggle", "aria-pressed": "false", text: "Allow control" }) as HTMLButtonElement;
  private keysRow = el("div", { class: "keys" });
  private kb = el("input", { class: "kb", autocapitalize: "off", autocomplete: "off", "aria-label": "Type on the laptop" }) as HTMLInputElement;
  private toastBox = el("div", { class: "toast", role: "status" });
  private control = false;
  private monitor = 0;
  private drawing: Promise<void> = Promise.resolve();
  private frames = 0;
  private statsTimer: number | null = null;
  private retry: number | null = null;
  private s = 1;
  private tx = 0;
  private ty = 0;

  constructor(
    private host: HTMLElement,
    private laptop: Laptop,
    private ask: (text: string) => void,
    private talk: () => Talk,
  ) {
    this.build();
  }

  private kbBtn = el("button", { text: "⌨", "aria-label": "Keyboard" });

  private build() {
    const kbBtn = this.kbBtn;
    kbBtn.addEventListener("click", () => this.kb.focus());
    this.controlBtn.addEventListener("click", () => this.send({ t: "control", on: !this.control }));
    this.monitorPick.addEventListener("change", () => {
      this.monitor = Number(this.monitorPick.value);
      this.resetView();
      this.view();
    });
    for (const [k, label] of KEYS) {
      const b = el("button", { text: label });
      b.addEventListener("click", () => this.send({ t: "key", k }));
      this.keysRow.append(b);
    }
    this.kb.addEventListener("input", (e) => {
      const ie = e as InputEvent;
      if (ie.inputType === "deleteContentBackward") this.send({ t: "key", k: "backspace" });
      else if (this.kb.value) this.send({ t: "text", s: this.kb.value });
      this.kb.value = "";
    });
    this.kb.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        this.send({ t: "key", k: "enter" });
      }
    });
    const tell = el("input", { placeholder: "Tell Groovy: “close this”, “click Accept”…", enterkeyhint: "send" }) as HTMLInputElement;
    const go = el("button", { class: "send", text: "↑", "aria-label": "Send" });
    const submit = () => {
      this.ask(tell.value);
      tell.value = "";
    };
    go.addEventListener("click", submit);
    tell.addEventListener("keydown", (e) => {
      if (e.key === "Enter") submit();
    });
    const mic = el("button", { class: "mic", "aria-label": "Hold to tell Groovy" }, [el("span", { class: "mic-dot" })]);
    mic.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      void this.talk()?.begin();
      mic.classList.add("live");
    });
    for (const ev of ["pointerup", "pointercancel", "pointerleave"]) {
      mic.addEventListener(ev, () => {
        mic.classList.remove("live");
        void this.talk()?.end();
      });
    }
    this.stage.append(this.canvas, this.note, this.toastBox);
    this.keysRow.hidden = true;
    this.kbBtn.hidden = true;
    this.host.append(
      el("div", { class: "tools" }, [this.monitorPick, this.controlBtn, kbBtn, this.stats]),
      this.stage,
      this.keysRow,
      this.kb,
      el("div", { class: "row tell" }, [mic, tell, go]),
    );
    this.gestures();
  }

  private say(text: string) {
    this.note.textContent = text;
    this.note.hidden = !text;
  }

  toast(text: string, action?: { label: string; decide: (d: "once" | "deny") => Promise<string> }) {
    clear(this.toastBox);
    if (!text) return;
    const t = el("div", { text: text.slice(0, 280) });
    this.toastBox.append(t);
    if (!action) {
      window.setTimeout(() => t.remove(), 6000);
      return;
    }
    // A laptop action waits for OK: answered here, over the live view, so you watch it happen.
    const no = el("button", { text: "Don't" }) as HTMLButtonElement;
    const yes = el("button", { class: "primary", text: "Allow once" }) as HTMLButtonElement;
    const answer = async (d: "once" | "deny") => {
      no.disabled = yes.disabled = true;
      t.textContent = await action.decide(d);
      window.setTimeout(() => t.remove(), 5000);
    };
    no.addEventListener("click", () => void answer("deny"));
    yes.addEventListener("click", () => void answer("once"));
    t.append(el("div", { class: "row" }, [el("b", { text: action.label }), no, yes]));
  }

  private send(v: unknown) {
    if (this.ws?.readyState === WebSocket.OPEN) this.ws.send(JSON.stringify(v));
  }

  resume() {
    this.wanted = true;
    if (this.ws) return;
    this.say("Connecting to your laptop…");
    let ws: WebSocket;
    try {
      ws = new WebSocket(this.laptop.wsUrl());
    } catch {
      return this.say("Couldn't connect to the laptop.");
    }
    ws.binaryType = "arraybuffer";
    this.ws = ws;
    ws.onmessage = (ev) => (typeof ev.data === "string" ? this.onText(JSON.parse(ev.data)) : this.onPiece(ev.data as ArrayBuffer));
    ws.onclose = () => {
      this.ws = null;
      this.stopStats();
      if (!this.wanted || document.hidden) return;
      this.say("The laptop isn't answering. It may be asleep or offline. Trying again…");
      this.retry ??= window.setTimeout(() => {
        this.retry = null;
        if (this.wanted && !document.hidden) this.resume();
      }, 4000);
    };
  }

  pause() {
    this.wanted = false;
    if (this.retry !== null) clearTimeout(this.retry);
    this.retry = null;
    this.stopStats();
    this.send({ t: "hide" });
    this.ws?.close();
    this.ws = null;
    this.setControl(false);
  }

  private view() {
    // About the phone's own pixels across: sharper when zoomed in.
    const w = Math.round(Math.min(1920, screen.width * devicePixelRatio * Math.min(this.s, 1.6)));
    this.send({ t: "view", w, monitor: this.monitor });
  }

  private setControl(on: boolean) {
    this.control = on;
    this.controlBtn.setAttribute("aria-pressed", String(on));
    this.controlBtn.textContent = on ? "Controlling" : "Allow control";
    this.keysRow.hidden = !on;
    this.kbBtn.hidden = !on;
    this.stage.classList.toggle("controlling", on);
  }

  private onText(v: { t: string; monitors?: { w: number; h: number }[]; on?: boolean; what?: string; text?: string; fps?: number; rtt?: number; control?: boolean }) {
    switch (v.t) {
      case "hello":
        clear(this.monitorPick);
        (v.monitors ?? []).forEach((m, i) => this.monitorPick.append(el("option", { value: String(i), text: `Screen ${i + 1}`, title: `${m.w}×${m.h}` })));
        this.monitorPick.hidden = (v.monitors?.length ?? 0) < 2;
        this.monitorPick.value = String(this.monitor);
        this.view();
        break;
      case "asking":
        this.say("Waiting for OK on the laptop…");
        break;
      case "denied":
        this.say(v.what === "control" ? "The laptop said no to control." : "The laptop said no to showing its screen.");
        break;
      case "viewing":
        this.say("");
        this.setControl(!!v.control);
        this.startStats();
        break;
      case "control":
        this.setControl(!!v.on);
        this.say("");
        break;
      case "secure":
        this.say("Windows is showing a secure screen (a permission prompt or the lock screen). Groovy can't see or control it until it's gone.");
        break;
      case "unsecure":
        this.say("");
        break;
      case "insecure":
        this.say("The screen needs the Tailscale address (HTTPS). Open Groovy from that address: see Laptop.");
        this.wanted = false;
        break;
      case "stopped":
        this.say("Stopped on the laptop.");
        this.wanted = false;
        this.setControl(false);
        break;
      case "nocontrol":
        this.toast("Turn on Allow control first.");
        break;
      case "stats":
        this.stats.textContent = `${this.frames} fps · ${Math.round(v.rtt ?? 0)} ms`;
        this.frames = 0;
        break;
      case "error":
        this.say(v.text ?? "Something went wrong.");
        break;
    }
  }

  private onPiece(buf: ArrayBuffer) {
    const p = parsePiece(buf);
    this.drawing = this.drawing.then(async () => {
      if (this.canvas.width !== p.fw || this.canvas.height !== p.fh) {
        this.canvas.width = p.fw;
        this.canvas.height = p.fh;
      }
      try {
        const img = await createImageBitmap(new Blob([p.jpeg as BlobPart], { type: "image/jpeg" }));
        this.ctx.drawImage(img, p.x, p.y, p.w, p.h);
        img.close();
      } catch {
        /* a piece that doesn't decode is skipped; the next change redraws it */
      }
      if (p.last) {
        this.frames++;
        this.send({ t: "ack", seq: p.seq });
      }
    });
  }

  private startStats() {
    this.stopStats();
    this.statsTimer = window.setInterval(() => this.send({ t: "stats" }), 1000);
  }

  private stopStats() {
    if (this.statsTimer !== null) clearInterval(this.statsTimer);
    this.statsTimer = null;
  }

  // ── Gestures ─────────────────────────────────────────────────────────────────────────────────

  private resetView() {
    this.s = 1;
    this.tx = this.ty = 0;
    this.apply();
  }

  private apply() {
    this.canvas.style.transform = `translate(${this.tx}px, ${this.ty}px) scale(${this.s})`;
  }

  /** A point on the screen to a fraction of the laptop's picture. */
  private frac(x: number, y: number): { x: number; y: number } | null {
    const r = this.canvas.getBoundingClientRect();
    const fx = (x - r.left) / r.width, fy = (y - r.top) / r.height;
    return fx >= 0 && fx <= 1 && fy >= 0 && fy <= 1 ? { x: fx, y: fy } : null;
  }

  private gestures() {
    const st = this.stage;
    let start: { x: number; y: number } | null = null;
    let last = { x: 0, y: 0 };
    let moved = false;
    let long: number | null = null;
    let longFired = false;
    let dragging = false;
    let two: { d0: number; m0: { x: number; y: number }; s0: number; tx0: number; ty0: number; mode: "" | "zoom" | "scroll"; lastMid: { x: number; y: number } } | null = null;
    let lastSent = 0;
    const mid = (t: TouchList) => ({ x: (t[0].clientX + t[1].clientX) / 2, y: (t[0].clientY + t[1].clientY) / 2 });
    const dist = (t: TouchList) => Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY);
    const cancelLong = () => {
      if (long !== null) clearTimeout(long);
      long = null;
    };
    st.addEventListener(
      "touchstart",
      (e) => {
        e.preventDefault();
        if (e.touches.length === 1) {
          const t = e.touches[0];
          start = last = { x: t.clientX, y: t.clientY };
          moved = longFired = dragging = false;
          cancelLong();
          long = window.setTimeout(() => {
            longFired = true;
            const f = start && this.frac(start.x, start.y);
            if (this.control && f && !moved) this.send({ t: "rtap", ...f });
          }, 550);
        } else if (e.touches.length === 2) {
          cancelLong();
          start = null;
          two = { d0: dist(e.touches), m0: mid(e.touches), s0: this.s, tx0: this.tx, ty0: this.ty, mode: "", lastMid: mid(e.touches) };
        }
      },
      { passive: false },
    );
    st.addEventListener(
      "touchmove",
      (e) => {
        e.preventDefault();
        if (e.touches.length === 1 && start) {
          const t = e.touches[0];
          const p = { x: t.clientX, y: t.clientY };
          if (!moved && Math.hypot(p.x - start.x, p.y - start.y) > 8) {
            moved = true;
            cancelLong();
            if (this.control) {
              const f = this.frac(start.x, start.y);
              if (f) {
                this.send({ t: "drag", phase: 0, ...f });
                dragging = true;
              }
            }
          }
          if (moved) {
            if (dragging) {
              const now = performance.now();
              const f = this.frac(p.x, p.y);
              if (f && now - lastSent > 33) {
                lastSent = now;
                this.send({ t: "drag", phase: 1, ...f });
              }
            } else if (!this.control) {
              this.tx += p.x - last.x;
              this.ty += p.y - last.y;
              this.apply();
            }
          }
          last = p;
        } else if (e.touches.length === 2 && two) {
          const m = mid(e.touches);
          const r = dist(e.touches) / two.d0;
          if (!two.mode) {
            if (Math.abs(r - 1) > 0.08) two.mode = "zoom";
            else if (Math.hypot(m.x - two.m0.x, m.y - two.m0.y) > 10) two.mode = this.control ? "scroll" : "zoom";
          }
          if (two.mode === "zoom") {
            const s = Math.max(1, Math.min(5, two.s0 * r));
            // The canvas's own place in the stage (it is centred), transforms aside.
            const box = st.getBoundingClientRect();
            const ox = box.left + this.canvas.offsetLeft, oy = box.top + this.canvas.offsetTop;
            const ax = two.m0.x - ox, ay = two.m0.y - oy;
            this.tx = m.x - ox - (ax - two.tx0) * (s / two.s0);
            this.ty = m.y - oy - (ay - two.ty0) * (s / two.s0);
            this.s = s;
            if (s === 1) this.tx = this.ty = 0;
            this.apply();
          } else if (two.mode === "scroll") {
            const now = performance.now();
            if (now - lastSent > 40) {
              const f = this.frac(m.x, m.y);
              if (f) this.send({ t: "scroll", ...f, dx: Math.round((two.lastMid.x - m.x) * 4), dy: Math.round((m.y - two.lastMid.y) * 4) });
              two.lastMid = m;
              lastSent = now;
            }
          }
        }
      },
      { passive: false },
    );
    const end = (e: TouchEvent) => {
      cancelLong();
      if (two && e.touches.length < 2) {
        if (two.mode === "zoom") this.view();
        two = null;
        return;
      }
      if (!start || e.touches.length > 0) return;
      if (dragging) {
        const f = this.frac(last.x, last.y);
        this.send({ t: "drag", phase: 2, ...(f ?? { x: 0, y: 0 }) });
      } else if (!moved && !longFired) {
        const f = this.frac(start.x, start.y);
        if (this.control && f) this.send({ t: "tap", ...f });
        else if (!this.control) this.toast("Turn on Allow control to click.");
      }
      start = null;
      dragging = false;
    };
    st.addEventListener("touchend", end);
    st.addEventListener("touchcancel", end);
    // Desktop browsers (the screenshots, tests): a click is a tap.
    st.addEventListener("click", (e) => {
      if ((e as PointerEvent).pointerType === "touch") return;
      const f = this.frac(e.clientX, e.clientY);
      if (this.control && f) this.send({ t: "tap", ...f });
    });
  }
}
