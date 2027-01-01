// The native island (Rust UI stage 1, docs/plan/RUST_UI_MIGRATION.md): Settings
// → Island → "Native island (preview)", off by default; `--native-island`
// turns it on for one run.
//
// The folded pill is drawn without WebView2: a layered Win32 window and a
// small software rasteriser (draw.rs), Groovy's face and his little Groovys
// alive by the web island's own rules (life.rs), task minis from the agents'
// hook events (tasks.rs). An idle Groovy is groovy.exe alone. The web island
// is the "awake" island of island_sleep.rs: opening the pill builds it
// (WebView2 loads only then); when its page asks to sleep it is destroyed and
// the pill comes back (`Handoff`). Events that ask for the user open it the
// same way, and are delivered once its page has drawn.

pub mod buddy;
pub mod call;
pub mod chat;
pub mod draw;
pub mod events;
pub mod home;
pub mod life;
pub mod settings;
pub mod sheet;
pub mod sound;
pub mod tasks;
pub mod voiceask;
#[cfg(windows)]
pub mod win;

use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(windows)]
use std::sync::Mutex;
#[cfg(windows)]
use std::time::Instant;

use tauri::AppHandle;

/// The switch on Groovy's command line (one run, whatever the setting says).
pub const FLAG: &str = "--native-island";

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Asked for: the setting, or the flag on the command line (Windows only; elsewhere the web island stays).
pub fn requested(app: &AppHandle) -> bool {
    use tauri::Manager;
    let setting = app.try_state::<crate::Shared>().is_some_and(|s| s.settings.lock().unwrap().native_island);
    wanted(setting, std::env::args())
}

fn wanted(setting: bool, mut args: impl Iterator<Item = String>) -> bool {
    // The Studio edition has no web UI of its own: its island is always the native one.
    cfg!(windows) && (setting || cfg!(feature = "studio") || args.any(|a| a == FLAG))
}

/// The native pill stands in for the island (it started).
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

/// For the web island's page: the native pill stands in while it is folded, so it hands back soon after folding.
#[tauri::command]
pub fn native_island_active() -> bool {
    active()
}

// ── The handoff between the native pill and the web island ──────────────────
// (Pure; only Windows drives it, the tests run everywhere.)

/// Where the island is: the pill alone, the web island being built (the pill
/// still shows, so nothing blinks), or the web island drawn (the pill hidden).
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Folded,
    Opening,
    Open,
}

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The user opened it (a click, hover, a mini) or an event asks for him.
    Open,
    /// The web island's page reported its shape: it is on screen.
    PageReady,
    /// The web island could not be built.
    Failed,
    /// The web island folded and fell asleep: it goes, the pill comes back.
    Sleep,
}

#[cfg_attr(not(windows), allow(dead_code))]
/// What to do for an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    /// Build the web island (WebView2 loads now).
    Build,
    /// The page drew: hide the pill, deliver what waited.
    HidePill,
    /// Destroy the web island and show the pill.
    ShowPill,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn step(phase: Phase, ev: Event) -> (Phase, Step) {
    match (phase, ev) {
        (Phase::Folded, Event::Open) => (Phase::Opening, Step::Build),
        (Phase::Opening, Event::PageReady) => (Phase::Open, Step::HidePill),
        (Phase::Opening, Event::Failed) => (Phase::Folded, Step::ShowPill),
        (Phase::Opening | Phase::Open, Event::Sleep) => (Phase::Folded, Step::ShowPill),
        // Opening twice builds once; a page that reports again changes nothing.
        (p, _) => (p, Step::Nothing),
    }
}

#[cfg(windows)]
static PHASE: Mutex<Phase> = Mutex::new(Phase::Folded);
#[cfg(windows)]
static OPENING: Mutex<Option<Instant>> = Mutex::new(None);

#[cfg(windows)]
fn advance(ev: Event) -> Step {
    let mut p = PHASE.lock().unwrap();
    let (next, s) = step(*p, ev);
    *p = next;
    s
}

// ── Start ────────────────────────────────────────────────────────────────────

#[cfg(windows)]
fn config(app: &AppHandle) -> win::Config {
    use tauri::Manager;
    let s = app.state::<crate::Shared>().settings.lock().unwrap().clone();
    let item = |id: &str, label: &str| (id.to_string(), crate::i18n::t(label));
    let sep = || (String::new(), String::new());
    let menu = vec![
        item("ctx-open", crate::i18n::n_("Open Groovy")),
        item("ctx-settings", crate::i18n::n_("Settings…")),
        sep(),
        item("ctx-wardrobe", crate::i18n::n_("Wardrobe…")),
        item("ctx-studio", crate::i18n::n_("Coding Studio")),
        sep(),
        item("ctx-pill-home", crate::i18n::n_("Move to top centre")),
        item("ctx-hide-hour", crate::i18n::n_("Hide for 1 hour")),
        item("ctx-hide-call", crate::i18n::n_("Hide until I call Groovy")),
    ];
    let handle = app.clone();
    win::Config {
        look: s.groovy_look.clone(),
        style: s.island_style.clone(),
        open_on_hover: s.open_on_hover,
        minis_tasks: s.island_minis.tasks,
        minis_looks: s.island_minis.looks,
        alive: s.island_minis.alive,
        menu,
        resting: || crate::gamemode::active() || crate::platform::fullscreen_busy() || crate::glass::battery_saver(),
        on_input: Box::new(move |input| on_input(&handle, input)),
    }
}

/// The pill's width follows its minis; the web island opens from the same place.
#[cfg(windows)]
fn place(app: &AppHandle) {
    crate::island::set_folded(draw::folded_w(win::minis()) as f64, draw::PILL_H as f64);
    if let Some((c, area, _)) = crate::island::native_spot(app) {
        win::place(c, area);
    }
}

#[cfg(windows)]
fn on_input(app: &AppHandle, input: win::Input) {
    match input {
        win::Input::Open(why) => open(app, why),
        win::Input::Drag(phase, free) => {
            crate::island::drag(app, phase, free, (0.0, 0.0));
            place(app);
        }
        win::Input::Home => {
            crate::island::pill_home(app);
            place(app);
        }
        win::Input::Menu(id) => {
            crate::on_context_menu(app, &id);
            if id == "ctx-pill-home" {
                place(app);
            }
        }
        win::Input::Minis => place(app),
        // Stage 6: a task mini's card is native (it was the web island's).
        win::Input::Mini(t) => {
            home::close();
            if !events::task_card(app, &t) {
                open(app, "a mini on the native pill");
            }
        }
    }
}

/// Opens the native chat under the pill (the shortcut, the tray, "open this view"). Main thread.
#[cfg(windows)]
pub fn chat_here(app: &AppHandle) -> bool {
    let Some(((cx, cy), area, k)) = crate::island::native_spot(app) else { return false };
    let k = k as f32;
    let (w, h) = ((chat::layout::W * k) as f64, (chat::layout::H * k) as f64);
    let x = (cx - w / 2.0).clamp(area.0, (area.0 + area.2 - w).max(area.0));
    let y = (cy + 24.0 * k as f64).clamp(area.1, (area.1 + area.3 - h).max(area.1));
    chat::open(app, (x.round() as i32, y.round() as i32), k)
}

/// The user opened the island: the web island opens on its usual view (the
/// same as the "toggle the island" shortcut), through island_sleep's queue.
#[cfg(windows)]
fn open(app: &AppHandle, why: &str) {
    crate::log::line(format!("native island: opened by {why}"));
    if chat::is_open() {
        return;
    }
    // A permission card folded away with Esc comes back first (Rust UI stage 4).
    if sheet::reopen(app) {
        return;
    }
    // Stage 2: the home is native; a mini (an agent's task) still opens the web island's card.
    if *PHASE.lock().unwrap() == Phase::Folded && !why.contains("mini") && home::show(app) {
        win::show(false);
        return;
    }
    // Once: a second click while it builds must not close it again.
    if *PHASE.lock().unwrap() == Phase::Folded {
        crate::island_sleep::keep_for_wake("shortcut", "\"toggleIsland\"");
    }
    crate::island_sleep::wake_up(app, why);
}

/// Makes and shows the pill. Main thread (Tauri's setup). False: use the web island.
#[cfg(windows)]
pub fn start(app: &AppHandle) -> bool {
    use tauri::Listener;
    let scale = crate::island::native_spot(app).map_or(1.0, |(_, _, s)| s) as f32;
    if !win::create(config(app), scale) {
        crate::log::line("native island: the window could not be made, using the web island".to_string());
        return false;
    }
    ACTIVE.store(true, Ordering::SeqCst);
    place(app);
    win::show(true);
    let handle = app.clone();
    app.listen_any("settings-changed", move |_| {
        let h = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            // The native home is built from the settings: it folds, the next opening has the new ones.
            if home::is_open() && home::stale(&h) {
                home::close();
                win::show(true);
            }
            win::restyle(&config(&h));
            place(&h);
        });
    });
    // Notices are shown on the pill; they wait in island_sleep's queue for the
    // web island (Held::Hold), where their buttons are.
    let handle = app.clone();
    app.listen_any("island-notice", move |event| {
        let Ok(n) = serde_json::from_str::<serde_json::Value>(event.payload()) else { return };
        let text = n.get("text").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        let tint = n.get("tint").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        let seconds = n.get("seconds").and_then(|v| v.as_u64()).unwrap_or(8);
        if text.is_empty() || crate::island::window(&handle).is_some() {
            return;
        }
        // With its button: a sheet under the pill (stage 4), which answers it itself;
        // without (or if a card holds the place), on the pill as before.
        let payload = event.payload().to_string();
        let h = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            if sheet::notice(&h, &n, &payload) {
                return;
            }
            crate::log::line(format!("native island: notice shown on the pill ({seconds} s)"));
            win::notice(&text, &tint, seconds);
            // Seen in full on the pill: it no longer waits for the web island.
            let _ = std::thread::Builder::new().name("groovy-notice-seen".into()).spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(seconds));
                crate::island_sleep::forget_kept("island-notice", &payload);
            });
        });
    });
    // The agents' work: their minis on the pill (the events also wait for the web island).
    let handle = app.clone();
    app.listen_any("hook", move |event| {
        let Ok(payload) = serde_json::from_str::<serde_json::Value>(event.payload()) else { return };
        // Claude's plan numbers ride on the status line (« Hey Groovy »'s service info).
        voiceask::note_hook(&payload);
        let h = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            if win::hook(&payload) {
                place(&h);
            }
            // Stage 6: an agent's Notification (it asks for the user) is its task card here.
            if payload.get("hook_event_name").and_then(|v| v.as_str()) == Some("Notification") && !web_open() {
                let id = tasks::pill_of(&payload);
                if let Some(t) = win::task(&id) {
                    events::task_card(&h, &t);
                }
            }
        });
    });
    // Approvals, notices with buttons and the drop panel (stage 4).
    sheet::start(app);
    // Stage 6: reminders, « look at the screen? », mail, the shortcuts, the tray.
    events::start(app);
    // Stage 6: Groovy on the desktop is native too (buddy/).
    buddy::glue::start(app);
    crate::log::line(format!("native island: on, {} minis (no WebView2 until it is opened)", win::minis()));
    true
}

#[cfg(not(windows))]
pub fn start(_app: &AppHandle) -> bool {
    false
}

/// Hidden for a while, or back ("Hide for 1 hour", "Hide until I call Groovy").
#[cfg(windows)]
pub fn away(app: &AppHandle, away: bool) {
    if active() {
        let _ = app.run_on_main_thread(move || win::set_away(away));
    }
}

/// Builds the web island (island_sleep's wake). Its events are delivered once
/// its page reports the island's shape (`page_ready`).
#[cfg(windows)]
pub fn open_web(app: &AppHandle, since: Instant) {
    use tauri::Manager;
    // The web island takes over from the native home (an agent asks, a card, the chat).
    let _ = app.run_on_main_thread(|| {
        home::close();
        chat::close();
    });
    // Called for: the island comes back from "Hide until I call Groovy".
    crate::island::come_back(app);
    if advance(Event::Open) != Step::Build {
        if crate::island::window(app).is_some() {
            *OPENING.lock().unwrap() = Some(since);
            page_ready(app);
        }
        return;
    }
    *OPENING.lock().unwrap() = Some(since);
    let Some(conf) = app.config().app.windows.iter().find(|w| w.label == crate::island::WINDOW_LABEL).cloned() else {
        advance(Event::Failed);
        return;
    };
    let app = app.clone();
    crate::log::line("webview: island built (the native island woke the web island)");
    // Built from its own thread, as the Control Centre is (create_hub_window).
    let _ = std::thread::Builder::new().name("groovy-web-island".into()).spawn(move || {
        let built = tauri::WebviewWindowBuilder::from_config(&app, &conf).and_then(|b| b.background_color(crate::ISLAND_BACKGROUND).build());
        match built {
            Ok(win) => {
                let main = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let screen = main.state::<crate::Shared>().settings.lock().unwrap().screen.clone();
                    crate::prepare_island_window(&main, &win, &screen);
                    crate::log::line(format!("native island: web island built ({} native frames so far)", win::frames()));
                });
                // A page that never reports its shape still gets its events.
                std::thread::sleep(std::time::Duration::from_secs(5));
                page_ready(&app);
            }
            Err(e) => {
                crate::log::line(format!("native island: the web island could not be built: {e}"));
                *OPENING.lock().unwrap() = None;
                advance(Event::Failed);
                crate::island_sleep::woke_without_page(&app);
            }
        }
    });
}

/// The web island is on screen (its page drew): its hooks.ts has the agents' events.
#[cfg(windows)]
pub fn web_open() -> bool {
    *PHASE.lock().unwrap() == Phase::Open
}

/// The pill's width changed (its minis): placed again.
#[cfg(windows)]
pub fn replace(app: &AppHandle) {
    place(app);
}

/// The native home folded (the cursor left, Esc, or it opened an app): the pill is back.
#[cfg(windows)]
pub fn folded_back(app: &AppHandle) {
    let h = app.clone();
    let _ = app.run_on_main_thread(move || {
        place(&h);
        win::show(true);
    });
}

/// The native home asks for something that is still web (a grown card, the
/// chat, a call): the web island opens on it, built if it isn't there.
#[cfg(windows)]
pub fn open_web_view(app: &AppHandle, what: &str) {
    use tauri::Emitter;
    crate::log::line(format!("native home: opens the web island's {what}"));
    folded_back(app);
    let payload = serde_json::to_string(what).unwrap_or_default();
    if *PHASE.lock().unwrap() == Phase::Open {
        let _ = app.emit_to(crate::island::WINDOW_LABEL, "island-open-view", what);
        return;
    }
    crate::island_sleep::keep_for_wake("island-open-view", &payload);
    crate::island_sleep::wake_up(app, "the native home");
}

/// The web island's page is drawing: the pill steps aside, what was kept goes now.
#[cfg(windows)]
pub fn page_ready(app: &AppHandle) {
    if advance(Event::PageReady) == Step::HidePill {
        let _ = app.run_on_main_thread(|| {
            win::show(false);
            sheet::close_for_web();
        });
        // A card waiting for an answer goes with it (delivered with what was kept).
        if let Some(asked) = sheet::hand_to_web() {
            crate::island_sleep::keep_for_wake("hook", &asked);
        }
        crate::log::line(format!("native island: web island open, the pill steps aside ({} native frames so far)", win::frames()));
    }
    if let Some(since) = OPENING.lock().unwrap().take() {
        use tauri::Manager;
        app.state::<crate::Shared>().gate.set_active(true);
        crate::island_sleep::woke_native(app, since);
    }
}

#[cfg(not(windows))]
pub fn page_ready(_app: &AppHandle) {}

/// The web island asked to sleep: it is destroyed and the pill shows again.
#[cfg(windows)]
pub fn close_web(app: &AppHandle) {
    use tauri::Manager;
    advance(Event::Sleep);
    app.state::<crate::Shared>().gate.set_active(false);
    if let Some(win) = crate::island::window(app) {
        let _ = win.destroy();
    }
    let h = app.clone();
    let _ = app.run_on_main_thread(move || {
        place(&h);
        win::show(true);
    });
    crate::log::line("native island: web island closed, the pill is back".to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_or_the_flag_switches_it_on_and_only_on_windows() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>().into_iter();
        assert!(!wanted(false, args(&["groovy.exe"])));
        assert!(!wanted(false, args(&["groovy.exe", "--autostart"])));
        assert_eq!(wanted(false, args(&["groovy.exe", "--native-island"])), cfg!(windows));
        assert_eq!(wanted(true, args(&["groovy.exe"])), cfg!(windows));
        assert!(!active(), "off unless started");
    }

    #[test]
    fn the_web_island_is_built_once_and_the_pill_steps_aside_only_once_it_drew() {
        let (p, s) = step(Phase::Folded, Event::Open);
        assert_eq!((p, s), (Phase::Opening, Step::Build));
        // Opened again while it builds (a second click, an event): built once.
        assert_eq!(step(p, Event::Open), (Phase::Opening, Step::Nothing));
        // The pill stays until the page drew, so nothing blinks.
        let (p, s) = step(p, Event::PageReady);
        assert_eq!((p, s), (Phase::Open, Step::HidePill));
        assert_eq!(step(p, Event::PageReady), (Phase::Open, Step::Nothing), "the 5 s fallback after the page reported");
        assert_eq!(step(p, Event::Open), (Phase::Open, Step::Nothing));
        // It folds and sleeps: the web island goes, the pill comes back.
        let (p, s) = step(p, Event::Sleep);
        assert_eq!((p, s), (Phase::Folded, Step::ShowPill));
        assert_eq!(step(p, Event::Sleep), (Phase::Folded, Step::Nothing));
        assert_eq!(step(p, Event::PageReady), (Phase::Folded, Step::Nothing), "a late page report never hides the pill");
        // A web island that could not be built leaves the pill.
        assert_eq!(step(Phase::Opening, Event::Failed), (Phase::Folded, Step::ShowPill));
        assert_eq!(step(Phase::Opening, Event::Sleep), (Phase::Folded, Step::ShowPill));
    }
}
