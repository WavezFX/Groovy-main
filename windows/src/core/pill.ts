// The island's shape (the owner, Dec 2026): "Classic", the bar hanging from
// the top edge with its bottom corners rounded, or "Pill", a small capsule
// floating just under the top edge that grows into the open island.
//
// The Pill's corners are squircles: each corner is a quarter superellipse,
// (dx/rx)^n + (dy/ry)^n = 1 with n = 2^1.5 ≈ 2.83, which is exactly what CSS
// draws for `corner-shape: superellipse(1.5)` (measured in Chrome 153: within
// a third of a pixel). For any n > 2 the curve's curvature falls to zero
// where it meets the straight side, so there is no kink in how the edge
// bends (continuous curvature, the "expensive" corner of Apple's hardware),
// and n = 2.83 keeps the small capsule round rather than boxy. The folded
// pill's corners are wider than tall (28 / 17 px), so its ends ease into the
// long sides like a squircle capsule instead of a stadium's half circles.
// The radii follow CSS's rule: if two corners need more than a side, every
// radius is scaled down by the same factor, so the shape stays continuous at
// every size during a morph.
//
// The window region (glass.rs), the hit test (island.rs) and the native
// island (native_island/draw.rs) use the same curve in Rust (squircle.rs),
// so what is drawn, blurred and clicked is one shape. Pure functions only.

export type IslandShape = "classic" | "pill";

/** Pill is everyone's island (pill move, 6 Dec 2026): anything but "classic", chosen in Settings, is the Pill. */
export function parseShape(v: unknown): IslandShape {
  return v === "classic" ? "classic" : "pill";
}

/** How far under the top edge of the screen the pill floats. */
export const PILL_GAP = 6;
/** The folded pill: tall enough for Groovy's face and the minis' two rows. */
export const PILL_H = 34;
/** Groovy alone (no minis): his face and the curve on either side. */
export const PILL_W_ALONE = 62;
/** Groovy and the minis' corner (45 px wide, three columns). */
export const PILL_W_MINIS = 112;
/** The minis' right inset in the pill (Classic's is 25.5). */
export const PILL_MINI_INSET = 17;
/** Groovy's place in the folded pill: centred in its left curve. */
export const PILL_BOT = { cx: 21, cy: PILL_H / 2, diameter: 20 } as const;
/** The folded pill's corners: wider than tall, a squircle capsule. */
export const PILL_REST_RX = 28;
/**
 * The open pill's corners. A squircle looks squarer than a circle of the same
 * radius, so this is larger than Classic's 22 to read as round as it, and the
 * header's first button (8 px in) still sits well inside.
 */
export const PILL_OPEN_R = 32;
/** CSS's `superellipse(K)` parameter for the corners; the curve's exponent is 2^K. */
export const SQUIRCLE_K = 1.5;
export const SQUIRCLE_N = 2 ** SQUIRCLE_K;
/** Hover margin around the pill (Classic's rectangle has 14). */
export const PILL_HIT_MARGIN = 6;
/** The whole morph, folded ↔ open (Classic's is MOTION.island, 280). */
export const PILL_MORPH_MS = 400;
/** How far the width may overshoot as it opens (the window makes room). */
export const PILL_OVERSHOOT = 0.02;

export interface Radii {
  rx: number;
  ry: number;
}

/**
 * The radii actually drawn (CSS's rule): when two corners need more than a
 * side, all of them shrink by the same factor. None for a shape with no size.
 */
export function pillRadii(w: number, h: number, rx: number, ry: number): Radii {
  if (!(w > 0) || !(h > 0) || !(rx > 0) || !(ry > 0)) return { rx: 0, ry: 0 };
  const f = Math.min(1, w / (2 * rx), h / (2 * ry));
  return { rx: rx * f, ry: ry * f };
}

/** The folded pill's size and corners: Groovy alone, or Groovy and the minis. */
export function pillRestSize(minis: number): { w: number; h: number; rx: number; ry: number } {
  return { w: minis > 0 ? PILL_W_MINIS : PILL_W_ALONE, h: PILL_H, rx: PILL_REST_RX, ry: PILL_H / 2 };
}

/**
 * The squircle's outline, clockwise from the top edge's right end: `steps`
 * points per corner (both ends included), joined by the straight sides.
 * Each corner is sampled by angle from its centre (polar), so the points are
 * nearly evenly spaced along the curve. From the shape's top left.
 */
export function squirclePoints(w: number, h: number, rx: number, ry: number, steps = 12): Array<[number, number]> {
  const r = pillRadii(w, h, rx, ry);
  if (r.rx <= 0) return w > 0 && h > 0 ? [[0, 0], [w, 0], [w, h], [0, h]] : [];
  const pts: Array<[number, number]> = [];
  // Corner centres and the quarter each one sweeps (angles from +x, y down).
  const corners: Array<[number, number, number]> = [
    [w - r.rx, r.ry, -Math.PI / 2], // top right
    [w - r.rx, h - r.ry, 0], // bottom right
    [r.rx, h - r.ry, Math.PI / 2], // bottom left
    [r.rx, r.ry, Math.PI], // top left
  ];
  const n = Math.max(2, Math.floor(steps));
  for (const [cx, cy, a0] of corners) {
    for (let i = 0; i < n; i++) {
      const a = a0 + (Math.PI / 2) * (i / (n - 1));
      const c = Math.cos(a);
      const s = Math.sin(a);
      const k = 1 / (Math.abs(c) ** SQUIRCLE_N + Math.abs(s) ** SQUIRCLE_N) ** (1 / SQUIRCLE_N);
      pts.push([cx + r.rx * k * c, cy + r.ry * k * s]);
    }
  }
  return pts;
}

const r2 = (v: number) => Math.round(v * 100) / 100;

/** The outline as an SVG / CSS `path()` string, offset by (`x`, `y`). */
export function squirclePath(w: number, h: number, rx: number, ry: number, x = 0, y = 0, steps = 12): string {
  const pts = squirclePoints(w, h, rx, ry, steps);
  if (!pts.length) return "";
  return `M${pts.map(([px, py]) => `${r2(px + x)} ${r2(py + y)}`).join("L")}Z`;
}

/**
 * Inside the squircle (from its top left), or within `margin` of it: the
 * shape grown by `margin` on every side, its corners grown with it.
 */
export function insideSquircle(px: number, py: number, w: number, h: number, rx: number, ry: number, margin = 0): boolean {
  if (!(w > 0) || !(h > 0) || !Number.isFinite(px) || !Number.isFinite(py)) return false;
  const W = w + 2 * margin;
  const H = h + 2 * margin;
  const x = px + margin;
  const y = py + margin;
  if (x < 0 || y < 0 || x > W || y > H) return false;
  const drawn = pillRadii(w, h, rx, ry);
  if (drawn.rx <= 0) return true;
  const r = pillRadii(W, H, drawn.rx + margin, drawn.ry + margin);
  // Distance into the corner box, if the point is in one.
  const dx = x < r.rx ? r.rx - x : x > W - r.rx ? x - (W - r.rx) : 0;
  const dy = y < r.ry ? r.ry - y : y > H - r.ry ? y - (H - r.ry) : 0;
  if (dx === 0 || dy === 0) return true;
  return (dx / r.rx) ** SQUIRCLE_N + (dy / r.ry) ** SQUIRCLE_N <= 1;
}

/** Cubic ease-out (the island's own, core/motion.ts). */
export function easeOutCubic(p: number): number {
  const x = Math.min(1, Math.max(0, p));
  return 1 - (1 - x) ** 3;
}

/**
 * Ease-out with a small overshoot (about 2 %) and a soft landing: a stiff
 * spring's look without a spring's long tail. Starts at 0, ends at 1.
 */
export function easeOutSoftBack(p: number): number {
  const x = Math.min(1, Math.max(0, p)) - 1;
  const s = 0.7;
  return 1 + (s + 1) * x ** 3 + s * x ** 2;
}

export interface Leg {
  delay: number;
  dur: number;
  /** "back" overshoots a little; "out" lands without. */
  ease: "out" | "back";
}

export interface MorphPlan {
  w: Leg;
  h: Leg;
  /** Both corner radii. */
  r: Leg;
  /** When the content starts fading in (opening) or out (closing), ms. */
  contentDelay: number;
  /** The whole morph, ms: after this nothing moves. */
  total: number;
}

/**
 * How the pill moves from one size to another. Opening (getting taller):
 * the width leads with a slight overshoot, the height follows, the content
 * fades in once the shape has settled. Closing: the content goes first, the
 * height folds, then the width draws in. A change of width only (minis come
 * or go) is one soft move. With reduced motion, one short move, no stagger.
 */
export function morphPlan(from: { w: number; h: number }, to: { w: number; h: number }, ms: number, reduced: boolean): MorphPlan {
  const T = Math.max(0, ms);
  if (reduced || T <= 0) {
    const leg: Leg = { delay: 0, dur: T, ease: "out" };
    return { w: leg, h: leg, r: leg, contentDelay: 0, total: T };
  }
  const taller = to.h > from.h + 0.5;
  const shorter = to.h < from.h - 0.5;
  if (taller) {
    return {
      w: { delay: 0, dur: Math.round(T * 0.6), ease: to.w > from.w + 0.5 ? "back" : "out" },
      h: { delay: Math.round(T * 0.22), dur: Math.round(T * 0.78), ease: "out" },
      r: { delay: 0, dur: T, ease: "out" },
      contentDelay: Math.round(T * 0.72),
      total: T,
    };
  }
  if (shorter) {
    return {
      h: { delay: 0, dur: Math.round(T * 0.62), ease: "out" },
      w: { delay: Math.round(T * 0.3), dur: Math.round(T * 0.7), ease: "out" },
      r: { delay: 0, dur: T, ease: "out" },
      contentDelay: 0,
      total: T,
    };
  }
  const leg: Leg = { delay: 0, dur: Math.round(T * 0.8), ease: "out" };
  return { w: leg, h: leg, r: leg, contentDelay: 0, total: leg.dur };
}

/** `corner-shape: superellipse()` is drawn here (Chromium 139+; WebView2 follows Edge). */
export function cornerShapeSupported(): boolean {
  try {
    return typeof CSS !== "undefined" && typeof CSS.supports === "function" && CSS.supports("corner-shape", `superellipse(${SQUIRCLE_K})`);
  } catch {
    return false;
  }
}
