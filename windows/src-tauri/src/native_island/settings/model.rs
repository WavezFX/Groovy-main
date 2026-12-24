// What the native Settings shows (Rust UI stage 5), from the same settings the
// web Settings edits: the sidebar (hub/nav.ts's SECTIONS), each native page's
// cards and rows (settings/islandpage.ts, settings/main.ts's General, Sounds,
// About; views/views.ts's quick settings), and what each control writes. Pure:
// it reads and writes the settings as their JSON (the web's camelCase keys), so
// a change here is the same change the web page makes, saved by the same
// `save_settings`. Pages not native yet open the web Settings on that page.

use serde_json::{json, Value};

use crate::i18n::{n_, t, tf};

/// A sidebar page: its id (the web's PageId), title and subtitle (keys of t()).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavPage {
    pub id: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
}

pub struct NavSection {
    pub title: &'static str,
    pub pages: &'static [NavPage],
}

const fn p(id: &'static str, title: &'static str, subtitle: &'static str) -> NavPage {
    NavPage { id, title, subtitle }
}

/// hub/nav.ts's SECTIONS, in its order (Home is the web hub's own page).
pub const SECTIONS: &[NavSection] = &[
    NavSection { title: "Groovy", pages: &[p("wardrobe", n_("Character & wardrobe"), n_("His look, how far he has grown, and what he's wearing."))] },
    NavSection {
        title: n_("AI"),
        pages: &[
            p("brains", n_("Brains"), n_("Which AI Groovy thinks with, and what he switches to when one runs out.")),
            p("memory", n_("Memory"), n_("What Groovy remembers about you, on this computer only.")),
            p("skills", n_("Skills"), n_("Instructions your coding agents follow: add, update and remove them.")),
        ],
    },
    NavSection {
        title: n_("Voice"),
        pages: &[
            p("speaking", n_("Speaking"), n_("Pick his voice. Fish Audio goes first; Kokoro takes over offline so he's never silent.")),
            p("listening", n_("Listening & calls"), n_("« Hey Groovy », the microphone, and talking with him like a phone call.")),
            p("dictation", n_("Dictation"), n_("Speak instead of typing, in any app.")),
        ],
    },
    NavSection {
        title: n_("Island"),
        pages: &[
            p("island", n_("Layout & tiles"), n_("What the island shows, how it looks and when it opens. Changes appear live.")),
            p("accounts", n_("Accounts"), n_("Mail, Spotify, GitHub and your other services, in one place.")),
        ],
    },
    NavSection { title: n_("Everyday"), pages: &[p("reminders", n_("Reminders & breaks"), n_("Tasks Groovy keeps for you, and reminders to rest."))] },
    NavSection {
        title: n_("Computer"),
        pages: &[
            p("browser", n_("Browser & agents"), n_("The browser Groovy uses, and the coding agents he follows.")),
            p("permissions", n_("Permissions"), n_("What Groovy may do on this computer, and what he did.")),
        ],
    },
    NavSection {
        title: n_("App"),
        pages: &[
            p("general", n_("General"), n_("Language, theme, shortcuts and startup.")),
            p("system", n_("System"), n_("How much of your PC Groovy uses. He stays under 300 MB idle and never goes over 400 MB.")),
        ],
    },
];

/// Pages reached from another page (hub/nav.ts's HIDDEN) that are native here.
pub const HIDDEN: &[NavPage] = &[
    p("sounds", n_("Sounds"), n_("The little sounds the island makes.")),
    p("about", n_("About & updates"), n_("Version, licences and credits.")),
    p("quick", n_("Quick settings"), ""),
];

/// The pages drawn natively so far; the others open the web Settings on that page.
pub const NATIVE: &[&str] = &["island", "general", "sounds", "about", "quick"];

pub fn is_native(page: &str) -> bool {
    NATIVE.contains(&page)
}

/// Every sidebar page, in order.
pub fn nav_pages() -> impl Iterator<Item = &'static NavPage> {
    SECTIONS.iter().flat_map(|s| s.pages.iter())
}

pub fn page_def(id: &str) -> Option<&'static NavPage> {
    nav_pages().chain(HIDDEN.iter()).find(|p| p.id == id)
}

/// The sidebar page a page belongs to (Sounds is a tab of Speaking, About of General).
pub fn sidebar_of(id: &str) -> &'static str {
    match id {
        "sounds" => "speaking",
        "about" => "general",
        _ => nav_pages().find(|p| p.id == id).map(|p| p.id).unwrap_or("island"),
    }
}

// ── Pages ─────────────────────────────────────────────────────────────────────

/// A control on a row. Its `key` names what it reads and writes (`get` / `set`).
#[derive(Clone, Debug, PartialEq)]
pub enum Ctl {
    Toggle { key: &'static str, on: bool },
    /// One of several (a segmented control; the web's selects too, when short).
    Choice { key: &'static str, options: Vec<(Value, String)>, at: usize },
    /// A button: what it does is `Act::Press(id)`, the glue's.
    Button { id: &'static str, label: String, primary: bool },
    None,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub detail: Option<String>,
    pub ctl: Ctl,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub title: Option<String>,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub id: &'static str,
    pub title: String,
    pub subtitle: String,
    pub cards: Vec<Card>,
}

/// What the glue knows that isn't a setting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    pub version: String,
    /// Quick settings' AI line and voice line (FlowBridge.quickStatus's words).
    pub ai_line: String,
    pub voice_line: String,
    pub wake_on: bool,
}

fn row(name: &str, detail: Option<&str>, ctl: Ctl) -> Row {
    Row { name: t(name), detail: detail.map(t), ctl }
}

fn toggle(s: &Value, key: &'static str) -> Ctl {
    Ctl::Toggle { key, on: get(s, key).as_bool().unwrap_or(false) }
}

fn choice(s: &Value, key: &'static str, options: Vec<(Value, String)>) -> Ctl {
    let now = get(s, key);
    let at = options.iter().position(|(v, _)| *v == now).unwrap_or(0);
    Ctl::Choice { key, options, at }
}

fn opts(list: &[(&str, &str)]) -> Vec<(Value, String)> {
    list.iter().map(|(v, l)| (json!(v), t(l))).collect()
}

fn button(id: &'static str, label: &str, primary: bool) -> Ctl {
    Ctl::Button { id, label: t(label), primary }
}

/// core/autoclose.ts's AUTO_CLOSE_CHOICES (CLICK_AWAY = -1).
pub const AUTO_CLOSE: [f64; 6] = [0.0, 1.0, 2.0, 3.0, 5.0, -1.0];

/// core/autoclose.ts's nearestChoice: the choice closest to a saved value.
pub fn nearest_close(v: f64) -> f64 {
    if v < 0.0 {
        return -1.0;
    }
    AUTO_CLOSE.iter().copied().filter(|c| *c >= 0.0).min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs())).unwrap_or(0.0)
}

fn close_label(c: f64) -> String {
    if c == 0.0 {
        t("When I leave")
    } else if c < 0.0 {
        t("When I click away")
    } else {
        tf("{seconds} s after I leave", &[("seconds", &format!("{c}"))])
    }
}

/// The page `id` from the settings `s` (their JSON). None: not native.
pub fn page(id: &str, s: &Value, f: &Facts) -> Option<Page> {
    let def = page_def(id)?;
    let cards = match id {
        "island" => island(s),
        "general" => general(s),
        "sounds" => sounds(s),
        "about" => about(f),
        "quick" => quick(s, f),
        _ => return None,
    };
    Some(Page { id: def.id, title: t(def.title), subtitle: t(def.subtitle), cards })
}

/// A page not native yet: what it is, and the button that opens it in the web Settings.
pub fn web_page(id: &str) -> Page {
    let def = page_def(id).unwrap_or(&SECTIONS[0].pages[0]);
    Page {
        id: def.id,
        title: t(def.title),
        subtitle: t(def.subtitle),
        cards: vec![Card {
            title: None,
            rows: vec![Row {
                name: t("This page is still drawn by the web Settings. It opens there, on this page."),
                detail: None,
                ctl: Ctl::Button { id: "web", label: t("Open in the full Settings"), primary: true },
            }],
        }],
    }
}

/// Settings → Island → Layout & tiles (settings/islandpage.ts's "Look and feel").
fn island(s: &Value) -> Vec<Card> {
    let glass = vec![
        (json!("clear"), t("Clear")),
        (json!("balanced"), t("Balanced")),
        (json!("frosted"), t("Frosted")),
        (json!("solid"), t("Solid")),
    ];
    let closes = AUTO_CLOSE.iter().map(|c| (json!(c), close_label(*c))).collect();
    let opens_line = if get(s, "/openOnHover").as_bool() == Some(false) { "When you click it" } else { "On hover, after 150 ms" };
    vec![
        Card {
            title: Some(t("Look and feel")),
            rows: vec![
                row("Glass", None, choice(s, "glass", glass)),
                row(
                    "Island shape",
                    Some("Classic hangs from the top edge. Pill floats as a small capsule and grows when you use it."),
                    choice(s, "/islandShape", opts(&[("classic", "Classic"), ("pill", "Pill")])),
                ),
                row(
                    "Backdrop",
                    Some("What sits behind the open island's capsules: nothing, a faint glass, or a solid panel."),
                    choice(s, "/islandBackdrop", opts(&[("none", "None"), ("soft", "Soft"), ("solid", "Solid")])),
                ),
                row(
                    "Island depth",
                    Some("How far down the screen the open island can reach."),
                    choice(s, "/islandDepth", opts(&[("compact", "Compact"), ("normal", "Normal"), ("tall", "Tall")])),
                ),
                row("Opens", Some(opens_line), choice(s, "/openOnHover", vec![(json!(true), t("On hover")), (json!(false), t("On click"))])),
                row("Closes", None, choice(s, "/autoCloseInterval", closes)),
                row(
                    "Native island (preview)",
                    Some("The folded island is drawn by Groovy himself, without a web view, so he uses far less memory at rest. The full island opens as before. Takes effect the next time Groovy starts."),
                    toggle(s, "/nativeIsland"),
                ),
            ],
        },
        Card {
            title: Some(t("Little Groovys")),
            rows: vec![
                row("Little Groovys", Some("Small Groovys in the closed island's corner: one for each running task, and one for each look."), Ctl::None),
                row("Tasks", None, toggle(s, "/islandMinis/tasks")),
                row("Looks", None, toggle(s, "/islandMinis/looks")),
                row(
                    "Let them look around",
                    Some("They glance around, blink and hop now and then; still while a game or full-screen app runs, on battery saver or with animations off."),
                    toggle(s, "/islandMinis/alive"),
                ),
            ],
        },
        Card { title: Some(t("Tiles")), rows: vec![row("Tiles", None, button("web:island", "Edit", false)), row("Accounts", None, button("web:accounts", "Edit", false))] },
    ]
}

/// Settings → App → General (settings/main.ts's generalSection, screenRows, languageRow): privacy and startup.
fn general(s: &Value) -> Vec<Card> {
    let mut langs = vec![(json!(""), t("System"))];
    langs.extend(LANGUAGE_NAMES.iter().map(|(c, n)| (json!(c), n.to_string())));
    vec![
        Card {
            title: Some(t("General")),
            rows: vec![
                row("Language", None, choice(s, "/language", langs)),
                row(
                    "Always show Groovy",
                    Some("When the island closes, Groovy stays at the top of the screen as a small pill instead of hiding."),
                    toggle(s, "/keepVisible"),
                ),
                row("Launch at startup", None, toggle(s, "/autostart")),
                row(
                    "Quiet during games and presentations",
                    Some("While a full-screen game or presentation runs, Groovy stops listening for « Hey Groovy », pauses background checks and ignores shortcuts except Mute and the island."),
                    toggle(s, "/quietDuringGames"),
                ),
            ],
        },
        Card {
            title: Some(t("Privacy")),
            rows: vec![
                row(
                    "Clipboard history",
                    Some("Keeps the last 20 texts you copy, in memory only; it is forgotten when Groovy closes or this is turned off. Anything a password manager marks private is skipped."),
                    toggle(s, "/clipboardHistory"),
                ),
                row("Look at the screen", None, choice(s, "/screenLook", opts(&[("ask", "Ask each time"), ("allowed", "When I ask him"), ("off", "Never")]))),
                row("No telemetry. Network requests only go to the services you configure yourself.", None, Ctl::None),
            ],
        },
        Card { title: None, rows: vec![row("Shortcuts", None, button("web:general", "Edit", false)), row("About & updates", None, button("page:about", "Open", false))] },
    ]
}

/// The language picker's names, each in its own language (i18n.ts's LANGUAGES).
pub const LANGUAGE_NAMES: [(&str, &str); 10] = [
    ("en", "English"),
    ("zh-Hans", "简体中文"),
    ("hi", "हिन्दी"),
    ("es", "Español"),
    ("ar", "العربية"),
    ("fr", "Français"),
    ("bn", "বাংলা"),
    ("pt-BR", "Português (Brasil)"),
    ("ru", "Русский"),
    ("id", "Bahasa Indonesia"),
];

/// Settings → Voice → Sounds (settings/main.ts's soundsSection).
fn sounds(s: &Value) -> Vec<Card> {
    vec![Card {
        title: Some(t("Sounds")),
        rows: vec![
            row("Sound", None, toggle(s, "/soundEnabled")),
            row("Volume", None, choice(s, "volume", VOLUMES.iter().map(|(v, l)| (json!(v), t(l))).collect())),
            row("Open sounds folder", None, button("sounds-folder", "Open sounds folder", false)),
        ],
    }]
}

/// The volume's steps (the web's slider runs 0 to 0.2).
pub const VOLUMES: [(f64, &str); 3] = [(0.05, n_("Quiet")), (0.1, n_("Normal")), (0.2, n_("Loud"))];

fn about(f: &Facts) -> Vec<Card> {
    vec![
        Card {
            title: Some(t("Version")),
            rows: vec![Row { name: format!("Groovy {}", f.version), detail: None, ctl: button("releases", "See what's new and download updates", true) }],
        },
        Card {
            title: Some(t("Licences")),
            rows: vec![row(
                "Some of Groovy's code is used under the MIT licence; its notice ships with Groovy. Speech, voice and local AI models are downloaded only when you ask, each under its own licence, shown where you download it.",
                None,
                Ctl::None,
            )],
        },
    ]
}

/// The island's quick settings (views/views.ts's buildSettings).
fn quick(s: &Value, f: &Facts) -> Vec<Card> {
    let closes = AUTO_CLOSE.iter().map(|c| (json!(c), if *c == 0.0 { t("When I leave") } else if *c < 0.0 { t("Click away") } else { format!("{c} s") })).collect();
    vec![Card {
        title: None,
        rows: vec![
            row("Sound", None, toggle(s, "/soundEnabled")),
            row("Island closes", None, choice(s, "/autoCloseInterval", closes)),
            Row { name: t("AI"), detail: Some(f.ai_line.clone()), ctl: button("web:brains", "Change", false) },
            Row { name: t("« Hey Groovy »"), detail: None, ctl: Ctl::Toggle { key: "wake", on: f.wake_on } },
            Row { name: f.voice_line.clone(), detail: None, ctl: button("page:island", "All settings →", false) },
        ],
    }]
}

// ── Reading and writing ───────────────────────────────────────────────────────

/// A control's value. Keys are JSON pointers into the settings, but for the
/// few the web edits as one control over two keys.
pub fn get(s: &Value, key: &str) -> Value {
    match key {
        // Glass: "solid" is islandStyle, the rest glassStrength.
        "glass" => {
            if s["islandStyle"] == "solid" {
                json!("solid")
            } else {
                json!(s["glassStrength"].as_str().filter(|v| ["clear", "balanced", "frosted"].contains(v)).unwrap_or("balanced"))
            }
        }
        "volume" => {
            let v = s["soundVolume"].as_f64().unwrap_or(0.1);
            json!(VOLUMES.iter().map(|(x, _)| *x).min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs())).unwrap_or(0.1))
        }
        "/autoCloseInterval" => json!(nearest_close(s["autoCloseInterval"].as_f64().unwrap_or(0.0))),
        // Defaults as the web reads them (`!== false`).
        "/keepVisible" | "/quietDuringGames" | "/openOnHover" => json!(s.pointer(key).and_then(Value::as_bool) != Some(false)),
        "/screenLook" => json!(match s["screenLook"].as_str() {
            Some("allowed") => "allowed",
            Some("off") => "off",
            _ => "ask",
        }),
        "/islandShape" => json!(if s["islandShape"] == "classic" { "classic" } else { "pill" }),
        "/islandDepth" => json!(s["islandDepth"].as_str().filter(|v| ["compact", "tall"].contains(v)).unwrap_or("normal")),
        "/islandBackdrop" => json!(s["islandBackdrop"].as_str().filter(|v| ["soft", "solid"].contains(v)).unwrap_or("none")),
        _ => s.pointer(key).cloned().unwrap_or(Value::Null),
    }
}

/// Writes a control's value as the web page does. False: nothing changed.
pub fn set(s: &mut Value, key: &str, v: Value) -> bool {
    if get(s, key) == v {
        return false;
    }
    match key {
        "glass" => {
            if v == "solid" {
                s["islandStyle"] = json!("solid");
            } else {
                s["islandStyle"] = json!("glass");
                s["glassStrength"] = v;
            }
        }
        "volume" => s["soundVolume"] = v,
        _ => {
            let Some(slot) = pointer_slot(s, key) else { return false };
            *slot = v;
        }
    }
    true
}

/// The slot `key` points at, made (as an object member) when missing.
fn pointer_slot<'a>(s: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    let mut at = s;
    for part in key.strip_prefix('/')?.split('/') {
        if !at.is_object() {
            *at = json!({});
        }
        at = at.as_object_mut()?.entry(part.to_string()).or_insert(Value::Null);
    }
    Some(at)
}

/// What a row's control does when used: the new value, for `set`.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Set(&'static str, Value),
    /// A button: the glue's (`web:<page>`, `page:<page>`, `releases`, …).
    Press(&'static str),
    /// A sidebar page.
    Go(&'static str),
    Close,
}

/// The act of flipping a toggle or picking choice `i`.
pub fn act_of(ctl: &Ctl, pick: Option<usize>) -> Option<Act> {
    match ctl {
        Ctl::Toggle { key, on } => Some(Act::Set(key, json!(!on))),
        Ctl::Choice { key, options, at } => {
            let i = pick.unwrap_or((at + 1) % options.len().max(1));
            options.get(i).map(|(v, _)| Act::Set(key, v.clone()))
        }
        Ctl::Button { id, .. } => Some(Act::Press(id)),
        Ctl::None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn defaults() -> Value {
        serde_json::to_value(Settings::default()).unwrap()
    }

    #[test]
    fn the_sidebar_is_the_web_one() {
        // hub/nav.ts: 15 pages in 7 groups besides Home, in this order.
        let ids: Vec<_> = nav_pages().map(|p| p.id).collect();
        assert_eq!(ids, ["wardrobe", "brains", "memory", "skills", "speaking", "listening", "dictation", "island", "accounts", "reminders", "browser", "permissions", "general", "system"]);
        let web = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../src/hub/nav.ts")).unwrap();
        for p in nav_pages().chain(HIDDEN.iter().filter(|p| p.id != "quick")) {
            assert!(web.contains(&format!("p(\"{}\"", p.id)), "{} is a web page", p.id);
            assert!(web.contains(&format!("N_(\"{}\")", p.title)), "{}'s title is the web's", p.id);
        }
        assert_eq!(sidebar_of("sounds"), "speaking");
        assert_eq!(sidebar_of("about"), "general");
        assert_eq!(sidebar_of("brains"), "brains");
    }

    #[test]
    fn every_native_page_draws_and_others_do_not() {
        let s = defaults();
        let f = Facts { version: "0.9.0".into(), ..Default::default() };
        for id in NATIVE {
            let p = page(id, &s, &f).unwrap_or_else(|| panic!("{id}"));
            assert!(!p.cards.is_empty(), "{id}");
        }
        assert!(page("brains", &s, &f).is_none());
        assert!(page("nowhere", &s, &f).is_none());
    }

    #[test]
    fn settings_read_as_the_web_reads_them() {
        let mut s = defaults();
        assert_eq!(get(&s, "/islandMinis/tasks"), json!(true));
        assert_eq!(get(&s, "/islandMinis/looks"), json!(false));
        s["islandStyle"] = json!("solid");
        assert_eq!(get(&s, "glass"), json!("solid"));
        s["islandStyle"] = json!("glass");
        s["glassStrength"] = json!("frosted");
        assert_eq!(get(&s, "glass"), json!("frosted"));
        s["glassStrength"] = json!("weird");
        assert_eq!(get(&s, "glass"), json!("balanced"));
        s["autoCloseInterval"] = json!(4.2);
        assert_eq!(get(&s, "/autoCloseInterval"), json!(5.0));
        s["autoCloseInterval"] = json!(-1);
        assert_eq!(get(&s, "/autoCloseInterval"), json!(-1.0));
        s["islandBackdrop"] = json!("?");
        assert_eq!(get(&s, "/islandBackdrop"), json!("none"));
        s.as_object_mut().unwrap().remove("keepVisible");
        assert_eq!(get(&s, "/keepVisible"), json!(true));
    }

    #[test]
    fn a_change_is_the_web_change_and_survives_the_settings_type() {
        let mut s = defaults();
        assert!(set(&mut s, "glass", json!("solid")));
        assert_eq!(s["islandStyle"], "solid");
        assert!(set(&mut s, "glass", json!("clear")));
        assert_eq!((s["islandStyle"].as_str(), s["glassStrength"].as_str()), (Some("glass"), Some("clear")));
        assert!(set(&mut s, "/islandBackdrop", json!("solid")));
        assert!(set(&mut s, "/islandMinis/looks", json!(true)));
        assert!(set(&mut s, "/nativeIsland", json!(true)));
        assert!(set(&mut s, "/autoCloseInterval", json!(-1.0)));
        assert!(set(&mut s, "/language", json!("ar")));
        assert!(set(&mut s, "volume", json!(0.2)));
        assert!(!set(&mut s, "/islandBackdrop", json!("solid")), "the same value changes nothing");
        let back: Settings = serde_json::from_value(s).unwrap();
        assert_eq!(back.island_backdrop, "solid");
        assert!(back.island_minis.looks && back.island_minis.tasks);
        assert!(back.native_island);
        assert_eq!(back.auto_close_interval, -1.0);
        assert_eq!(back.language, "ar");
        assert_eq!(back.sound_volume, 0.2);
        assert_eq!((back.island_style.as_str(), back.glass_strength.as_str()), ("glass", "clear"));
    }

    #[test]
    fn controls_act_on_their_keys() {
        let s = defaults();
        let p = page("island", &s, &Facts::default()).unwrap();
        let backdrop = p.cards[0].rows.iter().find(|r| r.name == "Backdrop").unwrap();
        let Ctl::Choice { options, at, .. } = &backdrop.ctl else { panic!() };
        assert_eq!(options.iter().map(|o| o.1.as_str()).collect::<Vec<_>>(), ["None", "Soft", "Solid"]);
        assert_eq!(*at, 0);
        assert_eq!(act_of(&backdrop.ctl, Some(2)), Some(Act::Set("/islandBackdrop", json!("solid"))));
        // Arrow keys step through the choices.
        assert_eq!(act_of(&backdrop.ctl, None), Some(Act::Set("/islandBackdrop", json!("soft"))));
        let native = p.cards[0].rows.iter().find(|r| r.name == "Native island (preview)").unwrap();
        assert_eq!(act_of(&native.ctl, None), Some(Act::Set("/nativeIsland", json!(true))));
    }

    #[test]
    fn every_word_is_in_all_ten_languages() {
        // The native pages use the web's strings (and extra.json's): each has its translations.
        let s = defaults();
        let f = Facts { version: "1".into(), ..Default::default() };
        let mut words = vec![];
        for id in NATIVE.iter().chain(&["brains"]) {
            let p = page(id, &s, &f).unwrap_or_else(|| web_page(id));
            words.push(p.title.clone());
            words.push(p.subtitle.clone());
            for c in &p.cards {
                words.extend(c.title.clone());
                for r in &c.rows {
                    words.push(r.name.clone());
                    words.extend(r.detail.clone());
                    match &r.ctl {
                        Ctl::Choice { options, key, .. } if *key != "/language" => words.extend(options.iter().map(|o| o.1.clone())),
                        Ctl::Button { label, .. } => words.push(label.clone()),
                        _ => {}
                    }
                }
            }
        }
        for s in SECTIONS {
            words.push(s.title.to_string());
            words.extend(s.pages.iter().map(|p| p.title.to_string()));
        }
        let own = |w: &str| w.is_empty() || w == "Groovy" || w.starts_with("Groovy ") || w.contains(" s after") || w.ends_with(" s");
        let mut missing = Vec::new();
        for lang in crate::i18n::LANGUAGES.iter().filter(|l| **l != "en") {
            for w in words.iter().filter(|w| !own(w)) {
                if !crate::i18n::has(lang, w) {
                    missing.push(format!("{lang}: {w}"));
                }
            }
        }
        assert!(missing.is_empty(), "not translated: {missing:#?}");
        // Arabic reads them in Arabic.
        crate::i18n::set_for_test("ar");
        assert_ne!(page("island", &s, &f).unwrap().title, "Layout & tiles");
        crate::i18n::set_for_test("en");
    }
}
