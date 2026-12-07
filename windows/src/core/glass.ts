// How see-through the glass island is (FIXES_ROUND3B item 1b): the wallpaper
// and windows behind it must show through, like frosted glass. "blur" is
// Windows' accent blur behind a light tint; "css" is the page's own glass,
// no blur, so a little more tint. Over a very bright backdrop Rust sends a
// boost (0–1, sampled at most once a minute) and the tint rises only that far.

export type GlassStrength = "clear" | "balanced" | "frosted";
export type GlassLook = "solid" | "blur" | "css";

// Round 3C item 1: frosted, not clear. Over a real blur (Windows 11's host
// backdrop, or the accent blur where it stays in the shape) the tint is
// rgba(20,22,28,0.45) at Balanced; with no blur at all it is opaque enough
// (about 0.80) that nothing behind can be read.
//
// Looks and layout (owner, 2 Dec 2026): Clear and Balanced looked the same and
// Frosted only a little different, so each strength now has its own purpose
// (style.css, body.glass[data-glass]):
// - Clear: see-through glass with a thin bright edge. Windows' plain blur
//   (glass.rs), a faint dark tint, no sheen; the text carries a shadow.
// - Balanced: a medium dark tint with soft depth (a top sheen, a shaded
//   bottom edge) over acrylic.
// - Frosted: a strong, milky tint (a lighter blue-grey and a white haze)
//   over acrylic: the backdrop reads as light and shape only.
// - Solid: opaque (no .glass at all).
// With no blur ("css", the page's own glass) each keeps its character, and
// each is only as see-through as still reads.
const TINT: Record<"blur" | "css", Record<GlassStrength, number>> = {
  blur: { clear: 0.2, balanced: 0.48, frosted: 0.64 },
  css: { clear: 0.6, balanced: 0.8, frosted: 0.86 },
};
/** The tint's colour per strength (style.css reads it as --glass-rgb). */
export const GLASS_RGB: Record<GlassStrength, readonly [number, number, number]> = {
  clear: [14, 16, 20],
  balanced: [20, 22, 28],
  frosted: [46, 52, 64],
};
/** Frosted's white haze over the tint, top and bottom of the island (style.css, kept equal by a test). */
export const FROST_HAZE: readonly [number, number] = [0.16, 0.07];
/**
 * The most a bright backdrop adds to the tint: enough that white text keeps
 * 4.5:1 over a white page. Clear starts lower, so it may rise further.
 */
const MAX_BOOST: Record<GlassStrength, number> = { clear: 0.42, balanced: 0.3, frosted: 0.3 };

export function glassStrength(value: unknown): GlassStrength {
  return value === "clear" || value === "frosted" ? value : "balanced";
}

/** The island's background alpha; Solid is opaque. */
export function glassAlpha(look: GlassLook, strength: GlassStrength, boost = 0): number {
  if (look === "solid") return 1;
  const b = Number.isFinite(boost) ? Math.min(1, Math.max(0, boost)) : 0;
  return Math.min(0.97, Math.round((TINT[look][strength] + b * MAX_BOOST[strength]) * 100) / 100);
}

/** The island's tint as CSS custom properties: Solid is none (black). */
export function glassVars(look: GlassLook, strength: GlassStrength, boost = 0): { rgb: string; a: string } {
  return { rgb: GLASS_RGB[strength].join(", "), a: String(glassAlpha(look, strength, boost)) };
}

// ── Capsules (the owner's "F · Floating capsules", Dec 2026) ─────────────────
// With Backdrop None or Soft every element of the open island is its own
// capsule with its own glass: the strength's tint, a little denser than the
// island's (the text sits right on it), raised further over a bright backdrop
// (the same boost). Chosen so that --fg-3 (src/tokens.css), the faintest text,
// keeps 4.5:1 over any grey backdrop, black to white (tests/capsules.test.mjs).
export const CAPSULE_TINT: Record<GlassStrength, { base: number; boost: number }> = {
  clear: { base: 0.58, boost: 0.36 },
  balanced: { base: 0.62, boost: 0.32 },
  frosted: { base: 0.76, boost: 0.2 },
};

/** A capsule's tint alpha; the page's own glass (no blur) is never clearer than the island's. */
export function capsuleAlpha(look: GlassLook, strength: GlassStrength, boost = 0): number {
  if (look === "solid") return 1;
  const b = Number.isFinite(boost) ? Math.min(1, Math.max(0, boost)) : 0;
  const c = CAPSULE_TINT[strength];
  const a = c.base + b * c.boost;
  return Math.min(0.97, Math.round(Math.max(a, look === "css" ? TINT.css[strength] : 0) * 100) / 100);
}
