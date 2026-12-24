// The native chat's state (Rust UI stage 3): the conversation as it is shown,
// the answer being streamed, a tool's question, and the model picker; with
// the rules of views/chat.ts and core/providers.ts, whose tests
// (tests/chat.test.mjs, tests/providers.test.mjs) are ported below. Pure: the
// turn itself is the same Rust chat code the web chat calls (lib.rs
// chat_turn), and its streamed text the same `chat-delta` events.

use crate::settings::Settings;

/// What chat_send answers when Stop ended the turn (lib.rs STOPPED): nothing is shown.
pub const STOPPED: &str = "stopped";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Me,
    Groovy,
}

/// A desktop tool waiting for the user's approval (tools.rs PendingAction).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub id: u64,
    pub tool: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub who: Who,
    pub text: String,
    /// A failed turn: a red capsule with "Fix in Settings".
    pub error: bool,
    pub ask: Option<Ask>,
}

impl Message {
    pub fn mine(text: &str) -> Message {
        Message { who: Who::Me, text: text.to_string(), error: false, ask: None }
    }
    pub fn reply(text: &str) -> Message {
        Message { who: Who::Groovy, text: text.to_string(), error: false, ask: None }
    }
}

/// The picker's list part: the chosen provider's models, or why there are none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Models {
    Loading,
    /// The provider needs a key that isn't saved: nothing is asked of it.
    NoKey,
    Failed(String),
    /// (id, label)
    List(Vec<(String, String)>),
}

#[derive(Clone, Default)]
pub struct Chat {
    pub messages: Vec<Message>,
    /// The answer as streamed so far (None: nothing visible yet, the dots show).
    pub live: Option<String>,
    pub sending: bool,
    /// The model picker is open: what its list shows.
    pub picker: Option<Models>,
    /// Bumped each time the picker asks for models, so a late answer is dropped.
    pub request: u64,
    /// A call or a dictation (call/), as its bar and buttons show it.
    pub call: crate::native_island::call::CallBar,
}

impl Chat {
    /// Send was pressed with `query` in the field: the question to ask, if any.
    pub fn submit(&mut self, query: &str) -> Option<String> {
        let q = query.trim();
        if q.is_empty() || self.sending {
            return None;
        }
        self.picker = None;
        self.sending = true;
        self.live = None;
        self.messages.push(Message::mine(q));
        Some(q.to_string())
    }

    /// The text visible so far (`chat-delta`); false when nothing changes.
    pub fn delta(&mut self, text: &str) -> bool {
        if !self.sending || text.is_empty() || self.live.as_deref() == Some(text) {
            return false;
        }
        self.live = Some(text.to_string());
        true
    }

    /// The turn ended: the finished text replaces the streamed one; Stop shows
    /// nothing; any other failure stays as a red capsule.
    pub fn finish(&mut self, reply: Result<(String, Option<Ask>), String>) {
        self.sending = false;
        self.live = None;
        match reply {
            Ok((text, ask)) => self.messages.push(Message { ask, ..Message::reply(&text) }),
            Err(why) if why == STOPPED => {}
            Err(why) => self.messages.push(Message { error: true, ..Message::reply(&why) }),
        }
    }

    /// The question a tool is waiting on (the newest one).
    pub fn pending(&self) -> Option<&Ask> {
        self.messages.iter().rev().find_map(|m| m.ask.as_ref())
    }

    /// The user answered tool `id`: its buttons go, what happened is said.
    pub fn decided(&mut self, id: u64, result: Result<String, String>) {
        for m in &mut self.messages {
            if m.ask.as_ref().is_some_and(|a| a.id == id) {
                m.ask = None;
            }
        }
        self.messages.push(Message::reply(&result.unwrap_or_else(|e| e)));
    }

    /// Y / N answer a tool's question, unless the field holds something being typed.
    pub fn key_decision(&self, key: char, typing: bool) -> Option<(u64, &'static str)> {
        let ask = self.pending()?;
        if typing {
            return None;
        }
        match key.to_ascii_lowercase() {
            'y' => Some((ask.id, "once")),
            'n' => Some((ask.id, "deny")),
            _ => None,
        }
    }
}

// ── Providers (core/providers.ts) ─────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlField {
    Ollama,
    LmStudio,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Provider {
    pub id: &'static str,
    /// Shown as is, or translated (`translate`).
    pub name: &'static str,
    pub translate: bool,
    pub accent: u32,
    /// The credential store entry of its key (None: no key).
    pub key: Option<&'static str>,
    pub url_field: Option<UrlField>,
    pub default_model: &'static str,
    pub prefer: Option<&'static str>,
}

const fn p(id: &'static str, name: &'static str, translate: bool, accent: u32, key: Option<&'static str>, url_field: Option<UrlField>, default_model: &'static str, prefer: Option<&'static str>) -> Provider {
    Provider { id, name, translate, accent, key, url_field, default_model, prefer }
}

pub const PROVIDERS: [Provider; 8] = [
    p("llamacpp", "On this PC", true, 0x22C55E, None, None, "", None),
    p("anthropic", "Anthropic", false, 0xE07950, Some("anthropic-api-key"), None, "claude-opus-5", Some("opus")),
    p("google", "Google", false, 0x4285F4, Some("google-api-key"), None, "gemini-2.0-flash", Some("flash")),
    p("openai", "OpenAI", false, 0x10A37F, Some("openai-api-key"), None, "gpt-4o", Some("mini")),
    p("openrouter", "OpenRouter", false, 0x6467F2, Some("openrouter-api-key"), None, "openrouter/auto", None),
    p("ollama", "Ollama", false, 0xFACC15, None, Some(UrlField::Ollama), "", None),
    p("lmstudio", "LM Studio", false, 0xA3E635, None, Some(UrlField::LmStudio), "", None),
    p("custom", "Custom server", true, 0xC0C4CC, None, Some(UrlField::Custom), "", None),
];

/// The provider by id; an unknown one is Anthropic, as on the Mac.
pub fn provider(id: &str) -> &'static Provider {
    PROVIDERS.iter().find(|p| p.id == id).unwrap_or(&PROVIDERS[1])
}

impl Provider {
    pub fn label(&self) -> String {
        if self.translate {
            crate::i18n::t(self.name)
        } else {
            self.name.to_string()
        }
    }
    fn url<'a>(&self, s: &'a Settings) -> Option<&'a str> {
        Some(match self.url_field? {
            UrlField::Ollama => &s.ollama_url,
            UrlField::LmStudio => &s.lmstudio_url,
            UrlField::Custom => &s.custom_url,
        })
    }
    /// A model server is asked afresh each time (its models can change).
    pub fn live(&self) -> bool {
        self.url_field.is_some() || self.id == "llamacpp"
    }
}

/// The model the chat uses: Claude's is the existing `model` setting, the others are kept per provider.
pub fn active_model(s: &Settings) -> String {
    let p = provider(&s.chat_provider);
    let saved = if p.id == "anthropic" { s.model.clone() } else { s.chat_models.get(p.id).cloned().unwrap_or_default() };
    if saved.is_empty() {
        p.default_model.to_string()
    } else {
        saved
    }
}

pub fn with_model(s: &mut Settings, provider: &str, model: &str) {
    if provider == "anthropic" {
        s.model = model.to_string();
    } else {
        s.chat_models.insert(provider.to_string(), model.to_string());
    }
}

/// The picker's chips: every cloud provider, and a model server once it is connected or while it is in use.
pub fn visible(s: &Settings) -> Vec<&'static Provider> {
    PROVIDERS.iter().filter(|p| p.url(s).is_none_or(|u| !u.is_empty()) || s.chat_provider == p.id).collect()
}

/// The model to keep once the list arrives: the saved one if offered, else a sensible one.
pub fn pick_model(p: &Provider, offered: &[String], current: &str) -> Option<String> {
    if offered.is_empty() {
        return None;
    }
    if offered.iter().any(|m| m == current) {
        return Some(current.to_string());
    }
    if let Some(m) = p.prefer.and_then(|want| offered.iter().find(|m| m.contains(want))) {
        return Some(m.clone());
    }
    Some(if offered.iter().any(|m| m == p.default_model) { p.default_model.to_string() } else { offered[0].clone() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(id: u64) -> Ask {
        Ask { id, tool: "open_app".into(), label: "Open Notepad".into() }
    }

    #[test]
    fn a_local_answer_streams_into_one_reply_then_the_finished_text_replaces_it() {
        let mut c = Chat::default();
        assert!(!c.delta("early"), "nothing streams before a question");
        assert_eq!(c.submit("  hi there "), Some("hi there".into()));
        assert_eq!(c.submit("again"), None, "one turn at a time");
        assert!(c.live.is_none(), "the dots show until text arrives");
        assert!(!c.delta(""));
        assert!(c.delta("Hel"));
        assert!(c.delta("Hello"));
        assert!(!c.delta("Hello"), "the same text draws nothing again");
        assert_eq!(c.live.as_deref(), Some("Hello"));
        c.finish(Ok(("Hello there.".into(), None)));
        assert!(!c.sending && c.live.is_none());
        assert_eq!(c.messages, vec![Message::mine("hi there"), Message::reply("Hello there.")]);
    }

    #[test]
    fn an_error_stays_in_the_conversation_and_stop_shows_nothing() {
        let mut c = Chat::default();
        c.submit("q");
        c.finish(Err("No API key".into()));
        assert!(c.messages[1].error && c.messages[1].text == "No API key");
        c.submit("q2");
        c.delta("partial");
        c.finish(Err(STOPPED.into()));
        assert_eq!(c.messages.len(), 3, "Stop: nothing shown for that turn");
        assert!(!c.sending);
        assert_eq!(c.submit("   "), None);
    }

    #[test]
    fn a_tools_question_is_answered_by_its_buttons_or_y_and_n() {
        let mut c = Chat::default();
        c.submit("open notepad");
        c.finish(Ok(("I can open Notepad.".into(), Some(ask(7)))));
        assert_eq!(c.pending().map(|a| a.id), Some(7));
        assert_eq!(c.key_decision('Y', false), Some((7, "once")));
        assert_eq!(c.key_decision('n', false), Some((7, "deny")));
        assert_eq!(c.key_decision('y', true), None, "typing in the field is typing");
        assert_eq!(c.key_decision('x', false), None);
        c.decided(7, Ok("Opened Notepad.".into()));
        assert!(c.pending().is_none());
        assert_eq!(c.messages.last().unwrap().text, "Opened Notepad.");
        assert_eq!(c.key_decision('y', false), None);
        c.finish(Ok(("x".into(), Some(ask(8)))));
        c.decided(8, Err("That request has expired: ask again.".into()));
        assert_eq!(c.messages.last().unwrap().text, "That request has expired: ask again.");
    }

    #[test]
    fn the_ids_and_key_names_match_the_web_side() {
        let ts = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../src/core/providers.ts")).unwrap();
        for p in PROVIDERS {
            assert!(ts.contains(&format!("id: \"{}\"", p.id)), "{}", p.id);
            if let Some(k) = p.key {
                assert!(ts.contains(&format!("key: \"{k}\"")), "{k}");
            }
            assert!(ts.contains(&format!("#{:06X}", p.accent)), "{} accent", p.id);
        }
        assert_eq!(provider("nope").id, "anthropic");
    }

    #[test]
    fn claudes_model_is_the_existing_setting_the_others_are_kept_per_provider() {
        let mut s = Settings { chat_provider: "anthropic".into(), model: String::new(), ..Settings::default() };
        assert_eq!(active_model(&s), "claude-opus-5");
        with_model(&mut s, "anthropic", "claude-sonnet-5");
        assert_eq!(s.model, "claude-sonnet-5");
        s.chat_provider = "openai".into();
        assert_eq!(active_model(&s), "gpt-4o");
        with_model(&mut s, "openai", "gpt-4o-mini");
        assert_eq!(active_model(&s), "gpt-4o-mini");
        assert_eq!(s.model, "claude-sonnet-5", "Claude's stays");
    }

    #[test]
    fn model_servers_show_in_the_picker_once_connected_or_while_in_use() {
        let mut s = Settings { ollama_url: String::new(), lmstudio_url: String::new(), custom_url: String::new(), chat_provider: "anthropic".into(), ..Settings::default() };
        let ids = |s: &Settings| visible(s).iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids(&s), vec!["llamacpp", "anthropic", "google", "openai", "openrouter"]);
        s.ollama_url = "http://localhost:11434".into();
        s.chat_provider = "custom".into();
        assert_eq!(ids(&s), vec!["llamacpp", "anthropic", "google", "openai", "openrouter", "ollama", "custom"]);
    }

    #[test]
    fn the_saved_model_is_kept_when_offered_else_a_sensible_one_is_picked() {
        let offered = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let a = provider("anthropic");
        assert_eq!(pick_model(a, &[], "x"), None);
        assert_eq!(pick_model(a, &offered(&["claude-haiku", "claude-sonnet"]), "claude-sonnet").as_deref(), Some("claude-sonnet"));
        assert_eq!(pick_model(a, &offered(&["claude-haiku", "claude-opus-5"]), "gone").as_deref(), Some("claude-opus-5"));
        let o = provider("ollama");
        assert_eq!(pick_model(o, &offered(&["llama3", "qwen"]), "gone").as_deref(), Some("llama3"));
        let g = provider("google");
        assert_eq!(pick_model(g, &offered(&["gemini-pro", "gemini-2.0-flash"]), "").as_deref(), Some("gemini-2.0-flash"));
    }

    #[test]
    fn every_string_the_native_chat_shows_is_in_all_ten_languages() {
        let mut table = serde_json::Map::new();
        for src in [include_str!("../../../../src/i18n/strings.json"), include_str!("../../../../src/i18n/extra.json")] {
            let v: serde_json::Value = serde_json::from_str(src).unwrap();
            table.extend(v["strings"].as_object().unwrap().clone());
        }
        let used = [
            "Close", "Copy", "Thinking…", "Groovy couldn't answer", "Fix in Settings", "Deny", "Always allow", "Allow once", "Open Settings",
            "Loading models…", "No API key — add it in Settings.", "Choose a model", "Ask anything…", "What can I do for you?",
            "Summarise my unread mail", "Remind me in 10 minutes", "Switch provider or model", "Send", "Stop", "On this PC", "Custom server",
        ];
        for s in used {
            let e = table.get(s).unwrap_or_else(|| panic!("{s} is not in the tables"));
            for lang in crate::i18n::LANGUAGES.iter().filter(|l| **l != "en") {
                assert!(e.get(*lang).and_then(|v| v.as_str()).is_some_and(|t| !t.is_empty()), "{s} in {lang}");
            }
        }
    }
}
