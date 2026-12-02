// Round 6 (FIXES_ROUND6.md): the Discord tile — untrusted state from
// discord.rs, the compact face, and the tile kind on the island.
import assert from "node:assert/strict";
import { test } from "node:test";
import { EMPTY_DISCORD, discordFace, groupNotes, nextStep, parseCheck, parseDiscord, speakers } from "../src/core/discord.ts";
import { parseTiles, tile } from "../src/core/tiles.ts";
import { expandsTo } from "../src/core/home.ts";

const ready = (more = {}) => parseDiscord({
  status: "ready", setUp: true, authorised: true, mute: false, deaf: false,
  channel: { id: "c", name: "General", guildId: "g" },
  members: [{ id: "1", name: "Me", me: true, speaking: true }, { id: "2", name: "Sam", speaking: true }, { id: "3", name: "Alex" }],
  notes: [],
  ...more,
});

test("malformed state from Rust becomes the empty state", () => {
  assert.deepEqual(parseDiscord(null), EMPTY_DISCORD);
  assert.deepEqual(parseDiscord({ members: "x", notes: [1, null], channel: 5 }).members, []);
  const s = parseDiscord({ members: [{ id: "1", name: "a".repeat(200), speaking: "yes" }] });
  assert.equal(s.members[0].name.length, 60);
  assert.equal(s.members[0].speaking, false);
});

test("the compact face: speaking, muted, deafened", () => {
  assert.deepEqual(speakers(ready()), ["Sam"], "the user isn't listed as a speaker");
  assert.equal(discordFace(ready()).title, "🔊 General");
  assert.match(discordFace(ready()).sub, /Sam/);
  assert.match(discordFace(ready({ mute: true })).sub, /Muted/);
  assert.match(discordFace(ready({ mute: true, deaf: true })).sub, /Deafened/);
  assert.match(discordFace(ready({ channel: null, members: [] })).sub, /Not in a call/);
});

test("the face says what's missing: set up, connect, Discord closed", () => {
  assert.match(discordFace(parseDiscord({ status: "not-set-up" })).sub, /Settings → Discord/);
  assert.match(discordFace(parseDiscord({ status: "needs-auth", setUp: true })).sub, /Connect/);
  assert.match(discordFace(parseDiscord({ status: "not-running", setUp: true, authorised: true })).sub, /isn't open/);
  // A message shows even when Discord's voice can't be reached.
  const n = parseDiscord({ status: "not-running", setUp: true, authorised: true, notes: [{ id: 1, title: "Sam", body: "hi" }] });
  assert.equal(discordFace(n).sub, "Sam: hi");
});

test("the Discord tile is one of a kind, kept by parseTiles, and grows", () => {
  const t = parseTiles({ preset: "custom", tiles: [{ kind: "discord", target: "" }, { kind: "discord", target: "" }, { kind: "discord", target: "x" }] });
  assert.deepEqual(t.tiles.map((x) => x.id), ["discord"]);
  assert.equal(expandsTo(tile("discord")), "discord");
});

test("Discord's notifications aren't mail, and notes are capped at twenty", async () => {
  const { isMailNotification } = await import("../src/core/tiles.ts");
  assert.equal(isMailNotification("Discord", []), false);
  const notes = Array.from({ length: 29 }, (_, i) => ({ id: i, title: "Sam", body: "hi" }));
  assert.equal(parseDiscord({ notes }).notes.length, 20);
});

// Round 8 item 2: grouped messages, unread count, quick hop, the setup checklist.
test("messages are grouped by server, group and direct messages", () => {
  const s = parseDiscord({ notes: [
    { id: 1, title: "Sam (#general, Fans)", who: "Sam", place: "Fans", channel: "#general", body: "a" },
    { id: 2, title: "Jo", who: "Jo", place: "", channel: "", body: "b" },
    { id: 3, title: "Rae (#art, Fans)", who: "Rae", place: "Fans", channel: "#art", body: "c" },
    { id: 4, title: "Old", body: "no who from an older Groovy" },
  ] });
  const g = groupNotes(s.notes);
  assert.deepEqual(g.map((x) => [x.label, x.notes.map((n) => n.id)]), [["Fans", [1, 3]], ["Direct messages", [2, 4]]]);
  assert.equal(s.notes[3].who, "Old", "the title stands in for who");
});

test("the unread count shows on the face; the quick hop drops bad channels", () => {
  assert.match(discordFace(ready({ unread: 3 })).sub, /^3 new · /);
  assert.equal(parseDiscord({ unread: -2 }).unread, 0);
  assert.equal(parseDiscord({ unread: 500 }).unread, 99);
  const s = parseDiscord({ nearby: [{ id: "c2", name: "Gaming" }, { name: "no id" }, 5, null] });
  assert.deepEqual(s.nearby.map((c) => c.name), ["Gaming"]);
  assert.match(discordFace(ready({ status: "bad-client-id", message: "Discord doesn't know that client ID" })).sub, /client ID/);
});

test("the setup checklist says which step is next", () => {
  const c = (o) => parseCheck(o);
  assert.equal(nextStep(c({})), 1, "Discord isn't open");
  assert.equal(nextStep(c({ running: true })), 2);
  assert.equal(nextStep(c({ running: true, setUp: true })), 3);
  assert.equal(nextStep(c({ running: true, setUp: true, authorised: true })), 4);
  assert.equal(nextStep(c({ running: true, setUp: true, authorised: true, working: true })), 0);
  assert.equal(c({ user: 5, message: null }).user, null);
});
