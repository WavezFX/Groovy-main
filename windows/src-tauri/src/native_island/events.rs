// Rust UI stage 6, item 2 (docs/plan/RUST_UI_MIGRATION.md section 11): the events
// that woke the web island with the native island on, handled natively. A reminder
// that comes due, « look at the screen? », a new mail and an agent's notification are
// sheets under the pill (sheet::ask); the shortcuts, the tray's "open" and the
// island's own "open this view" go to the native home, chat, Settings or sheet.
// island_sleep::held_native drops what is taken here, so the web island never shows
// it twice. What has no native view yet (Groovy on the desktop) still
// wakes the web island, as before. Pure parts first (tested on Linux), then the glue.

#![cfg_attr(not(windows), allow(dead_code))]

use serde_json::Value;

/// The events handled here instead of waking the web island.
pub const TAKEN: &[&str] = &["mail-notification", "open-wardrobe", "reminder", "screen-look-ask", "shortcut", "tray", "island-open-view", "voice-call-start", "voice-wake"];

/// What « Hey Groovy »'s wake does (island/voice.ts's woken, command and heard).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    /// Nothing came after the wake phrase.
    Cancelled,
    /// The wake alone: the chat opens and he listens for the question.
    Listen,
    /// A conversation starts (a call), with what was said as its first turn when there is some.
    Call,
    /// A call is on: what was said is its next turn.
    InCall,
    /// One question, asked as a typed one; the answer read aloud when that is on.
    Ask,
}

/// voice.ts's woken: `text` heard after the wake phrase, the call-on-wake setting, a call on.
pub fn wake_does(cancelled: bool, text: bool, call_on_wake: bool, in_call: bool) -> Wake {
    match (cancelled, text, in_call) {
        (true, ..) => Wake::Cancelled,
        (_, true, true) => Wake::InCall,
        // wakeStartsCall, and command()'s "a call starts when calls are what the wake does".
        _ if call_on_wake && !in_call => Wake::Call,
        (_, true, _) => Wake::Ask,
        _ => Wake::Listen,
    }
}

/// Where a shortcut, the tray's item or an "open this view" goes natively; None: the web island.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goes {
    /// The home opens (or closes, when open); a waiting card comes back first.
    Home,
    Chat,
    /// A waiting permission or question comes back, or Groovy says there is none.
    Alert,
    Terminal,
    Mute,
    PasteAgain,
    Settings(&'static str),
    Quick,
    Circle,
    /// Groovy on the desktop: out, or home (stage 6: native, buddy/).
    Desktop,
    /// Dropped: nothing to do natively (a pill to cycle exists only on the web island).
    Nothing,
}

/// island/shortcuts.ts's runGlobalShortcut, natively. None: still the web island's.
pub fn shortcut(action: &str) -> Option<Goes> {
    Some(match action {
        "toggleIsland" => Goes::Home,
        "openChat" => Goes::Chat,
        "goToAlert" => Goes::Alert,
        "jumpToTerminal" => Goes::Terminal,
        "muteToggle" => Goes::Mute,
        "pasteDictation" => Goes::PasteAgain,
        "openSettings" => Goes::Settings("island"),
        "circleAsk" => Goes::Circle,
        "desktopToggle" => Goes::Desktop,
        // The native pill's minis are clicked, not cycled.
        "nextPill" | "prevPill" => Goes::Nothing,
        _ => return None,
    })
}

/// main.ts's "tray" handler. None: the web island (the recap).
pub fn tray(what: &str) -> Option<Goes> {
    Some(match what {
        "open" => Goes::Home,
        "settings" => Goes::Quick,
        "wardrobe" => Goes::Settings("wardrobe"),
        // Stage 6: the weekly recap is a native page too.
        "recap" => Goes::Settings("recap"),
        _ => return None,
    })
}

/// island/shortcuts.ts's openFromNative ("island-open-view"). None: the web island.
pub fn open_view(what: &str) -> Option<Goes> {
    Some(match what {
        "home" => Goes::Home,
        // Stage 6: the full cards are native pages (settings/cards.rs).
        "overview" => Goes::Settings("overview"),
        "music" => Goes::Settings("spotify"),
        "mail" => Goes::Settings("mailcard"),
        "discord" => Goes::Settings("discord"),
        "creative" => Goes::Settings("creative"),
        "recap" => Goes::Settings("recap"),
        "prompt" => Goes::Chat,
        "settings" => Goes::Quick,
        "system" => Goes::Settings("system"),
        "reminders" => Goes::Settings("reminders"),
        "clipboard" => Goes::Settings("clipboard"),
        "desktop" => Goes::Desktop,
        _ => return None,
    })
}

/// recap/summary.ts's shouldAutoShow: Monday from 8 am (local), once a week. The week's
/// key (its Monday, YYYY-MM-DD) when the recap should open by itself, or None.
/// `now` is UTC seconds, `offset` local time minus UTC (s).
pub fn recap_week(now: i64, offset: i64, last_shown: &str) -> Option<String> {
    let local = now + offset;
    let days = local.div_euclid(86_400);
    // 1 January 1970 was a Thursday: 0 is Sunday, 1 Monday.
    let monday = (days + 4).rem_euclid(7) == 1;
    let hour = local.rem_euclid(86_400) / 3600;
    if !monday || hour < 8 {
        return None;
    }
    let (y, m, d) = crate::native_island::settings::cards::civil(days);
    let week = format!("{y}-{m:02}-{d:02}");
    (week != last_shown).then_some(week)
}

/// core/tiles.ts's isMailNotification: from one of the mail apps chosen, or a known one.
pub fn is_mail(app: &str, mail_apps: &[String]) -> bool {
    let a = app.to_lowercase();
    if !mail_apps.is_empty() {
        return mail_apps.iter().any(|m| a.contains(&m.to_lowercase()));
    }
    ["mail", "outlook", "thunderbird", "gmail", "proton", "spark"].iter().any(|m| a.contains(m))
}

/// The mail apps chosen in My island (settings.islandTiles.mailApps).
pub fn mail_apps(tiles: &Value) -> Vec<String> {
    tiles["mailApps"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

/// The folder a session runs in, for the card's name (its last part).
pub fn folder(cwd: &str) -> &str {
    cwd.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or("")
}

/// What a task card's who line says after the agent's name (the web task card's state).
pub fn state_words(state: &str) -> &'static str {
    use crate::i18n::n_;
    match state {
        "approval" => n_("needs permission"),
        "question" => n_("is asking"),
        "error" => n_("Error"),
        "finished" => n_("Done"),
        _ => n_("Working…"),
    }
}

#[cfg(windows)]
pub use os::{open_terminal, start, task_card};

#[cfg(windows)]
mod os {
    use std::sync::atomic::{AtomicBool, Ordering};

    use tauri::{AppHandle, Listener, Manager};

    use super::*;
    use crate::i18n::t;
    use crate::native_island::draw::Rgba;
    use crate::native_island::sheet::{self, view};

    const YELLOW: Rgba = Rgba::rgb8(0xff, 0xd6, 0x0a, 1.0);
    const BLUE: Rgba = Rgba::rgb8(0x3b, 0x9e, 0xff, 1.0);

    fn main(app: &AppHandle, f: impl FnOnce(&AppHandle) + Send + 'static) {
        let a = app.clone();
        let _ = app.run_on_main_thread(move || f(&a));
    }

    /// Not handled here after all: the web island wakes for it, as before.
    fn to_web(app: &AppHandle, event: &str, payload: &str) {
        crate::log::line(format!("native events: {event} goes to the web island"));
        crate::island_sleep::keep_for_wake(event, payload);
        crate::island_sleep::wake_up(app, event);
    }

    /// The Monday recap opens by itself (recap.ts's check): at start, when an agent
    /// starts work (recap.rs's recap-check), never while paused or a card waits.
    pub fn recap_check(app: &AppHandle) {
        let prefs = crate::recap::recap_prefs(app.state());
        let off = crate::native_island::settings::cards_os::local_offset();
        let Some(week) = super::recap_week(crate::db::now(), off, &prefs.last_shown_week) else { return };
        if !prefs.enabled || crate::integrations::PAUSED.load(Ordering::Relaxed) {
            return;
        }
        let a = app.clone();
        let _ = std::thread::Builder::new().name("groovy-recap-show".into()).spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            main(&a, move |a| {
                let waiting = crate::native_island::win::all_tasks().iter().any(|t| t.state == "approval" || t.state == "question");
                if waiting || crate::native_island::web_open() {
                    return;
                }
                if crate::native_island::settings::open(a, Some("recap")) {
                    crate::recap::recap_mark_shown(a.state(), week.clone());
                    crate::log::line(format!("native events: the Monday recap opened by itself (week of {week})"));
                }
            });
        });
    }

    pub fn start(app: &AppHandle) {
        static ONCE: AtomicBool = AtomicBool::new(false);
        if ONCE.swap(true, Ordering::SeqCst) {
            return;
        }
        // The Monday recap: an agent starting work, and the start (greeting over).
        let a = app.clone();
        app.listen_any("recap-check", move |_| {
            if crate::native_island::active() && !crate::native_island::web_open() {
                recap_check(&a);
            }
        });
        let a = app.clone();
        let _ = std::thread::Builder::new().name("groovy-recap-start".into()).spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(6));
            recap_check(&a);
        });
        for ev in TAKEN {
            let a = app.clone();
            app.listen_any(*ev, move |event| {
                // Only while the native island stands in (the web island has its own handlers).
                if !crate::native_island::active() || crate::native_island::web_open() {
                    return;
                }
                let payload = event.payload().to_string();
                main(&a, move |a| on_event(a, ev, &payload));
            });
        }
    }

    fn on_event(app: &AppHandle, ev: &str, payload: &str) {
        let v: Value = serde_json::from_str(payload).unwrap_or(Value::Null);
        let word = v.as_str().unwrap_or_default();
        let goes = match ev {
            "shortcut" => shortcut(word),
            "tray" => tray(word),
            "island-open-view" => open_view(word),
            "open-wardrobe" => Some(Goes::Settings("wardrobe")),
            "reminder" => return reminder(app, v, 0),
            "screen-look-ask" => return look_ask(app, v["id"].as_u64().unwrap_or(0)),
            "mail-notification" => return mail(app, &v),
            "voice-call-start" => return call_start(app, payload),
            "voice-wake" => return wake(app, &v, payload),
            _ => None,
        };
        match goes {
            Some(g) => {
                crate::log::line(format!("native events: {ev} {word} → {g:?}"));
                go(app, g);
            }
            None => to_web(app, ev, payload),
        }
    }

    pub(super) fn go(app: &AppHandle, g: Goes) {
        use crate::native_island::{chat, home, settings};
        match g {
            Goes::Home => {
                if home::is_open() {
                    home::close();
                } else if !sheet::reopen(app) {
                    chat::close();
                    home::show(app);
                }
            }
            Goes::Chat => {
                home::close();
                if !crate::native_island::chat_here(app) {
                    crate::log::line("native events: the chat could not open");
                }
            }
            Goes::Alert => {
                if !sheet::reopen(app) {
                    // Nothing is waiting: Groovy says so, as the web island's error sound.
                    crate::log::line("native events: nothing is waiting");
                }
            }
            Goes::Terminal => {
                // The task most in need of the user (the web island's focused task).
                if let Some(t) = crate::native_island::win::first_task() {
                    open_terminal(&t);
                }
            }
            Goes::Mute => {
                let shared = app.state::<crate::Shared>();
                let mut next = shared.settings.lock().unwrap().clone();
                next.sound_enabled = !next.sound_enabled;
                crate::native_island::home::win::set_muted(!next.sound_enabled);
                crate::save_settings(app.clone(), shared, next);
            }
            Goes::PasteAgain => {
                let flow = app.state::<std::sync::Arc<crate::flow::Flow>>();
                crate::flow::live_action(app.clone(), flow, "pasteAgain".into(), None);
            }
            Goes::Settings(page) => {
                if !settings::open(app, Some(page)) {
                    crate::show_hub(app, Some(page));
                }
            }
            Goes::Quick => {
                let spot = crate::island::native_spot(app);
                let opened = spot.is_some_and(|((cx, cy), _, k)| {
                    let k = k as f32;
                    settings::quick(app, ((cx as f32 - settings::view::QW * k / 2.0) as i32, (cy as f32 + 30.0 * k) as i32), k)
                });
                if !opened {
                    settings::open(app, Some("island"));
                }
            }
            Goes::Circle => {
                let a = app.clone();
                tauri::async_runtime::spawn(async move {
                    match crate::screen::screen_circle(a.clone()).await {
                        // The picture waits for the next question: the chat opens for it.
                        Ok(_) => main(&a, |a| go(a, Goes::Chat)),
                        Err(e) => crate::log::line(format!("native events: circle and ask: {e}")),
                    }
                });
            }
            Goes::Desktop => crate::native_island::buddy::glue::toggle(app),
            Goes::Nothing => {}
        }
    }

    /// « Hey Groovy »'s wake (okgroovy's to_island), natively: the chat listening, a question
    /// asked and its answer read aloud, or a call (instant voice still runs in the web island).
    fn wake(app: &AppHandle, v: &Value, payload: &str) {
        let s = app.state::<crate::Shared>().settings.lock().unwrap().clone();
        let in_call = crate::native_island::call::engine::mode().is_some();
        let text = v["text"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
        let does = wake_does(v["cancelled"] == true, text.is_some(), s.voice_call, in_call);
        crate::log::line(format!("native events: « Hey Groovy » → {does:?}"));
        use crate::native_island::{call::engine, chat, home};
        match does {
            Wake::Cancelled => {}
            Wake::InCall => engine::heard(text.unwrap_or_default()),
            Wake::Call => {
                home::close();
                if !chat::is_open() && !crate::native_island::chat_here(app) {
                    return to_web(app, "voice-wake", payload);
                }
                chat::start_call(app);
                if let Some(t) = text {
                    engine::heard(t);
                }
            }
            Wake::Listen | Wake::Ask => {
                home::close();
                if !chat::is_open() && !crate::native_island::chat_here(app) {
                    return to_web(app, "voice-wake", payload);
                }
                let Some(question) = text else {
                    crate::native_island::sound::play(app, "peek");
                    return;
                };
                let a = app.clone();
                let speak = s.voice_speak;
                let _ = std::thread::Builder::new().name("groovy-native-wake".into()).spawn(move || {
                    // Music, the time, opening things: at once without the AI (voice.ts's answer).
                    let reply = match crate::calls::voice_basic(a.clone(), question.clone()) {
                        Some(basic) => {
                            chat::basic_turn(&a, question, basic.clone());
                            Ok(basic)
                        }
                        None => chat::spoken_turn(&a, question),
                    };
                    match reply {
                        Ok(r) if speak => engine::say_answer(&a, &r),
                        Ok(_) => {}
                        Err(e) => crate::log::line(format!("native events: « Hey Groovy »'s question: {e}")),
                    }
                });
            }
        }
    }

    /// « Hey Groovy, let's talk »: the native chat and its call (instant voice too).
    fn call_start(app: &AppHandle, payload: &str) {
        crate::native_island::home::close();
        if !crate::native_island::chat::is_open() && !crate::native_island::chat_here(app) {
            return to_web(app, "voice-call-start", payload);
        }
        crate::log::line("native events: the wake word's call starts natively");
        crate::native_island::chat::start_call(app);
    }

    pub fn open_terminal(t: &crate::native_island::tasks::Task) {
        if t.id == "integration_claude_desktop" {
            crate::open_claude_desktop();
        } else {
            let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
            crate::open_session(some(&t.session), some(&t.cwd));
        }
    }

    /// island.ts's showReminder: Done or In 10 min (breaks.ts's snoozeReminder); never on top of
    /// a card that waits for an answer, or a call: it waits a minute, as the web's does.
    fn reminder(app: &AppHandle, task: Value, tries: u32) {
        let (Some(id), Some(text)) = (task["id"].as_i64(), task["text"].as_str().map(str::to_string)) else { return };
        let busy = crate::calls::active();
        let buttons = [(t("Done"), true), (t("In 10 min"), false)];
        let sheet = view::ask(YELLOW, &t("Reminder"), "", &text, &buttons);
        let shown = !busy
            && sheet::ask(
                app,
                sheet,
                60,
                Box::new(move |_, answer| match answer {
                    Some(0) => {
                        let _ = crate::tasks::task_set_done(id, true);
                        crate::log::line("native events: reminder done");
                    }
                    Some(1) => {
                        let _ = crate::tasks::task_set_done(id, true);
                        let _ = crate::tasks::task_add(text, Some(crate::db::now() + 10 * 60));
                        crate::log::line("native events: reminder in 10 min");
                    }
                    _ => {}
                }),
            );
        if shown {
            crate::log::line("native events: reminder shown");
            crate::native_island::sound::play(app, "question");
            return;
        }
        if tries < 30 {
            let a = app.clone();
            let _ = std::thread::Builder::new().name("groovy-reminder-wait".into()).spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(60));
                main(&a, move |a| reminder(a, task, tries + 1));
            });
        }
    }

    /// screenlook.ts's chip: « Look at your screen? » Allow / Not now; screen.rs waits 20 s.
    fn look_ask(app: &AppHandle, id: u64) {
        let buttons = [(t("Not now"), false), (t("Allow"), true)];
        let sheet = view::ask(BLUE, "", "", &t("Look at your screen?"), &buttons);
        let shown = sheet::ask(
            app,
            sheet,
            20,
            Box::new(move |_, answer| {
                let allow = answer == Some(1);
                crate::log::line(format!("native events: look at the screen: {}", if allow { "allowed" } else { "not now" }));
                crate::screen::screen_look_answer(id, allow);
            }),
        );
        if !shown {
            crate::screen::screen_look_answer(id, false);
        } else {
            crate::log::line("native events: look at the screen? shown");
        }
    }

    /// main.ts's mail pop-up: only with a Mail tile, from a mail app chosen there.
    fn mail(app: &AppHandle, n: &Value) {
        let tiles = app.state::<crate::Shared>().settings.lock().unwrap().island_tiles.clone();
        if !crate::island_tiles::has_mail_tile(&tiles) || !is_mail(n["app"].as_str().unwrap_or(""), &mail_apps(&tiles)) {
            return;
        }
        let who = n["title"].as_str().unwrap_or("").to_string();
        let body = n["body"].as_str().unwrap_or("").to_string();
        let sheet = view::ask(BLUE, &who, "", if body.is_empty() { n["app"].as_str().unwrap_or("") } else { &body }, &[]);
        if sheet::ask(app, sheet, 8, Box::new(|_, _| {})) {
            crate::log::line("native events: a mail shown");
        }
    }

    /// An agent's Notification (it asks for the user): its card, as a task mini's click shows it.
    pub fn task_card(app: &AppHandle, t: &crate::native_island::tasks::Task) -> bool {
        let name = view::agent_name(&t.id, folder(&t.cwd));
        let body = t.line.clone();
        let task = t.clone();
        let sheet = view::ask(t.color, &name, &crate::i18n::t(state_words(t.state)), &body, &[(crate::i18n::t("Open terminal"), true)]);
        let shown = sheet::ask(
            app,
            sheet,
            if t.state == "question" { 60 } else { 12 },
            Box::new(move |_, answer| {
                if answer == Some(0) {
                    crate::log::line(format!("native events: open terminal for {}", task.id));
                    open_terminal(&task);
                }
            }),
        );
        if shown {
            crate::log::line(format!("native events: task card for {} ({})", t.id, t.state));
        }
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recap_opens_on_monday_from_eight_once_a_week() {
        // Monday 5 January 2026, 09:00 UTC; London (offset 0).
        let mon9 = 1_767_603_600;
        assert_eq!(recap_week(mon9, 0, ""), Some("2026-01-05".into()));
        assert_eq!(recap_week(mon9, 0, "2026-01-05"), None, "shown this week already");
        assert_eq!(recap_week(mon9 - 2 * 3600, 0, ""), None, "07:00 is too early");
        assert_eq!(recap_week(mon9 + 86_400, 0, ""), None, "Tuesday");
        // 09:00 UTC is still Sunday evening in Los Angeles (−8 h).
        assert_eq!(recap_week(mon9, -8 * 3600, ""), None);
    }

    #[test]
    fn shortcuts_and_views_go_where_the_web_sent_them() {
        assert_eq!(shortcut("toggleIsland"), Some(Goes::Home));
        assert_eq!(shortcut("openChat"), Some(Goes::Chat));
        assert_eq!(shortcut("goToAlert"), Some(Goes::Alert));
        assert_eq!(shortcut("openSettings"), Some(Goes::Settings("island")));
        assert_eq!(shortcut("desktopToggle"), Some(Goes::Desktop), "Groovy on the desktop is native (stage 6)");
        // Every ported action is native.
        for a in crate::shortcuts::ACTIONS.iter().filter(|a| a.ported && a.id != "wardrobeToggle") {
            assert!(shortcut(a.id).is_some(), "{}", a.id);
        }
        assert_eq!(tray("open"), Some(Goes::Home));
        assert_eq!(tray("recap"), Some(Goes::Settings("recap")));
        assert_eq!(open_view("prompt"), Some(Goes::Chat));
        assert_eq!(open_view("system"), Some(Goes::Settings("system")));
        assert_eq!(open_view("music"), Some(Goes::Settings("spotify")));
        assert_eq!(open_view("mail"), Some(Goes::Settings("mailcard")));
        // Every card the native island can be asked to open is a native page now.
        let web = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../src/island/shortcuts.ts")).unwrap();
        let cards = web.split("NATIVE_OPENS_CARDS = [").nth(1).and_then(|r| r.split(']').next()).unwrap();
        for c in cards.split(',').map(|c| c.trim().trim_matches('"')).filter(|c| !c.is_empty()) {
            assert!(matches!(open_view(c), Some(Goes::Settings(_))), "{c}");
        }
        assert_eq!(open_view("desktop"), Some(Goes::Desktop));
        assert!(TAKEN.iter().all(|e| crate::island_sleep::NATIVE_OPENERS.contains(e)));
        // « Hey Groovy »: voice.ts's woken.
        assert_eq!(wake_does(true, false, true, false), Wake::Cancelled);
        assert_eq!(wake_does(false, false, false, false), Wake::Listen);
        assert_eq!(wake_does(false, true, false, false), Wake::Ask);
        assert_eq!(wake_does(false, false, true, false), Wake::Call, "calls on wake: a bare wake starts one");
        assert_eq!(wake_does(false, true, true, false), Wake::Call, "and the words are its first turn");
        assert_eq!(wake_does(false, true, false, true), Wake::InCall);
        assert_eq!(wake_does(false, false, true, true), Wake::Listen);
    }

    #[test]
    fn mail_pops_up_from_mail_apps_only() {
        assert!(is_mail("Outlook (new)", &[]));
        assert!(!is_mail("Slack", &[]));
        assert!(is_mail("Thunderbird", &["thunder".into()]));
        assert!(!is_mail("Outlook", &["Thunderbird".into()]));
        assert_eq!(mail_apps(&serde_json::json!({ "mailApps": ["Outlook"] })), ["Outlook"]);
        assert_eq!(folder("C:\\Users\\me\\groovy\\"), "groovy");
        assert_eq!(folder("/home/me/proj"), "proj");
        assert_eq!(state_words("question"), "is asking");
    }
}
