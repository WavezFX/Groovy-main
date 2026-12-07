// The owner's island choices (Dec 2026): how far down the open island may
// reach (Settings → Island → Island depth), and the little Groovys in the
// closed island's corner: one per running task, one per look. Pure, so the
// tests read it without a page.

import type { AgentTask } from "./state";
import type { BotEmoteName, BotStateName } from "./layout";
import type { EyeShape } from "../mochi/engine";
import { N_ } from "../i18n/i18n";

// ── Island depth ─────────────────────────────────────────────────────────────

export type IslandDepth = "compact" | "normal" | "tall";
export const DEPTHS: readonly IslandDepth[] = ["compact", "normal", "tall"];

export function parseDepth(v: unknown): IslandDepth {
  return v === "compact" || v === "tall" ? v : "normal";
}

/** The usual open island's tallest view (a grown tile): "Normal". */
export const NORMAL_MAX_H = 300;
/**
 * The chat grows past the other views (capsules, Dec 2026: its log was a
 * 120 px keyhole): this tall at most with each depth ("Tall" keeps growing
 * with the conversation up to its own cap).
 */
export const CHAT_MAX_H: Record<IslandDepth, number> = { compact: 300, normal: 360, tall: 640 };

// ── Backdrop (capsules, Dec 2026) ────────────────────────────────────────────

/**
 * What sits behind the open island's capsules (Settings → Island → Backdrop):
 * "none", the floating capsules alone (everyone's default); "soft", a very
 * faint shared glass; "solid", the black panel of before.
 */
export type IslandBackdrop = "none" | "soft" | "solid";
export const BACKDROPS: readonly IslandBackdrop[] = ["none", "soft", "solid"];
export const BACKDROP_LABELS: Record<IslandBackdrop, string> = { none: N_("None"), soft: N_("Soft"), solid: N_("Solid") };
/** The faint glass behind the capsules with "Soft". */
export const SOFT_BACKDROP_A = 0.28;

/** Anything unknown (an older file has none) is "none", the new default. */
export function parseBackdrop(v: unknown): IslandBackdrop {
  return v === "soft" || v === "solid" ? v : "none";
}
/** "Compact": the tiles' own height and a little, so nothing is cut. */
export const COMPACT_MAX_H = 264;
/** "Tall" never goes past this share of the screen (Rust's window ceiling is 60 %). */
export const TALL_SHARE = 0.5;
/** …nor past this, on the largest screens. */
export const TALL_CEILING = 640;

/**
 * The tallest the open island may be with `depth`, on a screen `screenH` CSS
 * pixels high (the screen the island is on, DPI already applied by the page).
 */
export function maxIslandHeight(depth: IslandDepth, screenH: number): number {
  const screen = Number.isFinite(screenH) && screenH > 0 ? screenH : 1080;
  // Never past 60 % of a small screen, whatever the choice.
  const roof = Math.max(COMPACT_MAX_H, Math.floor(screen * 0.6));
  switch (depth) {
    case "compact":
      return Math.min(COMPACT_MAX_H, roof);
    case "normal":
      return Math.min(NORMAL_MAX_H, roof);
    case "tall":
      return Math.min(roof, TALL_CEILING, Math.max(NORMAL_MAX_H, Math.floor(screen * TALL_SHARE)));
  }
}

/**
 * The height an open view gets: its own, cut to the cap. With "Tall" the
 * views that scroll use the extra room: the chat keeps growing with the
 * conversation (`messages`), and a grown tile takes all of it.
 */
export function viewHeight(natural: number, cap: number, depth: IslandDepth, grow: { chat?: number; grownTile?: boolean } = {}): number {
  let h = natural;
  // The chat grows with the conversation up to `cap` (the caller's maxChatHeight).
  if (grow.chat !== undefined) h = chatHeight(grow.chat);
  if (depth === "tall" && grow.grownTile) h = cap;
  return Math.max(0, Math.min(h, cap));
}

/** The tallest the open chat may be with `depth` on a screen `screenH` CSS pixels high. */
export function maxChatHeight(depth: IslandDepth, screenH: number): number {
  if (depth === "tall") return maxIslandHeight("tall", screenH);
  const screen = Number.isFinite(screenH) && screenH > 0 ? screenH : 1080;
  return Math.min(CHAT_MAX_H[depth], Math.max(COMPACT_MAX_H, Math.floor(screen * 0.6)));
}

/** The open chat's height for `messages` turns: an empty chat 240, then 40 a message. */
export function chatHeight(messages: number): number {
  return 240 + Math.max(0, messages) * 40;
}

// ── Little Groovys ───────────────────────────────────────────────────────────

export interface MiniPrefs {
  tasks: boolean;
  looks: boolean;
  /** They look around by themselves (on by default; docs/ui/island/MINIS_ALIVE.md). */
  alive: boolean;
}

export function parseMiniPrefs(v: unknown): MiniPrefs {
  const o = (v && typeof v === "object" ? v : {}) as Partial<MiniPrefs>;
  return { tasks: o.tasks !== false, looks: o.looks === true, alive: o.alive !== false };
}

/** At most this many cells in the corner (3 × 2); the last one becomes "+N" when there are more. */
export const MINI_CAP = 6;

export type MiniLook = "night" | "ember" | "frost";
/** Each look's own colour: its glowing iris (mochi/skins.ts). */
export const LOOK_COLORS: Record<MiniLook, string> = { night: "#46EB78", ember: "#FF6E28", frost: "#3CA0FF" };
const LOOK_NAMES: Record<MiniLook, string> = { night: N_("Night"), ember: N_("Ember"), frost: N_("Frost") };

export interface MiniItem {
  /** Stable across frames: "task:<id>", "live:<kind>" or "look:<look>". */
  key: string;
  kind: "task" | "live" | "look";
  /** The task's own name, or an English key read with t(). */
  name: string;
  /** Whether `name` is an English key to translate. */
  nameKey: boolean;
  /** An English key read with t(), e.g. "Working…". Empty for none. */
  detail: string;
  color: string;
  state: BotStateName;
  emote?: BotEmoteName | null;
  miniEye?: EyeShape | null;
  /** The task it opens. */
  taskId?: string;
  look?: MiniLook;
}

/** What the island is doing besides agents: each one shows as a mini of its own. */
export interface LiveActivity {
  call: boolean;
  dictating: boolean;
  recording: boolean;
  uploading: boolean;
  /** The offline brain (or a voice) is downloading. */
  downloading: boolean;
  /** A reminder (a timer) came due. */
  reminder: boolean;
  /** A break reminder is on show. */
  breakDue: boolean;
}

export const NO_ACTIVITY: LiveActivity = { call: false, dictating: false, recording: false, uploading: false, downloading: false, reminder: false, breakDue: false };

const LIVE: { id: keyof LiveActivity; name: string; color: string; state: BotStateName }[] = [
  { id: "call", name: N_("Call"), color: "#34C759", state: "working" },
  { id: "recording", name: N_("Recording"), color: "#FF453A", state: "working" },
  { id: "dictating", name: N_("Dictation"), color: "#5AC8FA", state: "thinking" },
  { id: "uploading", name: N_("Uploading"), color: "#BF5AF2", state: "working" },
  { id: "downloading", name: N_("Downloading"), color: "#64D2FF", state: "working" },
  { id: "reminder", name: N_("Reminder"), color: "#FFD60A", state: "question" },
  { id: "breakDue", name: N_("Reminder"), color: "#FFD60A", state: "question" },
];

/** A task is running unless it is a service's pill sitting idle. */
export function isRunning(task: AgentTask): boolean {
  return !task.isIntegration || task.state !== "idle";
}

/** The English key for a task's state, shown under its name on hover. */
export function stateLine(state: BotStateName): string {
  switch (state) {
    case "approval":
    case "question":
      return N_("Needs you");
    case "finished":
      return N_("Done");
    case "error":
    case "ratelimit":
      return N_("Error");
    case "thinking":
      return N_("Thinking…");
    case "idle":
    case "sleeping":
      return "";
    default:
      return N_("Working…");
  }
}

/** Every mini the corner could show, in order: what needs you first, then tasks, live activity, looks. */
export function miniItems(tasks: AgentTask[], live: LiveActivity, prefs: MiniPrefs, wearing: MiniLook): MiniItem[] {
  const out: MiniItem[] = [];
  if (prefs.tasks) {
    const running = tasks.filter(isRunning);
    const urgent = (t: AgentTask) => (t.state === "approval" || t.state === "question" ? 0 : t.state === "error" ? 1 : 2);
    running.sort((a, b) => urgent(a) - urgent(b));
    for (const t of running) {
      out.push({ key: `task:${t.id}`, kind: "task", name: t.name, nameKey: false, detail: stateLine(t.state), color: t.color, state: t.state, emote: t.emote ?? null, miniEye: t.miniEye ?? null, taskId: t.id });
    }
    const seen = new Set<string>();
    for (const a of LIVE) {
      if (!live[a.id] || seen.has(a.name)) continue;
      seen.add(a.name);
      out.push({ key: `live:${a.id}`, kind: "live", name: a.name, nameKey: true, detail: "", color: a.color, state: a.state });
    }
  }
  if (prefs.looks) {
    for (const look of ["night", "ember", "frost"] as const) {
      out.push({ key: `look:${look}`, kind: "look", name: LOOK_NAMES[look], nameKey: true, detail: look === wearing ? N_("Wearing") : "", color: LOOK_COLORS[look], state: "idle", look });
    }
  }
  return out;
}

/** The cells shown: all of them when they fit, else the first `cap - 1` and a "+N". */
export function capMinis<T>(items: T[], cap = MINI_CAP): { shown: T[]; more: number } {
  if (items.length <= cap) return { shown: items, more: 0 };
  const keep = Math.max(0, cap - 1);
  return { shown: items.slice(0, keep), more: items.length - keep };
}
