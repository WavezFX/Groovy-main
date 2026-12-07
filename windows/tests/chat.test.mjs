// The chat view (src/views/chat.ts) on a fake DOM, through the real bridge:
// the model switcher asks for a provider's models only once it is picked and
// has a key, picking saves the settings, and a streamed answer grows in place.

import { beforeEach, test } from "node:test";
import assert from "node:assert/strict";
import { installFakeDom } from "./fakedom.mjs";
import { calls, emit, internals, sent } from "./tauri.mjs";

installFakeDom();
const { buildPrompt } = await import("../src/views/chat.ts");
const { DEFAULT_SETTINGS, State } = await import("../src/core/state.ts");

/** What the mocked Rust side answers, by command. */
let answers;
const plainInvoke = internals.invoke;
internals.invoke = async (cmd, args) => {
  const result = await plainInvoke(cmd, args);
  if (cmd in answers) return typeof answers[cmd] === "function" ? answers[cmd](args) : answers[cmd];
  return result;
};

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

let view;
beforeEach(() => {
  calls.length = 0;
  answers = {};
  State.settings = { ...DEFAULT_SETTINGS, chatModels: {} };
  State.chatHistory = [];
  State.stateOverride = null;
  State.view = "prompt";
  State.droppedFile = null;
  view = buildPrompt(() => {});
  view.sync();
});

// The model chip lives in the top bar's capsule (capsules, Dec 2026): the view hands it over as headerItem.
const $ = (cls) => view.el.querySelector(cls) ?? (view.headerItem?.classList.contains(cls.slice(1)) ? view.headerItem : view.headerItem?.querySelector(cls)) ?? null;
const chips = () => view.el.find(".picker-chip").map((c) => c.textContent);
const models = () => view.el.find(".picker-model").map((m) => m.textContent);

test("the model button shows the active provider's model", () => {
  assert.equal($(".model-name").textContent, "claude-opus-5");
  State.settings = { ...State.settings, chatProvider: "google" };
  view.sync();
  assert.equal($(".model-name").textContent, "gemini-2.0-flash");
  State.settings = { ...State.settings, chatProvider: "ollama" };
  view.sync();
  assert.equal($(".model-name").textContent, "Choose a model");
});

test("a provider without a key is never asked for its models", async () => {
  answers.secret_present = false;
  $(".model-btn").fire("click");
  await flush();
  assert.ok($(".chat-body").classList.contains("picking"));
  assert.deepEqual(chips(), ["On this PC", "Anthropic", "Google", "OpenAI", "OpenRouter"]);
  assert.deepEqual(sent("secret_present"), [{ key: "anthropic-api-key" }]);
  assert.deepEqual(sent("chat_models"), []);
  assert.match($(".picker-status").textContent, /No API key/);
});

test("with a key, the models are listed and picking one saves it", async () => {
  answers.secret_present = true;
  answers.chat_models = [
    { id: "claude-opus-5", label: "Claude Opus 5" },
    { id: "claude-sonnet-5", label: "Claude Sonnet 5" },
  ];
  $(".model-btn").fire("click");
  await flush();
  assert.deepEqual(sent("chat_models"), [{ provider: "anthropic" }]);
  assert.deepEqual(models(), ["Claude Opus 5", "Claude Sonnet 5"]);
  view.el.find(".picker-model")[1].fire("click");
  assert.equal(State.settings.model, "claude-sonnet-5");
  assert.equal(sent("save_settings").at(-1).settings.model, "claude-sonnet-5");
  assert.ok(!$(".chat-body").classList.contains("picking"));
  assert.equal($(".model-name").textContent, "claude-sonnet-5");
});

test("switching provider saves it and asks the new provider only", async () => {
  answers.secret_present = (args) => args.key === "google-api-key";
  answers.chat_models = (args) => (args.provider === "google" ? [{ id: "gemini-2.5-flash", label: "gemini-2.5-flash" }] : []);
  $(".model-btn").fire("click");
  await flush();
  assert.deepEqual(sent("chat_models"), []);
  view.el.find(".picker-chip")[2].fire("click");
  await flush();
  assert.equal(State.settings.chatProvider, "google");
  assert.deepEqual(sent("chat_models"), [{ provider: "google" }]);
  // The saved model was not offered: the flash one is kept instead, and saved.
  assert.equal(State.settings.chatModels.google, "gemini-2.5-flash");
  assert.equal(sent("save_settings").at(-1).settings.chatModels.google, "gemini-2.5-flash");
  assert.deepEqual(models(), ["gemini-2.5-flash"]);
});

test("a local answer streams into one reply, then the finished text replaces it", async () => {
  let finish;
  answers.chat_send = () => new Promise((resolve) => (finish = resolve));
  const input = $(".chat-input");
  input.value = "hello";
  $(".send-btn").fire("click");
  await flush();
  view.sync(); // what State.notify() does in the island
  assert.ok($(".model-btn").disabled, "no switching mid-answer");
  assert.ok($(".typing"), "dots until the first visible text");

  emit("chat-delta", ""); // still thinking
  assert.ok($(".typing"));
  emit("chat-delta", "Hel");
  emit("chat-delta", "Hello **there**");
  view.sync(); // another view update mid-stream must not wipe the live answer
  assert.equal($(".typing"), null);
  const replies = view.el.find(".reply");
  assert.equal(replies.length, 1);
  assert.equal(replies[0].find("STRONG")[0].textContent, "there");

  finish({ text: "Hello **there**!" });
  await flush();
  view.sync();
  assert.equal(view.el.find(".reply").length, 1);
  assert.equal(view.el.find(".reply")[0].textContent, "Hello there!");
  assert.deepEqual(State.chatHistory.map((m) => m.role), ["user", "assistant"]);
  assert.ok(!$(".model-btn").disabled);
});

// ── Capsules (the owner's "F · Floating capsules", Dec 2026) ─────────────────

test("an error stays in the conversation as a red capsule with Fix in Settings", async () => {
  answers.chat_send = () => Promise.reject("Anthropic said 401: the API key was refused.");
  const input = $(".chat-input");
  input.value = "summarise my mail";
  $(".send-btn").fire("click");
  await flush();
  await flush();
  view.sync();
  assert.equal(State.view, "prompt", "the chat stays open");
  assert.deepEqual(State.chatHistory.map((m) => [m.role, !!m.error]), [["user", false], ["assistant", true]]);
  const err = $(".reply.error");
  assert.ok(err, "a red capsule");
  assert.equal($(".cap-title").textContent, "Groovy couldn't answer");
  assert.match($(".cap-line").textContent, /401/);
  const fix = view.el.find(".cap-btn")[0];
  assert.match(fix.textContent, /Fix in Settings/);
  fix.fire("click");
  await flush();
  assert.deepEqual(sent("open_settings_window").at(-1), { page: "assistant" });
});

test("Send becomes Stop while he answers; Stop ends the turn and shows nothing for it", async () => {
  let fail;
  answers.chat_send = () => new Promise((_, reject) => (fail = reject));
  answers.chat_stop = () => fail("stopped");
  $(".chat-input").value = "write me a poem";
  $(".send-btn").fire("click");
  await flush();
  view.sync();
  assert.ok($(".send-btn").classList.contains("stop"));
  assert.equal($(".send-btn").title, "Stop");
  $(".send-btn").fire("click");
  await flush();
  await flush();
  view.sync();
  assert.equal(sent("chat_stop").length, 1);
  assert.equal(sent("chat_send").length, 1, "Stop never sends again");
  assert.deepEqual(State.chatHistory.map((m) => m.role), ["user"], "no reply, no error for a stopped turn");
  assert.ok(!$(".send-btn").classList.contains("stop"), "Send again");
});

test("a tool's question says what will happen: Deny N, Allow once Y, and Always allow", async () => {
  State.chatHistory = [
    { id: 1, role: "user", content: "tidy my screenshots" },
    { id: 2, role: "assistant", content: "I can move them. OK?", action: { id: 7, tool: "move_files", label: "Move 14 files" } },
  ];
  view.sync();
  const ask = $(".reply.ask");
  assert.ok(ask, "an amber capsule");
  assert.equal($(".ask-what").find(".cap-title")[0].textContent, "Move 14 files");
  assert.equal($(".ask-detail").textContent, "move_files");
  const buttons = view.el.find(".tool-btn").map((b) => b.textContent);
  assert.deepEqual(buttons, ["DenyN", "Always allow", "Allow onceY"]);
  answers.tools_decide = "Moved 14 files.";
  view.el.find(".tool-btn")[2].fire("click");
  await flush();
  assert.deepEqual(sent("tools_decide").at(-1), { id: 7, decision: "once" });
});

test("the empty chat asks what he can do and offers two things to try", async () => {
  view.sync();
  assert.equal($(".empty-title").textContent, "What can I do for you?");
  const tries = view.el.find(".suggest");
  assert.equal(tries.length, 2);
  answers.chat_send = { text: "You have 3 unread." };
  tries[0].fire("click");
  await flush();
  assert.equal(sent("chat_send")[0].query, "Summarise my unread mail");
});
