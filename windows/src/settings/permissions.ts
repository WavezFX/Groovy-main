// Settings → Permissions (also a tab of Settings → Skills): what Groovy may do
// on this computer when asked (tools.rs), grouped, each with what it allows,
// who uses it, and a clear three-way choice: Allowed / Ask every time / Off.
// Below: what installed skills let coding agents do without asking, and the
// log of everything the tools did, were asked, or were refused.
// Loaded only when one of the two pages opens.

import { showError } from "../views/toast";
import { Bridge, type ToolInfo, type ToolLogEntry, type ToolPermission } from "../core/bridge";
import type { InstalledSkill } from "../core/skills";
import { clear, h } from "../views/dom";
import { N_, t } from "../i18n/i18n";
import { button, card, divider, emptyState, label } from "../hub/ui";

export const CHOICES: [ToolPermission, string][] = [
  ["allow", N_("Allowed")],
  ["ask", N_("Ask every time")],
  ["deny", N_("Off")],
];

/** The groups, in order; a tool not listed lands in "Other". */
export const GROUPS: [string, string[]][] = [
  [N_("Web and browser"), ["open_url", "web_search", "browser", "browser_click"]],
  [N_("Apps and windows"), ["open_app", "close_app", "windows", "type_text"]],
  [N_("Files and folders"), ["open_folder", "recent_files", "search_files"]],
  [N_("Sound and music"), ["sound", "spotify_play", "discord"]],
  [N_("Your information"), ["reminders", "mail", "system_status", "clipboard", "set_clipboard"]],
  [N_("Windows settings"), ["system_settings"]],
];

/** Who uses each tool, besides the chat and « Hey Groovy » (which use them all). */
const USES: Record<string, string> = {
  browser: N_("Your browser"),
  browser_click: N_("Your browser"),
  spotify_play: "Spotify",
  discord: "Discord",
  mail: N_("Your mail accounts"),
  reminders: N_("Reminders"),
  system_settings: N_("Windows Settings"),
};

/** The tools grouped as shown (any unknown ones in "Other"). */
export function grouped(tools: ToolInfo[]): [string, ToolInfo[]][] {
  const known = new Set(GROUPS.flatMap(([, ids]) => ids));
  const out: [string, ToolInfo[]][] = GROUPS.map(([g, ids]) => [g, ids.map((id) => tools.find((x) => x.id === id)).filter((x): x is ToolInfo => !!x)]);
  const other = tools.filter((x) => !known.has(x.id));
  if (other.length) out.push([N_("Other"), other]);
  return out.filter(([, list]) => list.length > 0);
}

/** "12 allowed · 7 ask every time · 1 off" */
export function summary(tools: ToolInfo[]): Record<ToolPermission, number> {
  const n: Record<ToolPermission, number> = { allow: 0, ask: 0, deny: 0 };
  for (const x of tools) n[x.permission]++;
  return n;
}

/** What coding agents may do without asking, because of installed skills:
 * each allowed tool, in plain words, with the skills that allow it. */
export function agentTools(skills: InstalledSkill[]): { tool: string; plain: string; skills: string[] }[] {
  const by = new Map<string, string[]>();
  for (const s of skills) for (const tool of s.allowedTools) by.set(tool, [...(by.get(tool) ?? []), s.name]);
  return [...by.entries()].sort((a, b) => a[0].localeCompare(b[0])).map(([tool, names]) => ({ tool, plain: plainTool(tool), skills: names }));
}

const PLAIN: Record<string, string> = {
  Bash: N_("Run commands in a terminal"),
  Read: N_("Read files"),
  Write: N_("Create and change files"),
  Edit: N_("Create and change files"),
  MultiEdit: N_("Create and change files"),
  Glob: N_("Look through files"),
  Grep: N_("Look through files"),
  WebFetch: N_("Open web pages"),
  WebSearch: N_("Search the web"),
};

export function plainTool(tool: string): string {
  const m = /^([A-Za-z]+)(?:\((.*)\))?$/.exec(tool.trim());
  const base = m ? PLAIN[m[1]] : undefined;
  if (!base) return tool;
  return m![2] ? `${t(base)}: ${m![2]}` : t(base);
}

const OUTCOMES: Record<string, string> = {
  done: N_("Done"),
  failed: N_("Failed"),
  asked: N_("Asked you"),
  approved: N_("You said yes"),
  declined: N_("You said no"),
  "denied by setting": N_("Blocked: it's off"),
  "permission changed": N_("Permission changed"),
};

const OTHER_SOURCES: Record<string, string> = {
  skills: N_("Skills"),
  studio: N_("Coding Studio"),
  terminal: N_("Terminal"),
  git: "Git",
};

/** A log line in words: the tool's name, the outcome, and its details. */
export function logLine(e: ToolLogEntry, tools: ToolInfo[]): { who: string; what: string; detail: string } {
  const tool = tools.find((x) => x.id === e.tool);
  const who = tool ? t(tool.label) : OTHER_SOURCES[e.tool] ? t(OTHER_SOURCES[e.tool]) : e.tool;
  let what = OUTCOMES[e.outcome] ? t(OUTCOMES[e.outcome]) : e.outcome;
  let detail = e.args;
  try {
    const v = JSON.parse(e.args) as Record<string, unknown>;
    if (e.outcome === "permission changed" && typeof v.permission === "string") {
      const c = CHOICES.find(([id]) => id === v.permission);
      if (c) what = `${what}: ${t(c[1])}`;
      detail = "";
    } else if (v && typeof v === "object") {
      detail = Object.values(v).filter((x) => typeof x === "string" || typeof x === "number").join(" · ");
    }
  } catch {
    /* not JSON: shown as it is */
  }
  return { who, what, detail: detail.length > 120 ? `${detail.slice(0, 119)}…` : detail };
}

/** Allowed / Ask every time / Off, as radio buttons (arrow keys move). */
function choice(tool: ToolInfo, onPick: (p: ToolPermission) => Promise<boolean>): HTMLElement {
  const group = h("div", { class: "hub-segmented hub-perm-choice", role: "radiogroup", "aria-label": t(tool.label) });
  const buttons: HTMLButtonElement[] = [];
  const mark = (p: ToolPermission) => {
    for (const b of buttons) {
      const on = b.dataset.value === p;
      b.classList.toggle("on", on);
      b.setAttribute("aria-checked", String(on));
      b.tabIndex = on ? 0 : -1;
    }
  };
  for (const [id, text] of CHOICES) {
    const disabled = id === "allow" && tool.alwaysAsks;
    const b = h("button", { type: "button", role: "radio", text: t(text), "data-value": id, disabled, title: disabled ? t("Closing apps always asks first: unsaved work could be lost.") : "" }) as HTMLButtonElement;
    b.addEventListener("click", () => {
      if (b.disabled || b.classList.contains("on")) return;
      const before = buttons.find((x) => x.classList.contains("on"))?.dataset.value as ToolPermission;
      mark(id);
      void onPick(id).then((ok) => ok || mark(before));
    });
    b.addEventListener("keydown", (ev) => {
      const k = (ev as KeyboardEvent).key;
      if (k !== "ArrowRight" && k !== "ArrowLeft" && k !== "ArrowDown" && k !== "ArrowUp") return;
      ev.preventDefault();
      const usable = buttons.filter((x) => !x.disabled);
      const i = usable.indexOf(b);
      const next = usable[(i + (k === "ArrowRight" || k === "ArrowDown" ? 1 : usable.length - 1)) % usable.length];
      next.focus();
      next.click();
    });
    buttons.push(b);
    group.append(b);
  }
  mark(tool.permission);
  return group;
}

export interface PermissionsOptions {
  /** The project's installed skills: shows what they let coding agents do. */
  skills?: InstalledSkill[];
  /** Opens a skill's SKILL.md (from the agents' list). */
  openSkill?: (s: InstalledSkill) => void;
}

/** The whole view, as hub cards. */
export function permissionsView(opts: PermissionsOptions = {}): HTMLElement {
  const root = h("div", { class: "hub-perms" });
  const head = h("div", { class: "hub-perm-summary", role: "status" });
  const groups = h("div", { class: "hub-perm-groups" });
  const logList = h("div", { class: "hub-perm-log" });
  let tools: ToolInfo[] = [];

  const drawSummary = () => {
    clear(head);
    const n = summary(tools);
    head.append(
      h("span", { class: "hub-perm-count allow", text: t("{0} allowed", { 0: n.allow }) }),
      h("span", { class: "hub-perm-count ask", text: t("{0} ask every time", { 0: n.ask }) }),
      h("span", { class: "hub-perm-count deny", text: t("{0} off", { 0: n.deny }) }),
    );
    const changed = tools.filter((x) => x.permission !== x.default && !(x.alwaysAsks && x.default === "allow"));
    if (changed.length) {
      head.append(button(t("Reset all to recommended"), () => {
        void Promise.all(changed.map((x) => Bridge.toolsSetPermission(x.id, x.default))).catch(showError).then(() => drawTools());
      }, "", true));
    }
  };

  const toolRow = (tool: ToolInfo) => {
    const def = CHOICES.find(([id]) => id === tool.default)?.[1] ?? "";
    const note = h("div", { class: "hub-perm-default" });
    const drawNote = () => {
      note.textContent = tool.permission === tool.default || tool.alwaysAsks ? t("Recommended") : t("Changed. Recommended: {0}", { 0: t(def) });
      note.classList.toggle("changed", tool.permission !== tool.default && !tool.alwaysAsks);
    };
    drawNote();
    const uses = [t("Chat"), t("« Hey Groovy »"), USES[tool.id] ? t(USES[tool.id]) : null].filter(Boolean).join(", ");
    return h("div", { class: "hub-perm-row" },
      h("div", { class: "hub-perm-text" },
        h("div", { class: "hub-perm-name", text: t(tool.label) }),
        h("div", { class: "hub-perm-what", text: t(tool.description) }),
        h("div", { class: "hub-perm-uses", text: t("Used by: {0}", { 0: uses }) }),
        tool.alwaysAsks ? h("div", { class: "hub-perm-uses", text: t("Closing apps always asks first: unsaved work could be lost.") }) : null,
      ),
      h("div", { class: "hub-perm-control" },
        choice(tool, async (p) => {
          try {
            await Bridge.toolsSetPermission(tool.id, p);
            tool.permission = p;
            drawNote();
            drawSummary();
            void drawLog();
            return true;
          } catch (e) {
            showError(e);
            return false;
          }
        }),
        note,
      ),
    );
  };

  async function drawTools() {
    clear(groups);
    try {
      tools = await Bridge.toolsList();
    } catch (e) {
      groups.append(h("div", { class: "hub-warn", text: String(e).replace(/^Error:\s*/, "") }));
      return;
    }
    drawSummary();
    for (const [g, list] of grouped(tools)) {
      const c = card();
      list.forEach((tool, i) => {
        if (i) c.append(divider());
        c.append(toolRow(tool));
      });
      groups.append(h("section", { class: "hub-perm-group", "aria-label": t(g) }, label(t(g)), c));
    }
  }

  async function drawLog() {
    clear(logList);
    try {
      const entries = await Bridge.toolsLog();
      if (!entries.length) {
        logList.append(emptyState("check", t("Nothing yet. Everything Groovy does with these permissions shows up here.")));
        return;
      }
      for (const e of entries.slice(0, 60)) {
        const when = new Date(e.at * 1000).toLocaleString(undefined, { dateStyle: "short", timeStyle: "short" });
        const l = logLine(e, tools);
        logList.append(h("div", { class: "hub-perm-log-row" },
          h("span", { class: "when", text: when }),
          h("span", { class: "who", text: l.who }),
          h("span", { class: "what", text: l.what }),
          h("span", { class: "detail", text: l.detail, title: e.args })));
      }
    } catch (e) {
      logList.append(h("div", { class: "hub-warn", text: String(e).replace(/^Error:\s*/, "") }));
    }
  }

  root.append(
    card(
      h("div", { class: "hub-note", text: t("What Groovy may do on this computer when you ask in the chat or by voice. He never does these on his own.") }),
      h("div", { class: "hub-perm-legend" },
        h("div", {}, h("b", { text: t("Allowed") }), h("span", { text: ` ${t("He does it when you ask.")}` })),
        h("div", {}, h("b", { text: t("Ask every time") }), h("span", { text: ` ${t("He asks you first, each time.")}` })),
        h("div", {}, h("b", { text: t("Off") }), h("span", { text: ` ${t("He never does it, and says so.")}` }))),
      head,
    ),
    groups,
  );

  // What installed skills let coding agents do (the agents' own permissions, not Groovy's).
  if (opts.skills) {
    const list = agentTools(opts.skills);
    const c = card(h("div", { class: "hub-note", text: t("Some skills let your coding agent (Claude Code, Codex…) do things without asking you. These are the agent's permissions, not Groovy's: to change them, edit or remove the skill.") }));
    if (!list.length) c.append(emptyState("check", t("No skill in this project lets an agent skip asking.")));
    list.forEach((x, i) => {
      if (i) c.append(divider());
      const owners = h("div", { class: "hub-perm-skills" }, ...x.skills.map((name) => {
        const s = opts.skills!.find((k) => k.name === name);
        return s && s.skillMd && opts.openSkill
          ? h("button", { type: "button", class: "hub-chip hub-chip-btn", text: name, title: t("Open {0}", { 0: name }), onclick: () => opts.openSkill!(s) })
          : h("span", { class: "hub-chip", text: name });
      }));
      c.append(h("div", { class: "hub-perm-row" },
        h("div", { class: "hub-perm-text" },
          h("div", { class: "hub-perm-name", text: x.plain }),
          x.plain !== x.tool ? h("div", { class: "hub-perm-uses", text: x.tool }) : null,
          h("div", { class: "hub-perm-uses", text: t("Allowed without asking by:") }), owners),
      ));
    });
    root.append(h("section", { class: "hub-perm-group" }, label(t("Coding agents: allowed by skills")), c));
  }

  const refresh = button(t("Refresh"), () => void drawLog(), "", true);
  let armed = false;
  const clearLog = button(t("Clear the log"), () => {
    if (!armed) {
      armed = true;
      clearLog.textContent = t("Click again to clear");
      setTimeout(() => {
        armed = false;
        clearLog.textContent = t("Clear the log");
      }, 4000);
      return;
    }
    void Bridge.toolsLogClear().catch(showError).then(() => drawLog());
  }, "danger", true);
  root.append(h("section", { class: "hub-perm-group" }, label(t("Activity log")), card(logList, h("div", { class: "hub-row" }, refresh, clearLog))));

  void drawTools().then(() => drawLog());
  return root;
}

/** Settings → Permissions. */
export function permissionsSection(): HTMLElement {
  return h("section", { id: "permissions" }, permissionsView());
}
