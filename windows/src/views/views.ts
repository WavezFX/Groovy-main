// Island views — DOM ports of IslandViewContent.swift. Paddings, font sizes,
// colours and wording are copied from the Swift views so both platforms read
// identically.

import { h, svg, clear, dot, stroke } from "./dom";
import { ICONS, STROKE } from "./icons";
import { Ticker } from "./ticker";
import { State, type AgentTask } from "../core/state";
import { washRGBA, type IslandViewName, type Wash } from "../core/layout";
import { buildPrompt } from "./chat";
import { buildChoose, buildUpload, buildUploading } from "./upload";
import { renderIntegrationCard, type IntegrationCardHooks } from "./integrations";
import { highlightRow, listRows, openRow } from "./github";
import { isAgentTask, pillDefinition, sessionSubtitle } from "../core/pills";
import {
  PlanCard, buildPlanPill, claudePillVisible, codexPillVisible, planCardOpen, refreshCodexPlanUsage,
} from "./usage";
import { buildDiffCard } from "./diff";
import { lastTextStep } from "../core/diff";
import { Bridge } from "../core/bridge";
import { once } from "../core/lazy";
import { buildHatch } from "./hatch";
import { buildWardrobe } from "./wardrobe";
import { buildSpotifyCard } from "./spotify";
import { SPOTIFY_ID } from "../core/spotify";
import type { Accessory, Outfit } from "../mochi/wardrobe";
import type { Slot } from "../mochi/appearance";
import type { Skin } from "../mochi/skins";
import { language, t, tl, type Msg } from "../i18n/i18n";
import type { ViewCommand } from "../island/shortcuts";
import { BREAKS, BreakControl, ReminderControl } from "../island/breaks";
import { BRAIN_STRINGS, dismissBrain, setUpBrain } from "../island/brain";
import { buildNotify } from "./tiles";
import { buildHome } from "./home";
import { settingsKeys, type Bindings } from "../core/shortcuts";
import { AUTO_CLOSE_CHOICES, CLICK_AWAY, nearestChoice } from "../core/autoclose";
import { FlowBridge, type QuickStatus } from "../core/flow";

const LONG_PRESS_MS = 450;

function settingsTitle(stored: Bindings | undefined): string {
  const keys = settingsKeys(stored);
  return keys ? t("Settings ({keys})", { keys }) : t("Settings");
}

export interface ViewActions {
  setView(v: IslandViewName): void;
  /** "Cancel" on a dropped file: forgets it and goes back home. */
  cancelDrop(): void;
  collapse(): void;
  /** Folds a waiting card to the compact island without answering it. */
  foldApproval(): void;
  setFocus(id: string): void;
  openTerminal(): void;
  /** The ↗ button: opens whatever the focused pill points at. */
  openTarget(): void;
  openUrl(url: string): void;
  decide(d: "allow" | "deny"): void;
  /** Answers the question Claude Code asked: question text → chosen label. */
  answer(answers: Record<string, string | string[]>): void;
  /** Hands the pending request back to the terminal. */
  answerInTerminal(): void;
  toggleSound(): void;
  setVolume(v: number): void;
  setAutoClose(seconds: number): void;
  openSettingsWindow(): void;
  blip(): void;
  /** Wardrobe click: wears an item in its slot (or takes it off), or empties a slot / everything. */
  dress(change: Accessory | Slot | "all"): void;
  /** Wardrobe hover: shows an outfit on Groovy without keeping it; null ends it. */
  previewOutfit(outfit: Outfit | null): void;
  /** Wardrobe click on a look: keeps it. */
  chooseLook(look: Skin): void;
  /** Wardrobe hover on a look: shows it without keeping it; null ends it. */
  previewLook(look: Skin | null): void;
  /** Round 5 item 6: the hatchling chosen and his name, at the first hatching. */
  hatch(look: Skin, name: string): void;
}

export interface ViewHost {
  el: HTMLElement;
  sync(): void;
  /** Called when the view becomes active, for views with a text field. */
  focus?(): void;
  /** Called every frame while the view is on screen. True = needs another frame. */
  tick?(nowMs: number): boolean | void;
  /** Ctrl+O / Ctrl+E while the view is on screen (island/shortcuts.ts). */
  command?(command: ViewCommand): void;
  /** Shown in the top bar's capsule while the view is on (the chat's model chip). */
  headerItem?: HTMLElement;
}

// ── Shared pieces ─────────────────────────────────────────────────────────────

function card(wash: Wash, ...children: (Node | string)[]): HTMLElement {
  const el = h("div", { class: wash ? "card wash" : "card" }, ...children);
  if (wash) el.style.setProperty("--wash", washRGBA(wash));
  return el;
}

function btn(
  label: string | Msg,
  kind: "primary" | "secondary",
  onClick: () => void,
  kbd?: string,
): HTMLElement {
  return h(
    "button",
    { class: `btn ${kind}`, onclick: onClick },
    h("span", { text: label }),
    kbd ? h("span", { class: "kbd", text: kbd }) : null,
  );
}

/** AgentWho — coloured dot + task name + grey label. */
function agentWho(task: AgentTask | null, label: string): HTMLElement {
  const row = h("div", { class: "who-row" });
  if (task) {
    row.append(dot(task.color, 8), h("span", { class: "n", text: task.name }));
  }
  row.append(h("span", { text: label }));
  return row;
}

function stack(padLeft: number, padRight: number, ...children: Node[]): HTMLElement {
  const el = h("div", { class: "stack" }, ...children);
  el.style.padding = `4px ${padRight}px 4px ${padLeft}px`;
  return el;
}

// ── Header ────────────────────────────────────────────────────────────────────

export function buildHeader(actions: ViewActions): ViewHost {
  // Home: "Up next" and the tiles (round 3); the agents are one of the tiles.
  // The top bar is one small centred capsule (capsules, Dec 2026): the tabs,
  // the chat's model chip, then the gear and the sound; stroke icons at 16.
  const tabHome = h("button", { class: "tab", title: tl("Home"), onclick: () => go("home") }, stroke(STROKE.house, 16));
  const tabChat = h("button", { class: "tab", title: tl("Ask"), onclick: () => go("prompt") }, stroke(STROKE.chat, 16));
  const tabDrop = h("button", { class: "tab", title: tl("Drop"), onclick: () => go("upload") }, stroke(STROKE.plus, 16));

  // Round 4 item 2: the gear unfolds quick settings out of the island; a long
  // press, or "All settings →" in the panel, opens the Control Centre.
  const gearBtn = h("button", { class: "gear", "aria-label": tl("Quick settings") }, stroke(STROKE.gear, 16));
  let pressTimer = 0;
  let longPressed = false;
  gearBtn.addEventListener("pointerdown", () => {
    longPressed = false;
    pressTimer = window.setTimeout(() => {
      longPressed = true;
      actions.blip();
      void Bridge.openSettingsWindow();
    }, LONG_PRESS_MS);
  });
  for (const ev of ["pointerup", "pointerleave", "pointercancel"]) gearBtn.addEventListener(ev, () => window.clearTimeout(pressTimer));
  gearBtn.addEventListener("click", () => {
    if (longPressed) return;
    go(State.view === "settings" ? "home" : "settings");
  });
  const soundBtn = h("button", { class: "sound", title: tl("Mute"), onclick: () => actions.toggleSound() }, stroke(STROKE.speakerOn, 16));
  // Plan usage pills (off by default): before the gear, Claude first, as on the Mac.
  const claudePill = buildPlanPill(false);
  const codexPill = buildPlanPill(true);
  const planPills = h("div", { class: "plan-pills" }, claudePill.el, codexPill.el);
  let codexShown = false;

  function go(v: IslandViewName) {
    actions.blip();
    actions.setView(v);
  }

  // The chat's model chip goes here (island.ts, from the prompt view's headerItem).
  const slot = h("div", { class: "header-slot" });
  const el = h(
    "div",
    { id: "header" },
    h("div", { class: "top-cap" },
      h("div", { class: "tabs" }, tabHome, tabChat, tabDrop),
      slot,
      // While something listens, its badge sits here in the chip's place (island.ts syncLive).
      h("div", { class: "live-home" }),
      h("div", { class: "header-actions" }, planPills, h("div", { class: "gear-group" }, gearBtn), soundBtn),
    ),
  );
  const headerActions = el.querySelector(".header-actions") as HTMLElement;

  return {
    el,
    sync() {
      const v = State.view;
      tabHome.classList.toggle("on", v === "home" || v === "overview" || v === "empty");
      tabChat.classList.toggle("on", v === "prompt");
      tabDrop.classList.toggle("on", v === "upload");
      gearBtn.classList.toggle("on", v === "settings");
      gearBtn.title = settingsTitle(State.settings.shortcuts);
      const soundOn = !!State.settings.soundEnabled;
      if (soundBtn.dataset.on !== String(soundOn)) {
        soundBtn.dataset.on = String(soundOn);
        soundBtn.replaceChildren(stroke(soundOn ? STROKE.speakerOn : STROKE.speakerOff, 16));
      }
      slot.hidden = v !== "prompt" || !slot.firstChild;
      syncPlanPills();
      el.style.opacity = v === "confused" ? "0" : "1";
    },
  };

  function syncPlanPills() {
    const claudeOn = claudePillVisible();
    const codexOn = codexPillVisible();
    claudePill.el.style.display = claudeOn ? "" : "none";
    codexPill.el.style.display = codexOn ? "" : "none";
    planPills.classList.toggle("on", claudeOn || codexOn);
    // Both pills: the right side tightens so it still clears the screen edge.
    headerActions.classList.toggle("both-plans", claudeOn && codexOn);
    if (claudeOn) claudePill.sync();
    if (codexOn) codexPill.sync();
    // Codex is asked when its pill comes into view (stale answers only).
    const shown = codexOn && State.mode === "expanded";
    if (shown && !codexShown) refreshCodexPlanUsage();
    codexShown = shown;
  }
}

// ── Overview ──────────────────────────────────────────────────────────────────

function buildOverview(actions: ViewActions): ViewHost {
  /** The diff open in the left card (a FileDiff id), as activeDiffId on macOS. */
  let activeDiffId: number | null = null;
  const closeDiff = () => {
    if (activeDiffId == null) return;
    activeDiffId = null;
    State.notify();
  };
  const ticker = new Ticker((diffId) => {
    actions.blip();
    activeDiffId = diffId;
    State.notify();
  });
  const who = h("div", { class: "who" });
  const tickerBody = h("div", { class: "card-body" }, who, ticker.el);
  const leftBody = h("div", { class: "left-body" });
  const jump = h(
    "button",
    { class: "icon-btn jump", title: tl("Open"), onclick: () => actions.openTarget() },
    svg(ICONS.arrowUpRight, 8),
  );
  // Opened from a plan pill in the header: stands in for the tile's content.
  const plan = new PlanCard();
  let planTimer: number | null = null;
  // Spotify's card is kept and updated in place: the progress bar runs on,
  // and a slider being dragged must not be rebuilt under the pointer.
  const spotifyCard = buildSpotifyCard();

  // A tile's detail card (round 3 §8 A): ← back to Home, then what the tile
  // knows and can do, in one glass card. Groovy and the old pill grid are gone.
  const back = h("button", { class: "detail-back", title: tl("Back"), "aria-label": tl("Back"), onclick: () => { actions.blip(); actions.setView("home"); } },
    svg(ICONS.chevronLeft, 9, { stroke: 2.4 }), h("span", { text: tl("Home") }));
  // With an agent open, its fellow agents sit beside ← Home: one tap switches.
  const chips = h("div", { class: "detail-chips" });
  let chipKey = "";
  const el = h("div", { class: "view overview detail-view" },
    h("div", { class: "detail-card" }, h("div", { class: "detail-top" }, back, chips, jump), leftBody),
  );

  let detailOpen = false;
  let lastFocus: string | null = null;
  let mode: "ticker" | "card" | "plan" | "diff" | "spotify" | null = null;
  let cardKey = "";
  /** The list row highlighted at the last sync, to scroll only when it moves. */
  let shownSelection: number | null = null;

  // Leaving the overview or folding the island closes the diff, as on macOS.
  State.subscribe(() => {
    if (activeDiffId != null && (State.view !== "overview" || State.mode !== "expanded")) {
      activeDiffId = null;
    }
  });
  // Escape steps back out of the diff before it closes the island.
  window.addEventListener(
    "keydown",
    (e) => {
      if (e.key !== "Escape" || activeDiffId == null || State.view !== "overview") return;
      e.stopImmediatePropagation();
      closeDiff();
    },
    true,
  );

  const hooks: IntegrationCardHooks = {
    get detailOpen() {
      return detailOpen;
    },
    openDetail() {
      detailOpen = true;
      cardKey = "";
      State.notify();
    },
    closeDetail() {
      detailOpen = false;
      cardKey = "";
      State.notify();
    },
    openSettings: () => actions.openSettingsWindow(),
  };

  /** The countdowns move every 30 s while a card is open, and only then. */
  function syncPlanTimer(open: boolean) {
    const stop = () => {
      if (planTimer != null) window.clearInterval(planTimer);
      planTimer = null;
    };
    if (!open) return stop();
    if (planTimer != null) return;
    planTimer = window.setInterval(() => {
      if (planCardOpen() && State.mode === "expanded") State.notify();
      else stop();
    }, 30_000);
  }

  return {
    el,
    tick(nowMs: number) {
      if (mode !== "ticker") return false;
      ticker.tick(nowMs);
      return ticker.animating;
    },
    command(command) {
      if (command === "openSelection") {
        // Ctrl+O: what a click on the highlighted row does.
        if (mode !== "card" || State.cardSelection == null) return;
        openRow(listRows(leftBody)[State.cardSelection]);
        return;
      }
      // Ctrl+E (⌘E, islandToggleDiff): closes the diff that is open, else
      // opens the focused pill's latest edit.
      if (activeDiffId != null) {
        closeDiff();
        return;
      }
      const task = State.focusTask;
      const diffs = task ? State.sessionDiffs.get(task.id) : undefined;
      const last = diffs?.[diffs.length - 1];
      if (last?.id == null) return;
      activeDiffId = last.id;
      State.notify();
    },
    sync() {
      const task = State.focusTask;
      if (task?.id !== lastFocus) {
        lastFocus = task?.id ?? null;
        detailOpen = false;
        activeDiffId = null;
        cardKey = "";
        mode = null;
      }

      // A workspace or agent pill with a live session keeps the ticker; every
      // other pill shows its own card, exactly like IntegrationCardView.
      const sessionActive = task != null && hasSessionTicker(task);

      const planOpen = planCardOpen();
      if (mode === "plan" && !planOpen) {
        mode = null;
        cardKey = "";
      }
      syncPlanTimer(planOpen);

      // A diff that has since been dropped (cap, expiry, session end) just closes.
      const diff = task && activeDiffId != null ? State.findDiff(task.id, activeDiffId) : null;
      if (!diff) activeDiffId = null;

      if (planOpen) {
        if (mode !== "plan") {
          clear(leftBody);
          leftBody.append(plan.el);
          mode = "plan";
        }
        plan.sync();
      } else if (task && diff) {
        const key = `diff~${task.id}~${diff.id}`;
        if (key !== cardKey) {
          cardKey = key;
          mode = "diff";
          clear(leftBody);
          leftBody.append(buildDiffCard(diff, {
            dismiss: () => {
              actions.blip();
              closeDiff();
            },
            open: (path) => void Bridge.openFileInVSCode(path),
          }));
        }
      } else if (task && sessionActive) {
        if (mode !== "ticker") {
          clear(leftBody);
          leftBody.append(tickerBody);
          mode = "ticker";
          cardKey = "";
        }
        clear(who);
        // The agent's name is already the pill's: the label says what kind of
        // pill it is, as on the Mac (PillDefinition.sessionSubtitle).
        who.append(
          dot(task.color, 7),
          h("span", { class: "name", text: task.name }),
          h("span", { class: "tool", text: t(sessionSubtitle(task.id)) }),
        );
        if (task.steps.length > 1) {
          who.append(h("span", {
            class: "count",
            text: `${Math.min(task.stepIndex + 1, task.steps.length)}/${task.steps.length}`,
          }));
        }
        ticker.sync(task);
      } else if (task && task.id === SPOTIFY_ID) {
        // Its own card for every state: playing, idle, not installed.
        if (mode !== "spotify") {
          clear(leftBody);
          leftBody.append(spotifyCard.el);
          mode = "spotify";
          cardKey = "";
        }
        spotifyCard.sync();
      } else if (task) {
        const info = State.integrations[task.id];
        const key = [
          language(), task.id, task.color, detailOpen, task.state, task.steps.join("|"),
          info?.loaded, info?.error, info?.configured,
          JSON.stringify(info?.data ?? {}),
        ].join("~");
        if (key !== cardKey) {
          cardKey = key;
          mode = "card";
          clear(leftBody);
          leftBody.append(renderIntegrationCard(task, hooks));
        }
      }

      jump.style.display = detailOpen || mode === "plan" || mode === "diff" ? "none" : "";

      const agents = task && isAgentTask(task) ? State.tasks.filter(isAgentTask) : [];
      const key = agents.length > 1 ? agents.map((a) => `${a.id}:${a.color}:${a.state}:${a.id === task?.id}`).join("|") : "";
      if (key !== chipKey) {
        chipKey = key;
        clear(chips);
        if (key) {
          for (const a of agents) {
            chips.append(h("button", { class: a.id === task?.id ? "detail-chip on" : "detail-chip", onclick: () => actions.setFocus(a.id) },
              dot(a.color, 6), h("span", { text: a.id === "integration_claude" ? pillDefinition(a.id)!.name : a.name })));
          }
        }
      }

      // Ctrl+↓ Ctrl+↑ walk the open GitHub list (cardItemCount / cardSelection).
      const rows = mode === "card" ? listRows(leftBody) : [];
      State.cardItemCount = rows.length;
      if (State.cardSelection != null && State.cardSelection >= rows.length) State.cardSelection = null;
      highlightRow(rows, State.cardSelection, State.cardSelection !== shownSelection);
      shownSelection = State.cardSelection;

    },
  };
}

/**
 * IntegrationCardView.agentSessionActive: a workspace tool or an agent — or
 * any other tagged agent — with something going on.
 */
export function hasSessionTicker(task: AgentTask): boolean {
  // A pill made for an agent's session (Gemini CLI, Codex… not declared) only
  // exists while that session does: it keeps the ticker from the first event.
  if (task.source === "agent" && !task.isIntegration) return true;
  return isAgentTask(task) && (task.state !== "idle" || task.steps.length > 0);
}

// ── Empty ─────────────────────────────────────────────────────────────────────

function buildEmpty(actions: ViewActions): ViewHost {
  const body = h(
    "div",
    { class: "stack", style: "padding:0 18px 0 118px;flex-direction:row;align-items:center;gap:16px" },
    h(
      "div",
      { style: "display:flex;flex-direction:column;gap:5px" },
      h("div", { class: "title", text: tl("Nothing running right now.") }),
      h("div", { class: "sub", text: tl("Drop a file or window, or ask me anything.") }),
    ),
    h("div", { class: "grow" }),
    btn(tl("Ask Claude"), "primary", () => actions.setView("prompt")),
  );
  return { el: h("div", { class: "view" }, card(null, body)), sync() {} };
}

// ── Approval ──────────────────────────────────────────────────────────────────

/** How long a fresh permission card ignores clicks on its buttons. */
const CLICK_GUARD_MS = 600;

/**
 * The ⌃ in the corner of a waiting card: folds the island to its compact size
 * and leaves the request waiting — nothing is answered (Mac #290). Opening the
 * island again brings the card back.
 */
function foldButton(actions: ViewActions): HTMLElement {
  return h(
    "button",
    { class: "icon-btn fold", title: tl("Later — keep it waiting"), onclick: () => actions.foldApproval() },
    svg(ICONS.chevronUp, 8, { stroke: 2.4 }),
  );
}

function buildApproval(actions: ViewActions): ViewHost {
  const who = h("div");
  const code = h("div", { class: "code" });
  const row = h("div", { class: "actions" });
  const el = h("div", { class: "view" },
    card("amber", stack(116, 16, who, code, row), foldButton(actions)));
  let rowKey = "";
  // The card pops up under a cursor that was busy with something else: a click
  // meant for the window underneath must not land on Allow. Clicks in the first
  // moments after a new request appears are ignored.
  let shownFor: string | null = null;
  let shownAt = 0;
  const guarded = (d: "allow" | "deny") => () => {
    if (performance.now() - shownAt < CLICK_GUARD_MS) return;
    actions.decide(d);
  };
  return {
    el,
    sync() {
      const req = State.pendingApproval?.requestId ?? null;
      if (req !== shownFor) {
        shownFor = req;
        shownAt = performance.now();
      }
      clear(who);
      who.append(agentWho(State.focusTask, t("needs permission")));
      // The whole point of approving here rather than in the terminal: this line
      // is the command, the file path or the URL being authorised, not just the
      // name of the tool asking.
      code.textContent = State.pendingApproval?.command || State.pendingApproval?.tool || "…";
      // Two buttons, built once. Rebuilding them between a mouse-down and a
      // mouse-up would swallow the click, and there is nothing left to vary:
      // "Always" is gone until the remembered-rules list exists to back it.
      if (rowKey === "built") return;
      rowKey = "built";
      clear(row);
      row.append(
        btn(tl("Deny"), "secondary", guarded("deny"), "N"),
        btn(tl("Allow"), "primary", guarded("allow"), "Y"),
      );
    },
  };
}

// ── Question ──────────────────────────────────────────────────────────────────

function buildQuestion(actions: ViewActions): ViewHost {
  const who = h("div");
  const title = h("div", { class: "title question-text" });
  const row = h("div", { class: "actions options" });
  const fold = foldButton(actions);
  const el = h("div", { class: "view" }, card("cyan", stack(116, 16, who, title, row), fold));

  // Where we are in the request on screen: which question, what is answered so
  // far, and what is ticked in a pick-several question.
  let requestId = "";
  let index = 0;
  let answers: Record<string, string | string[]> = {};
  let picked = new Set<string>();
  // The buttons are only rebuilt when what they show changes: rebuilding them
  // between a mouse-down and a mouse-up would swallow the click.
  let rowKey = "";

  const next = (question: string, answer: string | string[], total: number) => {
    answers[question] = answer;
    picked = new Set();
    index += 1;
    if (index >= total) actions.answer(answers);
    else State.notify();
  };

  return {
    el,
    sync() {
      const questions = State.pendingApproval?.questions;
      clear(who);
      // Only a request that is waiting can be folded away and come back.
      fold.style.display = State.pendingApproval ? "" : "none";

      // A question that arrived as a notification has nothing to pick from.
      if (!questions) {
        who.append(agentWho(State.focusTask, t("is asking a question")));
        const task = State.focusTask;
        title.textContent = (task && lastTextStep(task.steps)) ?? t("Claude needs an answer.");
        if (rowKey !== "terminal") {
          rowKey = "terminal";
          clear(row);
          row.append(h("div", { class: "sub", text: tl("Answer it in your terminal.") }));
        }
        return;
      }

      if (State.pendingApproval!.requestId !== requestId) {
        requestId = State.pendingApproval!.requestId;
        index = 0;
        answers = {};
        picked = new Set();
      }
      const q = questions[Math.min(index, questions.length - 1)];
      const asking = questions.length > 1
        ? t("is asking ({index} of {total})", { index: index + 1, total: questions.length })
        : t("is asking");
      who.append(agentWho(State.focusTask, asking));
      title.textContent = q.question;
      title.title = q.question;

      const key = `${requestId}:${index}:${[...picked].join("|")}`;
      if (rowKey === key) return;
      rowKey = key;
      clear(row);
      for (const option of q.options) {
        const on = picked.has(option.label);
        const button = btn(option.label, on ? "primary" : "secondary", () => {
          if (!q.multiSelect) {
            next(q.question, option.label, questions.length);
            return;
          }
          if (on) picked.delete(option.label);
          else picked.add(option.label);
          State.notify();
        });
        if (option.description) button.title = option.description;
        row.append(button);
      }
      if (q.multiSelect) {
        const done = btn(tl("Done"), "primary", () => {
          if (picked.size > 0) next(q.question, [...picked], questions.length);
        });
        if (picked.size === 0) done.classList.add("off");
        row.append(done);
      }
      row.append(
        h("button", {
          class: "link-btn",
          style: "color:#8e939c",
          text: tl("Answer in terminal"),
          onclick: () => actions.answerInTerminal(),
        }),
      );
    },
  };
}

// ── Error ─────────────────────────────────────────────────────────────────────

function buildError(actions: ViewActions): ViewHost {
  const who = h("div");
  const title = h("div", { class: "title" });
  const detail = h("div", { class: "detail" });
  const row = h("div", { class: "actions" },
    btn(tl("Retry"), "primary", () => actions.setView(State.defaultView())),
    btn(tl("Open in n8n"), "secondary", () => actions.openUrl("")),
  );
  const el = h("div", { class: "view" }, card("red", stack(116, 16, who, title, detail, row)));
  return {
    el,
    sync() {
      const task = State.focusTask;
      clear(who);
      // agentWho already shows an agent's name: its label is just the kind.
      const whoLabel = task?.source === "n8n" ? "n8n" : task?.source === "agent" ? t("Agent") : "Claude Code";
      who.append(agentWho(task, whoLabel));
      title.textContent = task?.source === "n8n" ? t("Workflow stopped.") : t("Session stopped on an error.");
      detail.textContent = (task && lastTextStep(task.steps)) ?? t("No detail available.");
    },
  };
}

// ── Finished ──────────────────────────────────────────────────────────────────

function buildFinished(actions: ViewActions): ViewHost {
  const who = h("div");
  const title = h("div", { class: "title one-line" });
  const open = btn(tl("Open terminal"), "primary", () => actions.openTerminal());
  const row = h("div", { class: "actions" },
    open,
    btn(tl("OK"), "secondary", () => actions.collapse()),
  );
  const el = h("div", { class: "view" }, card("green", stack(116, 16, who, title, row)));
  return {
    el,
    sync() {
      clear(who);
      const agent = State.focusTask?.source === "agent";
      who.append(agentWho(State.focusTask, agent ? t("finished") : t("Claude Code finished")));
      // The final message, else the last step that is not a diff (FinishedView).
      const task = State.focusTask;
      title.textContent = task?.finalLine || (task && lastTextStep(task.steps)) || t("Session finished");
      // Sessions from the Claude desktop app live there, not in a terminal.
      const label = task?.id === "agent_claude-desktop" ? t("Open Claude") : t("Open terminal");
      const span = open.firstElementChild as HTMLElement;
      if (span.textContent !== label) span.textContent = label;
    },
  };
}

// ── Confused ──────────────────────────────────────────────────────────────────

function buildConfused(): ViewHost {
  const body = h(
    "div",
    { class: "stack", style: "padding:0 18px 0 128px" },
    h("div", { class: "title", text: tl("Too many hits at once.") }),
    h("div", { class: "sub", text: tl("Give me a sec — back to work in three seconds.") }),
  );
  return { el: h("div", { class: "view" }, card("pink", body)), sync() {} };
}

// ── Note ──────────────────────────────────────────────────────────────────────

function buildNote(): ViewHost {
  const title = h("div", { class: "title" });
  // A break reminder adds what to do and two buttons.
  const sub = h("div", { class: "sub" });
  const buttons = h(
    "div",
    { class: "row", style: "gap:8px;margin-top:6px" },
    btn(tl("Done"), "primary", () => BreakControl.done()),
    btn(tl("In 10 min"), "secondary", () => BreakControl.snooze()),
  );
  const reminderButtons = h(
    "div",
    { class: "row", style: "gap:8px;margin-top:6px" },
    btn(tl("Done"), "primary", () => ReminderControl.done()),
    btn(tl("In 10 min"), "secondary", () => ReminderControl.snooze()),
  );
  // The offline brain's setup offers a button, then shows its progress.
  const brainButtons = h(
    "div",
    { class: "row", style: "gap:8px;margin-top:6px" },
    btn(tl(BRAIN_STRINGS.setUp), "primary", () => void setUpBrain()),
    btn(tl(BRAIN_STRINGS.notNow), "secondary", () => dismissBrain()),
  );
  const el = h("div", { class: "view" }, card(null, h("div", { class: "stack", style: "padding:0 18px 0 98px" }, title, sub, buttons, reminderButtons, brainButtons)));
  return {
    el,
    sync() {
      title.textContent = State.noteMessage ?? "";
      const kind = State.breakDue;
      const brain = State.brainSetup;
      sub.textContent = kind ? t(BREAKS[kind].detail) : brain === "offer" ? t(BRAIN_STRINGS.offerDetail) : "";
      sub.style.display = sub.textContent ? "" : "none";
      buttons.style.display = kind ? "" : "none";
      reminderButtons.style.display = !kind && State.reminderDue ? "" : "none";
      brainButtons.style.display = brain === "offer" ? "" : "none";
    },
  };
}

// ── In-island settings ────────────────────────────────────────────────────────

function buildSettings(actions: ViewActions): ViewHost {
  const soundSwitch = h("button", { class: "switch", "aria-label": tl("Sound"), onclick: () => actions.toggleSound() });
  const volume = h("input", {
    type: "range", min: "0", max: "0.2", step: "0.005", "aria-label": tl("Volume"),
    oninput: (e: Event) => actions.setVolume(Number((e.target as HTMLInputElement).value)),
  }) as HTMLInputElement;
  const segButtons = AUTO_CLOSE_CHOICES.map((s) =>
    h("button", { onclick: () => actions.setAutoClose(s) }, s === 0 ? tl("When I leave") : s === CLICK_AWAY ? tl("Click away") : `${s} s`),
  );
  const aiLine = h("span", { class: "qs-status" });
  const okSwitch = h("button", { class: "switch", "aria-label": tl("« Hey Groovy »") });
  const okChecks = h("span", { class: "qs-status" });
  const voiceNote = h("div", { class: "qs-note" });
  let status: QuickStatus | null = null;

  okSwitch.addEventListener("click", async () => {
    const flow = await FlowBridge.status();
    if (!flow) return;
    actions.blip();
    await FlowBridge.setPrefs({ ...flow.prefs, voice: !flow.prefs.voice });
    void refresh();
  });

  const rows = h(
    "div",
    { class: "qs" },
    h("div", { class: "qs-row" }, soundSwitch, h("span", { class: "qs-label", text: tl("Sound") }), volume),
    h("div", { class: "qs-row" }, h("span", { class: "qs-label", text: tl("Island closes") }), h("div", { class: "seg qs-seg" }, ...segButtons)),
    h("div", { class: "qs-row" },
      h("span", { class: "qs-label", text: tl("AI") }), aiLine,
      h("button", { class: "link-btn qs-link", text: tl("Change"), onclick: () => void Bridge.openSettingsWindow("assistant") }),
    ),
    h("div", { class: "qs-row" }, okSwitch, h("span", { class: "qs-label", text: tl("« Hey Groovy »") }), okChecks),
    // Capsules (Dec 2026): the voice line and "All settings" share a caption row under the capsules.
    h("div", { class: "qs-foot" },
      voiceNote,
      h("button", { class: "link-btn qs-all", text: tl("All settings →"), onclick: () => actions.openSettingsWindow() }),
    ),
  );

  async function refresh() {
    status = await FlowBridge.quickStatus();
    draw();
  }

  function draw() {
    clear(aiLine);
    const ai = status?.ai ?? [];
    if (!ai.some((a) => a.state === "ready")) aiLine.append(h("span", { class: "qs-bad", text: t("No AI yet") }));
    ai.forEach((a, i) => {
      if (i > 0 || !ai.some((x) => x.state === "ready")) aiLine.append(h("span", { class: "qs-sep", text: " · " }));
      const good = a.state === "ready" || a.state === "on";
      const text = a.state === "ready" ? t("{name} ✓ connected", { name: a.name })
        : a.state === "no key" ? t("{name}: no key", { name: a.name })
        : a.state === "on" ? t("{name}: on", { name: a.name })
        : t("{name}: off", { name: a.name });
      aiLine.append(h("span", { class: good ? "qs-good" : "qs-dim", text }));
    });
    const ok = status?.ok;
    okSwitch.classList.toggle("on", !!ok?.on);
    clear(okChecks);
    if (ok) {
      const mic = !ok.micError && !!ok.mic;
      okChecks.append(
        h("span", { class: mic ? "qs-good" : "qs-bad", text: `${mic ? "✓" : "✗"} ${t("Microphone")}` }),
        h("span", { class: "qs-sep", text: " · " }),
        h("span", { class: ok.speech ? "qs-good" : "qs-bad", text: `${ok.speech ? "✓" : "✗"} ${t("Speech model")}` }),
      );
    }
    voiceNote.textContent = status?.voice === "fish" ? t("Groovy speaks with Fish Audio.")
      : status?.voice === "kokoro" ? t("Groovy speaks with Kokoro, offline.")
      : t("Groovy speaks with Windows' own voice.");
  }

  // The first unfold used to drop one frame (CI's frame test: 47–63 ms, never
  // on later opens): the status lines' ✓ / ✗ / « » were shaped for the first
  // time just then, and Windows looked up a fallback font for them. Shape
  // them once while idle at start, and fill the lines then too.
  const warm = h("span", { class: "qs-warm", "aria-hidden": "true", text: "✓ ✗ · « » →" });
  const el = h("div", { class: "view qs-view" }, card(null, h("div", { class: "stack qs-stack" }, rows)), h("div", { class: "face-slot qs-face", "aria-hidden": "true" }), warm);
  const idle = (fn: () => void) => (typeof requestIdleCallback === "function" ? requestIdleCallback(fn, { timeout: 3000 }) : setTimeout(fn, 1500));
  idle(() => void refresh());

  let wasShown = false;
  return {
    el,
    sync() {
      const s = State.settings;
      soundSwitch.classList.toggle("on", s.soundEnabled);
      volume.value = String(s.soundVolume);
      volume.style.opacity = s.soundEnabled ? "1" : "0.4";
      const chosen = nearestChoice(s.autoCloseInterval);
      segButtons.forEach((b, i) => b.classList.toggle("on", chosen === AUTO_CLOSE_CHOICES[i]));
      // Fresh each time it unfolds: the AI, the microphone and the voice may have changed.
      const shown = State.view === "settings" && State.mode === "expanded";
      if (shown && !wasShown) void refresh();
      wasShown = shown;
    },
  };
}

// ── Placeholders filled in later stages ───────────────────────────────────────

function buildPlaceholder(title: Msg, sub: string): ViewHost {
  const body = h(
    "div",
    { class: "stack", style: "padding:0 18px 0 118px" },
    h("div", { class: "title", text: title }),
    h("div", { class: "sub", text: sub }),
  );
  return { el: h("div", { class: "view" }, card(null, body)), sync() {} };
}

// ── Registry ──────────────────────────────────────────────────────────────────

/**
 * Round 4F item 9: a view whose code is its own chunk, loaded the first time
 * the island shows it (not at start). Until then an empty view stands in; the
 * island reads `el` at every sync, so the real one takes its place.
 */
export function lazyView(load: () => Promise<ViewHost>): ViewHost {
  let real: ViewHost | null = null;
  const standIn = h("div", { class: "view" });
  const get = once(load);
  return {
    get el() {
      return real?.el ?? standIn;
    },
    sync() {
      if (real) return real.sync();
      void get().then((view) => {
        if (real) return;
        real = view;
        view.el.classList.toggle("on", standIn.classList.contains("on"));
        standIn.replaceWith(view.el);
        State.notify();
      });
    },
    focus: () => real?.focus?.(),
    tick: (nowMs: number) => real?.tick?.(nowMs),
    command: (c: ViewCommand) => real?.command?.(c),
  };
}

export function buildViews(
  actions: ViewActions,
  onChatHeightChange: () => void,
): Map<IslandViewName, ViewHost> {
  const map = new Map<IslandViewName, ViewHost>();
  map.set("overview", buildOverview(actions));
  map.set("empty", buildEmpty(actions));
  map.set("approval", buildApproval(actions));
  map.set("question", buildQuestion(actions));
  map.set("error", buildError(actions));
  map.set("finished", buildFinished(actions));
  map.set("confused", buildConfused());
  map.set("note", buildNote());
  map.set("settings", buildSettings(actions));
  map.set("prompt", buildPrompt(onChatHeightChange));
  map.set("upload", buildUpload());
  map.set("uploading", buildUploading());
  map.set("choose", buildChoose(actions));
  // The Monday recap is seen once a week: its code (and the share picture's) loads when it opens.
  map.set("recap", lazyView(() => import("./recap").then((m) => m.buildRecap(actions))));
  map.set("wardrobe", buildWardrobe(actions));
  map.set("hatch", buildHatch(actions));
  map.set("home", buildHome(actions));
  map.set("notify", buildNotify((v) => actions.setView(v), () => actions.collapse()));
  // Not in the Windows v1: sending a file by email, window attach + web result.
  map.set("mail", buildPlaceholder(tl("Sending by email isn't in this version."), ""));
  map.set("searching", buildPlaceholder(tl("Claude is searching…"), ""));
  map.set("result", buildPlaceholder(tl("Result"), ""));
  return map;
}
