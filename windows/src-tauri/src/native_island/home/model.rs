// The native home's pure part (Rust UI stage 2): the tiles the user chose
// (settings.islandTiles, read like core/tiles.ts parseTiles), what comes up
// next, which cells show on which page, turning pages, how a tile grows and
// when the player shows. A port of core/home.ts; its tests (tests/home.test.mjs)
// are ported below, so both islands follow the same rules until stage 6.

use serde_json::Value;

use crate::i18n::{t, tf};

/// A meeting starting within this many minutes comes first.
pub const MEETING_WINDOW_MIN: i64 = 30;
/// A reminder due within this many minutes is "up next".
pub const REMINDER_WINDOW_MIN: i64 = 15;
/// After a pause or stop, the player stays this long before the tiles come back.
pub const PLAYER_HOLD_MS: f64 = 1500.0;
/// Cells per page: 4 × 2.
pub const CELLS: usize = 8;
pub const COLS: usize = 4;
/// Generous: the island pages its tiles, this only stops a runaway file.
pub const MAX_TILES: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    App,
    Site,
    Folder,
    Service,
    Mail,
    Music,
    Agents,
    Reminders,
    System,
    Clipboard,
    Instagram,
    Discord,
    Creative,
}

impl Kind {
    pub const ALL: [Kind; 13] = [
        Kind::App,
        Kind::Site,
        Kind::Folder,
        Kind::Service,
        Kind::Mail,
        Kind::Music,
        Kind::Agents,
        Kind::Reminders,
        Kind::System,
        Kind::Clipboard,
        Kind::Instagram,
        Kind::Discord,
        Kind::Creative,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::App => "app",
            Kind::Site => "site",
            Kind::Folder => "folder",
            Kind::Service => "service",
            Kind::Mail => "mail",
            Kind::Music => "music",
            Kind::Agents => "agents",
            Kind::Reminders => "reminders",
            Kind::System => "system",
            Kind::Clipboard => "clipboard",
            Kind::Instagram => "instagram",
            Kind::Discord => "discord",
            Kind::Creative => "creative",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == s)
    }

    /// One of a kind: its id is its kind.
    fn single(self) -> bool {
        !matches!(self, Kind::App | Kind::Site | Kind::Folder | Kind::Service)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub id: String,
    pub kind: Kind,
    pub target: String,
    pub label: String,
    pub expanded: bool,
}

pub fn tile(kind: Kind, target: &str, label: &str, expanded: bool) -> Tile {
    let id = if kind.single() { kind.name().to_string() } else { format!("{}:{target}", kind.name()) };
    Tile { id, kind, target: target.to_string(), label: label.to_string(), expanded }
}

fn clean(v: Option<&Value>, max: usize) -> String {
    v.and_then(|v| v.as_str()).map(|s| s.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(max).collect()).unwrap_or_default()
}

/// A tile's target is only taken when it fits its kind (core/tiles.ts validTarget).
pub fn valid_target(kind: Kind, target: &str) -> bool {
    match kind {
        Kind::Site => {
            let l = target.to_ascii_lowercase();
            (l.starts_with("http://") && target.len() > 7 || l.starts_with("https://") && target.len() > 8) && !target.chars().any(char::is_whitespace)
        }
        Kind::App | Kind::Folder => !target.is_empty() && !target.contains('\0'),
        Kind::Service => !target.is_empty() && target.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
        _ => target.is_empty(),
    }
}

/// The preset lists (core/tiles.ts PRESETS).
fn preset(name: &str) -> Vec<Tile> {
    if name == "everyday" {
        vec![tile(Kind::Mail, "", "", true), tile(Kind::Music, "", "", false), tile(Kind::Reminders, "", "", false), tile(Kind::System, "", "", false)]
    } else {
        vec![tile(Kind::Agents, "", "", true), tile(Kind::Music, "", "", false), tile(Kind::System, "", "", false)]
    }
}

fn list(raw: Option<&Value>) -> Vec<Tile> {
    let mut out: Vec<Tile> = Vec::new();
    for r in raw.and_then(|v| v.as_array()).into_iter().flatten() {
        let Some(kind) = r.get("kind").and_then(|k| k.as_str()).and_then(Kind::parse) else { continue };
        let target = clean(r.get("target"), 1000);
        if !valid_target(kind, &target) {
            continue;
        }
        let one = tile(kind, &target, &clean(r.get("label"), 40), r.get("size").and_then(|s| s.as_str()) == Some("expanded"));
        if out.iter().any(|x| x.id == one.id) {
            continue;
        }
        out.push(one);
        if out.len() >= MAX_TILES {
            break;
        }
    }
    out
}

/// settings.islandTiles → the tiles on the island now; anything malformed is dropped.
pub fn tiles_of(raw: &Value) -> Vec<Tile> {
    let preset_name = match raw.get("preset").and_then(|p| p.as_str()) {
        Some(p @ ("everyday" | "custom" | "developer")) => p,
        _ => "developer",
    };
    if raw.get("tiles").is_some_and(|t| t.is_array()) {
        return list(raw.get("tiles"));
    }
    if let Some(saved) = raw.get("saved").and_then(|s| s.get(preset_name)).filter(|s| s.is_array()) {
        return list(Some(saved));
    }
    preset(preset_name)
}

// ── Up next ──────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Meeting {
    pub title: String,
    /// Unix ms.
    pub start: i64,
    pub url: Option<String>,
    pub source: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentNews {
    Approval,
    Question,
    Finished,
    Error,
}

#[derive(Clone, Debug, Default)]
pub struct UpNextInput {
    pub now: i64,
    /// The local hour and minute offset, for the greeting and the clock.
    pub hour: u32,
    /// Local time minus UTC, in ms (the clock in "Cal.com · 09:15").
    pub offset_ms: i64,
    pub meetings: Vec<Meeting>,
    /// app, title, body
    pub mail: Option<(String, String, String)>,
    /// name, news, text
    pub agent: Option<(String, AgentNews, String)>,
    /// text, due (unix ms)
    pub reminder: Option<(String, i64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpNextKind {
    Meeting,
    Mail,
    Agent,
    Reminder,
    Greeting,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UpNext {
    pub kind: UpNextKind,
    pub label: String,
    pub title: String,
    pub detail: String,
    pub url: Option<String>,
}

fn clock(ms: i64, offset_ms: i64) -> String {
    let m = (ms + offset_ms).rem_euclid(86_400_000) / 60_000;
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// The meeting coming up within the window (or started a few minutes ago).
pub fn next_meeting(meetings: &[Meeting], now: i64) -> Option<&Meeting> {
    meetings.iter().filter(|m| m.start - now <= MEETING_WINDOW_MIN * 60_000 && now - m.start <= 5 * 60_000).min_by_key(|m| m.start)
}

/// The single most important thing right now: a meeting within 30 minutes,
/// then a new mail, then an agent that finished or needs you, then a reminder
/// due, otherwise a greeting.
pub fn up_next(i: &UpNextInput) -> UpNext {
    if let Some(m) = next_meeting(&i.meetings, i.now) {
        let minutes = ((m.start - i.now) as f64 / 60_000.0).round() as i64;
        let label = if minutes > 0 { tf("UP NEXT · IN {n} MIN", &[("n", &minutes.to_string())]) } else { t("UP NEXT · NOW") };
        let title = if m.title.is_empty() { t("Meeting") } else { m.title.clone() };
        return UpNext { kind: UpNextKind::Meeting, label, title, detail: format!("{} · {}", m.source, clock(m.start, i.offset_ms)), url: m.url.clone() };
    }
    if let Some((app, title, body)) = &i.mail {
        let t1 = if title.is_empty() { app.clone() } else { title.clone() };
        let d = if body.is_empty() { app.clone() } else { body.clone() };
        return UpNext { kind: UpNextKind::Mail, label: t("NEW MAIL"), title: t1, detail: d, url: None };
    }
    if let Some((name, news, text)) = &i.agent {
        let label = match news {
            AgentNews::Approval | AgentNews::Question => t("NEEDS YOU"),
            AgentNews::Error => t("STOPPED"),
            AgentNews::Finished => t("FINISHED"),
        };
        return UpNext { kind: UpNextKind::Agent, label, title: name.clone(), detail: text.clone(), url: None };
    }
    if let Some((text, due)) = &i.reminder {
        if due - i.now <= REMINDER_WINDOW_MIN * 60_000 {
            return UpNext { kind: UpNextKind::Reminder, label: t("REMINDER"), title: text.clone(), detail: clock(*due, i.offset_ms), url: None };
        }
    }
    let hello = match i.hour {
        0..=4 => t("Up late?"),
        5..=11 => t("Good morning"),
        12..=17 => t("Good afternoon"),
        _ => t("Good evening"),
    };
    UpNext { kind: UpNextKind::Greeting, label: t("UP NEXT"), title: hello, detail: t("Nothing urgent. Ask me anything."), url: None }
}

// ── Pages ────────────────────────────────────────────────────────────────────

/// The cells on each page, the "+ Add tile" cell last.
pub fn pages_of<T: Clone>(cells: &[T], per_page: usize, add: T) -> Vec<Vec<T>> {
    let mut all = cells.to_vec();
    all.push(add);
    all.chunks(per_page.max(1)).map(|c| c.to_vec()).collect()
}

/// A page change asked for by a dot, the wheel, a swipe or a key. Pages wrap
/// round; a grown tile never traps the pages: it folds (`.1`), then the page turns.
pub fn turn_page(page: usize, count: usize, to: i64, grown: bool) -> (usize, bool) {
    if count < 1 {
        return (0, false);
    }
    let next = to.rem_euclid(count as i64) as usize;
    let current = page.min(count - 1);
    if next == current && !grown {
        return (current, false);
    }
    (next, grown)
}

/// Which way a key turns the pages: -1, +1, or 0 (Windows virtual-key codes:
/// Right / Page Down, Left / Page Up). In Arabic (RTL) the arrows swap.
pub fn page_key(vk: u32, rtl: bool) -> i64 {
    let arrow = |d: i64| if rtl { -d } else { d };
    match vk {
        0x27 => arrow(1),
        0x22 => 1,
        0x25 => arrow(-1),
        0x21 => -1,
        _ => 0,
    }
}

// ── Tiles that grow ──────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grown {
    Music,
    Mail,
    System,
    Reminders,
    Clipboard,
    Discord,
    Creative,
}

/// A grid spot, 0-based: column, row, columns spanned, rows spanned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub col: usize,
    pub row: usize,
    pub cols: usize,
    pub rows: usize,
}

const fn spot(col: usize, row: usize, cols: usize, rows: usize) -> Spot {
    Spot { col, row, cols, rows }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GrownLayout<T> {
    pub panel: Spot,
    /// The music strip in the fourth column, while something plays.
    pub strip: Option<Spot>,
    pub cells: Vec<(T, Spot)>,
}

/// Where everything goes while `kind` is grown: Spotify takes 2 × 2 and four
/// tiles stay to its right; the others take three columns and leave the fourth
/// to the music strip (while music plays) or to two tiles. Mail can take all 8.
pub fn grown_layout<T: Clone>(kind: Grown, others: &[T], playing: bool, full: bool) -> GrownLayout<T> {
    if kind == Grown::Music {
        let spots = [spot(2, 0, 1, 1), spot(3, 0, 1, 1), spot(2, 1, 1, 1), spot(3, 1, 1, 1)];
        return GrownLayout { panel: spot(0, 0, 2, 2), strip: None, cells: others.iter().take(4).cloned().zip(spots).collect() };
    }
    if kind == Grown::Mail && full {
        return GrownLayout { panel: spot(0, 0, 4, 2), strip: None, cells: vec![] };
    }
    let panel = spot(0, 0, 3, 2);
    if playing {
        return GrownLayout { panel, strip: Some(spot(3, 0, 1, 2)), cells: vec![] };
    }
    GrownLayout { panel, strip: None, cells: others.iter().take(2).cloned().zip([spot(3, 0, 1, 1), spot(3, 1, 1, 1)]).collect() }
}

/// The kind of card a tile grows into, if it does.
pub fn grows_to(kind: Kind) -> Option<Grown> {
    Some(match kind {
        Kind::Music => Grown::Music,
        Kind::Mail => Grown::Mail,
        Kind::System => Grown::System,
        Kind::Reminders => Grown::Reminders,
        Kind::Clipboard => Grown::Clipboard,
        Kind::Discord => Grown::Discord,
        Kind::Creative => Grown::Creative,
        _ => return None,
    })
}

/// Whether the big player shows: at once when music plays, and still for
/// PLAYER_HOLD_MS after it stops, so a quick pause or skip doesn't flicker.
#[derive(Default, Debug)]
pub struct PlayerHold {
    shown: bool,
    stopped_at: Option<f64>,
}

impl PlayerHold {
    pub fn update(&mut self, playing: bool, now: f64) -> bool {
        if playing {
            self.shown = true;
            self.stopped_at = None;
        } else if self.shown {
            let at = *self.stopped_at.get_or_insert(now);
            if now - at >= PLAYER_HOLD_MS {
                self.shown = false;
                self.stopped_at = None;
            }
        }
        self.shown
    }

    /// Milliseconds until the player should be looked at again, or None.
    pub fn wait(&self, now: f64) -> Option<f64> {
        self.stopped_at.map(|at| (PLAYER_HOLD_MS - (now - at)).max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // 2026-10-16 09:00 UTC; the clock is shown in UTC here (offset 0).
    const NOW: i64 = 1_791_018_000_000;

    fn base() -> UpNextInput {
        UpNextInput { now: NOW, hour: 9, ..Default::default() }
    }

    fn meeting(in_min: i64, title: &str, url: Option<&str>) -> Meeting {
        Meeting { title: title.into(), start: NOW + in_min * 60_000, url: url.map(Into::into), source: "Cal.com".into() }
    }

    #[test]
    fn a_meeting_within_30_minutes_comes_before_everything_else() {
        let next = up_next(&UpNextInput {
            meetings: vec![meeting(15, "Design review", Some("https://meet.example/x"))],
            mail: Some(("Outlook".into(), "Ana".into(), "Hi".into())),
            agent: Some(("Claude Code".into(), AgentNews::Approval, "Bash".into())),
            reminder: Some(("Water".into(), NOW)),
            ..base()
        });
        assert_eq!(next.kind, UpNextKind::Meeting);
        assert_eq!(next.label, "UP NEXT · IN 15 MIN");
        assert_eq!(next.title, "Design review");
        assert_eq!(next.url.as_deref(), Some("https://meet.example/x"));
        assert_eq!(next.detail, "Cal.com · 09:15");
    }

    #[test]
    fn a_meeting_further_away_or_long_started_does_not_count() {
        assert!(next_meeting(&[meeting(MEETING_WINDOW_MIN + 1, "Standup", None)], NOW).is_none());
        assert!(next_meeting(&[meeting(-6, "Standup", None)], NOW).is_none());
        assert_eq!(next_meeting(&[meeting(-2, "Standup", None)], NOW).unwrap().title, "Standup");
        assert_eq!(up_next(&UpNextInput { meetings: vec![meeting(0, "Standup", None)], ..base() }).label, "UP NEXT · NOW");
        assert_eq!(next_meeting(&[meeting(20, "B", None), meeting(5, "A", None)], NOW).unwrap().title, "A");
    }

    #[test]
    fn then_new_mail_then_an_agent_then_a_reminder_due_then_a_greeting() {
        let mail = Some(("Outlook".to_string(), "Ana".to_string(), "Lunch?".to_string()));
        let agent = Some(("Claude Code".to_string(), AgentNews::Finished, "Tests passed".to_string()));
        let reminder = Some(("Water the plants".to_string(), NOW + 10 * 60_000));
        assert_eq!(up_next(&UpNextInput { mail, agent: agent.clone(), reminder: reminder.clone(), ..base() }).kind, UpNextKind::Mail);
        assert_eq!(up_next(&UpNextInput { agent: agent.clone(), reminder: reminder.clone(), ..base() }).title, "Claude Code");
        assert_eq!(up_next(&UpNextInput { agent: Some(("Claude Code".into(), AgentNews::Approval, "x".into())), ..base() }).label, "NEEDS YOU");
        assert_eq!(up_next(&UpNextInput { reminder: reminder.clone(), ..base() }).kind, UpNextKind::Reminder);
        assert_eq!(up_next(&UpNextInput { reminder: Some(("Water".into(), NOW + 3_600_000)), ..base() }).kind, UpNextKind::Greeting, "an hour away is not up next");
        assert_eq!(up_next(&UpNextInput { hour: 20, ..base() }).title, "Good evening");
        assert_eq!(up_next(&UpNextInput { hour: 9, ..base() }).title, "Good morning");
        assert_eq!(up_next(&UpNextInput { hour: 3, ..base() }).title, "Up late?");
    }

    #[test]
    fn eight_cells_a_page_the_add_tile_last() {
        let cells: Vec<String> = (0..7).map(|i| format!("integration_{i}")).collect();
        let f = pages_of(&cells, CELLS, "+".to_string());
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].last().unwrap(), "+");
        let mut more = cells.clone();
        more.push("mail".into());
        assert_eq!(pages_of(&more, CELLS, "+".to_string()).iter().map(Vec::len).collect::<Vec<_>>(), vec![8, 1]);
    }

    #[test]
    fn pages_wrap_round_and_a_grown_tile_folds_before_the_page_turns() {
        assert_eq!(turn_page(0, 3, 1, false), (1, false));
        assert_eq!(turn_page(2, 3, 3, false), (0, false), "wraps forward");
        assert_eq!(turn_page(0, 3, -1, false), (2, false), "wraps back");
        assert_eq!(turn_page(1, 3, 1, true), (1, true), "the same page with a grown tile: it folds");
        assert_eq!(turn_page(0, 0, 5, false), (0, false));
        assert_eq!(page_key(0x27, false), 1);
        assert_eq!(page_key(0x25, false), -1);
        assert_eq!(page_key(0x27, true), -1, "Arabic: right goes back");
        assert_eq!(page_key(0x22, true), 1, "Page Down always goes on");
        assert_eq!(page_key(0x41, false), 0);
    }

    #[test]
    fn the_player_shows_at_once_and_folds_1_5_s_after_the_music_stops() {
        let mut hold = PlayerHold::default();
        assert!(!hold.update(false, 0.0));
        assert!(hold.update(true, 1000.0));
        assert!(hold.update(false, 2000.0), "a pause doesn't fold it at once");
        assert_eq!(hold.wait(3000.0), Some(PLAYER_HOLD_MS - 1000.0));
        assert!(hold.update(true, 4000.0), "a quick skip keeps it");
        assert!(hold.update(false, 5000.0));
        assert!(hold.update(false, 5000.0 + PLAYER_HOLD_MS - 1.0));
        assert!(!hold.update(false, 5000.0 + PLAYER_HOLD_MS));
        assert_eq!(hold.wait(20_000.0), None);
    }

    #[test]
    fn a_tile_grows_out_of_its_spot_spotify_to_4_mail_and_this_pc_to_6_mail_to_all_8() {
        let others = ["a", "b", "c", "d", "e", "f", "g"];
        let music = grown_layout(Grown::Music, &others, true, false);
        assert_eq!(music.panel, spot(0, 0, 2, 2));
        assert_eq!(music.strip, None);
        assert_eq!(music.cells.iter().map(|(t, s)| (*t, s.col, s.row)).collect::<Vec<_>>(), vec![("a", 2, 0), ("b", 3, 0), ("c", 2, 1), ("d", 3, 1)]);
        let mail = grown_layout(Grown::Mail, &others, true, false);
        assert_eq!(mail.panel.cols, 3);
        assert_eq!(mail.strip, Some(spot(3, 0, 1, 2)), "the music strip while music plays");
        assert!(mail.cells.is_empty());
        let quiet = grown_layout(Grown::System, &others, false, false);
        assert_eq!(quiet.cells.iter().map(|(t, s)| (*t, s.col, s.row)).collect::<Vec<_>>(), vec![("a", 3, 0), ("b", 3, 1)]);
        let full = grown_layout(Grown::Mail, &others, true, true);
        assert_eq!((full.panel.cols, full.strip, full.cells.len()), (4, None, 0), "All 8");
        assert_eq!(grown_layout(Grown::System, &others, true, true).panel.cols, 3, "only Mail takes all 8");
        assert_eq!(
            [Kind::Music, Kind::Mail, Kind::System, Kind::Reminders, Kind::Service].map(grows_to),
            [Some(Grown::Music), Some(Grown::Mail), Some(Grown::System), Some(Grown::Reminders), None]
        );
    }

    #[test]
    fn the_tiles_are_read_like_the_web_islands_and_anything_malformed_is_dropped() {
        assert_eq!(tiles_of(&json!({})).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["agents", "music", "system"], "Developer by default");
        assert_eq!(tiles_of(&json!({ "preset": "everyday" }))[0].kind, Kind::Mail);
        let raw = json!({ "preset": "custom", "tiles": [
            { "kind": "site", "target": "https://github.com/x", "label": "GitHub" },
            { "kind": "site", "target": "javascript:alert(1)" },
            { "kind": "app", "target": "" },
            { "kind": "mail", "target": "", "size": "expanded" },
            { "kind": "mail", "target": "" },
            { "kind": "service", "target": "integration_discord!" },
            { "kind": "nope" },
            { "kind": "folder", "target": "C:\\Users\\me\\Work", "label": "  Work\u{7}  " },
        ]});
        let tiles = tiles_of(&raw);
        assert_eq!(tiles.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["site:https://github.com/x", "mail", "folder:C:\\Users\\me\\Work"]);
        assert!(tiles[1].expanded);
        assert_eq!(tiles[2].label, "Work");
        let saved = json!({ "preset": "everyday", "saved": { "everyday": [{ "kind": "discord" }] } });
        assert_eq!(tiles_of(&saved)[0].kind, Kind::Discord, "a layout's saved list when `tiles` is missing");
        let many: Vec<Value> = (0..80).map(|i| json!({ "kind": "site", "target": format!("https://x{i}.example") })).collect();
        assert_eq!(tiles_of(&json!({ "tiles": many })).len(), MAX_TILES);
    }
}
