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

#[cfg(windows)]
pub use os::{close, is_open, open};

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
    }

    pub fn is_open() -> bool {
        win::is_open()
    }

    pub fn close() {
        win::close();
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
        match ci_switch().as_deref() {
            Some("web") => return false,
            Some("demo") => with_chat(|c| {
                if c.messages.is_empty() {
                    demo(c);
                }
            }),
            _ => {}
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
            placeholder: t("Ask anything…"),
            on_input: Rc::new(move |i| on_input(&handle, i)),
        };
        let view = CHAT.with(|c| c.borrow().clone());
        let ok = win::open(cfg, view, pos);
        if ok {
            crate::log::line(format!("native chat: open ({} messages, DirectWrite text, RichEdit input)", with_chat(|c| c.messages.len())));
        }
        ok
    }

    /// The settings changed (a provider or model picked): the header follows.
    fn restyle(app: &AppHandle) {
        let (model, providers, provider, current) = models_part(&settings(app));
        win::set_models(model, providers, provider, current);
    }

    fn submit(app: &AppHandle, text: String) {
        let Some(query) = with_chat(|c| c.submit(&text)) else { return };
        win::redraw(&CHAT.with(|c| c.borrow().clone()));
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let reply = {
                let shared = app.state::<crate::Shared>();
                let chat = app.state::<crate::chat::Chat>();
                crate::chat_turn(&app, &shared, &chat, query, None, Some(false)).await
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
                    on_input(app, Input::Closed);
                }
            }
            Input::Closed | Input::Act(Act::Close) => {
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
            },
        }
    }
}
