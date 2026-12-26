// Rust UI stage 3: the native chat, behind the same setting as the native
// island (Settings → Island → "Native island (preview)"). The home's Ask
// opens it in place of the web island's chat. It talks to the same Rust chat
// code as the web chat (lib.rs chat_turn: the switcher, the brains, tools) and
// shows the same `chat-delta` stream; the conversation it shows stays while
// Groovy runs, its window, DirectWrite and RichEdit only while it is open.
//
// markdown.rs (the answers' Markdown), model.rs (the conversation, the
// picker's providers), layout.rs (where everything goes), paint.rs (the
// capsules): pure and tested on Linux. win.rs: the Windows window.

#[allow(dead_code)]
pub mod layout;
#[allow(dead_code)]
pub mod markdown;
#[allow(dead_code)]
pub mod model;
#[allow(dead_code)]
pub mod paint;
#[cfg(windows)]
pub mod win;

/// The chat's input opening warms the AI's connection (resources::state's Wake runs
/// net::warm) before Enter is pressed; at most once per WARM_GAP, so opening and closing
/// the chat again and again sends nothing more.
#[cfg_attr(not(windows), allow(dead_code))]
pub const WARM_GAP: std::time::Duration = std::time::Duration::from_secs(20);

/// True when a warm-up is due now (and then remembers `now`).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn warm_due(last: &std::sync::Mutex<Option<std::time::Instant>>, now: std::time::Instant) -> bool {
    let mut l = last.lock().unwrap();
    if l.is_some_and(|t| now.saturating_duration_since(t) < WARM_GAP) {
        return false;
    }
    *l = Some(now);
    true
}

#[cfg(test)]
mod warm_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn opening_the_chat_warms_once_per_gap() {
        let last = std::sync::Mutex::new(None);
        let t0 = Instant::now();
        assert!(warm_due(&last, t0), "the first open warms");
        assert!(!warm_due(&last, t0 + Duration::from_secs(1)), "reopened at once: no second warm-up");
        assert!(!warm_due(&last, t0 + WARM_GAP - Duration::from_millis(1)));
        assert!(warm_due(&last, t0 + WARM_GAP), "after the gap it warms again");
    }
}

#[cfg(windows)]
pub use os::{basic_turn, close, dictated, is_open, open, open_with_file, set_call, spoken_turn, start_call};

#[cfg(windows)]
mod os {
    use std::cell::RefCell;
    use std::rc::Rc;

    use tauri::{AppHandle, Listener, Manager};

    use super::layout::Act;
    use super::model::{self, Chat, Models};
    use super::win::{self, Config, Input};
    use crate::i18n::t;
    use crate::native_island::home::paint::{accent, Backdrop, Look};

    thread_local! {
        /// The conversation as shown, kept while Groovy runs (main thread).
        static CHAT: RefCell<Chat> = RefCell::new(Chat::default());
        /// A file dropped on the pill that this conversation is about (the web chat's promptContext).
        static CONTEXT: RefCell<Option<crate::chat::ChatContext>> = const { RefCell::new(None) };
    }

    /// The conversation's file, for a turn (any thread asks the main one).
    fn context(app: &AppHandle) -> Option<crate::chat::ChatContext> {
        let (tx, rx) = std::sync::mpsc::channel();
        if app.run_on_main_thread(move || {
            let _ = tx.send(CONTEXT.with(|c| c.borrow().clone()));
        })
        .is_err()
        {
            return None;
        }
        rx.recv().ok().flatten()
    }

    pub fn is_open() -> bool {
        win::is_open()
    }

    pub fn close() {
        win::close();
        CONTEXT.with(|c| *c.borrow_mut() = None);
    }

    /// "Ask a question" about a file dropped on the pill: a new conversation about it (as the web chat starts one).
    pub fn open_with_file(app: &AppHandle, pos: (i32, i32), scale: f32, name: String, path: String) -> bool {
        close();
        with_chat(|c| *c = Chat::default());
        app.state::<crate::chat::Chat>().reset();
        let placeholder = format!("{name} \u{b7} {}", t("Ask a question"));
        CONTEXT.with(|c| *c.borrow_mut() = Some(crate::chat::ChatContext::File { name, path }));
        let ok = open_as(app, pos, scale, placeholder);
        if !ok {
            CONTEXT.with(|c| *c.borrow_mut() = None);
        }
        ok
    }

    fn with_chat<R>(f: impl FnOnce(&mut Chat) -> R) -> R {
        CHAT.with(|c| f(&mut c.borrow_mut()))
    }

    /// Changes the conversation on the main thread, then draws it again.
    fn change(app: &AppHandle, f: impl FnOnce(&mut Chat) -> bool + Send + 'static) {
        let _ = app.run_on_main_thread(move || {
            if with_chat(f) {
                win::redraw(&CHAT.with(|c| c.borrow().clone()));
            }
        });
    }

    fn settings(app: &AppHandle) -> crate::settings::Settings {
        app.state::<crate::Shared>().settings.lock().unwrap().clone()
    }

    fn save(app: &AppHandle, f: impl FnOnce(&mut crate::settings::Settings)) {
        let shared = app.state::<crate::Shared>();
        let mut next = shared.settings.lock().unwrap().clone();
        f(&mut next);
        crate::save_settings(app.clone(), shared, next);
    }

    /// The header's model button and the picker's chips, from the settings.
    fn models_part(s: &crate::settings::Settings) -> ((String, u32), Vec<(&'static str, String, u32)>, String, String) {
        let p = model::provider(&s.chat_provider);
        let m = model::active_model(s);
        let label = if m.is_empty() { t("Choose a model") } else { m.clone() };
        let chips = model::visible(s).into_iter().map(|p| (p.id, p.label(), p.accent)).collect();
        ((label, p.accent), chips, p.id.to_string(), m)
    }

    /// CI only (the `ci` feature): GROOVY_CHAT_DEMO=demo fills the chat with
    /// every state for its screenshots; =web keeps the web chat (its MB beside ours).
    #[cfg(feature = "ci")]
    fn ci_switch() -> Option<String> {
        std::env::var("GROOVY_CHAT_DEMO").ok()
    }

    #[cfg(not(feature = "ci"))]
    fn ci_switch() -> Option<String> {
        None
    }

    /// CI: GROOVY_CHAT_DEMO=call shows a call as the web fix has it (the pill in the
    /// top bar, the words heard only in the call bar, the messages under it).
    fn demo_call(c: &mut Chat) {
        use model::Message;
        use crate::native_island::call::voice::CallState;
        c.messages = vec![
            Message::mine("Okay, are you able to make changes to the app live?"),
            Message::reply("I can't do that yet: I can't change my own app or its code. I can open apps, play music, set reminders and answer questions."),
        ];
        c.call = crate::native_island::call::CallBar { state: Some(CallState::Listening), text: "Okay, yeah, fair enough. Mainly some simple basic changes that I have for you.".into(), level: 0.6, secs: 1, ..Default::default() };
    }

    fn demo(c: &mut Chat) {
        use model::{Ask, Message};
        c.messages = vec![
            Message::mine("How do I start a Rust project? \u{645}\u{631}\u{62d}\u{628}\u{627} \u{1F600}"),
            Message::reply("**Cargo** makes it quick:\n\n1. Install *rustup*\n2. Run `cargo new hello`\n- Read [the book](https://doc.rust-lang.org/book/)\n\n```rust\nfn main() {\n    println!(\"Hello from a long line that keeps going, so the block scrolls sideways\");\n}\n```"),
            Message::mine("Open Notepad"),
            Message { ask: Some(Ask { id: 0, tool: "open_app(notepad)".into(), label: "Open Notepad".into() }), ..Message::reply("I can open Notepad for you.") },
            Message::mine("And the weather?"),
            Message { error: true, ..Message::reply("No API key for Anthropic: add it in Settings \u{2192} Assistant.") },
            Message::mine("Write a haiku"),
        ];
        c.sending = true;
        c.live = Some("Soft keys in the dark,\nGroovy hums a little".into());
    }

    /// Opens the chat where the home was (`pos`, physical px). Main thread.
    pub fn open(app: &AppHandle, pos: (i32, i32), scale: f32) -> bool {
        open_as(app, pos, scale, t("Ask anything…"))
    }

    fn open_as(app: &AppHandle, pos: (i32, i32), scale: f32, placeholder: String) -> bool {
        match ci_switch().as_deref() {
            Some("web") => return false,
            // The web island's call, for the CI's memory comparison: it starts as the island opens.
            Some("webcall") => {
                crate::island_sleep::keep_for_wake("voice-call-start", "null");
                return false;
            }
            Some("demo") => with_chat(|c| {
                if c.messages.is_empty() {
                    demo(c);
                }
            }),
            Some("call") => with_chat(|c| {
                if c.messages.is_empty() {
                    demo_call(c);
                }
            }),
            _ => {}
        }
        // Warm the AI's connection as the input opens, before Enter (debounced).
        static WARMED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
        if super::warm_due(&WARMED, std::time::Instant::now()) {
            crate::resources::state::fire(app, crate::resources::state::Event::Wake);
        }
        static LISTENING: std::sync::Once = std::sync::Once::new();
        LISTENING.call_once(|| {
            let handle = app.clone();
            // The text so far of the answer being written (chat.rs), as the web chat gets it.
            app.listen_any("chat-delta", move |event| {
                let Ok(text) = serde_json::from_str::<String>(event.payload()) else { return };
                change(&handle, move |c| c.delta(&text));
            });
        });
        let s = settings(app);
        let (model, providers, provider, current) = models_part(&s);
        let handle = app.clone();
        let cfg = Config {
            scale,
            rtl: crate::i18n::current() == "ar",
            look: Look { blur: false, backdrop: Backdrop::parse(&s.island_backdrop), accent: accent(&s.groovy_look), palette: crate::native_island::draw::palette(&s.groovy_look) },
            style: s.island_style.clone(),
            model,
            providers,
            provider,
            current_model: current,
            placeholder,
            on_input: Rc::new(move |i| on_input(&handle, i)),
        };
        let view = CHAT.with(|c| c.borrow().clone());
        let ok = win::open(cfg, view, pos);
        if ok {
            crate::log::line(format!("native chat: open ({} messages, DirectWrite text, RichEdit input)", with_chat(|c| c.messages.len())));
        }
        ok
    }

    /// A call or a dictation changed (call/engine.rs, any thread): its bar and buttons follow.
    pub fn set_call(app: &AppHandle, bar: crate::native_island::call::CallBar) {
        change(app, move |c| {
            if c.call == bar {
                return false;
            }
            c.call = bar;
            true
        });
    }

    /// A call's turn (any thread but the main one): shown as a typed one, asked
    /// spoken (chat_turn), its answer streaming in as `chat-delta`. The answer's text.
    pub fn spoken_turn(app: &AppHandle, text: String) -> Result<String, String> {
        let (tx, rx) = std::sync::mpsc::channel();
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            let q = with_chat(|c| c.submit(&text));
            win::redraw(&CHAT.with(|c| c.borrow().clone()));
            let _ = tx.send(q);
        });
        let Some(query) = rx.recv().ok().flatten() else { return Err("busy".into()) };
        let about = context(app);
        let reply = tauri::async_runtime::block_on(async {
            let shared = a.state::<crate::Shared>();
            let chat = a.state::<crate::chat::Chat>();
            crate::chat_turn(&a, &shared, &chat, query, about, Some(true)).await
        });
        let text = reply.as_ref().map(|r| r.text.clone()).map_err(|e| e.clone());
        let reply = reply.map(|r| (r.text, r.action.map(|x| model::Ask { id: x.id, tool: x.tool, label: x.label })));
        change(&a, move |c| {
            c.finish(reply);
            true
        });
        text
    }

    /// Music, volume, the time: answered at once without the AI (voice_basic), shown as a turn.
    pub fn basic_turn(app: &AppHandle, heard: String, reply: String) {
        change(app, move |c| {
            c.messages.push(model::Message::mine(&heard));
            c.messages.push(model::Message::reply(&reply));
            true
        });
    }

    /// A dictation's words: into the field, to edit and send by hand.
    pub fn dictated(app: &AppHandle, text: String) {
        let _ = app.run_on_main_thread(move || win::set_field(&text));
    }

    /// The wake word's call (« Hey Groovy, let's talk »: voice-call-start), as the phone starts
    /// it; nothing when one is already on.
    pub fn start_call(app: &AppHandle) {
        if crate::native_island::call::engine::mode().is_none() {
            call_button(app);
        }
    }

    /// The bar's phone: a call here (instant voice too, over its WebSocket: call/instant.rs).
    fn call_button(app: &AppHandle) {
        use crate::native_island::call::engine;
        if engine::mode().is_some() {
            engine::end();
            return;
        }
        engine::start(app, engine::Mode::Call);
    }

    /// The settings changed (a provider or model picked): the header follows.
    fn restyle(app: &AppHandle) {
        let (model, providers, provider, current) = models_part(&settings(app));
        win::set_models(model, providers, provider, current);
    }

    fn submit(app: &AppHandle, text: String) {
        let Some(query) = with_chat(|c| c.submit(&text)) else { return };
        win::redraw(&CHAT.with(|c| c.borrow().clone()));
        let about = CONTEXT.with(|c| c.borrow().clone());
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let reply = {
                let shared = app.state::<crate::Shared>();
                let chat = app.state::<crate::chat::Chat>();
                crate::chat_turn(&app, &shared, &chat, query, about, Some(false)).await
            };
            let reply = reply.map(|r| (r.text, r.action.map(|a| model::Ask { id: a.id, tool: a.tool, label: a.label })));
            change(&app, move |c| {
                c.finish(reply);
                true
            });
        });
    }

    /// The picker opened, or another provider was picked: its models, asked for only with its key.
    fn load_models(app: &AppHandle) {
        let s = settings(app);
        let p = model::provider(&s.chat_provider);
        let ticket = with_chat(|c| {
            c.request += 1;
            c.picker = Some(Models::Loading);
            c.request
        });
        if p.key.is_some_and(|k| !crate::secrets::present(k)) {
            with_chat(|c| c.picker = Some(Models::NoKey));
            return;
        }
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let got = crate::chat::models(&s, p.id).await;
            let keep = got.as_ref().ok().and_then(|list| model::pick_model(p, &list.iter().map(|m| m.id.clone()).collect::<Vec<_>>(), &model::active_model(&s)));
            if let Some(k) = keep.filter(|k| *k != model::active_model(&s)) {
                let a = app.clone();
                let _ = app.run_on_main_thread(move || {
                    save(&a, |n| model::with_model(n, p.id, &k));
                    restyle(&a);
                });
            }
            let models = match got {
                Ok(list) => Models::List(list.into_iter().map(|m| (m.id, m.label)).collect()),
                Err(e) => Models::Failed(e),
            };
            change(&app, move |c| {
                if c.request != ticket || c.picker.is_none() {
                    return false;
                }
                c.picker = Some(models);
                true
            });
        });
    }

    fn on_input(app: &AppHandle, input: Input) {
        let redraw = || win::redraw(&CHAT.with(|c| c.borrow().clone()));
        match input {
            Input::Submit(text) => submit(app, text),
            Input::Stop => app.state::<crate::chat::Chat>().stop.notify_waiters(),
            Input::Key(k, typing) => {
                if let Some((id, d)) = with_chat(|c| c.key_decision(k, typing)) {
                    on_input(app, Input::Act(Act::Decide(id, d)));
                }
            }
            Input::Escape => {
                if with_chat(|c| c.picker.take().is_some()) {
                    redraw();
                } else {
                    on_input(app, Input::Act(Act::Close));
                }
            }
            // Clicked away on a call: the chat stays, the call bar with it (Esc or Close hang up).
            Input::Closed if crate::native_island::call::engine::mode() == Some(crate::native_island::call::engine::Mode::Call) => {}
            Input::Closed | Input::Act(Act::Close) => {
                // Closing the chat hangs up (as folding the web island ends its call bar's view).
                crate::native_island::call::engine::end();
                close();
                crate::native_island::folded_back(app);
            }
            Input::Act(act) => match act {
                Act::Send => {}
                Act::Suggest(i) => submit(app, t(["Summarise my unread mail", "Remind me in 10 minutes"][i.min(1)])),
                Act::Fix => crate::show_hub(app, Some("assistant")),
                Act::OpenSettings => crate::show_hub(app, None),
                Act::Decide(id, d) => {
                    let r = crate::tools::decide(id, d);
                    with_chat(|c| c.decided(id, r));
                    redraw();
                }
                Act::Copy(i) => {
                    if let Some(code) = win::code_of(i) {
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            let _ = cb.set_text(code);
                        }
                    }
                }
                Act::Link(url) => {
                    if let Err(e) = crate::browser::open(&url) {
                        crate::log::line(format!("native chat: a link could not open: {e}"));
                    }
                }
                Act::ModelButton => {
                    if with_chat(|c| c.sending) {
                        return;
                    }
                    if with_chat(|c| c.picker.take().is_some()) {
                        redraw();
                    } else {
                        load_models(app);
                        redraw();
                    }
                }
                Act::Provider(id) => {
                    if settings(app).chat_provider != id {
                        save(app, |s| s.chat_provider = id.to_string());
                        restyle(app);
                        load_models(app);
                        redraw();
                    }
                }
                Act::Model(id) => {
                    let p = settings(app).chat_provider;
                    save(app, |s| model::with_model(s, model::provider(&p).id, &id));
                    with_chat(|c| c.picker = None);
                    restyle(app);
                    redraw();
                }
                Act::Close => {}
                Act::Call => call_button(app),
                Act::Dictate => {
                    use crate::native_island::call::engine;
                    match engine::mode() {
                        Some(_) => engine::end(),
                        None => {
                            engine::start(app, engine::Mode::Dictate);
                        }
                    }
                }
                Act::Mute => crate::native_island::call::engine::mute(),
                Act::Interrupt => crate::native_island::call::engine::interrupt(),
                Act::EndCall => crate::native_island::call::engine::end(),
                Act::CallFix => {
                    if let Some(fix) = with_chat(|c| c.call.fix) {
                        crate::show_hub(app, Some(fix.page()));
                    }
                }
            },
        }
    }
}
