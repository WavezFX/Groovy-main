// Settings → Skills: agent skills (SKILL.md packages) for a project. Groovy
// lists, adds (from GitHub or skills.sh), updates and removes them itself;
// Node.js is optional (native.rs). Four tabs: what's installed (with search,
// filters, sources and dates), adding skills (GitHub, skills.sh, a new one),
// suggestions for the project, and permissions. Nothing installs before the
// user has seen the skill's SKILL.md, scripts and allowed tools and clicked
// Add. Loaded only when the page opens (pages.ts), and the permissions tab
// only when it's chosen.

import { h, clear } from "../../views/dom";
import { language, t } from "../../i18n/i18n";
import { Bridge, onEvent } from "../../core/bridge";
import {
  SkillsBridge, ago, filterSkills, installId, looksLikeRepo, pending, removeId, risks,
  type InstalledSkill, type Preview, type ProjectProfile, type Recommendations, type RepoScan, type SkillFilter,
  type SkillsStatus, type UpdateState, type VoiceConfirm,
} from "../../core/skills";
import type { HubContext } from "../shell";
import { button, card, divider, emptyState, label, row, secretField, select, shortCount } from "../ui";
import { board, cardsScene } from "../board";

const LAST = "groovy.skills.project";
type Tab = "installed" | "add" | "suggested" | "permissions";

function lastProject(): string | null {
  try {
    return localStorage.getItem(LAST);
  } catch {
    return null;
  }
}

function rememberProject(p: string) {
  try {
    localStorage.setItem(LAST, p);
  } catch {
    /* private window: not remembered */
  }
}

function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}

const chips = (items: string[]) => h("div", { class: "hub-chips" }, ...items.map((i) => h("span", { class: "hub-chip", text: i })));

/** "Claude Code, Codex +3" */
function agentsText(all: string[]): string {
  const agents = [...all].sort((a, b) => Number(b === "Claude Code") - Number(a === "Claude Code"));
  return agents.length > 2 ? `${agents.slice(0, 2).join(", ")} +${agents.length - 2}` : agents.join(", ");
}

/** The tab strip: buttons with role tab, arrow keys move between them. */
function tabStrip(tabs: [Tab, string][], current: Tab, pick: (t: Tab) => void): { el: HTMLElement; set(t: Tab): void } {
  const el = h("div", { class: "hub-tabs hub-skills-tabs", role: "tablist", "aria-label": t("Skills") });
  const buttons = tabs.map(([id, text]) => {
    const b = h("button", { type: "button", class: "hub-tab", role: "tab", id: `skills-tab-${id}`, "aria-controls": "skills-panel", text }) as HTMLButtonElement;
    b.addEventListener("click", () => pick(id));
    b.addEventListener("keydown", (ev) => {
      const k = (ev as KeyboardEvent).key;
      const i = tabs.findIndex(([x]) => x === id);
      const to = k === "ArrowRight" ? i + 1 : k === "ArrowLeft" ? i - 1 : k === "Home" ? 0 : k === "End" ? tabs.length - 1 : null;
      if (to == null) return;
      ev.preventDefault();
      const j = (to + tabs.length) % tabs.length;
      buttons[j].focus();
      pick(tabs[j][0]);
    });
    el.append(b);
    return b;
  });
  const set = (id: Tab) => buttons.forEach((b, i) => {
    const on = tabs[i][0] === id;
    b.classList.toggle("on", on);
    b.setAttribute("aria-selected", String(on));
    b.tabIndex = on ? 0 : -1;
  });
  set(current);
  return { el, set };
}

export async function skillsPage(page: HTMLElement, ctx: HubContext) {
  page.append(ctx.hero("skills", t("Skills"), t("Instructions your coding agents follow: add them from GitHub, keep them up to date, remove what you don't need.")));
  // The board (Settings boards): the project's installed skills drift in as
  // cards; its main action opens the Add skills tab.
  const deck = cardsScene();
  const boardActions = h("div", { class: "hub-board-slot" });
  const top = board({
    page: "skills",
    accent: "#FBBF24",
    second: "#F472B6",
    motes: "sparks",
    title: t("Teach your agents new tricks"),
    text: t("Add skills from GitHub, keep them up to date and remove what you don't need. The installed ones land here."),
    actions: [boardActions],
    scene: deck,
  });
  page.append(top.el);
  const body = h("div", { class: "hub-skills" });
  page.append(body);

  let status: SkillsStatus;
  try {
    status = await SkillsBridge.status();
  } catch (e) {
    body.append(h("div", { class: "hub-warn", text: errorText(e) }));
    return;
  }

  body.append(card(h("div", { class: "hub-note", text: t("A skill is a small folder of instructions (a SKILL.md file) that coding agents such as Claude Code and Codex read to learn a task. Groovy puts skills in a project folder, and the agent uses them when you work there.") })));

  const projects = await SkillsBridge.projects().catch(() => [] as string[]);
  let project: string | null = lastProject();
  if (project && !projects.includes(project)) project = projects[0] ?? null;
  project ??= projects[0] ?? null;

  const message = h("div", { class: "hub-note", role: "status", "aria-live": "polite" });
  const detail = h("div", {});
  const panel = h("div", { id: "skills-panel", role: "tabpanel", class: "hub-skills-panel" });
  const say = (text: string, warn = false) => {
    message.className = warn ? "hub-warn" : "hub-note";
    message.textContent = text;
  };

  let tab: Tab = "installed";
  let installed: InstalledSkill[] = [];
  let updates: Record<string, UpdateState> = {};
  let query = "";
  let filter: SkillFilter = "all";
  const strip = tabStrip([
    ["installed", t("Installed")],
    ["add", t("Add skills")],
    ["suggested", t("Suggestions")],
    ["permissions", t("Permissions")],
  ], tab, (to) => {
    tab = to;
    strip.set(to);
    drawTab();
  });

  const picker = h("div", { class: "hub-row" });
  const drawPicker = () => {
    clear(picker);
    const options: [string, string][] = projects.map((p) => [p, p]);
    if (!options.length) options.push(["", t("No project yet")]);
    const sel = select(options, project ?? "", (p) => {
      project = p;
      rememberProject(p);
      updates = {};
      void load();
    });
    sel.setAttribute("aria-label", t("Project"));
    picker.append(
      h("div", { class: "text" }, h("div", { class: "title", text: t("Project") }), h("div", { class: "detail", text: t("The folder whose skills you see and change.") })),
      sel,
      button(t("Pick a folder…"), () => {
        void SkillsBridge.pickProject().then((p) => {
          if (!p) return;
          if (!projects.includes(p)) projects.unshift(p);
          project = p;
          rememberProject(p);
          drawPicker();
          updates = {};
          void load();
        }, (e) => say(errorText(e), true));
      }, "", true),
    );
  };
  drawPicker();
  const nodeBox = h("div", {});
  body.append(card(picker), strip.el, message, detail, panel, nodeBox);
  boardActions.append(button(t("Add skills"), () => {
    top.react("wow", 0.8);
    tab = "add";
    strip.set(tab);
    drawTab();
  }, "primary"));

  const show = (el: HTMLElement) => {
    clear(detail);
    detail.append(el);
    detail.scrollIntoView({ behavior: "smooth", block: "start" });
    el.querySelector<HTMLElement>("button, textarea, input")?.focus({ preventScroll: true });
  };

  const agentPicker = (chosen: Set<string>) => h("fieldset", { class: "hub-skills-agents" },
    h("legend", { text: t("Add for") }),
    ...status.agents.map(([id, name]) => {
      const box = h("input", { type: "checkbox" }) as HTMLInputElement;
      box.checked = chosen.has(id);
      box.addEventListener("change", () => (box.checked ? chosen.add(id) : chosen.delete(id)));
      return h("label", { class: "hub-chip" }, box, h("span", { text: ` ${name}` }));
    }));

  const safety = () => h("div", { class: "hub-skills-safety", role: "note" },
    h("b", { text: t("Only add skills you trust.") }),
    h("span", { text: ` ${t("Skills are instructions your agents will follow, and some come with scripts they can run. Read a skill before adding it.")}` }));

  const warnings = (p: Pick<Preview, "frontmatter" | "scripts">) => {
    const { tools, scripts } = risks(p);
    return [
      tools.length ? h("div", { class: "hub-warn", text: t("Lets agents do without asking: {0}", { 0: tools.join(", ") }) }) : null,
      scripts.length ? h("div", { class: "hub-warn", text: t("Has files agents may run: {0}", { 0: scripts.join(", ") }) }) : null,
    ];
  };

  const skillMd = (content: string) => h("details", { class: "hub-skills-md" },
    h("summary", { text: t("Read its SKILL.md") }),
    h("pre", { class: "hub-snippet-text", text: content }));

  // ── Preview one skill, then add it ───────────────────────────────────────
  const showPreview = async (source: string, skill: string, installs?: number) => {
    if (!project) return;
    say(t("Reading the skill…"));
    let p: Preview;
    try {
      p = await SkillsBridge.preview(source, skill, installs);
    } catch (e) {
      say(errorText(e), true);
      return;
    }
    say("");
    const agents = new Set(["claude-code"]);
    const go = button(t("Add"), () => {
      if (!project || !agents.size) return;
      go.disabled = true;
      void SkillsBridge.install({ project, source: p.source, skills: [p.skill], agents: [...agents], scope: "project", tokens: [p.token] }).then((results) => {
        const failed = results.find((r) => r.status === "failed");
        say(failed ? (failed.error ?? t("It couldn't be added.")) : t("{0} is added.", { 0: p.skill }), !!failed);
        clear(detail);
        void load();
      }, (e) => {
        go.disabled = false;
        say(errorText(e), true);
      });
    }, "primary");
    show(card(
      row(p.skill, `${p.source}${p.installs != null ? ` · ${t("{0} installs", { 0: shortCount(p.installs) })}` : ""}`),
      h("div", { class: "hub-skills-desc", text: p.frontmatter.description ?? t("No description: its SKILL.md doesn't say what it does.") }),
      ...warnings(p),
      safety(),
      h("pre", { class: "hub-snippet-text hub-skills-pre", text: p.content }),
      agentPicker(agents),
      h("div", { class: "hub-row" }, go, button(t("Cancel"), () => clear(detail))),
    ));
  };

  const confirmRemove = (skill: string) => {
    if (!project) return;
    const p = project;
    const go = button(t("Remove"), () => {
      go.disabled = true;
      void SkillsBridge.remove(p, [skill]).then(() => {
        say(t("{0} was removed. Undo brings it back.", { 0: skill }));
        clear(detail);
        void load();
      }, (e) => {
        go.disabled = false;
        say(errorText(e), true);
      });
    }, "danger");
    show(card(
      row(t("Remove {0}?", { 0: skill }), t("Groovy keeps a copy first, so Undo brings it back.")),
      h("div", { class: "hub-row" }, go, button(t("Cancel"), () => clear(detail))),
    ));
  };

  const openEditor = async (path: string) => {
    let text: string;
    try {
      text = await SkillsBridge.read(path, project ?? undefined);
    } catch (e) {
      say(errorText(e), true);
      return;
    }
    const area = h("textarea", { class: "hub-textarea hub-skills-editor", "aria-label": t("Edit skill") }) as HTMLTextAreaElement;
    area.value = text;
    const save = button(t("Save"), () => {
      void SkillsBridge.save(path, area.value, project ?? undefined).then(() => {
        say(t("Saved. Updates will leave your version alone."));
        clear(detail);
        void load();
      }, (e) => say(errorText(e), true));
    }, "primary");
    show(card(row(t("Edit skill"), path), area, h("div", { class: "hub-row" }, save, button(t("Cancel"), () => clear(detail)))));
  };

  // ── Tabs ─────────────────────────────────────────────────────────────────
  function drawTab() {
    clear(panel);
    panel.setAttribute("aria-labelledby", `skills-tab-${tab}`);
    if (!project) {
      panel.append(card(emptyState("puzzle", t("Pick a project folder to see its skills."))));
      return;
    }
    if (tab === "installed") drawInstalled();
    else if (tab === "add") drawAdd();
    else if (tab === "suggested") void drawSuggested();
    else void drawPermissions();
  }

  // Installed: search, filter, each skill with what it does, where it's from, when.
  const list = h("div", {});
  function drawInstalled() {
    const p = project!;
    const search = h("input", { class: "hub-input", type: "search", placeholder: t("Search your skills"), "aria-label": t("Search your skills") }) as HTMLInputElement;
    search.value = query;
    search.addEventListener("input", () => {
      query = search.value;
      drawList();
    });
    const filters: [SkillFilter, string][] = [
      ["all", t("All")], ["github", t("From GitHub")], ["mine", t("Made here")], ["edited", t("Edited by you")], ["updates", t("Has an update")],
    ];
    const fsel = select(filters, filter, (f) => {
      filter = f;
      drawList();
    });
    fsel.setAttribute("aria-label", t("Show"));
    const check = button(t("Check for updates"), () => {
      check.disabled = true;
      say(t("Asking GitHub for newer versions…"));
      void SkillsBridge.checkUpdates(p).then((infos) => {
        updates = Object.fromEntries(infos.map((i) => [i.name, i.state]));
        const n = infos.filter((i) => i.state === "available").length;
        const errors = infos.filter((i) => i.state === "error");
        say(errors.length ? (errors[0].detail ?? t("GitHub couldn't be asked.")) : n ? t("{0} skills have an update.", { 0: n }) : t("Everything is up to date."), errors.length > 0);
        check.disabled = false;
        drawList();
      }, (e) => {
        check.disabled = false;
        say(errorText(e), true);
      });
    }, "", true);
    const updateAll = button(t("Update all"), () => void runUpdate(p), "", true);
    const undo = button(t("Undo last change"), () => void SkillsBridge.undo(p).then(() => {
      say(t("Undone."));
      void load();
    }, (e) => say(errorText(e), true)), "", true);
    panel.append(
      h("div", { class: "hub-skills-toolbar" }, search, fsel, check, installed.some((s) => s.source) ? updateAll : null, undo),
      list,
    );
    drawList();
  }

  async function runUpdate(p: string, skills?: string[]) {
    say(t("Updating…"));
    try {
      const r = await SkillsBridge.update(p, [], skills);
      const parts = [
        r.updated.length ? t("Updated: {0}.", { 0: r.updated.join(", ") }) : t("Nothing needed updating."),
        r.kept.length ? t("Kept your edited versions of: {0}.", { 0: r.kept.join(", ") }) : "",
        r.needsNode?.length ? t("These need Node.js to update (see below): {0}.", { 0: r.needsNode.join(", ") }) : "",
        r.failed?.length ? r.failed.map(([n, e]) => `${n}: ${e}`).join(" ") : "",
      ];
      say(parts.filter(Boolean).join(" "), !!r.failed?.length);
      for (const n of [...r.updated, ...(r.current ?? [])]) updates[n] = "current";
      await load();
    } catch (e) {
      say(errorText(e), true);
    }
  }

  function skillRow(s: InstalledSkill): HTMLElement {
    const p = project!;
    const u = updates[s.name];
    const badges = h("span", { class: "hub-skills-badges" },
      u === "available" ? h("span", { class: "hub-tag accent", text: t("Update available") }) : null,
      u === "gone" ? h("span", { class: "hub-tag", text: t("No longer in its repository") }) : null,
      s.edited ? h("span", { class: "hub-tag", text: t("Edited by you") }) : null,
      s.scripts?.length ? h("span", { class: "hub-tag warn", text: t("Has scripts"), title: s.scripts.join(", ") }) : null,
      s.allowedTools.length ? h("span", { class: "hub-tag warn", text: t("Skips asking"), title: s.allowedTools.join(", ") }) : null,
    );
    const desc = s.description || t("No description: its SKILL.md doesn't say what it does.");
    const from = s.source ? (s.sourceType === "local" ? t("From a folder: {0}", { 0: s.source }) : t("From {0}", { 0: s.source })) : t("Made in this project");
    const when = s.updatedAt ? t("Updated {0}", { 0: ago(s.updatedAt, Date.now(), language()) }) : "";
    const meta = [from, when, s.agents.length ? t("For {0}", { 0: agentsText(s.agents) }) : ""].filter(Boolean).join(" · ");
    const actions = h("div", { class: "hub-skills-actions" },
      u === "available" || u === "unknown" ? button(t("Update"), () => void runUpdate(p, [s.name]), "primary", true) : null,
      s.skillMd ? button(t("Open"), () => void openEditor(s.skillMd!), "", true) : null,
      s.source ? button(t("Make my own copy"), () => void SkillsBridge.fork(p, s.name).then((path) => openEditor(path), (e) => say(errorText(e), true)), "", true) : null,
      button(t("Remove"), () => confirmRemove(s.name), "danger", true));
    actions.setAttribute("aria-label", t("Actions for {0}", { 0: s.name }));
    return h("article", { class: "hub-skill", "aria-label": s.name },
      h("div", { class: "hub-skill-head" }, h("h3", { class: "hub-skill-name", text: s.name }), badges),
      h("p", { class: s.descriptionGuessed ? "hub-skills-desc guessed" : "hub-skills-desc", text: desc, title: desc }),
      h("div", { class: "hub-skill-meta", text: meta }),
      actions);
  }

  function drawList() {
    clear(list);
    if (!installed.length) {
      list.append(card(emptyState("puzzle", t("No skills in this project yet."), button(t("Add from GitHub"), () => {
        tab = "add";
        strip.set(tab);
        drawTab();
      }, "primary"))));
      return;
    }
    const shown = filterSkills(installed, query, filter, updates);
    if (!shown.length) {
      list.append(card(emptyState("puzzle", filter === "updates" && !Object.keys(updates).length ? t("Click Check for updates first.") : t("No skill matches."), button(t("Show all"), () => {
        query = "";
        filter = "all";
        clear(panel);
        drawInstalled();
      }))));
      return;
    }
    list.append(h("div", { class: "hub-note", text: t("{0} of {1} skills", { 0: shown.length, 1: installed.length }) }));
    const c = card();
    shown.forEach((s, i) => {
      if (i) c.append(divider());
      c.append(skillRow(s));
    });
    list.append(c);
  }

  // Add: from GitHub, from skills.sh, or a new one.
  let lastScan: RepoScan | null = null;
  function drawAdd() {
    const p = project!;
    const input = h("input", { class: "hub-input", placeholder: "anthropics/skills", "aria-label": t("GitHub repository"), spellcheck: "false", autocomplete: "off" }) as HTMLInputElement;
    const results = h("div", {});
    const look = button(t("Look for skills"), () => {
      const v = input.value.trim();
      if (!v) return;
      if (!looksLikeRepo(v)) {
        say(t("Type a GitHub repository as owner/repo, or paste its link."), true);
        return;
      }
      look.disabled = true;
      say(t("Looking in {0}…", { 0: v }));
      void SkillsBridge.scanRepo(v).then((scan) => {
        look.disabled = false;
        lastScan = scan;
        say("");
        drawScan(scan, results, p);
      }, (e) => {
        look.disabled = false;
        say(errorText(e), true);
      });
    }, "primary");
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") look.click();
    });
    if (lastScan) drawScan(lastScan, results, p);
    panel.append(
      label(t("From GitHub")),
      card(
        h("div", { class: "hub-note", text: t("Paste a repository (owner/repo or its github.com link). To take only part of it, add the folder: owner/repo/skills/pdf. No account or token needed.") }),
        h("div", { class: "hub-row" }, input, look),
        safety(),
        results,
      ),
      tokenBox,
    );
    void drawToken();

    // skills.sh
    panel.append(label(t("Search skills.sh")));
    const q = h("input", { class: "hub-input", type: "search", placeholder: t("testing, react, docs…"), "aria-label": t("Search skills.sh") }) as HTMLInputElement;
    const found = h("div", {});
    const search = () => {
      const v = q.value.trim();
      if (!v) return;
      clear(found);
      void SkillsBridge.search(v).then((cands) => {
        if (!cands.length) found.append(emptyState("puzzle", t("No skill found.")));
        cands.forEach((c, i) => {
          if (i) found.append(divider());
          found.append(row(c.name, `${c.source} · ${t("{0} installs", { 0: shortCount(c.installs) })}`,
            installed.some((s) => s.name === c.name) ? h("span", { class: "hub-tag", text: t("Installed") }) : button(t("Read and add"), () => void showPreview(c.source, c.name, c.installs), "", true)));
        });
      }, (e) => say(errorText(e), true));
    };
    q.addEventListener("keydown", (e) => {
      if (e.key === "Enter") search();
    });
    panel.append(card(h("div", { class: "hub-row" }, q, button(t("Search"), search, "", true)), found));

    // A new skill of the project's own.
    panel.append(label(t("Write a new skill")));
    const name = h("input", { class: "hub-input", placeholder: "my-skill", "aria-label": t("Skill name"), spellcheck: "false" }) as HTMLInputElement;
    panel.append(card(
      h("div", { class: "hub-row" }, name, button(t("Create"), () => {
        void SkillsBridge.init(p, name.value.trim()).then((path) => openEditor(path), (e) => say(errorText(e), true));
      }, "", true)),
      h("div", { class: "hub-note", text: t("Made in .claude/skills in this project, for Claude Code. Lower case, digits and dashes.") }),
    ));
  }

  const tokenBox = h("div", {});
  async function drawToken() {
    const has = await SkillsBridge.tokenPresent();
    const d = h("details", { class: "hub-skills-token" }, h("summary", { text: t("Private repositories (optional)") }));
    d.append(
      h("div", { class: "hub-note", text: has.own
        ? t("A token is saved in Windows Credential Manager. Groovy only sends it to GitHub.")
        : has.github
          ? t("Groovy uses your GitHub integration's token for private repositories. You can save a separate one here.")
          : t("Public repositories need nothing. For a private one, paste a GitHub token that can read it. It's kept in Windows Credential Manager and only sent to GitHub.") }),
      secretField({ label: t("GitHub token"), placeholder: "github_pat_…", present: has.own, save: async (v) => {
        await Bridge.secretSet("skills-github-token", v);
        void drawToken();
      } }),
    );
    if (has.own) d.append(button(t("Remove the token"), () => void Bridge.secretSet("skills-github-token", "").then(() => drawToken()), "danger", true));
    clear(tokenBox);
    tokenBox.append(d);
  }

  function drawScan(scan: RepoScan, into: HTMLElement, p: string) {
    clear(into);
    const where = `${scan.repo}${scan.folder ? `/${scan.folder}` : ""}`;
    const picked = new Set<number>(scan.skills.length === 1 ? [0] : []);
    const agents = new Set(["claude-code"]);
    const add = button("", () => void addPicked(), "primary");
    const label_ = () => {
      add.textContent = picked.size ? t("Add {0} skills", { 0: picked.size }) : t("Pick skills to add");
      add.disabled = picked.size === 0;
    };
    const items = scan.skills.map((s, i) => {
      const box = h("input", { type: "checkbox", id: `scan-${i}` }) as HTMLInputElement;
      box.checked = picked.has(i);
      const have = installed.some((x) => x.name === s.skill);
      box.addEventListener("change", () => {
        box.checked ? picked.add(i) : picked.delete(i);
        label_();
      });
      return h("div", { class: "hub-skill" },
        h("div", { class: "hub-skill-head" },
          box,
          h("label", { for: `scan-${i}`, class: "hub-skill-name", text: s.skill }),
          have ? h("span", { class: "hub-tag", text: t("Already added: adding replaces it") }) : null),
        h("p", { class: "hub-skills-desc", text: s.frontmatter.description ?? t("No description: its SKILL.md doesn't say what it does.") }),
        h("div", { class: "hub-skill-meta", text: t("{0} files · {1}", { 0: s.files.length + 1, 1: s.source.replace(/^https:\/\/github\.com\/([^/]+\/[^/]+)\/tree\/[^/]+\/?/, "$1/") }) }),
        ...warnings(s),
        skillMd(s.content));
    });
    label_();
    const c = card(h("div", { class: "hub-note", text: scan.total > scan.skills.length
      ? t("{0} skills in {1}; the first {2} are shown. Add a folder to narrow it down.", { 0: scan.total, 1: where, 2: scan.skills.length })
      : t("{0} skills in {1}.", { 0: scan.skills.length, 1: where }) }));
    if (scan.skills.length > 1) {
      c.append(h("div", { class: "hub-row" },
        button(t("Pick all"), () => {
          scan.skills.forEach((_, i) => picked.add(i));
          into.querySelectorAll<HTMLInputElement>("input[type=checkbox][id^=scan-]").forEach((b) => (b.checked = true));
          label_();
        }, "", true)));
    }
    items.forEach((it, i) => {
      if (i) c.append(divider());
      c.append(it);
    });
    c.append(agentPicker(agents), h("div", { class: "hub-row" }, add));
    into.append(c);

    async function addPicked() {
      if (!agents.size) {
        say(t("Pick at least one agent."), true);
        return;
      }
      add.disabled = true;
      const done: string[] = [];
      const failed: string[] = [];
      for (const i of [...picked].sort((a, b) => a - b)) {
        const s = scan.skills[i];
        say(t("Adding {0}…", { 0: s.skill }));
        try {
          const r = await SkillsBridge.install({ project: p, source: s.source, skills: [s.skill], agents: [...agents], scope: "project", tokens: [s.token] });
          const bad = r.find((x) => x.status === "failed");
          if (bad) failed.push(`${s.skill}: ${bad.error ?? ""}`);
          else done.push(s.skill);
        } catch (e) {
          failed.push(`${s.skill}: ${errorText(e)}`);
        }
      }
      say([done.length ? t("Added: {0}.", { 0: done.join(", ") }) : "", ...failed].filter(Boolean).join(" "), failed.length > 0);
      lastScan = null;
      await load();
      if (done.length) {
        tab = "installed";
        strip.set(tab);
        drawTab();
      } else label_();
    }
  }

  // Suggestions: what Groovy makes of the project, what could help, what could go.
  async function drawSuggested(refresh = false) {
    const p = project!;
    const box = h("div", {});
    panel.append(box);
    box.append(h("div", { class: "hub-note", text: refresh ? t("Analysing the project and searching skills.sh…") : t("Reading the project…") }));
    let profile: ProjectProfile, recs: Recommendations;
    try {
      [profile, recs] = await Promise.all([SkillsBridge.analyze(p), SkillsBridge.recommendations(p, refresh)]);
    } catch (e) {
      clear(box);
      box.append(h("div", { class: "hub-warn", text: errorText(e) }));
      return;
    }
    if (tab !== "suggested" || p !== project) return;
    clear(box);
    if (recs.problems.length) box.append(h("div", { class: "hub-warn", text: recs.problems.join(" ") }));
    const langs = profile.languages.slice(0, 5).map(([e, n]) => `.${e} ${n}`);
    box.append(label(t("This project")), card(
      row(profile.name, [...profile.frameworks, ...profile.testFrameworks].join(" · ") || t("No framework recognised")),
      langs.length ? chips(langs) : null,
      profile.activeAreas.length ? h("div", { class: "hub-note", text: t("Busy lately: {0}", { 0: profile.activeAreas.join(", ") }) }) : null,
    ));
    const { install, remove } = pending(recs, installed);
    box.append(label(t("Could help")), h("div", { class: "hub-row" }, button(t("Analyse now"), () => {
      clear(panel);
      void drawSuggested(true);
    }, "", true)));
    const recCard = card();
    if (!install.length) recCard.append(emptyState("puzzle", recs.at ? t("Nothing new to suggest.") : t("Click Analyse now to get suggestions.")));
    install.forEach((r, i) => {
      if (i) recCard.append(divider());
      recCard.append(row(r.skill, `${r.reason} — ${r.source} · ${t("{0} installs", { 0: shortCount(r.installs) })}`,
        button(t("Read and add"), () => void showPreview(r.source, r.skill, r.installs), "primary", true),
        button(t("Not for me"), () => void SkillsBridge.dismiss(p, installId(r)).then(() => { clear(panel); void drawSuggested(); }), "", true)));
    });
    if (recs.at) recCard.append(h("div", { class: "hub-note", text: recs.by === "ai" ? t("Ranked by Groovy's AI against this project.") : t("Matched by name with this project's dependencies (no AI available).") }));
    box.append(recCard);
    if (remove.length) {
      const rm = card();
      remove.forEach((r, i) => {
        if (i) rm.append(divider());
        rm.append(row(r.skill, r.reason,
          button(t("Remove"), () => confirmRemove(r.skill), "danger", true),
          button(t("Keep"), () => void SkillsBridge.dismiss(p, removeId(r.skill)).then(() => { clear(panel); void drawSuggested(); }), "", true)));
      });
      box.append(label(t("Could remove")), rm);
    }
  }

  async function drawPermissions() {
    const m = await import("../../settings/permissions");
    if (tab !== "permissions") return;
    panel.append(m.permissionsView({ skills: installed, openSkill: (s) => s.skillMd && void openEditor(s.skillMd) }));
  }

  // ── Node.js: optional, explained ─────────────────────────────────────────
  function drawNode() {
    clear(nodeBox);
    const d = h("details", { class: "hub-skills-node" }, h("summary", { text: status.nodeOk ? t("Node.js (optional): installed") : t("Node.js (optional): not needed for this page") }));
    const found = status.nodeVersion
      ? status.nodeOk ? t("Found Node.js {0}.", { 0: status.nodeVersion }) : t("Found Node.js {0}; {1} or newer is needed.", { 0: status.nodeVersion, 1: status.nodeMin })
      : t("Node.js is not installed.");
    d.append(
      h("p", { class: "hub-note", text: t("Node.js is a free program that runs tools written in JavaScript. Groovy used it to run Vercel's skills tool. Now Groovy does that work itself, so everything on this page (finding, adding, updating and removing skills) works without Node.js.") }),
      h("p", { class: "hub-note", text: t("You only need it to update skills that were added with the skills command from GitLab or another git server. Many coding tools need it too.") }),
      h("p", { class: "hub-note", role: "status", text: found }),
    );
    const out = h("div", { role: "status", "aria-live": "polite", class: "hub-note" });
    const recheck = button(t("Check again"), () => void SkillsBridge.status().then((s) => {
      status = s;
      drawNode();
      (nodeBox.querySelector("details") as HTMLDetailsElement | null)?.setAttribute("open", "");
    }), "", true);
    if (!status.nodeOk) {
      if (status.platform === "windows") {
        let method: "winget" | "official" = status.winget ? "winget" : "official";
        const ways = h("fieldset", { class: "hub-skills-ways" }, h("legend", { text: t("How to install it") }));
        const way = (id: "winget" | "official", title: string, detail: string, ok: boolean) => {
          const r = h("input", { type: "radio", name: "node-way", value: id, disabled: !ok }) as HTMLInputElement;
          r.checked = method === id;
          r.addEventListener("change", () => (method = id));
          ways.append(h("label", { class: "hub-skills-way" }, r, h("span", {}, h("b", { text: title }), h("span", { class: "hub-note", text: detail }))));
        };
        way("winget", t("Windows Package Manager (winget)"), status.winget ? t("Installs the current LTS version quietly. Windows asks for your permission.") : t("Not on this PC."), status.winget);
        way("official", t("Official installer from nodejs.org"), t("Groovy downloads it, checks it is the genuine file, and opens it for you to click through."), true);
        const go = button(t("Install Node.js…"), () => {
          clear(out);
          const yes = button(t("Yes, install it"), () => {
            yes.disabled = true;
            out.textContent = t("Installing Node.js. This can take a few minutes…");
            void SkillsBridge.installNode(method).then(async () => {
              status = await SkillsBridge.status();
              drawNode();
              const det = nodeBox.querySelector("details");
              det?.setAttribute("open", "");
              const msg = nodeBox.querySelector<HTMLElement>("[data-node-out]");
              if (msg) msg.textContent = status.nodeOk ? t("Node.js {0} is ready.", { 0: status.nodeVersion ?? "" }) : t("The install finished, but Groovy can't find Node.js yet. Restart Groovy, then Check again.");
            }, (e) => {
              yes.disabled = false;
              out.textContent = errorText(e);
              out.className = "hub-warn";
            });
          }, "primary");
          out.append(
            h("div", { text: method === "winget" ? t("Groovy will ask Windows Package Manager to install Node.js LTS. Windows will ask for your permission.") : t("Groovy will download Node.js LTS from nodejs.org, check it, and open its installer.") }),
            h("div", { class: "hub-row" }, yes, button(t("Cancel"), () => clear(out))),
          );
          yes.focus();
        }, "", true);
        d.append(ways, h("div", { class: "hub-row" }, go, recheck));
      } else {
        d.append(h("div", { class: "hub-row" }, button(t("Open nodejs.org"), () => void SkillsBridge.installNode("official"), "", true), recheck));
      }
    } else {
      d.append(h("div", { class: "hub-row" }, recheck));
    }
    out.setAttribute("data-node-out", "");
    d.append(out);
    nodeBox.append(d);
  }

  // ── Loading ──────────────────────────────────────────────────────────────
  let loading = 0;
  async function load() {
    const token = ++loading;
    if (!project) {
      installed = [];
      deck.set([]);
      drawTab();
      return;
    }
    try {
      installed = await SkillsBridge.list(project);
    } catch (e) {
      if (token === loading) say(errorText(e), true);
      installed = [];
    }
    if (token !== loading) return;
    deck.set(installed.map((x) => x.name));
    top.poke();
    drawTab();
  }

  // « Hey Groovy » asked to install or remove: show it here to confirm.
  const confirm = (c: VoiceConfirm | null) => {
    if (!c) return;
    if (c.project && c.project !== project) {
      project = c.project;
      drawPicker();
      void load();
    }
    if (c.action === "remove") confirmRemove(c.skill);
    else if (c.source) void showPreview(c.source, c.skill);
    else {
      tab = "add";
      strip.set(tab);
      drawTab();
      say(t("Search for {0} below, then read it to add it.", { 0: c.skill }));
    }
  };
  const off = await onEvent<null>("skills-confirm", () => void SkillsBridge.takeConfirm().then(confirm));
  void SkillsBridge.takeConfirm().then(confirm);
  const offChanged = await onEvent<string>("skills-changed", (p) => {
    if (p === project && !detail.childElementCount && tab === "installed") void load();
  });
  ctx.onLeave = () => {
    off();
    offChanged();
  };
  drawNode();
  await load();
}
