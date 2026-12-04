// The Skills Manager, as the Control Centre sees it (src-tauri/src/skills).

import { invoke } from "@tauri-apps/api/core";

const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function callOrThrow<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!IS_TAURI) throw new Error("not running inside Groovy");
  return invoke<T>(cmd, args);
}

export type Scope = "project" | "global";

export interface SkillsStatus {
  nodeVersion: string | null;
  nodeOk: boolean;
  nodeMin: string;
  cliVersion: string;
  /** [cli id, display name] */
  agents: [string, string][];
  platform: "windows" | "linux";
  /** Windows Package Manager is there. */
  winget: boolean;
}

export interface InstalledSkill {
  name: string;
  path: string;
  scope: Scope;
  agents: string[];
  source: string | null;
  sourceUrl: string | null;
  sourceType: string | null;
  description: string;
  skillMd: string | null;
  edited: boolean;
  allowedTools: string[];
  /** The description was taken from the SKILL.md's text (it has none of its own). */
  descriptionGuessed?: boolean;
  scripts?: string[];
  /** When it was added or last updated (ms). */
  updatedAt?: number | null;
}

export interface Candidate {
  id: string;
  name: string;
  source: string;
  installs: number;
}

export interface Frontmatter {
  name: string | null;
  description: string | null;
  allowedTools: string[];
}

export interface Preview {
  source: string;
  skill: string;
  url: string;
  content: string;
  frontmatter: Frontmatter;
  files: string[];
  scripts: string[];
  installs: number | null;
  token: string;
}

export interface InstallRec {
  source: string;
  skill: string;
  reason: string;
  confidence: number;
  installs: number;
}

export interface Recommendations {
  install: InstallRec[];
  remove: { skill: string; reason: string }[];
  keep: string[];
  by: "ai" | "rules" | "";
  at: number;
  problems: string[];
  dismissed: string[];
  canUndo: boolean;
  ai: boolean;
}

export interface ProjectProfile {
  name: string;
  path: string;
  manifests: string[];
  dependencies: string[];
  scripts: string[];
  languages: [string, number][];
  frameworks: string[];
  testFrameworks: string[];
  linters: string[];
  hasClaudeMd: boolean;
  hasAgentsMd: boolean;
  ci: string[];
  activeAreas: string[];
  hash: string;
}

export interface AddResult {
  name: string | null;
  status: "installed" | "skipped" | "failed";
  path: string | null;
  reason: string | null;
  error: string | null;
}

export interface UpdateReport {
  updated: string[];
  kept: string[];
  current?: string[];
  needsNode?: string[];
  failed?: [string, string][];
  output: string;
}

export type UpdateState = "current" | "available" | "unknown" | "gone" | "node" | "local" | "error";
export interface UpdateInfo { name: string; state: UpdateState; edited: boolean; detail: string | null }

/** What « Add from GitHub » found. */
export interface RepoScan { repo: string; reference: string; folder: string; skills: Preview[]; total: number }

export type SkillFilter = "all" | "github" | "mine" | "edited" | "updates";

/** The installed skills a search and a filter leave. */
export function filterSkills(list: InstalledSkill[], query: string, filter: SkillFilter, updates: Record<string, UpdateState> = {}): InstalledSkill[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return list.filter((s) => {
    const hay = `${s.name} ${s.description} ${s.source ?? ""}`.toLowerCase();
    if (!words.every((w) => hay.includes(w))) return false;
    switch (filter) {
      case "github": return s.sourceType === "github";
      case "mine": return !s.source;
      case "edited": return s.edited;
      case "updates": return updates[s.name] === "available" || updates[s.name] === "unknown";
      default: return true;
    }
  });
}

/** "owner/repo" from what was pasted, or null: only to check before asking Groovy. */
export function looksLikeRepo(text: string): boolean {
  const s = text.trim().replace(/^https?:\/\/(www\.)?github\.com\//, "").replace(/^github\.com\//, "").replace(/^git@github\.com:/, "");
  return /^[A-Za-z0-9-]+\/[A-Za-z0-9._-]+(\/.*)?$/.test(s);
}

/** "3 days ago", in the interface's language. */
export function ago(ms: number, now = Date.now(), locale?: string): string {
  const rtf = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  const s = Math.round((ms - now) / 1000);
  const abs = Math.abs(s);
  if (abs < 60) return rtf.format(0, "second");
  if (abs < 3600) return rtf.format(Math.round(s / 60), "minute");
  if (abs < 86400) return rtf.format(Math.round(s / 3600), "hour");
  if (abs < 86400 * 45) return rtf.format(Math.round(s / 86400), "day");
  if (abs < 86400 * 400) return rtf.format(Math.round(s / (86400 * 30)), "month");
  return rtf.format(Math.round(s / (86400 * 365)), "year");
}

/** What « Hey Groovy » asked to install or remove: the page confirms it. */
export interface VoiceConfirm {
  action: "install" | "remove";
  skill: string;
  source: string;
  project: string | null;
}

export const installId = (r: { source: string; skill: string }) => `install:${r.source}@${r.skill}`;
export const removeId = (skill: string) => `remove:${skill}`;

/** Recommendations still to show: not dismissed, not installed already. */
export function pending(recs: Recommendations, installed: InstalledSkill[]) {
  const have = new Set(installed.map((s) => s.name));
  return {
    install: recs.install.filter((r) => !recs.dismissed.includes(installId(r)) && !have.has(r.skill)),
    remove: recs.remove.filter((r) => !recs.dismissed.includes(removeId(r.skill)) && have.has(r.skill)),
  };
}

/** The warnings shown with a preview before installing. */
export function risks(p: Pick<Preview, "frontmatter" | "scripts">): { tools: string[]; scripts: string[] } {
  return { tools: p.frontmatter.allowedTools, scripts: p.scripts };
}

export const SkillsBridge = {
  status: () => callOrThrow<SkillsStatus>("skills_status"),
  /** What « Hey Groovy » asked to install or remove, once (skills/manage.rs). */
  takeConfirm: () => callOrThrow<VoiceConfirm | null>("skills_take_confirm").catch(() => null),
  installNode: (method: "winget" | "official") => callOrThrow<string>("skills_install_node", { method }),
  scanRepo: (input: string) => callOrThrow<RepoScan>("skills_scan_repo", { input }),
  checkUpdates: (project: string) => callOrThrow<UpdateInfo[]>("skills_check_updates", { project }),
  tokenPresent: () => callOrThrow<{ own: boolean; github: boolean }>("skills_token_present").catch(() => ({ own: false, github: false })),
  projects: () => callOrThrow<string[]>("skills_projects"),
  pickProject: () => callOrThrow<string | null>("skills_pick_project"),
  list: (project: string, scope: Scope = "project") => callOrThrow<InstalledSkill[]>("skills_list", { project, scope }),
  search: (query: string) => callOrThrow<Candidate[]>("skills_search", { query }),
  preview: (source: string, skill: string, installs?: number) => callOrThrow<Preview>("skills_preview", { source, skill, installs }),
  install: (request: { project: string; source: string; skills: string[]; agents: string[]; scope: Scope; tokens: string[] }) =>
    callOrThrow<AddResult[]>("skills_install", { request }),
  remove: (project: string, skills: string[], scope: Scope = "project") => callOrThrow<void>("skills_remove", { project, skills, scope }),
  update: (project: string, overwrite: string[] = [], skills?: string[]) => callOrThrow<UpdateReport>("skills_update", { project, overwrite, skills }),
  undo: (project: string) => callOrThrow<string>("skills_undo", { project }),
  init: (project: string, name: string) => callOrThrow<string>("skills_init", { project, name }),
  fork: (project: string, skill: string) => callOrThrow<string>("skills_fork", { project, skill }),
  read: (path: string, project?: string) => callOrThrow<string>("skills_read", { path, project }),
  save: (path: string, content: string, project?: string) => callOrThrow<void>("skills_save", { path, content, project }),
  analyze: (project: string) => callOrThrow<ProjectProfile>("skills_analyze", { project }),
  recommendations: (project: string, refresh = false) => callOrThrow<Recommendations>("skills_recommendations", { project, refresh }),
  dismiss: (project: string, id: string) => callOrThrow<void>("skills_dismiss", { project, id }),
};
