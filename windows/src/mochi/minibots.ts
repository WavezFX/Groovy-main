// Small Groovys for task pills and the compact grid (round 4E: rewritten for
// Groovy). Each one is a canvas with its own BotEngine in the flat "mini" style;
// the island's frame loop calls tickMiniBots() while any of them is shown.
import { BotEngine, hexToRGB } from "./engine";
import { duration } from "../core/motion";
import type { AgentTask } from "../core/state";

/** What a mini is drawn from: a task, or anything shaped like one (a look, a call). */
export type MiniSource = Pick<AgentTask, "id" | "color" | "state"> & Partial<Pick<AgentTask, "emote" | "miniEye">>;

/** How long a quiet mini moves after its state or colour changes, then it holds still. */
export const QUIET_MOVE_MS = 900;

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
}

const minis = new Map<HTMLCanvasElement, Mini>();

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
export function createMiniBot(task: MiniSource, bodySize: number, dancing?: () => boolean, quiet = false): HTMLElement {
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
  engine.setState(task.state, true);
  if (task.emote) engine.setPermanentEmote(task.emote);
  if (task.miniEye) {
    // A fixed eye for this task, kept through every state change.
    engine.permanentEye = engine.eyeOverride = task.miniEye;
    engine.eyeOverrideUntil = Number.POSITIVE_INFINITY;
  }
  minis.set(canvas, { engine, size, taskId: task.id, dancing, quiet, moveUntil: quiet ? now() + duration(QUIET_MOVE_MS) : 0, stale: true, state: task.state, color: task.color });
  return slot;
}

/** Forgets every mini whose canvas has left the page (views are rebuilt whole). */
export function pruneMiniBots() {
  for (const canvas of [...minis.keys()]) if (!canvas.isConnected) minis.delete(canvas);
}

const now = () => (typeof performance !== "undefined" ? performance.now() : Date.now());

/** Follows each task's state and colour. A quiet mini moves again only when one of them changes. */
export function syncMiniBotStates(tasks: MiniSource[]) {
  const byId = new Map(tasks.map((t) => [t.id, t]));
  for (const m of minis.values()) {
    const task = byId.get(m.taskId);
    if (!task) continue;
    if (m.quiet && task.state === m.state && task.color === m.color) continue;
    if (m.quiet) {
      m.moveUntil = now() + duration(QUIET_MOVE_MS);
      m.stale = true;
    }
    m.state = task.state;
    m.color = task.color;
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

/** Whether a quiet mini is still moving (the frame loop keeps going for it). */
export function miniBotsMoving(): boolean {
  const t = now();
  for (const [canvas, m] of minis) if (m.quiet && canvas.isConnected && (m.moveUntil > t || m.stale)) return true;
  return false;
}

/** Steps and redraws every mini on the page. */
export function tickMiniBots(dt: number) {
  const r = ratio();
  for (const [canvas, m] of minis) {
    if (!canvas.isConnected) continue; // not on the page (yet): pruneMiniBots() forgets it
    if (m.quiet) {
      // At rest: the last frame stays on the canvas, nothing is drawn.
      if (m.moveUntil <= now()) {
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
