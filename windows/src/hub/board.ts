// Settings boards (docs/ui/settings-boards/NOTES.md): the dark card at the top
// of a Settings page. A headline, a short explainer and the page's main
// action on the left; on the right a small live picture of what the page is
// about (a scene), drawn over drifting particles in the page's colours, with
// a little Groovy who reacts. All of it is Groovy's own drawing.
//
// Cost: every board draws from hero.ts's one shared loop, which runs only
// while a board is on screen and the window is shown and focused; reduced
// motion gives a still picture; particles are few. Nothing here runs or is
// kept once Settings closes (the window and its page go).

import { animate, fit, reducedMotion, rgba } from "./hero";
import { h } from "../views/dom";

export type Motes = "embers" | "sparks" | "drift" | "rise" | "grid";

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface SceneFrame {
  ctx: CanvasRenderingContext2D;
  /** Where the scene draws (the board's right side), in canvas pixels. */
  box: Box;
  t: number;
  dt: number;
  /** The pointer over the board, in canvas pixels, or null. */
  pointer: { x: number; y: number } | null;
  /** 0..1, eased: how much the pointer is over the board. */
  near: number;
  face: Face;
  accent: string;
  second: string;
  still: boolean;
}

export interface Scene {
  draw(f: SceneFrame): void;
}

export interface BoardOptions {
  /** The page's id (data-board, for styles and tests). */
  page: string;
  accent: string;
  second?: string;
  motes?: Motes;
  title: string;
  text?: string;
  /** Rows under the text (Dictation's switch and model). */
  body?: (HTMLElement | null)[];
  actions?: (HTMLElement | null | false)[];
  scene?: Scene;
  /** A DOM element on the right instead of a scene (the wardrobe's preview). */
  side?: HTMLElement;
}

export interface Board {
  el: HTMLElement;
  /** A small reaction from the board's Groovy. */
  react(mood: Mood, seconds?: number): void;
  /** Redraw after a change (needed for the still picture with reduced motion). */
  poke(): void;
  setTitle(text: string): void;
  /** New colours (the wardrobe follows the look shown). */
  theme(accent: string, second?: string): void;
}

// ── Groovy, small ───────────────────────────────────────────────────────────

export type Mood = "calm" | "happy" | "wow" | "talk";

/** The boards' little Groovy: a soft square with two eyes that follow the
 *  pointer, blink, and react (happy arcs, a surprised look, talking). */
export class Face {
  mood: Mood = "calm";
  private until = 0;
  private blinkAt = 2 + Math.random() * 3;
  private blink = 0;
  lookX = 0;
  lookY = 0;
  /** 0..1: how open the mouth is (talking). */
  open = 0;
  hop = 0;
  private time = 0;

  react(mood: Mood, seconds = 1.4) {
    this.mood = mood;
    this.until = this.time + seconds;
    if (mood === "happy" || mood === "wow") this.hop = 1;
  }

  update(dt: number, t: number) {
    this.time = t;
    if (this.mood !== "calm" && t > this.until) this.mood = "calm";
    this.hop = Math.max(0, this.hop - dt * 2.2);
    if (t > this.blinkAt) {
      this.blink = 1;
      this.blinkAt = t + 2.5 + Math.random() * 3.5;
    }
    this.blink = Math.max(0, this.blink - dt * 7);
  }

  /** Looks toward (x, y) from (cx, cy). */
  lookAt(cx: number, cy: number, x: number, y: number) {
    this.lookX += (Math.max(-1, Math.min(1, (x - cx) / 160)) - this.lookX) * 0.2;
    this.lookY += (Math.max(-1, Math.min(1, (y - cy) / 120)) - this.lookY) * 0.2;
  }

  draw(ctx: CanvasRenderingContext2D, cx: number, cy: number, s: number, ink = "#1E2B23", glow = "#FFFFFF") {
    const y = cy - Math.sin(this.hop * Math.PI) * s * 0.18;
    const w = s;
    const hh = s * 0.9;
    ctx.save();
    // Floor shadow and a soft halo in the board's colour.
    ctx.fillStyle = "rgba(0,0,0,0.35)";
    ctx.beginPath();
    ctx.ellipse(cx, cy + hh * 0.58, w * 0.42 * (1 - this.hop * 0.2), s * 0.07, 0, 0, Math.PI * 2);
    ctx.fill();
    const halo = ctx.createRadialGradient(cx, y, s * 0.2, cx, y, s * 1.2);
    halo.addColorStop(0, rgba(glow, 0.16));
    halo.addColorStop(1, rgba(glow, 0));
    ctx.fillStyle = halo;
    ctx.fillRect(cx - s * 1.3, y - s * 1.3, s * 2.6, s * 2.6);
    const body = ctx.createLinearGradient(0, y - hh / 2, 0, y + hh / 2);
    body.addColorStop(0, "#FBFCFA");
    body.addColorStop(1, "#DCE3DE");
    ctx.fillStyle = body;
    ctx.beginPath();
    ctx.roundRect(cx - w / 2, y - hh / 2, w, hh, s * 0.3);
    ctx.fill();
    // Eyes.
    const ex = this.lookX * s * 0.07;
    const ey = this.lookY * s * 0.05 - s * 0.04;
    const gap = s * 0.2;
    ctx.fillStyle = ink;
    ctx.strokeStyle = ink;
    ctx.lineCap = "round";
    ctx.lineWidth = Math.max(1.4, s * 0.07);
    for (const side of [-1, 1]) {
      const x = cx + side * gap + ex;
      const yy = y + ey;
      if (this.mood === "happy") {
        ctx.beginPath();
        ctx.arc(x, yy + s * 0.04, s * 0.07, Math.PI * 1.1, Math.PI * 1.9);
        ctx.stroke();
      } else if (this.mood === "wow") {
        ctx.beginPath();
        ctx.arc(x, yy, s * 0.075, 0, Math.PI * 2);
        ctx.fill();
      } else {
        const eh = Math.max(s * 0.02, s * 0.17 * (1 - this.blink));
        ctx.beginPath();
        ctx.roundRect(x - s * 0.045, yy - eh / 2, s * 0.09, eh, s * 0.045);
        ctx.fill();
      }
    }
    // A mouth only while talking or surprised.
    const mouth = this.mood === "wow" ? 0.5 : this.open;
    if (mouth > 0.04) {
      ctx.beginPath();
      ctx.ellipse(cx + ex * 0.6, y + s * 0.2, s * 0.07, s * 0.1 * mouth + s * 0.015, 0, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.restore();
  }
}

// ── Particles ────────────────────────────────────────────────────────────────

interface Mote {
  x: number;
  y: number;
  vx: number;
  vy: number;
  r: number;
  depth: number;
  phase: number;
  white: boolean;
}

/** Few on purpose: 14 to 32, by the board's size. */
export function moteCount(w: number, h: number): number {
  return Math.round(Math.min(32, Math.max(14, (w * h) / 5200)));
}

function seed(style: Motes, w: number, h: number): Mote[] {
  return Array.from({ length: moteCount(w, h) }, () => {
    const depth = 0.35 + Math.random() * 0.65;
    const m: Mote = {
      x: Math.random() * w, y: Math.random() * h, vx: 0, vy: 0,
      r: 0.5 + Math.random() * 1.4, depth, phase: Math.random() * Math.PI * 2, white: Math.random() < 0.35,
    };
    if (style === "embers") {
      m.vx = (Math.random() - 0.5) * 6;
      m.vy = -2 - Math.random() * 6;
    } else if (style === "sparks") {
      m.vx = (Math.random() - 0.5) * 3;
      m.vy = (Math.random() - 0.5) * 3;
    } else if (style === "drift") {
      m.vx = 4 + Math.random() * 8;
      m.vy = (Math.random() - 0.5) * 1.5;
    } else if (style === "rise") {
      m.vx = (Math.random() - 0.5) * 2;
      m.vy = -4 - Math.random() * 5;
      m.r = 1.2 + Math.random() * 2.2;
    } else {
      // grid: along one axis at a time, on a 24 px lattice
      m.x = Math.round(m.x / 24) * 24;
      m.y = Math.round(m.y / 24) * 24;
      if (Math.random() < 0.5) m.vx = (Math.random() < 0.5 ? -1 : 1) * (6 + Math.random() * 6);
      else m.vy = (Math.random() < 0.5 ? -1 : 1) * (6 + Math.random() * 6);
    }
    return m;
  });
}

function drawMotes(ctx: CanvasRenderingContext2D, motes: Mote[], style: Motes, w: number, h: number, dt: number, t: number,
  pointer: { x: number; y: number } | null, near: number, accent: string, second: string) {
  for (const p of motes) {
    p.x += p.vx * dt * p.depth;
    p.y += p.vy * dt * p.depth;
    const twinkle = style === "sparks" ? 0.5 + 0.5 * Math.sin(t * (2.2 + p.depth * 2) + p.phase) : 0.5 + 0.5 * Math.sin(t * (1.2 + p.depth) + p.phase);
    let alpha = (0.2 + 0.5 * twinkle) * p.depth;
    let r = p.r;
    if (pointer && near > 0.01) {
      // Gently away from the pointer, and brighter near it.
      const dx = p.x - pointer.x;
      const dy = p.y - pointer.y;
      const d = Math.hypot(dx, dy);
      if (d < 120 && d > 0.1) {
        const push = (1 - d / 120) * 60 * near * dt;
        p.x += (dx / d) * push;
        p.y += (dy / d) * push;
      }
      if (d < 180) {
        const k = (1 - d / 180) * near;
        alpha += k * 0.5;
        r *= 1 + k * 0.6;
      }
    }
    if (p.y < -6) p.y = h + 6;
    if (p.y > h + 6) p.y = -6;
    if (p.x < -6) p.x = w + 6;
    if (p.x > w + 6) p.x = -6;
    const tint = p.white ? "#FFFFFF" : p.phase > Math.PI ? second : accent;
    const a = Math.min(1, alpha);
    if (style === "rise") {
      ctx.strokeStyle = rgba(tint, a * 0.7);
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.arc(p.x, p.y, r, 0, Math.PI * 2);
      ctx.stroke();
      continue;
    }
    if (r > 1.1) {
      ctx.fillStyle = rgba(tint, a * 0.12);
      ctx.beginPath();
      ctx.arc(p.x, p.y, r * 2.6, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.fillStyle = rgba(tint, a);
    if (style === "sparks" && r > 1.3) {
      // A four-point glint.
      const l = r * 2.4 * (0.6 + 0.4 * twinkle);
      ctx.beginPath();
      ctx.moveTo(p.x - l, p.y);
      ctx.quadraticCurveTo(p.x, p.y, p.x, p.y - l);
      ctx.quadraticCurveTo(p.x, p.y, p.x + l, p.y);
      ctx.quadraticCurveTo(p.x, p.y, p.x, p.y + l);
      ctx.quadraticCurveTo(p.x, p.y, p.x - l, p.y);
      ctx.fill();
    } else if (style === "grid") {
      ctx.fillRect(p.x - r, p.y - r, r * 2, r * 2);
    } else {
      ctx.beginPath();
      ctx.arc(p.x, p.y, r, 0, Math.PI * 2);
      ctx.fill();
    }
  }
}

// ── The board ────────────────────────────────────────────────────────────────

export function board(o: BoardOptions): Board {
  let accent = o.accent;
  let second = o.second ?? o.accent;
  const style = o.motes ?? "embers";
  const canvas = h("canvas", { "aria-hidden": "true" }) as HTMLCanvasElement;
  const title = h("h2", { class: "hub-board-title", text: o.title });
  const actions = (o.actions ?? []).filter((x): x is HTMLElement => !!x);
  const stage = h("div", { class: "hub-board-stage" }, o.side ?? null);
  const el = h("div", { class: "hub-board", "data-board": o.page, role: "region", "aria-label": o.title },
    canvas,
    h("div", { class: "hub-board-inner" },
      h("div", { class: "hub-board-text" },
        title,
        o.text ? h("p", { class: "hub-board-line", text: o.text }) : null,
        ...(o.body ?? []),
        actions.length ? h("div", { class: "hub-board-actions" }, ...actions) : null,
      ),
      o.scene || o.side ? stage : null,
    ),
  );
  const colours = () => {
    el.style.setProperty("--board-accent", accent);
    el.style.setProperty("--board-line", rgba(accent, 0.22));
  };
  colours();

  const face = new Face();
  let motes: Mote[] = [];
  let size = "";
  let pointer: { x: number; y: number } | null = null;
  let near = 0;
  el.addEventListener("pointermove", (e) => {
    const r = canvas.getBoundingClientRect();
    pointer = { x: e.clientX - r.left, y: e.clientY - r.top };
  });
  el.addEventListener("pointerleave", () => (pointer = null));

  const loop = animate(canvas, (dt, t) => {
    // Boards keep their pixels small: at most 1.5× the screen's scale.
    const { w, h: hh, ctx } = fit(canvas, 1.5);
    if (!ctx || w === 0) return;
    if (size !== `${w}x${hh}`) {
      size = `${w}x${hh}`;
      motes = seed(style, w, hh);
    }
    const still = reducedMotion();
    near += ((pointer ? 1 : 0) - near) * Math.min(1, dt * 4);
    face.update(dt, t);
    ctx.clearRect(0, 0, w, hh);
    ctx.save();
    ctx.beginPath();
    ctx.roundRect(0, 0, w, hh, 16);
    ctx.clip();
    ctx.fillStyle = "#040506";
    ctx.fillRect(0, 0, w, hh);
    const lin = ctx.createLinearGradient(w, 0, w * 0.3, hh);
    lin.addColorStop(0, rgba(accent, 0.12));
    lin.addColorStop(1, "rgba(0,0,0,0)");
    ctx.fillStyle = lin;
    ctx.fillRect(0, 0, w, hh);
    const breath = still ? 1 : 0.85 + 0.15 * Math.sin(t * 0.9);
    const glow = ctx.createRadialGradient(w * 0.9, -hh * 0.2, 0, w * 0.9, -hh * 0.2, Math.max(w, hh) * 0.55 * breath);
    glow.addColorStop(0, rgba(accent, 0.3 * breath));
    glow.addColorStop(0.5, rgba(second, 0.07));
    glow.addColorStop(1, "rgba(0,0,0,0)");
    ctx.fillStyle = glow;
    ctx.fillRect(0, 0, w, hh);
    drawMotes(ctx, motes, style, w, hh, dt, t, pointer, near, accent, second);
    if (o.scene && stage.isConnected && stage.offsetWidth > 0) {
      const box = { x: stage.offsetLeft, y: stage.offsetTop, w: stage.offsetWidth, h: stage.offsetHeight };
      o.scene.draw({ ctx, box, t, dt, pointer, near, face, accent, second, still });
    }
    ctx.restore();
  });

  return {
    el,
    react(mood, seconds) {
      face.react(mood, seconds);
      loop.poke();
    },
    poke: () => loop.poke(),
    setTitle(text) {
      title.textContent = text;
    },
    theme(a, b) {
      if (a === accent && (b ?? a) === second) return;
      accent = a;
      second = b ?? a;
      colours();
      loop.poke();
    },
  };
}

// ── Scenes ───────────────────────────────────────────────────────────────────

const ease = (x: number) => 1 - Math.pow(1 - Math.max(0, Math.min(1, x)), 3);
const centre = (b: Box) => ({ cx: b.x + b.w / 2, cy: b.y + b.h / 2 });

function label(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, alpha = 0.92) {
  ctx.font = "600 11px system-ui, sans-serif";
  const w = ctx.measureText(text).width + 12;
  ctx.fillStyle = `rgba(10,12,14,${0.85 * alpha})`;
  ctx.beginPath();
  ctx.roundRect(x - w / 2, y - 10, w, 18, 9);
  ctx.fill();
  ctx.fillStyle = `rgba(245,246,248,${alpha})`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(text, x, y - 1);
}

/** Dictation and listening: Groovy hears; rings go out while the pointer is
 *  near (or always, softly, once it's on). */
export function rippleScene(): Scene & { set(on: boolean): void } {
  let on = false;
  return {
    set(v) {
      on = v;
    },
    draw({ ctx, box, t, pointer, near, face, accent, still }) {
      const { cx, cy } = centre(box);
      const s = Math.min(46, box.h * 0.36);
      const strength = Math.max(on ? 0.55 : 0.2, near);
      for (let i = 0; i < 3; i++) {
        const k = still ? (i + 1) / 4 : ((t * 0.45 + i / 3) % 1);
        ctx.strokeStyle = rgba(accent, (1 - k) * 0.5 * strength);
        ctx.lineWidth = 1.5;
        ctx.beginPath();
        ctx.arc(cx, cy, s * 0.7 + k * Math.min(box.w, box.h) * 0.45, 0, Math.PI * 2);
        ctx.stroke();
      }
      if (pointer) face.lookAt(cx, cy, pointer.x, pointer.y);
      face.draw(ctx, cx, cy, s, "#1E2B23", accent);
    },
  };
}

export interface OrbitNode {
  letter: string;
  name: string;
  color: string;
  on: boolean;
}

/** Brains: the connected brains orbit Groovy; the one he uses now is linked. */
export function orbitScene(): Scene & { set(nodes: OrbitNode[]): void } {
  let nodes: OrbitNode[] = [];
  return {
    set(n) {
      nodes = n.slice(0, 8);
    },
    draw({ ctx, box, t, pointer, face, accent, still }) {
      const { cx, cy } = centre(box);
      const rx = Math.min(box.w * 0.44, 150);
      const ry = Math.min(box.h * 0.34, 52);
      ctx.strokeStyle = "rgba(255,255,255,0.08)";
      ctx.lineWidth = 1;
      for (const k of [1, 0.62]) {
        ctx.beginPath();
        ctx.ellipse(cx, cy, rx * k, ry * k, 0, 0, Math.PI * 2);
        ctx.stroke();
      }
      const turn = still ? 0 : t * 0.22;
      const placed = nodes.map((n, i) => {
        const ring = i % 2 === 0 ? 1 : 0.62;
        const a = turn * (ring === 1 ? 1 : 1.5) + (i / Math.max(1, nodes.length)) * Math.PI * 2;
        const depth = (Math.sin(a) + 1) / 2;
        return { n, x: cx + Math.cos(a) * rx * ring, y: cy + Math.sin(a) * ry * ring, depth, i };
      });
      const first = nodes.findIndex((n) => n.on);
      let hover: (typeof placed)[number] | null = null;
      if (pointer) {
        for (const p of placed) if (Math.hypot(p.x - pointer.x, p.y - pointer.y) < 16) hover = p;
      }
      const node = (p: (typeof placed)[number]) => {
        const r = (7 + 4 * p.depth) * (hover === p ? 1.25 : 1);
        if (p.n.on) {
          ctx.strokeStyle = rgba(p.n.color, 0.22);
          ctx.beginPath();
          ctx.moveTo(cx, cy);
          ctx.lineTo(p.x, p.y);
          ctx.stroke();
          if (p.i === first) {
            const k = still ? 0.5 : (t * 0.7) % 1;
            ctx.fillStyle = rgba(p.n.color, 0.9);
            ctx.beginPath();
            ctx.arc(p.x + (cx - p.x) * k, p.y + (cy - p.y) * k, 2, 0, Math.PI * 2);
            ctx.fill();
            ctx.strokeStyle = rgba(p.n.color, 0.5);
            ctx.beginPath();
            ctx.arc(p.x, p.y, r + 4, 0, Math.PI * 2);
            ctx.stroke();
          }
        }
        ctx.fillStyle = rgba(p.n.color, p.n.on ? 0.95 : 0.22);
        ctx.beginPath();
        ctx.arc(p.x, p.y, r, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = p.n.on ? "rgba(10,12,14,0.9)" : "rgba(245,246,248,0.55)";
        ctx.font = `700 ${Math.round(r)}px system-ui, sans-serif`;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(p.n.letter, p.x, p.y + 0.5);
      };
      // Behind him first, then Groovy, then in front.
      for (const p of placed) if (p.depth < 0.5) node(p);
      if (hover) face.lookAt(cx, cy, hover.x, hover.y);
      else if (pointer) face.lookAt(cx, cy, pointer.x, pointer.y);
      face.draw(ctx, cx, cy, Math.min(34, box.h * 0.28), "#1E2B23", accent);
      for (const p of placed) if (p.depth >= 0.5) node(p);
      if (hover) label(ctx, hover.n.name, hover.x, hover.y - 20);
    },
  };
}

/** The shape of a phrase: one bump a word, longer words louder, a rest at
 *  each comma or full stop. 0..1 over the phrase's time. */
export function phraseEnvelope(text: string): (k: number) => number {
  const words = text.split(/\s+/).filter(Boolean);
  if (!words.length) return () => 0;
  const parts = words.map((w) => ({ len: Math.max(1, w.replace(/[^\p{L}\p{N}]/gu, "").length), rest: /[.,!?;:…]$/.test(w) }));
  const total = parts.reduce((n, p) => n + p.len + (p.rest ? 3 : 0.6), 0);
  const longest = Math.max(...parts.map((p) => p.len));
  return (k) => {
    if (k <= 0 || k >= 1) return 0;
    let at = k * total;
    for (const p of parts) {
      if (at < p.len) return (0.45 + 0.55 * (p.len / longest)) * Math.pow(Math.sin((at / p.len) * Math.PI), 0.7);
      at -= p.len + (p.rest ? 3 : 0.6);
      if (at < 0) return 0;
    }
    return 0;
  };
}

/** Speaking: a waveform that follows the test phrase as he says it. */
export function waveScene(): Scene & { say(text: string, seconds: number): void; speaking(): boolean } {
  let env: ((k: number) => number) | null = null;
  let began = 0;
  let length = 1;
  let now = 0;
  let level = 0;
  const BARS = 26;
  return {
    say(text, seconds) {
      env = phraseEnvelope(text);
      began = now;
      length = Math.max(0.6, seconds || text.split(/\s+/).length * 0.32);
    },
    speaking: () => env !== null,
    draw({ ctx, box, t, dt, pointer, near, face, accent, second, still }) {
      now = t;
      let target = 0;
      if (env) {
        const k = (t - began) / length;
        if (k >= 1) env = null;
        else target = env(k);
      }
      level += (target - level) * Math.min(1, dt * 14);
      const s = Math.min(34, box.h * 0.3);
      const fx = box.x + s * 0.8;
      const { cy } = centre(box);
      face.open = level;
      if (pointer) face.lookAt(fx, cy, pointer.x, pointer.y);
      face.draw(ctx, fx, cy, s, "#1E2B23", accent);
      const x0 = fx + s * 1.1;
      const span = box.x + box.w - x0 - 6;
      const step = span / BARS;
      for (let i = 0; i < BARS; i++) {
        const x = x0 + i * step + step / 2;
        const idle = still ? 0.16 + 0.08 * Math.sin(i * 0.9) : 0.08 + 0.06 * Math.sin(t * 2 + i * 0.45);
        let a = idle + level * (0.45 + 0.55 * Math.abs(Math.sin(i * 0.7 + t * 9)));
        if (pointer && near > 0.01) a += Math.exp(-Math.pow((pointer.x - x) / 26, 2)) * 0.35 * near;
        const hh = Math.max(3, Math.min(1, a) * box.h * 0.7);
        const g = ctx.createLinearGradient(0, cy - hh / 2, 0, cy + hh / 2);
        g.addColorStop(0, rgba(accent, 0.95));
        g.addColorStop(1, rgba(second, 0.75));
        ctx.fillStyle = g;
        ctx.beginPath();
        ctx.roundRect(x - step * 0.28, cy - hh / 2, step * 0.56, hh, step * 0.28);
        ctx.fill();
      }
    },
  };
}

export interface MiniIsland {
  solid: boolean;
  /** 0..1 how dense the glass is. */
  tint: number;
  tiles: { color: string; name: string }[];
}

/** Layout & tiles: the island, small and live, in the chosen style; the
 *  pointer opens it and its tiles pop in on a little grid. */
export function islandScene(): Scene & { set(i: MiniIsland): void } {
  let island: MiniIsland = { solid: false, tint: 0.45, tiles: [] };
  let open = 0;
  return {
    set(i) {
      island = i;
    },
    draw({ ctx, box, t, dt, pointer, face, accent, still }) {
      const { cx } = centre(box);
      const inside = !!pointer && pointer.x > box.x - 20 && pointer.y < box.y + box.h + 10;
      open = still ? 1 : open + ((inside ? 1 : 0.18) - open) * Math.min(1, dt * 6);
      const cols = 4;
      const tiles = island.tiles.slice(0, 8);
      const rows = Math.max(1, Math.ceil(tiles.length / cols));
      const cell = 26;
      const w = 128 + (cols * cell + 70 - 128) * open;
      const hh = 26 + (rows * cell + 30 - 26) * open;
      const x = cx - w / 2;
      const y = box.y + Math.max(4, (box.h - hh) / 2);
      ctx.save();
      ctx.beginPath();
      ctx.roundRect(x, y, w, hh, Math.min(hh / 2, 18));
      if (island.solid) ctx.fillStyle = "#121519";
      else ctx.fillStyle = `rgba(34,38,46,${0.25 + island.tint * 0.6})`;
      ctx.fill();
      if (!island.solid) {
        const sheen = ctx.createLinearGradient(0, y, 0, y + hh);
        sheen.addColorStop(0, "rgba(255,255,255,0.14)");
        sheen.addColorStop(0.4, "rgba(255,255,255,0.03)");
        sheen.addColorStop(1, "rgba(255,255,255,0)");
        ctx.fillStyle = sheen;
        ctx.fill();
      }
      ctx.strokeStyle = island.solid ? "rgba(255,255,255,0.08)" : "rgba(255,255,255,0.18)";
      ctx.lineWidth = 1;
      ctx.stroke();
      ctx.clip();
      // His face on the left, as on the real island.
      const fs = 14 + 6 * open;
      face.draw(ctx, x + 14 + fs / 2, y + 6 + fs * 0.55, fs, "#1E2B23", accent);
      // The tiles, one after another as it opens.
      const gx = x + 30 + fs;
      const gy = y + 14;
      tiles.forEach((tile, i) => {
        const k = ease((open - 0.35) * 2.2 - i * 0.08);
        if (k <= 0) return;
        const c = i % cols;
        const r = Math.floor(i / cols);
        const tx = gx + c * cell;
        const ty = gy + r * cell;
        const hovered = pointer && pointer.x > tx && pointer.x < tx + 20 && pointer.y > ty && pointer.y < ty + 20;
        const sz = 20 * k * (hovered ? 1.12 : 1);
        ctx.fillStyle = rgba(tile.color, 0.9 * k);
        ctx.beginPath();
        ctx.roundRect(tx + 10 - sz / 2, ty + 10 - sz / 2 - (hovered ? 2 : 0), sz, sz, 6);
        ctx.fill();
        if (hovered) {
          ctx.restore();
          ctx.save();
          label(ctx, tile.name, tx + 10, y - 12);
          ctx.beginPath();
          ctx.roundRect(x, y, w, hh, Math.min(hh / 2, 18));
          ctx.clip();
        }
      });
      // The folded pill's clock dots.
      if (open < 0.4) {
        ctx.fillStyle = `rgba(245,246,248,${0.7 * (1 - open / 0.4)})`;
        for (let i = 0; i < 3; i++) {
          ctx.beginPath();
          ctx.arc(x + w - 20 - i * 7, y + hh / 2 + (still ? 0 : Math.sin(t * 2 + i) * 0.6), 1.6, 0, Math.PI * 2);
          ctx.fill();
        }
      }
      ctx.restore();
    },
  };
}

/** Skills: the installed skills drift in as little cards and fan out. */
export function cardsScene(): Scene & { set(names: string[]): void } {
  let cards: { name: string; at: number }[] = [];
  let now = 0;
  let pending: string[] | null = [];
  return {
    set(names) {
      pending = names;
    },
    draw({ ctx, box, t, pointer, face, accent, second, still }) {
      now = t;
      if (pending) {
        const list = pending.length ? pending.slice(0, 5) : [];
        cards = list.map((name, i) => ({ name, at: now + 0.15 + i * 0.22 }));
        pending = null;
      }
      const { cx, cy } = centre(box);
      const shown = cards.length ? cards : [{ name: "+", at: -10 }, { name: "+", at: -10 }, { name: "+", at: -10 }];
      const mid = (shown.length - 1) / 2;
      const cw = 58;
      const ch = 76;
      let hover = -1;
      shown.forEach((_c, i) => {
        const x = cx + 16 + (i - mid) * 36;
        if (pointer && Math.abs(pointer.x - x) < 18 && Math.abs(pointer.y - cy) < ch / 2) hover = i;
      });
      shown.forEach((c, i) => {
        const k = still ? 1 : ease((t - c.at) / 0.9);
        if (k <= 0) return;
        const tx = cx + 16 + (i - mid) * 36;
        const x = tx + (1 - k) * (box.x + box.w + 60 - tx);
        const lift = hover === i ? 12 : 0;
        const y = cy + Math.abs(i - mid) * 5 - lift + (still ? 0 : Math.sin(t * 1.3 + i) * 2);
        ctx.save();
        ctx.translate(x, y);
        ctx.rotate((i - mid) * 0.09 * k + (1 - k) * 0.4);
        ctx.globalAlpha = k;
        const ghost = cards.length === 0;
        ctx.fillStyle = ghost ? "rgba(255,255,255,0.03)" : "rgba(22,25,30,0.92)";
        ctx.strokeStyle = ghost ? "rgba(255,255,255,0.16)" : rgba(i % 2 ? second : accent, 0.55);
        ctx.lineWidth = 1;
        if (ghost) ctx.setLineDash([4, 4]);
        ctx.beginPath();
        ctx.roundRect(-cw / 2, -ch / 2, cw, ch, 9);
        ctx.fill();
        ctx.stroke();
        ctx.setLineDash([]);
        if (ghost) {
          ctx.fillStyle = "rgba(245,246,248,0.4)";
          ctx.font = "400 20px system-ui, sans-serif";
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText("+", 0, 0);
        } else {
          ctx.fillStyle = rgba(i % 2 ? second : accent, 0.85);
          ctx.beginPath();
          ctx.roundRect(-cw / 2 + 7, -ch / 2 + 8, 16, 16, 5);
          ctx.fill();
          ctx.fillStyle = "rgba(255,255,255,0.12)";
          ctx.fillRect(-cw / 2 + 7, -ch / 2 + 32, cw - 14, 3);
          ctx.fillRect(-cw / 2 + 7, -ch / 2 + 40, cw - 24, 3);
          ctx.fillStyle = "rgba(245,246,248,0.9)";
          ctx.font = "600 9px system-ui, sans-serif";
          ctx.textAlign = "left";
          ctx.textBaseline = "alphabetic";
          const name = c.name.length > 11 ? `${c.name.slice(0, 10)}…` : c.name;
          ctx.fillText(name, -cw / 2 + 7, ch / 2 - 10);
        }
        ctx.restore();
      });
      const fx = box.x + 20;
      const fy = cy + ch / 2 - 14;
      const target = hover >= 0 ? { x: cx + 16 + (hover - mid) * 36, y: cy } : pointer;
      if (target) face.lookAt(fx, fy, target.x, target.y);
      face.draw(ctx, fx, fy, 26, "#1E2B23", accent);
      if (hover >= 0 && cards.length) label(ctx, shown[hover].name, cx + 16 + (hover - mid) * 36, cy - ch / 2 - 20);
    },
  };
}

export interface LinkNode {
  name: string;
  color: string;
  on: boolean;
}

/** Accounts: each app around Groovy; connected ones send him little dots. */
export function linksScene(): Scene & { set(apps: LinkNode[]): void } {
  let apps: LinkNode[] = [];
  return {
    set(a) {
      apps = a.slice(0, 9);
    },
    draw({ ctx, box, t, pointer, face, accent, still }) {
      const { cx, cy } = centre(box);
      const rx = Math.min(box.w * 0.42, 140);
      const ry = Math.min(box.h * 0.38, 60);
      const placed = apps.map((a, i) => {
        const ang = -Math.PI / 2 + (i / Math.max(1, apps.length)) * Math.PI * 2;
        const bob = still ? 0 : Math.sin(t * 1.1 + i * 1.7) * 2;
        return { a, x: cx + Math.cos(ang) * rx, y: cy + Math.sin(ang) * ry + bob, i };
      });
      let hover: (typeof placed)[number] | null = null;
      if (pointer) for (const p of placed) if (Math.hypot(p.x - pointer.x, p.y - pointer.y) < 14) hover = p;
      for (const p of placed) {
        ctx.strokeStyle = rgba(p.a.color, p.a.on ? 0.3 : 0.1);
        ctx.lineWidth = 1;
        if (!p.a.on) ctx.setLineDash([3, 4]);
        ctx.beginPath();
        ctx.moveTo(p.x, p.y);
        ctx.lineTo(cx, cy);
        ctx.stroke();
        ctx.setLineDash([]);
        if (p.a.on) {
          const k = still ? 0.5 : (t * 0.5 + p.i * 0.37) % 1;
          ctx.fillStyle = rgba(p.a.color, 0.95 * (1 - k * 0.6));
          ctx.beginPath();
          ctx.arc(p.x + (cx - p.x) * k, p.y + (cy - p.y) * k, 2, 0, Math.PI * 2);
          ctx.fill();
        }
      }
      const target = hover ?? pointer;
      if (target) face.lookAt(cx, cy, target.x, target.y);
      face.draw(ctx, cx, cy, Math.min(32, box.h * 0.27), "#1E2B23", accent);
      for (const p of placed) {
        const r = hover === p ? 11 : 9;
        ctx.fillStyle = rgba(p.a.color, p.a.on ? 0.95 : 0.25);
        ctx.beginPath();
        ctx.roundRect(p.x - r, p.y - r, r * 2, r * 2, 6);
        ctx.fill();
        ctx.fillStyle = p.a.on ? "rgba(255,255,255,0.95)" : "rgba(245,246,248,0.6)";
        ctx.font = "700 9px system-ui, sans-serif";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(p.a.name.slice(0, 1).toUpperCase(), p.x, p.y + 0.5);
      }
      if (hover) label(ctx, hover.a.name, hover.x, hover.y - 20);
    },
  };
}
