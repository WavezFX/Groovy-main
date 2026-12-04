// "My island" tiles (FIXES_ROUND1 item 4): what each tile the user chose shows
// and opens — their apps, websites and folders, services, mail, music, agents,
// reminders and the PC's state — drawn in the home view's grid (views/home.ts),
// and the pop-up for Groovy's messages and a new mail.

import { Bridge, type MailInbox, type MailMessage } from "../core/bridge";
import type { IslandViewName } from "../core/layout";
import { isAgentTask, pillDefinition } from "../core/pills";
import { Spotify } from "../core/spotify";
import { Instagram, INSTAGRAM_COLOR, instagramFace } from "../instagram/store";
import { Discord, DISCORD_COLOR, WATCH_EVERY_MS, discordFace } from "../core/discord";
import { COMPACT_EVERY_MS, Creative, CREATIVE_COLOR, creativeFace } from "../core/creative";
import { State } from "../core/state";
import { currentTiles, shortAppName, type Tile } from "../core/tiles";
import { t } from "../i18n/i18n";
import { showError } from "./toast";
import { h } from "./dom";
import { icon } from "../hub/ui";
import { Notices, noticeIcon } from "../island/live";
import type { ViewHost } from "./views";
import type { Expanded } from "../core/home";

/** A new mail from Windows' notification feed (island_tiles.rs). */
export interface MailNote {
  id: number;
  app: string;
  title: string;
  body: string;
  appId: string;
}

/** The newest mail first; at most five kept, in memory only. */
export const Mail = {
  notes: [] as MailNote[],
  /** The connected accounts' inboxes as last checked (mail/; round 3C item 5). */
  inboxes: [] as MailInbox[],
  unread(): number {
    return this.inboxes.reduce((n, i) => n + i.unread, 0);
  },
  /** The newest unread message across the accounts. */
  newestUnread(): MailMessage | null {
    return this.inboxes.flatMap((i) => i.messages).filter((m) => m.unread).sort((a, b) => b.at - a.at)[0] ?? null;
  },
  push(n: MailNote) {
    this.notes = [n, ...this.notes.filter((x) => x.id !== n.id)].slice(0, 5);
  },
};


let system: { cpu: number; mem: number } | null = null;
let systemAt = 0;
let nextReminder: { text: string; dueAt: number } | null = null;
let remindersAt = 0;
/** The newest clipboard item, as last read (round 3N item 3); only read while the switch is on. */
let latestClip: string | null = null;
let clipAt = 0;

/** The PC's load and the next reminder, read at most every 30 s and 60 s. */
export function refreshSlowData(onChange: () => void) {
  const now = Date.now();
  if (now - systemAt > 30_000) {
    systemAt = now;
    void Bridge.systemStatus().then((s) => {
      if (!s) return;
      system = { cpu: Math.round(s.cpuUsage), mem: Math.round((1 - s.memoryAvailable / Math.max(1, s.memoryTotal)) * 100) };
      onChange();
    });
  }
  if (State.settings.clipboardHistory === true && now - clipAt > 5_000) {
    clipAt = now;
    void Bridge.clipboardHistory().then((list) => {
      const first = list[0]?.text.replace(/\s+/g, " ").trim() ?? null;
      if (first !== latestClip) {
        latestClip = first;
        onChange();
      }
    }, () => {});
  }
  if (now - remindersAt > 60_000) {
    remindersAt = now;
    void Bridge.taskList(false).then((list) => {
      const next = list.filter((x) => !x.done && x.dueAt).sort((a, b) => (a.dueAt ?? 0) - (b.dueAt ?? 0))[0];
      nextReminder = next?.dueAt ? { text: next.text, dueAt: next.dueAt * 1000 } : null;
      onChange();
    }, () => {});
  }
}

/** The next refresh reads the reminders and the PC again (after a panel changed them). */
export function forgetSlowData() {
  remindersAt = 0;
  systemAt = 0;
  clipAt = 0;
}

let discordAt = 0;
/** The Discord tile is on screen: renew discord.rs's lease (round 6 item 1), at most every 10 s. */
export function watchDiscord(now_ = false) {
  const now = Date.now();
  if (!now_ && now - discordAt < WATCH_EVERY_MS) return;
  discordAt = now;
  void Bridge.discordWatch().then((s) => {
    if (!s) return;
    Discord.set(s);
    State.notify();
  });
}

let creativeAt = 0;
/** The Creative apps tile is on screen: one look at the apps' folders, at most every 20 s (round 8). */
export function watchCreative(now_ = false) {
  const now = Date.now();
  if (!now_ && now - creativeAt < COMPACT_EVERY_MS) return;
  creativeAt = now;
  void Bridge.creativeState().then((s) => {
    Creative.set(s);
    State.notify();
  });
}

/** Grows a tile in place on the island's tiles (round 3D item 8). */
function openPanel(name: Expanded, setView: (v: IslandViewName) => void) {
  State.homeExpanded = name;
  if (State.view !== "home") setView("home");
  else State.notify();
}

function initial(label: string): string {
  return (label.trim()[0] ?? "?").toUpperCase();
}

/** The next reminder with a time, as last read. */
export function upcomingReminder(): { text: string; dueAt: number } | null {
  return nextReminder;
}

export interface TileFace {
  icon: string;
  color: string;
  title: string;
  sub: string;
  open: () => void;
}

export function face(tile: Tile, setView: (v: IslandViewName) => void): TileFace {
  const label = tile.label || tile.target.split(/[\\/]/).pop()?.replace(/\.(lnk|exe|url)$/i, "") || "";
  switch (tile.kind) {
    case "app":
    case "site":
    case "folder":
      return {
        icon: tile.kind === "site" ? "🌐" : tile.kind === "folder" ? "📁" : initial(label),
        color: tile.kind === "site" ? "#3B9EFF" : tile.kind === "folder" ? "#F7B32B" : "#A78BFA",
        title: tile.kind === "site" ? (tile.label || tile.target.replace(/^https?:\/\//, "").split("/")[0]) : tile.label || shortAppName(label),
        sub: tile.kind === "app" ? t("App") : tile.kind === "site" ? t("Website") : t("Folder"),
        open: () => void Bridge.islandLaunch(tile.kind, tile.target).catch(showError),
      };
    case "service": {
      const def = pillDefinition(tile.target);
      return {
        icon: initial(def?.name ?? tile.target),
        color: def?.color ?? "#8E939C",
        title: tile.label || def?.name || tile.target,
        sub: t("Service"),
        open: () => {
          State.focusId = tile.target;
          setView("overview");
        },
      };
    }
    case "mail": {
      const last = Mail.notes[0];
      // Connected accounts first: the unread count and the newest unread.
      if (Mail.inboxes.length) {
        const unread = Mail.unread();
        const top = Mail.newestUnread();
        return {
          icon: "✉",
          color: "#3B9EFF",
          title: unread ? t("Mail · {n} unread", { n: unread }) : t("Mail"),
          sub: top ? `${top.from}: ${top.subject}` : t("No new emails"),
          open: () => openPanel("mail", setView),
        };
      }
      return {
        icon: "✉",
        color: "#3B9EFF",
        title: last ? last.title || last.app : t("Mail"),
        sub: last ? last.body || last.app : t("New mail pops up here"),
        open: () => openPanel("mail", setView),
      };
    }
    case "music": {
      const s = Spotify.state;
      return {
        icon: "♪",
        color: "#1DB954",
        title: s.track ? s.track.title : t("Spotify"),
        sub: s.track ? s.track.artist : s.installed || s.running ? t("Play something in the Spotify app and it appears here") : t("Get Spotify"),
        // Opens Spotify, or its Microsoft Store page when it isn't installed (spotify.rs).
        // The full player in the island; it offers Spotify itself when there's nothing to play.
        open: () => openPanel("music", setView),
      };
    }
    case "agents": {
      const busy = State.tasks.filter((x) => !x.isIntegration || x.state !== "idle").length;
      return {
        icon: "⌘",
        color: "#E07950",
        title: t("Agents"),
        sub: busy ? t("{n} at work", { n: busy }) : t("Claude Code, Codex…"),
        open: () => {
          // The busiest agent first: the one asking, then the one working.
          const agents = State.tasks.filter(isAgentTask);
          const pick = agents.find((x) => x.pillBadge === "approval") ?? agents.find((x) => x.state !== "idle") ?? agents[0];
          if (pick) State.focusId = pick.id;
          setView("overview");
        },
      };
    }
    case "reminders":
      return {
        icon: "⏰",
        color: "#F7B32B",
        title: t("Reminders"),
        sub: nextReminder?.text ?? t("Nothing due"),
        open: () => openPanel("reminders", setView),
      };
    case "clipboard":
      return {
        icon: "📋",
        color: "#60A5FA",
        title: t("Clipboard"),
        sub: latestClip ?? t("Nothing copied yet."),
        open: () => openPanel("clipboard", setView),
      };
    case "instagram": {
      const on = State.settings.instagram?.on === true;
      const f = instagramFace(Instagram.dms, on, t);
      const d = Instagram.dms[0];
      return {
        icon: "◎",
        color: INSTAGRAM_COLOR,
        title: f.title,
        sub: f.sub,
        // The newest sender's chat (straight to it when their username is known), else the DMs list.
        open: () => void Bridge.instagramOpen(on && d ? d.username ?? d.sender : "").catch(showError),
      };
    }
    case "discord": {
      watchDiscord();
      const f = discordFace(Discord.state);
      return { icon: "🎧", color: DISCORD_COLOR, title: f.title, sub: f.sub, open: () => openPanel("discord", setView) };
    }
    case "creative": {
      watchCreative();
      const f = creativeFace(Creative.state, Creative.loaded);
      return { icon: "🎬", color: CREATIVE_COLOR, title: f.title, sub: f.sub, open: () => openPanel("creative", setView) };
    }
    case "system":
      return {
        icon: "▤",
        color: "#34D399",
        title: t("This PC"),
        sub: system ? t("CPU {cpu} % · memory {mem} %", { cpu: system.cpu, mem: system.mem }) : "…",
        open: () => openPanel("system", setView),
      };
  }
}

/**
 * The pop-up for Groovy's own messages (flow/live.rs: what the bottom pill
 * used to say) and for a new mail: who or what, Open or the message's button,
 * and Dismiss. Groovy's messages come first.
 */
export function buildNotify(setView: (v: IslandViewName) => void, collapse: () => void): ViewHost {
  const who = h("b", {});
  const what = h("div", { class: "notify-body" });
  const app = h("div", { class: "notify-app" });
  const mark = h("span", { class: "notify-icon" });
  const open = h("button", { class: "primary", text: t("Open") });
  const dismiss = h("button", { text: t("Dismiss") });
  const after = () => {
    if (Notices.current || Mail.notes.length) setView("notify");
    else setView("home");
  };
  open.addEventListener("click", () => {
    const notice = Notices.current;
    if (notice) {
      Notices.act(notice.id);
      collapse();
      return;
    }
    const n = Mail.notes[0];
    if (n) void Bridge.mailOpen(n.appId).catch(showError);
    collapse();
  });
  dismiss.addEventListener("click", () => {
    const notice = Notices.current;
    if (notice) Notices.dismiss(notice.id);
    else Mail.notes.shift();
    after();
  });
  const el = h("div", { class: "view notify-view" },
    h("div", { class: "notify-card" }, app, who, what, h("div", { class: "notify-actions" }, open, dismiss)),
  );
  return {
    el,
    sync() {
      const notice = Notices.current;
      if (notice) {
        mark.replaceChildren(icon(noticeIcon(notice.icon)));
        mark.style.color = notice.tint;
        app.replaceChildren(mark, document.createTextNode("Groovy"));
        who.textContent = "";
        what.textContent = notice.text;
        what.classList.add("notice");
        open.textContent = notice.action ?? "";
        open.hidden = !notice.action;
        return;
      }
      const n = Mail.notes[0];
      what.classList.remove("notice");
      app.textContent = n ? `✉ ${n.app}` : "";
      who.textContent = n?.title ?? "";
      what.textContent = n?.body ?? "";
      open.textContent = t("Open");
      open.hidden = !n;
    },
  };
}

/** Whether a mail notification should pop up: the island has a Mail tile. */
export function wantsMail(): boolean {
  return currentTiles(State.settings).tiles.some((x) => x.kind === "mail");
}

