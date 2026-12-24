// Small Groovys for task pills and the compact grid (round 4E: rewritten for
// Groovy). Each one is a canvas with its own BotEngine in the flat "mini" style;
// the island's frame loop calls tickMiniBots() while any of them is shown.
import { BotEngine, hexToRGB } from "./engine";
import { duration, reducedMotion } from "../core/motion";
import type { AgentTask } from "../core/state";
import { LifeClock, planCue, type LifeLook } from "../core/minilife";

/** What a mini is drawn from: a task, or anything shaped like one (a look, a call). */
export type MiniSource = Pick<AgentTask, "id" | "color" | "state"> & Partial<Pick<AgentTask, "emote" | "miniEye">> & {
  /** A mini that stands for a look (Night, Ember, Frost): its blink and its element. */
  look?: LifeLook;
};

/** How long a quiet mini moves after its state or colour changes, then it holds still. */
export const QUIET_MOVE_MS = 900;
/** After a turn, frames go on at most this much longer while its springs land. */
export const SETTLE_CAP_MS = 200;

interface Mini {
  engine: BotEngine;
  /** The canvas's CSS size: the body is drawn at 60 % of it. */
  size: number;
  taskId: string;
  /** Read each frame: whether this one sways to the music. */
  dancing?: () => boolean;
  /**
   * Quiet minis (the island's corner) are drawn once and move only for a
   * moment after their state or colour changes: nothing to draw at rest.
   */
  quiet: boolean;
  /** Quiet: performance.now() until which it moves; 0 once drawn at rest. */
  moveUntil: number;
  /** Quiet: it still needs its first (or a last, settled) frame. */
  stale: boolean;
  state: string;
  color: string;
  /** Alive (quiet minis): how many turns it has had, and where it last looked. */
  turn: number;
  lastX: number;
  look: LifeLook | null;
}

const minis = new Map<HTMLCanvasElement, Mini>();

// ── Life (docs/ui/island/MINIS_ALIVE.md) ────────────────────────────────────
// The quiet minis look around by themselves: one shared timer for all of
// them (core/minilife.ts), a short burst of frames per turn, nothing between.

const life = new LifeClock<HTMLCanvasElement>({
  now: () => now(),
  set: (fn, ms) => window.setTimeout(fn, ms),
  clear: (id) => window.clearTimeout(id as number),
  // Read at each turn (not captured at load), so a test can make it repeatable.
  rnd: () => Math.random(),
});
/** Whether the minis may move now (set by the page: folded, shown, awake, the setting on). */
let lifeGate: () => boolean = () => false;
/** Game Mode, a full-screen app or battery saver (asked of Rust, at most every 20 s). */
let restCheck: (() => Promise<boolean>) | null = null;
let restAt = -Infinity;
let resting = false;
let restRetry: number | null = null;
/** How long a "resting" or "not resting" answer is trusted. */
export const REST_TRUST_MS = 20_000;
/** While resting, the minis ask again this often (the only timer then). */
export const REST_RETRY_MS = 30_000;

/**
 * The page says when its minis may move (`gate`) and how to ask whether the
 * PC wants quiet (`rest`: Game Mode, full screen, battery saver). Then arms.
 */
export function setMiniLife(gate: () => boolean, rest: (() => Promise<boolean>) | null = null) {
  lifeGate = gate;
  restCheck = rest;
  armMiniLife();
}

/**
 * CI only (the quiet-minis measurement): Windows runners have animation
 * effects off, which keeps the minis still; the measurement asks them to
 * move anyway, so it measures something.
 */
export const miniLifeTest = { ignoreReducedMotion: false };

const lifeAllowed = () => (miniLifeTest.ignoreReducedMotion || !reducedMotion()) && !resting && lifeGate();

/**
 * Sets or clears the one timer: call on any change of what the page shows
 * (folded / open, visible, woken, the setting). Cheap: nothing runs between turns.
 */
export function armMiniLife() {
  life.keep((c) => c.isConnected && minis.has(c));
  life.arm(lifeAllowed());
}

/** For tests and the quiet check: whether the minis' timer is set. */
export function miniLifeArmed(): boolean {
  return life.armed;
}

/** For CI's quiet-minis report: why the minis are or aren't moving. */
export function miniLifeState() {
  return { armed: life.armed, minis: life.size, reduced: reducedMotion(), resting, restAgeMs: Math.round(now() - restAt), gate: lifeGate() };
}

/** Told when the PC's answer (Game Mode, full screen, battery saver) changes; the island logs it. */
let onRest: (resting: boolean) => void = () => {};
export function onMiniRest(fn: (resting: boolean) => void) {
  onRest = fn;
}

function playTurns(canvases: HTMLCanvasElement[]) {
  if (!lifeAllowed()) return life.arm(false);
  const t = now();
  for (const c of canvases) {
    const m = minis.get(c);
    if (!m || !c.isConnected) continue;
    const cue = planCue(m.state, m.look, m.turn++, m.lastX);
    if (cue.ms <= 0) continue;
    if (cue.look) {
      m.engine.lookTo(cue.look[0], cue.look[1]);
      m.lastX = cue.look[0];
    }
    if (cue.blink) m.engine.blink();
    if (cue.move) m.engine.miniMove(cue.move, m.turn);
    m.moveUntil = Math.max(m.moveUntil, t + cue.ms);
  }
  onRedraw();
}

life.onDue = (canvases) => {
  if (!restCheck || now() - restAt < REST_TRUST_MS) return playTurns(canvases);
  // Ask Rust once (Game Mode, full screen, battery saver), then play or rest.
  void restCheck().catch(() => false).then((r) => {
    restAt = now();
    if (resting !== (r === true)) onRest(r === true);
    resting = r === true;
    if (!resting) return playTurns(canvases);
    life.arm(false);
    if (restRetry == null) {
      restRetry = window.setTimeout(() => {
        restRetry = null;
        restAt = -Infinity;
        resting = false;
        armMiniLife();
      }, REST_RETRY_MS);
    }
  });
};

/** Starts the frame loop that ticks the minis (the island's); set by the island. */
let onRedraw: () => void = () => {};
export function onMiniRedraw(start: () => void) {
  onRedraw = start;
}

/** Device pixels per CSS pixel, capped at 2 so a mini never costs much to draw. */
const ratio = () => Math.min(2, window.devicePixelRatio || 1);

/**
 * A slot `bodySize` CSS pixels square holding a mini Groovy whose body fills
 * it. The engine draws the body at 60 % of its canvas, so the canvas is
 * `bodySize / 0.6` across, centred on the slot and overflowing it.
 */
export function createMiniBot(task: MiniSource, bodySize: number, dancing?: () => boolean, quiet = false, alive = quiet): HTMLElement {
  const slot = document.createElement("span");
  slot.className = "mini";
  slot.style.width = slot.style.height = `${bodySize}px`;

  const size = bodySize / 0.6;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = Math.round(size * ratio());
  canvas.style.width = canvas.style.height = `${size}px`;
  slot.append(canvas);
  // A canvas whose pixels the browser dropped (a lost context, the island's
  // webview suspended and resumed) comes back blank: draw it once more.
  canvas.addEventListener("contextrestored", () => {
    redrawQuietMinis();
    onRedraw();
  });

  const engine = new BotEngine();
  engine.isMini = true;
  engine.bodyColor = hexToRGB(task.color);
  engine.lifeDriven = quiet && alive;
  engine.miniLook = task.look ?? null;
  engine.setState(task.state, true);
  if (task.emote) engine.setPermanentEmote(task.emote);
  if (task.miniEye) {
    // A fixed eye for this task, kept through every state change.
    engine.permanentEye = engine.eyeOverride = task.miniEye;
    engine.eyeOverrideUntil = Number.POSITIVE_INFINITY;
  }
  minis.set(canvas, { engine, size, taskId: task.id, dancing, quiet, moveUntil: quiet ? now() + duration(QUIET_MOVE_MS) : 0, stale: true, state: task.state, color: task.color, turn: 0, lastX: 0, look: task.look ?? null });
  if (engine.lifeDriven) life.add(canvas, task.state);
  return slot;
}

/** Forgets every mini whose canvas has left the page (views are rebuilt whole). */
export function pruneMiniBots() {
  for (const canvas of [...minis.keys()]) if (!canvas.isConnected) minis.delete(canvas);
  armMiniLife();
}

const now = () => (typeof performance !== "undefined" ? performance.now() : Date.now());

/** Follows each task's state and colour. A quiet mini moves again only when one of them changes. */
export function syncMiniBotStates(tasks: MiniSource[]) {
  const byId = new Map(tasks.map((t) => [t.id, t]));
  for (const [canvas, m] of minis) {
    const task = byId.get(m.taskId);
    if (!task) continue;
    if (m.quiet && task.state === m.state && task.color === m.color) continue;
    if (m.quiet) {
      m.moveUntil = now() + duration(QUIET_MOVE_MS);
      m.stale = true;
    }
    m.state = task.state;
    m.color = task.color;
    if (m.engine.lifeDriven) life.setState(canvas, task.state);
    m.engine.setState(task.state);
    m.engine.bodyColor = hexToRGB(task.color);
  }
}

/**
 * Every quiet mini draws one settled frame at the next tick, without moving:
 * after the island wakes from sleep or the page is shown again, whose canvases
 * may have come back blank. One frame each, then still again.
 */
export function redrawQuietMinis() {
  for (const [canvas, m] of minis) if (m.quiet && canvas.isConnected) m.stale = true;
}

/** A quiet mini's turn (or change) is still playing, or its springs are landing just after. */
const turning = (m: Mini, t: number) => m.moveUntil > t || (m.engine.lifeDriven && m.moveUntil > 0 && t < m.moveUntil + SETTLE_CAP_MS && m.engine.moving);

/** Whether a quiet mini is still moving (the frame loop keeps going for it). */
export function miniBotsMoving(): boolean {
  const t = now();
  for (const [canvas, m] of minis) if (m.quiet && canvas.isConnected && (turning(m, t) || m.stale)) return true;
  return false;
}

/** Steps and redraws every mini on the page. */
export function tickMiniBots(dt: number) {
  const r = ratio();
  for (const [canvas, m] of minis) {
    if (!canvas.isConnected) continue; // not on the page (yet): pruneMiniBots() forgets it
    if (m.quiet) {
      // At rest: the last frame stays on the canvas, nothing is drawn.
      if (!turning(m, now())) {
        if (!m.stale) continue;
        m.stale = false; // one settled frame, then still
      }
    }
    const x = canvas.getContext("2d");
    if (!x) continue;
    m.engine.setDancing(m.dancing?.() ?? false);
    m.engine.update(dt);
    x.setTransform(r, 0, 0, r, 0, 0);
    x.clearRect(0, 0, m.size, m.size);
    x.save();
    m.engine.applyDance(x, m.size, m.size);
    m.engine.draw(x, m.size, m.size);
    x.restore();
  }
}
