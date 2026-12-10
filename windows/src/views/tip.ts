// Groovy's own tooltip (the owner's photos, Dec 2026: Windows' white native
// tooltips over the capsules looked wrong). One small capsule for the whole
// island, shown 400 ms after the pointer rests on something (or it gets the
// keyboard's focus), placed under it (over it near the bottom), always inside
// the island so the window's region can hold it. Every `title` in the island
// becomes `data-tip`, and its text the element's accessible name
// (aria-label) when it had none. Nothing runs at rest: one timer while
// waiting to show, nothing else.

import { h } from "./dom";

/** How long the pointer rests before the tooltip shows (the brief: ~400 ms). */
export const TIP_DELAY_MS = 400;
/** The gap between the element and its tooltip, and the island's edge. */
const GAP = 6;

/** A `title` becomes Groovy's tooltip: `data-tip`, and the accessible name if there was none. */
export function adoptTitle(el: Element) {
  const text = el.getAttribute("title");
  if (text === null) return;
  el.removeAttribute("title");
  if (!text) return;
  el.setAttribute("data-tip", text);
  // Its name came from the title (and follows it when the language changes).
  if (el.hasAttribute("data-tip-name") || (!el.hasAttribute("aria-label") && !el.hasAttribute("aria-labelledby"))) {
    el.setAttribute("aria-label", text);
    el.setAttribute("data-tip-name", "");
  }
}

/** Every `title` under `root` (and root's own). */
export function adoptTitles(root: Element) {
  if (root.hasAttribute("title")) adoptTitle(root);
  for (const el of root.querySelectorAll("[title]")) adoptTitle(el);
}

/**
 * Where the tooltip goes (pure, for the tests): centred under `target`,
 * above it when there is no room below, never past the island's edges.
 * All in the island's coordinates.
 */
export function placeTip(target: { x: number; y: number; w: number; h: number }, tip: { w: number; h: number }, island: { w: number; h: number }): { x: number; y: number; above: boolean } {
  let x = target.x + target.w / 2 - tip.w / 2;
  x = Math.max(GAP, Math.min(island.w - tip.w - GAP, x));
  const below = target.y + target.h + GAP;
  const above = below + tip.h > island.h - 2 && target.y - GAP - tip.h >= 0;
  const y = above ? target.y - GAP - tip.h : Math.min(below, Math.max(0, island.h - tip.h - 2));
  return { x: Math.round(x), y: Math.round(y), above };
}

export interface Tips {
  el: HTMLElement;
  /** Hides it at once (the island folding, a view changing). */
  hide(): void;
}

/** One shared tooltip inside `island`; `changed` is told when it shows or hides (the region). */
export function installTips(island: HTMLElement, changed: () => void): Tips {
  const el = h("div", { class: "cap-tip", role: "tooltip", "aria-hidden": "true", hidden: "" });
  island.append(el);
  let timer = 0;
  let current: Element | null = null;

  adoptTitles(island);
  // Titles set later (a tile's line, the model's name) are adopted as they come.
  new MutationObserver((records) => {
    for (const r of records) {
      if (r.type === "attributes") {
        if (r.target instanceof Element && r.target.hasAttribute("title")) adoptTitle(r.target);
        continue;
      }
      for (const n of r.addedNodes) if (n instanceof Element) adoptTitles(n);
    }
    if (current && !current.isConnected) hide();
  }).observe(island, { subtree: true, childList: true, attributes: true, attributeFilter: ["title"] });

  function show(target: Element) {
    const text = target.getAttribute("data-tip");
    if (!text || !target.isConnected) return;
    el.textContent = text;
    el.hidden = false;
    const ir = island.getBoundingClientRect();
    const r = target.getBoundingClientRect();
    const spot = placeTip(
      { x: r.left - ir.left, y: r.top - ir.top, w: r.width, h: r.height },
      { w: el.offsetWidth, h: el.offsetHeight },
      { w: island.clientWidth, h: island.clientHeight },
    );
    el.style.left = `${spot.x}px`;
    el.style.top = `${spot.y}px`;
    el.classList.toggle("above", spot.above);
    el.classList.add("on");
    changed();
  }

  function hide() {
    window.clearTimeout(timer);
    timer = 0;
    current = null;
    if (el.hidden) return;
    el.classList.remove("on");
    el.hidden = true;
    changed();
  }

  /** After a click the tooltip stays away until the pointer moves on (the click's own view may redraw under it). */
  let quietAt: { x: number; y: number } | null = null;

  function aim(target: Element | null) {
    if (quietAt) return;
    if (target === current) return;
    hide();
    if (!target) return;
    current = target;
    timer = window.setTimeout(() => {
      timer = 0;
      if (current === target) show(target);
    }, TIP_DELAY_MS);
  }

  const tipOf = (t: EventTarget | null) => (t instanceof Element ? t.closest("[data-tip]") : null);
  island.addEventListener("pointerover", (e) => aim(tipOf(e.target)));
  island.addEventListener("pointerout", (e) => {
    const to = tipOf(e.relatedTarget);
    if (to !== current) aim(to);
  });
  island.addEventListener("focusin", (e) => {
    const t = tipOf(e.target);
    // The keyboard's focus only: a click focuses too, and its tooltip would be in the way.
    if (t && (e.target as Element).matches?.(":focus-visible")) aim(t);
  });
  island.addEventListener("focusout", () => hide());
  island.addEventListener("pointerdown", (e) => {
    hide();
    quietAt = { x: e.clientX, y: e.clientY };
  }, { capture: true });
  island.addEventListener("pointermove", (e) => {
    if (quietAt && Math.hypot(e.clientX - quietAt.x, e.clientY - quietAt.y) > 6) quietAt = null;
  }, { passive: true });
  island.addEventListener("pointerleave", () => {
    quietAt = null;
    hide();
  });
  island.addEventListener("wheel", () => hide(), { passive: true, capture: true });
  island.addEventListener("keydown", (e) => {
    if (e.key === "Escape") hide();
  });
  return { el, hide };
}
