// Round 8 (FIXES_ROUND8.md items 3-4): the Creative apps tile's data — what
// creative.rs finds (installed apps, recent projects, exports being written or
// done) — and the pure rules the views follow. Nothing is watched while the
// tile isn't on screen: the compact tile asks at most every 20 s when it is
// drawn, the grown panel every 3 s while it is open and the window visible.

import { t } from "../i18n/i18n";

export const CREATIVE_COLOR = "#F97316";
export const COMPACT_EVERY_MS = 20_000;
export const GROWN_EVERY_MS = 3_000;

export interface CreativeApp { id: string; name: string; installed: boolean; allows: string; projects: boolean }
export interface CreativeItem { app: string; path: string; name: string; at: number; size: number; writing: boolean }
export interface CreativeState { apps: CreativeApp[]; projects: CreativeItem[]; exports: CreativeItem[]; listPath: string }

export const EMPTY_CREATIVE: CreativeState = { apps: [], projects: [], exports: [], listPath: "" };

/** Untrusted data from Rust → a state; anything malformed is dropped. */
export function parseCreative(raw: unknown): CreativeState {
  const o = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const str = (v: unknown, n = 300) => (typeof v === "string" ? v.slice(0, n) : "");
  const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) && v >= 0 ? v : 0);
  const list = (v: unknown) => (Array.isArray(v) ? v.filter((x) => x && typeof x === "object") as Record<string, unknown>[] : []);
  const items = (v: unknown) => list(v).slice(0, 8).map((r) => ({
    app: str(r.app, 40), path: str(r.path, 1000), name: str(r.name, 200), at: num(r.at), size: num(r.size), writing: r.writing === true,
  })).filter((i) => i.path !== "" && i.name !== "");
  return {
    apps: list(o.apps).slice(0, 40).map((r) => ({ id: str(r.id, 40), name: str(r.name, 60), installed: r.installed === true, allows: str(r.allows), projects: r.projects === true })).filter((a) => a.id !== "" && a.name !== ""),
    projects: items(o.projects),
    exports: items(o.exports),
    listPath: str(o.listPath, 1000),
  };
}

/** The store the tile and its grown panel read. */
export const Creative = {
  state: EMPTY_CREATIVE as CreativeState,
  loaded: false,
  set(raw: unknown) {
    this.state = parseCreative(raw);
    this.loaded = true;
  },
};

export function appName(s: CreativeState, id: string): string {
  return s.apps.find((a) => a.id === id)?.name ?? "";
}

/** "3 min ago" from Unix seconds. */
export function ago(at: number, now = Date.now() / 1000): string {
  const m = Math.max(0, Math.floor((now - at) / 60));
  if (m < 1) return t("just now");
  if (m < 60) return t("{n} min ago", { n: m });
  if (m < 2880) return t("{n} h ago", { n: Math.floor(m / 60) });
  return t("{n} days ago", { n: Math.floor(m / 1440) });
}

/** The compact tile: what's being written, else the last export, else the apps found. */
export function creativeFace(s: CreativeState, loaded: boolean, now = Date.now() / 1000): { title: string; sub: string } {
  const title = t("Creative apps");
  if (!loaded) return { title, sub: "…" };
  const installed = s.apps.filter((a) => a.installed);
  if (!installed.length) return { title, sub: t("No creative apps found") };
  const writing = s.exports.find((e) => e.writing);
  if (writing) return { title, sub: t("Rendering {name}…", { name: writing.name }) };
  const last = s.exports[0];
  if (last) return { title, sub: `${last.name} · ${ago(last.at, now)}` };
  return { title, sub: installed.slice(0, 3).map((a) => a.name).join(", ") };
}
