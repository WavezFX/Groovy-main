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

/**
 * The views drawn as capsules: every open view but the two drawn on a canvas
 * (his greeting, the hatching) and the wardrobe, which keep the panel.
 * The owner's photos (Dec 2026): a tile's card (Claude Code, "overview"), the
 * drop panel and the reminders/approvals had the old black panel behind them.
 */
export const CAPSULE_VIEWS: ReadonlySet<IslandViewName> = new Set<IslandViewName>([
  "prompt", "home", "settings", "overview", "empty", "approval", "question", "error", "finished",
  "confused", "upload", "uploading", "choose", "mail", "notify", "searching", "result", "note", "recap",
]);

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
  ".view.on .grow-panel",
  ".view.on .qs-row",
  ".view.on .qs-foot",
  ".view.on .drop-card",
  // A view's one card (a tile's card, a reminder, an approval): one capsule.
  ".view.on:not(.qs-view):not(.chat-view) > .card",
  ".view.on .notify-card",
  ".view.on .detail-card",
  // The shared tooltip (views/tip.ts) while it shows.
  ".cap-tip.on",
  // The live badge (dictation, a call) sits in the top bar's corner.
  "#live.badge:not([hidden])",
].join(", ");

/** One capsule: x, y, width, height, corner radius, from the island's top-left (CSS px). */
export type Part = [number, number, number, number, number];

/** Rounded to the half pixel: small layout noise never sends a new region. */
const q = (v: number) => Math.round(v * 2) / 2;

type Box = { x: number; y: number; w: number; h: number };

/**
 * The capsules' rectangles inside `island`, from their boxes (pure, for the
 * tests): cut to the island and to `clip` (the chat log, for the messages
 * scrolled partly out of it), empty ones dropped. A box that is moving
 * (`to`: where its animation ends) covers both ends and the way between,
 * so the region is set once when a move starts and once when it ends, and
 * nothing is cut on the way.
 */
export function measureParts(
  island: Box,
  boxes: (Box & { r: number; clip?: Box | null; to?: Box | null })[],
): Part[] {
  const out: Part[] = [];
  for (const b of boxes) {
    let l = b.x, t = b.y, r = b.x + b.w, bt = b.y + b.h;
    if (b.to) {
      l = Math.min(l, b.to.x);
      t = Math.min(t, b.to.y);
      r = Math.max(r, b.to.x + b.to.w);
      bt = Math.max(bt, b.to.y + b.to.h);
    }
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

/**
 * Where a box ends up once its own transform is gone (a slide, a capsule's
 * entry): its box less the transform's translation, unscaled about its centre.
 * Null when it has none.
 */
export function restingBox(box: Box, transform: string): Box | null {
  if (!transform || transform === "none") return null;
  const m = /matrix\(([^)]+)\)/.exec(transform);
  if (!m) return null;
  const [a, b, c, d, e, f] = m[1].split(",").map(Number);
  if (![a, b, c, d, e, f].every(Number.isFinite)) return null;
  const sx = Math.hypot(a, b) || 1;
  const sy = Math.hypot(c, d) || 1;
  if (Math.abs(e) < 0.5 && Math.abs(f) < 0.5 && Math.abs(sx - 1) < 0.01 && Math.abs(sy - 1) < 0.01) return null;
  const w = box.w / sx;
  const h = box.h / sy;
  const cx = box.x + box.w / 2 - e;
  const cy = box.y + box.h / 2 - f;
  return { x: cx - w / 2, y: cy - h / 2, w, h };
}

/**
 * The open sequence, decided in one place (pure, for the tests): capsules are
 * on from the very first frame a capsule view opens (no panel first, no wait
 * for the shape), off at once when the island folds; while the shape moves
 * the region is set once (for where it is going) and once when it settles.
 */
export function capsPlan(prev: { on: boolean; settling: boolean }, now: { open: boolean; settling: boolean }): { on: boolean; measure: boolean } {
  if (!now.open) return { on: false, measure: false };
  if (!prev.on) return { on: true, measure: true };
  // Settled now: once more, where everything has come to rest.
  return { on: true, measure: prev.settling && !now.settling };
}

export class CapsuleLayer {
  private on = false;
  private settling = false;
  private backdrop: IslandBackdrop = "none";
  private sent = "";
  private scrollTimer = 0;
  private scrolling = false;
  private overLog = false;
  /** The chat log's box (island coordinates) at the last measure, for the pointer test. */
  private logBox: { x: number; y: number; w: number; h: number } | null = null;
  private size = { w: 0, h: 0 };
  private queued = false;
  /** Animations a measure is waiting on, so it measures once more when they end. */
  private waiting = false;
  private holdTimer = 0;
  private waitUntil = 0;
  private waitTimer = 0;
  /** The view the capsules last came in for (their entry is staggered once per view). */
  private entered: Element | null = null;

  private readonly islandEl: HTMLElement;
  /** Where the island is heading (window coordinates): the region is measured against it. */
  private readonly target: () => Box;

  constructor(islandEl: HTMLElement, contentEl: HTMLElement, target?: () => Box) {
    this.islandEl = islandEl;
    this.target = target ?? (() => {
      const r = islandEl.getBoundingClientRect();
      return { x: r.left, y: r.top, w: r.width, h: r.height };
    });
    // A scroll never bubbles: caught on the way down. Passive: nothing waits on it.
    contentEl.addEventListener("scroll", () => this.scrolled(), { capture: true, passive: true });
    contentEl.addEventListener("capsules-changed", () => this.refresh());
  }

  /** Capsule mode is on: the panel is transparent and the region is the capsules. */
  get active(): boolean {
    return this.on && this.backdrop === "none";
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
   * Called from the island's frame: `open` when a capsule view is open.
   * On from the first frame (the owner's photos: the old panel showed for
   * about a second first); the region is measured now, against where the
   * island is going, and once more when the shape settles.
   */
  update(open: boolean, settling: boolean, w: number, h: number, folding = false) {
    if (this.holdTimer) {
      if (!open) return;
      // Opened again while the capsules were fading out: they stay.
      window.clearTimeout(this.holdTimer);
      this.holdTimer = 0;
      this.on = false;
    }
    this.size = { w, h };
    const plan = capsPlan({ on: this.on, settling: this.settling }, { open, settling });
    const was = this.on;
    this.on = plan.on;
    this.settling = settling;
    if (plan.on && !was) {
      this.islandEl.classList.add("caps");
      this.enter();
      // Now, in this frame: the first frame painted is already the capsules.
      this.measure();
    } else if (!plan.on && was) {
      if (folding && this.backdrop === "none") {
        // Folding: the capsules fade out where they are (window and region
        // kept, nothing behind them), then the folded island is there. No
        // panel at the open size on the way (it was a dark flash as it closed).
        this.holdTimer = window.setTimeout(() => {
          this.holdTimer = 0;
          this.release();
          this.onReleased?.();
        }, FADE_OUT_MS);
        return;
      }
      this.release();
    } else if (plan.measure) {
      this.refresh();
    }
  }

  /** The capsules are fading out as the island folds: its shape and region wait. */
  get holding(): boolean {
    return this.holdTimer !== 0;
  }

  /** Told when a fold's fade-out is over and the island can take its folded shape. */
  onReleased: (() => void) | null = null;

  private release() {
    this.islandEl.classList.remove("caps");
    this.entered = null;
    this.send([]);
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
    if (this.on) this.enter();
    if (this.queued) return;
    this.queued = true;
    requestAnimationFrame(() => {
      this.queued = false;
      this.measure();
    });
  }

  /**
   * The capsules of a view that has just come on come in one after another
   * (20 ms apart, the motion tokens' fade and a short rise: opacity and
   * transform only), once per view; nothing at rest, none with reduced motion.
   */
  private enter() {
    const view = this.islandEl.querySelector(".view.on");
    if (!view || view === this.entered) return;
    this.entered = view;
    const all = [this.islandEl.querySelector(".top-cap"), ...view.querySelectorAll<HTMLElement>(ENTER_SELECTOR)].filter((e): e is HTMLElement => !!e);
    all.forEach((el, i) => el.style.setProperty("--cap-i", String(Math.min(i, ENTER_MAX))));
    view.classList.remove("cap-enter");
    void (view as HTMLElement).offsetWidth;
    view.classList.add("cap-enter");
    const done = () => view.classList.remove("cap-enter");
    window.setTimeout(done, ENTER_MS + ENTER_MAX * ENTER_STEP_MS + 60);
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
    const island = this.target();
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
      const cs = getComputedStyle(el);
      if (cs.visibility === "hidden") continue;
      const radius = parseFloat(cs.borderTopLeftRadius) || 0;
      const box = { x: r.left, y: r.top, w: r.width, h: r.height };
      boxes.push({ ...box, r: radius, clip: inLog ? logRect : null, to: restingBox(box, cs.transform) });
    }
    this.send(measureParts(island, boxes));
    this.afterAnimations();
  }

  /**
   * Something in the island is still moving (a tile sliding aside, a card
   * growing, the capsules coming in): measure once more when it has all
   * ended, not on every frame. Endless animations (the typing dots) don't count.
   */
  private afterAnimations() {
    if (typeof this.islandEl.getAnimations !== "function") return;
    let left = 0;
    for (const a of this.islandEl.getAnimations({ subtree: true })) {
      if (a.playState !== "running") continue;
      const t = a.effect?.getComputedTiming();
      if (!t || t.iterations === Infinity) continue;
      const end = Number(t.endTime ?? 0) - Number(t.localTime ?? 0);
      if (Number.isFinite(end)) left = Math.max(left, end / Math.abs(a.playbackRate || 1));
    }
    if (left <= 0) return;
    // One timer for the latest end (a paused or removed animation never holds it up).
    const due = performance.now() + Math.min(left, AFTER_MAX_MS) + 20;
    if (this.waiting && due <= this.waitUntil) return;
    window.clearTimeout(this.waitTimer);
    this.waiting = true;
    this.waitUntil = due;
    this.waitTimer = window.setTimeout(() => {
      this.waiting = false;
      this.refresh();
    }, due - performance.now());
  }

  private send(parts: Part[]) {
    const key = parts.length ? `${this.size.w}x${this.size.h}:${parts.join(";")}` : "";
    if (key === this.sent) return;
    this.sent = key;
    // In a plain browser (npm run dev, scripts/capsule-screens.mjs) the last region is readable.
    const dev = (window as unknown as { groovy?: { lastParts?: Part[] } }).groovy;
    if (dev) dev.lastParts = parts;
    void Bridge.setIslandParts(this.size.w, this.size.h, parts);
  }
}

/** The content's fade out as the island folds (island.ts: 120 ms on the pill, 200 ms on Classic). */
export const FADE_OUT_MS = 200;
/** The longest wait for things to stop moving before the region is measured again. */
const AFTER_MAX_MS = 1500;
/** A scroll that has stopped this long goes back to the capsules alone. */
const SCROLL_SETTLE_MS = 160;
/** The capsules that come in one after another (in the order they are in the page). */
const ENTER_SELECTOR = ".cap, .home-next, .home-cell, .home-dots, .grow-panel, .qs-row, .qs-foot, .drop-card, .detail-card, .bubble, .reply, .chat-bar, .notify-card, :scope:not(.qs-view):not(.chat-view) > .card";
/** 20 ms apart (the brief), at most 12 steps: the last one starts 240 ms in. */
export const ENTER_STEP_MS = 20;
const ENTER_MAX = 12;
/** --d-fast in tokens.css. */
const ENTER_MS = 140;

/** The body says which look he wears: the accent follows it (tokens.css). */
export function setLookAccent(look: string) {
  if (document.body.dataset.look !== look) document.body.dataset.look = look;
}

/** Only for the State import's side: the capsule views are the open ones listed above. */
export function isCapsuleView(): boolean {
  return State.mode === "expanded" && CAPSULE_VIEWS.has(State.view);
}
