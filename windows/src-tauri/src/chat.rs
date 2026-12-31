// The chat, whoever answers it: the conversation, the system prompt, and which
// provider a turn goes to. Every turn goes through the brains' one interface
// and switcher (`brains::switch::chat`, round 4D item 2); each provider's own
// wire format lives in its module: claude.rs (Anthropic), openai_compat.rs
// (OpenAI, Google AI, OpenRouter) and local_chat.rs (Ollama, LM Studio, any
// OpenAI-compatible server). The answer streams in from all of them.
//
// API keys never leave the credential store and file bytes never cross the IPC
// boundary: the island sends the question and gets the answer's text back.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::AppHandle;

use crate::assistant::{self, AssistantPrefs};
use crate::brains::switch::{keyed, Keyed};
use crate::settings::Settings;
use crate::{claude, local_chat, memory, openai_compat, secrets};

pub const ANTHROPIC: &str = "anthropic";
/// Groovy's own engine: llama.cpp running a GGUF model (models.rs).
pub const LLAMACPP: &str = "llamacpp";

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ChatContext {
    File { name: String, path: String },
    Window { app_name: String, title: String, url: Option<String> },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatReply {
    pub text: String,
    /// A desktop tool waiting for the user's approval (tools.rs): the chat
    /// shows Allow once / Always / Don't under the answer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<crate::tools::PendingAction>,
}

impl ChatReply {
    pub fn text(text: String) -> Self {
        ChatReply { text, action: None }
    }
}

/// A model a provider offers, for the picker in the chat view.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
}

// ── Conversation ──────────────────────────────────────────────────────────────

/// The conversation is kept twice: in the wire format of the provider that
/// answered last (Claude's carries web search blocks no other provider would
/// understand), and as plain text turns. Switching provider mid-conversation
/// rebuilds the history from the plain turns, so nothing in one provider's
/// format is ever sent to another.
#[derive(Default)]
pub struct Chat {
    inner: Mutex<Conversation>,
    /// Personality and memories for the system prompt (assistant.rs, memory.rs),
    /// refreshed before every turn.
    instructions: Mutex<Instructions>,
    /// The chat history row this conversation is saved under (memory.rs).
    saved_as: Mutex<Option<i64>>,
    /// This turn was spoken in a voice call: short answers, for the ear.
    spoken: std::sync::atomic::AtomicBool,
    /// The chat's Stop button (capsules, Dec 2026): wakes the waiting turn,
    /// which drops its request (lib.rs chat_send).
    pub stop: tokio::sync::Notify,
}

/// Added to the system prompt for a voice call turn: light local models
/// answer quickly, and every answer is easy to listen to.
/// What Groovy can and can't do, in every chat and call prompt: small local
/// models (Qwen3-1.7B) otherwise make up abilities ("I can make changes live").
/// The actions are the ones the app runs itself before any model is asked
/// (music.rs, tools.rs). English like the rest of the prompt; the answer
/// follows the user's language.
pub const ABILITIES_NOTE: &str = "What you can really do: talk and write here. When the user asks plainly, the app itself can play or pause music, open apps, folders and websites, search the web in their browser, switch windows, set the volume, set reminders and to-dos, tell the battery, memory and new emails, and use the clipboard. \
You can't change your own app, its look, its settings or its code, and you can't do anything else on the computer. \
If asked for something you can't do, say \"I can't do that yet\" (in the user's language); never pretend or invent an ability.";

/// The same for « Hey Groovy » (okgroovy/brain.rs), whose actions are its tools.
pub const TOOLS_ABILITIES_NOTE: &str = "You act only through your tools. You can't change your own app, its look, its settings or its code. \
If asked for something no tool does, say \"I can't do that yet\" (in the user's language); never pretend or invent an ability.";

/// The same for an Instant voice call (calls.rs: OpenAI Realtime, Gemini Live), which has no tools.
pub const TALK_ONLY_NOTE: &str = "In this call you can only talk: you can't act on the computer, and you can't change your own app, its settings or its code. \
If asked for something you can't do, say \"I can't do that yet\" (in the user's language); never pretend or invent an ability.";

pub const VOICE_RULE: &str = "This is a spoken voice call: reply in 1-2 sentences unless asked for more, in plain words (no lists, headings, markdown or emoji).";

#[derive(Default, Clone)]
struct Instructions {
    name: String,
    text: String,
    /// The whole system prompt, instead of Groovy's chat one (the Coding Studio).
    replace: Option<String>,
}

#[derive(Default)]
struct Conversation {
    /// Bumped by every reset, so an answer that lands after "New chat" is dropped.
    epoch: u64,
    /// The provider `native` belongs to.
    owner: Option<String>,
    native: Vec<Value>,
    /// `{"role", "content": text}` turns, the same whoever answered.
    plain: Vec<Value>,
}

/// What a provider needs to build one turn.
pub struct Turn {
    epoch: u64,
    provider: String,
    /// No earlier turn: the file or window context rides along with this one.
    pub first: bool,
    /// The earlier turns, in this provider's format.
    pub history: Vec<Value>,
}

impl Chat {
    pub fn reset(&self) {
        let mut c = self.inner.lock().unwrap();
        let epoch = c.epoch + 1;
        *c = Conversation { epoch, ..Default::default() };
        *self.saved_as.lock().unwrap() = None;
    }

    /// What the next turns' system prompt says about who the assistant is and
    /// what it remembers.
    pub fn set_instructions(&self, name: &str, text: String) {
        *self.instructions.lock().unwrap() = Instructions { name: name.to_string(), text, replace: None };
    }

    /// A conversation with its own system prompt (studio.rs).
    pub fn with_system(system: &str) -> Self {
        let chat = Chat::default();
        *chat.instructions.lock().unwrap() = Instructions { replace: Some(system.to_string()), ..Default::default() };
        chat
    }

    /// The system prompt for this conversation's next turn.
    pub fn system_prompt(&self, web_search: bool) -> String {
        let i = self.instructions.lock().unwrap().clone();
        if let Some(system) = i.replace {
            return system;
        }
        let name = if i.name.is_empty() { "Groovy" } else { i.name.as_str() };
        let base = system_prompt_for(name, crate::identity::first_name(), web_search);
        let base = if i.text.is_empty() { base } else { format!("{base}\n\n{}", i.text) };
        if self.spoken.load(std::sync::atomic::Ordering::Relaxed) { format!("{base}\n\n{VOICE_RULE}") } else { base }
    }

    /// Whether the next turn comes from a voice call.
    pub fn set_spoken(&self, spoken: bool) {
        self.spoken.store(spoken, std::sync::atomic::Ordering::Relaxed);
    }

    /// Starts a turn with `provider`, converting the history if another
    /// provider answered the previous turns.
    pub fn begin(&self, provider: &str) -> Turn {
        let mut c = self.inner.lock().unwrap();
        if c.owner.as_deref() != Some(provider) {
            c.native = c.plain.clone();
            c.owner = Some(provider.to_string());
        }
        Turn {
            epoch: c.epoch,
            provider: provider.to_string(),
            first: c.plain.is_empty(),
            history: c.native.clone(),
        }
    }

    /// The conversation so far as plain `{role, content}` turns, the same whoever answered.
    pub fn plain(&self) -> Vec<Value> {
        self.inner.lock().unwrap().plain.clone()
    }

    /// Records a finished turn: the user message and the answer in the
    /// provider's format, and their plain text. Only a successful turn is
    /// recorded, so the history always matches what the model saw.
    pub fn commit(&self, turn: &Turn, user: Value, assistant: Value, user_text: &str, answer: &str) {
        let mut c = self.inner.lock().unwrap();
        if c.epoch != turn.epoch || c.owner.as_deref() != Some(turn.provider.as_str()) {
            return;
        }
        // Round 4C item 3: a picture of the screen is dropped after the reply; the words stay.
        let mut user = user;
        crate::screen::drop_images(std::slice::from_mut(&mut user));
        c.native.push(user);
        c.native.push(assistant);
        c.plain.push(json!({ "role": "user", "content": user_text }));
        c.plain.push(json!({ "role": "assistant", "content": answer }));
    }
}

// ── System prompt ─────────────────────────────────────────────────────────────

/// Groovy's instructions. Greets the user by their first name when the account
/// has one worth using (identity.rs), and only claims web search where the
/// provider runs it (Claude). The personality (assistant.rs) follows it.
fn system_prompt_for(assistant: &str, first_name: Option<&str>, web_search: bool) -> String {
    let opening = match first_name {
        Some(name) => format!("You are {assistant}, {name}'s personal AI assistant living at the top of their screen."),
        None => format!("You are {assistant}, a personal AI assistant living at the top of the user's screen."),
    };
    let abilities = if web_search {
        "You have web search access and can help with absolutely anything — research, coding, finding places, recommendations, tasks, questions."
    } else {
        "You can help with absolutely anything — research, coding, recommendations, tasks, questions. You have no web access: say so when something needs current information."
    };
    format!(
        "{opening} {abilities} \
Use light Markdown when it helps: short paragraphs, bullet lists, **bold**, `inline code` and fenced code blocks. Avoid tables and big headings: the chat window is small.\n\n{ABILITIES_NOTE}"
    )
}

/// The window context line, as ClaudeService.chat() writes it.
pub fn window_line(app_name: &str, title: &str, url: Option<&str>) -> String {
    let mut text = format!("Context — App: {app_name}, Window: {title}");
    if let Some(url) = url {
        text.push_str(&format!(", URL: {url}"));
    }
    text
}

/// The plain-text record of what the user asked, context included.
pub fn plain_question(first: bool, context: Option<&ChatContext>, query: &str) -> String {
    match context.filter(|_| first) {
        Some(ChatContext::File { name, .. }) => format!("File: {name}\n\n{query}"),
        Some(ChatContext::Window { app_name, title, url }) => {
            format!("{}\n\n{query}", window_line(app_name, title, url.as_deref()))
        }
        None => query.to_string(),
    }
}

// ── Which provider ────────────────────────────────────────────────────────────

/// The model chosen for `provider`, or its default.
pub fn model_for(settings: &Settings, provider: &str) -> String {
    if keyed(provider) == Keyed::Claude {
        let m = settings.model.trim();
        return if m.is_empty() { claude::DEFAULT_MODEL.to_string() } else { m.to_string() };
    }
    settings
        .chat_models
        .get(provider)
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .or_else(|| openai_compat::provider(provider).map(|p| p.default_model.to_string()))
        .unwrap_or_default()
}

/// A file rides along only if it is one of Groovy's own copies of a dropped
/// file (files.rs puts them in the inbox). The page names the path, so without
/// this any file the user can read could be sent to a chat provider.
fn checked_context(context: ChatContext) -> Result<ChatContext, String> {
    match context {
        ChatContext::File { name, path } => {
            let inbox = crate::files::inbox_dir();
            if !is_inside(&inbox, std::path::Path::new(&path)) {
                return Err(crate::i18n::t("Only a file dropped on the island can be sent with a question."));
            }
            Ok(ChatContext::File { name, path })
        }
        other => Ok(other),
    }
}

/// True when `path` is a regular file directly inside `dir`, both resolved
/// (no `..`, no symlink pointing out of it).
fn is_inside(dir: &std::path::Path, path: &std::path::Path) -> bool {
    let (Ok(dir), Ok(file)) = (dir.canonicalize(), path.canonicalize()) else { return false };
    file.parent() == Some(dir.as_path())
        && std::fs::symlink_metadata(&file).map(|m| m.is_file()).unwrap_or(false)
}

/// The personality and, when memory is on, what is remembered: the part of
/// the system prompt that follows Groovy's own instructions.
pub fn instructions(prefs: &AssistantPrefs) -> String {
    let mut text = assistant::personality_prompt(prefs);
    if prefs.memory_enabled {
        if let Ok(conn) = crate::db::conn() {
            let section = memory::prompt_section(&conn, memory::PROMPT_BUDGET);
            if !section.is_empty() {
                text.push_str("\n\n");
                text.push_str(&section);
            }
        }
    }
    text
}

fn today() -> String {
    let t = crate::platform::local_time();
    format!("{:04}-{:02}-{:02}", t.year, t.month, t.day)
}

/// One chat turn: "remember that…" is handled here, on this computer; anything
/// else goes where the AI mode says (assistant.rs), falling back to the local
/// model in hybrid mode when the online provider can't answer. The finished
/// turn is saved to the chat history when history is on.
pub async fn send(
    app: &AppHandle,
    chat: &Chat,
    settings: &Settings,
    query: String,
    context: Option<ChatContext>,
) -> Result<ChatReply, String> {
    send_streamed(app, chat, settings, query, context, None).await
}

/// [`send`], with the text so far also given to `sink` (the iPhone app, iphone/): the same fast
/// paths, tools with their permission prompts, memory and brains as the island's chat.
pub async fn send_streamed(
    app: &AppHandle,
    chat: &Chat,
    settings: &Settings,
    query: String,
    context: Option<ChatContext>,
    sink: Option<&crate::brains::Delta<'_>>,
) -> Result<ChatReply, String> {
    // Speed (docs/perf/SPEED.md): stage names and times only, logged when this returns.
    let timed = crate::perf::Timed::start("typed");
    let context = context.map(checked_context).transpose()?;
    let prefs = settings.assistant.clone().sanitised();
    let plain = plain_question(chat.inner.lock().unwrap().plain.is_empty(), context.as_ref(), &query);

    memory::note_query(&query);
    if !prefs.memory_enabled && memory::forget_request(&query).is_some() {
        let reply = crate::i18n::t("Memory is off, so I'm not storing anything.");
        save_turn(chat, &prefs, &plain, &reply, "memory");
        return Ok(ChatReply::text(reply));
    }
    if prefs.memory_enabled {
        if let Some(reply) = crate::db::conn().ok().and_then(|c| memory::handle_confirmations(&c, &query)) {
            save_turn(chat, &prefs, &plain, &reply, "memory");
            return Ok(ChatReply::text(reply));
        }
        if let Some((kind, fact)) = memory::remember_request(&query) {
            let reply = match crate::db::conn().and_then(|c| memory::add(&c, kind, &fact).map(|m| (memory::propose_end(&c, &m), m))) {
                Ok((ask, m)) => {
                    let mut r = crate::i18n::tf("Got it — I'll remember that: {fact}", &[("fact", &m.content)]);
                    if let Some(ask) = ask {
                        r.push_str("\n");
                        r.push_str(&ask);
                    }
                    r
                }
                Err(e) => e,
            };
            save_turn(chat, &prefs, &plain, &reply, "memory");
            return Ok(ChatReply::text(reply));
        }
    }

    // "Message Sam on Instagram saying…" (round 7): opened and drafted here, no AI unless asked to write it.
    if let Some(cmd) = crate::instagram::command::parse(&query, crate::instagram::last_sender().as_deref()) {
        timed.mark("intent");
        let reply = crate::instagram::run(app, &cmd);
        save_turn(chat, &prefs, &plain, &reply, "instagram");
        return Ok(ChatReply::text(reply));
    }
    // "Pause the music", "play my favourite songs"… run here, on this computer,
    // and the answer says what really happened.
    if let Some(cmd) = crate::music::parse_command(&query).filter(crate::music::worth_handling) {
        timed.mark("intent");
        let reply = match crate::music::execute(&cmd) {
            Ok(text) | Err(text) => text,
        };
        save_turn(chat, &prefs, &plain, &reply, "music");
        return Ok(ChatReply::text(reply));
    }
    // "Remind me to…", "open Notepad", "how's my battery?"… (tools.rs), with
    // the permission the user gave each tool.
    if let Some(call) = crate::tools::parse(&query) {
        timed.mark("intent");
        let (reply, action) = crate::tools::handle(call);
        save_turn(chat, &prefs, &plain, &reply, "tools");
        return Ok(ChatReply { text: reply, action });
    }
    // The time, the date, the volume, a timer: no AI needed (SPEED.md).
    if let Some(basic) = local_basic(&query) {
        timed.mark("intent");
        let (reply, action) = match basic {
            crate::okgroovy::basic::Basic::Tool(call) => crate::tools::handle(call),
            other => (crate::okgroovy::basic::run(app, &other), None),
        };
        save_turn(chat, &prefs, &plain, &reply, "tools");
        return Ok(ChatReply { text: reply, action });
    }

    chat.set_instructions(&prefs.name, instructions(&prefs));
    let picked = if settings.chat_provider.is_empty() { ANTHROPIC } else { settings.chat_provider.as_str() };
    let limit_reached = prefs.daily_online_limit > 0
        && crate::db::conn().map(|c| crate::db::usage_online(&c, &today()) >= prefs.daily_online_limit).unwrap_or(false);
    let route = assistant::route(&prefs, picked, &settings.custom_url, limit_reached);

    // The chat's own cloud brain isn't set up (no key): a signed-in
    // subscription or another ready brain answers, in the switcher's order.
    // The text so far goes to the island (and a call's voice) as it is written.
    timed.mark("to brain");
    let emit = |t: &str| {
        use tauri::Emitter;
        timed.mark("first token");
        match sink {
            Some(sink) => sink(t),
            None => {
                let _ = app.emit_to(crate::island::WINDOW_LABEL, "chat-delta", t);
            }
        }
    };
    if needs_switcher(settings, &route.primary) {
        let mut messages = chat.plain();
        // A picture of the screen waiting for this message goes along; the
        // switcher then asks only a brain that can see (Claude Code and Codex
        // sign-ins can, round 4D).
        let mut user = json!({ "role": "user", "content": [{ "type": "text", "text": plain }] });
        crate::screen::attach_anthropic(&mut user);
        messages.push(user);
        if let Some(answer) = by_switcher(app, settings, &chat.system_prompt(false), &messages, Some(&emit)).await {
            let (text, used) = answer?;
            let turn = chat.begin(used);
            chat.commit(&turn, json!({ "role": "user", "content": plain }), json!({ "role": "assistant", "content": text }), &plain, &text);
            save_turn(chat, &prefs, &plain, &text, used);
            return Ok(ChatReply::text(text));
        }
    }

    // The chat's own brain, then its stand-in, through the switcher (round 4D item 2).
    let order: Vec<String> = std::iter::once(route.primary.clone()).chain(route.fallback.clone()).collect();
    let (mut reply, used, note) = match crate::brains::switch::chat(Some(app), settings, &prefs, chat, &order, None, query, context, &emit).await {
        Ok((r, 0)) => (r, order[0].clone(), route.note.map(crate::i18n::t)),
        Ok((r, i)) => (r, order[i].clone(), Some(crate::i18n::t("The online provider couldn't be reached, so the model on this computer answered."))),
        Err(errors) => return Err(fallback_error(errors)),
    };
    if !assistant::is_local(&used, &settings.custom_url) {
        if let Ok(c) = crate::db::conn() {
            let _ = crate::db::usage_bump(&c, &today(), &used);
        }
    }
    save_turn(chat, &prefs, &plain, &reply.text, &used);
    if let Some(note) = note {
        reply.text = format!("_{note}_\n\n{}", reply.text);
    }
    Ok(reply)
}

/// A typed request the chat answers on this PC with no AI, beyond tools.rs
/// and music (checked before it): the time, the date, the volume, a timer —
/// what « Hey Groovy » already did without one (SPEED.md: a brain's turn
/// saved). Music keys and Instagram are left to their own checks.
pub(crate) fn local_basic(query: &str) -> Option<crate::okgroovy::basic::Basic> {
    use crate::okgroovy::basic::Basic;
    crate::okgroovy::basic::parse(query).filter(|b| matches!(b, Basic::Time | Basic::Date | Basic::Volume(_) | Basic::Tool(_)))
}

/// Who would answer now with these settings, and whether it is on this computer.
pub fn target(settings: &Settings) -> (String, bool) {
    let prefs = settings.assistant.clone().sanitised();
    let picked = if settings.chat_provider.is_empty() { ANTHROPIC } else { settings.chat_provider.as_str() };
    let limit_reached = prefs.daily_online_limit > 0
        && crate::db::conn().map(|c| crate::db::usage_online(&c, &today()) >= prefs.daily_online_limit).unwrap_or(false);
    let route = assistant::route(&prefs, picked, &settings.custom_url, limit_reached);
    let local = assistant::is_local(&route.primary, &settings.custom_url);
    let who = if route.primary == local_chat::AUTO { local_chat::auto_seen().unwrap_or(LLAMACPP).to_string() } else { route.primary };
    (who, local)
}

/// "Test my voice setup": one spoken-style question to whoever answers the
/// chat now, outside the conversation (nothing saved). Returns (answer, who).
pub async fn probe(app: &AppHandle, settings: &Settings, question: &str) -> Result<(String, String), String> {
    let (who, _) = target(settings);
    let system = format!("{}\n\n{VOICE_RULE}", system_prompt_for("Groovy", crate::identity::first_name(), false));
    let answer = complete(app, settings, &system, question.to_string(), |_| {}).await?;
    Ok((answer, who))
}

/// One question with its own system prompt, outside the chat's conversation
/// (the Coding Studio). Same routing and fallback as the chat; `on_delta`
/// gets the text so far (streamed by local models, at once by the others).
pub async fn complete(
    app: &AppHandle,
    settings: &Settings,
    system: &str,
    prompt: String,
    mut on_delta: impl FnMut(String) + Send,
) -> Result<String, String> {
    let prefs = settings.assistant.clone().sanitised();
    let picked = if settings.chat_provider.is_empty() { ANTHROPIC } else { settings.chat_provider.as_str() };
    let limit_reached = prefs.daily_online_limit > 0
        && crate::db::conn().map(|c| crate::db::usage_online(&c, &today()) >= prefs.daily_online_limit).unwrap_or(false);
    let route = assistant::route(&prefs, picked, &settings.custom_url, limit_reached);
    if needs_switcher(settings, &route.primary) {
        let messages = [json!({ "role": "user", "content": prompt })];
        // The answer so far reaches the caller as the brain writes it.
        let answer = {
            let streamed = std::sync::Mutex::new(&mut on_delta);
            let delta = |t: &str| (*streamed.lock().unwrap())(t.to_string());
            by_switcher(app, settings, system, &messages, Some(&delta)).await
        };
        if let Some(answer) = answer {
            let (text, _) = answer?;
            on_delta(text.clone());
            return Ok(text);
        }
    }
    let order: Vec<String> = std::iter::once(route.primary.clone()).chain(route.fallback.clone()).collect();
    let chat = Chat::with_system(system);
    let answer = {
        let streamed = std::sync::Mutex::new(&mut on_delta);
        let delta = |t: &str| (*streamed.lock().unwrap())(t.to_string());
        crate::brains::switch::chat(Some(app), settings, &prefs, &chat, &order, None, prompt, None, &delta).await
    };
    match answer {
        Ok((reply, i)) => {
            if !assistant::is_local(&order[i], &settings.custom_url) {
                if let Ok(c) = crate::db::conn() {
                    let _ = crate::db::usage_bump(&c, &today(), &order[i]);
                }
            }
            on_delta(reply.text.clone());
            Ok(reply.text)
        }
        // As before: the stand-in's error when it failed too.
        Err(mut errors) => Err(errors.pop().unwrap_or_default()),
    }
}

/// The chat's error when its own brain and the stand-in both failed.
fn fallback_error(mut errors: Vec<String>) -> String {
    let first = errors.remove(0);
    match errors.pop() {
        Some(e2) => format!("{first}\n\n{}: {e2}", crate::i18n::t("The local fallback failed too")),
        None => first,
    }
}

/// The chat's own brain is an online one that isn't set up (no key), so the
/// switcher answers instead (round 4D item 2): a signed-in subscription first.
fn needs_switcher(settings: &Settings, primary: &str) -> bool {
    primary != assistant::NONE
        && !assistant::is_local(primary, &settings.custom_url)
        && crate::brains::get(primary).is_some_and(|b| !b.caps().local && !b.auth().ready())
}

/// One chat turn through the switcher; None when no brain is ready at all, so
/// the chat's own brain gives its usual "set me up" message.
async fn by_switcher(app: &AppHandle, settings: &Settings, system: &str, messages: &[Value], on_delta: Option<&crate::brains::Delta<'_>>) -> Option<Result<(String, &'static str), String>> {
    use crate::brains::switch::{order_for, run, Job, Kind, Weight};
    let job = Job { kind: Kind::Chat, weight: Weight::Heavy };
    if order_for(settings, job, false).is_empty() {
        return None;
    }
    let req = crate::brains::Request { system, messages, tools: &[], max_tokens: 2048, timeout: std::time::Duration::from_secs(120), on_delta };
    Some(run(app, settings, job, req).await.map(|(reply, id)| (crate::brains::text_of(&reply), id)))
}

fn save_turn(chat: &Chat, prefs: &AssistantPrefs, user: &str, answer: &str, provider: &str) {
    if !prefs.history_enabled {
        return;
    }
    let Ok(conn) = crate::db::conn() else { return };
    let mut saved = chat.saved_as.lock().unwrap();
    match memory::record_turn(&conn, *saved, user, answer, provider) {
        Ok(id) => *saved = Some(id),
        Err(e) => crate::log::line(format!("chat history: {e}")),
    }
}

/// "auto", and "On this PC" in the chat while the local provider is "auto":
/// Ollama when it answers, then LM Studio, then Groovy's own model (round 3D item 5).
pub(crate) async fn this_pc(settings: &Settings, prefs: &AssistantPrefs, provider: &str) -> String {
    let auto = provider == local_chat::AUTO || (provider == LLAMACPP && prefs.local_provider == local_chat::AUTO);
    if auto {
        local_chat::resolve_auto(settings).await.to_string()
    } else {
        provider.to_string()
    }
}

/// One turn of the phone's conversation (phone_link/chat_backend.rs): the same providers as
/// [`send`], with no file or window context and no `AppHandle`. `on_delta` gets the streamed
/// text so far, which only the model servers produce; the cloud providers answer all at once.
pub async fn send_for_phone(
    settings: &Settings,
    chat: &Chat,
    provider: &str,
    model: &str,
    query: String,
    on_delta: impl FnMut(String) + Send,
) -> Result<ChatReply, String> {
    let prefs = settings.assistant.clone().sanitised();
    let on_delta = std::sync::Mutex::new(on_delta);
    let delta = |t: &str| (*on_delta.lock().unwrap())(t.to_string());
    chat.set_instructions(&prefs.name, instructions(&prefs));
    // No key for the phone's online brain: the switcher answers (a signed-in subscription first).
    if needs_switcher(settings, provider) {
        if let Some(app) = crate::brain_ai::app_handle() {
            let mut messages = chat.plain();
            messages.push(json!({ "role": "user", "content": query }));
            if let Some(answer) = by_switcher(app, settings, &chat.system_prompt(false), &messages, Some(&delta)).await {
                let (text, used) = answer?;
                let turn = chat.begin(used);
                chat.commit(&turn, json!({ "role": "user", "content": query }), json!({ "role": "assistant", "content": text }), &query, &text);
                return Ok(ChatReply::text(text));
            }
        }
    }
    // The phone's own brain only, through the same interface (round 4D item 2).
    let order = [provider.to_string()];
    crate::brains::switch::chat(crate::brain_ai::app_handle(), settings, &prefs, chat, &order, Some(model), query, None, &delta)
        .await
        .map(|(reply, _)| reply)
        .map_err(|mut errors| errors.swap_remove(0))
}

/// The models `provider` offers. Asked only when the user opens the picker on
/// that provider, and only once it has a key (or, for a local server, an
/// address): nothing is sent anywhere before that.
pub async fn models(settings: &Settings, provider: &str) -> Result<Vec<ModelInfo>, String> {
    let no_key = || crate::i18n::t("No API key — add it in Settings.");
    if keyed(provider) == Keyed::Claude {
        let key = secrets::get(claude::KEY).ok_or_else(no_key)?;
        return claude::models(&key).await;
    }
    if let Some(p) = openai_compat::provider(provider) {
        let key = secrets::get(p.key).ok_or_else(no_key)?;
        return openai_compat::models(p, &key).await;
    }
    if keyed(provider) == Keyed::ThisPc {
        let models = crate::models::discover(&crate::models::models_dir(), 2048);
        if models.is_empty() {
            return Err(crate::i18n::t("No local model yet: download one in Settings → Models."));
        }
        return Ok(models
            .into_iter()
            .filter(|m| m.info.is_some())
            .map(|m| ModelInfo { label: m.info.as_ref().map(|i| i.name.clone()).filter(|n| !n.is_empty()).unwrap_or(m.file.clone()), id: m.file })
            .collect());
    }
    if let Some(server) = local_chat::server(settings, provider) {
        return local_chat::models(&server).await;
    }
    Err(format!("Unknown chat provider: {provider}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_a_timer_and_the_volume_are_answered_without_a_brain() {
        use crate::okgroovy::basic::Basic;
        assert_eq!(local_basic("What time is it?"), Some(Basic::Time));
        assert_eq!(local_basic("what's the date"), Some(Basic::Date));
        assert!(matches!(local_basic("volume up"), Some(Basic::Volume(_))));
        assert!(matches!(local_basic("set a timer for 5 minutes"), Some(Basic::Tool(crate::tools::Call::Remind { .. }))));
        // Music keys go to music.rs's own check; questions go to the brain.
        assert_eq!(local_basic("pause the music"), None);
        assert_eq!(local_basic("why is the sky blue"), None);
        assert_eq!(local_basic("what's the time in Tokyo"), None);
    }

    #[test]
    fn a_spoken_turn_asks_for_a_short_answer() {
        let chat = Chat::default();
        assert!(!chat.system_prompt(false).contains(VOICE_RULE));
        chat.set_spoken(true);
        assert!(chat.system_prompt(false).ends_with(VOICE_RULE));
        chat.set_spoken(false);
        assert!(!chat.system_prompt(false).contains(VOICE_RULE));
        // The Coding Studio's own prompt is left alone.
        let studio = Chat::with_system("studio");
        studio.set_spoken(true);
        assert_eq!(studio.system_prompt(false), "studio");
    }

    fn turn_texts(history: &[Value]) -> Vec<(String, Value)> {
        history
            .iter()
            .map(|m| (m["role"].as_str().unwrap().to_string(), m["content"].clone()))
            .collect()
    }

    #[test]
    fn a_turn_is_recorded_only_once_it_succeeds() {
        let chat = Chat::default();
        let t = chat.begin("anthropic");
        assert!(t.first);
        assert!(t.history.is_empty());
        // A failed turn records nothing: the next one is still the first.
        let t = chat.begin("anthropic");
        assert!(t.first);
        chat.commit(&t, json!({"role":"user","content":[{"type":"text","text":"hi"}]}), json!({"role":"assistant","content":[{"type":"text","text":"hello"}]}), "hi", "hello");
        let t = chat.begin("anthropic");
        assert!(!t.first);
        assert_eq!(t.history.len(), 2);
        assert!(t.history[0]["content"].is_array());
    }

    #[test]
    fn switching_provider_never_sends_claude_blocks_to_another_one() {
        let chat = Chat::default();
        let t = chat.begin("anthropic");
        let blocks = json!([
            {"type":"server_tool_use","id":"srvtoolu_1","name":"web_search","input":{"query":"x"}},
            {"type":"web_search_tool_result","tool_use_id":"srvtoolu_1","content":[]},
            {"type":"text","text":"Found it."}
        ]);
        chat.commit(&t, json!({"role":"user","content":[{"type":"text","text":"look"}]}), json!({"role":"assistant","content":blocks}), "look", "Found it.");

        let t = chat.begin("openai");
        assert!(!t.first);
        assert_eq!(
            turn_texts(&t.history),
            vec![("user".into(), json!("look")), ("assistant".into(), json!("Found it."))]
        );
        let raw = serde_json::to_string(&t.history).unwrap();
        assert!(!raw.contains("web_search"), "{raw}");

        // And back: Claude gets the plain turns too, including OpenAI's answer.
        chat.commit(&t, json!({"role":"user","content":"more"}), json!({"role":"assistant","content":"Sure."}), "more", "Sure.");
        let t = chat.begin("anthropic");
        assert_eq!(t.history.len(), 4);
        assert_eq!(t.history[3], json!({"role":"assistant","content":"Sure."}));
        assert!(!serde_json::to_string(&t.history).unwrap().contains("web_search"));
    }

    #[test]
    fn an_answer_that_lands_after_a_reset_or_a_switch_is_dropped() {
        let chat = Chat::default();
        let t = chat.begin("openai");
        chat.reset();
        chat.commit(&t, json!({"role":"user","content":"q"}), json!({"role":"assistant","content":"a"}), "q", "a");
        assert!(chat.begin("openai").first);

        let t = chat.begin("openai");
        let _other = chat.begin("google");
        chat.commit(&t, json!({"role":"user","content":"q"}), json!({"role":"assistant","content":"a"}), "q", "a");
        assert!(chat.begin("google").first);
    }

    #[test]
    fn the_prompt_greets_by_first_name_and_claims_web_search_only_for_claude() {
        let p = system_prompt_for("Groovy", Some("Louis"), true);
        assert!(p.starts_with("You are Groovy, Louis's personal AI assistant living at the top of their screen."));
        assert!(p.contains("web search access"));
        assert!(p.contains("light Markdown"));
        let p = system_prompt_for("Groovy", None, false);
        assert!(p.starts_with("You are Groovy, a personal AI assistant living at the top of the user's screen."));
        assert!(!p.contains("web search"));
        assert!(p.contains("no web access"));
    }

    #[test]
    fn every_chat_and_call_prompt_says_what_he_can_and_cant_do() {
        let says = |p: &str, what: &str| {
            assert!(p.contains("I can't do that yet"), "{what}: no \"I can't do that yet\"");
            assert!(p.contains("can't change your own app"), "{what}: may claim to change his own app");
            assert!(p.contains("never pretend or invent an ability"), "{what}: may invent abilities");
        };
        // The chat, typed and on a call, every brain (local, cloud, subscriptions: all use system_prompt).
        let chat = Chat::default();
        says(&chat.system_prompt(false), "chat");
        says(&chat.system_prompt(true), "chat with web search (Claude)");
        chat.set_spoken(true);
        says(&chat.system_prompt(false), "voice call");
        let prefs = AssistantPrefs { name: "Mochi".into(), language: "German".into(), ..Default::default() };
        chat.set_instructions(&prefs.name, instructions(&prefs));
        says(&chat.system_prompt(false), "renamed, another language");
        // "Test my voice setup".
        says(&system_prompt_for("Groovy", Some("Louis"), false), "probe");
        // « Hey Groovy » with its tools, and an Instant voice call (OpenAI / Gemini).
        says(&crate::okgroovy::brain::system_prompt("[]"), "Hey Groovy");
        says(&crate::calls::talk_instructions("Groovy"), "Instant voice");
        // The chat's list matches what the app really runs itself.
        for a in ["music", "open apps", "reminders", "clipboard"] {
            assert!(ABILITIES_NOTE.contains(a), "{a}");
        }
        // Short: small local models have little context.
        for n in [ABILITIES_NOTE, TOOLS_ABILITIES_NOTE, TALK_ONLY_NOTE] {
            assert!(n.split_whitespace().count() <= 110, "{n}");
        }
    }

    #[test]
    fn the_personality_and_name_reach_the_system_prompt() {
        let chat = Chat::default();
        let base = chat.system_prompt(false);
        assert!(base.contains("You are Groovy,"));
        let prefs = AssistantPrefs { name: "Mochi".into(), personality: "quiet".into(), language: "German".into(), memory_enabled: false, ..Default::default() };
        chat.set_instructions(&prefs.name, instructions(&prefs));
        let p = chat.system_prompt(false);
        assert!(p.contains("You are Mochi,"));
        assert!(p.contains("calm and understated"));
        assert!(p.contains("Always respond in German"));
        assert!(!p.contains("What you remember"), "memory off adds nothing");
        // "New chat" keeps the personality: it is refreshed every turn anyway.
        chat.reset();
        assert!(chat.system_prompt(false).contains("You are Mochi,"));
    }

    #[test]
    fn context_goes_with_the_first_question_only() {
        let file = ChatContext::File { name: "a.txt".into(), path: "/x/a.txt".into() };
        assert_eq!(plain_question(true, Some(&file), "why?"), "File: a.txt\n\nwhy?");
        assert_eq!(plain_question(false, Some(&file), "why?"), "why?");
        let win = ChatContext::Window { app_name: "Code".into(), title: "main.rs".into(), url: None };
        assert_eq!(plain_question(true, Some(&win), "q"), "Context — App: Code, Window: main.rs\n\nq");
        assert_eq!(window_line("Edge", "Docs", Some("https://x.dev")), "Context — App: Edge, Window: Docs, URL: https://x.dev");
    }

    #[test]
    fn the_model_comes_from_the_settings_or_the_provider_default() {
        let mut s = Settings::default();
        assert_eq!(model_for(&s, "anthropic"), claude::DEFAULT_MODEL);
        assert_eq!(model_for(&s, "openai"), openai_compat::provider("openai").unwrap().default_model);
        assert_eq!(model_for(&s, "ollama"), "");
        s.chat_models.insert("openai".into(), " gpt-x ".into());
        s.chat_models.insert("ollama".into(), "llama3.2".into());
        s.model = "claude-haiku-4-5".into();
        assert_eq!(model_for(&s, "openai"), "gpt-x");
        assert_eq!(model_for(&s, "ollama"), "llama3.2");
        assert_eq!(model_for(&s, "anthropic"), "claude-haiku-4-5");
    }

    #[test]
    fn only_files_in_the_inbox_ride_along() {
        let base = std::env::temp_dir().join(format!("groovy-chat-ctx-{}", std::process::id()));
        let inbox = base.join("inbox");
        std::fs::create_dir_all(inbox.join("sub")).unwrap();
        std::fs::write(inbox.join("a.txt"), b"a").unwrap();
        std::fs::write(base.join("secret.txt"), b"s").unwrap();
        std::fs::write(inbox.join("sub").join("b.txt"), b"b").unwrap();
        assert!(is_inside(&inbox, &inbox.join("a.txt")));
        assert!(!is_inside(&inbox, &base.join("secret.txt")));
        assert!(!is_inside(&inbox, &inbox.join("..").join("secret.txt")));
        assert!(!is_inside(&inbox, &inbox.join("sub").join("b.txt")));
        assert!(!is_inside(&inbox, &inbox.join("missing.txt")));
        assert!(!is_inside(&inbox, &inbox));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(base.join("secret.txt"), inbox.join("link.txt")).unwrap();
            assert!(!is_inside(&inbox, &inbox.join("link.txt")));
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn when_the_stand_in_fails_too_both_reasons_are_shown() {
        assert_eq!(fallback_error(vec!["429 busy".into()]), "429 busy");
        let both = fallback_error(vec!["429 busy".into(), "Cannot reach the local model".into()]);
        assert!(both.starts_with("429 busy\n\n") && both.ends_with(": Cannot reach the local model"), "{both}");
    }
}
