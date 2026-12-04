// Dictation: today's dictations with search and copy, the big numbers, and the
// way to the Notetaker. Until dictation is set up, the steps to get there.
// Port of FlowHubHome.swift.

import { needsSetup } from "./speechsetup";
import { h, clear } from "../../views/dom";
import { t } from "../../i18n/i18n";
import { onEvent } from "../../core/bridge";
import { FlowBridge, type FlowEntry, type FlowStats } from "../../core/flow";
import type { HubContext } from "../shell";
import { emptyState, glowCard } from "../hero";
import { board, rippleScene } from "../board";
import { button, card, icon, iconButton, keyLabel, label, number, row, shortCount, toggle } from "../ui";
import { modelsControl } from "./flowsettings";

function dayKey(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`;
}

function dayTitle(ms: number): string {
  const today = new Date();
  const yesterday = new Date(Date.now() - 86_400_000);
  if (dayKey(ms) === dayKey(today.getTime())) return t("Today");
  if (dayKey(ms) === dayKey(yesterday.getTime())) return t("Yesterday");
  return new Date(ms).toLocaleDateString(document.documentElement.lang || undefined, { weekday: "long", day: "numeric", month: "long" });
}

/** How long the key check waits for the key before saying it wasn't seen. */
export const KEY_CHECK_MS = 6000;

/**
 * What dictation is, the key to hold (big), a box to try it in, and a check
 * that Windows lets Groovy see the key (FIXES_ROUND2 item 5).
 */
function explainer(ctx: HubContext, key: string): HTMLElement {
  const status = ctx.status;
  const tryBox = h("textarea", { class: "hub-input", rows: 3, placeholder: t("Click here, hold {0}, say a sentence, let go.", { 0: key }), style: "width:100%;resize:vertical" }) as HTMLTextAreaElement;
  const checkLine = h("div", { class: "hub-note" });
  const check = button(t("Check the key"), () => {
    check.disabled = true;
    checkLine.className = "hub-note";
    checkLine.textContent = t("Press and hold {0} now…", { 0: key });
    let off: (() => void) | undefined;
    const timer = window.setTimeout(() => {
      off?.();
      check.disabled = false;
      checkLine.className = "hub-warn";
      checkLine.replaceChildren(
        t("Groovy didn't see {0}. Some laptops don't have this key, or another app holds it: pick another key.", { 0: key }),
        " ",
        button(t("Choose another key"), () => ctx.navigate("flowsettings")),
      );
    }, KEY_CHECK_MS);
    void onEvent<null>("flow-key-seen", () => {
      window.clearTimeout(timer);
      off?.();
      check.disabled = false;
      checkLine.className = "hub-ok";
      checkLine.textContent = t("{0} works: Groovy sees it.", { 0: key });
    }).then((stop) => (off = stop ?? undefined));
  });
  // The key is only watched while dictation is on.
  check.style.display = status.prefs.enabled && status.keys === "ok" ? "" : "none";
  return card(
    h("div", { class: "hub-note", text: t("Dictation types what you say into any app — Word, Discord, your browser. Hold the key, speak, let go: the words are pasted where the cursor is. It needs no AI; an AI only tidies the words (Styles) when one is set up.") }),
    h("div", { class: "row", style: "align-items:center;gap:14px;margin:10px 0" },
      h("kbd", { class: "hub-bigkey", text: key }),
      check,
    ),
    checkLine,
    label(t("Try it here")),
    tryBox,
  );
}

function time(ms: number): string {
  return new Date(ms).toLocaleTimeString(document.documentElement.lang || undefined, { hour: "2-digit", minute: "2-digit" });
}

export async function dictationPage(page: HTMLElement, ctx: HubContext) {
  const status = ctx.status;
  const key = keyLabel(status.keys === "wayland" ? "wayland" : status.prefs.key, status.platform);
  const ready = status.prefs.enabled && status.models.parakeet.state === "ready";

  const record = button(t("Record a call"), () => {
    void FlowBridge.startNote().then(() => ctx.navigate("notes"), (err) => alertLine.replaceChildren(String(err)));
  }, "primary");
  record.prepend(h("span", { class: "hub-rec", style: "background:#170c04;box-shadow:none;margin-inline-end:8px" }));
  const alertLine = h("div", { class: "hub-note" });
  // Round 3D item 3: the page's name is its title, as on every page.
  page.append(ctx.hero("dictation", t("Dictation"), t("Hold {0} anywhere, speak, let go: it's pasted.", { 0: key }), [record]));
  // The board (Settings boards): on top, until set up and after.
  page.append(setup(ctx, ready));
  page.append(alertLine);
  page.append(explainer(ctx, key));

  const [history, stats] = await Promise.all([FlowBridge.history(), FlowBridge.stats()]);
  let entries: FlowEntry[] = history ?? [];
  let query = "";

  const list = h("div", { style: "display:flex;flex-direction:column;gap:10px" });
  const search = h("input", { class: "hub-input", placeholder: t("Search dictations"), type: "search" }) as HTMLInputElement;
  search.addEventListener("input", () => {
    query = search.value.trim().toLowerCase();
    draw();
  });

  function draw() {
    clear(list);
    if (status.prefs.keepDays === 0) {
      list.append(emptyState(t("The history is off. Turn it on in Settings → Privacy.")));
      return;
    }
    const shown = query ? entries.filter((e) => e.text.toLowerCase().includes(query)) : entries;
    if (shown.length === 0) {
      list.append(emptyState(query ? t("No dictation matches.") : t("Your dictations will show here. Hold {0} in any app and speak.", { 0: key })));
      return;
    }
    let group: HTMLElement | null = null;
    let groupDay = "";
    for (const e of shown.slice(0, 300)) {
      const d = dayKey(e.date);
      if (d !== groupDay) {
        groupDay = d;
        list.append(h("div", { class: "hub-day", text: dayTitle(e.date) }));
        group = h("div", { class: "hub-entries" });
        list.append(group);
      }
      const when = h("div", { class: "when" }, h("span", { text: time(e.date) }));
      if (e.app) when.append(h("span", { class: "hub-tag", text: e.app, title: e.app }));
      const tools = h("div", { class: "tools" },
        iconButton("copy", t("Copy"), () => void FlowBridge.copy(e.text)),
        iconButton("trash", t("Delete"), () => {
          entries = entries.filter((x) => x.id !== e.id);
          void FlowBridge.deleteEntry(e.id);
          draw();
        }),
      );
      group!.append(h("div", { class: "hub-entry" }, when, h("div", { class: "words", text: e.text }), tools));
    }
  }

  const left = h("div", { style: "display:flex;flex-direction:column;gap:10px;min-width:0" },
    h("div", { class: "hub-history-head" }, label(t("History")), search),
    list,
  );
  const right = h("div", { style: "display:flex;flex-direction:column;gap:14px" }, numbers(stats), promo(ctx));
  page.append(h("div", { class: "hub-columns" }, left, right));
  draw();

  const unlisten = await onEvent<FlowEntry | null>("flow-history", (entry) => {
    if (!entry) return;
    entries = [entry, ...entries.filter((x) => x.id !== entry.id)];
    draw();
    void FlowBridge.stats().then((s) => right.firstElementChild?.replaceWith(numbers(s)));
  });
  ctx.onLeave = () => unlisten();
}

function numbers(stats: FlowStats | null): HTMLElement {
  const all = stats?.all;
  const big = (value: string, text: string) => h("div", { class: "hub-big-number" }, h("b", { text: value }), h("span", { text }));
  const ok = h("div", { class: "hub-ok" });
  ok.append(icon("check"), h("span", { text: t("Unlimited and free") }));
  ok.querySelector("svg")!.style.cssText = "width:15px;height:15px;fill:none;stroke:currentColor;stroke-width:2.2";
  return card(
    big(shortCount(all?.words ?? 0), t("words dictated")),
    big(number(all?.wordsPerMinute ?? 0), t("words/min")),
    big(number(stats?.streak ?? 0), t("days in a row")),
    h("div", { class: "hub-divider" }),
    ok,
  );
}

function promo(ctx: HubContext): HTMLElement {
  return glowCard(
    "#FB923C",
    h("div", { style: "font:700 15px var(--font)", text: t("The Notetaker") }),
    h("div", { class: "hub-note", style: "color:#b7bbc2", text: t("Your calls transcribed person by person, with a summary and the to-dos. No bot in the meeting.") }),
    h("button", { class: "hub-link", text: t("Open the Notetaker →"), onclick: () => ctx.navigate("notes") }),
  );
}

/** The page's board: what dictation is, the switch, and until it works the
 *  model to download. Groovy listens in the rings; he's pleased when it's on. */
function setup(ctx: HubContext, ready: boolean): HTMLElement {
  const status = ctx.status;
  const key = keyLabel(status.keys === "wayland" ? "wayland" : status.prefs.key, status.platform);
  const scene = rippleScene();
  scene.set(status.prefs.enabled);
  const rows: HTMLElement[] = [row(t("Turn on dictation"), null, toggle(status.prefs.enabled, (on) => {
    if (on && needsSetup(ctx, "dictation")) return;
    scene.set(on);
    if (on) b.react("happy");
    void ctx.setPrefs((p) => (p.enabled = on)).then(() => window.setTimeout(() => ctx.navigate("dictation"), on ? 700 : 0));
  }))];
  if (!ready) rows.push(row(t("Parakeet, on your computer"), t("The most accurate, offline, 25 languages. Downloaded once (about {0} MB).", { 0: number(status.models.downloadMb) }), modelsControl(ctx, () => ctx.navigate("dictation"))));
  const b = board({
    page: "dictation",
    accent: "#FB923C",
    second: "#FDBA74",
    motes: "embers",
    title: t("Dictate anywhere on your computer"),
    text: t("Hold {0} in any app, speak, let go: your words are pasted where you type.", { 0: key }),
    body: rows,
    scene,
  });
  return b.el;
}
