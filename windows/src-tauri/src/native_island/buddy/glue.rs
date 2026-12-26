// Groovy on the desktop, native (Windows): what joins his window (win.rs),
// his life cycle (logic.rs) and desktop.rs, which still owns where he is,
// his flights, the drag, the click-through poll and his saved spot.
//
// The island page used to tell his page what to show (desktop-mochi-state);
// with the native island it is Rust's own state: the agents' most urgent task
// (the pill's tasks), the look and its growth, Pause, music playing. His page's
// events (desktop-visible, -cursor, -point) come here through desktop::to_page.

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Listener, Manager};

use super::logic::{Cmd, Controller};
use super::win::{self, Input, Snapshot};

static CTL: Mutex<Controller> = Mutex::new(Controller::new());
/// An approval or a question is waiting (read on the main thread, used from any).
static ALERT: AtomicBool = AtomicBool::new(false);
/// Three pokes: dizzy until then.
static DIZZY_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);

fn main(app: &AppHandle, f: impl FnOnce(&AppHandle) + Send + 'static) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || f(&a));
}

/// The same, but always later: from his window's own input (mid-frame, on the main
/// thread) run_on_main_thread would run `f` at once, while his state is borrowed
/// (build 51877882072: three pokes said dizzy, and he never showed it).
fn queued(app: &AppHandle, f: impl FnOnce(&AppHandle) + Send + 'static) {
    let a = app.clone();
    let _ = std::thread::Builder::new().name("groovy-desktop-queue".into()).spawn(move || main(&a, f));
}

/// His window, made on the main thread (desktop.rs asks from its own threads).
pub fn create(app: &AppHandle) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        let _ = tx.send(make(&a));
    });
    rx.recv_timeout(Duration::from_secs(3)).unwrap_or(false)
}

fn make(app: &AppHandle) -> bool {
    use crate::i18n::{n_, t};
    let item = |id: &str, label: &str| (id.to_string(), t(label));
    let menu = vec![
        item("ctx-open", n_("Open Groovy")),
        item("ctx-settings", n_("Settings…")),
        (String::new(), String::new()),
        item("ctx-wardrobe", n_("Wardrobe…")),
        item("ctx-studio", n_("Coding Studio")),
    ];
    let handle = app.clone();
    let cfg = win::Config {
        menu,
        resting: || crate::gamemode::active() || crate::platform::fullscreen_busy() || crate::glass::battery_saver(),
        on_input: Rc::new(move |i| on_input(&handle, i)),
    };
    if !win::create(cfg) {
        return false;
    }
    refresh(app);
    true
}

pub fn destroy(app: &AppHandle) {
    main(app, |_| win::destroy());
}

/// An event desktop.rs sent his page.
pub fn event(app: &AppHandle, name: &'static str, v: serde_json::Value) {
    main(app, move |a| match name {
        "desktop-visible" => {
            let on = v.as_bool().unwrap_or(false);
            if on {
                refresh(a);
            }
            win::set_visible(on);
        }
        "desktop-cursor" => {
            let (x, y) = (v["x"].as_f64().unwrap_or(0.0) as f32, v["y"].as_f64().unwrap_or(0.0) as f32);
            win::cursor(x, y);
        }
        "desktop-point" => win::point(v.get("x").map(|x| (x.as_f64().unwrap_or(0.0) as f32, v["y"].as_f64().unwrap_or(0.0) as f32))),
        _ => {}
    });
}

fn on_input(app: &AppHandle, i: Input) {
    // Never back into his window from here: it may be mid-frame.
    match i {
        Input::Dizzy => {
            crate::log::line("desktop Groovy: three pokes, dizzy".to_string());
            *DIZZY_UNTIL.lock().unwrap() = Some(Instant::now() + Duration::from_millis(3300));
            crate::native_island::sound::play(app, "dizzy");
            queued(app, refresh);
            let a = app.clone();
            let _ = std::thread::Builder::new().name("groovy-desktop-dizzy".into()).spawn(move || {
                std::thread::sleep(Duration::from_millis(3350));
                main(&a, |a| {
                    refresh(a);
                    win::emote("happy", 1.8);
                });
            });
        }
        Input::Home => {
            let cmds = CTL.lock().unwrap().fly_home();
            run(app, cmds);
        }
        Input::DragBegin => {
            let a = app.clone();
            tauri::async_runtime::spawn(async move {
                crate::desktop::desktop_mochi_drag_begin(a).await;
            });
        }
        Input::Asleep(on) => {
            let a = app.clone();
            tauri::async_runtime::spawn(async move {
                let d = a.state::<std::sync::Arc<crate::desktop::Desktop>>();
                crate::desktop::desktop_mochi_set_asleep(a.clone(), d, on);
            });
        }
        Input::Menu(id) => {
            let a = app.clone();
            queued(app, move |_| crate::on_context_menu(&a, &id));
        }
        Input::Sound(name) => crate::native_island::sound::play(app, name),
    }
}

/// The desktop shortcut (and "open this view: desktop"): out, or home.
pub fn toggle(app: &AppHandle) {
    let alert = ALERT.load(Ordering::SeqCst);
    let cmds = CTL.lock().unwrap().toggle(alert);
    crate::log::line(format!("desktop Groovy: shortcut ({} step(s))", cmds.len()));
    run(app, cmds);
}

/// Runs the controller's commands in order, on the async pool (flights wait).
fn run(app: &AppHandle, cmds: Vec<Cmd>) {
    if cmds.is_empty() {
        return;
    }
    let a = app.clone();
    tauri::async_runtime::spawn(async move { exec(a, cmds).await });
}

fn exec(app: AppHandle, cmds: Vec<Cmd>) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
    Box::pin(async move {
        for c in cmds {
            let alert = || ALERT.load(Ordering::SeqCst);
            match c {
                Cmd::FlyOut(anywhere) => {
                    let landed = crate::desktop::desktop_mochi_fly_out(app.clone(), Some(anywhere)).await;
                    let next = CTL.lock().unwrap().flown_out(landed, alert());
                    exec(app.clone(), next).await;
                }
                Cmd::FlyHome => {
                    crate::desktop::desktop_mochi_fly_home(app.clone(), true).await;
                }
                Cmd::FlyToAlert => {
                    crate::desktop::desktop_mochi_fly_home(app.clone(), false).await;
                    let next = CTL.lock().unwrap().flown_to_alert(alert());
                    exec(app.clone(), next).await;
                }
                Cmd::Away(away) => crate::log::line(format!("desktop Groovy: {}", if away { "out on the desktop" } else { "home in the island" })),
                Cmd::Emote(name, d) => main(&app, move |_| win::emote(name, d)),
                Cmd::Play(name) => crate::native_island::sound::play(&app, name),
                Cmd::RevealIsland => main(&app, |_| crate::native_island::win::set_away(false)),
                Cmd::Later(ms, w) => {
                    let a = app.clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(ms)).await;
                        let next = CTL.lock().unwrap().wake(w, ALERT.load(Ordering::SeqCst));
                        exec(a, next).await;
                    });
                }
            }
        }
    })
}

/// What he shows, from Rust's own state. Main thread (the pill's tasks live there).
fn refresh(app: &AppHandle) {
    let tasks = crate::native_island::win::all_tasks();
    let alert = tasks.iter().any(|t| t.state == "approval" || t.state == "question");
    ALERT.store(alert, Ordering::SeqCst);
    let dizzy = DIZZY_UNTIL.lock().unwrap().is_some_and(|t| Instant::now() < t);
    let state = if dizzy { "dizzy" } else { tasks.first().map_or("idle", |t| t.state) };
    let s = app.state::<crate::Shared>().settings.lock().unwrap().clone();
    let mut look = s.groovy_look.clone();
    let mut stage = s.growths.get(&look).and_then(|g| g.get("reached")).and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    // What he wears and his colours: the wardrobe's (island/desktop.ts dressed()).
    let mut appearance = s.wardrobe["appearance"].clone();
    if let Some((l, st, a)) = CI_DRESS.lock().unwrap().clone() {
        look = l;
        stage = st;
        appearance = a;
    }
    let layers: Vec<String> = appearance["layers"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let worn = super::outfits::combine(&layers);
    let appearance = super::engine::Appearance::from_json(&appearance);
    let paused = crate::integrations::PAUSED.load(Ordering::Relaxed);
    let music = crate::spotify::playing().unwrap_or(false) || crate::music::playing();
    let dancing = music && matches!(state, "idle" | "finished");
    let cmds = {
        let mut c = CTL.lock().unwrap();
        let mut v = c.update_alert(alert);
        v.extend(c.update_state(state));
        v
    };
    run(app, cmds);
    win::snapshot(Snapshot { state: state.to_string(), look, stage, paused, dancing, worn, appearance });
}

/// The CI tour's dressing (look, stage, the wardrobe's appearance with its layers), over the
/// saved one without saving anything; None goes back to the saved one.
static CI_DRESS: Mutex<Option<(String, u32, serde_json::Value)>> = Mutex::new(None);

pub fn ci_dress(app: &AppHandle, dress: Option<(String, u32, serde_json::Value)>) {
    *CI_DRESS.lock().unwrap() = dress;
    main(app, refresh);
}

/// From the native island's start: his state follows the agents and the settings,
/// and if he lived on the desktop when Groovy last quit, he flies back out.
pub fn start(app: &AppHandle) {
    for ev in ["hook", "settings-changed"] {
        let a = app.clone();
        app.listen_any(ev, move |_| {
            if win::exists() {
                main(&a, refresh);
            }
        });
    }
    // Dropped back on the island (desktop.rs's finish_drop): home.
    let a = app.clone();
    app.listen_any("desktop-mochi-dropped", move |e| {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(e.payload()) else { return };
        let cmds = {
            let mut c = CTL.lock().unwrap();
            match (v["from"].as_str(), v["home"].as_bool()) {
                (Some("desktop"), Some(true)) => c.fly_home(),
                _ => vec![],
            }
        };
        run(&a, cmds);
    });
    let on_desktop = app.state::<crate::Shared>().settings.lock().unwrap().desktop_mochi.on_desktop;
    if on_desktop {
        let a = app.clone();
        let _ = std::thread::Builder::new().name("groovy-desktop-launch".into()).spawn(move || {
            // After the launch greeting, as the web island's launch().
            std::thread::sleep(Duration::from_secs(3));
            let cmds = {
                let mut c = CTL.lock().unwrap();
                c.enabled = true;
                c.launch(false, ALERT.load(Ordering::SeqCst))
            };
            run(&a, cmds);
        });
    }
}
