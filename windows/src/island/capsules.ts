// "F · Floating capsules" (the owner's choice, Dec 2026): the open island's
// chat, home and quick settings are capsules floating on the desktop, each
// with its own glass (views/capsules.css), and nothing behind them unless the
// Backdrop setting asks for it (core/islandprefs.ts).
//
// The blur. A transparent WebView2 can't blur the desktop itself (CSS
// backdrop-filter only sees the page, so per-capsule filters would cost GPU
// for nothing): Windows' own blur behind the island (glass.rs, the accent
// blur, cut to the window region) is the one blur there is. With Backdrop
// None it is cut to the union of the capsules: the island sends their
// rectangles here, measured only when they change (a State change, a streamed
// word, a scroll that has stopped), and Rust sets one region for all of them
// (set_island_parts). No canvas, no filter, no timer; nothing at rest.
//
// Between capsules the window has no region, so a click or a wheel there goes
// to the window behind. While the pointer is over the conversation (or it is
// scrolling) the whole log is in the region, so scrolling and selecting work
// everywhere in it; it goes back to the capsules when the pointer leaves.

import { Bridge } from "../core/bridge";
import { parseBackdrop, type IslandBackdrop } from "../core/islandprefs";
import { State } from "../core/state";
import type { IslandViewName } from "../core/layout";

/** The views drawn as capsules. */
export const CAPSULE_VIEWS: ReadonlySet<IslandViewName> = new Set<IslandViewName>(["prompt", "home", "settings"]);

/**
 * What counts as a capsule, for the region: everything views/capsules.css
 * gives its own glass. Kept beside the CSS's list by tests/capsules.test.mjs.
 */
export const CAPSULE_SELECTOR = [
  ".top-cap",
  ".view.on .cap",
  ".view.on .bubble",
  ".view.on .reply",
  ".view.on .chat-bar",
  ".view.on .call-bar",
  ".view.on .picker",
  ".view.on .chip",
  ".view.on .look-row > *",
  ".view.on .face-slot",
  ".view.on .home-next",
  ".view.on .home-cell",
  ".view.on .home-dots",
  ".view.on .qs-row",
  ".view.on .qs-foot",
  // The live badge (dictation, a call) sits in the top bar's corner.
  "#live.badge:not([hidden])",
].join(", ");

/** One capsule: x, y, width, height, corner radius, from the island's top-left (CSS px). */
export type Part = [number, number, number, number, number];

/** Rounded to the half pixel: small layout noise never sends a new region. */
const q = (v: number) => Math.round(v * 2) / 2;

/**
 * The capsules' rectangles inside `island`, from their boxes (pure, for the
 * tests): cut to the island and to `clip` (the chat log, for the messages
 * scrolled partly out of it), empty ones dropped.
 */
export function measureParts(
  island: { x: number; y: number; w: number; h: number },
  boxes: { x: number; y: number; w: number; h: number; r: number; clip?: { x: number; y: number; w: number; h: number } | null }[],
): Part[] {
  const out: Part[] = [];
  for (const b of boxes) {
    let l = b.x, t = b.y, r = b.x + b.w, bt = b.y + b.h;
    if (b.clip) {
      l = Math.max(l, b.clip.x);
      t = Math.max(t, b.clip.y);
      r = Math.min(r, b.clip.x + b.clip.w);
      bt = Math.min(bt, b.clip.y + b.clip.h);
    }
    l = Math.max(l, island.x);
    t = Math.max(t, island.y);
    r = Math.min(r, island.x + island.w);
    bt = Math.min(bt, island.y + island.h);
    if (r - l < 1 || bt - t < 1) continue;
    const radius = Math.min(b.r, (r - l) / 2, (bt - t) / 2);
    out.push([q(l - island.x), q(t - island.y), q(r - l), q(bt - t), q(radius)]);
  }
  return out;
}

export class CapsuleLayer {
  private on = false;
  private backdrop: IslandBackdrop = "none";
  private sent = "";
  private pending = 0;
  private scrollTimer = 0;
  private scrolling = false;
  private overLog = false;
  /** The chat log's box (island coordinates) at the last measure, for the pointer test. */
  private logBox: { x: number; y: number; w: number; h: number } | null = null;
  private size = { w: 0, h: 0 };
  private queued = false;
  /** CI's capsule-cost trial only (main.ts capsTrial). */
  trial: "off" | "noregion" | null = null;

  private readonly islandEl: HTMLElement;

  constructor(islandEl: HTMLElement, contentEl: HTMLElement) {
    this.islandEl = islandEl;
    // A scroll never bubbles: caught on the way down. Passive: nothing waits on it.
    contentEl.addEventListener("scroll", () => this.scrolled(), { capture: true, passive: true });
    contentEl.addEventListener("capsules-changed", () => this.refresh());
  }

  /** The body's data-backdrop (the CSS) and what the region does with it. */
  setBackdrop(value: unknown) {
    const b = parseBackdrop(value);
    if (document.body.dataset.backdrop !== b) document.body.dataset.backdrop = b;
    if (b === this.backdrop) return;
    this.backdrop = b;
    this.sent = "";
    this.refresh();
  }

  /**
   * Called from the island's frame: `open` when a capsule view is open and
   * the shape has settled. Turning on waits for the content's fade-in, so the
   * panel never vanishes before the capsules are there.
   */
  update(open: boolean, w: number, h: number) {
    this.size = { w, h };
    if (this.trial === "off") open = false;
    if (open === this.on) return;
    this.on = open;
    window.clearTimeout(this.pending);
    if (open) {
      this.pending = window.setTimeout(() => {
        this.islandEl.classList.add("caps");
        this.refresh();
      }, CAPS_AFTER_MS);
    } else {
      // Folding or leaving: the panel is back at once, the region whole again.
      this.islandEl.classList.remove("caps");
      this.send([]);
    }
  }

  /** The pointer (island coordinates) from the cursor poll: over the log, the log is whole. */
  pointer(x: number, y: number) {
    const b = this.logBox;
    const over = !!b && this.on && x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h;
    if (over === this.overLog) return;
    this.overLog = over;
    this.refresh();
  }

  /** Measure again (coalesced to one per frame). */
  refresh() {
    if (this.queued) return;
    this.queued = true;
    requestAnimationFrame(() => {
      this.queued = false;
      this.measure();
    });
  }
  private scrolled() {
    if (!this.on) return;
    if (!this.scrolling) {
      this.scrolling = true;
      this.measure();
    }
    window.clearTimeout(this.scrollTimer);
    this.scrollTimer = window.setTimeout(() => {
      this.scrolling = false;
      this.measure();
    }, SCROLL_SETTLE_MS);
  }

  private measure() {
    if (!this.on || !this.islandEl.classList.contains("caps") || this.backdrop !== "none") {
      this.logBox = null;
      if (!this.on || this.backdrop !== "none") this.send([]);
      return;
    }
    const ir = this.islandEl.getBoundingClientRect();
    const island = { x: ir.left, y: ir.top, w: ir.width, h: ir.height };
    const log = this.islandEl.querySelector<HTMLElement>(".view.on .chat-log");
    const lr = log?.getBoundingClientRect();
    const logRect = lr && lr.height > 0 ? { x: lr.left, y: lr.top, w: lr.width, h: lr.height } : null;
    this.logBox = logRect ? { x: logRect.x - island.x, y: logRect.y - island.y, w: logRect.w, h: logRect.h } : null;
    const whole = !!logRect && (this.overLog || this.scrolling);
    const boxes: Parameters<typeof measureParts>[1] = [];
    if (whole && logRect) boxes.push({ ...logRect, r: 18 });
    for (const el of this.islandEl.querySelectorAll<HTMLElement>(CAPSULE_SELECTOR)) {
      const inLog = !!log && log.contains(el);
      if (whole && inLog) continue;
      const r = el.getBoundingClientRect();
      if (r.width < 1 || r.height < 1) continue;
      const radius = parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0;
      boxes.push({ x: r.left, y: r.top, w: r.width, h: r.height, r: radius, clip: inLog ? logRect : null });
    }
    this.send(measureParts(island, boxes));
  }

  private send(parts: Part[]) {
    if (this.trial === "noregion") parts = [];
    const key = parts.length ? `${this.size.w}x${this.size.h}:${parts.join(";")}` : "";
    if (key === this.sent) return;
    this.sent = key;
    void Bridge.setIslandParts(this.size.w, this.size.h, parts);
  }
}

/** The content fades in over 200 ms after the shape settles (island.ts morph): then the capsules. */
const CAPS_AFTER_MS = 200;
/** A scroll that has stopped this long goes back to the capsules alone. */
const SCROLL_SETTLE_MS = 160;

/** The body says which look he wears: the accent follows it (tokens.css). */
export function setLookAccent(look: string) {
  if (document.body.dataset.look !== look) document.body.dataset.look = look;
}

/** Only for the State import's side: the capsule views are the open ones listed above. */
export function isCapsuleView(): boolean {
  return State.mode === "expanded" && CAPSULE_VIEWS.has(State.view);
}
