// Rust UI stage 5: Settings, natively, page by page (docs/plan/RUST_UI_MIGRATION.md
// section 9). The Settings window (the web hub's sidebar and its pages) and the
// island's quick settings, behind Settings → Island → "Native island (preview)".
// model.rs says what each page shows and writes, from the same settings the web
// Settings edits; every change goes through the same `save_settings`, so the
// island, the tray and the web Settings (if open) follow it. Pages not native
// yet show a line and open the web Settings on that page. view.rs lays out,
// paints and names it; win.rs is the window, made on open, destroyed on close.

#[cfg_attr(not(windows), allow(dead_code))]
pub mod cards;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod model;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod share;
#[cfg(windows)]
pub(crate) mod share_os;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod view;
#[cfg(windows)]
pub mod win;
#[cfg(windows)]
pub(crate) mod editor;
#[cfg(windows)]
pub(crate) mod cards_os;
#[cfg(windows)]
pub use cards_os::set as card_on;

#[cfg(windows)]
pub use os::{open, quick};
#[cfg(all(windows, feature = "studio"))]
pub(crate) use os::redraw_if;
#[cfg(all(windows, feature = "ci"))]
pub use os::ci_demo;

#[cfg(windows)]
mod os {
    use std::rc::Rc;
    use std::sync::Arc;

    use tauri::{AppHandle, Manager};

    use super::model::{self, Act, Facts};
    use super::view::{self, Mode};
    use super::win::{self, Config};
    use crate::i18n::{t, tf};
    use crate::native_island::home::paint::{accent, Backdrop, Look};

    const RELEASES: &str = "https://github.com/WavezFX/Groovy-main/releases";

    /// brain_accounts' last answer (it runs the tools, so it is read off the main thread)
    /// and a sign-out pressed once.
    static ACCOUNTS: std::sync::Mutex<Option<serde_json::Value>> = std::sync::Mutex::new(None);
    static SIGN_OUT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    /// Each missing tool's install (model::install_row's `st`), by plan id.
    static INSTALL: std::sync::Mutex<Option<serde_json::Value>> = std::sync::Mutex::new(None);

    /// The newer pages' own state (Facts.extra's parts that aren't read fresh), by page id.
    static EXTRA: std::sync::Mutex<Option<serde_json::Value>> = std::sync::Mutex::new(None);

    pub(super) fn extra_put(page: &str, f: impl FnOnce(&mut serde_json::Value)) {
        let mut g = EXTRA.lock().unwrap();
        let v = g.get_or_insert_with(|| serde_json::json!({}));
        f(&mut v[page]);
    }

    pub(super) fn extra_of(page: &str) -> serde_json::Value {
        EXTRA.lock().unwrap().as_ref().map(|v| v[page].clone()).unwrap_or_default()
    }

    /// What the newer pages show besides the settings (model.rs's Facts.extra), read as they're drawn.
    fn page_extra(app: &AppHandle, id: &str) -> serde_json::Value {
        let mut x = extra_of(id);
        if !x.is_object() {
            x = serde_json::json!({});
        }
        match id {
            #[cfg(feature = "studio")]
            "creator" | "skillslib" => x = crate::creator::ui::extra(app, id),
            "reminders" => {
                let now = crate::db::now();
                let lt = crate::platform::local_time();
                let day = (lt.hour * 3600 + lt.minute * 60 + lt.second) as i64;
                // Local minus UTC, to the quarter hour (time zones), in -12 h..+14 h.
                let off = (day - now.rem_euclid(86_400) + 86_400 + 12 * 3600).rem_euclid(86_400) - 12 * 3600;
                x["now"] = serde_json::json!(now);
                x["offset"] = serde_json::json!((off as f64 / 900.0).round() as i64 * 900);
                x["tasks"] = match crate::tasks::task_list(x["showDone"] == true) {
                    Ok(l) => serde_json::to_value(l).unwrap_or_default(),
                    Err(e) => {
                        x["error"] = serde_json::json!(e);
                        serde_json::json!([])
                    }
                };
            }
            // The credential store, the mail database and Discord's pipe are read off the main
            // thread (CI's first shot of this page caught the page before it), then drawn again.
            "accounts" => load_async(app, "accounts", &x, || {
                let d = tauri::async_runtime::block_on(crate::discord::discord_state());
                serde_json::json!({
                    "mail": crate::mail::mail_accounts().ok().and_then(|l| serde_json::to_value(l).ok()).unwrap_or_else(|| serde_json::json!([])),
                    "ready": serde_json::to_value(crate::mail::mail_oauth_ready()).unwrap_or_default(),
                    "keys": serde_json::Value::Object(model::SERVICES.iter().flat_map(|(_, _, f, _)| f.iter()).map(|(k, _, _)| (k.to_string(), serde_json::json!(crate::secrets::present(k)))).collect()),
                    "discord": { "authorised": d.authorised, "status": d.status, "configured": d.set_up, "secret": crate::discord::discord_has_secret() },
                })
            }),
            "dictation" => {
                if let Some(flow) = app.try_state::<Arc<crate::flow::Flow>>() {
                    let store = flow.store.lock().unwrap();
                    x["history"] = serde_json::to_value(store.history.iter().take(12).collect::<Vec<_>>()).unwrap_or_default();
                    x["words"] = serde_json::json!(store.words.words.len());
                }
                x["deepgram"] = serde_json::json!(crate::secrets::present("deepgram-api-key"));
            }
            "system" => {
                // Read off the main thread (system_status samples the CPU), then drawn again.
                if x["status"].is_null() && x["reading"] != true {
                    extra_put("system", |v| v["reading"] = serde_json::json!(true));
                    system_read(app);
                }
            }
            // The registry's browsers and each agent's config files: off the main thread too.
            "listening" => {
                // The call options' facts (voice.ts's instantVoiceOptions, secretPresent, voiceStatus).
                let model = app.state::<crate::Shared>().settings.lock().unwrap().voice_model.clone();
                let installed = crate::voice::status(&model).installed;
                let c = &mut x["calls"];
                if !c.is_object() {
                    *c = serde_json::json!({});
                }
                c["instant"] = serde_json::json!(crate::calls::instant_voice_options());
                c["installed"] = serde_json::json!(installed);
                c["whisper"] = serde_json::json!(crate::flow::uses_whisper(app));
            }
            "clipboard" => x["items"] = serde_json::to_value(crate::clipboard::clipboard_history()).unwrap_or_default(),
            // The Coding Studio: its projects and the shown folder, read as the page is drawn.
            "studio" => {
                if let Ok(conn) = crate::db::conn() {
                    let list = crate::studio::workspaces(&conn).unwrap_or_default();
                    if x["ws"].as_i64().is_none_or(|id| !list.iter().any(|w| w.id == id)) {
                        x["ws"] = list.iter().find(|w| w.exists).map_or(serde_json::Value::Null, |w| serde_json::json!(w.id));
                    }
                    if let Some(ws) = x["ws"].as_i64() {
                        let dir = x["dir"].as_str().unwrap_or("").to_string();
                        x["entries"] = match crate::studio::root_of(&conn, ws).and_then(|root| crate::studio::list_dir(&root, &dir)) {
                            Ok(e) => serde_json::to_value(e).unwrap_or_default(),
                            Err(e) => serde_json::json!({ "error": e }),
                        };
                    }
                    x["workspaces"] = serde_json::to_value(list).unwrap_or_default();
                }
            }
            "shortcuts" => x["report"] = serde_json::to_value(crate::shortcuts::status(app)).unwrap_or_default(),
            "speechsetup" => {
                // The microphone opens with the page (its level meter) and closes when it's left.
                if x["micOpen"] != true {
                    extra_put("speechsetup", |v| v["micOpen"] = serde_json::json!(true));
                    setup_mic(app);
                    x = extra_of("speechsetup");
                }
            }
            "speaking" => x["eleven"] = serde_json::json!(crate::secrets::present("elevenlabs-api-key")),
            "brains" => x["customKey"] = serde_json::json!(crate::secrets::present(crate::local_chat::CUSTOM_KEY)),
            // Dictation's tabs: Flow's lists and the Notetaker's state, as their pages get them.
            "snippets" => x["list"] = serde_json::to_value(crate::flow::flow_snippets(app.state::<Arc<crate::flow::Flow>>())).unwrap_or_default(),
            "styles" => {
                x["list"] = serde_json::to_value(crate::flow::flow_styles(app.state::<Arc<crate::flow::Flow>>())).unwrap_or_default();
                // The apps with a window now (styles.ts's Add an app), read off the main thread.
                load_async(app, "styles", &x, || serde_json::json!({ "running": tauri::async_runtime::block_on(crate::flow::flow_running_apps()) }));
            }
            "insights" => x["stats"] = serde_json::to_value(crate::flow::flow_stats(app.state::<Arc<crate::flow::Flow>>())).unwrap_or_default(),
            "notes" => x["state"] = serde_json::to_value(crate::notes::notes_state(app.state::<Arc<crate::notes::NoteTaker>>())).unwrap_or_default(),
            "browser" => {
                let a = app.clone();
                load_async(app, "browser", &x, move || {
                    let on = a.state::<crate::Shared>().settings.lock().unwrap().iphone;
                    serde_json::json!({
                        "browsers": crate::browser::browsers(),
                        "agents": serde_json::to_value(crate::agents::list()).unwrap_or_default(),
                        // The Tailscale CLI is asked only while the iPhone app is on.
                        "iphone": serde_json::to_value(crate::iphone::native_status(&a, on)).unwrap_or_default(),
                    })
                })
            }
            other => {
                super::cards_os::extra(app, other, &mut x);
            }
        }
        x
    }

    fn stale(page: &str) {
        extra_put(page, |v| {
            if v.is_object() {
                v["fresh"] = serde_json::Value::Null;
            }
        });
    }

    /// Reads a page's slow parts once on a thread (`fresh` is false until they come), merges them
    /// into its state and draws it again; Act::Go marks them stale so a visit reads them anew.
    pub(super) fn load_async(app: &AppHandle, page: &'static str, x: &serde_json::Value, read: impl FnOnce() -> serde_json::Value + Send + 'static) {
        if x["fresh"] == true || x["reading"] == true {
            return;
        }
        extra_put(page, |v| v["reading"] = serde_json::json!(true));
        let a = app.clone();
        let _ = std::thread::Builder::new().name("groovy-settings-read".into()).spawn(move || {
            let got = read();
            extra_put(page, |v| {
                if let (Some(v), Some(got)) = (v.as_object_mut(), got.as_object()) {
                    v.extend(got.clone());
                } else {
                    *v = got;
                }
                v["fresh"] = serde_json::json!(true);
                v["reading"] = serde_json::Value::Null;
            });
            let b = a.clone();
            let _ = a.run_on_main_thread(move || {
                if win::page_id() == Some(page) {
                    redraw(&b);
                }
            });
        });
    }

    /// The newer pages' controls (task:…, agent:…, phone:…); false: not one of theirs.
    /// Draws the page again from a thread's result (main thread), if it's still `page`.
    pub(crate) fn redraw_if(app: &AppHandle, page: &'static str) {
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            if win::page_id() == Some(page) {
                redraw(&a);
            }
        });
    }

    /// The memory page's own state (MEMORY): one member changed, then drawn again.
    fn memory_put(app: &AppHandle, f: impl FnOnce(&mut serde_json::Value)) {
        {
            let mut g = MEMORY.lock().unwrap();
            f(g.get_or_insert_with(|| serde_json::json!({})));
        }
        redraw(app);
    }

    /// Stage 6: the buttons that opened the web Settings, done here (Fish Audio's test,
    /// Parakeet's download, local models, a memory's editing). True: handled.
    fn hop_act(app: &AppHandle, act: &Act) -> bool {
        let clean = |e: String| e.trim_start_matches("Error: ").to_string();
        match act {
            Act::Press(id) if id == "fish-test" => {
                // voice.ts's Test voice: Fish Audio alone, so its own error shows.
                extra_put("speaking", |v| v["fishTest"] = serde_json::json!("…"));
                redraw(app);
                let a = app.clone();
                let _ = std::thread::Builder::new().name("groovy-settings-fish".into()).spawn(move || {
                    let r = crate::speech::tts::fish_test_play(&a);
                    extra_put("speaking", |v| v["fishTest"] = serde_json::json!(r.err().unwrap_or_default()));
                    redraw_if(&a, "speaking");
                });
            }
            Act::Press(id) if id == "models-download" => {
                // flowsettings.ts's Download / Retry: the progress comes in speech-models events.
                crate::log::line("native settings: Parakeet download started");
                crate::flow::flow_models_download(app.clone());
                redraw(app);
            }
            Act::Press(id) if id == "models-remove" => {
                // ✓ Installed, then "Remove the models" (twice, as the web's confirm).
                let page = win::page_id().unwrap_or("listening");
                if extra_of(page)["removeModels"] == true {
                    extra_put(page, |v| v["removeModels"] = serde_json::Value::Null);
                    crate::flow::flow_models_remove(app.clone());
                } else {
                    extra_put(page, |v| v["removeModels"] = serde_json::json!(true));
                }
                redraw(app);
            }
            Act::Set(key, value) if key.starts_with("local-url:") => {
                let id = key.trim_start_matches("local-url:").to_string();
                let text = value.as_str().unwrap_or("").trim().to_string();
                extra_put("brains", |v| v["local"][&id]["url"] = serde_json::json!(text));
                redraw(app);
            }
            Act::Set(key, value) if key == "local-key" => {
                // The custom server's key, kept for the address beside it (local_set_key binds it there).
                let id = "custom";
                let typed = extra_of("brains")["local"][id]["url"].as_str().unwrap_or("").to_string();
                let key_text = value.as_str().unwrap_or("").trim().to_string();
                let r = if key_text.is_empty() { crate::secrets::clear(crate::local_chat::CUSTOM_KEY) } else { crate::local_chat::set_custom_key(&typed, &key_text) };
                drop(key_text);
                let msg = match r {
                    Ok(()) => {
                        crate::log::line(format!("native settings: the custom server's key stored (read back: {})", crate::secrets::present(crate::local_chat::CUSTOM_KEY)));
                        String::new()
                    }
                    Err(e) => clean(e),
                };
                extra_put("brains", |v| v["local"][id]["status"] = serde_json::json!(msg));
                redraw(app);
            }
            Act::Press(id) if id.starts_with("local-connect:") => {
                // main.ts's Connect: does the server answer, with which models? Saved when it has some.
                let id = id.trim_start_matches("local-connect:").to_string();
                let Some(&(pid, name, field, _)) = model::LOCAL.iter().find(|l| l.0 == id) else { return true };
                let typed = extra_of("brains")["local"][pid]["url"].as_str().unwrap_or("").to_string();
                extra_put("brains", |v| {
                    v["local"][pid]["busy"] = serde_json::json!(true);
                    v["local"][pid]["status"] = serde_json::json!(t("Connecting…"));
                });
                redraw(app);
                let a = app.clone();
                tauri::async_runtime::spawn(async move {
                    let r = crate::local_chat::connect(pid, &typed).await;
                    let status = match r {
                        Ok(server) if server.models.is_empty() => tf("No models yet. Download one in {name} first.", &[("name", &if pid == "custom" { t(name) } else { name.to_string() })]),
                        Ok(server) => {
                            let mut json = settings_json(&a);
                            json[field] = serde_json::json!(server.url);
                            let have = json["chatModels"][pid].as_str().is_some_and(|m| server.models.iter().any(|x| x == m));
                            if !have {
                                json["chatModels"][pid] = serde_json::json!(server.models[0]);
                            }
                            if let Ok(next) = serde_json::from_value::<crate::settings::Settings>(json) {
                                crate::save_settings(a.clone(), a.state::<crate::Shared>(), next);
                            }
                            crate::log::line(format!("native settings: {pid} connected ({} models)", server.models.len()));
                            String::new()
                        }
                        Err(e) => clean(e),
                    };
                    extra_put("brains", |v| {
                        v["local"][pid]["busy"] = serde_json::Value::Null;
                        v["local"][pid]["status"] = serde_json::json!(status);
                    });
                    redraw_if(&a, "brains");
                });
            }
            Act::Press(id) if id.starts_with("local-use:") || id.starts_with("local-off:") => {
                let (off, pid) = (id.starts_with("local-off:"), &id[10..]);
                let Some(&(pid, _, field, _)) = model::LOCAL.iter().find(|l| l.0 == pid) else { return true };
                let mut json = settings_json(app);
                if off {
                    json[field] = serde_json::json!("");
                    if json["chatProvider"] == pid {
                        json["chatProvider"] = serde_json::json!("anthropic");
                    }
                    if pid == "custom" {
                        let _ = crate::secrets::clear(crate::local_chat::CUSTOM_KEY);
                    }
                } else {
                    json["chatProvider"] = serde_json::json!(pid);
                }
                if let Ok(next) = serde_json::from_value::<crate::settings::Settings>(json) {
                    crate::log::line(format!("native settings: {pid} {}", if off { "disconnected" } else { "used in chat" }));
                    crate::save_settings(app.clone(), app.state::<crate::Shared>(), next);
                }
                redraw(app);
            }
            Act::Press(id) if id == "local-busy" => {}
            // ── The home's Clipboard card ──
            Act::Press(id) if id.starts_with("clip:copy:") => {
                // Copied back, ready to paste: the card closes, as the web's does.
                match crate::clipboard::clipboard_copy(id[10..].parse().unwrap_or(usize::MAX)) {
                    Ok(()) => win::close(),
                    Err(e) => crate::log::line(format!("native settings: clipboard copy: {e}")),
                }
            }
            // ── The Coding Studio (stage 6, item 3) ──
            Act::Press(id) if id.starts_with("studio:") => studio_press(app, &id["studio:".len()..]),
            Act::Set(key, value) if matches!(key.as_str(), "studio:dirty" | "studio:find" | "studio:newproj" | "studio:ask" | "studio:incl") => studio_set(app, key, value.clone()),
            Act::Set(key, value) if key == "studio:commit-msg" => {
                extra_put("studio", |v| v["commitMsg"] = value.clone());
                redraw(app);
            }
            Act::Set(key, value) if key == "studio:cmd" => {
                // Run: Groovy's own question first (or "always" for it here), as studio_run.
                let command = value.as_str().unwrap_or("").trim().to_string();
                let x = extra_of("studio");
                if x["run"]["id"].is_u64() && x["run"]["done"] != true {
                    extra_put("studio", |v| v["message"] = serde_json::json!(t("A command is already running.")));
                    redraw(app);
                    return true;
                }
                let Some(ws) = x["ws"].as_i64() else { return true };
                studio_listen(app);
                extra_put("studio", |v| v["run"] = serde_json::json!({ "command": command }));
                let a = app.clone();
                tauri::async_runtime::spawn(async move {
                    match crate::studio::run_asked(&a, None, ws, command.clone(), None).await {
                        Ok(id) => extra_put("studio", |v| v["run"] = serde_json::json!({ "id": id, "command": command, "output": "" })),
                        Err(e) => extra_put("studio", |v| v["run"] = serde_json::json!({ "command": command, "output": e, "done": true })),
                    }
                    redraw_if(&a, "studio");
                });
                redraw(app);
            }
            Act::Set(key, value) if key == "studio:search" => {
                let q = value.as_str().unwrap_or("").trim().to_string();
                extra_put("studio", |v| {
                    v["query"] = serde_json::json!(q);
                    v["hits"] = serde_json::Value::Null;
                });
                let ws = extra_of("studio")["ws"].as_i64();
                if let (Some(ws), false) = (ws, q.is_empty()) {
                    let a = app.clone();
                    let _ = std::thread::Builder::new().name("groovy-studio-search".into()).spawn(move || {
                        let hits = crate::db::conn().and_then(|c| crate::studio::root_of(&c, ws)).map(|root| crate::studio::search(&root, &q, 200)).unwrap_or_default();
                        extra_put("studio", |v| v["hits"] = serde_json::to_value(hits).unwrap_or_default());
                        redraw_if(&a, "studio");
                    });
                }
                redraw(app);
            }
            Act::Press(id) if id == "clip-clear" => {
                crate::clipboard::clipboard_clear();
                redraw(app);
            }
            // ── Shortcuts (settings/main.ts's record) ──
            Act::Press(id) if id.starts_with("sc:rec:") => {
                let sc = id[7..].to_string();
                // Ours let go meanwhile, so the keys reach the recorder (shortcuts_suspend(true)).
                crate::shortcuts::suspend(app);
                win::record(true);
                extra_put("shortcuts", |v| {
                    v["recording"] = serde_json::json!(sc);
                    v["feedback"] = serde_json::json!("");
                });
                redraw(app);
            }
            Act::Set(key, value) if key == "sc:press" => {
                let Some(sc) = extra_of("shortcuts")["recording"].as_str().map(str::to_string) else {
                    win::record(false);
                    return true;
                };
                let b = |i: usize| value[i].as_bool().unwrap_or(false);
                let (keys, feedback) = match model::record_press(value[0].as_u64().unwrap_or(0) as u16, b(1), b(2), b(3), b(4)) {
                    model::Recorded::Pending => return true,
                    model::Recorded::NeedsModifier => (None, Some(t("Hold Ctrl, Alt or the Windows key with it."))),
                    model::Recorded::Unsupported => (None, Some(t("That key can't be used in a shortcut."))),
                    model::Recorded::Cancel => (Some(None), None),
                    model::Recorded::Clear => (Some(Some(String::new())), None),
                    model::Recorded::Keys(k) => (Some(Some(k)), None),
                };
                let Some(keys) = keys else {
                    extra_put("shortcuts", |v| v["feedback"] = serde_json::json!(feedback));
                    redraw(app);
                    return true;
                };
                shortcuts_done(app);
                if let Some(k) = keys {
                    crate::log::line(format!("native settings: shortcut {sc} recorded ({})", if k.is_empty() { "none" } else { &k }));
                    on_act(app, Act::Set(format!("sc:keys:{sc}"), serde_json::json!(k)));
                }
                redraw(app);
            }
            Act::Press(id) if id == "sc-reset" => on_act(app, Act::Set("sc-reset".into(), serde_json::json!(true))),
            // ── Set up speech (speechsetup.ts) ──
            Act::Press(id) if id == "setup-test" => {
                if extra_of("speechsetup")["testing"] == true {
                    return true;
                }
                crate::speech::check::speech_check_reset();
                extra_put("speechsetup", |v| {
                    v["testing"] = serde_json::json!(true);
                    v["test"] = serde_json::json!(tf("Listening… {0}", &[("0", "5")]));
                });
                redraw(app);
                let a = app.clone();
                let _ = std::thread::Builder::new().name("groovy-settings-test".into()).spawn(move || {
                    for left in (1..5).rev() {
                        std::thread::sleep(std::time::Duration::from_secs(1));
                        extra_put("speechsetup", |v| v["test"] = serde_json::json!(tf("Listening… {0}", &[("0", &left.to_string())])));
                        redraw_if(&a, "speechsetup");
                    }
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    extra_put("speechsetup", |v| v["test"] = serde_json::json!(t("Writing it down…")));
                    redraw_if(&a, "speechsetup");
                    let r = tauri::async_runtime::block_on(crate::speech::check::speech_check_stop());
                    extra_put("speechsetup", |v| {
                        v["testing"] = serde_json::Value::Null;
                        match &r {
                            Ok(heard) => {
                                v["test"] = serde_json::json!(tf("Heard: “{0}”", &[("0", heard)]));
                                v["heard"] = serde_json::json!(true);
                            }
                            Err(e) => v["test"] = serde_json::json!(format!("⚠ {e}")),
                        }
                    });
                    let b = a.clone();
                    let _ = a.run_on_main_thread(move || {
                        if win::page_id() == Some("speechsetup") {
                            setup_mic(&b);
                            redraw(&b);
                        }
                    });
                });
            }
            Act::Press(id) if id == "setup-done" => {
                let what = extra_of("speechsetup")["pending"].as_str().unwrap_or("").to_string();
                let flow = app.state::<Arc<crate::flow::Flow>>();
                let mut prefs = flow.store.lock().unwrap().prefs.clone();
                prefs.speech_setup_done = true;
                match what.as_str() {
                    "dictation" => prefs.enabled = true,
                    "voice" => prefs.voice = true,
                    _ => {}
                }
                crate::flow::flow_set_prefs(app.clone(), flow, prefs);
                crate::log::line(format!("native settings: speech set up{}", if what.is_empty() { String::new() } else { format!(" ({what} on)") }));
                setup_leave();
                extra_put("speechsetup", |v| *v = serde_json::json!({}));
                let page = if what == "voice" { "listening" } else { "dictation" };
                win::show(build(app, page), model::sidebar_of(page));
            }
            Act::Set(key, value) if matches!(key.as_str(), "/_flow/voice" | "/_flow/enabled") && value == &serde_json::json!(true) && setup_needed(app) => {
                // speechsetup.ts's needsSetup: the setup first, turning it on when done.
                let what = if key == "/_flow/voice" { "voice" } else { "dictation" };
                extra_put("speechsetup", |v| v["pending"] = serde_json::json!(what));
                crate::log::line(format!("native settings: speech isn't set up: the setup opens first ({what})"));
                win::show(build(app, "speechsetup"), model::sidebar_of("speechsetup"));
            }
            Act::Set(key, value) if key == "/_flow/mic" && win::page_id() == Some("speechsetup") => {
                // The microphone picked is opened at once, so its level shows (speechsetup.ts's open).
                let Ok(mut prefs) = serde_json::from_value::<crate::flow::store::Prefs>(settings_json(app)["_flow"].clone()) else { return true };
                prefs.mic = value.as_str().unwrap_or("").to_string();
                crate::flow::flow_set_prefs(app.clone(), app.state::<Arc<crate::flow::Flow>>(), prefs);
                setup_mic(app);
                redraw(app);
            }
            // ── Memory (memory.ts) ──
            Act::Set(key, value) if key == "mem:addkind" => {
                let v = value.clone();
                memory_put(app, |m| m["addKind"] = v);
            }
            Act::Set(key, value) if key == "mem:add" => {
                let text = value.as_str().unwrap_or("").trim().to_string();
                if text.is_empty() {
                    return true;
                }
                let kind = MEMORY.lock().unwrap().as_ref().and_then(|m| m["addKind"].as_str().map(str::to_string)).unwrap_or_else(|| "fact".into());
                let msg = crate::memory::memory_add(kind, text).err().map(clean).unwrap_or_default();
                memory_put(app, |m| m["message"] = serde_json::json!(msg));
            }
            Act::Press(id) if id.starts_with("mem:open:") => {
                let mid: i64 = id[9..].parse().unwrap_or(0);
                memory_put(app, |m| {
                    m["open"] = if m["open"].as_i64() == Some(mid) { serde_json::Value::Null } else { serde_json::json!(mid) };
                    m["delete"] = serde_json::Value::Null;
                });
            }
            Act::Set(key, value) if key.starts_with("mem:text:") || key.starts_with("mem:kind:") => {
                let mid: i64 = key[9..].parse().unwrap_or(0);
                let Some(e) = crate::memory::memory_list(None).ok().and_then(|l| l.into_iter().find(|e| e.id == mid)) else { return true };
                let v = value.as_str().unwrap_or("").to_string();
                let (kind, content) = if key.starts_with("mem:kind:") { (v, e.content) } else { (e.kind, v) };
                let msg = crate::memory::memory_update(mid, kind, content, e.pinned).err().map(clean).unwrap_or_default();
                memory_put(app, |m| m["message"] = serde_json::json!(msg));
            }
            Act::Press(id) if id.starts_with("mem:pin:") => {
                let mid: i64 = id[8..].parse().unwrap_or(0);
                let Some(e) = crate::memory::memory_list(None).ok().and_then(|l| l.into_iter().find(|e| e.id == mid)) else { return true };
                let msg = crate::memory::memory_update(mid, e.kind, e.content, !e.pinned).err().map(clean).unwrap_or_default();
                memory_put(app, |m| m["message"] = serde_json::json!(msg));
            }
            Act::Press(id) if id.starts_with("mem:del:") => {
                // Twice, as memory.ts's confirmClick.
                let mid: i64 = id[8..].parse().unwrap_or(0);
                let armed = MEMORY.lock().unwrap().as_ref().and_then(|m| m["delete"].as_i64()) == Some(mid);
                if armed {
                    let msg = crate::memory::memory_delete(mid).err().map(clean).unwrap_or_default();
                    memory_put(app, |m| {
                        m["delete"] = serde_json::Value::Null;
                        m["open"] = serde_json::Value::Null;
                        m["message"] = serde_json::json!(msg);
                    });
                } else {
                    memory_put(app, |m| m["delete"] = serde_json::json!(mid));
                }
            }
            Act::Set(key, value) if key == "mem:dir" => {
                let msg = crate::memory::memory_set_dir(value.as_str().unwrap_or("").to_string()).err().map(clean).unwrap_or_default();
                memory_put(app, |m| m["message"] = serde_json::json!(msg));
            }
            Act::Press(id) if id == "mem-export" => {
                let msg = match crate::memory::memory_export() {
                    Ok(path) => tf("Saved to {path}", &[("path", &path)]),
                    Err(e) => clean(e),
                };
                memory_put(app, |m| m["message"] = serde_json::json!(msg));
            }
            _ => return false,
        }
        true
    }

    /// speechsetup.ts's needsSetup: not set up yet, or the engine's model missing.
    fn setup_needed(app: &AppHandle) -> bool {
        let done = app.state::<Arc<crate::flow::Flow>>().store.lock().unwrap().prefs.speech_setup_done;
        !(done && crate::speech::is_ready())
    }

    /// A recording ends: our shortcuts registered again from what is saved by now.
    fn shortcuts_done(app: &AppHandle) {
        win::record(false);
        extra_put("shortcuts", |v| v["recording"] = serde_json::Value::Null);
        let stored = app.state::<crate::Shared>().settings.lock().unwrap().shortcuts.clone();
        crate::shortcuts::apply(app, &stored);
    }

    /// Set up speech: the microphone opened for its level meter (speech_check_start).
    fn setup_mic(app: &AppHandle) {
        let mic = app.state::<Arc<crate::flow::Flow>>().store.lock().unwrap().prefs.mic.clone();
        let err = crate::speech::check::speech_check_start(app.clone(), mic).err().unwrap_or_default();
        extra_put("speechsetup", |v| v["micError"] = serde_json::json!(err));
    }

    /// Set up speech left: the microphone closed (speechsetup.ts's onLeave).
    fn setup_leave() {
        crate::speech::check::speech_check_cancel();
        extra_put("speechsetup", |v| {
            v["level"] = serde_json::Value::Null;
            v["micOpen"] = serde_json::Value::Null;
        });
    }

    /// What a page holds open is let go when it is left or closed: a shortcut being recorded,
    /// the setup's microphone.
    fn leave(app: &AppHandle, from: Option<&str>) {
        match from {
            Some("shortcuts") if extra_of("shortcuts")["recording"].is_string() => shortcuts_done(app),
            Some("speechsetup") => setup_leave(),
            _ => {}
        }
    }

    /// Download progress and voice changes made elsewhere: the voice pages drawn again (one
    /// listener each for the run, registered on the first open; nothing runs at rest).
    fn listen_once(app: &AppHandle) {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            use tauri::Listener;
            // The setup's microphone level (≤ 15 a second, only while that page holds it open).
            let a = app.clone();
            app.listen_any("speech-level", move |event| {
                let level: f64 = serde_json::from_str(event.payload()).unwrap_or(0.0);
                extra_put("speechsetup", |v| v["level"] = serde_json::json!(level));
                let b = a.clone();
                let _ = a.run_on_main_thread(move || {
                    if win::page_id() == Some("speechsetup") {
                        redraw(&b);
                    }
                });
            });
            for ev in ["speech-models", "tts-status-changed"] {
                let a = app.clone();
                app.listen_any(ev, move |_| {
                    let b = a.clone();
                    let _ = a.run_on_main_thread(move || {
                        if matches!(win::page_id(), Some("listening" | "speaking" | "dictation" | "speechsetup")) {
                            redraw(&b);
                        }
                    });
                });
            }
        });
    }

    fn extra_act(app: &AppHandle, act: &Act) -> bool {
        match act {
            Act::Set(key, value) if key == "task:add" => {
                let text = value.as_str().unwrap_or("").trim().to_string();
                if text.is_empty() {
                    return true;
                }
                let due = model::DUE.get(extra_of("reminders")["due"].as_u64().unwrap_or(0) as usize).copied().unwrap_or(0);
                let now = crate::db::now();
                // No time picked: one in its words is read, as the island's « remind me » does.
                let (text, at) = match due {
                    0 => match crate::tasks::task_parse(text.clone()).and_then(|p| serde_json::to_value(p).ok()) {
                        Some(p) if p["text"].as_str().is_some_and(|t| !t.is_empty()) => (p["text"].as_str().unwrap_or("").to_string(), p["dueAt"].as_i64()),
                        _ => (text, None),
                    },
                    -1 => {
                        let lt = crate::platform::local_time();
                        let day = (lt.hour * 3600 + lt.minute * 60 + lt.second) as i64;
                        (text, Some(now - day + 86_400 + 9 * 3600))
                    }
                    m => (text, Some(now + m * 60)),
                };
                let r = crate::tasks::task_add(text, at);
                extra_put("reminders", |v| {
                    v["error"] = serde_json::json!(r.err().unwrap_or_default());
                    v["due"] = serde_json::json!(0);
                });
                redraw(app);
            }
            Act::Set(key, value) if key == "task:due" => {
                let at = model::DUE.iter().position(|d| value.as_i64() == Some(*d)).unwrap_or(0);
                extra_put("reminders", |v| v["due"] = serde_json::json!(at));
                redraw(app);
            }
            Act::Set(key, value) if key.starts_with("task:done:") => {
                if let Ok(id) = key.trim_start_matches("task:done:").parse::<i64>() {
                    if let Err(e) = crate::tasks::task_set_done(id, value == true) {
                        crate::log::line(format!("native settings: task {id}: {e}"));
                    }
                }
                redraw(app);
            }
            Act::Press(id) if matches!(id.as_str(), "phone:pair" | "phone:renew" | "phone:copy") => {
                // phone.ts's reveal: the code only when asked for, drawn here as a QR (no web page).
                if id == "phone:copy" {
                    let r = crate::phone_link::pairing_native(app, false).and_then(|p| arboard::Clipboard::new().and_then(|mut c| c.set_text(p.link)).map_err(|e| e.to_string()));
                    extra_put("browser", |v| v["pairing"]["copied"] = serde_json::json!(r.is_ok()));
                    redraw(app);
                    return true;
                }
                let renew = id == "phone:renew";
                let pairing = match crate::phone_link::pairing_native(app, renew) {
                    Ok(p) => match crate::phone_link::pairing::qr_modules(&p.link) {
                        Some((side, dark)) => serde_json::json!({ "side": side, "dark": dark, "host": p.host, "port": p.port, "relay": p.relay }),
                        None => serde_json::json!({ "error": t("Could not show the pairing code.") }),
                    },
                    Err(e) => serde_json::json!({ "error": e }),
                };
                crate::log::line(format!("native settings: pairing code shown natively{}", if renew { " (new)" } else { "" }));
                extra_put("browser", |v| v["pairing"] = pairing);
                redraw(app);
            }
            Act::Set(key, value) if key == "snip:trigger" || key == "snip:text" => {
                let k = if key == "snip:text" { "text" } else { "trigger" };
                extra_put("snippets", |v| v[k] = value.clone());
                redraw(app);
            }
            Act::Press(id) if id.starts_with("snip:") => {
                // words.ts's snippetsPage: Save adds or replaces, Edit fills the form, Delete removes.
                let flow = app.state::<Arc<crate::flow::Flow>>();
                let mut list = crate::flow::flow_snippets(flow.clone());
                let x = extra_of("snippets");
                let clear = |v: &mut serde_json::Value| {
                    v["trigger"] = serde_json::Value::Null;
                    v["text"] = serde_json::Value::Null;
                    v["editing"] = serde_json::Value::Null;
                };
                if id == "snip:save" {
                    let tr = x["trigger"].as_str().unwrap_or("").trim().to_string();
                    let tx = x["text"].as_str().unwrap_or("").to_string();
                    if tr.is_empty() || tx.trim().is_empty() {
                        return true;
                    }
                    match x["editing"].as_str().and_then(|e| list.iter_mut().find(|s| s.id == e)) {
                        Some(sn) => {
                            sn.trigger = tr;
                            sn.text = tx;
                        }
                        None => list.push(crate::flow::text::Snippet { id: crate::flow::text::new_id(), trigger: tr, text: tx }),
                    }
                    crate::flow::flow_set_snippets(flow, list);
                    extra_put("snippets", clear);
                } else if id == "snip:cancel" {
                    extra_put("snippets", clear);
                } else if let Some(e) = id.strip_prefix("snip:edit:") {
                    if let Some(sn) = list.iter().find(|s| s.id == e) {
                        let (tr, tx, e) = (sn.trigger.clone(), sn.text.clone(), e.to_string());
                        extra_put("snippets", |v| {
                            v["trigger"] = serde_json::json!(tr);
                            v["text"] = serde_json::json!(tx);
                            v["editing"] = serde_json::json!(e);
                        });
                    }
                } else if let Some(d) = id.strip_prefix("snip:delete:") {
                    list.retain(|s| s.id != d);
                    crate::flow::flow_set_snippets(flow, list);
                }
                redraw(app);
            }
            Act::Set(key, value) if key.starts_with("style:") => {
                // styles.ts: an app's own style.
                let flow = app.state::<Arc<crate::flow::Flow>>();
                let app_id = key.trim_start_matches("style:");
                let mut list = crate::flow::flow_styles(flow.clone());
                let Ok(style) = serde_json::from_value::<crate::flow::store::Style>(value.clone()) else { return true };
                if let Some(a) = list.iter_mut().find(|a| a.id == app_id) {
                    a.style = style;
                }
                crate::flow::flow_set_styles(flow, list);
                redraw(app);
            }
            Act::Press(id) if id.starts_with("style:") => {
                let flow = app.state::<Arc<crate::flow::Flow>>();
                let mut list = crate::flow::flow_styles(flow.clone());
                if let Some(d) = id.strip_prefix("style:delete:") {
                    list.retain(|a| a.id != d);
                } else if let Some(a) = id.strip_prefix("style:add:") {
                    let running = extra_of("styles")["running"].clone();
                    let name = running.as_array().into_iter().flatten().find(|r| r["id"] == a).and_then(|r| r["name"].as_str()).unwrap_or(a).to_string();
                    let style = flow.store.lock().unwrap().prefs.default_style;
                    if !list.iter().any(|x| x.id == a) {
                        list.push(crate::flow::store::AppStyle { id: a.to_string(), name, style });
                    }
                }
                crate::flow::flow_set_styles(flow, list);
                redraw(app);
            }
            Act::Set(key, value) if key == "stats:period" => {
                extra_put("insights", |v| v["period"] = value.clone());
                redraw(app);
            }
            Act::Set(key, value) if key.starts_with("note:") => {
                let taker = app.state::<Arc<crate::notes::NoteTaker>>();
                if let Some(id) = key.strip_prefix("note:rename:") {
                    crate::notes::notes_rename(app.clone(), taker, id.to_string(), value.as_str().unwrap_or("").trim().to_string());
                } else if let Some((id, todo)) = key.strip_prefix("note:todo:").and_then(|r| r.split_once(':')) {
                    crate::notes::notes_toggle_todo(app.clone(), taker, id.to_string(), todo.to_string());
                }
                redraw(app);
            }
            Act::Press(id) if id.starts_with("note:") => {
                // notes.ts's buttons, through the same commands.
                let taker = app.state::<Arc<crate::notes::NoteTaker>>();
                let mut parts = id.splitn(3, ':').skip(1);
                let (op, nid) = (parts.next().unwrap_or(""), parts.next().unwrap_or("").to_string());
                match op {
                    "start" => {
                        let a = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let r = crate::notes::notes_start(a.clone()).await;
                            extra_put("notes", |v| v["message"] = serde_json::json!(r.err().unwrap_or_default()));
                            let b = a.clone();
                            let _ = a.run_on_main_thread(move || {
                                if win::page_id() == Some("notes") {
                                    redraw(&b);
                                }
                            });
                        });
                    }
                    "stop" => crate::notes::notes_stop(app.clone()),
                    "summarize" => crate::notes::notes_summarize(app.clone(), nid),
                    "retry" => crate::notes::notes_retry(app.clone(), nid),
                    "copy" => {
                        let md = crate::notes::notes_markdown(taker, nid.clone()).unwrap_or_default();
                        let ok = arboard::Clipboard::new().and_then(|mut c| c.set_text(md)).is_ok();
                        extra_put("notes", |v| v["copied"] = if ok { serde_json::json!(nid) } else { serde_json::Value::Null });
                    }
                    "export" => {
                        let r = crate::notes::notes_export(taker, nid);
                        extra_put("notes", |v| v["message"] = serde_json::json!(r.err().unwrap_or_default()));
                    }
                    "delete" => {
                        // Twice: the second press is "Delete this call and its notes?", as the web asks.
                        if extra_of("notes")["delete"] == nid.as_str() {
                            crate::notes::notes_delete(app.clone(), taker, nid);
                            extra_put("notes", |v| v["delete"] = serde_json::Value::Null);
                        } else {
                            extra_put("notes", |v| v["delete"] = serde_json::json!(nid));
                        }
                    }
                    _ => {}
                }
                redraw(app);
            }
            Act::Set(key, value) if key == "iphone:on" || key == "iphone:wifi" => {
                let (on, wifi) = if key == "iphone:on" { (value == true, None) } else { (true, Some(value == true)) };
                if let Err(e) = crate::iphone::native_switch(app, on, wifi) {
                    crate::log::line(format!("native settings: iphone: {e}"));
                }
                extra_put("browser", |v| v["iphonePair"] = serde_json::Value::Null);
                stale("browser");
                redraw(app);
            }
            Act::Press(id) if id == "iphone:pair" || id == "iphone:serve" || id == "iphone:stop" || id.starts_with("iphone:remove:") => {
                let a = app.clone();
                let id = id.clone();
                // The Tailscale CLI and the keystore are slow: off the UI thread.
                std::thread::spawn(move || {
                    if id == "iphone:pair" {
                        let p = match crate::iphone::pairing(&a) {
                            Ok(p) => serde_json::json!({ "side": p.side, "dark": p.dark, "secure": p.secure }),
                            Err(e) => serde_json::json!({ "error": e }),
                        };
                        extra_put("browser", |v| v["iphonePair"] = p);
                    } else if id == "iphone:serve" {
                        let t = crate::iphone::native_serve();
                        extra_put("browser", |v| v["iphone"]["tailscale"] = serde_json::to_value(t).unwrap_or_default());
                    } else if id == "iphone:stop" {
                        crate::iphone::stop_viewing(&a);
                    } else {
                        crate::iphone::remove_device(&a, id.trim_start_matches("iphone:remove:"));
                        stale("browser");
                    }
                    let b = a.clone();
                    let _ = a.run_on_main_thread(move || redraw(&b));
                });
            }
            Act::Set(key, value) if key == "phone:on" => {
                if let Err(e) = crate::phone_link::set_enabled_native(app, value == true) {
                    crate::log::line(format!("native settings: phone link: {e}"));
                }
                extra_put("browser", |v| v["pairing"] = serde_json::Value::Null);
                redraw(app);
            }
            Act::Press(id) if id.starts_with("task:delete:") => {
                let Ok(n) = id.trim_start_matches("task:delete:").parse::<i64>() else { return true };
                // Twice, as the web's confirmClick.
                if extra_of("reminders")["delete"].as_i64() == Some(n) {
                    let _ = crate::tasks::task_delete(n);
                    extra_put("reminders", |v| v["delete"] = serde_json::Value::Null);
                } else {
                    extra_put("reminders", |v| v["delete"] = serde_json::json!(n));
                }
                redraw(app);
            }
            Act::Press(id) if id == "task:show" => {
                extra_put("reminders", |v| v["showDone"] = serde_json::json!(v["showDone"] != true));
                redraw(app);
            }
            Act::Press(id) if id == "task:clear" => {
                let _ = crate::tasks::task_clear_done();
                redraw(app);
            }
            Act::Press(id) if id.starts_with("agent:preview:") => {
                let rest = id.trim_start_matches("agent:preview:");
                let (agent, install) = rest.rsplit_once(':').map(|(a, i)| (a.to_string(), i == "1")).unwrap_or((rest.to_string(), true));
                match crate::agents::preview(&agent, install) {
                    Ok(plan) => extra_put("browser", |v| {
                        v["plan"] = serde_json::json!({ "agent": agent, "install": install, "diff": plan.diff, "backup": plan.backup, "fingerprint": plan.fingerprint });
                        v["message"] = serde_json::json!("");
                    }),
                    Err(e) => extra_put("browser", |v| v["message"] = serde_json::json!(e)),
                }
                redraw(app);
            }
            Act::Press(id) if id.starts_with("agent:apply:") => {
                // Only the preview the user looked at is written (its fingerprint), as agent_hooks_apply.
                let plan = extra_of("browser")["plan"].clone();
                let agent = id.trim_start_matches("agent:apply:");
                if plan["agent"] == agent {
                    let install = plan["install"] == true;
                    let message = match crate::agents::apply(agent, install, plan["fingerprint"].as_str().unwrap_or("")) {
                        Ok(backups) => {
                            if install {
                                crate::pipe::start(app.clone());
                            }
                            crate::log::line(format!("agent hooks {} for {agent}", if install { "installed" } else { "removed" }));
                            if backups.is_empty() {
                                t("Done.")
                            } else {
                                tf("Done. Previous version saved as {paths}.", &[("paths", &backups.split('\n').collect::<Vec<_>>().join(", "))])
                            }
                        }
                        Err(e) => tf("Could not write: {error}", &[("error", &e)]),
                    };
                    extra_put("browser", |v| {
                        v["plan"] = serde_json::Value::Null;
                        v["message"] = serde_json::json!(message);
                    });
                }
                redraw(app);
            }
            Act::Set(key, value) if key.starts_with("form:") => {
                // A form's field, kept until its button or password sends it (never a password).
                let page = win::page_id().unwrap_or("accounts");
                let name = key.trim_start_matches("form:").to_string();
                extra_put(page, |v| v["form"][name] = value.clone());
                redraw(app);
            }
            Act::Set(key, value) if key.starts_with("pass:") => {
                // Sent at once with what the form holds, then dropped: never kept, never logged.
                let pass = value.as_str().unwrap_or("").to_string();
                let form = extra_of("accounts")["form"].clone();
                let field = |n: &str| form[n].as_str().unwrap_or("").trim().to_string();
                match key.as_str() {
                    "pass:icloud" => mail_connect(app, "icloud", field("icloudEmail"), String::new(), 993, String::new(), pass),
                    "pass:imap" => {
                        let hostport = field("imapHost");
                        let (host, port) = match hostport.rsplit_once(':') {
                            Some((h, p)) if p.parse::<u16>().is_ok() => (h.to_string(), p.parse().unwrap_or(993)),
                            _ => (hostport, 993),
                        };
                        mail_connect(app, "imap", field("imapEmail"), host, port, field("imapUser"), pass);
                    }
                    "pass:gmail-client" => {
                        let m = match crate::mail::mail_oauth_configure("gmail".into(), field("gmailId"), pass) {
                            Ok(()) => t("Saved. Now press Connect."),
                            Err(e) => e,
                        };
                        extra_put("accounts", |v| {
                            v["message"] = serde_json::json!(m);
                            v["setup"] = serde_json::Value::Null;
                        });
                    }
                    "pass:discord" => {
                        let m = crate::discord::discord_configure(field("discordId"), Some(pass)).err().unwrap_or_default();
                        extra_put("accounts", |v| v["check"] = serde_json::json!(m));
                    }
                    _ => {}
                }
                redraw(app);
            }
            Act::Set(key, value) if key.starts_with("service:") => {
                // main.ts's declaredChanged: the list, then a tile for each service on (withServices).
                let id = key.trim_start_matches("service:");
                let mut json = settings_json(app);
                let mut active: Vec<String> = json["activeIntegrations"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).filter(|x| x != id).collect();
                if value == true {
                    active.push(id.to_string());
                }
                let main = json["mainPill"].as_str().unwrap_or("integration_claude").to_string();
                json["islandTiles"] = model::with_services(&json["islandTiles"], &active, &main);
                json["activeIntegrations"] = serde_json::json!(active);
                if let Ok(next) = serde_json::from_value::<crate::settings::Settings>(json) {
                    crate::log::line(format!("native settings: service {id} {}", if value == true { "on" } else { "off" }));
                    crate::save_settings(app.clone(), app.state::<crate::Shared>(), next);
                }
                redraw(app);
            }
            Act::Press(id) if id.starts_with("mail:") => {
                let rest = id.trim_start_matches("mail:");
                if let Some(n) = rest.strip_prefix("disconnect:").and_then(|n| n.parse::<i64>().ok()) {
                    if extra_of("accounts")["disconnect"].as_i64() == Some(n) {
                        let m = match crate::mail::mail_disconnect(app.clone(), n) {
                            Ok(()) => t("Disconnected. Its password or sign-in and what Groovy read from it are deleted."),
                            Err(e) => e,
                        };
                        extra_put("accounts", |v| {
                            v["disconnect"] = serde_json::Value::Null;
                            v["message"] = serde_json::json!(m);
                        });
                    } else {
                        extra_put("accounts", |v| v["disconnect"] = serde_json::json!(n));
                    }
                } else if let Some(p) = rest.strip_prefix("oauth:") {
                    let r = serde_json::to_value(crate::mail::mail_oauth_ready()).unwrap_or_default();
                    if (p == "gmail" && r["google"] == true) || (p == "outlook" && r["microsoft"] == true) {
                        extra_put("accounts", |v| v["message"] = serde_json::json!(t("Finish signing in in your browser…")));
                        let (a, p) = (app.clone(), p.to_string());
                        let _ = std::thread::Builder::new().name("groovy-settings-mail".into()).spawn(move || {
                            let r = tauri::async_runtime::block_on(crate::mail::mail_connect_oauth(a.clone(), p));
                            mail_done(&a, r);
                        });
                    } else {
                        extra_put("accounts", |v| v["setup"] = serde_json::json!(p));
                    }
                } else if rest == "configure:outlook" {
                    let id = extra_of("accounts")["form"]["outlookId"].as_str().unwrap_or("").trim().to_string();
                    let m = match crate::mail::mail_oauth_configure("outlook".into(), id, String::new()) {
                        Ok(()) => t("Saved. Now press Connect."),
                        Err(e) => e,
                    };
                    extra_put("accounts", |v| {
                        v["message"] = serde_json::json!(m);
                        v["setup"] = serde_json::Value::Null;
                    });
                }
                redraw(app);
            }
            Act::Press(id) if id.starts_with("discord:") => {
                let a = app.clone();
                let what = id.trim_start_matches("discord:").to_string();
                let id_typed = extra_of("accounts")["form"]["discordId"].as_str().unwrap_or("").trim().to_string();
                let _ = std::thread::Builder::new().name("groovy-settings-discord".into()).spawn(move || {
                    let mut m = String::new();
                    if what == "connect" {
                        if !id_typed.is_empty() {
                            m = crate::discord::discord_configure(id_typed, None).err().unwrap_or_default();
                        }
                        if m.is_empty() {
                            m = tauri::async_runtime::block_on(crate::discord::discord_authorise()).err().unwrap_or_default();
                        }
                    } else if what == "forget" {
                        m = crate::discord::discord_forget().err().unwrap_or_default();
                    }
                    if m.is_empty() {
                        // discord.ts's step 4 line.
                        let c = tauri::async_runtime::block_on(crate::discord::discord_check());
                        m = if c.working {
                            let who = c.user.as_deref().map_or_else(|| t("Working."), |u| tf("Working: signed in as {user}.", &[("user", u)]));
                            format!("{who} {}", c.channel.as_deref().map_or_else(|| t("Not in a call"), |ch| format!("🔊 {ch}")))
                        } else {
                            c.message
                        };
                    }
                    extra_put("accounts", |v| {
                        v["check"] = serde_json::json!(m);
                        v["fresh"] = serde_json::Value::Null;
                    });
                    let b = a.clone();
                    let _ = a.run_on_main_thread(move || {
                        if win::page_id() == Some("accounts") {
                            redraw(&b);
                        }
                    });
                });
            }
            Act::Press(id) if id.starts_with("open:") || id.starts_with("keypage:") => {
                // Only the pages the web links to.
                let url = match id.as_str() {
                    "open:apple" => Some("https://appleid.apple.com/"),
                    "open:discord" => Some("https://discord.com/developers/applications"),
                    other => model::KEY_PAGES.iter().find(|(k, _)| Some(*k) == other.strip_prefix("keypage:")).map(|(_, u)| *u),
                };
                if let Some(u) = url {
                    crate::platform::open_url(u);
                }
            }
            Act::Set(key, value) if key == "wardrobe:name" => {
                // naming.ts's checkName, then the same assistant.name the web page writes.
                match model::check_name(value.as_str().unwrap_or("")) {
                    Ok(name) => {
                        extra_put("wardrobe", |v| v["name_error"] = serde_json::Value::Null);
                        let mut json = settings_json(app);
                        json["assistant"]["name"] = serde_json::json!(name);
                        if let Ok(next) = serde_json::from_value::<crate::settings::Settings>(json) {
                            crate::save_settings(app.clone(), app.state::<crate::Shared>(), next);
                        }
                    }
                    Err(why) => extra_put("wardrobe", |v| v["name_error"] = serde_json::json!(why)),
                }
                redraw(app);
            }
            Act::Set(key, value) if key.starts_with("wardrobe:color:") => {
                // A colour typed as its hex (wardrobe.ts's colour input), saved as the web saves it.
                let arg = format!("{}={}", key.trim_start_matches("wardrobe:color:"), value.as_str().unwrap_or(""));
                wardrobe_save(app, "color", &arg, None);
            }
            Act::Set(key, value) if key == "wardrobe:preset" => {
                let name = value.as_str().unwrap_or("").trim().to_string();
                wardrobe_save(app, "preset", &name, Some(tf("Saved “{name}”.", &[("name", &name)])));
            }
            Act::Press(id) if id.starts_with("wardrobe:") => {
                let rest = id.trim_start_matches("wardrobe:");
                let (what, arg) = rest.split_once(':').unwrap_or((rest, ""));
                // Reset and Delete ask twice, as the web's confirmClick.
                let x = extra_of("wardrobe");
                let armed = match what {
                    "reset" => x["reset"] == true,
                    "delete" => x["delete"].as_u64().map(|n| n.to_string()).as_deref() == Some(arg),
                    _ => true,
                };
                extra_put("wardrobe", |v| {
                    v["reset"] = serde_json::json!(what == "reset" && !armed);
                    v["delete"] = if what == "delete" && !armed { serde_json::json!(arg.parse::<u64>().ok()) } else { serde_json::Value::Null };
                });
                if armed {
                    wardrobe_save(app, what, arg, None);
                } else {
                    redraw(app);
                }
            }
            Act::Set(key, value) if key == "flow:word" => {
                // A word for the Dictionary (words.ts's Add), every engine told it.
                let w = value.as_str().unwrap_or("").trim().to_string();
                if let (false, Some(flow)) = (w.is_empty(), app.try_state::<Arc<crate::flow::Flow>>()) {
                    let mut words = flow.store.lock().unwrap().words.clone();
                    if !words.words.contains(&w) {
                        words.words.push(w);
                        crate::flow::flow_set_words(flow, words);
                    }
                }
                redraw(app);
            }
            Act::Press(id) if id.starts_with("flow:") => {
                let Some(flow) = app.try_state::<Arc<crate::flow::Flow>>() else { return true };
                let rest = id.trim_start_matches("flow:");
                if rest == "paste" {
                    crate::flow::flow_paste_again(app.clone(), flow);
                } else if let Some(e) = rest.strip_prefix("copy:") {
                    let text = flow.store.lock().unwrap().history.iter().find(|x| x.id == e).map(|x| x.text.clone());
                    if let Some(text) = text {
                        crate::flow::flow_copy(text);
                    }
                } else if let Some(e) = rest.strip_prefix("delete:") {
                    crate::flow::flow_delete(flow, e.to_string());
                } else if let Some(which) = rest.strip_prefix("erase:") {
                    // Twice, as the web asks again before erasing.
                    if extra_of("dictation")["erase"] == which {
                        crate::flow::flow_clear(flow, which == "everything");
                        extra_put("dictation", |v| v["erase"] = serde_json::Value::Null);
                    } else {
                        extra_put("dictation", |v| v["erase"] = serde_json::json!(which));
                    }
                }
                redraw(app);
            }
            Act::Press(id) if id == "system:refresh" => system_read(app),
            Act::Press(id) if id == "open:deepgram" => crate::platform::open_url("https://console.deepgram.com/"),
            Act::Press(id) if id == "agent:cancel" => {
                extra_put("browser", |v| v["plan"] = serde_json::Value::Null);
                redraw(app);
            }
            _ => return false,
        }
        true
    }

    /// system.ts's meters, read once (no timer: Refresh reads them again).
    fn system_read(app: &AppHandle) {
        let a = app.clone();
        let _ = std::thread::Builder::new().name("groovy-settings-system".into()).spawn(move || {
            let st = tauri::async_runtime::block_on(crate::system::system_status());
            extra_put("system", |v| {
                v["status"] = serde_json::to_value(st).unwrap_or_default();
                v["reading"] = serde_json::Value::Null;
            });
            let b = a.clone();
            let _ = a.run_on_main_thread(move || {
                if win::page_id() == Some("system") {
                    redraw(&b);
                }
            });
        });
    }

    /// The terminal's output and its end (studio.rs emits them for the Studio), into the page.
    fn studio_listen(app: &AppHandle) {
        use tauri::Listener;
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let a = app.clone();
            app.listen_any("studio-output", move |e| {
                let Ok(v) = serde_json::from_str::<serde_json::Value>(e.payload()) else { return };
                extra_put("studio", |x| {
                    if x["run"]["id"] == v["run"] {
                        let mut out = x["run"]["output"].as_str().unwrap_or("").to_string();
                        out.push_str(v["text"].as_str().unwrap_or(""));
                        // The last 64 KB, as much as the page shows.
                        if out.len() > 65_536 {
                            let mut cut = out.len() - 65_536;
                            while !out.is_char_boundary(cut) {
                                cut += 1;
                            }
                            out = out[cut..].to_string();
                        }
                        x["run"]["output"] = serde_json::json!(out);
                    }
                });
                redraw_if(&a, "studio");
            });
            let a = app.clone();
            app.listen_any("studio-finished", move |e| {
                let Ok(v) = serde_json::from_str::<serde_json::Value>(e.payload()) else { return };
                extra_put("studio", |x| {
                    if x["run"]["id"] == v["run"] {
                        x["run"]["done"] = serde_json::json!(true);
                        x["run"]["code"] = v["code"].clone();
                    }
                });
                redraw_if(&a, "studio");
            });
        });
    }

    /// The Studio page's buttons: a project, a folder, a file, Open folder…, git's views,
    /// the file's history, Restore and Delete, Stop, git's Stage all / Commit / Push.
    fn studio_press(app: &AppHandle, what: &str) {
        let x = extra_of("studio");
        let ws = x["ws"].as_i64();
        let open = x["file"]["path"].as_str().map(String::from);
        // Unsaved changes: asked first, as the web's confirmDiscard (another file, another project).
        let leaves = what.starts_with("ws:") || what.strip_prefix("file:").is_some_and(|p| Some(p) != open.as_deref());
        if leaves && x["file"]["dirty"] == true {
            let (a, what) = (app.clone(), what.to_string());
            tauri::async_runtime::spawn(async move {
                if crate::studio::confirm_on(&a, None, t("Coding Studio"), t("Discard the changes to this file?"), t("OK"), None).await == crate::studio::Answer::Once {
                    extra_put("studio", |v| v["file"]["dirty"] = serde_json::json!(false));
                    let b = a.clone();
                    let _ = a.run_on_main_thread(move || studio_press(&b, &what));
                }
            });
            return;
        }
        // The open file again, with unsaved changes: kept as it is (not read again over them).
        if x["file"]["dirty"] == true && what.strip_prefix("file:") == open.as_deref() {
            return;
        }
        if studio_editor_press(app, what, &x) {
            return;
        }
        if what == "stop" {
            if let Some(id) = x["run"]["id"].as_u64() {
                crate::studio::stop(id);
            }
            return;
        }
        if what == "history" {
            if let (Some(ws), Some(path)) = (ws, open.as_deref()) {
                let list = crate::db::conn().and_then(|c| crate::studio::history(&c, ws, path)).unwrap_or_default();
                extra_put("studio", |v| v["history"] = serde_json::to_value(list).unwrap_or_default());
            }
            redraw(app);
            return;
        }
        if let Some(id) = what.strip_prefix("restore:").and_then(|n| n.parse::<i64>().ok()) {
            if let Some(ws) = ws {
                let r = crate::db::conn().and_then(|c| crate::studio::root_of(&c, ws).and_then(|root| crate::studio::revert(&c, ws, &root, id)));
                let message = match r {
                    Ok(_) => t("Restored. The version it replaced is in the history too."),
                    Err(e) => e,
                };
                extra_put("studio", |v| {
                    v["message"] = serde_json::json!(message);
                    v["history"] = serde_json::Value::Null;
                    // The restored version replaces what the editor held.
                    v["file"]["dirty"] = serde_json::json!(false);
                });
                if let Some(p) = open {
                    return studio_press(app, &format!("file:{p}"));
                }
            }
            redraw(app);
            return;
        }
        if what == "delete" {
            let (Some(ws), Some(path)) = (ws, open) else { return };
            let a = app.clone();
            tauri::async_runtime::spawn(async move {
                let yes = crate::studio::confirm_on(&a, None, t("Delete"), t("Delete this file? A copy is kept in its history."), t("Delete"), None).await == crate::studio::Answer::Once;
                if yes {
                    let r = crate::db::conn().and_then(|c| crate::studio::root_of(&c, ws).and_then(|root| crate::studio::trash(&c, ws, &root, &path)));
                    let message = match r {
                        Ok(()) => t("Deleted. Restore it from the history if you need it back."),
                        Err(e) => e,
                    };
                    extra_put("studio", |v| {
                        v["message"] = serde_json::json!(message);
                        v["file"] = serde_json::Value::Null;
                        v["history"] = serde_json::Value::Null;
                    });
                }
                redraw_if(&a, "studio");
            });
            return;
        }
        if let Some(action) = what.strip_prefix("gitdo:") {
            let Some(ws) = ws else { return };
            let (action, message) = (action.to_string(), x["commitMsg"].as_str().map(String::from));
            let a = app.clone();
            tauri::async_runtime::spawn(async move {
                let text = crate::studio::git_action_asked(&a, None, ws, action.clone(), message).await.unwrap_or_else(|e| e);
                extra_put("studio", |v| v["git"] = serde_json::json!({ "what": action, "text": text }));
                redraw_if(&a, "studio");
            });
            return;
        }
        let root = move || crate::db::conn().and_then(|c| crate::studio::root_of(&c, ws.unwrap_or(-1)));
        if let Some(id) = what.strip_prefix("ws:").and_then(|n| n.parse::<i64>().ok()) {
            extra_put("studio", |v| *v = serde_json::json!({ "ws": id, "dir": "" }));
        } else if let Some(dir) = what.strip_prefix("dir:") {
            extra_put("studio", |v| v["dir"] = serde_json::json!(dir));
        } else if let Some(path) = what.strip_prefix("file:") {
            extra_put("studio", |v| v["history"] = serde_json::Value::Null);
            let file = root().map(|r| studio_file(&r, path)).unwrap_or_else(|e| serde_json::json!({ "path": path, "error": e }));
            extra_put("studio", |v| v["file"] = file);
        } else if what == "add" {
            let a = app.clone();
            tauri::async_runtime::spawn(async move {
                match crate::studio::studio_add_workspace(a.clone()).await {
                    Ok(Some(w)) => extra_put("studio", |v| *v = serde_json::json!({ "ws": w.id, "dir": "" })),
                    Ok(None) => {}
                    Err(e) => extra_put("studio", |v| v["message"] = serde_json::json!(e)),
                }
                redraw_if(&a, "studio");
            });
            return;
        } else if let Some(view) = what.strip_prefix("git:") {
            let view = view.to_string();
            let a = app.clone();
            let _ = std::thread::Builder::new().name("groovy-studio-git".into()).spawn(move || {
                let args: &[&str] = match view.as_str() {
                    "diff" => &["diff", "--no-color"],
                    "log" => &["log", "--oneline", "--decorate", "-n", "30", "--no-color"],
                    _ => &["status", "--short", "--branch"],
                };
                let text = root().and_then(|r| crate::studio::git(&r, args)).unwrap_or_else(|e| e);
                extra_put("studio", |v| v["git"] = serde_json::json!({ "what": view, "text": text }));
                redraw_if(&a, "studio");
            });
            return;
        }
        redraw(app);
    }

    /// Each file opened (or reloaded) in the editor gets a new token: only then is its text put in.
    static STUDIO_TOKEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

    /// The file's modification stamp as the page keeps it.
    fn studio_stamp(root: &std::path::Path, path: &str) -> serde_json::Value {
        crate::studio::stamp(root, path).map_or(serde_json::Value::Null, |(t, n)| serde_json::json!(format!("{t}:{n}")))
    }

    /// A file read for the editor: its text, a new token, its line ending, its stamp, read-only past
    /// studio_ai's limits; an error or "not a text file" otherwise.
    fn studio_file(root: &std::path::Path, path: &str) -> serde_json::Value {
        match crate::studio::read_text(root, path) {
            Ok(f) if f.binary => serde_json::json!({ "path": path, "error": t("not a text file, or too large to edit here") }),
            Ok(f) => serde_json::json!({
                "path": path,
                "readOnly": !crate::studio_ai::editable(f.size, &f.text),
                "crlf": crate::studio_ai::crlf(&f.text),
                "text": f.text,
                "token": STUDIO_TOKEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                "stamp": studio_stamp(root, path),
            }),
            Err(e) => serde_json::json!({ "path": path, "error": e }),
        }
    }

    fn studio_root(ws: Option<i64>) -> Result<std::path::PathBuf, String> {
        crate::db::conn().and_then(|c| crate::studio::root_of(&c, ws.unwrap_or(-1)))
    }

    /// The editor's and the AI's fields: the unsaved mark, Find, New project…, the question, the output's tick.
    fn studio_set(app: &AppHandle, key: &str, value: serde_json::Value) {
        match key {
            "studio:dirty" => {
                let was = extra_of("studio")["file"]["dirty"] == true;
                let now = value == true;
                if was != now {
                    extra_put("studio", |v| v["file"]["dirty"] = serde_json::json!(now));
                    redraw(app);
                }
            }
            "studio:find" => {
                let q = value.as_str().unwrap_or("").to_string();
                extra_put("studio", |v| {
                    v["find"] = serde_json::json!(q);
                    v["findMsg"] = serde_json::Value::Null;
                });
                redraw(app);
                if !q.is_empty() && !win::editor_find(&q, true) {
                    extra_put("studio", |v| v["findMsg"] = serde_json::json!(t("Not found in the file.")));
                    redraw(app);
                }
            }
            "studio:incl" => {
                extra_put("studio", |v| v["inclOut"] = serde_json::json!(value == true));
                redraw(app);
            }
            "studio:ask" => {
                extra_put("studio", |v| {
                    v["ai"]["question"] = value.clone();
                    v["ai"]["consent"] = serde_json::Value::Null;
                });
                studio_ask(app, false);
            }
            "studio:newproj" => {
                let name = value.as_str().unwrap_or("").to_string();
                extra_put("studio", |v| v["newName"] = serde_json::json!(name));
                if let Err(e) = crate::studio::project_name(&name) {
                    extra_put("studio", |v| v["message"] = serde_json::json!(e));
                    return redraw(app);
                }
                let a = app.clone();
                tauri::async_runtime::spawn(async move {
                    match crate::studio::studio_new_project(a.clone(), name).await {
                        Ok(Some(w)) => extra_put("studio", |v| *v = serde_json::json!({ "ws": w.id, "dir": "" })),
                        Ok(None) => {}
                        Err(e) => extra_put("studio", |v| v["message"] = serde_json::json!(e)),
                    }
                    redraw_if(&a, "studio");
                });
            }
            _ => {}
        }
    }

    /// The editor's and the AI's buttons (Save, the file changed elsewhere, Send, Apply, Reject,
    /// Run); false: not one of them.
    fn studio_editor_press(app: &AppHandle, what: &str, x: &serde_json::Value) -> bool {
        let ws = x["ws"].as_i64();
        let file = &x["file"];
        let path = file["path"].as_str().unwrap_or("").to_string();
        match what {
            "save" => {
                let Some(text) = win::editor_text(file["crlf"] == true) else { return true };
                let Ok(root) = studio_root(ws) else { return true };
                if studio_stamp(&root, &path) != file["stamp"] {
                    // Changed on disk since it was opened: asked before it is saved over.
                    let a = app.clone();
                    tauri::async_runtime::spawn(async move {
                        if crate::studio::confirm_on(&a, None, t("Save"), t("This file changed on disk since you opened it. Save over it?"), t("Save anyway"), None).await == crate::studio::Answer::Once {
                            let b = a.clone();
                            let _ = a.run_on_main_thread(move || studio_save(&b, ws, &path, text));
                        }
                    });
                } else {
                    studio_save(app, ws, &path, text);
                }
            }
            "check" => {
                let Ok(root) = studio_root(ws) else { return true };
                if path.is_empty() || file["text"].is_null() || studio_stamp(&root, &path) == file["stamp"] {
                    return true;
                }
                if file["dirty"] == true {
                    extra_put("studio", |v| v["file"]["conflict"] = serde_json::json!(true));
                } else {
                    let f = studio_file(&root, &path);
                    extra_put("studio", |v| {
                        v["file"] = f;
                        v["message"] = serde_json::json!(tf("{0} changed on disk and was reloaded.", &[("0", &path)]));
                    });
                }
                redraw(app);
            }
            "reload" => {
                if let Ok(root) = studio_root(ws) {
                    let f = studio_file(&root, &path);
                    extra_put("studio", |v| v["file"] = f);
                }
                redraw(app);
            }
            "keep" => {
                if let Ok(root) = studio_root(ws) {
                    let st = studio_stamp(&root, &path);
                    extra_put("studio", |v| {
                        v["file"]["stamp"] = st;
                        v["file"]["conflict"] = serde_json::json!(false);
                    });
                }
                redraw(app);
            }
            "ask-send" => studio_ask(app, true),
            "ask-cancel" => {
                extra_put("studio", |v| v["ai"]["consent"] = serde_json::Value::Null);
                redraw(app);
            }
            _ => {
                if let Some(i) = what.strip_prefix("apply:").and_then(|n| n.parse::<usize>().ok()) {
                    studio_apply(app, i, false);
                } else if let Some(i) = what.strip_prefix("reject:").and_then(|n| n.parse::<usize>().ok()) {
                    extra_put("studio", |v| v["ai"]["proposals"]["files"][i]["state"] = serde_json::json!("rejected"));
                    redraw(app);
                } else if let Some(i) = what.strip_prefix("runcmd:").and_then(|n| n.parse::<usize>().ok()) {
                    let c = x["ai"]["proposals"]["commands"][i].clone();
                    if c.is_string() {
                        on_act(app, Act::Set("studio:cmd".into(), c));
                    }
                } else {
                    return false;
                }
            }
        }
        true
    }

    /// Saves the editor's text through studio.rs's save (its size limit, the file's history, the audit).
    fn studio_save(app: &AppHandle, ws: Option<i64>, path: &str, text: String) {
        let Some(ws) = ws else { return };
        match crate::studio::save_checked(ws, path, &text, "edited in the Studio") {
            Ok(()) => {
                let st = studio_root(Some(ws)).map(|r| studio_stamp(&r, path)).unwrap_or_default();
                extra_put("studio", |v| {
                    v["file"]["text"] = serde_json::json!(text);
                    v["file"]["dirty"] = serde_json::json!(false);
                    v["file"]["conflict"] = serde_json::json!(false);
                    v["file"]["stamp"] = st;
                    v["message"] = serde_json::json!(t("Saved. The previous version is in the file's history."));
                });
                win::editor_saved();
                crate::log::line(format!("native settings: the Studio saved a file ({} bytes)", text.len()));
            }
            Err(e) => extra_put("studio", |v| v["message"] = serde_json::json!(e)),
        }
        redraw(app);
    }

    /// The question asked (main.ts's ask): online only after the page's own question, the open
    /// file with it, the terminal's output if ticked; the answer streamed in, then its proposals.
    fn studio_ask(app: &AppHandle, consented: bool) {
        let x = extra_of("studio");
        let Some(ws) = x["ws"].as_i64() else { return };
        let q = x["ai"]["question"].as_str().unwrap_or("").trim().to_string();
        if q.is_empty() || x["ai"]["busy"] == true {
            return;
        }
        let files: Vec<String> = x["file"]["path"].as_str().map(|p| vec![p.to_string()]).unwrap_or_default();
        let settings = app.state::<crate::Shared>().settings.lock().unwrap().clone();
        let (provider, local) = crate::chat::target(&settings);
        if !local && !consented {
            let line = if files.is_empty() { tf("This sends your question to {0}, online.", &[("0", &provider)]) } else { tf("This sends your question and {0} to {1}, online.", &[("0", &files.join(", ")), ("1", &provider)]) };
            extra_put("studio", |v| v["ai"]["consent"] = serde_json::json!(line));
            return redraw(app);
        }
        let output = if x["inclOut"] == true {
            let o = x["run"]["output"].as_str().unwrap_or("");
            o.chars().rev().take(8000).collect::<String>().chars().rev().collect()
        } else {
            String::new()
        };
        extra_put("studio", |v| v["ai"] = serde_json::json!({ "question": q, "busy": true, "answer": "" }));
        redraw(app);
        let a = app.clone();
        tauri::async_runtime::spawn(async move {
            // The answer redrawn as it grows, at most every 150 ms (no frames between).
            let last = std::sync::Mutex::new(std::time::Instant::now());
            let b = a.clone();
            let r = crate::studio::ask(&a, &settings, ws, &q, &files, &output, true, move |so_far| {
                extra_put("studio", |v| v["ai"]["answer"] = serde_json::json!(so_far));
                let mut l = last.lock().unwrap();
                if l.elapsed() >= std::time::Duration::from_millis(150) {
                    *l = std::time::Instant::now();
                    redraw_if(&b, "studio");
                }
            })
            .await;
            match r {
                Ok(full) => {
                    let proposals = studio_proposals(ws, &full);
                    extra_put("studio", |v| {
                        v["ai"]["answer"] = serde_json::json!(full);
                        v["ai"]["busy"] = serde_json::json!(false);
                        v["ai"]["proposals"] = proposals;
                    });
                }
                Err(e) => extra_put("studio", |v| {
                    v["ai"]["busy"] = serde_json::json!(false);
                    v["message"] = serde_json::json!(e);
                }),
            }
            redraw_if(&a, "studio");
        });
    }

    /// What the file holds now, as a fingerprint (an Apply checks the diff shown is still true).
    fn studio_print(root: &std::path::Path, path: &str) -> (String, Option<String>) {
        use std::hash::{Hash, Hasher};
        let before = crate::studio::read_text(root, path).ok().filter(|f| !f.binary).map(|f| f.text);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        before.hash(&mut h);
        (format!("{:x}", h.finish()), before)
    }

    /// One proposed file as the page keeps it: its diff against the file now, its fingerprint.
    fn studio_proposal(root: &std::path::Path, path: &str, content: &str) -> serde_json::Value {
        let (print, before) = studio_print(root, path);
        let d = match &before {
            Some(b) => crate::studio_ai::from_edit(b, content),
            None => crate::studio_ai::from_new(content),
        };
        serde_json::json!({
            "path": path,
            "content": content,
            "newFile": before.is_none(),
            "added": d.added,
            "removed": d.removed,
            "tooLarge": d.too_large,
            "diff": crate::studio_ai::shown(&d, 400).into_iter().map(|(k, s)| serde_json::json!([k, s])).collect::<Vec<_>>(),
            "print": print,
        })
    }

    /// The answer's files (each with its diff) and commands (studio_ai's parse_proposals).
    fn studio_proposals(ws: i64, answer: &str) -> serde_json::Value {
        let p = crate::studio_ai::parse_proposals(answer);
        let Ok(root) = studio_root(Some(ws)) else { return serde_json::Value::Null };
        serde_json::json!({
            "files": p.files.iter().map(|f| studio_proposal(&root, &f.path, &f.content)).collect::<Vec<_>>(),
            "commands": p.commands,
        })
    }

    /// Apply: written through studio.rs's save ("AI proposal", in the file's history), only if the
    /// file is still what the diff was made against; unsaved changes to it are asked about first.
    fn studio_apply(app: &AppHandle, i: usize, discard_ok: bool) {
        let x = extra_of("studio");
        let f = &x["ai"]["proposals"]["files"][i];
        let (Some(ws), Some(path), Some(content)) = (x["ws"].as_i64(), f["path"].as_str(), f["content"].as_str()) else { return };
        let (path, content) = (path.to_string(), content.to_string());
        if !discard_ok && x["file"]["path"] == path && x["file"]["dirty"] == true {
            let a = app.clone();
            tauri::async_runtime::spawn(async move {
                if crate::studio::confirm_on(&a, None, t("Apply"), t("Discard the changes to this file?"), t("Apply"), None).await == crate::studio::Answer::Once {
                    let b = a.clone();
                    let _ = a.run_on_main_thread(move || studio_apply(&b, i, true));
                }
            });
            return;
        }
        let Ok(root) = studio_root(Some(ws)) else { return };
        if studio_print(&root, &path).0 != f["print"].as_str().unwrap_or("") {
            let fresh = studio_proposal(&root, &path, &content);
            extra_put("studio", |v| {
                v["ai"]["proposals"]["files"][i] = fresh;
                v["message"] = serde_json::json!(tf("{path} changed since the preview. Nothing was written — review the new diff.", &[("path", &path)]));
            });
            return redraw(app);
        }
        match crate::studio::save_checked(ws, &path, &content, "AI proposal") {
            Ok(()) => {
                let reopen = x["file"]["path"] == path;
                let f = reopen.then(|| studio_file(&root, &path));
                extra_put("studio", |v| {
                    v["ai"]["proposals"]["files"][i]["state"] = serde_json::json!("applied");
                    if let Some(f) = f {
                        v["file"] = f;
                    }
                });
                crate::log::line(format!("native settings: the Studio applied a proposal ({} bytes)", content.len()));
            }
            Err(e) => extra_put("studio", |v| v["message"] = serde_json::json!(e)),
        }
        redraw(app);
    }

    /// A wardrobe edit (model::wardrobe_edit) saved as the web's commit() saves it.
    fn wardrobe_save(app: &AppHandle, what: &str, arg: &str, message: Option<String>) {
        let mut json = settings_json(app);
        if model::wardrobe_edit(&mut json, what, arg) {
            if let Ok(next) = serde_json::from_value::<crate::settings::Settings>(json) {
                crate::log::line(format!("native settings: wardrobe {what}"));
                crate::save_settings(app.clone(), app.state::<crate::Shared>(), next);
                extra_put("wardrobe", |v| v["message"] = serde_json::json!(message.unwrap_or_default()));
            }
        }
        redraw(app);
    }

    /// Connects a mail account off the main thread (mail.ts's done()).
    fn mail_connect(app: &AppHandle, kind: &str, email: String, host: String, port: u16, user: String, pass: String) {
        let (a, kind) = (app.clone(), kind.to_string());
        let _ = std::thread::Builder::new().name("groovy-settings-mail".into()).spawn(move || {
            let r = tauri::async_runtime::block_on(crate::mail::mail_connect_imap(a.clone(), kind, email, host, port, user, pass));
            mail_done(&a, r);
        });
    }

    fn mail_done(app: &AppHandle, r: Result<crate::mail::Account, String>) {
        let m = match r {
            Ok(acc) => tf("{email} is connected. The island checks it every 3 minutes.", &[("email", &acc.email)]),
            Err(e) => e,
        };
        extra_put("accounts", |v| {
            v["message"] = serde_json::json!(m);
            v["fresh"] = serde_json::Value::Null;
        });
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            if win::page_id() == Some("accounts") {
                redraw(&a);
            }
        });
    }

    fn install_put(id: &str, f: impl FnOnce(&mut serde_json::Value)) {
        let mut g = INSTALL.lock().unwrap();
        let v = g.get_or_insert_with(|| serde_json::json!({}));
        f(&mut v[id]);
    }

    /// The install's steps, asked once for each tool not on this PC (signin.ts's askToInstall).
    fn install_plans(list: &serde_json::Value) {
        for a in list.as_array().into_iter().flatten() {
            let Some(id) = a["id"].as_str() else { continue };
            let known = INSTALL.lock().unwrap().as_ref().is_some_and(|v| !v[id].is_null());
            if a["installed"] == true || known {
                continue;
            }
            match tauri::async_runtime::block_on(crate::brains::signin::brain_install_plan(id.to_string())) {
                Ok(steps) => install_put(id, |v| v["steps"] = serde_json::json!(steps)),
                Err(e) if e.contains("node") => install_put(id, |v| v["node"] = serde_json::json!(true)),
                Err(e) => install_put(id, |v| v["error"] = serde_json::json!(e)),
            }
        }
    }

    /// Installs the tool (with the user's yes, just given), following each step every second,
    /// then starts its sign-in (signin.ts's followInstall).
    fn install(app: &AppHandle, id: String) {
        install_put(&id, |v| {
            v["error"] = serde_json::Value::Null;
            v["state"] = serde_json::json!({"running": true, "step": 1, "steps": v["steps"].as_array().map(|l| l.len()).unwrap_or(1), "kind": "", "line": ""});
        });
        redraw(app);
        let app = app.clone();
        let _ = std::thread::Builder::new().name("groovy-settings-install".into()).spawn(move || {
            if let Err(e) = tauri::async_runtime::block_on(crate::brains::signin::brain_install(id.clone())) {
                install_put(&id, |v| {
                    v["state"] = serde_json::Value::Null;
                    v["error"] = serde_json::json!(e);
                });
            } else {
                for _ in 0..1800 {
                    let st = crate::brains::signin::brain_install_state(id.clone()).ok().and_then(|s| serde_json::to_value(s).ok()).unwrap_or_default();
                    let running = st["running"] == true;
                    let done = st["done"] == true;
                    let error = st["error"].clone();
                    install_put(&id, |v| v["state"] = if running { st } else { serde_json::Value::Null });
                    if !running {
                        if done {
                            crate::log::line(format!("native settings: {id} installed; its sign-in starts"));
                            install_put(&id, |v| *v = serde_json::Value::Null);
                            if tauri::async_runtime::block_on(crate::brains::signin::brain_sign_in(id.clone())).is_ok() {
                                read_accounts(&app, Some(id.clone()));
                            }
                        } else {
                            install_put(&id, |v| v["error"] = if error.is_null() { serde_json::json!("?") } else { error });
                        }
                        break;
                    }
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        if win::page_id() == Some("brains") {
                            redraw(&a);
                        }
                    });
                    std::thread::sleep(std::time::Duration::from_secs(1));
                }
            }
            read_accounts(&app, None);
        });
    }
    const KEY_IDS: [(&str, &str); 4] = [("anthropic", "anthropic-api-key"), ("google", "google-api-key"), ("openai", "openai-api-key"), ("openrouter", "openrouter-api-key")];

    /// Reads the accounts again in the background; the page is drawn again when they come.
    /// `follow`: a sign-in is under way, read every second until it ends (at most 3 minutes).
    fn read_accounts(app: &AppHandle, follow: Option<String>) {
        let app = app.clone();
        let _ = std::thread::Builder::new().name("groovy-settings-accounts".into()).spawn(move || {
            let mut rounds = if follow.is_some() { 180 } else { 1 };
            while rounds > 0 {
                rounds -= 1;
                let list = tauri::async_runtime::block_on(crate::brains::signin::brain_accounts());
                let json = serde_json::to_value(list).unwrap_or_default();
                let busy = follow.as_ref().is_some_and(|id| json.as_array().into_iter().flatten().any(|a| a["id"] == id.as_str() && a["signingIn"] == true));
                install_plans(&json);
                *ACCOUNTS.lock().unwrap() = Some(json);
                let a = app.clone();
                let _ = app.run_on_main_thread(move || {
                    if win::page_id() == Some("brains") {
                        redraw(&a);
                    }
                });
                if !busy || win::page_id_any().as_deref() != Some("brains") {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        });
    }

    /// The settings' JSON, Flow's prefs beside them as "_flow" (the voice pages edit both).
    fn settings_json(app: &AppHandle) -> serde_json::Value {
        let s = app.state::<crate::Shared>().settings.lock().unwrap().clone();
        let mut v = serde_json::to_value(s).unwrap_or_default();
        if let Some(flow) = app.try_state::<Arc<crate::flow::Flow>>() {
            v["_flow"] = serde_json::to_value(flow.store.lock().unwrap().prefs.clone()).unwrap_or_default();
        }
        // The tools' permissions, as "_perms" (Settings → Permissions).
        if let Ok(tools) = crate::tools::tools_list() {
            v["_perms"] = serde_json::Value::Object(tools.iter().map(|x| (x.id.to_string(), serde_json::to_value(&x.permission).unwrap_or_default())).collect());
        }
        v
    }

    static CLEAR_LOG: std::sync::Mutex<bool> = std::sync::Mutex::new(false);
    /// The Memory page: which Clear is pressed once ("memory" / "history") and the last message.
    static MEMORY: std::sync::Mutex<Option<serde_json::Value>> = std::sync::Mutex::new(None);
    /// The Skills page: its projects, the one shown, its list (None while read), the last message, a Remove pressed once.
    static SKILLS: std::sync::Mutex<Option<serde_json::Value>> = std::sync::Mutex::new(None);

    fn skills_state() -> serde_json::Value {
        SKILLS.lock().unwrap().clone().unwrap_or_else(|| serde_json::json!({}))
    }

    fn skills_put(f: impl FnOnce(&mut serde_json::Value)) {
        let mut g = SKILLS.lock().unwrap();
        let v = g.get_or_insert_with(|| serde_json::json!({}));
        f(v);
    }

    /// Reads the projects and the shown project's skills off the main thread (skills_list reads
    /// the folders), then draws the page again; `job` runs first (an update, a removal, undo).
    fn skills_load(app: &AppHandle, job: Option<Box<dyn FnOnce(&AppHandle, &str) -> Option<String> + Send>>) {
        let app = app.clone();
        let _ = std::thread::Builder::new().name("groovy-settings-skills".into()).spawn(move || {
            let projects = crate::skills::manage::skills_projects();
            let mut project = skills_state()["project"].as_str().map(str::to_string).filter(|p| projects.contains(p));
            if project.is_none() {
                project = projects.first().cloned();
            }
            if let (Some(job), Some(p)) = (job, project.as_ref()) {
                let message = job(&app, p);
                skills_put(|v| v["message"] = serde_json::json!(message.unwrap_or_default()));
            }
            let list = project.as_ref().and_then(|p| tauri::async_runtime::block_on(crate::skills::manage::skills_list(p.clone(), None)).ok());
            skills_put(|v| {
                v["reading"] = serde_json::Value::Null;
                v["projects"] = serde_json::json!(projects);
                v["project"] = serde_json::json!(project);
                v["list"] = serde_json::to_value(&list).unwrap_or_default();
                if list.is_none() {
                    v["list"] = serde_json::json!([]);
                }
            });
            let a = app.clone();
            let _ = app.run_on_main_thread(move || {
                if matches!(win::page_id(), Some("skills" | "permissions")) {
                    redraw(&a);
                }
            });
        });
    }

    fn look(app: &AppHandle) -> (Look, String) {
        let s = app.state::<crate::Shared>().settings.lock().unwrap().clone();
        (Look { blur: false, backdrop: Backdrop::parse(&s.island_backdrop), accent: accent(&s.groovy_look), palette: crate::native_island::draw::palette(&s.groovy_look) }, s.island_style)
    }

    /// Quick settings' words: views.ts's AI line and voice line, from quick_status.
    fn facts(app: &AppHandle, quick: bool, voice: bool, brains: bool, perms: bool, id_skills: bool, id_memory: bool) -> Facts {
        let mut f = Facts { version: env!("CARGO_PKG_VERSION").to_string(), ..Default::default() };
        if voice {
            // What the voice pages show (hub/pages/voice.ts's ctx.refresh, ttsStatus, okStatus).
            if let Some(flow) = app.try_state::<Arc<crate::flow::Flow>>() {
                f.flow = serde_json::to_value(crate::flow::flow_status(flow)).unwrap_or_default();
            }
            f.tts = serde_json::to_value(crate::speech::tts::tts_status(app.clone())).unwrap_or_default();
            f.ok = serde_json::to_value(crate::okgroovy::okgroovy_status(app.clone())).unwrap_or_default();
            return f;
        }
        if id_memory {
            f.memory = MEMORY.lock().unwrap().clone().unwrap_or_else(|| serde_json::json!({}));
            if let Ok(l) = crate::memory::memory_list(None) {
                f.memory["memories"] = serde_json::to_value(l).unwrap_or_default();
            }
            if let Ok(l) = crate::memory::history_list() {
                f.memory["conversations"] = serde_json::to_value(l).unwrap_or_default();
            }
            if let Ok(d) = crate::memory::memory_dir() {
                f.memory["dir"] = serde_json::json!(d);
            }
            return f;
        }
        if id_skills {
            f.skills = skills_state();
            return f;
        }
        if perms {
            f.tools = crate::tools::tools_list().ok().and_then(|l| serde_json::to_value(l).ok()).unwrap_or_default();
            f.log = crate::tools::tools_log().ok().and_then(|l| serde_json::to_value(l).ok()).unwrap_or_default();
            f.clear_log = *CLEAR_LOG.lock().unwrap();
            // What the project's skills let coding agents do (Skills' list, read off the main thread).
            f.skills = skills_state();
            if f.skills["list"].is_null() && f.skills["reading"] != true {
                skills_put(|v| v["reading"] = serde_json::json!(true));
                skills_load(app, None);
            }
            return f;
        }
        if brains {
            f.keys = serde_json::Value::Object(KEY_IDS.iter().map(|(id, key)| (id.to_string(), serde_json::json!(crate::secrets::present(key)))).collect());
            f.accounts = ACCOUNTS.lock().unwrap().clone().unwrap_or(serde_json::Value::Null);
            f.sign_out = SIGN_OUT.lock().unwrap().clone();
            f.install = INSTALL.lock().unwrap().clone().unwrap_or_default();
            return f;
        }
        if !quick {
            return f;
        }
        let status = crate::quick_status_now(app.clone());
        let ai = status["ai"].as_array().cloned().unwrap_or_default();
        let ready = ai.iter().any(|a| a["state"] == "ready");
        let mut parts = Vec::new();
        if !ready {
            parts.push(t("No AI yet"));
        }
        for a in &ai {
            let name = a["name"].as_str().unwrap_or("");
            parts.push(match a["state"].as_str() {
                Some("ready") => tf("{name} ✓ connected", &[("name", name)]),
                Some("no key") => tf("{name}: no key", &[("name", name)]),
                Some("on") => tf("{name}: on", &[("name", name)]),
                _ => tf("{name}: off", &[("name", name)]),
            });
        }
        f.ai_line = parts.join(" · ");
        f.voice_line = match status["voice"].as_str() {
            Some("fish") => t("Groovy speaks with Fish Audio."),
            Some("kokoro") => t("Groovy speaks with Kokoro, offline."),
            _ => t("Groovy speaks with Windows' own voice."),
        };
        f.wake_on = status["ok"]["on"].as_bool().unwrap_or(false);
        f
    }

    fn build(app: &AppHandle, id: &str) -> model::Page {
        let mut f = facts(app, id == "quick", matches!(id, "speaking" | "listening" | "dictation" | "styles" | "speechsetup"), id == "brains", id == "permissions", id == "skills", id == "memory");
        f.extra = page_extra(app, id);
        model::page(id, &settings_json(app), &f).unwrap_or_else(|| model::web_page(id))
    }

    fn config(app: &AppHandle, scale: f32) -> Config {
        let (look, style) = look(app);
        let handle = app.clone();
        Config { scale, rtl: crate::i18n::current() == "ar", look, style, on_act: Rc::new(move |a| on_act(&handle, a)) }
    }

    /// Opens the Settings window on `page` (the web hub's page ids), centred on
    /// the pill's display. Main thread. False: no window (the caller opens the web one).
    pub fn open(app: &AppHandle, page: Option<&str>) -> bool {
        // A tab drawn as a card of its page here (nav.ts's TABS / ALIASES).
        let page = page.map(|p| match p {
            "flowsettings" | "dictionary" | "settings" => "dictation",
            // nav.ts's ALIASES (the ids of before round 3D) and the hub's own Home.
            "assistant" | "chat" | "models" => "brains",
            "pills" | "home" => "island",
            "voice" | "calls" => "listening",
            "breaks" => "reminders",
            "agents" | "phone" => "browser",
            "mail" => "accounts",
            other => other,
        });
        // Pages the native Settings doesn't know (the hub's Home, old links) stay web.
        let id = match page {
            None => "island",
            Some(p) if p != "quick" && model::page_def(p).is_some() => p,
            Some(_) => return false,
        };
        let Some((_, area, scale)) = crate::island::native_spot(app) else { return false };
        let scale = scale as f32;
        listen_once(app);
        if id == "brains" {
            read_accounts(app, None);
        }
        if id == "skills" {
            skills_load(app, None);
        }
        let p = build(app, id);
        let (w, h) = ((view::W * scale) as f64, (view::H * scale) as f64);
        let pos = ((area.0 + (area.2 - w) / 2.0).round() as i32, (area.1 + (area.3 - h) / 2.0).max(area.1).round() as i32);
        let ok = win::open(config(app, scale), Mode::Full, p, model::sidebar_of(id), pos);
        if ok {
            crate::log::line(format!("native settings: opened on {id}{}", if model::is_native(id) { "" } else { " (web page: its button opens it there)" }));
        }
        ok
    }

    /// The island's quick settings with their top left at `pos` (physical px). Main thread.
    pub fn quick(app: &AppHandle, pos: (i32, i32), scale: f32) -> bool {
        let ok = win::open(config(app, scale), Mode::Quick, build(app, "quick"), "", pos);
        if ok {
            crate::log::line("native settings: quick settings opened");
        }
        ok
    }

    fn redraw(app: &AppHandle) {
        if let Some(id) = win::page_id() {
            let nav = if win::open_mode() == Some(Mode::Full) { model::sidebar_of(id) } else { "" };
            win::show(build(app, id), nav);
        }
    }

    /// A tile edited (model::tile_edit), saved as the web's tilesCard saves it; its menu closes
    /// unless it was a move or a resize (the web keeps the tile focused for the arrows).
    fn tile_edit(app: &AppHandle, op: &str, tile: &str, arg: &str) {
        let mut json = settings_json(app);
        if model::tile_edit(&mut json, op, tile, arg) {
            if let Ok(next) = serde_json::from_value::<crate::settings::Settings>(json) {
                crate::log::line(format!("native settings: tile {tile} {op}"));
                crate::save_settings(app.clone(), app.state::<crate::Shared>(), next);
            }
        }
        if !matches!(op, "up" | "size") {
            *model::TILE_MENU.lock().unwrap() = None;
        }
        redraw(app);
    }

    /// The web Settings on `page`, the native window closed (one panel window at a time).
    fn web(app: &AppHandle, page: &str) {
        win::close();
        crate::show_hub_web(app, Some(page));
    }

    pub(super) fn on_act(app: &AppHandle, act: Act) {
        // What a control did may change what the page reads (a mail account gone, a hook written).
        if let (Act::Set(..) | Act::Press(..), Some(page)) = (&act, win::page_id()) {
            stale(page);
        }
        if matches!(&act, Act::Close | Act::Go(_)) || matches!(&act, Act::Press(p) if p.starts_with("page:") || p.starts_with("web:")) {
            leave(app, win::page_id());
        }
        #[cfg(feature = "studio")]
        if crate::creator::ui::act(app, &act) {
            return;
        }
        if super::cards_os::act(app, &act) || extra_act(app, &act) || hop_act(app, &act) {
            return;
        }
        match act {
            Act::Close => {
                let frames = win::frames();
                win::close();
                crate::log::line(format!("native settings: closed ({frames} frames drawn while open)"));
            }
            Act::Go(id) => {
                stale(id);
                // The pairing code lets a phone in: shown only until the page is left (phone.ts).
                extra_put("browser", |v| {
                    if v.is_object() {
                        v["pairing"] = serde_json::Value::Null;
                    }
                });
                if id == "brains" {
                    *SIGN_OUT.lock().unwrap() = None;
                    read_accounts(app, None);
                }
                if id == "skills" {
                    skills_put(|v| {
                        v["list"] = serde_json::Value::Null;
                        v["remove"] = serde_json::Value::Null;
                    });
                    skills_load(app, None);
                }
                win::show(build(app, id), model::sidebar_of(id));
            }
            Act::Set(key, value) if key == "skills:project" => {
                skills_put(|v| {
                    v["project"] = value;
                    v["list"] = serde_json::Value::Null;
                    v["message"] = serde_json::json!("");
                });
                redraw(app);
                skills_load(app, None);
            }
            Act::Set(key, value) if key.starts_with("tile:rename:") => {
                tile_edit(app, "rename", key.trim_start_matches("tile:rename:"), value.as_str().unwrap_or(""));
            }
            Act::Press(id) if id.starts_with("tile:") => {
                // A single tile (tilesgrid.ts): its "…" opens its menu; the rest edit it.
                let mut parts = id.splitn(3, ':').skip(1);
                let (Some(op), Some(tile)) = (parts.next(), parts.next()) else { return };
                if op == "more" {
                    let mut g = model::TILE_MENU.lock().unwrap();
                    *g = if g.as_deref() == Some(tile) { None } else { Some(tile.to_string()) };
                    drop(g);
                    redraw(app);
                    return;
                }
                tile_edit(app, op, tile, "");
            }
            Act::Set(key, value) if key == "skills:repo" => {
                // Look for skills (skills.ts's drawAdd): the scan off the main thread, its skills drawn after.
                let input = value.as_str().unwrap_or("").trim().to_string();
                if input.is_empty() {
                    return;
                }
                skills_put(|v| {
                    v["repo"] = serde_json::json!(input.clone());
                    v["scan"] = serde_json::Value::Null;
                    v["message"] = serde_json::json!(tf("Looking in {0}…", &[("0", &input)]));
                });
                redraw(app);
                skills_load(
                    app,
                    Some(Box::new(move |_, _| match tauri::async_runtime::block_on(crate::skills::manage::skills_scan_repo(input)) {
                        Ok(scan) => {
                            skills_put(|v| v["scan"] = serde_json::to_value(&scan).unwrap_or_default());
                            Some(String::new())
                        }
                        Err(e) => Some(e),
                    })),
                );
            }
            Act::Set(key, _) if key == "wake" => {
                // « Hey Groovy »: Flow's own prefs, as the web quick settings' switch.
                let flow = app.state::<Arc<crate::flow::Flow>>();
                let mut prefs = flow.store.lock().unwrap().prefs.clone();
                prefs.voice = !prefs.voice;
                crate::flow::flow_set_prefs(app.clone(), flow, prefs);
                redraw(app);
            }
            Act::Set(key, value) if key.starts_with("secret:") => {
                // A key typed in: stored as the web's secretField stores it (secret_set: the
                // system's credential store), never logged, never kept here.
                let id = key.trim_start_matches("secret:").to_string();
                let text = value.as_str().unwrap_or("").to_string();
                drop(value);
                match crate::secret_set(app.clone(), id.clone(), text) {
                    // Read back from the store: whether it is kept, never what it is.
                    Ok(()) => crate::log::line(format!("native settings: {id} stored (read back: {})", crate::secrets::present(&id))),
                    Err(e) => crate::log::line(format!("native settings: {id} not stored: {e}")),
                }
                redraw(app);
            }
            Act::Set(key, value) => {
                let key = key.as_str();
                let mut json = settings_json(app);
                if !model::set(&mut json, key, value.clone()) {
                    return;
                }
                crate::log::line(format!("native settings: {key} = {value}"));
                if let Some(tool) = key.strip_prefix("/_perms/") {
                    // The same write as the web's tools_set_permission (logged as a change there).
                    let perm = value.as_str().and_then(crate::tools::Perm::parse);
                    if let (Some(perm), Ok(conn)) = (perm, crate::db::conn()) {
                        if let Err(e) = crate::tools::set_permission(&conn, tool, perm) {
                            crate::log::line(format!("native settings: permission of {tool}: {e}"));
                        }
                    }
                    redraw(app);
                    return;
                }
                if key.starts_with("/_flow/") || matches!(key, "voice" | "speed") {
                    // Flow's prefs, saved as the web's ctx.setPrefs saves them.
                    let Ok(prefs) = serde_json::from_value::<crate::flow::store::Prefs>(json["_flow"].clone()) else { return };
                    crate::flow::flow_set_prefs(app.clone(), app.state::<Arc<crate::flow::Flow>>(), prefs);
                    redraw(app);
                    return;
                }
                let Ok(next) = serde_json::from_value::<crate::settings::Settings>(json) else { return };
                crate::save_settings(app.clone(), app.state::<crate::Shared>(), next);
                if key == "/language" || key == "glass" || key == "/islandBackdrop" {
                    // The words or the glass changed: the window is made again in them.
                    if let Some(id) = win::page_id() {
                        let mode = win::open_mode();
                        win::close();
                        if mode == Some(Mode::Full) {
                            open(app, Some(id));
                        }
                    }
                    return;
                }
                redraw(app);
            }
            Act::Press(id) => match id.as_str() {
                "web" => {
                    let page = win::page_id().unwrap_or("island");
                    web(app, page);
                }
                "releases" => crate::platform::open_url(RELEASES),
                "nodejs" => crate::platform::open_url("https://nodejs.org/en/download"),
                "feedback" => {
                    // The same pre-filled report as the web page's (no system details beyond the version).
                    let body = format!("Groovy {}\n\nWhat happened:\n", env!("CARGO_PKG_VERSION")).replace('\n', "%0A").replace(' ', "%20");
                    crate::platform::open_url(&format!("https://github.com/WavezFX/Groovy-main/issues/new?title=Feedback&body={body}"));
                }
                "sounds-folder" => crate::sounds::reveal_sounds_folder(),
                "voice-test" => {
                    // The test phrase in the voice chosen, as the page's Play does (tts_say speaks with it).
                    let a = app.clone();
                    let phrase = t("Hi, I'm Groovy. This is how I sound.");
                    tauri::async_runtime::spawn(async move {
                        crate::speech::tts::tts_say(a, phrase).await;
                    });
                }
                "ok-test" => {
                    if let Err(e) = crate::okgroovy::okgroovy_test() {
                        crate::log::line(format!("native settings: Hey Groovy test: {e}"));
                    }
                    redraw(app);
                }
                other => {
                    if other == "memory-clear" || other == "history-clear" {
                        // Twice, as the web's confirmClick; each clears its own and says how many went.
                        let which = if other == "memory-clear" { "memory" } else { "history" };
                        let mut g = MEMORY.lock().unwrap();
                        let st = g.get_or_insert_with(|| serde_json::json!({}));
                        if st["armed"] == which {
                            st["armed"] = serde_json::Value::Null;
                            st["message"] = serde_json::json!(if which == "memory" {
                                match crate::memory::memory_clear(None) {
                                    Ok(n) => tf("{count} memories deleted. Chat history was not touched.", &[("count", &n.to_string())]),
                                    Err(e) => e,
                                }
                            } else {
                                match crate::memory::history_clear() {
                                    Ok(n) => tf("{count} conversations deleted. Memories were not touched.", &[("count", &n.to_string())]),
                                    Err(e) => e,
                                }
                            });
                        } else {
                            st["armed"] = serde_json::json!(which);
                        }
                        drop(g);
                        redraw(app);
                    } else if let Some(which) = other.strip_prefix("layout-reset:") {
                        on_act(app, Act::Set("layout-reset".into(), serde_json::json!(which)));
                    } else if let Some(name) = other.strip_prefix("skill-remove:") {
                        let sure = skills_state()["remove"] == name;
                        let name = name.to_string();
                        skills_put(|v| v["remove"] = if sure { serde_json::Value::Null } else { serde_json::json!(name.clone()) });
                        if sure {
                            skills_load(
                                app,
                                Some(Box::new(move |a, p| {
                                    Some(match tauri::async_runtime::block_on(crate::skills::manage::skills_remove(a.clone(), p.to_string(), vec![name.clone()], None, None)) {
                                        Ok(()) => tf("{0} was removed. Undo brings it back.", &[("0", &name)]),
                                        Err(e) => e,
                                    })
                                })),
                            );
                        }
                        redraw(app);
                    } else if other == "whisper-download" || other == "whisper-remove" {
                        // Settings → Voice → Download / Remove, only on the user's press (voice_download_model).
                        let model = app.state::<crate::Shared>().settings.lock().unwrap().voice_model.clone();
                        if other == "whisper-remove" {
                            let r = crate::voice::delete(&model);
                            extra_put("listening", |v| v["calls"]["message"] = serde_json::json!(r.err().map(|e| tf("Could not remove: {error}", &[("error", &e)])).unwrap_or_default()));
                            redraw(app);
                        } else {
                            extra_put("listening", |v| {
                                if !v["calls"].is_object() {
                                    v["calls"] = serde_json::json!({});
                                }
                                v["calls"]["downloading"] = serde_json::json!(model.clone());
                            });
                            redraw(app);
                            let a = app.clone();
                            tauri::async_runtime::spawn(async move {
                                let r = crate::voice::download(&a, &model).await;
                                extra_put("listening", |v| {
                                    v["calls"]["downloading"] = serde_json::Value::Null;
                                    v["calls"]["message"] = serde_json::json!(match r {
                                        Ok(()) => t("Model ready. Say “Hey Groovy”."),
                                        Err(e) => tf("Could not download: {error}", &[("error", &e)]),
                                    });
                                });
                                let b = a.clone();
                                let _ = a.run_on_main_thread(move || {
                                    if win::page_id() == Some("listening") {
                                        redraw(&b);
                                    }
                                });
                            });
                        }
                    } else if other == "skills-pick" {
                        // The system's folder picker, as the web's Pick a folder… (skills_pick_project remembers it).
                        let a = app.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Ok(Some(p)) = crate::skills::manage::skills_pick_project(a.clone()).await {
                                skills_put(|v| {
                                    v["project"] = serde_json::json!(p);
                                    v["list"] = serde_json::Value::Null;
                                });
                                let b = a.clone();
                                let _ = a.run_on_main_thread(move || skills_load(&b, None));
                            }
                        });
                    } else if let Some(i) = other.strip_prefix("skill-add:").and_then(|i| i.parse::<usize>().ok()) {
                        // One skill from the scan, with its scan's token (skills_install checks it was looked at).
                        let sk = skills_state()["scan"]["skills"][i].clone();
                        let (Some(source), Some(name), Some(token)) = (sk["source"].as_str().map(str::to_string), sk["skill"].as_str().map(str::to_string), sk["token"].as_str().map(str::to_string)) else { return };
                        skills_put(|v| v["message"] = serde_json::json!(tf("Adding {0}…", &[("0", &name)])));
                        redraw(app);
                        skills_load(
                            app,
                            Some(Box::new(move |a, p| {
                                let request = crate::skills::manage::InstallRequest { project: p.to_string(), source, skills: vec![name.clone()], agents: vec!["claude-code".into()], scope: Default::default(), tokens: vec![token] };
                                Some(match tauri::async_runtime::block_on(crate::skills::manage::skills_install(a.clone(), request)) {
                                    Ok(r) => match r.iter().find(|x| x.status == "failed") {
                                        Some(bad) => format!("{name}: {}", bad.error.clone().unwrap_or_default()),
                                        None => tf("Added: {0}.", &[("0", &name)]),
                                    },
                                    Err(e) => format!("{name}: {e}"),
                                })
                            })),
                        );
                    } else if other == "skills-check" {
                        skills_put(|v| v["message"] = serde_json::json!(t("Asking GitHub for newer versions…")));
                        redraw(app);
                        skills_load(
                            app,
                            Some(Box::new(|_, p| {
                                Some(match tauri::async_runtime::block_on(crate::skills::manage::skills_check_updates(p.to_string())) {
                                    Ok(infos) => {
                                        let v = serde_json::to_value(&infos).unwrap_or_default();
                                        let n = v.as_array().map(|l| l.iter().filter(|i| i["state"] == "available").count()).unwrap_or(0);
                                        if n > 0 { tf("{0} skills have an update.", &[("0", &n.to_string())]) } else { t("Everything is up to date.") }
                                    }
                                    Err(e) => e,
                                })
                            })),
                        );
                    } else if other == "skills-update" {
                        skills_put(|v| v["message"] = serde_json::json!(t("Updating…")));
                        redraw(app);
                        skills_load(
                            app,
                            Some(Box::new(|a, p| {
                                Some(match tauri::async_runtime::block_on(crate::skills::manage::skills_update(a.clone(), p.to_string(), None, None, None)) {
                                    Ok(r) => {
                                        let v = serde_json::to_value(&r).unwrap_or_default();
                                        let names = |k: &str| v[k].as_array().map(|l| l.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
                                        let up = names("updated");
                                        let kept = names("kept");
                                        let mut parts = vec![if up.is_empty() { t("Nothing needed updating.") } else { tf("Updated: {0}.", &[("0", &up)]) }];
                                        if !kept.is_empty() {
                                            parts.push(tf("Kept your edited versions of: {0}.", &[("0", &kept)]));
                                        }
                                        parts.join(" ")
                                    }
                                    Err(e) => e,
                                })
                            })),
                        );
                    } else if other == "skills-undo" {
                        skills_load(
                            app,
                            Some(Box::new(|a, p| {
                                Some(match tauri::async_runtime::block_on(crate::skills::manage::skills_undo(a.clone(), p.to_string())) {
                                    Ok(_) => t("Undone."),
                                    Err(e) => e,
                                })
                            })),
                        );
                    } else if other == "perm-reset" {
                        let tools: Vec<serde_json::Value> = crate::tools::tools_list().ok().and_then(|l| serde_json::to_value(l).ok()).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
                        if let Ok(conn) = crate::db::conn() {
                            for (id, def) in model::changed(&tools) {
                                if let Some(p) = crate::tools::Perm::parse(&def) {
                                    let _ = crate::tools::set_permission(&conn, &id, p);
                                }
                            }
                        }
                        redraw(app);
                    } else if other == "log-clear" {
                        // Twice, as the web's "Click again to clear".
                        let mut armed = CLEAR_LOG.lock().unwrap();
                        if *armed {
                            *armed = false;
                            drop(armed);
                            if let Err(e) = crate::tools::tools_log_clear() {
                                crate::log::line(format!("native settings: clearing the log: {e}"));
                            }
                        } else {
                            *armed = true;
                            drop(armed);
                        }
                        redraw(app);
                    } else if let Some(id) = other.strip_prefix("up:") {
                        on_act(app, Act::Set("brainOrder:up".into(), serde_json::json!(id)));
                    } else if let Some(id) = other.strip_prefix("signin:") {
                        // The tool's own sign-in, in the browser (signin.rs); no password goes through Groovy.
                        let id = id.to_string();
                        let a = app.clone();
                        tauri::async_runtime::spawn(async move {
                            match crate::brains::signin::brain_sign_in(id.clone()).await {
                                Ok(()) => {
                                    crate::log::line(format!("native settings: sign-in started for {id}"));
                                    read_accounts(&a, Some(id));
                                }
                                Err(e) => crate::log::line(format!("native settings: sign-in for {id} didn't start: {e}")),
                            }
                        });
                    } else if let Some(id) = other.strip_prefix("install:") {
                        install(app, id.to_string());
                    } else if let Some(id) = other.strip_prefix("cancel:") {
                        let _ = crate::brains::signin::brain_sign_in_cancel(id.to_string());
                        read_accounts(app, None);
                    } else if let Some(id) = other.strip_prefix("signout:") {
                        // Twice: "Sign out" asks "Sign out?", as the web page does.
                        let mut pending = SIGN_OUT.lock().unwrap();
                        if pending.as_deref() == Some(id) {
                            *pending = None;
                            drop(pending);
                            let (id, a) = (id.to_string(), app.clone());
                            tauri::async_runtime::spawn(async move {
                                if let Err(e) = crate::brains::signin::brain_sign_out(id.clone()).await {
                                    crate::log::line(format!("native settings: sign-out of {id}: {e}"));
                                }
                                read_accounts(&a, None);
                            });
                        } else {
                            *pending = Some(id.to_string());
                            drop(pending);
                            redraw(app);
                        }
                    } else if let Some(page) = other.strip_prefix("web:") {
                        web(app, page);
                    } else if let Some(page) = other.strip_prefix("page:") {
                        if win::open_mode() == Some(Mode::Full) {
                            win::show(build(app, page), model::sidebar_of(page));
                        } else {
                            win::close();
                            open(app, Some(page));
                        }
                    }
                }
            },
        }
    }

    // ── CI ───────────────────────────────────────────────────────────────────

    /// CI (GROOVY_SETTINGS_DEMO=tour, stage 6's check): everything native in one run, so the
    /// script can watch for any WebView2 process: the home, the chat, an approval card (and the
    /// turn's end taking it down), every native Settings page with a tile's menu and the call
    /// options, the phone's pairing code, the quick settings; then a masked key typed by the
    /// script into the RichEdit (Dictation's Deepgram key), read back from the store and removed.
    #[cfg(feature = "ci")]
    fn tour(app: &AppHandle) {
        use tauri::Emitter;
        let main = |f: Box<dyn FnOnce(&AppHandle) + Send>| {
            let a = app.clone();
            let _ = app.run_on_main_thread(move || f(&a));
        };
        let say = |what: &str| crate::log::line(format!("native tour: {what}"));
        let wait = |ms: u64| std::thread::sleep(std::time::Duration::from_millis(ms));
        let spot = |a: &AppHandle| crate::island::native_spot(a).map(|((cx, cy), _, k)| ((cx - 220.0 * k) as i32, (cy + 30.0 * k) as i32, k as f32));
        main(Box::new(|a| {
            crate::native_island::home::show(a);
        }));
        wait(3000);
        say("home");
        main(Box::new(move |a| {
            crate::native_island::home::close();
            if let Some((x, y, k)) = spot(a) {
                crate::native_island::chat::open(a, (x, y), k);
            }
        }));
        wait(3000);
        say("chat");
        main(Box::new(|_| crate::native_island::chat::close()));
        let _ = app.emit("hook", serde_json::json!({ "hook_event_name": "PermissionRequest", "request_id": "ci-tour", "session_id": "ci-tour", "cwd": "C:\\Users\\me\\groovy", "tool_name": "Bash", "tool_input": { "command": "npm test" } }));
        wait(3000);
        say("approval");
        let _ = app.emit("hook", serde_json::json!({ "hook_event_name": "Stop", "session_id": "ci-tour" }));
        wait(1500);
        // Stage 6, item 2: the events that woke the web island, each handled natively.
        let ev = |name: &str, payload: serde_json::Value, ms: u64, part: &str| {
            let _ = app.emit(name, payload);
            wait(ms);
            say(part);
        };
        ev("shortcut", serde_json::json!("toggleIsland"), 2000, "shortcut: island");
        ev("shortcut", serde_json::json!("openChat"), 2000, "shortcut: chat");
        main(Box::new(|_| crate::native_island::chat::close()));
        ev("shortcut", serde_json::json!("goToAlert"), 1000, "shortcut: alert");
        ev("shortcut", serde_json::json!("muteToggle"), 600, "shortcut: mute");
        ev("shortcut", serde_json::json!("muteToggle"), 600, "shortcut: unmute");
        ev("tray", serde_json::json!("open"), 2000, "tray: open");
        main(Box::new(|_| crate::native_island::home::close()));
        ev("island-open-view", serde_json::json!("prompt"), 2000, "open view: chat");
        main(Box::new(|_| crate::native_island::chat::close()));
        ev("reminder", serde_json::json!({ "id": -7, "text": "CI tour: stretch", "dueAt": null, "done": false, "notified": true, "createdAt": 0 }), 2500, "reminder");
        ev("screen-look-ask", serde_json::json!({ "id": 990_001 }), 2500, "look at the screen");
        ev("mail-notification", serde_json::json!({ "id": 1, "app": "Outlook", "title": "Sam", "body": "Lunch?", "appId": "" }), 2000, "mail");
        let _ = app.emit("hook", serde_json::json!({ "hook_event_name": "PreToolUse", "session_id": "ci-tour-2", "groovy_agent": "codex", "cwd": "C:\\Users\\me\\groovy", "tool_name": "Bash", "tool_input": { "command": "cargo test" } }));
        wait(500);
        ev("hook", serde_json::json!({ "hook_event_name": "Notification", "session_id": "ci-tour-2", "groovy_agent": "codex", "message": "Codex needs your input" }), 2500, "task card");
        let _ = app.emit("hook", serde_json::json!({ "hook_event_name": "SessionEnd", "session_id": "ci-tour-2", "groovy_agent": "codex" }));
        // Stage 6, item 3: the wake word's call, native (the runner has no microphone: the bar says so).
        ev("voice-call-start", serde_json::Value::Null, 3500, "wake call");
        main(Box::new(|_| {
            if crate::native_island::call::engine::mode().is_some() {
                crate::native_island::call::engine::end();
            }
            crate::native_island::chat::close();
        }));
        wait(1000);
        // « Hey Groovy »: the wake alone opens the chat listening; a question is asked there
        // (the time: answered without the AI, as voice_basic does).
        ev("voice-wake", serde_json::json!({ "text": null, "cancelled": false }), 2000, "wake: listen");
        ev("voice-wake", serde_json::json!({ "text": "what time is it", "cancelled": false }), 3000, "wake: ask");
        ev("voice-wake", serde_json::json!({ "text": null, "cancelled": true }), 600, "wake: cancelled");
        main(Box::new(|_| crate::native_island::chat::close()));
        wait(500);
        // Stage 6, item 2: Groovy on the desktop, native: out with the shortcut, a poke,
        // three pokes (dizzy), home with the shortcut. Each part waits 1.5 s for the shot.
        ev("shortcut", serde_json::json!("desktopToggle"), 3000, "desktop: out");
        wait(1500);
        main(Box::new(|_| crate::native_island::buddy::win::ci_poke(1)));
        wait(250);
        say(&format!("desktop: poke (frames so far {})", crate::native_island::buddy::win::frames()));
        wait(2000);
        main(Box::new(|_| crate::native_island::buddy::win::ci_poke(3)));
        wait(1000);
        say(&format!("desktop: dizzy (frames so far {})", crate::native_island::buddy::win::frames()));
        wait(4000);
        // Stage 6, item 2's second half: dressed natively (the wardrobe's items, one per slot,
        // the user's own colours, what grows on him), shown without saving anything.
        main(Box::new(|a| {
            let look = serde_json::json!({ "body": "#ffb3d9", "glow": "#ff00aa", "layers": ["bucketHat", "roundSpecs", "leafScarf"] });
            crate::native_island::buddy::glue::ci_dress(a, Some(("night".into(), 2, look)));
        }));
        wait(2500);
        say("desktop: dressed");
        wait(1500);
        main(Box::new(|a| {
            let look = serde_json::json!({ "layers": ["backwardsCap", "shades", "goldChain"] });
            crate::native_island::buddy::glue::ci_dress(a, Some(("ember".into(), 6, look)));
        }));
        wait(2500);
        say("desktop: grown");
        wait(1500);
        main(Box::new(|a| crate::native_island::buddy::glue::ci_dress(a, None)));
        // The native half of the side-by-side sheet (scripts/buddy-compare.mjs draws the web's).
        let sheet = match std::env::var("GROOVY_BUDDY_SHEET") {
            Ok(dir) => {
                let path = std::path::Path::new(&dir).join("buddy-native.png");
                match crate::native_island::buddy::sheet::save(&path) {
                    Ok(n) => format!("{n} cells saved"),
                    Err(e) => format!("not saved ({e})"),
                }
            }
            Err(_) => "no folder given".to_string(),
        };
        say(&format!("buddy sheet: {sheet}"));
        ev("shortcut", serde_json::json!("desktopToggle"), 2500, "desktop: home");
        ev("open-wardrobe", serde_json::Value::Null, 2500, "open-wardrobe");
        // Stage 6, item 3: the Coding Studio's native page, opened as the menu opens it, with a
        // made-up project: its files, a file read, git's status (no repository: git says so).
        let dir = std::env::temp_dir().join("groovy-ci-studio");
        // A run stopped part way (CI stops Groovy once its shots are taken) left these behind.
        ci_forget_projects("groovy-ci-new-");
        ci_forget_project(&dir);
        let _ = std::fs::create_dir_all(dir.join("src"));
        let _ = std::fs::write(dir.join("src").join("main.rs"), "fn main() {\n    println!(\"hello from the CI tour\");\n}\n");
        let ws = crate::db::conn().and_then(|c| crate::studio::add_workspace(&c, &dir)).map(|w| w.id).ok();
        main(Box::new(|a| crate::studio::show(a)));
        wait(2000);
        say("studio");
        if let Some(ws) = ws {
            main(Box::new(move |a| {
                on_act(a, Act::Press(format!("studio:ws:{ws}")));
                on_act(a, Act::Press("studio:file:src/main.rs".into()));
                on_act(a, Act::Press("studio:git:status".into()));
                on_act(a, Act::Press("studio:history".into()));
            }));
            wait(2000);
            say("studio: file");
            wait(1500);
            // The editor: typed in as a person would (the unsaved mark shows), Ctrl+S's save, on disk.
            let typed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let t2 = typed.clone();
            main(Box::new(move |_| t2.store(win::editor_type("// edited in the native editor\n"), std::sync::atomic::Ordering::Relaxed)));
            wait(1200);
            let dirty = extra_of("studio")["file"]["dirty"] == true;
            main(Box::new(|a| on_act(a, Act::Press("studio:save".into()))));
            wait(1500);
            let on_disk = std::fs::read_to_string(dir.join("src").join("main.rs")).unwrap_or_default().contains("edited in the native editor");
            say(&format!("studio: edit (editor made: {}, unsaved mark: {dirty}, saved: {on_disk}, unsaved after: {})", typed.load(std::sync::atomic::Ordering::Relaxed), extra_of("studio")["file"]["dirty"] == true));
            wait(2000);
            main(Box::new(|a| on_act(a, Act::Set("studio:find".into(), serde_json::json!("println")))));
            wait(1200);
            say(&format!("studio: find (found: {})", extra_of("studio")["findMsg"].is_null()));
            wait(2000);
            // The AI's proposals, from a made-up answer (no AI on the runner): a change to the open
            // file and a new one, as diffs with Apply / Reject, and a command with Run.
            let answer = "Here is the change.\n\n### src/main.rs\n```rust\nfn main() {\n    println!(\"hello, natively\");\n}\n```\n\n### src/extra.rs\n```rust\npub fn extra() {}\n```\n\n```shell\ncargo run\n```\n";
            let proposals = studio_proposals(ws, answer);
            let files = proposals["files"].as_array().map_or(0, Vec::len);
            extra_put("studio", |v| v["ai"] = serde_json::json!({ "question": "Say hello natively", "answer": answer, "proposals": proposals }));
            main(Box::new(|a| {
                redraw(a);
                win::reveal_ctl("studio:runcmd:0");
            }));
            wait(1200);
            say(&format!("studio: ai (files proposed: {files})"));
            wait(2000);
            main(Box::new(|a| {
                on_act(a, Act::Press("studio:apply:0".into()));
                on_act(a, Act::Press("studio:reject:1".into()));
                win::reveal_ctl("studio:runcmd:0");
            }));
            wait(1500);
            let applied = std::fs::read_to_string(dir.join("src").join("main.rs")).unwrap_or_default().contains("hello, natively");
            let rejected = !dir.join("src").join("extra.rs").exists();
            say(&format!("studio: apply (written: {applied}, the rejected one not written: {rejected})"));
            wait(2000);
            // New project: made in the temp folder (the folder picker is the user's), opened.
            let made = crate::studio::new_project_in(&std::env::temp_dir(), &format!("groovy-ci-new-{}", std::process::id())).map(|w| (w.id, w.path));
            if let Ok((id, _)) = &made {
                let id = *id;
                main(Box::new(move |a| {
                    on_act(a, Act::Press(format!("studio:ws:{id}")));
                    win::reveal_ctl("studio:newproj");
                }));
            }
            wait(1500);
            say(&format!("studio: new project (made: {})", made.is_ok()));
            wait(2000);
            if let Ok(c) = crate::db::conn() {
                let _ = c.execute("DELETE FROM workspaces WHERE id = ?1", [ws]);
                if let Ok((id, path)) = &made {
                    let _ = c.execute("DELETE FROM workspaces WHERE id = ?1", [*id]);
                    let _ = std::fs::remove_dir_all(path);
                }
            }
        } else {
            for part in ["file", "edit", "find", "ai", "apply", "new project"] {
                say(&format!("studio: {part} (no project)"));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        // The home's System, Reminders and Clipboard tiles open their native pages.
        ev("island-open-view", serde_json::json!("clipboard"), 2500, "clipboard card");
        // Stage 6: the home's other full cards and the recap, native pages (cards.rs).
        ev("island-open-view", serde_json::json!("music"), 2500, "spotify card");
        ev("island-open-view", serde_json::json!("mail"), 2500, "mail card");
        ev("island-open-view", serde_json::json!("discord"), 3000, "discord card");
        ev("island-open-view", serde_json::json!("creative"), 3500, "creative card");
        main(Box::new(|_| super::cards_os::set("overview", "service", serde_json::json!(""))));
        ev("island-open-view", serde_json::json!("overview"), 2500, "overview card");
        main(Box::new(|a| {
            super::cards_os::set("overview", "service", serde_json::json!("integration_github"));
            on_act(a, Act::Go("overview"));
        }));
        wait(2000);
        say("service card");
        ev("tray", serde_json::json!("recap"), 2500, "recap");
        // Stage 6, item 4: the share picture, drawn natively (last week's, or a made-up one).
        let shared = super::share_os::save(app).or_else(|_| super::share_os::save_sample(app));
        say(&format!("recap share: {}", shared.unwrap_or_else(|e| format!("not saved ({e})"))));
        main(Box::new(|a| {
            on_act(a, Act::Go("music"));
            on_act(a, Act::Press("card:mu:favonly".into()));
        }));
        wait(2000);
        main(Box::new(|a| on_act(a, Act::Press("card:mu:favonly".into()))));
        wait(800);
        say("music page");
        main(Box::new(|_| win::close()));
        wait(500);
        main(Box::new(|a| {
            open(a, Some("island"));
        }));
        wait(2500);
        main(Box::new(|a| on_act(a, Act::Press("tile:more:music".into()))));
        wait(1200);
        say("island");
        for page in ["general", "sounds", "about", "speaking", "listening", "brains", "permissions", "skills", "memory", "system", "wardrobe", "accounts", "reminders", "browser", "dictation", "snippets", "styles", "notes", "insights"] {
            main(Box::new(move |a| on_act(a, Act::Go(page))));
            wait(1500);
            say(page);
        }
        // Stage 6, item 1: what opened the web Settings from native pages, now native.
        main(Box::new(|a| {
            on_act(a, Act::Go("general"));
            on_act(a, Act::Press("page:shortcuts".into()));
            on_act(a, Act::Press("sc:rec:muteToggle".into()));
        }));
        wait(1200);
        // Ctrl alone waits, a bare key asks for a modifier, Esc cancels (nothing saved).
        main(Box::new(|a| {
            on_act(a, Act::Set("sc:press".into(), serde_json::json!([0x11, true, false, false, false])));
            on_act(a, Act::Set("sc:press".into(), serde_json::json!([0x4B, false, false, false, false])));
        }));
        wait(800);
        main(Box::new(|a| on_act(a, Act::Set("sc:press".into(), serde_json::json!([0x1B, false, false, false, false])))));
        wait(700);
        say("shortcuts");
        main(Box::new(|a| on_act(a, Act::Go("speechsetup"))));
        wait(2500);
        say("speechsetup");
        main(Box::new(|a| {
            on_act(a, Act::Go("speaking"));
            on_act(a, Act::Press("fish-test".into()));
        }));
        wait(2500);
        say("fish audio");
        main(Box::new(|a| {
            on_act(a, Act::Go("brains"));
            on_act(a, Act::Set("local-url:ollama".into(), serde_json::json!("http://127.0.0.1:11434")));
            on_act(a, Act::Press("local-connect:ollama".into()));
        }));
        wait(4000);
        say("local models");
        main(Box::new(|a| {
            on_act(a, Act::Go("memory"));
            on_act(a, Act::Set("mem:add".into(), serde_json::json!("CI tour: a memory to edit")));
        }));
        wait(800);
        main(Box::new(|a| {
            let id = crate::memory::memory_list(None).ok().and_then(|l| l.into_iter().find(|m| m.content == "CI tour: a memory to edit")).map(|m| m.id);
            crate::log::line(format!("native tour: memory added: {}", id.is_some()));
            if let Some(id) = id {
                on_act(a, Act::Press(format!("mem:open:{id}")));
                on_act(a, Act::Set(format!("mem:kind:{id}"), serde_json::json!("task")));
                on_act(a, Act::Press(format!("mem:del:{id}")));
                on_act(a, Act::Press(format!("mem:del:{id}")));
                let gone = crate::memory::memory_list(None).map(|l| !l.iter().any(|m| m.id == id)).unwrap_or(false);
                crate::log::line(format!("native tour: memory edited and deleted: {gone}"));
            }
        }));
        wait(1200);
        say("memory edit");
        main(Box::new(|a| on_act(a, Act::Go("permissions"))));
        wait(2500);
        say("agents by skills");
        main(Box::new(|a| {
            on_act(a, Act::Go("browser"));
            on_act(a, Act::Set("phone:on".into(), serde_json::json!(true)));
            on_act(a, Act::Press("phone:pair".into()));
        }));
        wait(2500);
        say("pairing");
        main(Box::new(|a| on_act(a, Act::Set("phone:on".into(), serde_json::json!(false)))));
        main(Box::new(move |a| {
            win::close();
            if let Some((x, y, k)) = spot(a) {
                quick(a, (x + (220.0 * k) as i32 - (view::QW * k / 2.0) as i32, y), k);
            }
        }));
        wait(2000);
        say("quick");
        // Its AI · Change: the native Brains.
        main(Box::new(|a| on_act(a, Act::Press("page:brains".into()))));
        wait(2000);
        say("quick-brains");
        // The masked key: the script clicks the field and types it; only whether it is kept is logged.
        main(Box::new(|a| {
            win::close();
            open(a, Some("dictation"));
        }));
        wait(1500);
        // The key's field shows only with "Cloud speech first" on: turned on as its switch's
        // click does, and back off at the end if it was off.
        let cloud_before = settings_json(app)["_flow"]["cloudSpeech"] == true;
        if !cloud_before {
            main(Box::new(|a| on_act(a, Act::Set("/_flow/cloudSpeech".into(), serde_json::json!(true)))));
        }
        wait(1500);
        const KEY: &str = "deepgram-api-key";
        let before = crate::secrets::present(KEY);
        say(&format!("secret ready (kept before: {before})"));
        let mut kept = false;
        for _ in 0..90 {
            wait(500);
            if crate::secrets::present(KEY) {
                kept = true;
                break;
            }
        }
        say(&format!("secret kept: {kept}"));
        if kept && !before {
            let removed = crate::secret_set(app.clone(), KEY.into(), String::new()).is_ok() && !crate::secrets::present(KEY);
            say(&format!("secret removed: {removed}"));
        }
        if !cloud_before {
            main(Box::new(|a| on_act(a, Act::Set("/_flow/cloudSpeech".into(), serde_json::json!(false)))));
            wait(500);
        }
        main(Box::new(|_| win::close()));
        wait(1000);
        say("done");
    }

    /// CI only: a made-up project's folder and its Studio workspace, removed.
    #[cfg(feature = "ci")]
    fn ci_forget_project(dir: &std::path::Path) {
        if let (Ok(p), Ok(c)) = (dir.canonicalize(), crate::db::conn()) {
            let _ = c.execute("DELETE FROM workspaces WHERE path = ?1", [p.to_string_lossy().to_string()]);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// CI only: every made-up project in the temp folder whose name starts with `prefix`.
    #[cfg(feature = "ci")]
    fn ci_forget_projects(prefix: &str) {
        let tmp = std::env::temp_dir();
        for e in std::fs::read_dir(&tmp).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with(prefix) {
                ci_forget_project(&e.path());
            }
        }
    }

    /// CI only (the `ci` feature): GROOVY_SETTINGS_DEMO=native opens the native
    /// Settings 8 s after start and shows each page in turn (a "native settings
    /// demo: <page>" line when it is drawn, 4 s each, for the screenshots), sets
    /// the Backdrop to Solid and back through the same path a click takes, shows
    /// the quick settings, then leaves the Settings window open on Layout & tiles
    /// ("…: done") for its MB. =web opens the web Settings there instead.
    #[cfg(feature = "ci")]
    pub fn ci_demo(app: &AppHandle) {
        let Ok(mode) = std::env::var("GROOVY_SETTINGS_DEMO") else { return };
        let app = app.clone();
        let _ = std::thread::Builder::new().name("groovy-settings-demo".into()).spawn(move || {
            let main = |app: &AppHandle, f: Box<dyn FnOnce(&AppHandle) + Send>| {
                let a = app.clone();
                let _ = app.run_on_main_thread(move || f(&a));
            };
            let say = |what: &str| crate::log::line(format!("native settings demo: {what}"));
            std::thread::sleep(std::time::Duration::from_secs(8));
            if mode == "web" {
                main(&app, Box::new(|a| crate::show_hub_web(a, Some("island"))));
                say("web");
                return;
            }
            if !crate::native_island::active() {
                return;
            }
            if mode == "tour" {
                tour(&app);
                return;
            }
            main(&app, Box::new(|a| {
                open(a, Some("island"));
            }));
            std::thread::sleep(std::time::Duration::from_secs(3));
            say("island");
            // Stage 6: the home's full cards and the recap after the pages (cards.rs).
            for page in ["general", "sounds", "about", "speaking", "listening", "brains", "permissions", "skills", "memory", "system", "wardrobe", "accounts", "reminders", "browser", "dictation", "snippets", "styles", "notes", "insights", "spotify", "music", "mailcard", "discord", "creative", "overview", "recap", "studio"] {
                std::thread::sleep(std::time::Duration::from_secs(4));
                main(&app, Box::new(move |a| on_act(a, Act::Go(page))));
                std::thread::sleep(std::time::Duration::from_millis(800));
                say(page);
            }
            // The Studio with a file in its editor (Arabic mirrored too), for the screenshots.
            let dir = std::env::temp_dir().join("groovy-ci-studio-demo");
            // The Arabic run is stopped right after its shot of the editor, so the
            // project an earlier run made may still be there: gone first, then after.
            ci_forget_project(&dir);
            let _ = std::fs::create_dir_all(dir.join("src"));
            let _ = std::fs::write(dir.join("src").join("main.rs"), "// The native editor\nfn main() {\n    let greeting = \"hello\";\n    println!(\"{greeting}\");\n}\n");
            if let Ok(w) = crate::db::conn().and_then(|c| crate::studio::add_workspace(&c, &dir)) {
                let id = w.id;
                main(&app, Box::new(move |a| {
                    on_act(a, Act::Press(format!("studio:ws:{id}")));
                    on_act(a, Act::Press("studio:file:src/main.rs".into()));
                }));
                std::thread::sleep(std::time::Duration::from_millis(1500));
                say("studio-editor");
                std::thread::sleep(std::time::Duration::from_secs(4));
            }
            ci_forget_project(&dir);
            std::thread::sleep(std::time::Duration::from_secs(4));
            main(&app, Box::new(|a| on_act(a, Act::Go("island"))));
            main(&app, Box::new(|a| on_act(a, Act::Set("/islandBackdrop".into(), serde_json::json!("solid")))));
            std::thread::sleep(std::time::Duration::from_millis(1500));
            say("backdrop-solid");
            std::thread::sleep(std::time::Duration::from_secs(4));
            main(&app, Box::new(|a| on_act(a, Act::Set("/islandBackdrop".into(), serde_json::json!("soft")))));
            main(&app, Box::new(|a| {
                win::close();
                if let Some(((cx, cy), _, scale)) = crate::island::native_spot(a) {
                    let k = scale as f32;
                    let x = (cx - (view::QW * k) as f64 / 2.0).round() as i32;
                    let y = (cy + 30.0 * scale).round() as i32;
                    quick(a, (x, y), k);
                }
            }));
            std::thread::sleep(std::time::Duration::from_millis(1500));
            say("quick");
            std::thread::sleep(std::time::Duration::from_secs(4));
            main(&app, Box::new(|a| {
                win::close();
                open(a, Some("island"));
            }));
            std::thread::sleep(std::time::Duration::from_millis(1500));
            say("done");
        });
    }
}
