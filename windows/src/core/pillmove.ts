// Moving the pill (the owner, 6 Dec 2026): press and drag the folded pill
// anywhere; a click without movement still opens it. Rust does the placing
// (src-tauri/src/pill_place.rs: snapping, the per-display memory, the
// direction the island grows); this is the page's side: when a press becomes
// a drag, which arrow key nudges where, and where the island sits in its
// window for the direction Rust chose. Pure functions only.

import { PILL_GAP } from "./pill";

/** A press becomes a drag once the pointer has moved this far, CSS px. */
export const PILL_DRAG_THRESHOLD = 5;
/** A second click within this long of a click on the folded pill: a double-click. */
export const PILL_DOUBLE_CLICK_MS = 450;

/** A press that moved (dx, dy) since it started is a drag (not a click). */
export function isDrag(dx: number, dy: number): boolean {
  return Math.hypot(dx, dy) > PILL_DRAG_THRESHOLD;
}

/** How the island grows from the pill (pill_place.rs Anchor). */
export interface PillAnchor {
  /** Which end of the pill stays: "left" grows rightward, "right" leftward. */
  h: "centre" | "left" | "right";
  /** Which edge stays: "top" opens downward, "bottom" upward. */
  v: "top" | "bottom";
}

export const DEFAULT_ANCHOR: PillAnchor = { h: "centre", v: "top" };

/** Anything Rust might send, as an anchor (the default for nonsense). */
export function parseAnchor(v: unknown): PillAnchor {
  const a = (v ?? {}) as { h?: unknown; v?: unknown };
  return {
    h: a.h === "left" || a.h === "right" ? a.h : "centre",
    v: a.v === "bottom" ? "bottom" : "top",
  };
}

/** The island's place in its window (CSS px), for the hit test and the region. */
export function anchoredRect(a: PillAnchor, viewW: number, viewH: number, w: number, h: number): { x: number; y: number } {
  const x = a.h === "left" ? 0 : a.h === "right" ? Math.max(0, viewW - w) : (viewW - w) / 2;
  const y = a.v === "bottom" ? Math.max(0, viewH - h) : PILL_GAP;
  return { x, y };
}

/**
 * The island's CSS position for an anchor: pinned to the side it grows from,
 * so the browser keeps it there as the window resizes (no frame where it
 * sits at the old place).
 */
export function anchorStyle(a: PillAnchor): { left: string; right: string; top: string; bottom: string; transform: string } {
  return {
    left: a.h === "left" ? "0px" : a.h === "right" ? "auto" : "50%",
    right: a.h === "right" ? "0px" : "auto",
    top: a.v === "bottom" ? "auto" : `${PILL_GAP}px`,
    bottom: a.v === "bottom" ? "0px" : "auto",
    transform: a.h === "centre" ? "translateX(-50%)" : "none",
  };
}

/** The arrow keys move the folded pill: (dx, dy) in CSS px, Shift for a bigger step; null for any other key. */
export function nudgeFor(key: string, shift: boolean): [number, number] | null {
  const s = shift ? 32 : 8;
  switch (key) {
    case "ArrowLeft":
      return [-s, 0];
    case "ArrowRight":
      return [s, 0];
    case "ArrowUp":
      return [0, -s];
    case "ArrowDown":
      return [0, s];
    default:
      return null;
  }
}
