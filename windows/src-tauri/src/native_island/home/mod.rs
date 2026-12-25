// The native home (Rust UI stage 2, docs/plan/RUST_UI_MIGRATION.md): the
// island's home view — "Up next", the tiles in pages of eight, the page dots
// and the shared capsule tooltip — drawn without WebView2, behind Settings →
// Island → "Native island (preview)". What isn't native yet (the chat, the grown
// cards, calls, Settings) opens the web island on that view.

// The grown cards (Spotify, Mail, This PC…) come next: their rules are here already.
#[allow(dead_code)]
pub mod face;
#[cfg(windows)]
pub mod facts;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod layout;
#[allow(dead_code)]
pub mod model;
#[allow(dead_code)]
pub mod paint;
#[allow(dead_code)]
pub mod a11y;
#[allow(dead_code)]
pub mod card;
#[cfg(windows)]
pub mod win;

#[cfg(windows)]
pub use os::{close, is_open, show, stale};

#[cfg_attr(not(windows), allow(dead_code))]
/// What a tile opens: its own thing (an app, a site, a folder) or its full card, a page of
/// the native Settings (stage 6: System's live meters, Reminders' tasks, settings/cards.rs's
/// Spotify, Mail, Discord, Creative and the overview). Instagram opens the newest chat, as
/// the web tile does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opens {
    Launch(&'static str, String),
    Settings(&'static str),
    Instagram,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn opens(t: &model::Tile) -> Opens {
    use model::Kind::*;
    match t.kind {
        App => Opens::Launch("app", t.target.clone()),
        Site => Opens::Launch("site", t.target.clone()),
        Folder => Opens::Launch("folder", t.target.clone()),
        Service | Agents => Opens::Settings("overview"),
        Instagram => Opens::Instagram,
        Music => Opens::Settings("spotify"),
        Mail => Opens::Settings("mailcard"),
        System => Opens::Settings("system"),
        Reminders => Opens::Settings("reminders"),
        Clipboard => Opens::Settings("clipboard"),
        Discord => Opens::Settings("discord"),
        Creative => Opens::Settings("creative"),
    }
}

/// The nav (views/views.ts top-cap): Home, Ask, Drop, Quick settings, Mute.
pub const NAV_LABELS: [&str; 5] = [crate::i18n::n_("Home"), crate::i18n::n_("Ask"), crate::i18n::n_("Drop"), crate::i18n::n_("Quick settings"), crate::i18n::n_("Mute")];

/// The nav's buttons, as the web island's views they open (None: handled natively: Home, Mute).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn nav_opens(n: usize) -> Option<&'static str> {
    match n {
        1 => Some("prompt"),
        2 => Some("upload"),
        3 => Some("settings"),
        _ => None,
    }
}

#[cfg(windows)]
mod os {
    use std::rc::Rc;
    use std::sync::atomic::{AtomicU64, Ordering};

    use tauri::{AppHandle, Manager};

    use super::paint::{accent, Backdrop, Look};
    use super::win::{self, Config, Input};
    use super::{model, Opens};
    use crate::i18n::t;

    /// Bumped on every opening: the facts thread of an older one stops.
    static GENERATION: AtomicU64 = AtomicU64::new(0);
    /// The settings the open home was built from (look, glass, backdrop, tiles, language).
    static BUILT_FROM: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    /// The home's last place: x, y, w, h (physical px), its scale, opened upwards, the work area.
    type Place = (f64, f64, f64, f64, f32, bool, (f64, f64, f64, f64));
    static PLACE: std::sync::Mutex<Option<Place>> = std::sync::Mutex::new(None);

    fn key(s: &crate::settings::Settings) -> String {
        format!("{}|{}|{}|{}|{}", s.groovy_look, s.island_style, s.island_backdrop, s.island_tiles, crate::i18n::current())
    }

    /// Whether new settings change what the open home shows (Mute alone doesn't: it redraws itself).
    pub fn stale(app: &AppHandle) -> bool {
        let s = app.state::<crate::Shared>().settings.lock().unwrap().clone();
        *BUILT_FROM.lock().unwrap() != key(&s)
    }

    pub fn is_open() -> bool {
        win::is_open()
    }

    pub fn close() {
        if win::is_open() {
            GENERATION.fetch_add(1, Ordering::SeqCst);
            let frames = win::frames();
            win::close();
            crate::log::line(format!("native home: folded ({frames} frames drawn while open)"));
        }
    }

    /// Local time: (unix ms, the hour, local minus UTC in ms).
    fn local_now() -> (i64, u32, i64) {
        use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
        let (l, u) = unsafe { (GetLocalTime(), GetSystemTime()) };
        let mins = |h: u16, m: u16, d: u16| (d as i64) * 1440 + h as i64 * 60 + m as i64;
        let mut off = mins(l.wHour, l.wMinute, l.wDay) - mins(u.wHour, u.wMinute, u.wDay);
        // Across a month's end the days differ by more than one.
        if off > 1440 {
            off -= 1440 * ((off + 720) / 1440);
        } else if off < -1440 {
            off += 1440 * ((-off + 720) / 1440);
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        (now, l.wHour as u32, off * 60_000)
    }

    /// Opens the native home where the pill is. False: it could not (the web island opens instead).
    pub fn show(app: &AppHandle) -> bool {
        if win::is_open() {
            return true;
        }
        let s = app.state::<crate::Shared>().settings.lock().unwrap().clone();
        let Some((centre, area, scale)) = crate::island::native_spot(app) else { return false };
        let scale = scale as f32;
        let (now, hour, offset_ms) = local_now();
        let reminder = super::facts::next_reminder();
        let next = model::up_next(&model::UpNextInput { now, hour, offset_ms, reminder, ..Default::default() });
        let look = Look { blur: false, backdrop: Backdrop::parse(&s.island_backdrop), accent: accent(&s.groovy_look), palette: crate::native_island::draw::palette(&s.groovy_look) };
        let tiles = model::tiles_of(&s.island_tiles);
        let cfg_kinds: Vec<model::Kind> = tiles.iter().map(|t| t.kind).collect();
        *BUILT_FROM.lock().unwrap() = key(&s);
        let handle = app.clone();
        let cfg = Config {
            scale,
            rtl: crate::i18n::current() == "ar",
            look,
            tiles: tiles.clone(),
            next,
            actions: vec![t("Dictate"), t("Call"), t("Record")],
            style: s.island_style.clone(),
            muted: !s.sound_enabled,
            offset_ms,
            on_input: Rc::new(move |i| on_input(&handle, &tiles, i)),
        };
        // Under the pill, or over it when the pill sits in the lower half of its screen.
        let (w, h) = ((super::layout::W * scale) as f64, (super::layout::H * scale) as f64);
        let x = (centre.0 - w / 2.0).clamp(area.0, (area.0 + area.2 - w).max(area.0));
        let pill_h = crate::native_island::draw::PILL_H as f64 * scale as f64;
        let y = if centre.1 > area.1 + area.3 / 2.0 { centre.1 + pill_h / 2.0 - h } else { centre.1 - pill_h / 2.0 };
        let y = y.clamp(area.1, (area.1 + area.3 - h).max(area.1));
        let busy = crate::native_island::win::busy_tasks();
        let quick = super::face::Facts { agents_busy: busy, ..Default::default() };
        if !win::open(cfg, quick, (x.round() as i32, y.round() as i32)) {
            return false;
        }
        // Where the chat opens if Ask is pressed: in the home's place, grown down (or up, over a low pill).
        *PLACE.lock().unwrap() = Some((x, y, w, h, scale, centre.1 > area.1 + area.3 / 2.0, area));
        // The facts, now and every 5 s while it is open (no thread once it closed).
        let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
        let app = app.clone();
        let kinds: Vec<model::Kind> = cfg_kinds;
        let instagram_on = s.instagram.on;
        let _ = std::thread::Builder::new().name("groovy-native-home".into()).spawn(move || loop {
            let facts = super::facts::gather(busy, &kinds, instagram_on);
            if GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
            let _ = app.run_on_main_thread(move || win::set_facts(facts));
            std::thread::sleep(std::time::Duration::from_secs(5));
            if GENERATION.load(Ordering::SeqCst) != generation {
                return;
            }
        });
        crate::log::line(format!("native home: open ({} tiles, {} native frames)", model::tiles_of(&s.island_tiles).len(), win::frames()));
        true
    }

    fn on_input(app: &AppHandle, tiles: &[model::Tile], input: Input) {
        let web = |what: &'static str| {
            close();
            crate::native_island::open_web_view(app, what);
        };
        match input {
            Input::Tile(i) => match tiles.get(i).map(super::opens) {
                Some(Opens::Launch(kind, target)) => {
                    close();
                    crate::native_island::folded_back(app);
                    if let Err(e) = crate::island_tiles::island_launch(kind.to_string(), target) {
                        crate::log::line(format!("native home: could not open a tile: {e}"));
                    }
                }
                Some(Opens::Instagram) => {
                    close();
                    crate::native_island::folded_back(app);
                    let a = app.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Err(e) = crate::instagram::instagram_open(a, crate::instagram::newest_who()).await {
                            crate::log::line(format!("native home: instagram: {e}"));
                        }
                    });
                }
                Some(Opens::Settings(page)) => {
                    if page == "overview" {
                        // The overview of one service's tile, or of the agents at work.
                        let service = tiles.get(i).filter(|t| t.kind == model::Kind::Service).map(|t| t.target.clone()).unwrap_or_default();
                        crate::native_island::settings::card_on("overview", "service", serde_json::json!(service));
                    }
                    close();
                    crate::native_island::folded_back(app);
                    crate::log::line(format!("native home: the {page} card opens natively"));
                    crate::show_hub(app, Some(page));
                }
                None => {}
            },
            Input::Add => {
                close();
                crate::native_island::folded_back(app);
                crate::show_hub(app, Some("island"));
            }
            Input::Nav(4) => {
                // Mute, as the web nav's: Groovy's own sounds on or off.
                let shared = app.state::<crate::Shared>();
                let mut next = shared.settings.lock().unwrap().clone();
                next.sound_enabled = !next.sound_enabled;
                win::set_muted(!next.sound_enabled);
                crate::save_settings(app.clone(), shared, next);
            }
            Input::Nav(1) => {
                // Stage 3: the chat is native too.
                let place = *PLACE.lock().unwrap();
                close();
                let opened = place.is_some_and(|(x, y, w, h, scale, up, area)| {
                    let (cw, ch) = ((crate::native_island::chat::layout::W * scale) as f64, (crate::native_island::chat::layout::H * scale) as f64);
                    let cx = (x + (w - cw) / 2.0).clamp(area.0, (area.0 + area.2 - cw).max(area.0));
                    let cy = (if up { y + h - ch } else { y }).clamp(area.1, (area.1 + area.3 - ch).max(area.1));
                    crate::native_island::chat::open(app, (cx.round() as i32, cy.round() as i32), scale)
                });
                if !opened {
                    crate::native_island::open_web_view(app, "prompt");
                }
            }
            Input::Nav(3) => {
                // Stage 5: the quick settings are native too, where the home was.
                let place = *PLACE.lock().unwrap();
                close();
                let opened = place.is_some_and(|(x, y, w, _, scale, _, area)| {
                    let qw = (crate::native_island::settings::view::QW * scale) as f64;
                    let qx = (x + (w - qw) / 2.0).clamp(area.0, (area.0 + area.2 - qw).max(area.0));
                    crate::native_island::settings::quick(app, (qx.round() as i32, y.round() as i32), scale)
                });
                if !opened {
                    web("settings");
                }
            }
            Input::Nav(n) => {
                if let Some(what) = super::nav_opens(n) {
                    web(what);
                }
            }
            Input::Spotify(action) => {
                let a = app.clone();
                tauri::async_runtime::spawn(async move {
                    crate::spotify::spotify_control(a, action.into(), None).await;
                });
            }
            Input::Play => {
                let a = app.clone();
                tauri::async_runtime::spawn(async move {
                    crate::spotify::spotify_control(a, "playPause".into(), None).await;
                });
            }
            Input::Action(1) => web("call"),
            Input::Action(a) => {
                close();
                crate::native_island::folded_back(app);
                let flow = app.state::<std::sync::Arc<crate::flow::Flow>>();
                crate::flow::live_action(app.clone(), flow, if a == 0 { "dictate".into() } else { "note".into() }, None);
            }
            Input::Closed => {
                close();
                crate::native_island::folded_back(app);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::model::{tile, Kind};
    use super::*;

    #[test]
    fn tiles_open_their_own_thing_or_their_native_card() {
        assert_eq!(opens(&tile(Kind::Site, "https://x.example", "", false)), Opens::Launch("site", "https://x.example".into()));
        assert_eq!(opens(&tile(Kind::Mail, "", "", false)), Opens::Settings("mailcard"));
        assert_eq!(opens(&tile(Kind::Agents, "", "", false)), Opens::Settings("overview"));
        assert_eq!(opens(&tile(Kind::System, "", "", false)), Opens::Settings("system"));
        assert_eq!(opens(&tile(Kind::Reminders, "", "", false)), Opens::Settings("reminders"));
        assert_eq!(opens(&tile(Kind::Instagram, "", "", false)), Opens::Instagram);
        // Stage 6: no tile opens the web island; every card is a native page.
        for k in Kind::ALL {
            if let Opens::Settings(p) = opens(&tile(k, if k == Kind::Service { "x" } else { "" }, "", false)) {
                assert!(crate::native_island::settings::model::is_native(p), "{p} is native");
            }
        }
        assert_eq!(nav_opens(1), Some("prompt"));
        assert_eq!(nav_opens(0), None);
    }
}
