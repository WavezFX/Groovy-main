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
            p("system", n_("System"), n_("How much of your PC Groovy uses. He stays under 125 MB idle and never goes over 300 MB.")),
        ],
    },
];

/// Groovy Studio Edition (Beta): its own section, last in the sidebar (no web pages).
#[cfg(feature = "studio")]
pub const STUDIO: NavSection = NavSection {
    title: crate::creator::page::SECTION,
    pages: &[p("creator", crate::creator::page::CREATOR.0, crate::creator::page::CREATOR.1), p("skillslib", crate::creator::page::LIBRARY.0, crate::creator::page::LIBRARY.1)],
};

/// The sidebar's sections: SECTIONS, and Studio's in the Studio edition.
pub fn sections() -> impl Iterator<Item = &'static NavSection> {
    let studio: &'static [NavSection] = {
        #[cfg(feature = "studio")]
        {
            std::slice::from_ref(&STUDIO)
        }
        #[cfg(not(feature = "studio"))]
        {
            &[]
        }
    };
    SECTIONS.iter().chain(studio.iter())
}

/// Pages reached from another page (hub/nav.ts's HIDDEN) that are native here.
pub const HIDDEN: &[NavPage] = &[
    p("sounds", n_("Sounds"), n_("The little sounds the island makes.")),
    p("about", n_("About & updates"), n_("Version, licences and credits.")),
    p("quick", n_("Quick settings"), ""),
    // General's Shortcuts (settings/main.ts's shortcutsSection) and the guided speech setup.
    p("shortcuts", n_("Shortcuts"), n_("Work from any app. Click a shortcut to change it, then press the new keys — Esc cancels, Backspace removes it.")),
    // The home's Clipboard card (views/expand.ts's clipboardGrown), drawn here.
    p("clipboard", n_("Clipboard"), ""),
    // Stage 6: the home's other full cards (cards.rs) and the hub's Music page.
    p("spotify", "Spotify", ""),
    p("music", n_("Music"), n_("Spotify and your own music folder.")),
    p("mailcard", n_("Mail"), ""),
    p("discord", "Discord", ""),
    p("creative", n_("Creative apps"), ""),
    p("overview", n_("Overview"), ""),
    p("recap", n_("Weekly recap"), ""),
    // Stage 6, item 3: the Coding Studio (src/studio/main.ts), its first native half.
    p("studio", n_("Coding Studio"), ""),
    p("speechsetup", n_("Set up speech"), n_("Three steps, about two minutes: the microphone, the speech model, and a test.")),
    // Dictation's tabs (hub/nav.ts's TABS; notes and insights are its HIDDEN too).
    p("snippets", n_("Snippets"), n_("Say the trigger while dictating: Groovy pastes the whole text in its place.")),
    p("styles", n_("Styles"), n_("Groovy's AI cleans up what you say, in the style of the app you write in.")),
    p("notes", n_("Notetaker"), n_("Record meetings and calls, with a summary.")),
    p("insights", n_("Statistics"), n_("How much you dictated, and when.")),
];

/// The pages drawn natively so far; the others open the web Settings on that page.
pub const NATIVE: &[&str] = &["island", "general", "sounds", "about", "quick", "shortcuts", "speechsetup", "clipboard", "spotify", "music", "mailcard", "discord", "creative", "overview", "recap", "speaking", "listening", "brains", "permissions", "skills", "memory", "system", "reminders", "browser", "accounts", "wardrobe", "dictation", "snippets", "styles", "notes", "insights", "studio"];

pub fn is_native(page: &str) -> bool {
    NATIVE.contains(&page) || (cfg!(feature = "studio") && matches!(page, "creator" | "skillslib"))
}

/// Every sidebar page, in order.
pub fn nav_pages() -> impl Iterator<Item = &'static NavPage> {
    sections().flat_map(|s| s.pages.iter())
}

pub fn page_def(id: &str) -> Option<&'static NavPage> {
    nav_pages().chain(HIDDEN.iter()).find(|p| p.id == id)
}

/// The sidebar page a page belongs to (Sounds is a tab of Speaking, About of General).
pub fn sidebar_of(id: &str) -> &'static str {
    match id {
        "sounds" => "speaking",
        "about" | "shortcuts" | "clipboard" => "general",
        "spotify" | "music" | "mailcard" | "discord" | "creative" | "overview" | "recap" | "studio" => "island",
        "speechsetup" => "dictation",
        "snippets" | "styles" | "notes" | "insights" => "dictation",
        _ => nav_pages().find(|p| p.id == id).map(|p| p.id).unwrap_or("island"),
    }
}

// ── Pages ─────────────────────────────────────────────────────────────────────

/// A control on a row. Its `key` names what it reads and writes (`get` / `set`).
#[derive(Clone, Debug, PartialEq)]
pub enum Ctl {
    Toggle { key: String, on: bool },
    /// One of several (a segmented control; the web's selects too, when short).
    Choice { key: String, options: Vec<(Value, String)>, at: usize },
    /// A button: what it does is `Act::Press(id)`, the glue's.
    Button { id: String, label: String, primary: bool },
    /// A line of text, typed into the system's RichEdit while it is edited (win.rs); Enter
    /// writes it as `Act::Set(key, text)`. A secret is masked as it is typed and never read
    /// back: `value` is then empty and `stored` says whether one is kept.
    Field { key: String, value: String, hint: String, secret: bool, stored: bool },
    /// A meter (0..1) and its reading: shown, never pressed.
    Meter { value: f32, label: String },
    /// Groovy's face in a look and its colours (body, body2, glow, eyes as hex, "" for the look's
    /// own): the Wardrobe Studio's live preview, drawn as the pill draws him. Shown, never pressed.
    Face { look: String, colors: [String; 4] },
    /// A QR code (the phone's pairing): its side in modules and each module, row by row (true:
    /// dark). Drawn black on white with its quiet zone, never mirrored; shown, never pressed.
    Qr { side: usize, dark: Vec<bool> },
    /// The Coding Studio's file editor: the system's RichEdit over this box (win.rs), many lines,
    /// monospaced, with line numbers beside it. Its text is put in only when `token` changes (a
    /// file opened or reloaded): typing never round-trips through the page. Ctrl+S, the dirty
    /// mark and Find come back as `Act::Press("studio:save")`, `Act::Set("studio:dirty")` and
    /// `Act::Set("studio:find")`. `label` is what a screen reader calls it.
    Editor { key: String, token: u64, text: std::sync::Arc<str>, label: String },
    /// A line of a diff (the row's name): -1 removed, 0 context, 1 added, 2 a hunk's header.
    /// Shown in its colour, never pressed.
    Diff { kind: i8 },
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
    /// Voice pages: flow_status, tts_status and okgroovy_status as the web gets them (their JSON).
    pub flow: Value,
    pub tts: Value,
    pub ok: Value,
    /// Brains: which API keys are stored ({"anthropic": true, …}) and brain_accounts' list (null while it is read).
    pub keys: Value,
    pub accounts: Value,
    /// A sign-out pressed once, waiting for the second press.
    pub sign_out: Option<String>,
    /// Brains: each missing tool's install (install_row's `st`), by plan id.
    pub install: Value,
    /// Permissions: tools_list and the newest of tools_log (their JSON); the log's Clear pressed once.
    pub tools: Value,
    pub log: Value,
    pub clear_log: bool,
    /// Skills: {"projects": [..], "project": "..", "list": [SkillView…] | null while read, "message": "..", "remove": name pressed once}.
    pub skills: Value,
    /// Memory: memory_list and history_list (their JSON), the folder, which Clear is pressed once, the last message.
    pub memory: Value,
    /// The pages since stage 5's second half: what each shows that isn't a setting, as its own JSON
    /// (Reminders: tasks; Browser & agents: browsers, agents, a preview; Accounts; Wardrobe; Dictation).
    pub extra: Value,
}

fn row(name: &str, detail: Option<&str>, ctl: Ctl) -> Row {
    Row { name: t(name), detail: detail.map(t), ctl }
}

fn toggle(s: &Value, key: &str) -> Ctl {
    Ctl::Toggle { key: key.to_string(), on: get(s, key).as_bool().unwrap_or(false) }
}

fn choice(s: &Value, key: &str, options: Vec<(Value, String)>) -> Ctl {
    let now = get(s, key);
    let at = options.iter().position(|(v, _)| *v == now).unwrap_or(0);
    Ctl::Choice { key: key.to_string(), options, at }
}

fn opts(list: &[(&str, &str)]) -> Vec<(Value, String)> {
    list.iter().map(|(v, l)| (json!(v), t(l))).collect()
}

fn button(id: &str, label: &str, primary: bool) -> Ctl {
    Ctl::Button { id: id.to_string(), label: t(label), primary }
}

/// A secret's field (an API key, a token): masked, stored through `secret_set` as `secret:<id>`.
fn secret(id: &str, stored: bool, hint: &str) -> Ctl {
    Ctl::Field { key: format!("secret:{id}"), value: String::new(), hint: if stored { t("Saved — type to replace") } else { t(hint) }, secret: true, stored }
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
        "speaking" => speaking(s, f),
        "listening" => listening(s, f),
        "brains" => brains(s, f),
        "permissions" => permissions(s, f),
        "skills" => skills(f),
        "memory" => memory(s, f),
        "system" => system(s, f),
        "reminders" => reminders(s, f),
        "browser" => browser(s, f),
        "accounts" => accounts(s, f),
        "wardrobe" => wardrobe(s, f),
        "dictation" => dictation(s, f),
        "snippets" => snippets(f),
        "styles" => styles(s, f),
        "notes" => notes(f),
        "insights" => insights(f),
        "shortcuts" => shortcuts(s, f),
        "clipboard" => clipboard(s, f),
        "studio" => coding_studio(f),
        "spotify" => super::cards::spotify(&f.extra),
        "music" => super::cards::music(&f.extra),
        "mailcard" => super::cards::mail(&f.extra),
        "discord" => super::cards::discord(&f.extra),
        "creative" => super::cards::creative(&f.extra, &|at| f.extra["ago"][at.to_string()].as_str().unwrap_or("").to_string()),
        "overview" => super::cards::overview(&f.extra),
        "recap" => super::cards::recap(&f.extra),
        "speechsetup" => speech_setup(s, f),
        #[cfg(feature = "studio")]
        "creator" => crate::creator::page::creator(&f.extra, crate::creator::current_plan().as_ref(), crate::creator::resources()),
        #[cfg(feature = "studio")]
        "skillslib" => crate::creator::page::library(&f.extra, crate::creator::catalogue::get()),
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
                ctl: button("web", n_("Open in the full Settings"), true),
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
        Card { title: Some(t("Tiles")), rows: layout_rows(s) },
    ]
}

// ── Layouts (core/tiles.ts: applyPreset, resetPreset, presetEdited) ──────────
// Developer, Everyday and Custom each keep their own tiles; switching never
// overwrites another, and Custom is only changed by the user.

fn preset_tiles(name: &str) -> Value {
    let mk = |kind: &str, size: &str| json!({ "id": kind, "kind": kind, "target": "", "label": "", "size": size });
    if name == "everyday" {
        json!([mk("mail", "expanded"), mk("music", "compact"), mk("reminders", "compact"), mk("system", "compact")])
    } else {
        json!([mk("agents", "expanded"), mk("music", "compact"), mk("system", "compact")])
    }
}

/// islandTiles as parseTiles reads it: its preset, the tiles on the island and each layout's saved list.
fn tiles_now(raw: &Value) -> (String, Value, serde_json::Map<String, Value>) {
    let preset = raw["preset"].as_str().filter(|p| ["developer", "everyday", "custom"].contains(p)).unwrap_or("developer").to_string();
    let mut saved: serde_json::Map<String, Value> = raw["saved"].as_object().map(|m| m.iter().filter(|(_, v)| v.is_array()).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
    let tiles = if raw["tiles"].is_array() {
        // Settings from before `saved`: the list on the island is that layout's own.
        if !raw["saved"].is_object() {
            saved.insert(preset.clone(), raw["tiles"].clone());
        }
        raw["tiles"].clone()
    } else {
        saved.get(&preset).cloned().unwrap_or_else(|| preset_tiles(&preset))
    };
    (preset, tiles, saved)
}

/// applyPreset: the layout left is kept as it is, the one chosen comes back as it was left.
pub fn apply_preset(raw: &Value, to: &str) -> Value {
    let (preset, tiles, mut saved) = tiles_now(raw);
    let mut out = raw.clone();
    if to == preset {
        return out;
    }
    saved.insert(preset, tiles.clone());
    let next = saved.get(to).cloned().unwrap_or_else(|| if to == "custom" { tiles } else { preset_tiles(to) });
    saved.insert(to.to_string(), next.clone());
    out["preset"] = json!(to);
    out["tiles"] = next;
    out["saved"] = Value::Object(saved);
    out
}

/// resetPreset: Developer or Everyday back to Groovy's own tiles (Custom is never reset).
pub fn reset_preset(raw: &Value, which: &str) -> Value {
    let (preset, _, mut saved) = tiles_now(raw);
    let mut out = raw.clone();
    let own = preset_tiles(which);
    saved.insert(which.to_string(), own.clone());
    if preset == which {
        out["tiles"] = own;
    }
    out["saved"] = Value::Object(saved);
    out
}

/// presetEdited: differs from Groovy's own, service tiles (and Music) left out.
pub fn preset_edited(raw: &Value, which: &str) -> bool {
    let (preset, tiles, saved) = tiles_now(raw);
    let list = if preset == which { Some(tiles) } else { saved.get(which).cloned() };
    let Some(list) = list else { return false };
    let key = |v: &Value| {
        v.as_array()
            .into_iter()
            .flatten()
            .filter(|x| x["kind"] != "service" && x["kind"] != "music")
            .map(|x| format!("{}|{}|{}", x["id"].as_str().unwrap_or(""), x["size"].as_str().unwrap_or("compact"), x["label"].as_str().unwrap_or("")))
            .collect::<Vec<_>>()
            .join(",")
    };
    key(&list) != key(&preset_tiles(which))
}

fn layout_rows(s: &Value) -> Vec<Row> {
    let raw = &s["islandTiles"];
    let (preset, _, _) = tiles_now(raw);
    let mut rows = vec![row(
        "Layout",
        Some("Each layout keeps its own tiles. Switching never changes the others, and Custom is only ever changed by you."),
        Ctl::Choice {
            key: "layout".into(),
            options: opts(&[("developer", "Developer"), ("everyday", "Everyday"), ("custom", "Custom")]),
            at: ["developer", "everyday", "custom"].iter().position(|p| *p == preset).unwrap_or(0),
        },
    )];
    if preset != "custom" && preset_edited(raw, &preset) {
        let name = t(if preset == "everyday" { "Everyday" } else { "Developer" });
        rows.push(Row {
            name: t("Put {name} back to Groovy's own tiles? Your Custom layout isn't touched.").replace("{name}", &name),
            detail: None,
            ctl: Ctl::Button { id: format!("layout-reset:{preset}"), label: tf("Reset to Groovy's {name}", &[("name", &name)]), primary: false },
        });
    }
    rows.push(row("Tap to show or hide · drag to reorder · this is the island's order", None, Ctl::None));
    rows.extend(tile_rows(s));
    rows.push(row("Accounts", None, button("page:accounts", "Edit", false)));
    rows
}

// ── Single tiles (settings/tilesgrid.ts, core/tiles.ts) ──────────────────────

/// core/tiles.ts's OWN_KINDS: the user's own tiles, kept when hidden.
const OWN_KINDS: [&str; 3] = ["app", "site", "folder"];
/// tilesgrid.ts's OWN: Groovy's own tiles, each offered once (Spotify is the Music tile).
const OWN_TILES: [(&str, &str); 9] = [
    ("mail", n_("Mail")),
    ("music", "Spotify"),
    ("reminders", n_("Reminders")),
    ("system", n_("This PC")),
    ("agents", n_("Coding agents")),
    ("clipboard", n_("Clipboard")),
    ("instagram", "Instagram"),
    ("discord", "Discord"),
    ("creative", n_("Creative apps")),
];
/// core/tiles.ts's MAX_TILES.
const MAX_TILES: usize = 60;
/// The tile whose menu is open (its "…"), as tilesgrid.ts's menuFor.
pub static TILE_MENU: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

fn tile_service(x: &Value) -> Option<String> {
    match x["kind"].as_str() {
        Some("service") => x["target"].as_str().map(str::to_string),
        Some("music") => Some("integration_spotify".into()),
        _ => None,
    }
}

/// tilesgrid.ts's tileName: its own name, the service's, the app's, the site's host, Groovy's own.
pub fn tile_name(x: &Value) -> String {
    if let Some(l) = x["label"].as_str().filter(|l| !l.is_empty()) {
        return l.to_string();
    }
    let target = x["target"].as_str().unwrap_or("");
    match x["kind"].as_str().unwrap_or("") {
        "service" => SERVICES.iter().find(|sv| sv.0 == target).map(|sv| sv.1.to_string()).unwrap_or_else(|| match target {
            "integration_claude" => "Claude Code".into(),
            "integration_codex" => "Codex".into(),
            other => other.trim_start_matches("integration_").to_string(),
        }),
        "app" | "folder" => {
            let last = target.rsplit(['\\', '/']).next().unwrap_or(target);
            let lower = last.to_lowercase();
            [".lnk", ".exe", ".url"].iter().find(|e| lower.ends_with(*e)).map_or(last, |e| &last[..last.len() - e.len()]).to_string()
        }
        "site" => target.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or(target).to_string(),
        kind => OWN_TILES.iter().find(|o| o.0 == kind).map(|o| t(o.1)).unwrap_or_else(|| kind.to_string()),
    }
}

/// tilesgrid.ts's entries: the island's tiles in order (shown), then those kept hidden, then
/// everything else on offer (Groovy's own, the services).
pub fn tile_entries(s: &Value) -> Vec<(Value, bool)> {
    let raw = &s["islandTiles"];
    let (_, tiles, _) = tiles_now(raw);
    let mut out: Vec<(Value, bool)> = tiles.as_array().cloned().unwrap_or_default().into_iter().map(|x| (x, true)).collect();
    let has = |out: &Vec<(Value, bool)>, x: &Value| out.iter().any(|(e, _)| e["id"] == x["id"] || (tile_service(x).is_some() && tile_service(e) == tile_service(x)));
    for x in raw["hidden"].as_array().cloned().unwrap_or_default() {
        if OWN_KINDS.contains(&x["kind"].as_str().unwrap_or("")) && !has(&out, &x) {
            out.push((x, false));
        }
    }
    for (kind, _) in OWN_TILES {
        let x = json!({ "id": kind, "kind": kind, "target": "", "label": "", "size": "compact" });
        if !has(&out, &x) {
            out.push((x, false));
        }
    }
    for sv in SERVICES.iter().filter(|sv| sv.0 != "integration_spotify") {
        let x = json!({ "id": format!("service:{}", sv.0), "kind": "service", "target": sv.0, "label": "", "size": "compact" });
        if !has(&out, &x) {
            out.push((x, false));
        }
    }
    out
}

/// Each tile a row: shown ones say their size and open their menu (tilesgrid.ts's "…": Wide or
/// Compact, Move up, Rename, Hide, Remove); the others show again with one press.
fn tile_rows(s: &Value) -> Vec<Row> {
    let main = s["mainPill"].as_str().unwrap_or("integration_claude");
    let open = TILE_MENU.lock().unwrap().clone();
    let mut rows = vec![];
    let mut first = true;
    for (x, shown) in tile_entries(s) {
        let id = x["id"].as_str().unwrap_or("").to_string();
        let name = tile_name(&x);
        let wide = x["size"] == "expanded";
        if !shown {
            rows.push(Row { name, detail: None, ctl: Ctl::Button { id: format!("tile:show:{id}"), label: t("Show"), primary: false } });
            continue;
        }
        let is_main = tile_service(&x).as_deref() == Some(main);
        let detail = if is_main { t("The main tool stays on the island") } else { t(if wide { "Wide" } else { "Compact" }) };
        rows.push(Row { name: name.clone(), detail: Some(detail), ctl: Ctl::Button { id: format!("tile:more:{id}"), label: tf("More for {name}", &[("name", &name)]), primary: open.as_deref() == Some(id.as_str()) } });
        if open.as_deref() == Some(id.as_str()) {
            rows.push(row(if wide { "Compact" } else { "Wide" }, None, button(&format!("tile:size:{id}"), if wide { "Compact" } else { "Wide" }, false)));
            if !first {
                rows.push(row("Move up", None, button(&format!("tile:up:{id}"), "Move up", false)));
            }
            rows.push(Row { name: t("Rename"), detail: None, ctl: Ctl::Field { key: format!("tile:rename:{id}"), value: name.clone(), hint: name.clone(), secret: false, stored: false } });
            if !is_main {
                rows.push(row("Hide", None, button(&format!("tile:hide:{id}"), "Hide", false)));
            }
            if OWN_KINDS.contains(&x["kind"].as_str().unwrap_or("")) {
                rows.push(row("Remove", None, button(&format!("tile:remove:{id}"), "Remove", false)));
            }
        }
        first = false;
    }
    rows
}

/// One tile edited as tilesgrid.ts's commit does: that layout alone changes (core/tiles.ts's
/// `edited`), the services follow their tiles (keptServices, withServices). `op`: show, hide,
/// remove, size, up, rename (`arg` the name). False: nothing changed.
pub fn tile_edit(s: &mut Value, op: &str, id: &str, arg: &str) -> bool {
    let raw = s["islandTiles"].clone();
    let (preset, tiles, mut saved) = tiles_now(&raw);
    let mut tiles = tiles.as_array().cloned().unwrap_or_default();
    let mut hidden: Vec<Value> = raw["hidden"].as_array().cloned().unwrap_or_default();
    let main = s["mainPill"].as_str().unwrap_or("integration_claude").to_string();
    let at = tiles.iter().position(|x| x["id"] == id);
    let mut removed: Option<String> = None;
    match (op, at) {
        ("show", None) => {
            if tiles.len() >= MAX_TILES {
                return false;
            }
            let Some((x, _)) = tile_entries(s).into_iter().find(|(x, shown)| !shown && x["id"] == id) else { return false };
            hidden.retain(|h| h["id"] != id);
            tiles.push(x);
        }
        ("hide" | "remove", Some(i)) => {
            let x = tiles.remove(i);
            if tile_service(&x).as_deref() == Some(main.as_str()) {
                return false;
            }
            hidden.retain(|h| h["id"] != id);
            if op == "hide" && OWN_KINDS.contains(&x["kind"].as_str().unwrap_or("")) {
                hidden.push(x);
            } else {
                removed = tile_service(&x);
            }
        }
        ("size", Some(i)) => {
            let wide = tiles[i]["size"] == "expanded";
            tiles[i]["size"] = json!(if wide { "compact" } else { "expanded" });
        }
        ("up", Some(i)) if i > 0 => tiles.swap(i - 1, i),
        ("rename", Some(i)) => {
            // cleanText(label, 40); its usual name is no name of its own.
            let mut name: String = arg.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(40).collect();
            let mut plain = tiles[i].clone();
            plain["label"] = json!("");
            if name == tile_name(&plain) {
                name.clear();
            }
            if tiles[i]["label"] == name.as_str() {
                return false;
            }
            tiles[i]["label"] = json!(name);
        }
        _ => return false,
    }
    saved.insert(preset.clone(), json!(tiles.clone()));
    let mut next = raw.clone();
    next["preset"] = json!(preset);
    next["tiles"] = json!(tiles);
    next["hidden"] = json!(hidden);
    next["saved"] = Value::Object(saved);
    // keptServices(servicesOf(next), wereOn, removed), then withServices.
    let mut active: Vec<String> = vec![];
    for x in &tiles {
        if let Some(sv) = tile_service(x).filter(|sv| *sv != main && !active.contains(sv)) {
            active.push(sv);
        }
    }
    for sv in s["activeIntegrations"].as_array().into_iter().flatten().filter_map(|v| v.as_str()) {
        if Some(sv) != removed.as_deref() && !active.iter().any(|a| a == sv) {
            active.push(sv.to_string());
        }
    }
    active.retain(|a| Some(a.as_str()) != removed.as_deref());
    s["islandTiles"] = with_services(&next, &active, &main);
    s["activeIntegrations"] = json!(active);
    true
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
        Card { title: None, rows: vec![row("Shortcuts", None, button("page:shortcuts", "Edit", false)), row("About & updates", None, button("page:about", "Open", false))] },
    ]
}

// ── Shortcuts (settings/main.ts's shortcutsSection, core/shortcuts.ts) ──────────────────────

/// What a key press in the recorder means (shortcuts.ts's Recorded).
#[derive(Clone, Debug, PartialEq)]
pub enum Recorded {
    /// A modifier alone: wait for the key.
    Pending,
    Cancel,
    Clear,
    Unsupported,
    NeedsModifier,
    Keys(String),
}

/// shortcuts.ts's PUNCTUATION by Windows virtual key (US positions), and its glyph.
const VK_PUNCT: [(u16, &str, &str); 11] = [
    (0xBC, "Comma", ","),
    (0xBE, "Period", "."),
    (0xBF, "Slash", "/"),
    (0xBA, "Semicolon", ";"),
    (0xDE, "Quote", "'"),
    (0xC0, "Backquote", "`"),
    (0xDB, "BracketLeft", "["),
    (0xDD, "BracketRight", "]"),
    (0xDC, "Backslash", "\\"),
    (0xBD, "Minus", "-"),
    (0xBB, "Equal", "="),
];

/// shortcuts.ts's pressedKey, from a Windows virtual key: letters, digits, F1–F24, NAMED and
/// the punctuation; None for any other key.
pub fn vk_name(vk: u16) -> Option<String> {
    Some(match vk {
        0x41..=0x5A | 0x30..=0x39 => (vk as u8 as char).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x20 => "Space".into(),
        0x0D => "Enter".into(),
        0x09 => "Tab".into(),
        0x08 => "Backspace".into(),
        0x2E => "Delete".into(),
        0x2D => "Insert".into(),
        0x24 => "Home".into(),
        0x23 => "End".into(),
        0x21 => "PageUp".into(),
        0x22 => "PageDown".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        _ => return VK_PUNCT.iter().find(|p| p.0 == vk).map(|p| p.1.to_string()),
    })
}

/// shortcuts.ts's recordPress, for a Windows key press and the modifiers held.
pub fn record_press(vk: u16, ctrl: bool, alt: bool, shift: bool, meta: bool) -> Recorded {
    // Shift, Ctrl, Alt (and their left / right keys), the Windows keys.
    if matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5) {
        return Recorded::Pending;
    }
    let bare = !ctrl && !alt && !meta && !shift;
    if vk == 0x1B && bare {
        return Recorded::Cancel;
    }
    if (vk == 0x08 || vk == 0x2E) && bare {
        return Recorded::Clear;
    }
    let Some(key) = vk_name(vk) else { return Recorded::Unsupported };
    if !(ctrl || alt || meta) {
        return Recorded::NeedsModifier;
    }
    let mut parts = vec![];
    if ctrl {
        parts.push("Ctrl".to_string());
    }
    if alt {
        parts.push("Alt".into());
    }
    if shift {
        parts.push("Shift".into());
    }
    if meta {
        parts.push("Super".into());
    }
    parts.push(key);
    Recorded::Keys(parts.join("+"))
}

/// shortcuts.ts's displayKeys: "Ctrl+Alt+→", "Win+Space"; "—" for none.
pub fn display_keys(keys: &str) -> String {
    let keys = keys.trim();
    if keys.is_empty() {
        return "—".into();
    }
    keys.split('+')
        .map(|p| match p.trim() {
            "Super" | "Meta" | "Win" => "Win".to_string(),
            "Up" => "↑".into(),
            "Down" => "↓".into(),
            "Left" => "←".into(),
            "Right" => "→".into(),
            other => VK_PUNCT.iter().find(|x| x.1 == other).map(|x| x.2.to_string()).unwrap_or_else(|| other.to_string()),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// The (id, keys) of the shortcuts used twice (shortcuts.ts's duplicates over activeKeys).
pub fn duplicate_shortcuts(s: &Value) -> Vec<&'static str> {
    let stored: crate::shortcuts::Bindings = serde_json::from_value(s["shortcuts"].clone()).unwrap_or_default();
    let active: Vec<(&str, String)> = crate::shortcuts::ACTIONS
        .iter()
        .filter(|d| d.ported)
        .map(|d| (d.id, crate::shortcuts::effective(d, &stored)))
        .filter(|(_, b)| b.enabled && !b.keys.is_empty())
        .map(|(id, b)| (id, b.keys.to_ascii_lowercase().replace(' ', "")))
        .collect();
    active.iter().filter(|(id, k)| active.iter().any(|(o, k2)| o != id && k2 == k)).map(|(id, _)| *id).collect()
}

/// General → Shortcuts: each action's switch and its keys (pressed to record new ones), its
/// status from shortcuts::status, Reset to defaults. `f.extra`: {"report": shortcuts::Report,
/// "recording": the id being recorded, "feedback": "…"}.
fn shortcuts(s: &Value, f: &Facts) -> Vec<Card> {
    let stored: crate::shortcuts::Bindings = serde_json::from_value(s["shortcuts"].clone()).unwrap_or_default();
    let dups = duplicate_shortcuts(s);
    let recording = f.extra["recording"].as_str();
    let mut rows = vec![];
    if let Some(fb) = f.extra["feedback"].as_str().filter(|x| !x.is_empty()) {
        rows.push(Row { name: format!("⚠ {fb}"), detail: None, ctl: Ctl::None });
    }
    for d in crate::shortcuts::ACTIONS.iter().filter(|d| d.ported) {
        let b = crate::shortcuts::effective(d, &stored);
        let st = f.extra["report"]["actions"].as_array().and_then(|l| l.iter().find(|a| a["id"] == d.id)).cloned().unwrap_or_default();
        let tag = if !b.enabled {
            None
        } else if dups.contains(&d.id) {
            Some(t("Used twice"))
        } else {
            match st["status"].as_str() {
                Some("inUse") => Some(t("In use by another app")),
                Some("duplicate") => Some(t("Used twice")),
                Some("invalid") => Some(t("Not a valid shortcut")),
                Some("typesCharacter") => Some(tf("Types “{char}”", &[("char", st["typed"].as_str().unwrap_or("?"))])),
                Some("unsupported") => Some(t("Not available")),
                Some("refused") => Some(t("Not set by your desktop")),
                _ => None,
            }
        };
        rows.push(Row { name: t(crate::shortcuts::description(d.id)), detail: tag, ctl: Ctl::Toggle { key: format!("sc:on:{}", d.id), on: b.enabled } });
        let label = if recording == Some(d.id) { t("Press keys…") } else if b.keys.is_empty() { t("None") } else { display_keys(&b.keys) };
        if b.enabled {
            rows.push(Row { name: String::new(), detail: None, ctl: Ctl::Button { id: format!("sc:rec:{}", d.id), label, primary: recording == Some(d.id) } });
        }
    }
    rows.push(row("Reset to defaults", None, button("sc-reset", "Reset to defaults", false)));
    vec![Card { title: Some(t("From anywhere")), rows }]
}

/// shortcuts.ts's store: one action's binding written as settings.shortcuts[id].
pub fn set_shortcut(s: &mut Value, id: &str, keys: Option<&str>, enabled: Option<bool>) -> bool {
    let Some(def) = crate::shortcuts::find(id) else { return false };
    let stored: crate::shortcuts::Bindings = serde_json::from_value(s["shortcuts"].clone()).unwrap_or_default();
    let mut b = crate::shortcuts::effective(def, &stored);
    if let Some(k) = keys {
        b.keys = k.to_string();
    }
    if let Some(e) = enabled {
        b.enabled = e;
    }
    if !s["shortcuts"].is_object() {
        s["shortcuts"] = json!({});
    }
    s["shortcuts"][id] = json!({ "keys": b.keys, "enabled": b.enabled });
    true
}

// ── The home's Clipboard card (views/expand.ts's clipboardGrown) ──────────────

/// The latest copied texts (memory only, behind the switch): Copy puts one back, Clear forgets
/// all. `f.extra["items"]`: clipboard_history's entries.
fn clipboard(s: &Value, f: &Facts) -> Vec<Card> {
    let mut rows = vec![];
    if s["clipboardHistory"] != true {
        rows.push(row("Clipboard history", Some("Keeps the last 20 texts you copy, in memory only; it is forgotten when Groovy closes or this is turned off. Anything a password manager marks private is skipped."), toggle(s, "/clipboardHistory")));
    }
    let items = f.extra["items"].as_array().cloned().unwrap_or_default();
    if items.is_empty() {
        rows.push(row("Nothing copied yet.", None, Ctl::None));
    }
    for (i, e) in items.iter().take(6).enumerate() {
        let text = e["text"].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        let shown = if text.chars().count() > 60 { format!("{}…", text.chars().take(59).collect::<String>()) } else { text };
        rows.push(Row { name: shown, detail: None, ctl: button(&format!("clip:copy:{i}"), "Copy", false) });
    }
    if !items.is_empty() {
        rows.push(row("Clear", None, button("clip-clear", "Clear", false)));
    }
    vec![Card { title: None, rows }]
}

// ── The Coding Studio (src/studio/main.ts) ───────────────────────────────────

/// Lines of text shown as rows, at most `max`, each cut to 90 characters (tabs as two spaces).
fn text_rows(text: &str, max: usize) -> Vec<Row> {
    text.lines()
        .take(max)
        .map(|l| {
            let l = l.replace('\t', "  ");
            let shown = if l.chars().count() > 90 { format!("{}…", l.chars().take(89).collect::<String>()) } else { l };
            Row { name: if shown.trim().is_empty() { " ".into() } else { shown }, detail: None, ctl: Ctl::None }
        })
        .collect()
}

/// The Studio's AI: the question (about the open file), the terminal's output if ticked, the
/// online question first (studio_ai_target's), the answer as it streams, then each proposed file
/// as a diff with Apply / Reject and each proposed command with Run (main.ts's drawProposals).
/// `x["ai"]`: {"question", "consent": "the line", "answer", "busy", "proposals": {"files": [{"path",
/// "added", "removed", "newFile", "tooLarge", "diff": [[kind, line]], "state": "applied" |
/// "rejected"}], "commands": ["…"]}}.
fn studio_ai_rows(x: &Value) -> Vec<Row> {
    let ai = &x["ai"];
    let mut rows = vec![
        Row { name: t("Ask about the open file, or ask for a change…"), detail: None, ctl: field("studio:ask", ai["question"].as_str().unwrap_or(""), "Ask about the open file, or ask for a change…") },
        Row { name: t("Include the terminal output"), detail: None, ctl: Ctl::Toggle { key: "studio:incl".into(), on: x["inclOut"] == true } },
    ];
    if let Some(c) = ai["consent"].as_str() {
        rows.push(Row { name: c.to_string(), detail: None, ctl: button("studio:ask-send", "Send", true) });
        rows.push(row("Cancel", None, button("studio:ask-cancel", "Cancel", false)));
    }
    let answer = ai["answer"].as_str().unwrap_or("");
    if ai["busy"] == true && answer.is_empty() {
        rows.push(row("Thinking…", None, Ctl::None));
    }
    if !answer.is_empty() {
        rows.extend(text_rows(answer, 300));
    }
    let files = ai["proposals"]["files"].as_array().cloned().unwrap_or_default();
    let commands = ai["proposals"]["commands"].as_array().cloned().unwrap_or_default();
    if !files.is_empty() || !commands.is_empty() {
        rows.push(row("Nothing is changed or run until you click Apply or Run.", None, Ctl::None));
    }
    for (i, f) in files.iter().enumerate() {
        let p = f["path"].as_str().unwrap_or("");
        let (added, removed) = (f["added"].as_u64().unwrap_or(0), f["removed"].as_u64().unwrap_or(0));
        let new = if f["newFile"] == true { format!(" ({})", t("new file")) } else { String::new() };
        let state = f["state"].as_str().unwrap_or("");
        let (detail, ctl) = match state {
            "applied" => (Some(t("Applied")), Ctl::None),
            "rejected" => (Some(t("Rejected")), Ctl::None),
            _ => (None, button(&format!("studio:apply:{i}"), "Apply", true)),
        };
        rows.push(Row { name: format!("{p}{new} +{added} −{removed}"), detail, ctl });
        if state.is_empty() {
            rows.push(row(n_("Reject"), None, button(&format!("studio:reject:{i}"), n_("Reject"), false)));
        }
        if f["tooLarge"] == true {
            rows.push(Row { name: format!("+{added} −{removed} ({})", t("too large to show")), detail: None, ctl: Ctl::None });
        }
        for l in f["diff"].as_array().into_iter().flatten().take(120) {
            let s = l[1].as_str().unwrap_or("");
            let shown = if s.chars().count() > 96 { format!("{}…", s.chars().take(95).collect::<String>()) } else { s.to_string() };
            rows.push(Row { name: if shown.trim().is_empty() { " ".into() } else { shown }, detail: None, ctl: Ctl::Diff { kind: l[0].as_i64().unwrap_or(0) as i8 } });
        }
    }
    for (i, c) in commands.iter().enumerate() {
        rows.push(Row { name: c.as_str().unwrap_or("").to_string(), detail: None, ctl: button(&format!("studio:runcmd:{i}"), "Run", false) });
    }
    rows
}

/// The Coding Studio, native: the projects (Open, Open folder…, New project…), the folder's files,
/// the open file in the editor (Save, Find, History, Delete), the AI, search in the project, the
/// terminal and git. `f.extra`: {"workspaces": [Workspace], "ws": id, "dir": "", "entries": [Entry]
/// | {"error"}, "file": {"path", "text" | "error", "token", "dirty", "readOnly", "conflict"},
/// "find", "findMsg", "ai" (studio_ai_rows), "inclOut", "newName", "query", "hits": [Hit],
/// "git": {"what", "text"}, "message"}.
fn coding_studio(f: &Facts) -> Vec<Card> {
    let x = &f.extra;
    let mut cards = vec![];
    let list = x["workspaces"].as_array().cloned().unwrap_or_default();
    let ws = x["ws"].as_i64();
    let mut rows = vec![];
    if list.is_empty() {
        rows.push(row("No project yet", Some("Open a project folder to start."), Ctl::None));
    }
    for w in &list {
        let id = w["id"].as_i64().unwrap_or(0);
        let name = w["name"].as_str().unwrap_or("");
        let shown = if w["exists"] == true { name.to_string() } else { format!("{name} ({})", t("missing")) };
        let ctl = if Some(id) == ws { Ctl::None } else { button(&format!("studio:ws:{id}"), "Open", false) };
        rows.push(Row { name: shown, detail: w["path"].as_str().map(String::from), ctl });
    }
    rows.push(row("Open folder…", None, button("studio:add", "Open folder…", false)));
    // New project…: its name, then the folder it goes in (the web's prompt, then studio_new_project's picker).
    rows.push(Row { name: t("New project…"), detail: None, ctl: field("studio:newproj", x["newName"].as_str().unwrap_or(""), "Project name") });
    if let Some(m) = x["message"].as_str().filter(|m| !m.is_empty()) {
        rows.push(Row { name: m.to_string(), detail: None, ctl: Ctl::None });
    }
    cards.push(Card { title: Some(t("Project")), rows });
    let Some(ws) = ws else { return cards };
    let current = list.iter().find(|w| w["id"].as_i64() == Some(ws));
    if current.is_some_and(|w| w["exists"] != true) {
        cards.push(Card { title: Some(t("Files")), rows: vec![row("This folder is gone.", None, Ctl::None)] });
        return cards;
    }
    // The folder shown, its parent first.
    let dir = x["dir"].as_str().unwrap_or("");
    let mut rows = vec![];
    if !dir.is_empty() {
        let up = dir.rsplit_once('/').map_or("", |(p, _)| p);
        rows.push(Row { name: format!("{dir}/"), detail: None, ctl: button(&format!("studio:dir:{up}"), "Back", false) });
    }
    if let Some(e) = x["entries"]["error"].as_str() {
        rows.push(Row { name: e.to_string(), detail: None, ctl: Ctl::None });
    }
    for e in x["entries"].as_array().into_iter().flatten().take(200) {
        let (name, path) = (e["name"].as_str().unwrap_or(""), e["path"].as_str().unwrap_or(""));
        let dir = e["dir"] == true;
        let id = if dir { format!("studio:dir:{path}") } else { format!("studio:file:{path}") };
        rows.push(Row { name: if dir { format!("{name}/") } else { name.to_string() }, detail: None, ctl: Ctl::Button { id, label: t("Open"), primary: false } });
    }
    cards.push(Card { title: Some(t("Files")), rows });
    // The open file, in the editor (read-only past studio_ai's limits).
    let file = &x["file"];
    let path = file["path"].as_str();
    let mut rows = vec![];
    if file["conflict"] == true {
        rows.push(Row { name: t("This file changed on disk since you opened it."), detail: None, ctl: button("studio:reload", n_("Reload"), true) });
        rows.push(row(n_("Keep mine"), None, button("studio:keep", n_("Keep mine"), false)));
    }
    match (path, file["text"].as_str(), file["error"].as_str()) {
        (Some(p), _, Some(e)) => rows.push(Row { name: format!("{p} — {e}"), detail: None, ctl: Ctl::None }),
        (Some(_), Some(text), _) if file["readOnly"] == true => {
            rows.push(row(n_("Too large to edit here (over 1 MB): shown read-only."), None, Ctl::None));
            rows.extend(text_rows(text, 400));
        }
        (Some(p), Some(text), _) => {
            let dirty = file["dirty"] == true;
            let label = if dirty { format!("{p}, {}", t("unsaved changes")) } else { p.to_string() };
            rows.push(Row {
                name: t("Ctrl+S saves · Ctrl+F finds · F3 finds the next · Esc leaves the editor"),
                detail: None,
                ctl: Ctl::Editor { key: "studio".into(), token: file["token"].as_u64().unwrap_or(0), text: std::sync::Arc::from(text), label },
            });
            rows.push(row("Save", None, button("studio:save", "Save", dirty)));
            rows.push(Row { name: t("Find in the file"), detail: x["findMsg"].as_str().map(String::from), ctl: field("studio:find", x["find"].as_str().unwrap_or(""), "Find in the file") });
        }
        _ => rows.push(row("No file open", None, Ctl::None)),
    }
    if file["path"].is_string() {
        // History (with Restore) and Delete, asked first as the web's confirm() asks.
        rows.push(row("History", None, button("studio:history", "History", false)));
        if let Some(list) = x["history"].as_array() {
            if list.is_empty() {
                rows.push(row("No earlier version.", None, Ctl::None));
            }
            for v in list.iter().take(30) {
                let at = v["at"].as_i64().unwrap_or(0);
                let (y, m, d) = super::cards::civil(at.div_euclid(86_400));
                let size = if v["existed"] == true { format!("{} B", v["size"].as_i64().unwrap_or(0)) } else { "—".into() };
                let name = format!("{y}-{m:02}-{d:02} {:02}:{:02} · {} · {size}", at.rem_euclid(86_400) / 3600, at.rem_euclid(3600) / 60, v["reason"].as_str().unwrap_or(""));
                rows.push(Row { name, detail: None, ctl: button(&format!("studio:restore:{}", v["id"].as_i64().unwrap_or(0)), "Restore", false) });
            }
        }
        rows.push(row("Delete", None, button("studio:delete", "Delete", false)));
    }
    let title = match path {
        Some(p) if file["dirty"] == true => format!("● {p}"),
        Some(p) => p.to_string(),
        None => t("Editor"),
    };
    cards.push(Card { title: Some(title), rows });
    cards.push(Card { title: Some(t("AI")), rows: studio_ai_rows(x) });
    // Search in the project.
    let mut rows = vec![Row { name: t("Search in the project"), detail: None, ctl: field("studio:search", x["query"].as_str().unwrap_or(""), "Search in the project") }];
    if let Some(hits) = x["hits"].as_array() {
        if hits.is_empty() {
            rows.push(row("Nothing found.", None, Ctl::None));
        }
        for h in hits.iter().take(50) {
            let (p, line) = (h["path"].as_str().unwrap_or(""), h["line"].as_u64().unwrap_or(0));
            let text = h["text"].as_str().unwrap_or("").trim().chars().take(80).collect::<String>();
            rows.push(Row { name: format!("{p}:{line}"), detail: Some(text), ctl: button(&format!("studio:file:{p}"), "Open", false) });
        }
    }
    cards.push(Card { title: Some(t("Search")), rows });
    // The terminal: a command run in the project folder after Groovy's own question.
    let run = &x["run"];
    let mut rows = vec![Row {
        name: t("Run"),
        detail: Some(t("Commands run in the project folder only when you click Run, and stop after 10 minutes.")),
        ctl: Ctl::Field { key: "studio:cmd".into(), value: run["command"].as_str().unwrap_or("").into(), hint: "npm test".into(), secret: false, stored: false },
    }];
    if run["id"].is_u64() && run["done"] != true {
        rows.push(row("Stop", None, button("studio:stop", "Stop", true)));
    }
    if let Some(out) = run["output"].as_str() {
        let lines: Vec<&str> = out.lines().collect();
        let from = lines.len().saturating_sub(200);
        rows.extend(text_rows(&lines[from..].join("\n"), 200));
    }
    if let Some(code) = run["code"].as_i64() {
        rows.push(Row { name: tf("exit code {0}", &[("0", &code.to_string())]), detail: None, ctl: Ctl::None });
    }
    cards.push(Card { title: Some(t("Terminal")), rows });
    // git's views.
    let mut rows = vec![Row { name: t("Git"), detail: None, ctl: Ctl::None }];
    for (id, label) in [("status", "Status"), ("diff", "Diff"), ("log", "Log")] {
        rows.push(row(label, None, button(&format!("studio:git:{id}"), label, x["git"]["what"] == id)));
    }
    rows.push(Row { name: t("Commit message"), detail: None, ctl: field("studio:commit-msg", x["commitMsg"].as_str().unwrap_or(""), "Commit message") });
    for (id, label) in [("stage", "Stage all"), ("commit", "Commit"), ("push", "Push")] {
        rows.push(row(label, None, button(&format!("studio:gitdo:{id}"), label, false)));
    }
    if let Some(text) = x["git"]["text"].as_str() {
        rows.extend(text_rows(text, 200));
    }
    cards.push(Card { title: Some(t("Git")), rows });
    cards
}

// ── Set up speech (hub/pages/speechsetup.ts) ─────────────────────────────────

/// The guided setup: 1. the microphone and its level, 2. the engine and its model, 3. a five
/// second test and Done. `f.flow`: flow_status; `f.extra`: {"level": 0..1, "micError": "…",
/// "test": "…" (its line), "heard": true, "pending": "dictation" | "voice" | ""}.
fn speech_setup(s: &Value, f: &Facts) -> Vec<Card> {
    let p = prefs(s);
    let x = &f.extra;
    let mut mics = vec![(json!(""), t("System default"))];
    for m in f.flow["mics"].as_array().into_iter().flatten() {
        if let Some(n) = m["name"].as_str() {
            mics.push((json!(n), n.to_string()));
        }
    }
    if let Some(m) = p["mic"].as_str().filter(|m| !m.is_empty() && !mics.iter().any(|(v, _)| v == m)) {
        mics.push((json!(m), m.to_string()));
    }
    let level = x["level"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
    let mic_note = x["micError"].as_str().filter(|e| !e.is_empty()).map(|e| format!("⚠ {e}")).unwrap_or_else(|| t("Speak: the bar should move. If it doesn't, pick another microphone."));
    let mic = vec![
        row("Microphone", None, choice(s, "/_flow/mic", mics)),
        Row { name: mic_note, detail: None, ctl: Ctl::Meter { value: level, label: format!("{} %", (level * 100.0).round() as u32) } },
    ];
    let engines = vec![(json!("whisper"), t("Whisper (light, 99 languages)")), (json!("parakeet"), t("Parakeet: high accuracy (uses more memory)"))];
    let mut model = vec![row("Speech engine", None, choice(s, "/_flow/engine", engines))];
    let ready = f.flow["engineReady"] == true;
    if p["engine"] == "parakeet" {
        model.push(row("Parakeet uses about 670 MB while it listens: over Groovy's 400 MB limit. Whisper (light) keeps Groovy under it.", None, Ctl::None));
        let mut r = parakeet_row(f);
        let mb = f.flow["models"]["downloadMb"].as_f64().unwrap_or(0.0);
        if r.detail.as_deref() == Some(t("Speech model not downloaded").as_str()) {
            r.detail = Some(tf("The most accurate, offline, 25 languages. Downloaded once (about {0} MB).", &[("0", &format!("{mb:.0}"))]));
        }
        model.push(r);
    } else if ready {
        model.push(row("The Whisper model is ready.", None, Ctl::None));
    } else {
        model.push(row("Download a multilingual Whisper model (base or small) in Groovy → Voice calls.", None, button("page:listening", "Open Voice calls", false)));
    }
    let pending = x["pending"].as_str().unwrap_or("");
    let done_label = match pending {
        "voice" => "Done: turn on « Hey Groovy »",
        "dictation" => "Done: turn on dictation",
        _ => "Done",
    };
    let can_finish = x["heard"] == true || (p["speechSetupDone"] == true && ready);
    let test_line = x["test"].as_str().filter(|l| !l.is_empty()).map(str::to_string).unwrap_or_else(|| t("Press Test, then say a sentence. Five seconds."));
    let test = vec![
        Row { name: test_line, detail: None, ctl: button("setup-test", "Test (5 s)", true) },
        Row { name: String::new(), detail: None, ctl: if can_finish { button("setup-done", done_label, true) } else { Ctl::None } },
    ];
    vec![
        Card { title: Some(t("1. Microphone")), rows: mic },
        Card { title: Some(t("2. Speech model")), rows: model },
        Card { title: Some(t("3. Test")), rows: test },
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

// ── Voice (hub/pages/voice.ts) ────────────────────────────────────────────────
// Flow's prefs are edited as the settings' "_flow" member (the glue puts them
// there and saves them with flow_set_prefs, as the web's ctx.setPrefs does).

fn prefs(s: &Value) -> &Value {
    &s["_flow"]
}

/// Voice → Speaking: his voice, delivery, the microphone, how answers are spoken.
fn speaking(s: &Value, f: &Facts) -> Vec<Card> {
    let p = prefs(s);
    let kokoro = f.tts["offlineVoice"] == "kokoro" || f.tts["offlineVoice"].is_null() && p["offlineVoice"] == "kokoro";
    let (her, him) = if kokoro { (t("Heart"), t("Michael")) } else { ("Ivy".to_string(), "Leo".to_string()) };
    let voices = vec![(json!("fish"), "Fish Audio".to_string()), (json!("female"), her), (json!("male"), him), (json!("system"), t("Windows"))];
    let ready = |m: &Value| m["state"] == "ready";
    let offline_ready = if kokoro { ready(&f.tts["kokoro"]) } else { ready(&f.tts["light"]) };
    let offline_line = if offline_ready {
        "Used when Fish Audio can't answer"
    } else if kokoro {
        "Kokoro isn't downloaded yet"
    } else {
        "The light voice isn't downloaded yet"
    };
    let usage = if f.tts["fishKey"] == true { tf("About £{gbp} this month", &[("gbp", &format!("{:.2}", f.tts["monthGbp"].as_f64().unwrap_or(0.0)))]) } else { t("No key yet") };
    let speaks = match f.tts["speaking"].as_str() {
        Some("fish") => t("Groovy speaks with Fish Audio."),
        Some("kokoro") => t("Groovy speaks with Kokoro, offline."),
        _ => t("Groovy speaks with Windows' own voice."),
    };
    let mut mics = vec![(json!(""), t("System default"))];
    for m in f.flow["mics"].as_array().into_iter().flatten() {
        if let Some(n) = m["name"].as_str() {
            mics.push((json!(n), n.to_string()));
        }
    }
    if let Some(m) = p["mic"].as_str().filter(|m| !m.is_empty() && !mics.iter().any(|(v, _)| v == m)) {
        mics.push((json!(m), m.to_string()));
    }
    let recognition = if p["cloudSpeech"] == true { "Cloud first · small offline model as backup" } else { "On this PC only" };
    let mut answers = vec![
        row(
            "Where his voice is made",
            Some("On this PC needs no network. A cloud voice uses your own key, with this PC's voice as the backup."),
            choice(s, "/_flow/voiceMode", opts(&[("local", "On this PC"), ("cloud", "Cloud voice")])),
        ),
        row("Groovy answers out loud", None, choice(s, "/_flow/voiceOutput", vec![(json!("system"), t("System voice")), (json!("elevenlabs"), "ElevenLabs".into()), (json!("off"), t("Text only"))])),
    ];
    if p["voiceOutput"] == "elevenlabs" {
        answers.push(row("Voice", None, choice(s, "/_flow/voiceGender", opts(&[("female", "Female"), ("male", "Male")]))));
        // voice.ts's keyBox: masked, stored in the credential store, never read back.
        answers.push(row("ElevenLabs key", None, secret("elevenlabs-api-key", f.extra["eleven"] == true, "ElevenLabs key")));
    }
    vec![
        Card {
            title: Some(t("Voice")),
            rows: vec![
                Row { name: t("Hear how Groovy sounds"), detail: Some(speaks), ctl: Ctl::None },
                row("Voice", None, choice(s, "voice", voices)),
                row("Play the test phrase", None, button("voice-test", "Play the test phrase", true)),
            ],
        },
        Card {
            title: Some(t("Delivery")),
            rows: vec![
                row("Speed", None, choice(s, "speed", SPEEDS.iter().map(|v| (json!(v), format!("{v:.2}×"))).collect())),
                row("Offline voice", Some(offline_line), choice(s, "/_flow/offlineVoice", opts(&[("light", "Light voice (smaller, faster)"), ("kokoro", "Kokoro (richer, uses more memory)")]))),
            ],
        },
        fish_card(s, f, usage),
        Card {
            title: Some(t("Listening")),
            rows: vec![
                row("Microphone", Some("The one Groovy listens to"), choice(s, "/_flow/mic", mics)),
                row("Speech recognition", Some(recognition), button("page:dictation", "Change", false)),
            ],
        },
        Card { title: Some(t("Answers")), rows: answers },
    ]
}

/// voice.ts's groovyVoiceCard: the Fish Audio key, the voice ID, the model and its test.
/// `f.extra`: {"eleven": the ElevenLabs key is stored, "fishTest": "…" while testing or its error}.
fn fish_card(s: &Value, f: &Facts, usage: String) -> Card {
    let p = prefs(s);
    let mut models: Vec<(Value, String)> = f.tts["fishModels"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|m| (json!(m), m.to_string())).collect();
    if models.is_empty() {
        models.push((json!("s2-pro"), "s2-pro".into()));
    }
    if let Some(m) = p["fishModel"].as_str().filter(|m| !m.is_empty() && !models.iter().any(|(v, _)| v == m)) {
        models.push((json!(m), m.to_string()));
    }
    let key = f.tts["fishKey"] == true;
    let mut rows = vec![];
    if let Some(note) = f.tts["fishNote"].as_str().filter(|n| !n.is_empty()) {
        rows.push(Row { name: format!("⚠ {note}"), detail: None, ctl: Ctl::None });
    }
    rows.push(Row {
        name: t("Fish Audio key"),
        detail: Some(tf("Your own key, kept in the {store}. Fish Audio bills by text length; its terms apply.", &[("store", "Windows Credential Manager")])),
        ctl: secret("fish-audio-api-key", key, "Fish Audio key"),
    });
    rows.push(row("Voice ID", Some("The model ID on the voice's page at fish.audio."), Ctl::Field { key: "/_flow/fishVoice".into(), value: p["fishVoice"].as_str().unwrap_or("").to_string(), hint: t("Voice ID from fish.audio"), secret: false, stored: false }));
    rows.push(row("Model", None, choice(s, "/_flow/fishModel", models)));
    let test = f.extra["fishTest"].as_str().filter(|x| !x.is_empty()).map(str::to_string);
    let detail = if key { Some(tf("About £{gbp} this month ({chars} characters sent)", &[("gbp", &format!("{:.2}", f.tts["monthGbp"].as_f64().unwrap_or(0.0))), ("chars", &f.tts["monthChars"].as_u64().unwrap_or(0).to_string())])) } else { Some(usage) };
    rows.push(Row { name: t("Test voice"), detail: test.or(detail), ctl: button("fish-test", "Test voice", false) });
    Card { title: Some("Fish Audio".into()), rows }
}

/// flowsettings.ts's modelsControl: Parakeet's Download, its progress, Retry, and Remove (twice).
/// `f.flow["models"]["parakeet"]`: {state: missing | downloading | failed | ready, fraction, error};
/// `f.extra["removeModels"]`: Remove pressed once.
pub fn parakeet_row(f: &Facts) -> Row {
    let m = &f.flow["models"]["parakeet"];
    let name = t("Parakeet, on your computer");
    match m["state"].as_str() {
        Some("ready") => Row {
            name,
            detail: Some(t("Speech model ready")),
            ctl: if f.extra["removeModels"] == true { button("models-remove", "Remove the models", true) } else { Ctl::Button { id: "models-remove".into(), label: format!("✓ {}", t("Installed")), primary: false } },
        },
        Some("downloading") => {
            let frac = m["fraction"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
            Row { name, detail: Some(tf("Downloading… {pct}%", &[("pct", &((frac * 100.0).round() as u32).to_string())])), ctl: Ctl::Meter { value: frac, label: format!("{} %", (frac * 100.0).round() as u32) } }
        }
        Some("failed") => Row { name, detail: m["error"].as_str().map(str::to_string), ctl: button("models-download", "Retry", true) },
        _ => Row { name, detail: Some(t("Speech model not downloaded")), ctl: button("models-download", "Download", true) },
    }
}

/// The speed's steps (the web's slider runs 0.5 to 2).
pub const SPEEDS: [f64; 5] = [0.75, 1.0, 1.25, 1.5, 2.0];

/// Voice → Listening & calls: « Hey Groovy », the check, privacy.
fn listening(s: &Value, f: &Facts) -> Vec<Card> {
    let ok = &f.ok;
    let mark = |good: bool, text: String| Row { name: format!("{} {text}", if good { "✓" } else { "✗" }), detail: None, ctl: Ctl::None };
    let mic = ok["mic"].as_str().filter(|m| !m.is_empty()).map(str::to_string).unwrap_or_else(|| t("the default microphone"));
    let on = ok["on"] == true;
    let name = s["assistant"]["name"].as_str().unwrap_or("Groovy");
    let mut main = vec![
        row("Listen for « Hey Groovy »", Some("The microphone stays open; only what follows « Hey Groovy » goes further."), toggle(s, "/_flow/voice")),
        parakeet_row(f),
    ];
    if name != "Groovy" && !name.is_empty() {
        main.push(Row { name: t("Also wake to his name"), detail: Some(tf("Say “{name}” or “Hey {name}” as well as « Hey Groovy ».", &[("name", name)])), ctl: toggle(s, "/wakeToName") });
    }
    vec![
        Card { title: Some(t("Listening")), rows: main },
        Card {
            title: Some(t("Check")),
            rows: vec![
                mark(on, if on { if ok["listening"] == true { t("« Hey Groovy » is on and listening") } else { t("« Hey Groovy » is on, not listening yet") } } else { t("« Hey Groovy » is off") }),
                mark(
                    ok["micError"].is_null() && !mic.is_empty(),
                    match ok["micError"].as_str() {
                        Some(e) => tf("Microphone “{mic}” didn't open: {error}", &[("mic", &mic), ("error", e)]),
                        None => tf("Listening to “{mic}”", &[("mic", &mic)]),
                    },
                ),
                mark(ok["speech"] == true, if ok["speech"] == true { t("Speech model ready") } else { t("Speech model not downloaded") }),
                mark(
                    ok["ai"].is_string(),
                    match ok["ai"].as_str() {
                        Some(a) => tf("AI: {name}", &[("name", a)]),
                        None => t("No AI: music, volume, the time, timers and opening apps still work"),
                    },
                ),
                row("Test Hey Groovy", Some("Shows each step of the next « Hey Groovy »."), button("ok-test", "Test Hey Groovy", false)),
            ],
        },
        Card {
            title: Some(t("Privacy")),
            rows: vec![
                row("Your voice never leaves this computer: Parakeet turns it into text here. What follows « Hey Groovy » is answered by the local model; it goes to Anthropic only if you chose Claude as the brain, and to ElevenLabs only if you picked it for the answers.", None, Ctl::None),
                row("An email is never sent by Groovy: your mail app opens with it written, and you send it.", None, Ctl::None),
            ],
        },
        calls(s, &f.extra["calls"]),
    ]
}

/// settings/voice.ts's MODELS: Whisper's models.
pub const WHISPER_MODELS: [(&str, &str); 6] = [
    ("base", "Base · 99 languages · 155 MB"),
    ("base.en", "Base · English · 155 MB"),
    ("tiny", "Tiny · 99 languages · fastest · 98 MB"),
    ("tiny.en", "Tiny · English · fastest · 98 MB"),
    ("small", "Small · 99 languages · most accurate · 358 MB"),
    ("moonshine-tiny.en", "Moonshine tiny · English · lightest · 124 MB"),
];

/// Listening → Calls and recognition (settings/voice.ts's voiceSection, the call options):
/// the call's own switches, instant voice and the summary; what the island shows while
/// listening; with Whisper its model. `c`: {"instant": instant_voice_options, "installed":
/// voice_status's models, "whisper": Whisper is the engine, "downloading": a model, "message"}.
fn calls(s: &Value, c: &Value) -> Card {
    let mut rows = vec![];
    rows.push(row("Keep talking, like a call", Some("After “Hey Groovy” he keeps listening after each answer until you say “bye” or go quiet. The microphone button in the chat starts a call too."), toggle(s, "/voiceCall")));
    rows.push(row("Read answers aloud", None, toggle(s, "/voiceSpeak")));
    rows.push(row("Let me interrupt him", Some("Speak over him and he stops to listen. Use headphones, or he may hear himself."), toggle(s, "/voiceInterrupt")));
    // Only the real-time voices with a key are offered (the web disables the others).
    let have: Vec<&str> = c["instant"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut options = vec![(json!("off"), t("Off: Groovy's own voice"))];
    for (id, name) in [("openai", "OpenAI Realtime"), ("gemini", "Gemini Live")] {
        if have.contains(&id) || s["instantVoice"] == id {
            options.push((json!(id), name.to_string()));
        }
    }
    rows.push(row("Instant voice", Some("With an OpenAI or Gemini key, a real-time voice model answers in a conversation: faster and more natural. If it can't connect, Groovy's own voice takes over."), choice(s, "/instantVoice", options)));
    rows.push(row("Save a summary of each conversation", None, toggle(s, "/callSummary")));
    rows.push(row("While listening, show", Some("Badge keeps the island as it is with a small timer; Live strip shrinks it to Groovy, your voice and Stop."), choice(s, "/listeningView", opts(&[("badge", "Badge"), ("strip", "Live strip")]))));
    if c["whisper"] == true {
        let model = s["voiceModel"].as_str().filter(|m| WHISPER_MODELS.iter().any(|w| w.0 == *m)).unwrap_or("base");
        let at = WHISPER_MODELS.iter().position(|w| w.0 == model).unwrap_or(0);
        rows.push(Row {
            name: t("Speech model"),
            detail: Some(t("Speech is turned into text on this computer: no audio leaves it. The model is downloaded once from Hugging Face (whisper.cpp).")),
            ctl: Ctl::Choice { key: "/voiceModel".into(), options: WHISPER_MODELS.iter().map(|w| (json!(w.0), w.1.to_string())).collect(), at },
        });
        let installed = c["installed"].as_array().is_some_and(|l| l.iter().any(|m| m == model));
        let ctl = if c["downloading"].is_string() {
            Ctl::None
        } else if installed {
            button("whisper-remove", "Remove", false)
        } else {
            button("whisper-download", "Download", true)
        };
        let name = if c["downloading"].is_string() { t("Downloading…") } else if installed { t("Ready") } else { t("Download") };
        rows.push(Row { name, detail: c["message"].as_str().filter(|m| !m.is_empty()).map(str::to_string), ctl });
    }
    Card { title: Some(t("Calls and recognition")), rows }
}

// ── Brains (settings/brains.ts, settings/signin.ts) ──────────────────────────

/// settings/brains.ts's CLOUDS: the brains of the Auto order, and what kind each is.
pub const CLOUDS: [(&str, &str, &str); 7] = [
    ("anthropic", "Claude", n_("cloud")),
    ("google", "Gemini", n_("free")),
    ("openai", "OpenAI", n_("cloud")),
    ("openrouter", "OpenRouter", n_("cloud")),
    ("claude-code", "Claude Code", n_("subscription")),
    ("codex", "Codex", n_("subscription")),
    ("gemini-cli", "Gemini (sign-in)", n_("subscription")),
];

/// The API-key brains: id, name, line.
const KEYED: [(&str, &str, &str); 4] = [
    ("anthropic", "Claude", n_("Your API key · the chat and quick jobs")),
    ("google", "Gemini", n_("Free tier · resets daily")),
    ("openai", "OpenAI", n_("Your API key")),
    ("openrouter", "OpenRouter", n_("Many models with one key")),
];

/// The subscriptions (signin.ts's ACCOUNTS): id, name, line, the tool.
const PLANS: [(&str, &str, &str, &str); 3] = [
    ("claude-code", n_("Claude subscription"), n_("Used through Claude Code"), "Claude Code"),
    ("codex", n_("ChatGPT subscription"), n_("Used through Codex"), "Codex"),
    ("gemini-cli", n_("Google account (Gemini)"), n_("Used through the Gemini command-line tool"), "Gemini CLI"),
];

/// brains.ts's autoOrder: the user's order, then any brain not in it.
pub fn auto_order(saved: &[String]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = saved.iter().filter_map(|id| CLOUDS.iter().find(|c| c.0 == id).map(|c| c.0)).collect();
    out.dedup();
    out.extend(CLOUDS.iter().map(|c| c.0).filter(|id| !saved.iter().any(|s| s == id)));
    out
}

/// brains.ts's moveUp: `id` one place earlier.
pub fn move_up(order: &[&'static str], id: &str) -> Vec<&'static str> {
    let mut o = order.to_vec();
    if let Some(i) = o.iter().position(|x| *x == id).filter(|i| *i > 0) {
        o.swap(i - 1, i);
    }
    o
}

fn saved_order(s: &Value) -> Vec<String> {
    s["assistant"]["brainOrder"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// A tool not on this PC: its install steps and Install and sign in, then each step as it runs.
/// `st`: {"steps": [..] | null while asked, "node": true when Node.js can't be installed here,
/// "state": brain_install_state's answer while it runs, "error": why it stopped}.
fn install_row(id: &str, tool: &str, st: &Value) -> (String, Ctl) {
    let state = &st["state"];
    if state["running"] == true {
        let (n, m) = (state["step"].as_u64().unwrap_or(1).to_string(), state["steps"].as_u64().unwrap_or(1).to_string());
        let what = if state["kind"] == "node" {
            tf("Installing Node.js, which {tool} needs (step {n} of {m})…", &[("tool", tool), ("n", &n), ("m", &m)])
        } else {
            tf("Installing {tool} (step {n} of {m})…", &[("tool", tool), ("n", &n), ("m", &m)])
        };
        let line = state["line"].as_str().filter(|l| !l.is_empty()).map(|l| format!("\n{l}")).unwrap_or_default();
        return (format!("{what}{line}"), Ctl::None);
    }
    if let Some(e) = st["error"].as_str() {
        return (tf("The install didn't finish: {error}", &[("error", e)]), button(&format!("install:{id}"), "Try again", false));
    }
    if st["node"] == true {
        return (tf("{tool} needs Node.js, and Groovy can't install it on this PC. Install Node.js LTS from nodejs.org, then press Sign in again.", &[("tool", tool)]), button("nodejs", "Open nodejs.org", false));
    }
    let steps = st["steps"].as_array().map(|l| l.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n")).unwrap_or_default();
    let missing = tf("{tool} isn't on this PC yet. To sign in, Groovy installs it with its maker's official installer:", &[("tool", tool)]);
    (format!("{missing}\n{steps}\n{}", t("Windows may ask for your permission.")), button(&format!("install:{id}"), "Install and sign in", true))
}

/// AI → Brains: keys, subscriptions and their sign-in, the Auto order, switching and the brain per job.
fn brains(s: &Value, f: &Facts) -> Vec<Card> {
    let keyed = KEYED
        .iter()
        .map(|(id, name, line)| {
            let has = f.keys[*id] == true;
            // The key is typed here (masked) and stored as the web's secretField stores it.
            Row { name: format!("{name} · {}", if has { t("Connected") } else { t("Not set up") }), detail: Some(t(line)), ctl: secret(&format!("{id}-api-key"), has, "API key") }
        })
        .collect();
    let plans = PLANS
        .iter()
        .map(|(id, name, line, tool)| {
            let a = f.accounts.as_array().and_then(|l| l.iter().find(|a| a["id"] == *id));
            let (detail, ctl) = match a {
                None => (t("Loading…"), Ctl::None),
                Some(a) if a["signingIn"] == true => (t("Finish signing in in your browser. Groovy notices by itself."), button(&format!("cancel:{id}"), "Cancel", false)),
                Some(a) if a["signedIn"] == true => {
                    let who = match a["account"].as_str() {
                        Some(acc) => tf("Signed in as {account}", &[("account", acc)]),
                        None => t("Signed in"),
                    };
                    let plan = a["plan"].as_str().map(|p| format!(" · {p}")).unwrap_or_default();
                    let sure = f.sign_out.as_deref() == Some(*id);
                    (format!("{who}{plan}"), button(&format!("signout:{id}"), if sure { "Sign out?" } else { "Sign out" }, sure))
                }
                Some(a) if a["installed"] == true => (t(line), button(&format!("signin:{id}"), "Sign in", true)),
                // Installing first, with the user's yes (signin.ts's askToInstall / followInstall).
                Some(_) => install_row(id, tool, &f.install[*id]),
            };
            Row { name: t(name), detail: Some(detail), ctl }
        })
        .collect();
    let order = auto_order(&saved_order(s));
    let mut steps: Vec<Row> = order
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let (_, name, kind) = CLOUDS.iter().find(|c| c.0 == *id).copied().unwrap_or(("", "", ""));
            Row { name: format!("{}. {name}", i + 1), detail: Some(t(kind)), ctl: if i == 0 { Ctl::None } else { button(&format!("up:{id}"), "Move up", false) } }
        })
        .collect();
    steps.push(Row { name: format!("{}. {}", order.len() + 1, t("On this PC")), detail: Some(t("this PC")), ctl: Ctl::None });
    let mut jobs_brains = vec![(json!("auto"), t("Auto order"))];
    jobs_brains.extend(CLOUDS.iter().map(|(id, name, _)| (json!(id), name.to_string())));
    jobs_brains.push((json!("local"), t("On this PC")));
    let chat = vec![(json!("anthropic"), "Claude".to_string()), (json!("google"), "Gemini".into()), (json!("openai"), "OpenAI".into()), (json!("openrouter"), "OpenRouter".into()), (json!("llamacpp"), t("On this PC"))];
    vec![
        Card { title: Some(t("Cloud")), rows: keyed },
        Card { title: Some(t("Subscriptions")), rows: plans },
        Card { title: Some(t("Auto order")), rows: steps },
        Card {
            title: Some(t("Model per job")),
            rows: vec![
                row("Switch when a limit is hit", Some("Moves to the next brain and tells you"), toggle(s, "/assistant/switchOnLimit")),
                row("Chat", None, choice(s, "/chatProvider", chat)),
                row("Writing", Some("Dictation clean-up, notes and call summaries"), choice(s, "/assistant/jobBrains/writing", jobs_brains.clone())),
                row("Commands", Some("« Hey Groovy »"), choice(s, "/assistant/jobBrains/commands", jobs_brains)),
            ],
        },
        local_models(s, f),
    ]
}

/// settings/main.ts's LOCAL: id, name, the settings' address key, the usual address.
pub const LOCAL: [(&str, &str, &str, &str); 3] = [
    ("ollama", "Ollama", "ollamaUrl", "http://127.0.0.1:11434"),
    ("lmstudio", "LM Studio", "lmstudioUrl", "http://127.0.0.1:1234"),
    ("custom", n_("OpenAI-compatible"), "customUrl", ""),
];

/// providers.ts's urlExposure, as the hint under an address (main.ts's exposureNotice).
pub fn exposure_note(url: &str, with_key: bool) -> Option<String> {
    let text = url.trim();
    if text.is_empty() {
        return Some(t("Nothing leaves your PC: the server runs on this computer."));
    }
    let parsed = reqwest::Url::parse(&if text.contains("://") { text.to_string() } else { format!("http://{text}") }).ok();
    let Some(u) = parsed.filter(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some_and(|h| !h.is_empty()) && u.username().is_empty() && u.password().is_none()) else {
        return Some(t("Not a valid http:// or https:// address."));
    };
    Some(if crate::net::is_loopback_url(&u) {
        t("Nothing leaves your PC: the server runs on this computer.")
    } else if u.scheme() == "https" {
        t("This address is another machine: what you ask is sent to it.")
    } else if with_key {
        t("Warning: the key would be sent unencrypted (http://) to another machine. Use https://, or a server on this computer.")
    } else {
        t("This address is another machine, over plain http: what you ask travels unencrypted.")
    })
}

/// Brains → Local models (main.ts's localSection): each server connected (its address, Use in
/// chat, Disconnect) or not (its address typed, Connect; the custom one's optional key).
/// `f.extra["local"]`: {"<id>": {"url": typed, "status": "…", "busy": true}}, "customKey": stored.
fn local_models(s: &Value, f: &Facts) -> Card {
    let x = &f.extra["local"];
    let mut rows = vec![Row { name: t("Chat with a model you run yourself: Ollama or LM Studio (leave the address empty for the usual one on this computer), or any server that speaks the OpenAI API, such as vLLM or llama.cpp. Once connected, pick it above the chat box."), detail: None, ctl: Ctl::None }];
    let custom_key = f.extra["customKey"] == true;
    for (id, name, field, usual) in LOCAL {
        let name = if id == "custom" { t(name) } else { name.to_string() };
        let url = s[field].as_str().unwrap_or("");
        let st = &x[id];
        if !url.is_empty() {
            let in_use = s["chatProvider"] == id;
            rows.push(Row {
                name: format!("● {name}"),
                detail: Some([Some(url.to_string()), exposure_note(url, id == "custom" && custom_key)].into_iter().flatten().collect::<Vec<_>>().join(" · ")),
                ctl: if in_use { Ctl::Button { id: format!("local-use:{id}"), label: t("In use"), primary: false } } else { button(&format!("local-use:{id}"), "Use in chat", true) },
            });
            rows.push(Row { name: String::new(), detail: None, ctl: button(&format!("local-off:{id}"), "Disconnect", false) });
            continue;
        }
        let typed = st["url"].as_str().unwrap_or("");
        let status = st["status"].as_str().filter(|x| !x.is_empty()).map(str::to_string);
        let note = exposure_note(if typed.is_empty() { usual } else { typed }, id == "custom" && custom_key);
        rows.push(Row {
            name,
            detail: status.or(note),
            ctl: Ctl::Field { key: format!("local-url:{id}"), value: typed.to_string(), hint: if usual.is_empty() { "https://llm.example.com".into() } else { usual.to_string() }, secret: false, stored: false },
        });
        if id == "custom" {
            rows.push(Row { name: String::new(), detail: None, ctl: secret("local-key", custom_key, "API key (optional)") });
        }
        rows.push(Row { name: String::new(), detail: None, ctl: if st["busy"] == true { Ctl::Button { id: "local-busy".into(), label: t("Connecting…"), primary: false } } else { button(&format!("local-connect:{id}"), "Connect", true) } });
    }
    Card { title: Some(t("Local models")), rows }
}

// ── Permissions (settings/permissions.ts) ────────────────────────────────────
// The tools' permissions are edited as the "_perms" member ({tool: "allow" | "ask" | "deny"}),
// which the glue fills from tools_list and saves with tools::set_permission.

/// permissions.ts's GROUPS, in order; a tool not listed lands in "Other".
pub const GROUPS: [(&str, &[&str]); 6] = [
    (n_("Web and browser"), &["open_url", "web_search", "browser", "browser_click"]),
    (n_("Apps and windows"), &["open_app", "close_app", "windows", "type_text"]),
    (n_("Files and folders"), &["open_folder", "recent_files", "search_files"]),
    (n_("Sound and music"), &["sound", "spotify_play", "discord"]),
    (n_("Your information"), &["reminders", "mail", "system_status", "clipboard", "set_clipboard"]),
    (n_("Windows settings"), &["system_settings"]),
];

const OUTCOMES: [(&str, &str); 7] = [
    ("done", n_("Done")),
    ("failed", n_("Failed")),
    ("asked", n_("Asked you")),
    ("approved", n_("You said yes")),
    ("declined", n_("You said no")),
    ("denied by setting", n_("Blocked: it's off")),
    ("permission changed", n_("Permission changed")),
];

/// permissions.ts's grouped(): the tools by group, unknown ones in "Other", empty groups left out.
pub fn grouped(tools: &[Value]) -> Vec<(&'static str, Vec<&Value>)> {
    let known: Vec<&str> = GROUPS.iter().flat_map(|(_, ids)| ids.iter().copied()).collect();
    let mut out: Vec<(&'static str, Vec<&Value>)> = GROUPS.iter().map(|(g, ids)| (*g, ids.iter().filter_map(|id| tools.iter().find(|x| x["id"] == *id)).collect())).collect();
    let other: Vec<&Value> = tools.iter().filter(|x| !known.iter().any(|k| x["id"] == *k)).collect();
    if !other.is_empty() {
        out.push((n_("Other"), other));
    }
    out.retain(|(_, l)| !l.is_empty());
    out
}

/// permissions.ts's summary(): how many are allowed, ask, off.
pub fn summary(tools: &[Value]) -> (usize, usize, usize) {
    let n = |p: &str| tools.iter().filter(|x| x["permission"] == p).count();
    (n("allow"), n("ask"), n("deny"))
}

/// The tools changed from what is recommended (Reset all puts them back).
pub fn changed(tools: &[Value]) -> Vec<(String, String)> {
    tools
        .iter()
        .filter(|x| x["permission"] != x["default"] && !(x["alwaysAsks"] == true && x["default"] == "allow"))
        .filter_map(|x| Some((x["id"].as_str()?.to_string(), x["default"].as_str()?.to_string())))
        .collect()
}

/// Computer → Permissions: each tool's Allowed / Ask every time / Off, and the activity log.
fn permissions(s: &Value, f: &Facts) -> Vec<Card> {
    let tools = f.tools.as_array().cloned().unwrap_or_default();
    let (a, q, d) = summary(&tools);
    let line = [tf("{0} allowed", &[("0", &a.to_string())]), tf("{0} ask every time", &[("0", &q.to_string())]), tf("{0} off", &[("0", &d.to_string())])].join(" · ");
    let mut cards = vec![Card {
        title: None,
        rows: vec![
            row("What Groovy may do on this computer when you ask in the chat or by voice. He never does these on his own.", None, Ctl::None),
            Row { name: line, detail: None, ctl: if changed(&tools).is_empty() { Ctl::None } else { button("perm-reset", "Reset all to recommended", false) } },
        ],
    }];
    for (group, list) in grouped(&tools) {
        let rows = list
            .iter()
            .filter_map(|x| {
                let id = x["id"].as_str()?;
                let mut opts = vec![(json!("allow"), t("Allowed")), (json!("ask"), t("Ask every time")), (json!("deny"), t("Off"))];
                if x["alwaysAsks"] == true {
                    // Closing apps always asks first: unsaved work could be lost.
                    opts.remove(0);
                }
                let def = match x["default"].as_str() {
                    Some("allow") => t("Allowed"),
                    Some("deny") => t("Off"),
                    _ => t("Ask every time"),
                };
                let note = if x["permission"] == x["default"] || x["alwaysAsks"] == true { t("Recommended") } else { tf("Changed. Recommended: {0}", &[("0", &def)]) };
                let desc = x["description"].as_str().map(t).unwrap_or_default();
                Some(Row { name: t(x["label"].as_str().unwrap_or(id)), detail: Some(format!("{desc} {note}").trim().to_string()), ctl: choice(s, &format!("/_perms/{id}"), opts) })
            })
            .collect();
        cards.push(Card { title: Some(t(group)), rows });
    }
    let mut log: Vec<Row> = f
        .log
        .as_array()
        .into_iter()
        .flatten()
        .take(8)
        .map(|e| {
            let tool = e["tool"].as_str().unwrap_or("");
            let who = tools.iter().find(|x| x["id"] == tool).and_then(|x| x["label"].as_str()).map(t).unwrap_or_else(|| tool.to_string());
            let outcome = e["outcome"].as_str().unwrap_or("");
            let what = OUTCOMES.iter().find(|o| o.0 == outcome).map(|o| t(o.1)).unwrap_or_else(|| outcome.to_string());
            let args = e["args"].as_str().unwrap_or("");
            let detail: String = args.chars().take(119).collect();
            Row { name: format!("{who} · {what}"), detail: (!detail.is_empty()).then_some(detail), ctl: Ctl::None }
        })
        .collect();
    if log.is_empty() {
        log.push(row("Nothing yet. Everything Groovy does with these permissions shows up here.", None, Ctl::None));
    }
    log.push(row("Clear the log", None, button("log-clear", if f.clear_log { "Click again to clear" } else { "Clear the log" }, f.clear_log)));
    cards.push(Card { title: Some(t("Activity log")), rows: log });
    cards.push(agents_allowed(&f.skills["list"]));
    cards
}

/// permissions.ts's PLAIN: an agent's tool in plain words.
const PLAIN_TOOLS: [(&str, &str); 9] = [
    ("Bash", n_("Run commands in a terminal")),
    ("Read", n_("Read files")),
    ("Write", n_("Create and change files")),
    ("Edit", n_("Create and change files")),
    ("MultiEdit", n_("Create and change files")),
    ("Glob", n_("Look through files")),
    ("Grep", n_("Look through files")),
    ("WebFetch", n_("Open web pages")),
    ("WebSearch", n_("Search the web")),
];

/// permissions.ts's plainTool: "Bash(npm test)" → "Run commands in a terminal: npm test".
pub fn plain_tool(tool: &str) -> String {
    let tool = tool.trim();
    let (base, arg) = match tool.split_once('(') {
        Some((b, rest)) if rest.ends_with(')') => (b, Some(&rest[..rest.len() - 1])),
        Some(_) => return tool.to_string(),
        None => (tool, None),
    };
    if !base.chars().all(|c| c.is_ascii_alphabetic()) || base.is_empty() {
        return tool.to_string();
    }
    match PLAIN_TOOLS.iter().find(|(k, _)| *k == base) {
        Some((_, plain)) => match arg {
            Some(a) => format!("{}: {a}", t(plain)),
            None => t(plain),
        },
        None => tool.to_string(),
    }
}

/// permissions.ts's agentTools: each tool a skill lets coding agents use without asking, in
/// plain words, sorted by the tool, with the skills that allow it. `list`: skills_list's views.
pub fn agent_tools(list: &Value) -> Vec<(String, String, Vec<String>)> {
    let mut by: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for s in list.as_array().into_iter().flatten() {
        let name = s["name"].as_str().unwrap_or("").to_string();
        for tool in s["allowedTools"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            by.entry(tool.to_string()).or_default().push(name.clone());
        }
    }
    by.into_iter().map(|(tool, names)| (plain_tool(&tool), tool, names)).collect()
}

/// Permissions → Coding agents: allowed by skills (the shown project's skills, as Skills reads them).
fn agents_allowed(list: &Value) -> Card {
    let mut rows = vec![row("Some skills let your coding agent (Claude Code, Codex…) do things without asking you. These are the agent's permissions, not Groovy's: to change them, edit or remove the skill.", None, Ctl::None)];
    if list.is_null() {
        rows.push(row("Loading…", None, Ctl::None));
    } else {
        let tools = agent_tools(list);
        if tools.is_empty() {
            rows.push(row("No skill in this project lets an agent skip asking.", None, Ctl::None));
        }
        for (plain, tool, names) in tools {
            let mut detail = String::new();
            if plain != tool {
                detail.push_str(&tool);
                detail.push_str(" · ");
            }
            detail.push_str(&t("Allowed without asking by:"));
            detail.push(' ');
            detail.push_str(&names.join(", "));
            rows.push(Row { name: plain, detail: Some(detail), ctl: button("page:skills", "Skills", false) });
        }
    }
    Card { title: Some(t("Coding agents: allowed by skills")), rows }
}

// ── Skills (hub/pages/skills.ts) ──────────────────────────────────────────────

/// AI → Skills: the project, its installed skills (Remove, twice), check, update all, undo.
/// Adding from GitHub is native too (from_github); suggestions and the editor open the web page.
fn skills(f: &Facts) -> Vec<Card> {
    let k = &f.skills;
    let projects: Vec<(Value, String)> = k["projects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p.as_str())
        .map(|p| (json!(p), p.rsplit(['\\', '/']).next().unwrap_or(p).to_string()))
        .collect();
    let mut head = vec![row(
        "A skill is a small folder of instructions (a SKILL.md file) that coding agents such as Claude Code and Codex read to learn a task. Groovy puts skills in a project folder, and the agent uses them when you work there.",
        None,
        Ctl::None,
    )];
    if projects.is_empty() {
        head.push(row("Pick a project folder to see its skills.", None, button("skills-pick", "Pick a folder…", true)));
        return vec![Card { title: None, rows: head }];
    }
    let at = projects.iter().position(|(v, _)| *v == k["project"]).unwrap_or(0);
    head.push(Row { name: t("Project"), detail: None, ctl: Ctl::Choice { key: "skills:project".into(), options: projects, at } });
    if let Some(m) = k["message"].as_str().filter(|m| !m.is_empty()) {
        head.push(Row { name: m.to_string(), detail: None, ctl: Ctl::None });
    }
    let tools = vec![
        row("Check for updates", None, button("skills-check", "Check for updates", false)),
        row("Update all", None, button("skills-update", "Update all", false)),
        row("Undo last change", None, button("skills-undo", "Undo last change", false)),
        row("Pick a project folder to see its skills.", None, button("skills-pick", "Pick a folder…", false)),
    ];
    let list: Vec<Row> = match k["list"].as_array() {
        None => vec![row("Loading…", None, Ctl::None)],
        Some(l) if l.is_empty() => vec![row("No skills in this project yet.", None, Ctl::None)],
        Some(l) => l
            .iter()
            .filter_map(|sk| {
                let name = sk["name"].as_str()?;
                let desc = sk["description"].as_str().filter(|d| !d.is_empty()).map(str::to_string).unwrap_or_else(|| t("No description: its SKILL.md doesn't say what it does."));
                let from = match (sk["source"].as_str(), sk["sourceType"].as_str()) {
                    (Some(src), Some("local")) => tf("From a folder: {0}", &[("0", src)]),
                    (Some(src), _) => tf("From {0}", &[("0", src)]),
                    _ => t("Made in this project"),
                };
                // Twice: the second press is "Remove {name}?", as the web asks.
                let sure = k["remove"] == name;
                let detail = if sure { t("Groovy keeps a copy first, so Undo brings it back.") } else { format!("{desc} · {from}") };
                let label = if sure { tf("Remove {0}?", &[("0", name)]) } else { t("Remove") };
                Some(Row { name: name.to_string(), detail: Some(detail), ctl: Ctl::Button { id: format!("skill-remove:{name}"), label, primary: sure } })
            })
            .collect(),
    };
    vec![Card { title: None, rows: head }, Card { title: Some(t("Installed")), rows: list }, from_github(k), Card { title: None, rows: tools }]
}

/// Skills → From GitHub (skills.ts's drawAdd and drawScan): the repository typed in, Look for
/// skills, then each skill found with what it is, its files and its own Add (skills_install with
/// the token its scan gave, as the web's addPicked does one skill at a time).
/// `k["scan"]`: skills_scan_repo's RepoScan; `k["installed"]`: the names already there.
fn from_github(k: &Value) -> Card {
    let mut rows = vec![
        row("Paste a repository (owner/repo or its github.com link). To take only part of it, add the folder: owner/repo/skills/pdf. No account or token needed.", None, Ctl::None),
        Row {
            name: t("GitHub repository"),
            detail: None,
            ctl: Ctl::Field { key: "skills:repo".into(), value: k["repo"].as_str().unwrap_or("").to_string(), hint: "anthropics/skills".into(), secret: false, stored: false },
        },
    ];
    let scan = &k["scan"];
    if let Some(found) = scan["skills"].as_array() {
        let repo = scan["repo"].as_str().unwrap_or("");
        let folder = scan["folder"].as_str().unwrap_or("");
        let at = if folder.is_empty() { repo.to_string() } else { format!("{repo}/{folder}") };
        rows.push(Row { name: tf("{0} skills in {1}.", &[("0", &found.len().to_string()), ("1", &at)]), detail: None, ctl: Ctl::None });
        let have = |n: &str| k["list"].as_array().is_some_and(|l| l.iter().any(|s| s["name"] == n));
        for (i, sk) in found.iter().enumerate() {
            let Some(name) = sk["skill"].as_str() else { continue };
            let desc = sk["frontmatter"]["description"].as_str().map(str::to_string).unwrap_or_else(|| t("No description: its SKILL.md doesn't say what it does."));
            let files = sk["files"].as_array().map_or(0, Vec::len) + 1;
            let mut detail = format!("{desc} · {}", tf("{0} files · {1}", &[("0", &files.to_string()), ("1", repo)]));
            if have(name) {
                detail = format!("{detail} · {}", t("Already added: adding replaces it"));
            }
            rows.push(Row { name: name.to_string(), detail: Some(detail), ctl: Ctl::Button { id: format!("skill-add:{i}"), label: t("Add"), primary: false } });
        }
    }
    Card { title: Some(t("From GitHub")), rows }
}

// ── Memory (settings/memory.ts) ──────────────────────────────────────────────

/// memory.ts's RETENTION (0: forever).
pub const RETENTION: [u64; 5] = [7, 30, 90, 365, 0];

/// memory.ts's KINDS.
pub const MEMORY_KINDS: [(&str, &str); 4] = [("preference", n_("Preference")), ("fact", n_("Fact")), ("project", n_("Project")), ("task", n_("Task"))];

/// AI → Memory: what he remembers and the chat history, each on or off, each cleared apart (twice).
/// Adding and editing a memory (memory.ts's memoryRow behind each one's Edit), the notes folder, export.
fn memory(s: &Value, f: &Facts) -> Vec<Card> {
    let m = &f.memory;
    let mut keep: Vec<(Value, String)> = RETENTION.iter().map(|d| (json!(d), if *d == 0 { t("Forever") } else { tf("{days} days", &[("days", &d.to_string())]) })).collect();
    if let Some(d) = s["assistant"]["historyRetentionDays"].as_u64().filter(|d| !RETENTION.contains(d)) {
        keep.push((json!(d), tf("{days} days", &[("days", &d.to_string())])));
    }
    let mut mem = vec![
        row("Remember things", Some("What Groovy remembers goes into every chat, with any provider, so he can use it. Things that look like passwords or keys are refused. It is stored only on this computer."), toggle(s, "/assistant/memoryEnabled")),
    ];
    if let Some(msg) = m["message"].as_str().filter(|x| !x.is_empty()) {
        mem.push(Row { name: msg.to_string(), detail: None, ctl: Ctl::None });
    }
    // Adding one (memory.ts's kind select, field and Remember: Enter adds it).
    let add_kind = m["addKind"].as_str().unwrap_or("fact");
    mem.push(row("Remember", None, Ctl::Choice { key: "mem:addkind".into(), options: MEMORY_KINDS.iter().map(|(k, l)| (json!(k), t(l))).collect(), at: MEMORY_KINDS.iter().position(|(k, _)| *k == add_kind).unwrap_or(1) }));
    mem.push(Row { name: String::new(), detail: None, ctl: Ctl::Field { key: "mem:add".into(), value: String::new(), hint: t("e.g. I prefer TypeScript over JavaScript"), secret: false, stored: false } });
    let list = m["memories"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        mem.push(row("Nothing remembered yet.", None, Ctl::None));
    }
    let open = m["open"].as_i64();
    for e in list.iter().take(40) {
        let id = e["id"].as_i64().unwrap_or(0);
        let kind = e["kind"].as_str().unwrap_or("fact");
        let text: String = e["content"].as_str().unwrap_or("").chars().take(160).collect();
        let pinned = e["pinned"] == true;
        let kind_label = MEMORY_KINDS.iter().find(|(k, _)| *k == kind).map(|(_, l)| t(l)).unwrap_or_else(|| kind.to_string());
        let detail = if pinned { format!("{kind_label} · {}", t("Pinned")) } else { kind_label };
        let is_open = open == Some(id);
        mem.push(Row { name: text, detail: Some(detail), ctl: Ctl::Button { id: format!("mem:open:{id}"), label: if is_open { t("Done") } else { t("Edit") }, primary: is_open } });
        if is_open {
            // memory.ts's memoryRow: the text, its kind, Pin and Delete (twice), each saved as changed.
            mem.push(Row { name: String::new(), detail: None, ctl: Ctl::Field { key: format!("mem:text:{id}"), value: e["content"].as_str().unwrap_or("").to_string(), hint: String::new(), secret: false, stored: false } });
            mem.push(Row { name: String::new(), detail: None, ctl: Ctl::Choice { key: format!("mem:kind:{id}"), options: MEMORY_KINDS.iter().map(|(k, l)| (json!(k), t(l))).collect(), at: MEMORY_KINDS.iter().position(|(k, _)| *k == kind).unwrap_or(1) } });
            mem.push(Row { name: t("Pinned memories always go into the prompt first."), detail: None, ctl: Ctl::Button { id: format!("mem:pin:{id}"), label: if pinned { t("Pinned") } else { t("Pin") }, primary: pinned } });
            let armed_del = m["delete"].as_i64() == Some(id);
            mem.push(Row { name: String::new(), detail: None, ctl: Ctl::Button { id: format!("mem:del:{id}"), label: if armed_del { t("Click again to delete") } else { t("Delete") }, primary: armed_del } });
        }
    }
    let armed = m["armed"].as_str();
    mem.push(row("Every memory is a markdown note in this folder. Open it in Obsidian or any editor; [[links]] connect notes.", None, Ctl::None));
    mem.push(row("Notes folder", None, Ctl::Field { key: "mem:dir".into(), value: m["dir"].as_str().unwrap_or("").to_string(), hint: t("Notes folder"), secret: false, stored: false }));
    mem.push(row("Export everything", None, button("mem-export", "Export everything", false)));
    mem.push(row("Clear all memories", None, button("memory-clear", if armed == Some("memory") { "Click again: chats are kept" } else { "Clear all memories" }, armed == Some("memory"))));
    let mut chats = vec![
        row("Save conversations", None, toggle(s, "/assistant/historyEnabled")),
        row("Keep them for", None, choice(s, "/assistant/historyRetentionDays", keep)),
    ];
    for c in m["conversations"].as_array().into_iter().flatten().take(8) {
        chats.push(Row { name: c["title"].as_str().unwrap_or("").to_string(), detail: None, ctl: Ctl::None });
    }
    chats.push(row("Clear chat history", None, button("history-clear", if armed == Some("history") { "Click again: memories are kept" } else { "Clear chat history" }, armed == Some("history"))));
    vec![Card { title: Some(t("Memory")), rows: mem }, Card { title: Some(t("Chat history")), rows: chats }]
}

// ── System (settings/system.ts) ──────────────────────────────────────────────

/// system.ts's UNLOAD: the setting, its short label, its long one.
const UNLOAD: [(&str, &str, &str); 4] = [("30s", n_("30 s"), n_("30 seconds")), ("2m", n_("2 min"), n_("2 minutes")), ("5m", n_("5 min"), n_("5 minutes")), ("keep", n_("Keep"), n_("Keep loaded"))];

/// App → System: when idle models are unloaded, feedback; the live meters stay on the web page.
fn system(s: &Value, f: &Facts) -> Vec<Card> {
    let now = get(s, "/unloadAfter");
    let line = match UNLOAD.iter().find(|u| now == u.0) {
        Some(("keep", _, _)) => t("Kept loaded"),
        Some((_, _, long)) => tf("After {time}", &[("time", &t(long))]),
        None => String::new(),
    };
    // system.ts's meters, read when the page opens and on Refresh (no timer: nothing drawn at rest).
    let m = &f.extra["status"];
    let gb = |b: u64| format!("{:.1} GB", b as f64 / 1e9);
    let meters = if m.is_object() {
        let total = m["memoryTotal"].as_u64().unwrap_or(0);
        let used = total.saturating_sub(m["memoryAvailable"].as_u64().unwrap_or(0));
        let mb = |b: u64| (b / 1_000_000).to_string();
        let limit = format!("{:.0}", m["groovyCeiling"].as_f64().unwrap_or(300.0));
        vec![
            Row { name: t("CPU"), detail: Some(format!("{} · {}", m["cpuName"].as_str().unwrap_or(""), tf("{cpus} threads", &[("cpus", &m["cpus"].to_string())]))), ctl: Ctl::Meter { value: (m["cpuUsage"].as_f64().unwrap_or(0.0) / 100.0) as f32, label: format!("{:.0} %", m["cpuUsage"].as_f64().unwrap_or(0.0)) } },
            Row { name: t("Memory"), detail: Some(tf("{used} of {total}", &[("used", &gb(used)), ("total", &gb(total))])), ctl: Ctl::Meter { value: if total > 0 { used as f32 / total as f32 } else { 0.0 }, label: gb(used) } },
            Row {
                name: t("Groovy uses"),
                detail: Some(format!("{} · {}", tf("{used} of its {limit} MB limit", &[("used", &mb(m["groovyMemory"].as_u64().unwrap_or(0))), ("limit", &limit)]), tf("highest since start {mb}", &[("mb", &format!("{} MB", mb(m["groovyPeak"].as_u64().unwrap_or(0))))]))),
                ctl: Ctl::Meter { value: (m["groovyMemory"].as_u64().unwrap_or(0) as f64 / 1e6 / m["groovyCeiling"].as_f64().unwrap_or(300.0).max(1.0)) as f32, label: format!("{} MB", mb(m["groovyMemory"].as_u64().unwrap_or(0))) },
            },
            row("That counts every process Groovy owns: the app, its windows and the helpers it starts. Apps you installed yourself, such as Ollama, LM Studio or Spotify, run as their own processes and don't count.", None, button("system:refresh", "Refresh", false)),
        ]
    } else {
        vec![row("Loading…", None, Ctl::None)]
    };
    vec![
        Card { title: Some(t("Groovy uses")), rows: meters },
        Card {
            title: Some(t("System")),
            rows: vec![
                row("Unload models when idle", Some(&line), choice(s, "/unloadAfter", UNLOAD.iter().map(|(v, short, _)| (json!(v), t(short))).collect())),
                Row { name: format!("Groovy {}", f.version), detail: None, ctl: Ctl::None },
                row("Send feedback", Some("Opens a pre-filled report"), button("feedback", "Report", false)),
            ],
        },
    ]
}

/// A text field writing `key` (its hint a key of t()).
fn field(key: &str, value: &str, hint: &str) -> Ctl {
    Ctl::Field { key: key.to_string(), value: value.to_string(), hint: t(hint), secret: false, stored: false }
}

/// breaks.ts's choices, in minutes (0: off).
const BREAKS: [(&str, &str, &[i64]); 3] = [
    ("/breakWater", n_("Drink water"), &[0, 30, 45, 60, 90, 120]),
    ("/breakStretch", n_("Stand up and stretch"), &[0, 30, 45, 60, 90, 120]),
    ("/breakEyes", n_("Rest your eyes"), &[0, 20, 30, 45, 60]),
];

/// The new reminder's time (minutes from now; -1: tomorrow 09:00; 0: none, or read from its words).
pub const DUE: [i64; 5] = [0, 10, 30, 60, -1];

/// How far off `due` is (Unix s), in words; `clock` is its local "HH:MM".
pub fn due_label(due: i64, now: i64, clock: &str, done: bool) -> String {
    let d = due - now;
    if d < 0 {
        return if done { clock.to_string() } else { tf("overdue · {date}", &[("date", clock)]) };
    }
    let m = (d + 59) / 60;
    if m < 60 {
        tf("in {n} min", &[("n", &m.to_string())])
    } else if m < 24 * 60 {
        tf("in {h} h {m} min", &[("h", &(m / 60).to_string()), ("m", &(m % 60).to_string())])
    } else {
        tf("in {n} days", &[("n", &(m / (24 * 60)).to_string())])
    }
}

/// Everyday → Reminders & breaks (settings/tasks.ts and breaks.ts, the page's two tabs as two cards).
/// `f.extra`: {"tasks": [Task…] | null while read, "showDone", "due": DUE's index, "delete": id pressed once,
/// "now", "offset": local minus UTC in s, "error"}.
fn reminders(s: &Value, f: &Facts) -> Vec<Card> {
    let x = &f.extra;
    let due_at = x["due"].as_u64().unwrap_or(0) as usize;
    let dues = DUE
        .iter()
        .map(|d| {
            let l = match *d {
                0 => t("None"),
                -1 => tf("Tomorrow {time}", &[("time", "09:00")]),
                n => tf("in {n} min", &[("n", &n.to_string())]),
            };
            (json!(d), l)
        })
        .collect();
    let mut rows = vec![
        Row { name: t("Add"), detail: None, ctl: field("task:add", "", "e.g. Call the dentist") },
        Row { name: t("When"), detail: Some(t("Leave the time empty for a plain to-do. Reminders work offline; one that came due while Groovy was closed shows at the next start.")), ctl: Ctl::Choice { key: "task:due".into(), options: dues, at: due_at.min(DUE.len() - 1) } },
    ];
    if let Some(e) = x["error"].as_str().filter(|e| !e.is_empty()) {
        rows.push(Row { name: e.to_string(), detail: None, ctl: Ctl::None });
    }
    let now = x["now"].as_i64().unwrap_or(0);
    let offset = x["offset"].as_i64().unwrap_or(0);
    let mut list = Vec::new();
    match x["tasks"].as_array() {
        None => list.push(row("Loading…", None, Ctl::None)),
        Some(l) if l.is_empty() => list.push(row("Nothing to do. Enjoy it.", None, Ctl::None)),
        Some(l) => {
            for task in l {
                let (Some(id), Some(text)) = (task["id"].as_i64(), task["text"].as_str()) else { continue };
                let done = task["done"] == true;
                let detail = task["dueAt"].as_i64().map(|d| {
                    let local = (d + offset).rem_euclid(86_400);
                    due_label(d, now, &format!("{:02}:{:02}", local / 3600, local % 3600 / 60), done)
                });
                let name = if done { format!("✓ {text}") } else { text.to_string() };
                list.push(Row { name, detail, ctl: Ctl::Toggle { key: format!("task:done:{id}"), on: done } });
                let sure = x["delete"].as_i64() == Some(id);
                list.push(Row { name: String::new(), detail: None, ctl: button(&format!("task:delete:{id}"), if sure { "Click again to delete" } else { "Delete" }, sure) });
            }
        }
    }
    let show = x["showDone"] == true;
    list.push(row("Show done", None, button("task:show", if show { "Hide done" } else { "Show done" }, false)));
    list.push(row("Clear done", None, button("task:clear", "Clear done", false)));
    let breaks = BREAKS
        .iter()
        .map(|(key, name, mins)| {
            let mut options: Vec<(Value, String)> = mins.iter().map(|m| (json!(m), if *m == 0 { t("Off") } else { tf("Every {0} min", &[("0", &m.to_string())]) })).collect();
            // A value the list doesn't have (settings.json edited by hand) is shown, as the web does.
            if let Some(m) = get(s, key).as_i64().filter(|m| !mins.contains(m)) {
                options.push((json!(m), tf("Every {0} min", &[("0", &m.to_string())])));
            }
            row(name, None, choice(s, key, options))
        })
        .chain(std::iter::once(row("Groovy pops out to remind you, and says it out loud when voice is on. “Done” starts the timer again; “In 10 min” asks again a little later.", None, Ctl::None)))
        .collect();
    vec![
        Card { title: Some(t("Reminders and to-dos")), rows },
        Card { title: None, rows: list },
        Card { title: Some(t("Breaks")), rows: breaks },
    ]
}

/// Computer → Browser & agents (main.ts's browserSection, agents.ts, the phone's switch).
/// `f.extra`: {"browsers": browser::browsers(), "agents": [AgentStatus…] | null, "plan": {"agent", "install",
/// "diff", "backup", "fingerprint"} (a preview shown, waiting for its yes), "message"}.
fn browser(s: &Value, f: &Facts) -> Vec<Card> {
    let x = &f.extra;
    let b = &x["browsers"];
    let installed = b["installed"].as_array().cloned().unwrap_or_default();
    let default_name = installed.iter().find(|i| i["id"] == b["default"]).and_then(|i| i["name"].as_str());
    let mut browsers = vec![(json!("default"), default_name.map_or_else(|| t("Windows' default browser"), |n| tf("Windows' default ({name})", &[("name", n)])))];
    browsers.extend(installed.iter().filter_map(|i| Some((i["id"].clone(), i["name"].as_str()?.to_string()))));
    let names: Vec<&str> = installed.iter().filter_map(|i| i["name"].as_str()).collect();
    let found = if b.is_null() {
        String::new()
    } else if names.is_empty() {
        t("No other browser found on this PC.")
    } else {
        tf("Found on this PC: {names}.", &[("names", &names.join(", "))])
    };
    let mut engines: Vec<(Value, String)> = b["engines"].as_array().into_iter().flatten().filter_map(|e| Some((e["id"].clone(), e["name"].as_str()?.to_string()))).collect();
    if engines.is_empty() {
        engines.push((json!("duckduckgo"), "DuckDuckGo".into()));
    }
    let pick = |key: &str, list: Vec<(Value, String)>, fallback: &str| {
        let now = get(s, key);
        let now = if now.is_null() { json!(fallback) } else { now };
        let at = list.iter().position(|(v, _)| *v == now).unwrap_or(0);
        Ctl::Choice { key: key.to_string(), options: list, at }
    };
    let web = vec![
        Row { name: t("Groovy opens pages in"), detail: (!found.is_empty()).then_some(found), ctl: pick("/browser", browsers, "default") },
        Row { name: t("Search engine"), detail: Some(t("Groovy can open, search and navigate in DuckDuckGo. Filling in forms on websites works best in Chrome or Edge.")), ctl: pick("/searchEngine", engines, "duckduckgo") },
    ];
    let mut agents = vec![row("Show other coding agents in the island. Groovy adds its entries to each agent's own config: you see the exact change and where the backup goes before anything is written, and uninstalling removes only what Groovy added.", None, Ctl::None)];
    if let Some(m) = x["message"].as_str().filter(|m| !m.is_empty()) {
        agents.push(Row { name: m.to_string(), detail: None, ctl: Ctl::None });
    }
    let plan = &x["plan"];
    match x["agents"].as_array() {
        None => agents.push(row("Loading…", None, Ctl::None)),
        Some(l) if l.is_empty() => agents.push(row("Groovy could not list the agents.", None, Ctl::None)),
        Some(l) => {
            for a in l {
                let (Some(id), Some(name)) = (a["id"].as_str(), a["name"].as_str()) else { continue };
                let installed = a["installed"] == true;
                let what = if a["approvals"] == true { t("Sessions, and Allow / Deny from the island") } else { t("Sessions — approvals stay in the agent") };
                let path = a["path"].as_str().unwrap_or("");
                if plan["agent"] == id {
                    // The exact change, then Back up and write (or remove), as the web shows it.
                    let install = plan["install"] == true;
                    let head = if install { tf("This is exactly what changes for {name}. Nothing else is touched.", &[("name", name)]) } else { t("This removes Groovy's entries only. Everything else stays.") };
                    let backup = plan["backup"].as_str().filter(|b| !b.is_empty()).map_or_else(|| t("No existing file — nothing to back up."), |b| tf("Backup → {path}", &[("path", b)]));
                    let diff: String = plan["diff"].as_str().unwrap_or("").lines().filter(|l| l.starts_with(['+', '-'])).take(8).collect::<Vec<_>>().join("\n");
                    agents.push(Row { name: format!("{name} · {head}"), detail: Some(format!("{diff}\n{backup}")), ctl: button(&format!("agent:apply:{id}"), if install { "Back up and write" } else { "Back up and remove" }, true) });
                    agents.push(Row { name: String::new(), detail: None, ctl: button("agent:cancel", "Cancel", false) });
                    continue;
                }
                let ctl = if a["hookReady"] != true && !installed {
                    Ctl::None
                } else {
                    button(&format!("agent:preview:{id}:1"), if installed { "Reinstall…" } else { "Install…" }, !installed)
                };
                let detail = if a["hookReady"] != true { format!("{what}\n{}", t("The relay isn't installed yet. Restart Groovy.")) } else { format!("{what}\n{path}") };
                agents.push(Row { name: format!("{} {name}", if installed { "●" } else { "○" }), detail: Some(detail), ctl });
                if installed {
                    agents.push(Row { name: String::new(), detail: None, ctl: button(&format!("agent:preview:{id}:0"), "Uninstall…", false) });
                }
            }
        }
    }
    vec![
        Card { title: Some(t("Browser")), rows: web },
        Card { title: Some(t("Agents")), rows: agents },
        Card { title: Some(t("iPhone")), rows: iphone_rows(s, &f.extra["iphone"], &f.extra["iphonePair"]) },
        Card {
            title: Some(t("Android phone")),
            rows: vec![
                row("Send your agents' sessions to Groovy for Android and answer permission requests from the phone. Off by default; it only listens on your local network.", None, Ctl::None),
                // Its own switch (phone_link_set_enabled starts or stops the server), not a plain setting.
                Row { name: t("Phone link"), detail: Some(t("Allow on the phone asks for the fingerprint or the screen lock. Deny does not.")), ctl: Ctl::Toggle { key: "phone:on".into(), on: get(s, "/phoneLink") == true } },
            ]
            .into_iter()
            .chain(pairing_rows(s, &f.extra["pairing"]))
            .collect(),
        },
    ]
}

/// settings/iphone.ts's rows: the switch, home Wi-Fi, the Tailscale steps, the one-time QR and the
/// paired iPhones with Remove. `x`: iphone::native_status as JSON; `pair`: {"side","dark","secure"} or {"error"}.
fn iphone_rows(s: &Value, x: &Value, pair: &Value) -> Vec<Row> {
    let mut rows = vec![
        row("Groovy on your iPhone: chat, talk, see and control this computer's screen, and answer its approvals. The AI, the voices and the actions stay on this computer. Off by default.", None, Ctl::None),
        Row { name: t("iPhone app"), detail: x["error"].as_str().map(|e| tf("Could not turn it on: {error}", &[("error", e)])), ctl: Ctl::Toggle { key: "iphone:on".into(), on: get(s, "/iphone") == true } },
    ];
    if get(s, "/iphone") != true {
        return rows;
    }
    rows.push(Row { name: t("Also on home Wi-Fi (text chat only)"), detail: x["wifiUrl"].as_str().map(|u| u.to_string()), ctl: Ctl::Toggle { key: "iphone:wifi".into(), on: get(s, "/iphoneWifi") == true } });
    let ts = &x["tailscale"];
    let step = |done: bool, text: &str| format!("{} {}", if done { "✓" } else { "○" }, t(text));
    let steps = [
        step(ts["installed"] == true, "Install Tailscale on this computer and on the iPhone (App Store), and sign in to both with the same account."),
        step(ts["running"] == true, "Turn Tailscale on here."),
        step(ts["https"] == true, "In the Tailscale admin console → DNS, turn on MagicDNS and HTTPS Certificates."),
        step(ts["served"] == true, "Let Tailscale pass HTTPS to Groovy (tailscale serve). Only your own devices can reach it."),
    ]
    .join("\n");
    let mut detail = steps;
    if let (true, Some(dns)) = (ts["served"] == true, ts["dnsName"].as_str()) {
        detail = format!("{detail}\n{}", tf("Your iPhone's address: {url}", &[("url", &format!("https://{dns}"))]));
    }
    if let Some(u) = ts["enableUrl"].as_str() {
        detail = format!("{detail}\n{}", tf("Tailscale asks you to allow it first: open {url}, then press Set it up for me again.", &[("url", u)]));
    }
    rows.push(Row { name: t("Away from home (and for the microphone and the Screen tab), the iPhone reaches this computer through Tailscale: free for personal use, private to your own devices, with a real HTTPS address. Nothing is opened to the internet."), detail: Some(detail), ctl: if ts["served"] == true { Ctl::None } else { button("iphone:serve", "Set it up for me", false) } });
    if let Some(e) = pair["error"].as_str() {
        rows.push(Row { name: e.to_string(), detail: None, ctl: Ctl::None });
    }
    match (pair["side"].as_u64(), pair["dark"].as_array()) {
        (Some(side), Some(dark)) => {
            let detail = if pair["secure"] == true { None } else { Some(t("This code uses the home Wi-Fi address: text chat only. Voice and the Screen tab need the Tailscale address.")) };
            rows.push(Row { name: t("Scan it with the iPhone Camera. Safari opens Groovy and pairs; then tap Share → Add to Home Screen. The code works once, for 10 minutes."), detail, ctl: Ctl::Qr { side: side as usize, dark: dark.iter().map(|d| d == true).collect() } });
        }
        _ => rows.push(row("Show QR code", None, button("iphone:pair", "Show QR code", true))),
    }
    let devices = x["devices"].as_array().cloned().unwrap_or_default();
    if devices.is_empty() {
        rows.push(row("No iPhone paired yet.", None, Ctl::None));
    }
    for d in devices {
        let (id, name) = (d["id"].as_str().unwrap_or(""), d["name"].as_str().unwrap_or("iPhone"));
        let perms: Vec<String> = [(d["view"] == true).then(|| t("may view the screen")), (d["control"] == true).then(|| t("may control it"))].into_iter().flatten().collect();
        rows.push(Row { name: name.to_string(), detail: (!perms.is_empty()).then(|| perms.join(", ")), ctl: button(&format!("iphone:remove:{id}"), "Remove", false) });
    }
    if x["watching"].as_u64().unwrap_or(0) > 0 {
        rows.push(row("An iPhone is viewing this screen now.", None, button("iphone:stop", "Stop viewing", true)));
    }
    rows
}

/// phone.ts's pairing rows, only when asked for (the code lets a phone in): Show pairing code,
/// then the QR drawn here, Copy link and Pair again, where the phone connects. `p`: {"side",
/// "dark", "host", "port", "relay", "copied", "error"} from phone_link's pairing_native.
fn pairing_rows(s: &Value, p: &Value) -> Vec<Row> {
    let hint = "If Windows asks about the firewall, allow Groovy on private networks. The phone and this computer must be on the same Wi-Fi.";
    if get(s, "/phoneLink") != true {
        return vec![];
    }
    let mut rows = vec![];
    if let Some(e) = p["error"].as_str() {
        rows.push(Row { name: e.to_string(), detail: None, ctl: Ctl::None });
    }
    let (Some(side), Some(dark)) = (p["side"].as_u64(), p["dark"].as_array()) else {
        rows.push(row("Show pairing code", Some(hint), button("phone:pair", "Show pairing code", false)));
        return rows;
    };
    let dark: Vec<bool> = dark.iter().map(|d| d == true).collect();
    let address = match p["relay"].as_str() {
        Some(r) => r.to_string(),
        None => format!("{}:{}", p["host"].as_str().unwrap_or(""), p["port"]),
    };
    rows.push(Row { name: t("In Groovy for Android, scan this code with the camera or paste the link."), detail: Some(tf("The phone connects to {address}", &[("address", &address)])), ctl: Ctl::Qr { side: side as usize, dark } });
    rows.push(row(if p["copied"] == true { "Copied" } else { "Copy link" }, None, button("phone:copy", "Copy link", false)));
    rows.push(row("Pair again", Some(hint), button("phone:renew", "Pair again", false)));
    rows
}

// ── Dictation's tabs (hub/pages/words.ts, styles.ts, notes.ts, insights.ts) ──

/// Snippets: the form (You say, the text, Save; Cancel while editing one), then each snippet with
/// Edit and Delete. `f.extra`: {"list": [Snippet…], "trigger", "text" (the form's), "editing": id}.
fn snippets(f: &Facts) -> Vec<Card> {
    let x = &f.extra;
    let editing = x["editing"].as_str().is_some();
    let field = |key: &str, v: &Value, hint: &str| Ctl::Field { key: key.into(), value: v.as_str().unwrap_or("").to_string(), hint: t(hint), secret: false, stored: false };
    let mut form = vec![
        row("You say", None, field("snip:trigger", &x["trigger"], "What you say, e.g. my signature")),
        row("The text Groovy pastes", None, field("snip:text", &x["text"], "The text Groovy pastes")),
        row("Save", None, button("snip:save", "Save", true)),
    ];
    if editing {
        form.push(row("Cancel", None, button("snip:cancel", "Cancel", false)));
    }
    let mut list = vec![];
    for sn in x["list"].as_array().into_iter().flatten() {
        let (Some(id), Some(tr)) = (sn["id"].as_str(), sn["trigger"].as_str()) else { continue };
        let text: String = sn["text"].as_str().unwrap_or("").chars().take(120).collect();
        list.push(Row { name: format!("« {tr} »"), detail: Some(text), ctl: button(&format!("snip:edit:{id}"), "Edit", false) });
        list.push(Row { name: String::new(), detail: None, ctl: button(&format!("snip:delete:{id}"), "Delete", false) });
    }
    if list.is_empty() {
        list.push(row("No snippet yet. Your booking link, your signature, your address: say a few words, get the whole text.", None, Ctl::None));
    }
    vec![Card { title: Some(t(if editing { "Edit the snippet" } else { "New snippet" })), rows: form }, Card { title: None, rows: list }]
}

/// styles.ts's styleOptions.
fn style_opts() -> Vec<(Value, String)> {
    opts(&[("verbatim", "As said"), ("natural", "Natural"), ("polished", "Polished")])
}

/// Styles: the clean-up and the other apps' style (Flow's prefs), then each app's own style with
/// Delete, and the apps open now to add. `f.flow`: flow_status; `f.extra`: {"list": [AppStyle…], "running": [{id, name}…]}.
fn styles(s: &Value, f: &Facts) -> Vec<Card> {
    let x = &f.extra;
    let mut top = vec![row("Clean up with AI", Some("Removes the “um”, the repeats and the corrections you made while speaking, and fixes the punctuation."), toggle(s, "/_flow/cleanup"))];
    if f.flow["aiReady"] == false {
        top.push(row("The clean-up needs an AI: download a local model in Groovy → Models, or add a Claude key.", None, Ctl::None));
    }
    top.push(row("Other apps", None, choice(s, "/_flow/defaultStyle", style_opts())));
    top.push(row("With a local model, the clean-up stays on this computer. Only if you chose Claude as the brain does the text (never your voice) go to Anthropic.", None, Ctl::None));
    let list: Vec<Value> = x["list"].as_array().cloned().unwrap_or_default();
    let mut apps = vec![];
    for a in &list {
        let (Some(id), Some(name)) = (a["id"].as_str(), a["name"].as_str()) else { continue };
        let options = style_opts();
        let at = options.iter().position(|(v, _)| *v == a["style"]).unwrap_or(0);
        apps.push(Row { name: name.to_string(), detail: None, ctl: Ctl::Choice { key: format!("style:{id}"), options, at } });
        apps.push(Row { name: String::new(), detail: None, ctl: button(&format!("style:delete:{id}"), "Delete", false) });
    }
    let mut add = vec![];
    let running: Vec<&Value> = x["running"].as_array().into_iter().flatten().filter(|r| !list.iter().any(|a| a["id"] == r["id"])).collect();
    if running.is_empty() {
        add.push(row("No other open app", None, Ctl::None));
    }
    for (i, r) in running.iter().enumerate().take(12) {
        let Some(name) = r["name"].as_str() else { continue };
        let _ = i;
        add.push(Row { name: name.to_string(), detail: None, ctl: Ctl::Button { id: format!("style:add:{}", r["id"].as_str().unwrap_or("")), label: t("Add an app"), primary: false } });
    }
    vec![Card { title: None, rows: top }, Card { title: Some(t("Style per app")), rows: apps }, Card { title: Some(t("Add an app")), rows: add }]
}

/// insights.ts's duration.
fn duration(minutes: f64) -> String {
    let m = minutes.round() as i64;
    if m >= 60 {
        tf("{0} h {1}", &[("0", &(m / 60).to_string()), ("1", &format!("{:02}", m % 60))])
    } else {
        tf("{0} min", &[("0", &m.to_string())])
    }
}

/// Statistics: the period, its four numbers, the words of each day (the last 7 as meters, the
/// web's bars) and where you dictate. `f.extra`: {"stats": flow_stats, "period": week | month | all}.
fn insights(f: &Facts) -> Vec<Card> {
    let x = &f.extra;
    let period = x["period"].as_str().filter(|p| ["week", "month", "all"].contains(p)).unwrap_or("month");
    let st = &x["stats"];
    let tot = &st[period];
    let n = |k: &str| tot[k].as_f64().unwrap_or(0.0);
    let options = opts(&[("week", "Week"), ("month", "Month"), ("all", "All")]);
    let at = ["week", "month", "all"].iter().position(|p| *p == period).unwrap_or(1);
    let top = vec![
        Row { name: t("Statistics"), detail: None, ctl: Ctl::Choice { key: "stats:period".into(), options, at } },
        Row { name: t("Words dictated"), detail: Some(format!("{}", n("words") as u64)), ctl: Ctl::None },
        Row { name: t("Time saved"), detail: Some(format!("{} · {}", duration(n("minutesSaved")), t("vs typing at 45 words/min"))), ctl: Ctl::None },
        Row { name: t("Speed"), detail: Some(format!("{} {}", n("wordsPerMinute") as u64, t("words/min"))), ctl: Ctl::None },
        Row { name: t("Dictations"), detail: Some(format!("{}", n("dictations") as u64)), ctl: Ctl::None },
    ];
    let days: Vec<(String, f64)> = st["daily"].as_array().into_iter().flatten().filter_map(|d| Some((d[0].as_str()?.to_string(), d[1].as_f64()?))).collect();
    let last: Vec<&(String, f64)> = days.iter().rev().take(7).rev().collect();
    let max = last.iter().map(|d| d.1).fold(1.0, f64::max);
    let per_day = last.iter().map(|(k, w)| Row { name: k.clone(), detail: None, ctl: Ctl::Meter { value: (w / max) as f32, label: format!("{}", *w as u64) } }).collect();
    let mut apps: Vec<(String, f64)> = st["apps"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_f64()?))).collect();
    apps.sort_by(|a, b| b.1.total_cmp(&a.1));
    apps.truncate(8);
    let total: f64 = apps.iter().map(|a| a.1).sum();
    let mut where_ = vec![];
    for (name, w) in &apps {
        let share = if total > 0.0 { w / total } else { 0.0 };
        where_.push(Row { name: name.clone(), detail: None, ctl: Ctl::Meter { value: share as f32, label: format!("{} %", (share * 100.0).round()) } });
    }
    if where_.is_empty() {
        where_.push(row("Dictate in an app and it shows here.", None, Ctl::None));
    }
    where_.push(row("Counted on this computer, never sent anywhere.", None, Ctl::None));
    vec![Card { title: None, rows: top }, Card { title: Some(t("Words per day")), rows: per_day }, Card { title: Some(t("Where you dictate")), rows: where_ }]
}

/// Notetaker: Record a call or Stop, then each call: its state, summary, to-dos (each a switch),
/// Write the summary, Copy as Markdown, Export as Markdown…, Delete (twice). `f.extra`:
/// {"state": notes_state, "delete": id pressed once, "message"}.
fn notes(f: &Facts) -> Vec<Card> {
    let x = &f.extra;
    let st = &x["state"];
    let recording = st["recording"].as_str().is_some();
    let mut top = vec![row(
        "Your calls transcribed person by person, with a summary and the to-dos. No bot in the meeting.",
        Some("Everything stays on this computer. Tell the people in the call that you are recording."),
        if recording { button("note:stop", "Stop", true) } else { button("note:start", "Record a call", true) },
    )];
    if recording {
        top.push(row("Recording…", None, Ctl::None));
    }
    if let Some(m) = x["message"].as_str().filter(|m| !m.is_empty()) {
        top.push(Row { name: m.to_string(), detail: None, ctl: Ctl::None });
    }
    let mut cards = vec![Card { title: None, rows: top }];
    let list = st["notes"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        cards.push(Card { title: None, rows: vec![row("Your calls will show here. Click Record a call when one starts.", None, Ctl::None)] });
    }
    let working: Vec<&str> = st["working"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    for note in list.iter().take(20) {
        let Some(id) = note["id"].as_str() else { continue };
        let mut rows = vec![];
        let when = note["startLocal"].as_str().unwrap_or("").to_string();
        let mins = note["end"].as_i64().zip(note["start"].as_i64()).map(|(e, s)| duration(((e - s) as f64 / 60.0).max(0.0)));
        let status = match note["status"].as_str() {
            Some("recording") => t("Recording…"),
            Some("processing") => t("Groovy is writing the transcript, person by person…"),
            Some("failed") => note["error"].as_str().map(str::to_string).unwrap_or_else(|| t("The transcript could not be written.")),
            _ => [Some(when), mins].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "),
        };
        rows.push(Row { name: t("Name"), detail: Some(status), ctl: Ctl::Field { key: format!("note:rename:{id}"), value: note["title"].as_str().unwrap_or("").to_string(), hint: t("Name"), secret: false, stored: false } });
        let summary = note["summary"].as_str().filter(|s| !s.is_empty());
        rows.push(Row { name: t("Summary"), detail: Some(summary.map(str::to_string).unwrap_or_else(|| t(if working.contains(&id) { "Writing the summary…" } else { "No summary yet." }))), ctl: Ctl::None });
        for k in note["keyPoints"].as_array().into_iter().flatten().filter_map(Value::as_str).take(6) {
            rows.push(Row { name: format!("• {k}"), detail: None, ctl: Ctl::None });
        }
        for td in note["todos"].as_array().into_iter().flatten() {
            let (Some(tid), Some(text)) = (td["id"].as_str(), td["text"].as_str()) else { continue };
            rows.push(Row { name: text.to_string(), detail: td["owner"].as_str().map(str::to_string), ctl: Ctl::Toggle { key: format!("note:todo:{id}:{tid}"), on: td["done"] == true } });
        }
        if note["status"] == "ready" {
            let again = if summary.is_some() { "Write the summary again" } else { "Write the summary" };
            rows.push(row(again, None, button(&format!("note:summarize:{id}"), again, false)));
            rows.push(row("Copy as Markdown", None, button(&format!("note:copy:{id}"), if x["copied"] == id { "Copied" } else { "Copy as Markdown" }, false)));
            rows.push(row("Export as Markdown…", None, button(&format!("note:export:{id}"), "Export as Markdown…", false)));
        }
        if note["status"] == "failed" {
            rows.push(row("Retry", None, button(&format!("note:retry:{id}"), "Retry", false)));
        }
        let sure = x["delete"] == id;
        rows.push(row(if sure { "Delete this call and its notes?" } else { "Delete" }, None, button(&format!("note:delete:{id}"), "Delete", sure)));
        cards.push(Card { title: Some(note["title"].as_str().unwrap_or("").to_string()).filter(|t| !t.is_empty()), rows });
    }
    cards
}

/// main.ts's INTEGRATIONS: the pill, its name, its keys (secret store key, label, secret), its hint.
pub const SERVICES: [(&str, &str, &[(&str, &str, bool)], &str); 9] = [
    ("integration_stripe", "Stripe", &[("stripe-api-key", n_("Secret key"), true)], ""),
    ("integration_github", "GitHub", &[("github-token", n_("Token"), true)], n_("Classic token with the repo scope, or fine-grained with read access to Pull requests, Commit statuses and Actions.")),
    ("integration_vercel", "Vercel", &[("vercel-token", n_("Token"), true)], ""),
    ("integration_n8n", "n8n", &[("n8n-url", n_("Instance URL"), false), ("n8n-api-key", n_("API key"), true)], ""),
    ("integration_resend", "Resend", &[("resend-api-key", n_("API key"), true)], ""),
    ("integration_notion", "Notion", &[("notion-api-key", n_("Integration token"), true)], ""),
    ("integration_calcom", "Cal.com", &[("calcom-api-key", n_("API key"), true)], ""),
    ("integration_neon", "Neon", &[("neon-api-key", n_("API key"), true)], ""),
    ("integration_spotify", "Spotify", &[], ""),
];

/// core/pills.ts's KEY_PAGES: where each service's key is made (opened by its Get a key ↗).
pub const KEY_PAGES: [(&str, &str); 7] = [
    ("integration_stripe", "https://dashboard.stripe.com/apikeys"),
    ("integration_github", "https://github.com/settings/tokens"),
    ("integration_vercel", "https://vercel.com/account/tokens"),
    ("integration_resend", "https://resend.com/api-keys"),
    ("integration_notion", "https://www.notion.so/profile/integrations"),
    ("integration_calcom", "https://app.cal.com/settings/developer/api-keys"),
    ("integration_neon", "https://console.neon.tech/app/settings/api-keys"),
];

/// tiles.ts's withServices: a tile for each service on that has none, the tiles of services off gone.
pub fn with_services(raw: &Value, active: &[String], main: &str) -> Value {
    let (_, tiles, _) = tiles_now(raw);
    let service = |x: &Value| match x["kind"].as_str() {
        Some("service") => x["target"].as_str().map(str::to_string),
        Some("music") => Some("integration_spotify".to_string()),
        _ => None,
    };
    let on: Vec<&str> = std::iter::once(main).chain(active.iter().map(String::as_str)).collect();
    let mut list: Vec<Value> = tiles.as_array().cloned().unwrap_or_default().into_iter().filter(|x| service(x).is_none_or(|id| on.contains(&id.as_str()))).collect();
    for id in &on {
        if list.iter().any(|x| service(x).as_deref() == Some(*id)) {
            continue;
        }
        list.push(if *id == "integration_spotify" {
            json!({ "id": "music", "kind": "music", "target": "", "label": "", "size": "compact" })
        } else {
            json!({ "id": format!("service:{id}"), "kind": "service", "target": id, "label": "", "size": "compact" })
        });
    }
    let mut out = raw.clone();
    if Value::Array(list.clone()) != tiles {
        out["tiles"] = json!(list);
    }
    out
}

/// A field of a form whose value is kept by the glue until it is sent (`form:<page>:<name>`).
fn form_field(x: &Value, name: &str, hint: &str) -> Ctl {
    let v = x["form"][name].as_str().unwrap_or("");
    Ctl::Field { key: format!("form:{name}"), value: v.to_string(), hint: t(hint), secret: false, stored: false }
}

/// A password typed and sent at once with Enter (never kept): `pass:<what>`.
fn pass_field(what: &str, hint: &str) -> Ctl {
    Ctl::Field { key: format!("pass:{what}"), value: String::new(), hint: t(hint), secret: true, stored: false }
}

/// Island → Accounts (main.ts's accounts page: mail.ts, discord.ts, the services with their keys).
/// `f.extra`: {"mail": [Account…] | null, "ready": mail_oauth_ready, "setup": "gmail" | "outlook" (its client
/// asked for), "form": {..}, "message", "disconnect": id pressed once, "keys": {store key: present},
/// "discord": {"authorised", "status", "configured"}, "check": the last check's words}.
fn accounts(s: &Value, f: &Facts) -> Vec<Card> {
    let x = &f.extra;
    let mut mail = Vec::new();
    if let Some(m) = x["message"].as_str().filter(|m| !m.is_empty()) {
        mail.push(Row { name: m.to_string(), detail: None, ctl: Ctl::None });
    }
    match x["mail"].as_array() {
        None => mail.push(row("Loading…", None, Ctl::None)),
        Some(l) if l.is_empty() => mail.push(row("No account connected yet.", None, Ctl::None)),
        Some(l) => {
            for a in l {
                let Some(id) = a["id"].as_i64() else { continue };
                let kind = match a["kind"].as_str() {
                    Some("gmail") => "Gmail".to_string(),
                    Some("outlook") => "Outlook".to_string(),
                    Some("icloud") => "iCloud Mail".to_string(),
                    _ => format!("IMAP ({})", a["host"].as_str().unwrap_or("")),
                };
                let sure = x["disconnect"].as_i64() == Some(id);
                mail.push(Row { name: format!("{} · {kind}", a["email"].as_str().unwrap_or("")), detail: None, ctl: button(&format!("mail:disconnect:{id}"), if sure { "Sure?" } else { "Disconnect" }, sure) });
            }
        }
    }
    let mut connect = Vec::new();
    for (provider, name, ready) in [("gmail", "Gmail", x["ready"]["google"] == true), ("outlook", "Outlook / Hotmail", x["ready"]["microsoft"] == true)] {
        connect.push(Row { name: name.to_string(), detail: None, ctl: button(&format!("mail:oauth:{provider}"), &tf("Connect {name}", &[("name", name)]), true) });
        if !ready && x["setup"] == provider {
            let why = if provider == "gmail" {
                "This build has no Google sign-in yet. Paste the client ID and secret of a Google Cloud “Desktop app” with the Gmail API turned on."
            } else {
                "This build has no Microsoft sign-in yet. Paste the application (client) ID of an Azure app registration for personal and work accounts, with the redirect http://127.0.0.1."
            };
            connect.push(Row { name: t("Client ID"), detail: Some(t(why)), ctl: form_field(x, &format!("{provider}Id"), "Client ID") });
            if provider == "gmail" {
                connect.push(Row { name: t("Client secret"), detail: None, ctl: pass_field("gmail-client", "Client secret") });
            } else {
                connect.push(Row { name: String::new(), detail: None, ctl: button("mail:configure:outlook", "Save", false) });
            }
        }
    }
    connect.push(Row { name: format!("iCloud Mail · {}", t("Apple ID email")), detail: None, ctl: form_field(x, "icloudEmail", "Apple ID email") });
    connect.push(Row {
        name: t("App-specific password"),
        detail: Some(format!("{}{}{}", t("iCloud needs an app-specific password, not your Apple ID password: "), t("how to make one"), t(" (Sign-In and Security → App-Specific Passwords)."))),
        ctl: pass_field("icloud", "App-specific password"),
    });
    connect.push(Row { name: String::new(), detail: None, ctl: button("open:apple", "how to make one", false) });
    connect.push(Row { name: format!("{} · {}", t("Other (IMAP)"), t("Email address")), detail: None, ctl: form_field(x, "imapEmail", "Email address") });
    // The server and its port in one field, as « imap.example.com:993 » (993 when left out).
    connect.push(Row { name: t("Server"), detail: None, ctl: form_field(x, "imapHost", "imap.example.com:993") });
    connect.push(Row { name: t("Username (if not the address)"), detail: None, ctl: form_field(x, "imapUser", "Username (if not the address)") });
    connect.push(Row { name: t("Password or app password"), detail: Some(t("Groovy reads only the sender, subject and a short preview of your newest mail, never whole messages, and only from the mail services themselves. Passwords and sign-ins are kept in Windows Credential Manager. Disconnecting deletes them and everything read.")), ctl: pass_field("imap", "Password or app password") });

    let d = &x["discord"];
    let mut discord = vec![
        row("Open the Discord app on this PC", Some("Open the Discord app and sign in. Groovy works with the app, not the website."), Ctl::None),
        row("Make your own Discord app", None, button("open:discord", "Open the Discord Developer Portal", false)),
        Row { name: t("Client ID"), detail: Some(t("Paste it here, press Connect, and approve Groovy in Discord. Only if Discord refuses, paste the Client secret too.")), ctl: form_field(x, "discordId", "Client ID") },
        Row { name: t("Client secret (only if Discord asks)"), detail: None, ctl: Ctl::Field { key: "pass:discord".into(), value: String::new(), hint: if d["secret"] == true { t("Saved — type to replace") } else { t("Client secret (only if Discord asks)") }, secret: true, stored: d["secret"] == true } },
    ];
    if d["authorised"] == true {
        discord.push(row("Approve Groovy in Discord", Some("Connected"), button("discord:forget", "Disconnect", false)));
    } else {
        discord.push(row("Approve Groovy in Discord", None, button("discord:connect", "Connect", true)));
    }
    discord.push(Row { name: t("Check voice control"), detail: x["check"].as_str().filter(|c| !c.is_empty()).map(str::to_string), ctl: button("discord:check", "Check again", false) });

    let active: Vec<&str> = s["activeIntegrations"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut services = vec![Row { name: tf("Turn on any service: each one gets a tile on the island, in the order set in My island. Keys are stored in the {store}, never on disk.", &[("store", "Windows Credential Manager")]), detail: None, ctl: Ctl::None }];
    for (id, name, fields, hint) in SERVICES {
        let on = active.contains(&id);
        let missing = fields.iter().any(|(k, _, _)| x["keys"][*k] != true);
        let detail = if on && missing { Some(tf("{name} needs its key to show anything: paste it here.", &[("name", name)])) } else { (!hint.is_empty()).then(|| t(hint)) };
        services.push(Row { name: name.to_string(), detail, ctl: Ctl::Toggle { key: format!("service:{id}"), on } });
        for (key, label, secret) in fields {
            let stored = x["keys"][*key] == true;
            let hint = if stored { t("Saved — type to replace") } else { t(label) };
            services.push(Row { name: format!("{name} · {}", t(label)), detail: None, ctl: Ctl::Field { key: format!("secret:{key}"), value: String::new(), hint, secret: *secret, stored } });
        }
        if KEY_PAGES.iter().any(|(k, _)| *k == id) {
            services.push(Row { name: String::new(), detail: None, ctl: button(&format!("keypage:{id}"), "Get a key ↗", false) });
        }
    }
    vec![
        Card { title: Some(t("Mail accounts")), rows: mail },
        Card { title: Some(t("Connect an account")), rows: connect },
        Card { title: Some("Discord".into()), rows: discord },
        Card { title: None, rows: services },
    ]
}

/// Groovy → Character & wardrobe (settings/wardrobe.ts): his name, the look he wears, presets.
/// The studio's catalogue, colours and live preview stay in the web Settings.
/// `f.extra`: {"name_error": why the name typed was refused, "reset": pressed once, "delete": a preset pressed once, "message"}.
fn wardrobe(s: &Value, f: &Facts) -> Vec<Card> {
    let x = &f.extra;
    let name = s["assistant"]["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Groovy");
    let mut look = vec![
        Row { name: t("His name"), detail: x["name_error"].as_str().filter(|e| !e.is_empty()).map(t), ctl: field("wardrobe:name", name, "Groovy") },
        row("Wear this look", None, choice(s, "/groovyLook", opts(&[("night", "Night"), ("ember", "Ember"), ("frost", "Frost")]))),
    ];
    let worn = s["wardrobe"]["appearance"]["layers"].as_array().map_or(0, Vec::len);
    if worn > 0 {
        look.push(row("Wearing", None, button("wardrobe:off", "Remove all", false)));
    }
    look.push(Row { name: t("Dress for the season: on its first day he puts on one of its hats."), detail: None, ctl: Ctl::Toggle { key: "/wardrobe/autoSeason".into(), on: get(s, "/wardrobe/autoSeason") == true } });
    let sure = x["reset"] == true;
    look.push(row("Reset to default", None, button("wardrobe:reset", if sure { "Click again: presets are kept" } else { "Reset to default" }, sure)));
    let mut presets = Vec::new();
    if let Some(m) = x["message"].as_str().filter(|m| !m.is_empty()) {
        presets.push(Row { name: m.to_string(), detail: None, ctl: Ctl::None });
    }
    presets.push(Row { name: t("Preset name"), detail: None, ctl: field("wardrobe:preset", "", "Preset name") });
    let list = s["wardrobe"]["presets"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        presets.push(row("No presets yet.", None, Ctl::None));
    }
    for (i, p) in list.iter().enumerate() {
        let look = match p["look"].as_str() {
            Some("ember" | "blaze") => t("Ember"),
            Some("frost" | "tide") => t("Frost"),
            _ => t("Night"),
        };
        presets.push(Row { name: format!("{} · {look}", p["name"].as_str().unwrap_or("")), detail: None, ctl: button(&format!("wardrobe:wear:{i}"), "Wear", false) });
        let sure = x["delete"].as_u64() == Some(i as u64);
        presets.push(Row { name: String::new(), detail: None, ctl: button(&format!("wardrobe:delete:{i}"), if sure { "Click again to delete" } else { "Delete" }, sure) });
    }
    vec![
        Card { title: Some(t("Look")), rows: look },
        Card { title: Some(t("Presets")), rows: presets },
    ]
    .into_iter()
    .chain(studio(s))
    .collect()
}

// ── The Wardrobe Studio (settings/wardrobe.ts, mochi/wardrobe.ts, appearance.ts) ──

/// mochi/wardrobe.ts's items in the wardrobe's order: id, name (OUTFIT_KEYS), slot, and for the
/// seasonal ones their season (two for the head, then two for the neck).
pub const ITEMS: [(&str, &str, &str, &str); 45] = [
    ("leafCrown", n_("Leaf crown"), "head", ""),
    ("acornCap", n_("Acorn cap"), "head", ""),
    ("mushroomCap", n_("Mushroom cap"), "head", ""),
    ("flowerCrown", n_("Flower crown"), "head", ""),
    ("bucketHat", n_("Bucket hat"), "head", ""),
    ("backwardsCap", n_("Backwards cap"), "head", ""),
    ("headphones", n_("Headphones"), "head", ""),
    ("pilotGoggles", n_("Pilot goggles"), "head", ""),
    ("beretPin", n_("Beret & pin"), "head", ""),
    ("miniTopHat", n_("Mini top hat"), "head", ""),
    ("cloudBuddy", n_("Cloud buddy"), "head", ""),
    ("antenna", n_("Antenna"), "head", ""),
    ("diamondCrown", n_("Diamond crown"), "head", ""),
    ("roundSpecs", n_("Round specs"), "face", ""),
    ("shades", n_("Shades"), "face", ""),
    ("heartGlasses", n_("Heart glasses"), "face", ""),
    ("glowVisor", n_("Glow visor"), "face", ""),
    ("monocle", n_("Monocle"), "face", ""),
    ("frecklesBlush", n_("Freckles & blush"), "face", ""),
    ("starStickers", n_("Star stickers"), "face", ""),
    ("piratePatch", n_("Pirate patch"), "face", ""),
    ("bandana", n_("Bandana"), "neck", ""),
    ("bowTie", n_("Bow tie"), "neck", ""),
    ("leafScarf", n_("Leaf scarf"), "neck", ""),
    ("seedPendant", n_("Seed pendant"), "neck", ""),
    ("neckPhones", n_("Neck phones"), "neck", ""),
    ("goldChain", n_("Gold chain"), "neck", ""),
    ("flowerLei", n_("Flower lei"), "neck", ""),
    ("necktie", n_("Necktie"), "neck", ""),
    ("pumpkinCap", n_("Pumpkin cap"), "head", "halloween"),
    ("batWingBand", n_("Bat-wing band"), "head", "halloween"),
    ("candyCornScarf", n_("Candy-corn scarf"), "neck", "halloween"),
    ("littleGhostPal", n_("Little ghost pal"), "neck", "halloween"),
    ("bobbleBeanie", n_("Bobble beanie"), "head", "winter"),
    ("twigAntlers", n_("Twig antlers"), "head", "winter"),
    ("knitStripeScarf", n_("Knit stripe scarf"), "neck", "winter"),
    ("jingleBellCollar", n_("Jingle-bell collar"), "neck", "winter"),
    ("bunnyEarBand", n_("Bunny-ear band"), "head", "easter"),
    ("eggshellHat", n_("Eggshell hat"), "head", "easter"),
    ("pastelRibbonBow", n_("Pastel ribbon bow"), "neck", "easter"),
    ("daisyChain", n_("Daisy chain"), "neck", "easter"),
    ("strawSunHat", n_("Straw sun hat"), "head", "summer"),
    ("watermelonCap", n_("Watermelon cap"), "head", "summer"),
    ("shellNecklace", n_("Shell necklace"), "neck", "summer"),
    ("poolRing", n_("Pool ring"), "neck", "summer"),
];

/// mochi/wardrobe.ts's STAGE_LOCK: items that wait for a stage.
const STAGE_LOCK: [(&str, u64); 6] = [("seedPendant", 1), ("flowerCrown", 2), ("miniTopHat", 3), ("cloudBuddy", 4), ("goldChain", 5), ("diamondCrown", 6)];
/// wardrobe.ts's COLOR_FIELDS: the key, its name.
pub const COLOR_FIELDS: [(&str, &str); 4] = [("body", n_("Body")), ("body2", n_("Body, bottom")), ("glow", n_("Glow")), ("eyes", n_("Eyes"))];

pub fn item_slot(id: &str) -> Option<&'static str> {
    ITEMS.iter().find(|i| i.0 == id).map(|i| i.2)
}

/// appearance.ts's wear: one item per slot; a click replaces what is in its slot, and clicking
/// what is already worn takes it off.
pub fn wear_item(layers: &[String], item: &str) -> Vec<String> {
    let now: Vec<String> = layers.iter().filter(|l| item_slot(l).is_some()).cloned().collect();
    if now.iter().any(|l| l == item) {
        return now.into_iter().filter(|l| l != item).collect();
    }
    let Some(slot) = item_slot(item) else { return now };
    std::iter::once(item.to_string()).chain(now.into_iter().filter(|l| item_slot(l) != Some(slot))).collect()
}

/// mochi/wardrobe.ts's available: seasonal items once earned, the others once their stage is reached
/// (the highest stage any look reached, growth.ts's highestReached as saved).
fn can_wear(s: &Value, item: &str) -> Result<(), String> {
    let row = ITEMS.iter().find(|i| i.0 == item);
    if let Some(season) = row.map(|i| i.3).filter(|x| !x.is_empty()) {
        let earned = s["seasonalEarned"].as_array().is_some_and(|l| l.iter().any(|e| e == item));
        let name = match season {
            "halloween" => "Halloween",
            "winter" => "Winter & Christmas",
            "easter" => "Easter",
            _ => "Summer",
        };
        return if earned { Ok(()) } else { Err(t(name)) };
    }
    let need = STAGE_LOCK.iter().find(|l| l.0 == item).map_or(0, |l| l.1);
    let reached = s["growths"].as_object().into_iter().flatten().filter_map(|(_, g)| g["reached"].as_u64()).max().unwrap_or(0).max(s["growth"]["reached"].as_u64().unwrap_or(0));
    if reached >= need { Ok(()) } else { Err(tf("Stage {n}", &[("n", &need.to_string())])) }
}

/// The Studio: his live preview (the look and its colours), each colour (a hex, or the look's own),
/// then the items by slot, each worn or taken off with one press, the locked ones saying when.
fn studio(s: &Value) -> Vec<Card> {
    let a = &s["wardrobe"]["appearance"];
    let layers: Vec<String> = a["layers"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(str::to_string)).collect();
    let wearing: Vec<String> = layers.iter().filter_map(|l| ITEMS.iter().find(|i| i.0 == l)).map(|i| t(i.1)).collect();
    let hexes: Vec<String> = COLOR_FIELDS.iter().map(|(k, _)| a[*k].as_str().filter(|h| is_hex(h)).unwrap_or("").to_string()).collect();
    let preview = Row {
        name: t("Preview"),
        detail: Some(if wearing.is_empty() { t("None") } else { wearing.join(", ") }),
        ctl: Ctl::Face { look: get(s, "/groovyLook").as_str().unwrap_or("night").to_string(), colors: [hexes[0].clone(), hexes[1].clone(), hexes[2].clone(), hexes[3].clone()] },
    };
    let mut colours = vec![preview];
    for ((key, name), hex) in COLOR_FIELDS.iter().zip(&hexes) {
        colours.push(Row { name: t(name), detail: Some(if hex.is_empty() { t("from the look") } else { hex.clone() }), ctl: Ctl::Field { key: format!("wardrobe:color:{key}"), value: hex.clone(), hint: "#5aff96".into(), secret: false, stored: false } });
        if !hex.is_empty() {
            colours.push(Row { name: String::new(), detail: None, ctl: button(&format!("wardrobe:colorreset:{key}"), "Look's own", false) });
        }
    }
    let mut cards = vec![Card { title: Some(t("Wardrobe Studio")), rows: colours }];
    for (title, pick) in [("Head", "head"), ("Face", "face"), ("Neck", "neck"), ("Seasonal", "")] {
        let rows = ITEMS
            .iter()
            .filter(|i| if pick.is_empty() { !i.3.is_empty() } else { i.2 == pick && i.3.is_empty() })
            .map(|(id, name, _, _)| {
                let on = layers.iter().any(|l| l == id);
                match can_wear(s, id) {
                    Ok(()) => Row { name: t(name), detail: on.then(|| t("Wearing")), ctl: Ctl::Button { id: format!("wardrobe:item:{id}"), label: t(if on { "Remove" } else { "Wear" }), primary: on } },
                    Err(when) => Row { name: t(name), detail: Some(when), ctl: Ctl::None },
                }
            })
            .collect();
        cards.push(Card { title: Some(t(title)), rows });
    }
    cards
}

/// appearance.ts's isHex.
fn is_hex(h: &str) -> bool {
    h.len() == 7 && h.starts_with('#') && h[1..].chars().all(|c| c.is_ascii_hexdigit())
}


/// Voice → Dictation (hub/pages/dictation.ts and its Settings tab, flowsettings.ts): Flow's prefs as
/// `/_flow/…`, the history with Copy and Delete, the Dictionary's words. The Notetaker and Statistics
/// stay in the web Settings. `f.flow`: flow_status; `f.extra`: {"history": [Entry…], "words": n,
/// "deepgram": the key is stored, "erase": "history" | "everything" pressed once, "message"}.
fn dictation(s: &Value, f: &Facts) -> Vec<Card> {
    let x = &f.extra;
    let p = &s["_flow"];
    let mut mics = vec![(json!(""), t("System default"))];
    for m in f.flow["mics"].as_array().into_iter().flatten() {
        if let Some(n) = m["name"].as_str() {
            mics.push((json!(n), n.to_string()));
        }
    }
    if let Some(m) = p["mic"].as_str().filter(|m| !m.is_empty() && !mics.iter().any(|(v, _)| v == m)) {
        mics.push((json!(m), m.to_string()));
    }
    let keys = vec![
        (json!("right_ctrl"), tf("Right {0}", &[("0", "Ctrl")])),
        (json!("right_alt"), tf("Right {0}", &[("0", "Alt")])),
        (json!("right_shift"), tf("Right {0}", &[("0", "Shift")])),
        (json!("left_ctrl_super"), "Ctrl + Win".to_string()),
    ];
    let alt = (p["key"] == "right_alt").then_some("On a keyboard with AltGr, the right Alt types characters: pick another key.");
    let cloud = p["cloudSpeech"] == true;
    let mut top = vec![
        row("Hold a key to dictate anywhere", None, toggle(s, "/_flow/enabled")),
        row("Hold to dictate", alt, choice(s, "/_flow/key", keys.clone())),
        row("Paste the last dictation again", Some("When the words went to the wrong place."), button("flow:paste", "Paste again", false)),
        row("Microphone", Some("The one Groovy listens to for dictation and calls."), choice(s, "/_flow/mic", mics)),
    ];
    if let Some(m) = x["message"].as_str().filter(|m| !m.is_empty()) {
        top.insert(0, Row { name: m.to_string(), detail: None, ctl: Ctl::None });
    }
    let mut speech = vec![
        row("Speech engine", Some("Whisper (light) knows about 99 languages and uses the model and language picked in Groovy → Voice calls. Parakeet is more accurate in 25 European languages but uses about 670 MB, over Groovy's 400 MB limit."), choice(s, "/_flow/engine", vec![(json!("whisper"), "Whisper".into()), (json!("parakeet"), "Parakeet".into())])),
        row("Cloud speech first", Some("With a Deepgram, OpenAI, ElevenLabs or Google AI key, dictation goes to that service first: it hears names and model numbers better. This computer's engine takes over without a key or a network."), toggle(s, "/_flow/cloudSpeech")),
    ];
    if cloud {
        speech.push(Row { name: t("Deepgram key"), detail: None, ctl: secret("deepgram-api-key", x["deepgram"] == true, "Deepgram key") });
        speech.push(Row { name: String::new(), detail: None, ctl: button("open:deepgram", "Get a key ↗", false) });
    }
    speech.push(row(
        "Learn names from my corrections",
        Some(if cloud { "With a key, the recording goes to that service only, to be turned into text, then is dropped. Without one, it never leaves this computer." } else { "Your voice never leaves this computer: Parakeet or Whisper turns it into text here, and the recording is dropped as soon as it is pasted." }),
        toggle(s, "/_flow/learnWords"),
    ));
    let erase = x["erase"].as_str().unwrap_or("");
    let keep = [("0", "Don't keep"), ("7", "7 days"), ("30", "30 days"), ("365", "1 year"), ("-1", "Forever")].iter().map(|(v, l)| (json!(v.parse::<i64>().unwrap_or(0)), t(l))).collect();
    let other = vec![
        row("Summaries", None, choice(s, "/_flow/summaryEngine", opts(&[("ai", "Groovy's AI (local by default)"), ("off", "No summary")]))),
        row("Open this window when you open Groovy", Some("Not when Groovy starts with the computer."), toggle(s, "/_flow/openAtLaunch")),
        row("Keep the history", Some("The history, the statistics and your notes stay on this computer, in Groovy's folder. Dictations are never saved as audio; a call's audio is deleted as soon as its transcript is written."), choice(s, "/_flow/keepDays", keep)),
        row("Erase the history", None, button("flow:erase:history", if erase == "history" { "Sure?" } else { "Erase the history" }, erase == "history")),
        row(if erase == "everything" { "Erase the history and the statistics?" } else { "Erase everything" }, None, button("flow:erase:everything", "Erase everything", erase == "everything")),
    ];
    let mut history = Vec::new();
    let list = x["history"].as_array().cloned().unwrap_or_default();
    if p["keepDays"] == 0 {
        history.push(row("The history is off. Turn it on in Settings → Privacy.", None, Ctl::None));
    } else if list.is_empty() {
        let key = keys.iter().find(|(v, _)| *v == p["key"]).map_or_else(|| keys[0].1.clone(), |k| k.1.clone());
        history.push(Row { name: tf("Your dictations will show here. Hold {0} in any app and speak.", &[("0", &key)]), detail: None, ctl: Ctl::None });
    }
    for e in list.iter().take(12) {
        let (Some(id), Some(text)) = (e["id"].as_str(), e["text"].as_str()) else { continue };
        let short: String = text.chars().take(90).collect();
        let short = if short.len() < text.len() { format!("{short}…") } else { short };
        history.push(Row { name: short, detail: e["app"].as_str().map(str::to_string), ctl: button(&format!("flow:copy:{id}"), "Copy", false) });
        history.push(Row { name: String::new(), detail: None, ctl: button(&format!("flow:delete:{id}"), "Delete", false) });
    }
    let words = vec![
        Row { name: t("Dictionary"), detail: Some(t("When Groovy hears the words on the left, it writes the ones on the right.")), ctl: field("flow:word", "", "Dictionary") },
        // Dictation's other tabs, native pages of their own.
        row("Snippets", None, button("page:snippets", "Open", false)),
        row("Styles", None, button("page:styles", "Open", false)),
        row("Notetaker", None, button("page:notes", "Open", false)),
        row("Statistics", None, button("page:insights", "Open", false)),
    ];
    vec![
        Card { title: Some(t("Keys")), rows: top },
        Card { title: Some(t("Recognition")), rows: speech },
        Card { title: Some(t("Privacy")), rows: other },
        Card { title: Some(t("History")), rows: history },
        Card { title: None, rows: words },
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
            Row { name: t("AI"), detail: Some(f.ai_line.clone()), ctl: button("page:brains", "Change", false) },
            Row { name: t("« Hey Groovy »"), detail: None, ctl: Ctl::Toggle { key: "wake".into(), on: f.wake_on } },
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
        // The voice card: Fish Audio, his offline voice (her or him), or Windows' (voice.ts's cards).
        "voice" => {
            let p = &s["_flow"];
            json!(if p["voicePick"] == "system" {
                "system"
            } else if p["voiceMode"] == "cloud" && (p["voicePick"] == "fish" || p["voicePick"].as_str().is_none_or(str::is_empty)) {
                "fish"
            } else if p["voiceGender"] == "male" {
                "male"
            } else {
                "female"
            })
        }
        "speed" => {
            let v = s["_flow"]["voiceSpeed"].as_f64().filter(|v| *v > 0.0).unwrap_or(1.0);
            json!(SPEEDS.iter().copied().min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs())).unwrap_or(1.0))
        }
        "/_flow/voiceMode" => json!(if s["_flow"]["voiceMode"] == "cloud" { "cloud" } else { "local" }),
        "/_flow/offlineVoice" => json!(if s["_flow"]["offlineVoice"] == "kokoro" { "kokoro" } else { "light" }),
        "/assistant/switchOnLimit" => json!(s["assistant"]["switchOnLimit"] != false),
        "/chatProvider" => json!(s["chatProvider"].as_str().filter(|p| ["anthropic", "google", "openai", "openrouter"].contains(p)).unwrap_or("llamacpp")),
        "/assistant/jobBrains/writing" | "/assistant/jobBrains/commands" => json!(s.pointer(key).and_then(Value::as_str).unwrap_or("auto")),
        "layout" => json!(tiles_now(&s["islandTiles"]).0),
        "/autoCloseInterval" => json!(nearest_close(s["autoCloseInterval"].as_f64().unwrap_or(0.0))),
        // Defaults as the web reads them (`!== false`).
        "/keepVisible" | "/quietDuringGames" | "/openOnHover" => json!(s.pointer(key).and_then(Value::as_bool) != Some(false)),
        "/screenLook" => json!(match s["screenLook"].as_str() {
            Some("allowed") => "allowed",
            Some("off") => "off",
            _ => "ask",
        }),
        "/unloadAfter" => json!(s["unloadAfter"].as_str().filter(|v| UNLOAD.iter().any(|u| u.0 == *v)).unwrap_or("2m")),
        "/islandShape" => json!(if s["islandShape"] == "classic" { "classic" } else { "pill" }),
        "/islandDepth" => json!(s["islandDepth"].as_str().filter(|v| ["compact", "tall"].contains(v)).unwrap_or("normal")),
        "/islandBackdrop" => json!(s["islandBackdrop"].as_str().filter(|v| ["soft", "solid"].contains(v)).unwrap_or("none")),
        "/wardrobe/autoSeason" => json!(s["wardrobe"]["autoSeason"] != false),
        // skins.ts's parseSkin: the grown looks of earlier versions are their base look's.
        "/groovyLook" => json!(match s["groovyLook"].as_str() {
            Some("ember" | "blaze") => "ember",
            Some("frost" | "tide") => "frost",
            _ => "night",
        }),
        _ => s.pointer(key).cloned().unwrap_or(Value::Null),
    }
}

/// naming.ts's checkName: the name as kept, or why not (a key of t()).
pub fn check_name(raw: &str) -> Result<String, &'static str> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("Give him a name: one letter at least.");
    }
    if name.chars().count() > 20 {
        return Err("20 characters at most.");
    }
    let allowed = |c: char| c.is_alphanumeric() || " .,'’-!?".contains(c) || matches!(c as u32, 0x0300..=0x036F | 0x0900..=0x097F | 0x0980..=0x09FF | 0x0610..=0x061A | 0x064B..=0x065F);
    if !name.chars().all(allowed) || !name.chars().any(char::is_alphanumeric) {
        return Err("Letters, numbers, spaces and simple punctuation only.");
    }
    Ok(name)
}

/// The wardrobe's edits (wardrobe.ts), on the settings' JSON: `off` (everything taken off),
/// `reset` (the default look and colours, presets kept), `preset` (the look worn saved as `arg`),
/// `wear` / `delete` (preset number `arg`). False: nothing changed.
pub fn wardrobe_edit(s: &mut Value, what: &str, arg: &str) -> bool {
    if !s["wardrobe"].is_object() {
        s["wardrobe"] = json!({});
    }
    let w = &mut s["wardrobe"];
    let blank = json!({ "body": "", "body2": "", "glow": "", "eyes": "", "layers": [] });
    if !w["appearance"].is_object() {
        w["appearance"] = blank.clone();
    }
    let n: Option<usize> = arg.parse().ok();
    match what {
        "off" => {
            if w["appearance"]["layers"].as_array().is_none_or(|l| l.is_empty()) {
                return false;
            }
            w["appearance"]["layers"] = json!([]);
        }
        "reset" => {
            w["appearance"] = blank;
            s["groovyLook"] = json!("night");
        }
        "preset" => {
            let name = arg.trim();
            if name.is_empty() {
                return false;
            }
            let look = get(s, "/groovyLook");
            let w = &mut s["wardrobe"];
            let mut list: Vec<Value> = w["presets"].as_array().cloned().unwrap_or_default().into_iter().filter(|p| p["name"] != name).collect();
            list.push(json!({ "name": name, "look": look, "outfit": "none", "appearance": w["appearance"].clone() }));
            // appearance.ts's MAX_PRESETS.
            let keep = list.len().saturating_sub(24);
            w["presets"] = json!(list[keep..].to_vec());
        }
        "wear" => {
            let Some(p) = n.and_then(|i| w["presets"].get(i)).cloned() else { return false };
            w["appearance"] = p["appearance"].clone();
            s["groovyLook"] = p["look"].clone();
        }
        "item" => {
            if can_wear(s, arg).is_err() {
                return false;
            }
            let w = &mut s["wardrobe"];
            let layers: Vec<String> = w["appearance"]["layers"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(str::to_string)).collect();
            w["appearance"]["layers"] = json!(wear_item(&layers, arg));
        }
        "color" | "colorreset" => {
            // "body=#aabbcc": the hex (with or without its #), or the look's own (empty).
            let (key, hex) = arg.split_once('=').unwrap_or((arg, ""));
            if !COLOR_FIELDS.iter().any(|c| c.0 == key) {
                return false;
            }
            let hex = hex.trim().to_lowercase();
            let hex = if hex.is_empty() || what == "colorreset" { String::new() } else if hex.starts_with('#') { hex } else { format!("#{hex}") };
            if !hex.is_empty() && !is_hex(&hex) {
                return false;
            }
            if w["appearance"][key] == hex.as_str() {
                return false;
            }
            w["appearance"][key] = json!(hex);
        }
        "delete" => {
            let Some(list) = w["presets"].as_array_mut() else { return false };
            let Some(i) = n.filter(|i| *i < list.len()) else { return false };
            list.remove(i);
        }
        _ => return false,
    }
    true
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
        "layout" => {
            let next = apply_preset(&s["islandTiles"], v.as_str().unwrap_or("developer"));
            s["islandTiles"] = next;
        }
        "layout-reset" => {
            let next = reset_preset(&s["islandTiles"], v.as_str().unwrap_or("developer"));
            s["islandTiles"] = next;
        }
        // The Auto order's Move up (brains.ts: past the hidden ones; all are shown here).
        "brainOrder:up" => {
            let order = auto_order(&saved_order(s));
            let next = move_up(&order, v.as_str().unwrap_or(""));
            if next == order {
                return false;
            }
            s["assistant"]["brainOrder"] = json!(next);
        }
        "speed" => s["_flow"]["voiceSpeed"] = v,
        // A shortcut's switch, or its recorded keys ("" for none): settings.shortcuts[id].
        k if k.starts_with("sc:on:") => return set_shortcut(s, &k[6..], None, v.as_bool()),
        k if k.starts_with("sc:keys:") => return set_shortcut(s, &k[8..], v.as_str(), Some(true)),
        "sc-reset" => s["shortcuts"] = json!({}),
        // voice.ts: the voice ID trimmed.
        "/_flow/fishVoice" => s["_flow"]["fishVoice"] = json!(v.as_str().unwrap_or("").trim()),
        // voice.ts: the server trimmed; an empty room is "groovy".
        "voice" => {
            let p = &mut s["_flow"];
            match v.as_str() {
                Some("fish") => {
                    p["voicePick"] = json!("fish");
                    p["voiceMode"] = json!("cloud");
                }
                Some("system") => {
                    p["voicePick"] = json!("system");
                    p["voiceMode"] = json!("local");
                }
                Some(g) => {
                    p["voicePick"] = json!("kokoro");
                    p["voiceGender"] = json!(g);
                    p["voiceMode"] = json!("local");
                }
                None => return false,
            }
        }
        "/_flow/voiceOutput" => {
            // ElevenLabs is a cloud voice (voice.ts).
            if v == "elevenlabs" {
                s["_flow"]["voiceMode"] = json!("cloud");
            }
            s["_flow"]["voiceOutput"] = v;
        }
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
    Set(String, Value),
    /// A button: the glue's (`web:<page>`, `page:<page>`, `releases`, …).
    Press(String),
    /// A sidebar page.
    Go(&'static str),
    Close,
}

/// The act of flipping a toggle or picking choice `i`.
pub fn act_of(ctl: &Ctl, pick: Option<usize>) -> Option<Act> {
    match ctl {
        Ctl::Toggle { key, on } => Some(Act::Set(key.clone(), json!(!on))),
        Ctl::Choice { key, options, at } => {
            let i = pick.unwrap_or((at + 1) % options.len().max(1));
            options.get(i).map(|(v, _)| Act::Set(key.clone(), v.clone()))
        }
        Ctl::Button { id, .. } => Some(Act::Press(id.clone())),
        // A field is edited in the window (win.rs), which then sends its Set.
        Ctl::Field { .. } | Ctl::Editor { .. } | Ctl::Diff { .. } | Ctl::Meter { .. } | Ctl::Qr { .. } | Ctl::Face { .. } | Ctl::None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn defaults() -> Value {
        let mut s = serde_json::to_value(Settings::default()).unwrap();
        s["_flow"] = serde_json::to_value(crate::flow::store::Prefs::default()).unwrap();
        s
    }

    #[test]
    fn the_sidebar_is_the_web_one() {
        // hub/nav.ts: 15 pages in 7 groups besides Home, in this order (the Studio edition's section comes after them).
        let web_pages = || nav_pages().filter(|p| !matches!(p.id, "creator" | "skillslib"));
        let ids: Vec<_> = web_pages().map(|p| p.id).collect();
        assert_eq!(ids, ["wardrobe", "brains", "memory", "skills", "speaking", "listening", "dictation", "island", "accounts", "reminders", "browser", "permissions", "general", "system"]);
        let web = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../src/hub/nav.ts")).unwrap();
        for p in web_pages().chain(HIDDEN.iter().filter(|p| !["quick", "shortcuts", "clipboard", "spotify", "mailcard", "discord", "creative", "overview", "recap", "studio"].contains(&p.id))) {
            assert!(web.contains(&format!("p(\"{}\"", p.id)) || web.contains(&format!("{{ id: \"{}\"", p.id)), "{} is a web page", p.id);
            assert!(web.contains(&format!("N_(\"{}\")", p.title)), "{}'s title is the web's", p.id);
        }
        assert_eq!(sidebar_of("sounds"), "speaking");
        assert_eq!(sidebar_of("about"), "general");
        assert_eq!(sidebar_of("brains"), "brains");
        assert_eq!(sidebar_of("notes"), "dictation");
        // Studio: its own section last, its two pages native; none of it in the standard edition.
        let last: Vec<_> = nav_pages().map(|p| p.id).skip(ids.len()).collect();
        if cfg!(feature = "studio") {
            assert_eq!(last, ["creator", "skillslib"]);
            assert!(is_native("creator") && is_native("skillslib"));
        } else {
            assert!(last.is_empty() && !is_native("creator") && page_def("creator").is_none());
        }
    }

    #[test]
    fn every_native_page_draws_and_others_do_not() {
        let s = defaults();
        let f = Facts { version: "0.9.0".into(), ..Default::default() };
        for id in NATIVE {
            let p = page(id, &s, &f).unwrap_or_else(|| panic!("{id}"));
            assert!(!p.cards.is_empty(), "{id}");
        }
        assert!(page("notes", &s, &f).is_some(), "the Notetaker is native now");
        assert!(page("speechsetup", &s, &f).is_some(), "Set up speech is native now");
        // Stage 6: no native page has a button that opens the web Settings.
        for id in NATIVE {
            let p = format!("{:?}", page(id, &s, &f).unwrap());
            assert!(!p.contains("id: \"web"), "{id} still opens the web Settings");
        }
        // Dictation's tabs: each page reads its own state, none opens the web Settings.
        let x = Facts { extra: json!({
            "list": [{ "id": "a", "trigger": "sig", "text": "Best, Sam", "name": "Word", "style": "polished" }],
            "running": [{ "id": "code", "name": "Code" }],
            "stats": { "month": { "words": 1200, "minutesSaved": 75.0, "wordsPerMinute": 140, "dictations": 9 }, "daily": [["2026-12-23", 300], ["2026-12-24", 600]], "apps": { "Word": 900, "Code": 300 } },
            "state": { "notes": [{ "id": "n1", "title": "Standup", "status": "ready", "start": 0, "end": 600, "startLocal": "Today 09:00", "summary": "Shipped.", "keyPoints": ["QR"], "todos": [{ "id": "t1", "text": "Test it", "done": false }] }], "recording": null, "working": [] },
        }), ..Default::default() };
        for id in ["dictation", "snippets", "styles", "notes", "insights"] {
            let p = page(id, &s, &x).unwrap();
            assert!(!format!("{p:?}").contains("\"web"), "{id} has no web hop");
            assert_eq!(sidebar_of(id), "dictation");
        }
        let all = |id: &str| format!("{:?}", page(id, &s, &x).unwrap());
        assert!(all("snippets").contains("snip:edit:a") && all("snippets").contains("« sig »"));
        assert!(all("styles").contains("style:a") && all("styles").contains("style:add:code"));
        assert!(all("insights").contains("1 h 15") && all("insights").contains("75 %"), "{}", all("insights"));
        assert!(all("notes").contains("note:todo:n1:t1") && all("notes").contains("note:summarize:n1"));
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
    fn the_voice_cards_write_flow_prefs_as_the_web_does() {
        let mut s = defaults();
        assert!(set(&mut s, "voice", json!("fish")));
        assert_eq!((s["_flow"]["voicePick"].as_str(), s["_flow"]["voiceMode"].as_str()), (Some("fish"), Some("cloud")));
        assert_eq!(get(&s, "voice"), json!("fish"));
        assert!(set(&mut s, "voice", json!("male")));
        assert_eq!((s["_flow"]["voicePick"].as_str(), s["_flow"]["voiceGender"].as_str(), s["_flow"]["voiceMode"].as_str()), (Some("kokoro"), Some("male"), Some("local")));
        assert!(set(&mut s, "voice", json!("system")));
        assert_eq!(get(&s, "voice"), json!("system"));
        assert!(set(&mut s, "/_flow/voiceOutput", json!("elevenlabs")));
        assert_eq!(s["_flow"]["voiceMode"], "cloud");
        assert!(set(&mut s, "speed", json!(1.25)));
        assert!(set(&mut s, "/_flow/mic", json!("Microphone (USB Audio)")));
        assert!(set(&mut s, "/_flow/voice", json!(true)));
        let p: crate::flow::store::Prefs = serde_json::from_value(s["_flow"].clone()).unwrap();
        assert_eq!(p.voice_speed, 1.25f32);
        assert_eq!(p.mic, "Microphone (USB Audio)");
        assert!(p.voice);
        // The settings still read with the flow member beside them.
        let _: Settings = serde_json::from_value(s).unwrap();
    }

    #[test]
    fn the_auto_order_is_the_web_one() {
        let o = auto_order(&["codex".into(), "nope".into(), "google".into()]);
        assert_eq!(o, ["codex", "google", "anthropic", "openai", "openrouter", "claude-code", "gemini-cli"]);
        assert_eq!(move_up(&o, "google"), ["google", "codex", "anthropic", "openai", "openrouter", "claude-code", "gemini-cli"]);
        assert_eq!(move_up(&o, "codex"), o);
        let mut s = defaults();
        assert!(set(&mut s, "brainOrder:up", json!("openai")));
        let back: Settings = serde_json::from_value(s.clone()).unwrap();
        assert_eq!(back.assistant.brain_order[..3], ["anthropic", "openai", "google"]);
        assert!(!set(&mut s, "brainOrder:up", json!("anthropic")), "the first stays first");
        assert_eq!(get(&s, "/assistant/switchOnLimit"), json!(true));
        assert!(set(&mut s, "/assistant/jobBrains/writing", json!("codex")));
        let back: Settings = serde_json::from_value(s).unwrap();
        assert_eq!(back.assistant.job_brains.get("writing").map(String::as_str), Some("codex"));
    }

    #[test]
    fn subscriptions_show_their_sign_in() {
        let s = defaults();
        let mut f = Facts { keys: json!({ "anthropic": true }), ..Default::default() };
        let p = page("brains", &s, &f).unwrap();
        assert!(p.cards[1].rows.iter().all(|r| r.ctl == Ctl::None), "nothing to press while the accounts are read");
        f.accounts = json!([
            { "id": "claude-code", "installed": true, "signedIn": true, "account": "me@example.com", "plan": "Max" },
            { "id": "codex", "installed": true, "signedIn": false },
            { "id": "gemini-cli", "installed": false, "signedIn": false }
        ]);
        let p = page("brains", &s, &f).unwrap();
        let press = |r: &Row| match &r.ctl {
            Ctl::Button { id, .. } => id.clone(),
            _ => String::new(),
        };
        assert_eq!(p.cards[0].rows[0].name, "Claude · Connected");
        assert_eq!(p.cards[1].rows[0].detail.as_deref(), Some("Signed in as me@example.com · Max"));
        assert_eq!(press(&p.cards[1].rows[0]), "signout:claude-code");
        assert_eq!(press(&p.cards[1].rows[1]), "signin:codex");
        // A tool not on this PC: its steps asked first, then Install and sign in (the user's yes).
        assert_eq!(press(&p.cards[1].rows[2]), "install:gemini-cli");
        f.install = json!({ "gemini-cli": { "steps": ["npm install -g @google/gemini-cli"] } });
        let p = page("brains", &s, &f).unwrap();
        assert!(p.cards[1].rows[2].detail.as_deref().unwrap().contains("\nnpm install -g @google/gemini-cli\n"));
        f.install = json!({ "gemini-cli": { "state": { "running": true, "step": 2, "steps": 3, "kind": "node", "line": "Downloading…" } } });
        let p = page("brains", &s, &f).unwrap();
        assert_eq!(p.cards[1].rows[2].ctl, Ctl::None, "nothing to press while it installs");
        assert!(p.cards[1].rows[2].detail.as_deref().unwrap().starts_with("Installing Node.js, which Gemini CLI needs (step 2 of 3)…\nDownloading…"));
        f.install = json!({ "gemini-cli": { "error": "winget failed" } });
        assert_eq!(press(&page("brains", &s, &f).unwrap().cards[1].rows[2]), "install:gemini-cli");
        f.install = json!({ "gemini-cli": { "node": true } });
        assert_eq!(press(&page("brains", &s, &f).unwrap().cards[1].rows[2]), "nodejs");
        // A key is typed here, masked, and never read back.
        assert!(matches!(&p.cards[0].rows[0].ctl, Ctl::Field { key, secret: true, stored: true, value, .. } if key == "secret:anthropic-api-key" && value.is_empty()));
        assert!(matches!(&p.cards[0].rows[1].ctl, Ctl::Field { secret: true, stored: false, .. }));
        f.sign_out = Some("claude-code".into());
        let p = page("brains", &s, &f).unwrap();
        assert!(matches!(&p.cards[1].rows[0].ctl, Ctl::Button { label, primary: true, .. } if label == "Sign out?"));
    }

    #[test]
    fn permissions_group_and_count_as_the_web_does() {
        let tools: Vec<Value> = serde_json::from_value(json!([
            { "id": "open_url", "label": "Open web pages", "description": "", "permission": "allow", "default": "allow", "alwaysAsks": false },
            { "id": "close_app", "label": "Close apps", "description": "", "permission": "ask", "default": "allow", "alwaysAsks": true },
            { "id": "type_text", "label": "Type text", "description": "", "permission": "deny", "default": "ask", "alwaysAsks": false },
            { "id": "new_thing", "label": "New thing", "description": "", "permission": "ask", "default": "ask", "alwaysAsks": false }
        ]))
        .unwrap();
        let g = grouped(&tools);
        assert_eq!(g.iter().map(|(n, l)| (*n, l.len())).collect::<Vec<_>>(), [("Web and browser", 1), ("Apps and windows", 2), ("Other", 1)]);
        assert_eq!(summary(&tools), (1, 2, 1));
        assert_eq!(changed(&tools), [("type_text".to_string(), "ask".to_string())], "closing apps always asks: not a change");
        let mut s = defaults();
        s["_perms"] = json!({ "open_url": "allow", "close_app": "ask", "type_text": "deny", "new_thing": "ask" });
        let f = Facts { tools: json!(tools), log: json!([{ "tool": "open_url", "args": "{\"url\":\"https://example.com\"}", "outcome": "done", "at": 1 }]), ..Default::default() };
        let p = page("permissions", &s, &f).unwrap();
        let close = p.cards.iter().flat_map(|c| &c.rows).find(|r| r.name == "Close apps").unwrap();
        let Ctl::Choice { options, at, key } = &close.ctl else { panic!() };
        assert_eq!(options.len(), 2, "no Allowed for closing apps");
        assert_eq!((options[*at].0.clone(), key.as_str()), (json!("ask"), "/_perms/close_app"));
        assert!(p.cards.iter().flat_map(|c| &c.rows).any(|r| r.name == "Open web pages · Done"));
        assert!(set(&mut s, "/_perms/type_text", json!("ask")));
    }

    #[test]
    fn skills_list_and_ask_before_removing() {
        let s = defaults();
        let mut f = Facts { skills: json!({ "projects": ["C:\\code\\groovy", "C:\\code\\site"], "project": "C:\\code\\site", "list": null }), ..Default::default() };
        let p = page("skills", &s, &f).unwrap();
        let Ctl::Choice { options, at, .. } = &p.cards[0].rows[1].ctl else { panic!() };
        assert_eq!((options[*at].1.as_str(), options.len()), ("site", 2));
        assert_eq!(p.cards[1].rows[0].name, "Loading…");
        f.skills["list"] = json!([{ "name": "pdf", "description": "", "source": "anthropics/skills", "sourceType": "github" }]);
        let p = page("skills", &s, &f).unwrap();
        let r = &p.cards[1].rows[0];
        assert!(r.detail.as_deref().unwrap().contains("From anthropics/skills"));
        assert!(matches!(&r.ctl, Ctl::Button { id, label, .. } if id == "skill-remove:pdf" && label == "Remove"));
        f.skills["remove"] = json!("pdf");
        let p = page("skills", &s, &f).unwrap();
        assert!(matches!(&p.cards[1].rows[0].ctl, Ctl::Button { label, primary: true, .. } if label == "Remove pdf?"));
    }

    #[test]
    fn layouts_never_overwrite_each_other() {
        let mut s = defaults();
        let mine = json!([{ "id": "site:https://github.com", "kind": "site", "target": "https://github.com", "label": "GitHub", "size": "compact" }]);
        s["islandTiles"] = json!({ "preset": "developer", "tiles": mine.clone(), "saved": { "developer": mine.clone() } });
        assert!(preset_edited(&s["islandTiles"], "developer"));
        assert!(set(&mut s, "layout", json!("everyday")));
        assert_eq!(s["islandTiles"]["tiles"], preset_tiles("everyday"));
        assert!(set(&mut s, "layout", json!("custom")));
        assert_eq!(s["islandTiles"]["tiles"], preset_tiles("everyday"), "Custom starts as a copy of the layout left");
        assert!(set(&mut s, "layout", json!("developer")));
        assert_eq!(s["islandTiles"]["tiles"], mine, "Developer comes back as it was left");
        // The Rust island reads the same tiles.
        let ids: Vec<_> = crate::native_island::home::model::tiles_of(&s["islandTiles"]).into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["site:https://github.com"]);
        assert!(set(&mut s, "layout-reset", json!("developer")));
        assert_eq!(s["islandTiles"]["tiles"], preset_tiles("developer"));
        assert!(!preset_edited(&s["islandTiles"], "developer"));
        assert_eq!(s["islandTiles"]["saved"]["everyday"], preset_tiles("everyday"));
        let _: Settings = serde_json::from_value(s).unwrap();
    }

    #[test]
    fn controls_act_on_their_keys() {
        let s = defaults();
        let p = page("island", &s, &Facts::default()).unwrap();
        let backdrop = p.cards[0].rows.iter().find(|r| r.name == "Backdrop").unwrap();
        let Ctl::Choice { options, at, .. } = &backdrop.ctl else { panic!() };
        assert_eq!(options.iter().map(|o| o.1.as_str()).collect::<Vec<_>>(), ["None", "Soft", "Solid"]);
        assert_eq!(*at, 0);
        assert_eq!(act_of(&backdrop.ctl, Some(2)), Some(Act::Set("/islandBackdrop".into(), json!("solid"))));
        // Arrow keys step through the choices.
        assert_eq!(act_of(&backdrop.ctl, None), Some(Act::Set("/islandBackdrop".into(), json!("soft"))));
        let native = p.cards[0].rows.iter().find(|r| r.name == "Native island (preview)").unwrap();
        assert_eq!(act_of(&native.ctl, None), Some(Act::Set("/nativeIsland".into(), json!(true))));
    }

    #[test]
    fn services_get_their_tiles_as_the_web_gives_them() {
        // tiles.ts's withServices: a tile for each service turned on, none for one turned off.
        let raw = json!({ "preset": "developer", "tiles": [{ "id": "agents", "kind": "agents" }, { "id": "service:integration_stripe", "kind": "service", "target": "integration_stripe" }] });
        let on = with_services(&raw, &["integration_github".into(), "integration_spotify".into()], "integration_claude");
        let ids: Vec<&str> = on["tiles"].as_array().unwrap().iter().filter_map(|x| x["id"].as_str()).collect();
        assert_eq!(ids, ["agents", "service:integration_claude", "service:integration_github", "music"]);
        // Nothing to change: the same JSON back.
        assert_eq!(with_services(&on, &["integration_github".into(), "integration_spotify".into()], "integration_claude"), on);
    }

    #[test]
    fn accounts_type_keys_and_passwords_masked() {
        let s = defaults();
        let f = Facts { extra: json!({ "mail": [{ "id": 4, "kind": "imap", "email": "me@example.com", "host": "imap.example.com" }], "keys": { "github-token": true }, "disconnect": 4 }), ..Default::default() };
        let p = page("accounts", &s, &f).unwrap();
        assert_eq!(p.cards[0].rows[0].name, "me@example.com · IMAP (imap.example.com)");
        assert!(matches!(&p.cards[0].rows[0].ctl, Ctl::Button { id, label, .. } if id == "mail:disconnect:4" && label == "Sure?"));
        let all: Vec<&Row> = p.cards.iter().flat_map(|c| &c.rows).collect();
        // Every password is masked and sent at once; a stored key is never read back.
        assert!(all.iter().any(|r| matches!(&r.ctl, Ctl::Field { key, secret: true, .. } if key == "pass:imap")));
        assert!(all.iter().any(|r| matches!(&r.ctl, Ctl::Field { key, secret: true, stored: true, value, .. } if key == "secret:github-token" && value.is_empty())));
        assert!(all.iter().any(|r| matches!(&r.ctl, Ctl::Field { key, secret: false, .. } if key == "secret:n8n-url")));
    }

    #[test]
    fn reminders_say_when_and_ask_twice_before_deleting() {
        assert_eq!(due_label(1_000_600, 1_000_000, "09:10", false), "in 10 min");
        assert_eq!(due_label(1_000_000 + 2 * 3600 + 5 * 60, 1_000_000, "", false), "in 2 h 5 min");
        assert_eq!(due_label(999_000, 1_000_000, "08:50", false), "overdue · 08:50");
        let s = defaults();
        let f = Facts { extra: json!({ "tasks": [{ "id": 7, "text": "Call Sam", "dueAt": null, "done": false }], "delete": 7, "now": 0 }), ..Default::default() };
        let p = page("reminders", &s, &f).unwrap();
        assert!(matches!(&p.cards[1].rows[0].ctl, Ctl::Toggle { key, on: false } if key == "task:done:7"));
        assert!(matches!(&p.cards[1].rows[1].ctl, Ctl::Button { label, primary: true, .. } if label == "Click again to delete"));
        // Breaks write the web's keys.
        assert!(matches!(&p.cards[2].rows[0].ctl, Ctl::Choice { key, .. } if key == "/breakWater"));
    }

    #[test]
    fn the_wardrobe_edits_as_the_web_does() {
        assert_eq!(check_name("  Mochi   Two "), Ok("Mochi Two".into()));
        assert_eq!(check_name("  "), Err("Give him a name: one letter at least."));
        assert_eq!(check_name("A name far too long for him"), Err("20 characters at most."));
        assert_eq!(check_name("<b>"), Err("Letters, numbers, spaces and simple punctuation only."));
        assert!(check_name("غروفي").is_ok());
        let mut s = defaults();
        s["groovyLook"] = json!("blaze");
        s["wardrobe"] = json!({ "appearance": { "body": "#fff", "body2": "", "glow": "", "eyes": "", "layers": ["hat_beanie"] } });
        assert_eq!(get(&s, "/groovyLook"), json!("ember"));
        assert!(wardrobe_edit(&mut s, "preset", "Cosy"));
        assert_eq!(s["wardrobe"]["presets"][0]["look"], "ember");
        assert!(wardrobe_edit(&mut s, "off", ""));
        assert!(!wardrobe_edit(&mut s, "off", ""), "nothing left to take off");
        assert!(wardrobe_edit(&mut s, "reset", ""));
        assert_eq!(s["groovyLook"], "night");
        assert_eq!(s["wardrobe"]["presets"].as_array().unwrap().len(), 1, "presets are kept");
        assert!(wardrobe_edit(&mut s, "wear", "0"));
        assert_eq!(s["wardrobe"]["appearance"]["layers"], json!(["hat_beanie"]));
        assert!(wardrobe_edit(&mut s, "delete", "0"));
        assert!(serde_json::from_value::<crate::settings::Settings>(s).is_ok(), "still the settings");
    }

    #[test]
    fn single_tiles_are_edited_as_tilesgrid_edits_them() {
        let mut s = defaults();
        s["mainPill"] = json!("integration_claude");
        s["islandTiles"] = json!({ "preset": "custom", "tiles": [
            { "id": "mail", "kind": "mail", "target": "", "label": "", "size": "expanded" },
            { "id": "app:C:\\x\\Code.lnk", "kind": "app", "target": "C:\\x\\Code.lnk", "label": "", "size": "compact" },
            { "id": "service:integration_github", "kind": "service", "target": "integration_github", "label": "", "size": "compact" },
        ] });
        s["activeIntegrations"] = json!(["integration_github"]);
        let ids = |s: &Value| s["islandTiles"]["tiles"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        // withServices adds the main tool's tile.
        assert!(tile_edit(&mut s, "size", "mail", ""));
        assert_eq!(s["islandTiles"]["tiles"][0]["size"], "compact");
        assert_eq!(ids(&s).last().unwrap(), "service:integration_claude", "the main tool always has its tile");
        assert_eq!(s["islandTiles"]["saved"]["custom"][0]["size"], "compact", "that layout alone changes");
        assert!(tile_edit(&mut s, "up", "app:C:\\x\\Code.lnk", ""));
        assert_eq!(ids(&s)[0], "app:C:\\x\\Code.lnk");
        assert!(!tile_edit(&mut s, "up", "app:C:\\x\\Code.lnk", ""), "already first");
        assert_eq!(tile_name(&s["islandTiles"]["tiles"][0]), "Code");
        assert!(tile_edit(&mut s, "rename", "app:C:\\x\\Code.lnk", "  My   editor "));
        assert_eq!(s["islandTiles"]["tiles"][0]["label"], "My editor");
        assert!(tile_edit(&mut s, "rename", "app:C:\\x\\Code.lnk", "Code"), "its usual name is no name");
        assert_eq!(s["islandTiles"]["tiles"][0]["label"], "");
        // Hiding one's own keeps it; hiding a service turns it off.
        assert!(tile_edit(&mut s, "hide", "app:C:\\x\\Code.lnk", ""));
        assert_eq!(s["islandTiles"]["hidden"][0]["kind"], "app");
        assert!(tile_entries(&s).iter().any(|(x, shown)| !shown && x["kind"] == "app"));
        assert!(tile_edit(&mut s, "hide", "service:integration_github", ""));
        assert_eq!(s["activeIntegrations"], json!([]));
        assert!(!tile_edit(&mut s, "hide", "service:integration_claude", ""), "the main tool stays");
        assert!(tile_edit(&mut s, "show", "app:C:\\x\\Code.lnk", ""));
        assert_eq!(s["islandTiles"]["hidden"], json!([]));
        assert!(tile_edit(&mut s, "show", "service:integration_notion", ""));
        assert_eq!(s["activeIntegrations"], json!(["integration_notion"]), "a service tile shown turns it on");
        assert!(tile_edit(&mut s, "show", "reminders", ""));
        assert!(ids(&s).contains(&"reminders".to_string()));
        assert!(serde_json::from_value::<crate::settings::Settings>(s.clone()).is_ok(), "still the settings");
        // The rows: each tile, its menu when open.
        *TILE_MENU.lock().unwrap() = Some("mail".into());
        let rows = tile_rows(&s);
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, .. } if id == "tile:size:mail")));
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Field { key, .. } if key == "tile:rename:mail")));
        assert!(!rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, .. } if id == "tile:remove:mail")), "Groovy's own tiles hide, never go");
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, .. } if id == "tile:show:clipboard")));
        *TILE_MENU.lock().unwrap() = None;
    }

    #[test]
    fn the_wardrobe_studio_is_native() {
        assert_eq!(ITEMS.len(), 45);
        let l = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        // One item per slot; the same item again takes it off.
        assert_eq!(wear_item(&l(&["leafCrown", "shades"]), "acornCap"), l(&["acornCap", "shades"]));
        assert_eq!(wear_item(&l(&["acornCap", "shades"]), "shades"), l(&["acornCap"]));
        assert_eq!(wear_item(&l(&["bowTie"]), "jingleBellCollar"), l(&["jingleBellCollar"]), "a seasonal neck item takes the neck");
        let mut s = defaults();
        s["wardrobe"] = json!({ "appearance": { "body": "", "body2": "", "glow": "", "eyes": "", "layers": [] } });
        assert!(wardrobe_edit(&mut s, "item", "shades"));
        assert!(!wardrobe_edit(&mut s, "item", "diamondCrown"), "it waits for stage 6");
        assert!(!wardrobe_edit(&mut s, "item", "pumpkinCap"), "seasonal: once earned");
        s["seasonalEarned"] = json!(["pumpkinCap"]);
        s["growths"] = json!({ "night": { "reached": 6 } });
        assert!(wardrobe_edit(&mut s, "item", "pumpkinCap") && wardrobe_edit(&mut s, "item", "diamondCrown"));
        assert_eq!(s["wardrobe"]["appearance"]["layers"], json!(["diamondCrown", "shades"]));
        assert!(wardrobe_edit(&mut s, "color", "body=AABBCC"));
        assert_eq!(s["wardrobe"]["appearance"]["body"], "#aabbcc");
        assert!(!wardrobe_edit(&mut s, "color", "glow=#12"), "not a colour");
        assert!(wardrobe_edit(&mut s, "colorreset", "body"));
        assert_eq!(s["wardrobe"]["appearance"]["body"], "");
        assert!(serde_json::from_value::<crate::settings::Settings>(s.clone()).is_ok());
        let cards = studio(&s);
        assert!(matches!(&cards[0].rows[0].ctl, Ctl::Face { .. }), "his live preview first");
        let all = format!("{cards:?}");
        assert!(all.contains("wardrobe:item:leafCrown") && all.contains("wardrobe:color:eyes"));
        let f = Facts::default();
        assert!(!format!("{:?}", page("wardrobe", &s, &f)).contains("\"web\""), "no hop to the web Studio");
    }

    #[test]
    fn the_pairing_code_is_a_native_qr() {
        let mut s = defaults();
        assert!(pairing_rows(&s, &Value::Null).is_empty(), "nothing while the phone link is off");
        s["phoneLink"] = json!(true);
        let ask = pairing_rows(&s, &Value::Null);
        assert!(matches!(&ask[0].ctl, Ctl::Button { id, .. } if id == "phone:pair"), "only when asked for");
        let p = json!({ "side": 21, "dark": vec![true; 441], "host": "192.168.1.2", "port": 47821, "relay": null });
        let rows = pairing_rows(&s, &p);
        assert!(matches!(&rows[0].ctl, Ctl::Qr { side: 21, dark } if dark.len() == 441));
        assert_eq!(rows[0].detail.as_deref(), Some("The phone connects to 192.168.1.2:47821"));
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, .. } if id == "phone:renew")));
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, .. } if id == "phone:copy")));
        let f = Facts { extra: json!({ "pairing": p }), ..Default::default() };
        assert!(!format!("{:?}", page("browser", &s, &f)).contains("web:phone"), "no hop to the web page");
    }

    #[test]
    fn the_call_options_are_native() {
        let mut s = defaults();
        let c = json!({ "instant": ["openai"], "installed": ["base"], "whisper": true });
        let card = calls(&s, &c);
        let keys: Vec<String> = card.rows.iter().filter_map(|r| match &r.ctl {
            Ctl::Toggle { key, .. } | Ctl::Choice { key, .. } | Ctl::Field { key, .. } => Some(key.clone()),
            Ctl::Button { id, .. } => Some(id.clone()),
            _ => None,
        }).collect();
        for k in ["/voiceCall", "/voiceSpeak", "/voiceInterrupt", "/instantVoice", "/callSummary", "/listeningView", "/voiceModel", "whisper-remove"] {
            assert!(keys.iter().any(|x| x == k), "{k} in {keys:?}");
        }
        let instant = card.rows.iter().find_map(|r| match &r.ctl { Ctl::Choice { key, options, .. } if key == "/instantVoice" => Some(options.len()), _ => None });
        assert_eq!(instant, Some(2), "only the voices with a key");
        assert!(card.rows.iter().any(|r| matches!(&r.ctl, Ctl::Toggle { key, on: true } if key == "/voiceInterrupt")), "on by default, as the web reads it");
        // LiveKit is gone (the owner, Dec 2026): no engine to pick, nothing of it on the page.
        assert!(!format!("{card:?}").to_lowercase().contains("livekit"));
        assert!(set(&mut s, "/voiceCall", json!(false)));
        assert!(serde_json::from_value::<crate::settings::Settings>(s).is_ok());
        let f = Facts::default();
        assert!(!format!("{:?}", page("listening", &defaults(), &f)).contains("web:listening\", label: \"Open in"), "no hop for the call options");
    }

    #[test]
    fn skills_are_added_from_github_natively() {
        let k = json!({ "projects": ["C:/p"], "project": "C:/p", "list": [{ "name": "pdf" }], "repo": "anthropics/skills",
            "scan": { "repo": "anthropics/skills", "folder": "", "total": 2, "skills": [
                { "skill": "pdf", "source": "https://github.com/anthropics/skills/tree/HEAD/pdf", "files": ["a.py"], "frontmatter": { "description": "PDFs." }, "token": "t1" },
                { "skill": "docx", "source": "s", "files": [], "frontmatter": {}, "token": "t2" } ] } });
        let f = Facts { skills: k, ..Default::default() };
        let cards = skills(&f);
        let gh = cards.iter().find(|c| c.title.as_deref() == Some("From GitHub")).expect("its card");
        assert!(gh.rows.iter().any(|r| matches!(&r.ctl, Ctl::Field { key, value, .. } if key == "skills:repo" && value == "anthropics/skills")));
        assert!(gh.rows.iter().any(|r| r.name == "2 skills in anthropics/skills."));
        let pdf = gh.rows.iter().find(|r| r.name == "pdf").unwrap();
        assert!(pdf.detail.as_deref().unwrap().contains("Already added"), "{:?}", pdf.detail);
        assert!(pdf.detail.as_deref().unwrap().contains("2 files"));
        assert!(gh.rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, .. } if id == "skill-add:1")));
        let all = format!("{cards:?}");
        assert!(!all.contains("web:skills"), "no hop to the web page left");
    }

    #[test]
    fn shortcuts_are_recorded_as_the_web_records_them() {
        // shortcuts.ts's recordPress, from Windows' virtual keys.
        assert_eq!(record_press(0x11, true, false, false, false), Recorded::Pending, "Ctrl alone waits");
        assert_eq!(record_press(0xA4, false, true, false, false), Recorded::Pending);
        assert_eq!(record_press(0x1B, false, false, false, false), Recorded::Cancel);
        assert_eq!(record_press(0x08, false, false, false, false), Recorded::Clear);
        assert_eq!(record_press(0x2E, false, false, false, false), Recorded::Clear);
        assert_eq!(record_press(0x4B, false, false, true, false), Recorded::NeedsModifier, "Shift alone isn't enough");
        assert_eq!(record_press(0xAD, true, true, false, false), Recorded::Unsupported, "a media key");
        assert_eq!(record_press(0x4B, true, true, false, false), Recorded::Keys("Ctrl+Alt+K".into()));
        assert_eq!(record_press(0x20, true, false, true, true), Recorded::Keys("Ctrl+Shift+Super+Space".into()));
        assert_eq!(record_press(0xBC, true, true, false, false), Recorded::Keys("Ctrl+Alt+Comma".into()));
        assert_eq!(record_press(0x27, true, true, false, false), Recorded::Keys("Ctrl+Alt+Right".into()));
        assert_eq!(record_press(0x7B, false, true, false, false), Recorded::Keys("Alt+F12".into()));
        // Every recorded key parses in Rust (what shortcuts::apply registers).
        for vk in (0x08..=0xDEu16).filter(|v| vk_name(*v).is_some()) {
            if let Recorded::Keys(k) = record_press(vk, true, true, false, false) {
                assert!(crate::shortcuts::parse(&k).is_some(), "{k} parses");
            }
        }
        assert_eq!(display_keys("Ctrl+Alt+Right"), "Ctrl+Alt+→");
        assert_eq!(display_keys("Ctrl+Alt+Comma"), "Ctrl+Alt+,");
        assert_eq!(display_keys("Super+Space"), "Win+Space");
        assert_eq!(display_keys(""), "—");
        // The page: each ported action's switch and keys; a switch and a recording write settings.shortcuts.
        let mut s = defaults();
        let f = Facts { extra: json!({ "recording": "openChat" }), ..Default::default() };
        let p = page("shortcuts", &s, &f).unwrap();
        let rows: Vec<&Row> = p.cards.iter().flat_map(|c| &c.rows).collect();
        let ported = crate::shortcuts::ACTIONS.iter().filter(|d| d.ported).count();
        assert_eq!(rows.iter().filter(|r| matches!(&r.ctl, Ctl::Toggle { key, .. } if key.starts_with("sc:on:"))).count(), ported);
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, label, .. } if id == "sc:rec:openChat" && label == "Press keys…")));
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, label, .. } if id == "sc:rec:muteToggle" && label == "Ctrl+Alt+S")));
        assert!(!rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, .. } if id == "sc:rec:toggleIsland")), "off by default: no keys to press");
        assert!(set(&mut s, "sc:on:toggleIsland", json!(true)));
        assert_eq!(s["shortcuts"]["toggleIsland"], json!({ "keys": "Ctrl+Alt+N", "enabled": true }));
        assert!(set(&mut s, "sc:keys:openChat", json!("Ctrl+Alt+K")));
        // Ctrl+Alt+K is circleAsk's too: both are marked, as the web's duplicates.
        let mut d = duplicate_shortcuts(&s);
        d.sort();
        assert_eq!(d, ["circleAsk", "openChat"]);
        let p = format!("{:?}", page("shortcuts", &s, &Facts::default()).unwrap());
        assert!(p.contains("Used twice"));
        assert!(serde_json::from_value::<Settings>(s.clone()).is_ok(), "survives the settings' type");
        assert!(set(&mut s, "sc-reset", json!(true)));
        assert_eq!(s["shortcuts"], json!({}));
        assert_eq!(sidebar_of("shortcuts"), "general");
        assert!(format!("{:?}", page("general", &defaults(), &Facts::default()).unwrap()).contains("page:shortcuts"));
    }

    #[test]
    fn the_hops_to_the_web_settings_are_native() {
        let s = defaults();
        // Speaking: the Fish Audio card (key masked, voice ID, model, test) and ElevenLabs' key.
        let mut sp = defaults();
        sp["_flow"]["voiceOutput"] = json!("elevenlabs");
        sp["_flow"]["fishVoice"] = json!("abc");
        let f = Facts { tts: json!({ "fishKey": true, "fishModels": ["s1", "s2-pro"], "monthGbp": 1.5, "monthChars": 300 }), extra: json!({ "eleven": true }), ..Default::default() };
        let p = page("speaking", &sp, &f).unwrap();
        let rows: Vec<&Row> = p.cards.iter().flat_map(|c| &c.rows).collect();
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Field { key, secret: true, stored: true, value, .. } if key == "secret:fish-audio-api-key" && value.is_empty())));
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Field { key, secret: true, stored: true, .. } if key == "secret:elevenlabs-api-key")));
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Field { key, value, secret: false, .. } if key == "/_flow/fishVoice" && value == "abc")));
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Choice { key, options, at } if key == "/_flow/fishModel" && options.len() == 2 && *at == 1)));
        assert!(rows.iter().any(|r| r.name == "Test voice" && r.detail.as_deref() == Some("About £1.50 this month (300 characters sent)")));
        let mut v = defaults();
        assert!(set(&mut v, "/_flow/fishVoice", json!("  id42 ")));
        assert_eq!(v["_flow"]["fishVoice"], "id42", "trimmed, as voice.ts");
        // Listening: Parakeet's download, its progress, a failure's Retry, ✓ Installed then Remove.
        let pk = |st: Value, extra: Value| parakeet_row(&Facts { flow: json!({ "models": { "parakeet": st } }), extra, ..Default::default() });
        assert!(matches!(pk(json!({ "state": "missing" }), json!({})).ctl, Ctl::Button { ref id, .. } if id == "models-download"));
        let r = pk(json!({ "state": "downloading", "fraction": 0.42 }), json!({}));
        assert!(matches!(r.ctl, Ctl::Meter { value, .. } if (value - 0.42).abs() < 1e-6));
        assert_eq!(r.detail.as_deref(), Some("Downloading… 42%"));
        assert!(matches!(pk(json!({ "state": "failed", "error": "no net" }), json!({})).ctl, Ctl::Button { ref label, .. } if label == "Retry"));
        assert!(matches!(pk(json!({ "state": "ready" }), json!({})).ctl, Ctl::Button { ref label, .. } if label == "✓ Installed"));
        assert!(matches!(pk(json!({ "state": "ready" }), json!({ "removeModels": true })).ctl, Ctl::Button { ref label, primary: true, .. } if label == "Remove the models"));
        // Brains → Local models: Connect for each; once connected, Use in chat and Disconnect.
        let p = format!("{:?}", page("brains", &s, &Facts::default()).unwrap());
        for id in ["ollama", "lmstudio", "custom"] {
            assert!(p.contains(&format!("local-connect:{id}")) && p.contains(&format!("local-url:{id}")));
        }
        assert!(p.contains("secret:local-key"));
        let mut c = defaults();
        c["ollamaUrl"] = json!("http://127.0.0.1:11434");
        c["chatProvider"] = json!("ollama");
        let p = format!("{:?}", page("brains", &c, &Facts::default()).unwrap());
        assert!(p.contains("local-off:ollama") && p.contains("label: \"In use\"") && !p.contains("local-connect:ollama"));
        assert_eq!(exposure_note("", false).unwrap(), "Nothing leaves your PC: the server runs on this computer.");
        assert_eq!(exposure_note("localhost:1234", false).unwrap(), "Nothing leaves your PC: the server runs on this computer.");
        assert_eq!(exposure_note("https://llm.example.com", false).unwrap(), "This address is another machine: what you ask is sent to it.");
        assert!(exposure_note("http://10.0.0.2:8000", true).unwrap().starts_with("Warning"));
        assert_eq!(exposure_note("ftp://x", false).unwrap(), "Not a valid http:// or https:// address.");
        // Permissions → what skills let coding agents do, in plain words (permissions.ts's agentTools).
        assert_eq!(plain_tool("Bash(npm test)"), "Run commands in a terminal: npm test");
        assert_eq!(plain_tool("Read"), "Read files");
        assert_eq!(plain_tool("mcp__x"), "mcp__x");
        let list = json!([{ "name": "deploy", "allowedTools": ["Bash(npm test)", "Read"] }, { "name": "docs", "allowedTools": ["Read"] }]);
        let tools = agent_tools(&list);
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[1], ("Read files".to_string(), "Read".to_string(), vec!["deploy".to_string(), "docs".to_string()]));
        let f = Facts { skills: json!({ "list": list }), ..Default::default() };
        let p = format!("{:?}", page("permissions", &s, &f).unwrap());
        assert!(p.contains("Allowed without asking by: deploy, docs"));
        let p = format!("{:?}", page("permissions", &s, &Facts { skills: json!({ "list": [] }), ..Default::default() }).unwrap());
        assert!(p.contains("No skill in this project lets an agent skip asking."));
        // Memory: add, and each memory's Edit opens its text, kind, Pin and Delete (twice).
        let m = json!({ "memories": [{ "id": 7, "kind": "project", "content": "Groovy is Rust", "pinned": true }], "open": 7, "delete": 7, "dir": "C:/notes" });
        let p = page("memory", &s, &Facts { memory: m, ..Default::default() }).unwrap();
        let rows: Vec<&Row> = p.cards.iter().flat_map(|c| &c.rows).collect();
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Field { key, .. } if key == "mem:add")));
        assert!(rows.iter().any(|r| r.name == "Groovy is Rust" && r.detail.as_deref() == Some("Project · Pinned")));
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Field { key, value, .. } if key == "mem:text:7" && value == "Groovy is Rust")));
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Choice { key, at: 2, .. } if key == "mem:kind:7")));
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, label, .. } if id == "mem:del:7" && label == "Click again to delete")));
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Field { key, value, .. } if key == "mem:dir" && value == "C:/notes")));
        // Quick settings' AI goes to the native Brains.
        assert!(format!("{:?}", page("quick", &s, &Facts::default()).unwrap()).contains("page:brains"));
    }

    #[test]
    fn speech_is_set_up_natively() {
        let mut s = defaults();
        s["_flow"]["engine"] = json!("parakeet");
        let f = Facts { flow: json!({ "mics": [{ "name": "USB mic" }], "models": { "parakeet": { "state": "missing" }, "downloadMb": 640 } }), extra: json!({ "level": 0.5, "pending": "voice" }), ..Default::default() };
        let p = page("speechsetup", &s, &f).unwrap();
        let rows: Vec<&Row> = p.cards.iter().flat_map(|c| &c.rows).collect();
        assert_eq!(p.cards.len(), 3);
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Choice { key, options, .. } if key == "/_flow/mic" && options.len() == 2)));
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Meter { value, .. } if (*value - 0.5).abs() < 1e-6)));
        assert!(rows.iter().any(|r| r.detail.as_deref() == Some("The most accurate, offline, 25 languages. Downloaded once (about 640 MB).")));
        assert!(!rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, .. } if id == "setup-done")), "no Done before a test heard something");
        let f2 = Facts { extra: json!({ "heard": true, "pending": "voice", "test": "Heard: “hello”" }), ..f };
        let p = page("speechsetup", &s, &f2).unwrap();
        let rows: Vec<&Row> = p.cards.iter().flat_map(|c| &c.rows).collect();
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, label, .. } if id == "setup-done" && label == "Done: turn on « Hey Groovy »")));
        assert!(rows.iter().any(|r| r.name == "Heard: “hello”"));
        assert_eq!(sidebar_of("speechsetup"), "dictation");
    }

    #[test]
    fn the_clipboard_card_is_native() {
        let mut s = defaults();
        s["clipboardHistory"] = json!(true);
        let long = "word ".repeat(30);
        let f = Facts { extra: json!({ "items": [{ "text": "hello\n  world", "at": 1 }, { "text": long, "at": 2 }] }), ..Default::default() };
        let p = page("clipboard", &s, &f).unwrap();
        let rows: Vec<&Row> = p.cards.iter().flat_map(|c| &c.rows).collect();
        assert_eq!(rows[0].name, "hello world");
        assert!(matches!(&rows[0].ctl, Ctl::Button { id, .. } if id == "clip:copy:0"));
        assert_eq!(rows[1].name.chars().count(), 60);
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, .. } if id == "clip-clear")));
        let p = format!("{:?}", page("clipboard", &defaults(), &Facts::default()).unwrap());
        assert!(p.contains("/clipboardHistory") && p.contains("Nothing copied yet."));
    }

    #[test]
    fn every_word_is_in_all_ten_languages() {
        // The native pages use the web's strings (and extra.json's): each has its translations.
        let s = defaults();
        let f = Facts { version: "1".into(), ..Default::default() };
        let mut words = vec![];
        for id in NATIVE.iter().chain(&["dictation"]) {
            let p = page(id, &s, &f).unwrap_or_else(|| web_page(id));
            words.push(p.title.clone());
            words.push(p.subtitle.clone());
            for c in &p.cards {
                words.extend(c.title.clone());
                for r in &c.rows {
                    words.push(r.name.clone());
                    words.extend(r.detail.clone());
                    match &r.ctl {
                        Ctl::Choice { options, key, .. } if key != "/language" => words.extend(options.iter().map(|o| o.1.clone())),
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
        // Names, numbers and lines made of other translated lines (the check's ✓ / ✗) are not keys.
        let own = |w: &str| {
            w.is_empty() || w == "Groovy" || w.starts_with("Groovy ") || w.contains(" s after") || w.ends_with(" s") || w.ends_with('×') || w.starts_with(['✓', '✗']) || w.contains(" · ")
                || w.starts_with(|c: char| c.is_ascii_digit())
                || w.starts_with("After ")
                // A template with its number filled in (its key is checked below).
                || w.contains(|c: char| c.is_ascii_digit())
                // Services' names, and lines made of them and a template (its key is checked below).
                || SERVICES.iter().any(|sv| w == sv.1 || w.starts_with(&format!("{} needs", sv.1)))
                || ["Gmail", "Outlook / Hotmail", "Discord", "Instagram"].contains(&w)
                || w.starts_with("More for ")
                || w.starts_with("Connect ")
                || w.starts_with("iCloud needs")
                || w.starts_with("Turn on any service")
                || w.starts_with("Right ")
                || w.starts_with("Your dictations will show here.")
                || ["Ctrl + Win", "Whisper", "Parakeet", "Ollama", "LM Studio", "s2-pro", "—", "…"].contains(&w)
                // Keys (Ctrl+Alt+N), warnings made of a translated line, templates checked below.
                || w.contains('+')
                || w.starts_with('⚠')
                || w.starts_with("Your own key, kept in the ")
                || ["Fish Audio", "DuckDuckGo", "Ivy", "Leo", "ElevenLabs", "Claude", "Gemini", "OpenAI", "OpenRouter", "Claude Code", "Codex", "Gemini (sign-in)"].contains(&w)
        };
        let mut missing = Vec::new();
        for lang in crate::i18n::LANGUAGES.iter().filter(|l| **l != "en") {
            for w in words.iter().filter(|w| !own(w)) {
                if !crate::i18n::has(lang, w) {
                    missing.push(format!("{lang}: {w}"));
                }
            }
        }
        for key in ["More for {name}", "in {n} min", "Tomorrow {time}", "Every {0} min", "in {h} h {m} min", "in {n} days", "overdue · {date}", "Right {0}", "Your dictations will show here. Hold {0} in any app and speak.", "Connect {name}", "{name} needs its key to show anything: paste it here.", "iCloud needs an app-specific password, not your Apple ID password: ", "how to make one", " (Sign-In and Security → App-Specific Passwords).", "Turn on any service: each one gets a tile on the island, in the order set in My island. Keys are stored in the {store}, never on disk.",
            // Stage 6's pages.
            "Your own key, kept in the {store}. Fish Audio bills by text length; its terms apply.", "About £{gbp} this month ({chars} characters sent)", "Downloading… {pct}%", "Heard: “{0}”", "Listening… {0}", "Types “{char}”",
            "No models yet. Download one in {name} first.", "Saved to {path}", "The most accurate, offline, 25 languages. Downloaded once (about {0} MB)."] {
            for lang in crate::i18n::LANGUAGES.iter().filter(|l| **l != "en") {
                if !crate::i18n::has(lang, key) {
                    missing.push(format!("{lang}: {key}"));
                }
            }
        }
        assert!(missing.is_empty(), "not translated: {missing:#?}");
        // Arabic reads them in Arabic.
        crate::i18n::set_for_test("ar");
        assert_ne!(page("island", &s, &f).unwrap().title, "Layout & tiles");
        crate::i18n::set_for_test("en");
    }

    #[test]
    fn the_studio_page_shows_projects_files_the_open_file_search_and_git() {
        let f = |extra: Value| Facts { extra, ..Facts::default() };
        let p = page("studio", &defaults(), &f(json!({}))).unwrap();
        assert_eq!(p.cards.len(), 1, "no project open: only the projects");
        let x = json!({
            "workspaces": [{ "id": 3, "name": "app", "path": "C:/app", "exists": true, "git": true }, { "id": 4, "name": "old", "path": "C:/old", "exists": false, "git": false }],
            "ws": 3, "dir": "src", "entries": [{ "name": "lib", "path": "src/lib", "dir": true, "size": 0 }, { "name": "main.rs", "path": "src/main.rs", "dir": false, "size": 9 }],
            "file": { "path": "src/main.rs", "text": "fn main() {\n\tprintln!(\"hi\");\n}" },
            "hits": [{ "path": "src/main.rs", "line": 2, "text": "println" }], "git": { "what": "status", "text": "## main\n M src/main.rs" }
        });
        let p = page("studio", &defaults(), &f(x)).unwrap();
        let all = format!("{:?}", p);
        for id in ["studio:ws:4", "studio:add", "studio:dir:src/lib", "studio:file:src/main.rs", "studio:dir:", "studio:search", "studio:git:diff"] {
            assert!(all.contains(id), "{id}");
        }
        assert!(!all.contains("studio:ws:3"), "the open project has no Open");
        assert_eq!(p.cards.len(), 7);
        // The editor (its text put in by token), Save, Find, History, Delete; then the AI.
        assert_eq!(p.cards[2].rows.len(), 5);
        assert!(matches!(&p.cards[2].rows[0].ctl, Ctl::Editor { text, .. } if text.contains("\tprintln")));
        assert_eq!(p.cards[2].title.as_deref(), Some("src/main.rs"));
        for id in ["studio:save", "studio:find", "studio:ask", "studio:incl", "studio:newproj"] {
            assert!(all.contains(id), "{id}");
        }
        assert_eq!(p.cards[3].title.as_deref(), Some("AI"));
        let git = p.cards.iter().find(|c| c.title.as_deref() == Some("Git")).unwrap();
        assert!(git.rows.iter().any(|r| r.name == " M src/main.rs"));
        for id in ["studio:history", "studio:delete", "studio:cmd", "studio:commit-msg", "studio:gitdo:commit", "studio:gitdo:push"] {
            assert!(all.contains(id), "{id}");
        }
        let mut x2 = json!({ "workspaces": [{ "id": 3, "name": "app", "path": "C:/app", "exists": true }], "ws": 3,
            "file": { "path": "a.txt", "text": "x" }, "history": [{ "id": 8, "reason": "edited in the Studio", "at": 86_400 + 3_660, "existed": true, "size": 5 }],
            "run": { "id": 1, "command": "npm test", "output": "ok\nall good" } });
        let p = page("studio", &defaults(), &f(x2.clone())).unwrap();
        let all = format!("{:?}", p);
        assert!(all.contains("studio:restore:8") && all.contains("1970-01-02 01:01") && all.contains("studio:stop") && all.contains("all good"));
        x2["run"]["done"] = json!(true);
        x2["run"]["code"] = json!(0);
        let all = format!("{:?}", page("studio", &defaults(), &f(x2)).unwrap());
        assert!(!all.contains("studio:stop"), "done: no Stop");
    }

    #[test]
    fn the_studio_editor_marks_unsaved_changes_a_change_on_disk_and_big_files() {
        let f = |extra: Value| Facts { extra, ..Facts::default() };
        let base = json!({ "workspaces": [{ "id": 3, "name": "app", "path": "C:/app", "exists": true }], "ws": 3, "file": { "path": "a.rs", "text": "x", "token": 7, "dirty": true } });
        let p = page("studio", &defaults(), &f(base.clone())).unwrap();
        let ed = p.cards.iter().find(|c| c.title.as_deref() == Some("● a.rs")).expect("the unsaved mark in the title");
        assert!(matches!(&ed.rows[0].ctl, Ctl::Editor { token: 7, label, .. } if label.contains("unsaved")), "the screen reader hears it too");
        assert!(ed.rows.iter().any(|r| r.ctl == Ctl::Button { id: "studio:save".into(), label: "Save".into(), primary: true }), "Save stands out when there is something to save");
        let mut x = base.clone();
        x["file"]["conflict"] = json!(true);
        let all = format!("{:?}", page("studio", &defaults(), &f(x)).unwrap());
        assert!(all.contains("studio:reload") && all.contains("studio:keep"));
        let mut x = base;
        x["file"] = json!({ "path": "big.log", "text": "a\nb", "readOnly": true });
        let p = page("studio", &defaults(), &f(x)).unwrap();
        let all = format!("{p:?}");
        assert!(!all.contains("Editor {") && all.contains("read-only"), "a big file is shown, not edited");
    }

    #[test]
    fn the_studio_ai_shows_its_proposals_as_diffs_with_apply_and_reject() {
        let f = |extra: Value| Facts { extra, ..Facts::default() };
        let d = crate::studio_ai::from_edit("a\nb\n", "a\nc\n");
        let diff: Vec<Value> = crate::studio_ai::shown(&d, 50).into_iter().map(|(k, s)| json!([k, s])).collect();
        let x = json!({ "workspaces": [{ "id": 3, "name": "app", "path": "C:/app", "exists": true }], "ws": 3,
            "ai": { "question": "fix", "consent": "This sends your question to Claude, online.", "answer": "Here.",
                "proposals": { "files": [{ "path": "a.txt", "added": 1, "removed": 1, "diff": diff }, { "path": "n.rs", "newFile": true, "added": 1, "removed": 0, "diff": [], "state": "rejected" }], "commands": ["cargo test"] } } });
        let p = page("studio", &defaults(), &f(x)).unwrap();
        let ai = p.cards.iter().find(|c| c.title.as_deref() == Some("AI")).unwrap();
        let all = format!("{ai:?}");
        for id in ["studio:ask-send", "studio:ask-cancel", "studio:apply:0", "studio:reject:0", "studio:runcmd:0"] {
            assert!(all.contains(id), "{id}");
        }
        assert!(!all.contains("studio:apply:1") && all.contains("Rejected"), "a rejected one has no Apply");
        assert!(ai.rows.iter().any(|r| r.name == "+ c" && r.ctl == Ctl::Diff { kind: 1 }) && ai.rows.iter().any(|r| r.name == "− b" && r.ctl == Ctl::Diff { kind: -1 }));
        assert!(ai.rows.iter().any(|r| r.name.starts_with("n.rs (new file)")));
    }
}
