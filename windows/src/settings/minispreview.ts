// Settings → Island → Little Groovys: a preview of the closed island's corner,
// beside the two switches, so a switch always shows what it does (the owner,
// Dec 2026: "can't really be toggled, can't even see them"). With Looks on it
// shows the three look minis as the island draws them; with Tasks on it says
// that task minis come while something runs (with nothing running the corner
// is rightly empty). With "Let them look around" on, the preview's minis look
// around as the island's do (the same shared scheduler, short bursts); off,
// they are drawn once per change, then still: no frames at rest.
import { h } from "../views/dom";
import { t, N_ } from "../i18n/i18n";
import { miniItems, NO_ACTIVITY, parseMiniPrefs, type MiniLook } from "../core/islandprefs";
import { armMiniLife, createMiniBot, miniBotsMoving, onMiniRedraw, pruneMiniBots, setMiniLife, tickMiniBots } from "../mochi/minibots";

export const PREVIEW_STRINGS = {
  label: N_("The closed island's corner"),
  tasksHint: N_("Task minis appear while something runs."),
  empty: N_("Nothing shows in the corner."),
};

/** What the corner shows for these choices, with nothing running: the looks' minis. */
export function previewMinis(prefs: unknown, wearing: MiniLook) {
  return miniItems([], NO_ACTIVITY, parseMiniPrefs(prefs), wearing);
}

/** The hint under the preview for these choices. */
export function previewHint(prefs: unknown): string {
  const p = parseMiniPrefs(prefs);
  if (p.tasks) return PREVIEW_STRINGS.tasksHint;
  return p.looks ? "" : PREVIEW_STRINGS.empty;
}

// Hidden, the turns stop at the next one; shown again, they start over.
let listening = false;

let ticking = false;
/** Steps the preview's minis until they settle, then stops (one short burst per change or turn). */
function settle() {
  if (ticking) return;
  if (typeof document !== "undefined" && document.visibilityState === "hidden") return;
  ticking = true;
  let last = performance.now();
  const step = (now: number) => {
    tickMiniBots(Math.min(0.05, (now - last) / 1000));
    last = now;
    if (miniBotsMoving()) requestAnimationFrame(step);
    else ticking = false;
  };
  requestAnimationFrame(step);
}

/** The preview: a slice of the closed island with its corner, and the hint. */
export function minisPreview(prefs: unknown, wearing: MiniLook): HTMLElement {
  const items = previewMinis(prefs, wearing);
  const alive = parseMiniPrefs(prefs).alive;
  const corner = h("div", { class: "hub-i-corner-minis" });
  for (const m of items) {
    corner.append(createMiniBot({ id: `preview:${m.key}`, color: m.color, state: m.state, look: m.look }, 13, undefined, true, alive));
  }
  // The minis' turns draw through settle(); they move only while this
  // preview is on the page and the window is shown.
  onMiniRedraw(settle);
  if (!listening && typeof document !== "undefined") {
    listening = true;
    document.addEventListener("visibilitychange", armMiniLife);
  }
  setMiniLife(() => alive && corner.isConnected && (typeof document === "undefined" || document.visibilityState === "visible"));
  const hint = previewHint(prefs);
  const el = h("div", { class: "hub-i-minis-preview", role: "img", "aria-label": t(PREVIEW_STRINGS.label) },
    h("div", { class: "hub-i-corner", "data-count": String(items.length) }, corner),
    hint ? h("span", { class: "hub-b-detail", text: t(hint) }) : null,
  );
  // Drawn once it is on the page, then still.
  requestAnimationFrame(() => {
    pruneMiniBots();
    settle();
  });
  return el;
}
