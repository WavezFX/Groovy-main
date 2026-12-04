// Round 6 (FIXES_ROUND6.md): the Discord tile's data — what discord.rs
// reports over the local RPC pipe (voice state, channel, who's speaking) and
// Discord's Windows notifications — and the pure rules the views follow.

import { t } from "../i18n/i18n";

export const DISCORD_COLOR = "#5865F2";
/** How often the visible tile renews discord.rs's 20 s lease. */
export const WATCH_EVERY_MS = 10_000;

export interface DiscordMember { id: string; name: string; speaking: boolean; muted: boolean; deafened: boolean; me: boolean }
export interface DiscordNote {
  id: number; title: string; body: string;
  /** Who wrote it, and where: the server (or group) and channel; "" place for a DM. */
  who: string; place: string; channel: string;
}
export interface DiscordChannel { id: string; name: string; guildId: string | null }
export interface DiscordState {
  /** "off", "not-set-up", "not-running", "needs-auth", "refused" or "ready". */
  status: string;
  message: string;
  mute: boolean;
  deaf: boolean;
  channel: DiscordChannel | null;
  members: DiscordMember[];
  notes: DiscordNote[];
  setUp: boolean;
  authorised: boolean;
  /** The Discord account Groovy is approved for. */
  user: string | null;
  /** Notifications since the tile was last opened. */
  unread: number;
  /** The server's other voice channels (the tile's quick hop). */
  nearby: DiscordChannel[];
}

export const EMPTY_DISCORD: DiscordState = {
  status: "off", message: "", mute: false, deaf: false, channel: null, members: [], notes: [], setUp: false, authorised: false, user: null, unread: 0, nearby: [],
};

/** Untrusted event data → a state; anything malformed becomes the empty state's value. */
export function parseDiscord(raw: unknown): DiscordState {
  const o = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const str = (v: unknown) => (typeof v === "string" ? v : "");
  const ch = o.channel && typeof o.channel === "object" ? (o.channel as Record<string, unknown>) : null;
  const members = Array.isArray(o.members) ? o.members.filter((m) => m && typeof m === "object").slice(0, 99).map((m) => {
    const r = m as Record<string, unknown>;
    return { id: str(r.id), name: str(r.name).slice(0, 60), speaking: r.speaking === true, muted: r.muted === true, deafened: r.deafened === true, me: r.me === true };
  }) : [];
  const notes = Array.isArray(o.notes) ? o.notes.filter((n) => n && typeof n === "object").slice(0, 20).map((n) => {
    const r = n as Record<string, unknown>;
    const title = str(r.title).slice(0, 120);
    return { id: typeof r.id === "number" ? r.id : 0, title, body: str(r.body).slice(0, 400), who: str(r.who).slice(0, 120) || title, place: str(r.place).slice(0, 120), channel: str(r.channel).slice(0, 120) };
  }) : [];
  const chan = (c: unknown): DiscordChannel | null => {
    if (!c || typeof c !== "object") return null;
    const r = c as Record<string, unknown>;
    return { id: str(r.id), name: str(r.name).slice(0, 100), guildId: typeof r.guildId === "string" ? r.guildId : null };
  };
  return {
    status: str(o.status) || "off",
    message: str(o.message),
    mute: o.mute === true,
    deaf: o.deaf === true,
    channel: ch ? chan(ch) : null,
    members,
    notes,
    setUp: o.setUp === true,
    authorised: o.authorised === true,
    user: typeof o.user === "string" && o.user ? o.user.slice(0, 60) : null,
    unread: typeof o.unread === "number" && o.unread > 0 ? Math.min(99, Math.floor(o.unread)) : 0,
    nearby: Array.isArray(o.nearby) ? o.nearby.map(chan).filter((c): c is DiscordChannel => c !== null && c.id !== "").slice(0, 6) : [],
  };
}

/** The store the tile and its grown panel read. */
export const Discord = {
  state: EMPTY_DISCORD as DiscordState,
  set(raw: unknown) {
    this.state = parseDiscord(raw);
  },
};

/** Notifications grouped by where they came from: each server or group, and direct messages; newest group first. */
export function groupNotes(notes: DiscordNote[]): { place: string; label: string; notes: DiscordNote[] }[] {
  const out: { place: string; label: string; notes: DiscordNote[] }[] = [];
  for (const n of notes) {
    let g = out.find((x) => x.place === n.place);
    if (!g) out.push(g = { place: n.place, label: n.place || t("Direct messages"), notes: [] });
    g.notes.push(n);
  }
  return out;
}

/** Who's talking, not counting the user. */
export function speakers(s: DiscordState): string[] {
  return s.members.filter((m) => m.speaking && !m.me).map((m) => m.name);
}

/** The compact tile: a title and a line under it. */
export function discordFace(s: DiscordState): { title: string; sub: string } {
  const f = face(s);
  return s.unread > 0 && s.setUp ? { title: f.title, sub: `${t("{n} new", { n: s.unread })} · ${f.sub}` } : f;
}

function face(s: DiscordState): { title: string; sub: string } {
  const note = s.notes[0];
  if (!s.setUp) return { title: "Discord", sub: t("Set up in Settings → Discord") };
  if (!s.authorised || s.status === "needs-auth") return { title: "Discord", sub: t("Connect in Settings → Discord") };
  if (s.status === "not-running") return { title: "Discord", sub: note ? `${note.title}: ${note.body}` : t("Discord isn't open.") };
  if (s.status === "bad-client-id") return { title: "Discord", sub: s.message || t("Set up in Settings → Discord") };
  if (s.status === "refused") return { title: "Discord", sub: s.message || t("Discord refused voice control.") };
  if (!s.channel) return { title: "Discord", sub: note ? `${note.title}: ${note.body}` : t("Not in a call") };
  const who = speakers(s);
  const sub = s.deaf ? t("Deafened") : s.mute ? t("Muted") : who.length ? t("Speaking: {names}.", { names: who.join(", ") }) : t("{n} in the call", { n: s.members.length });
  return { title: s.channel.name ? `🔊 ${s.channel.name}` : "Discord", sub };
}

// ── Settings → Discord's live checklist (round 8 item 2) ─────────────────────

export interface DiscordCheck {
  installed: boolean; running: boolean; setUp: boolean; authorised: boolean; working: boolean;
  user: string | null; channel: string | null; message: string;
}

/** Untrusted check from Rust → a checklist; anything malformed is "not done". */
export function parseCheck(raw: unknown): DiscordCheck {
  const o = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const str = (v: unknown) => (typeof v === "string" && v ? v.slice(0, 200) : null);
  return {
    installed: o.installed === true, running: o.running === true, setUp: o.setUp === true,
    authorised: o.authorised === true, working: o.working === true,
    user: str(o.user), channel: str(o.channel), message: str(o.message) ?? "",
  };
}

/** Which step is next (1-4), or 0 when all four are done. */
export function nextStep(c: DiscordCheck): number {
  if (!c.running) return 1;
  if (!c.setUp) return 2;
  if (!c.authorised) return 3;
  return c.working ? 0 : 4;
}
