// The glue of the native full cards (cards.rs): what each page reads, from the same Rust
// state the web cards read (spotify::known, music::state, mail_inboxes, discord_watch,
// creative_state, integrations::last, the native tasks, recap_history), and its buttons run
// through the same commands. Slow reads go off the main thread (load_async), then the page
// is drawn again; nothing polls while a card is open (a press, or Refresh, reads again).

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use super::cards;
use super::model::Act;
use super::os::{extra_of, extra_put, load_async, on_act, redraw_if};
use crate::i18n::{t, tf};

fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

/// Local time minus UTC (s), to the quarter hour (the Reminders page's way).
pub fn local_offset() -> i64 {
    let now = crate::db::now();
    let lt = crate::platform::local_time();
    let day = (lt.hour * 3600 + lt.minute * 60 + lt.second) as i64;
    let off = (day - now.rem_euclid(86_400) + 86_400 + 12 * 3600).rem_euclid(86_400) - 12 * 3600;
    (off as f64 / 900.0).round() as i64 * 900
}

/// The page opened on a given thing (the overview on one service's tile).
pub fn set(page: &str, key: &str, v: Value) {
    extra_put(page, |x| {
        if !x.is_object() {
            *x = json!({});
        }
        x[key] = v;
        x["fresh"] = Value::Null;
    });
}

/// A page's state after a thread's answer, drawn again if it's still open.
fn put_then(app: &AppHandle, page: &'static str, f: impl FnOnce(&mut Value)) {
    extra_put(page, |x| {
        if !x.is_object() {
            *x = json!({});
        }
        f(x)
    });
    redraw_if(app, page);
}

/// Runs `job` on the async runtime, then `done` with its result (the page drawn again).
fn spawn<T: Send + 'static>(app: &AppHandle, page: &'static str, job: impl std::future::Future<Output = T> + Send + 'static, done: impl FnOnce(&mut Value, T) + Send + 'static) {
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        let r = job.await;
        put_then(&a, page, |x| done(x, r));
    });
}

fn err(e: String) -> String {
    e.trim_start_matches("Error: ").to_string()
}

/// What the card pages show besides the settings (Facts.extra). False: not a card page.
pub fn extra(app: &AppHandle, id: &str, x: &mut Value) -> bool {
    match id {
        "spotify" => {
            x["player"] = serde_json::to_value(crate::spotify::known()).unwrap_or_default();
            x["now"] = json!(now_ms());
            let a = app.clone();
            load_async(app, "spotify", x, move || json!({ "player": tauri::async_runtime::block_on(crate::spotify::spotify_refresh(a)) }));
        }
        "music" => {
            x["state"] = serde_json::to_value(crate::music::music_state()).unwrap_or_default();
            let q = x["query"].as_str().unwrap_or("").trim().to_string();
            x["tracks"] = serde_json::to_value(crate::music::music_search(q, x["favourites"] == true).unwrap_or_default()).unwrap_or_default();
            x["folders"] = serde_json::to_value(crate::music::music_folders().unwrap_or_default()).unwrap_or_default();
            x["playlists"] = serde_json::to_value(crate::music::music_playlists().unwrap_or_default()).unwrap_or_default();
        }
        "mailcard" => {
            let inboxes = crate::mail::mail_inboxes();
            let any = !inboxes.is_empty();
            x["inboxes"] = serde_json::to_value(inboxes).unwrap_or_default();
            x["now"] = json!(crate::db::now());
            x["offset"] = json!(local_offset());
            // Fresh when it opens (mailGrown's shown); the 3-minute check keeps it current after.
            if any {
                let a = app.clone();
                load_async(app, "mailcard", x, move || json!({ "inboxes": tauri::async_runtime::block_on(crate::mail::mail_refresh(a)) }));
            }
        }
        "discord" => load_async(app, "discord", x, || {
            crate::discord::discord_seen();
            let s = tauri::async_runtime::block_on(crate::discord::discord_watch());
            json!({ "sub": crate::native_island::home::face::discord_face(&s).1, "state": s })
        }),
        "creative" => load_async(app, "creative", x, || {
            let s = tauri::async_runtime::block_on(crate::creative::creative_state());
            let ago: serde_json::Map<String, Value> = s.projects.iter().chain(&s.exports).map(|i| (i.at.to_string(), json!(crate::creative::ago(i.at)))).collect();
            json!({ "state": s, "ago": ago })
        }),
        "overview" => {
            let service = x["service"].as_str().unwrap_or("").to_string();
            x["tasks"] = Value::Array(
                crate::native_island::win::all_tasks()
                    .iter()
                    .map(|k| json!({ "id": k.id, "name": crate::native_island::sheet::view::agent_name(&k.id, crate::native_island::events::folder(&k.cwd)), "state": k.state, "line": k.line }))
                    .collect(),
            );
            x["now"] = json!(crate::db::now());
            x["offset"] = json!(local_offset());
            if !service.is_empty() {
                x["name"] = json!(super::model::tile_name(&json!({ "kind": "service", "target": service })));
                x["data"] = crate::integrations::last(&service);
            }
        }
        "recap" => {
            x["history"] = serde_json::to_value(crate::recap::recap_history(app.state(), 0)).unwrap_or_default();
            x["now"] = json!(crate::db::now());
            x["offset"] = json!(local_offset());
        }
        _ => return false,
    }
    true
}

/// Draws a page again a moment after a player was told something (it answers on its own time).
fn soon(app: &AppHandle, page: &'static str) {
    let a = app.clone();
    let _ = std::thread::Builder::new().name("groovy-card-soon".into()).spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        put_then(&a, page, |x| x["fresh"] = Value::Null);
    });
}

fn arm(page: &'static str, key: String) -> bool {
    let again = extra_of(page)["armed"].as_str() == Some(key.as_str());
    extra_put(page, |x| x["armed"] = if again { Value::Null } else { json!(key) });
    again
}

fn music_ids() -> Vec<i64> {
    let x = extra_of("music");
    let q = x["query"].as_str().unwrap_or("").trim().to_string();
    crate::music::music_search(q, x["favourites"] == true).unwrap_or_default().iter().map(|t| t.id).collect()
}

fn music_said(app: &AppHandle, r: Result<(), String>) {
    let e = r.err().map(err).unwrap_or_default();
    put_then(app, "music", |x| x["note"] = json!(e));
}

/// The cards' controls (`card:…`). True: handled.
pub fn act(app: &AppHandle, act: &Act) -> bool {
    let (id, value) = match act {
        Act::Press(id) if id.starts_with("card:") => (id.as_str(), Value::Null),
        Act::Set(key, v) if key.starts_with("card:") => (key.as_str(), v.clone()),
        _ => return false,
    };
    let parts: Vec<&str> = id.splitn(4, ':').collect();
    let (kind, what, arg) = (parts.get(1).copied().unwrap_or(""), parts.get(2).copied().unwrap_or(""), parts.get(3).copied().unwrap_or(""));
    crate::log::line(format!("native card: {kind} {what}"));
    match kind {
        // ── Spotify ──
        "sp" => {
            if what == "open" {
                tauri::async_runtime::spawn(crate::spotify::spotify_open());
                soon(app, "spotify");
                return true;
            }
            let p = crate::spotify::known();
            let v = match what {
                "shuffle" => Some(if p.as_ref().is_some_and(|p| p.shuffle) { 0.0 } else { 1.0 }),
                "repeat" => Some(if p.as_ref().is_some_and(|p| p.repeat) { 0.0 } else { 1.0 }),
                _ => None,
            };
            let a = app.clone();
            let action = what.to_string();
            spawn(app, "spotify", async move { crate::spotify::spotify_control(a, action, v).await }, |x, _| x["fresh"] = Value::Null);
        }
        // ── The hub's Music page ──
        "mu" => match what {
            "previous" | "toggle" | "next" => {
                music_said(app, crate::music::music_control(what.to_string()));
                soon(app, "music");
            }
            "shuffle" | "repeat" => {
                let s = crate::music::music_state();
                let (sh, rep) = if what == "shuffle" { (!s.shuffle, s.repeat) } else { (s.shuffle, serde_json::from_value(json!(cards::next_repeat(&serde_json::to_value(s.repeat).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()))).unwrap_or_default()) };
                crate::music::music_set_mode(sh, rep);
                redraw_if(app, "music");
            }
            "volume" => {
                crate::music::music_volume(value.as_f64().unwrap_or(0.7) as f32);
                redraw_if(app, "music");
            }
            "fav" => {
                let id = arg.parse().unwrap_or(0);
                let on = crate::music::music_state().track.is_some_and(|t| t.id == id && !t.favourite);
                music_said(app, crate::music::music_set_favourite(id, on));
            }
            "play" | "playall" => {
                let ids = music_ids();
                music_said(app, crate::music::music_play(ids, if what == "play" { arg.parse().unwrap_or(0) } else { 0 }));
                soon(app, "music");
            }
            "playlist" => {
                let id = arg.parse().unwrap_or(0);
                let ids: Vec<i64> = crate::music::music_playlist_tracks(id).unwrap_or_default().iter().map(|t| t.id).collect();
                if !ids.is_empty() {
                    music_said(app, crate::music::music_play(ids, 0));
                }
                soon(app, "music");
            }
            "rmlist" => {
                if arm("music", format!("list:{arg}")) {
                    music_said(app, crate::music::music_playlist_delete(arg.parse().unwrap_or(0)));
                } else {
                    redraw_if(app, "music");
                }
            }
            "rmfolder" => {
                if arm("music", format!("folder:{arg}")) {
                    music_said(app, crate::music::music_remove_folder(arg.parse().unwrap_or(0)));
                } else {
                    redraw_if(app, "music");
                }
            }
            "newlist" => {
                let name = value.as_str().unwrap_or("").trim().to_string();
                if !name.is_empty() {
                    music_said(app, crate::music::music_playlist_create(name).map(|_| ()));
                }
            }
            "search" => put_then(app, "music", |x| x["query"] = value),
            "favonly" => put_then(app, "music", |x| x["favourites"] = json!(x["favourites"] != true)),
            "addfolder" | "rescan" => {
                let a = app.clone();
                let add = what == "addfolder";
                put_then(app, "music", |x| x["scan"] = json!(t("Working…")));
                spawn(
                    app,
                    "music",
                    async move { if add { crate::music::music_add_folder(a).await } else { crate::music::music_rescan(a).await.map(Some) } },
                    |x, r| {
                        x["scan"] = Value::Null;
                        x["note"] = json!(match r {
                            Ok(Some(r)) => tf("{found} files: {added} new, {updated} changed, {removed} gone.", &[("found", &r.found.to_string()), ("added", &r.added.to_string()), ("updated", &r.updated.to_string()), ("removed", &r.removed.to_string())]),
                            Ok(None) => String::new(),
                            Err(e) => err(e),
                        });
                    },
                );
            }
            _ => {}
        },
        // ── Mail ──
        "mail" => mail_act(app, what, arg, value),
        // ── Discord ──
        "dc" => match what {
            "join" => {
                let ch = extra_of("discord")["state"]["nearby"][arg.parse::<usize>().unwrap_or(usize::MAX)]["id"].as_str().unwrap_or("").to_string();
                spawn(app, "discord", async move { (crate::discord::discord_join(ch).await, crate::discord::discord_watch().await) }, |x, (r, s)| {
                    x["note"] = json!(r.unwrap_or_else(err));
                    x["sub"] = json!(crate::native_island::home::face::discord_face(&s).1);
                    x["state"] = serde_json::to_value(s).unwrap_or_default();
                });
            }
            "reply" => {
                let n: u32 = arg.parse().unwrap_or(0);
                spawn(app, "discord", crate::discord::discord_reply(n), |x, r| x["note"] = json!(r.unwrap_or_else(err)));
            }
            _ => {
                let a = what.to_string();
                spawn(app, "discord", async move { (crate::discord::discord_voice(a).await, crate::discord::discord_watch().await) }, |x, (r, s)| {
                    x["note"] = json!(r.err().map(err).unwrap_or_default());
                    x["sub"] = json!(crate::native_island::home::face::discord_face(&s).1);
                    x["state"] = serde_json::to_value(s).unwrap_or_default();
                });
            }
        },
        // ── Creative apps ──
        "cr" => {
            let st = extra_of("creative")["state"].clone();
            let path = |list: &str| st[list][arg.parse::<usize>().unwrap_or(usize::MAX)]["path"].as_str().unwrap_or("").to_string();
            match what {
                "app" => spawn(app, "creative", crate::creative::creative_open(arg.to_string()), |x, r| x["note"] = json!(r.unwrap_or_else(err))),
                "project" => spawn(app, "creative", crate::creative::creative_open_file(path("projects")), |x, r| x["note"] = json!(r.unwrap_or_else(err))),
                "export" => {
                    let r = crate::creative::creative_reveal(path("exports"));
                    put_then(app, "creative", |x| x["note"] = json!(r.err().map(err).unwrap_or_default()));
                }
                _ => put_then(app, "creative", |x| {
                    x["fresh"] = Value::Null;
                    x["note"] = Value::Null;
                }),
            }
        }
        // ── The overview ──
        "ov" => match what {
            "term" => {
                let task = crate::native_island::win::task(arg);
                if let Some(k) = task {
                    super::win::close();
                    crate::native_island::events::open_terminal(&k);
                }
            }
            "refresh" => {
                let service = extra_of("overview")["service"].as_str().unwrap_or("").to_string();
                let a = app.clone();
                spawn(app, "overview", async move { crate::integrations::poll_once(a, &service).await }, |_, _| {});
            }
            "settings" => on_act(app, Act::Go("accounts")),
            _ => {}
        },
        // ── The weekly recap ──
        "recap" => match what {
            // Stage 6: the share picture, drawn natively and saved (a notice says where).
            "share" => {
                let a = app.clone();
                let _ = std::thread::Builder::new().name("groovy-recap-share".into()).spawn(move || {
                    let said = match super::share_os::save(&a) {
                        Ok(name) => crate::i18n::tf("Saved as {name}", &[("name", &name)]),
                        Err(e) => e,
                    };
                    let _ = a.run_on_main_thread(move || crate::native_island::win::notice(&said, "", 6));
                });
            }
            "hide" => {
                crate::recap::recap_set_hide_projects(app.state(), value == true);
                redraw_if(app, "recap");
            }
            _ => {
                // Seen: it doesn't come back this week (recap.ts's markShown).
                let off = local_offset();
                let monday = cards::previous_week_start(crate::db::now(), off) + 7 * 86_400;
                let (y, m, d) = cards::civil((monday + off).div_euclid(86_400));
                crate::recap::recap_mark_shown(app.state(), format!("{y}-{m:02}-{d:02}"));
                on_act(app, Act::Close);
            }
        },
        _ => {}
    }
    true
}

fn mail_act(app: &AppHandle, what: &str, arg: &str, value: Value) {
    let x = extra_of("mailcard");
    let o = x["open"].clone();
    let (account, id) = (o["account"].as_i64().unwrap_or(0), o["id"].as_str().unwrap_or("").to_string());
    match what {
        "open" => {
            let inboxes = serde_json::to_value(crate::mail::mail_inboxes()).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
            let Some((m, inbox)) = cards::inbox_rows(&inboxes).get(arg.parse::<usize>().unwrap_or(usize::MAX)).map(|(m, i)| ((*m).clone(), (*i).clone())) else { return };
            let open = json!({ "account": m["account"], "id": m["id"], "from": m["from"], "subject": m["subject"], "text": m["snippet"], "canModify": inbox["canModify"], "kind": inbox["account"]["kind"], "link": m["link"] });
            put_then(app, "mailcard", |x| {
                x["step"] = json!("read");
                x["open"] = open;
                x["note"] = Value::Null;
            });
            let (acc, mid, unread, modify) = (m["account"].as_i64().unwrap_or(0), m["id"].as_str().unwrap_or("").to_string(), m["unread"] == true, inbox["canModify"] == true);
            let a = app.clone();
            spawn(
                app,
                "mailcard",
                async move {
                    let r = crate::mail::mail_read(acc, mid.clone()).await;
                    // Read here, so read there too.
                    if r.is_ok() && unread && modify {
                        let _ = crate::mail::mail_act(a, acc, mid, "read".into()).await;
                    }
                    r
                },
                |x, r| match r {
                    Ok(r) => {
                        for (k, v) in [("from", r.from), ("subject", r.subject), ("text", r.text)] {
                            if !v.is_empty() {
                                x["open"][k] = json!(v);
                            }
                        }
                    }
                    Err(e) => x["note"] = json!(err(e)),
                },
            );
        }
        "inbox" => put_then(app, "mailcard", |x| {
            x["step"] = json!("inbox");
            x["note"] = Value::Null;
        }),
        "back" => put_then(app, "mailcard", |x| x["step"] = json!("read")),
        "reply" => put_then(app, "mailcard", |x| x["step"] = json!("reply")),
        "draft" => put_then(app, "mailcard", |x| x["draft"] = value),
        "archive" => {
            let a = app.clone();
            spawn(app, "mailcard", async move { crate::mail::mail_act(a, account, id, "archive".into()).await }, |x, r| match r {
                Ok(()) => x["step"] = json!("inbox"),
                Err(e) => x["note"] = json!(err(e)),
            });
        }
        "web" => {
            if let Err(e) = crate::mail::mail_open_message(account, id) {
                put_then(app, "mailcard", |x| x["note"] = json!(err(e)));
            }
        }
        "send" => {
            let text = x["draft"].as_str().unwrap_or("").to_string();
            put_then(app, "mailcard", |x| {
                x["busy"] = json!(true);
                x["note"] = json!(t("Sending…"));
            });
            spawn(app, "mailcard", crate::mail::mail_reply(account, id, text), |x, r| {
                x["busy"] = Value::Null;
                match r {
                    Ok(()) => {
                        x["draft"] = json!("");
                        x["step"] = json!("inbox");
                        x["note"] = json!(t("Sent"));
                    }
                    Err(e) => x["note"] = json!(err(e)),
                }
            });
        }
        "polish" => {
            let text = x["draft"].as_str().unwrap_or("").trim().to_string();
            if text.is_empty() {
                return;
            }
            put_then(app, "mailcard", |x| {
                x["busy"] = json!(true);
                x["note"] = json!(t("Polishing…"));
            });
            spawn(app, "mailcard", crate::mail::mail_polish(text), |x, r| {
                x["busy"] = Value::Null;
                match r {
                    Ok(p) => {
                        x["draft"] = json!(p);
                        x["note"] = Value::Null;
                    }
                    Err(e) => x["note"] = json!(err(e)),
                }
            });
        }
        "connect" => on_act(app, Act::Go("accounts")),
        "refresh" => {
            let a = app.clone();
            spawn(app, "mailcard", crate::mail::mail_refresh(a), |x, l| x["inboxes"] = serde_json::to_value(l).unwrap_or_default());
        }
        _ => {}
    }
}
