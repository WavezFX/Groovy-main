// What each tile shows on the native home (views/tiles.ts `face`): its mark
// (an icon on a colour), a title and a line under it, read from a snapshot of
// the Rust side's own state (`Facts`, gathered in facts.rs), so the native and
// the web island say the same things.

use super::model::{Kind, Tile};
use crate::i18n::{t, tf};

/// An icon of the mark, drawn from Segoe MDL2 Assets (in every Windows 10 and 11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// The first letter of the name.
    Letter(char),
    Globe,
    Folder,
    Mail,
    Music,
    Agents,
    Clock,
    Clipboard,
    Instagram,
    Headset,
    Video,
    Pc,
    Add,
}

impl Icon {
    /// Its glyph in Segoe MDL2 Assets (a letter in the text font).
    pub fn glyph(self) -> char {
        match self {
            Icon::Letter(c) => c,
            Icon::Globe => '\u{E774}',
            Icon::Folder => '\u{E8B7}',
            Icon::Mail => '\u{E715}',
            Icon::Music => '\u{E8D6}',
            Icon::Agents => '\u{E756}',
            Icon::Clock => '\u{E823}',
            Icon::Clipboard => '\u{E77F}',
            Icon::Instagram => '\u{E722}',
            Icon::Headset => '\u{E95B}',
            Icon::Video => '\u{E714}',
            Icon::Pc => '\u{E7F8}',
            Icon::Add => '\u{E710}',
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub icon: Icon,
    /// The mark's colour, 0xRRGGBB.
    pub color: u32,
    pub title: String,
    pub sub: String,
    /// The music tile while something plays: tinted, with a play / pause button.
    pub playing: Option<bool>,
}

/// The state the tiles show, as the Rust side knows it now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// title, artist, playing
    pub track: Option<(String, String, bool)>,
    pub spotify_installed: bool,
    /// Connected accounts: unread, and the newest unread's (from, subject).
    pub inboxes: Option<(u32, Option<(String, String)>)>,
    /// The newest mail from Windows' notifications: (app, title, body).
    pub mail_note: Option<(String, String, String)>,
    pub agents_busy: usize,
    pub reminder: Option<String>,
    /// cpu %, memory %
    pub system: Option<(u32, u32)>,
    pub clip: Option<String>,
    /// The face its own module made (title, sub): Discord, Instagram, creative apps.
    pub discord: Option<(String, String)>,
    pub instagram: Option<(String, String)>,
    pub creative: Option<(String, String)>,
    /// A service's name and colour, by its id.
    pub services: Vec<(String, String, u32)>,
    /// The grown cards' lists: unread mail (from, subject), reminders (text, due ms), clipboard items.
    pub mail_list: Vec<(String, String)>,
    pub reminders: Vec<(String, i64)>,
    pub clips: Vec<String>,
    /// Groovy's own memory, all its processes (This PC's card).
    pub groovy_mb: Option<f64>,
}

fn initial(name: &str) -> Icon {
    Icon::Letter(name.chars().find(|c| c.is_alphanumeric()).map_or('?', |c| c.to_uppercase().next().unwrap_or(c)))
}

/// "C:\\…\\Visual Studio Code.lnk" → "Visual Studio Code".
fn base_name(target: &str) -> String {
    let last = target.rsplit(['\\', '/']).next().unwrap_or(target);
    for ext in [".lnk", ".exe", ".url", ".LNK", ".EXE", ".URL"] {
        if let Some(s) = last.strip_suffix(ext) {
            return s.to_string();
        }
    }
    last.to_string()
}

/// core/tiles.ts shortAppName: what people call an app, without "Launcher",
/// "- Shortcut", "(x64)" or a version.
pub fn short_app_name(name: &str) -> String {
    const KNOWN: [(&str, &str); 12] = [
        ("visual studio code", "VS Code"),
        ("microsoft visual studio code", "VS Code"),
        ("google chrome", "Chrome"),
        ("microsoft edge", "Edge"),
        ("microsoft teams", "Teams"),
        ("microsoft word", "Word"),
        ("microsoft excel", "Excel"),
        ("microsoft powerpoint", "PowerPoint"),
        ("microsoft outlook", "Outlook"),
        ("mozilla firefox", "Firefox"),
        ("windows terminal", "Terminal"),
        ("file explorer", "Explorer"),
    ];
    let trimmed = name.trim();
    let lower = trimmed.to_lowercase();
    if let Some((_, k)) = KNOWN.iter().find(|(n, _)| *n == lower) {
        return k.to_string();
    }
    let mut s = trimmed.to_string();
    let strip_ci = |s: &str, suffix: &str| -> Option<String> {
        let l = s.to_lowercase();
        l.ends_with(suffix).then(|| s[..s.len() - suffix.len()].trim_end().to_string())
    };
    // " - Shortcut"
    if let Some(r) = strip_ci(&s, "shortcut") {
        if let Some(r2) = r.strip_suffix('-') {
            s = r2.trim_end().to_string();
        }
    }
    for tag in ["(x64)", "(x86)", "(64-bit)", "(32-bit)"] {
        if let Some(r) = strip_ci(&s, tag) {
            s = r;
            break;
        }
    }
    // A version: " 1.2", " v10.0.1".
    if let Some((head, last)) = s.rsplit_once(char::is_whitespace) {
        let v = last.strip_prefix(['v', 'V']).unwrap_or(last);
        if v.contains('.') && v.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
            s = head.trim_end().to_string();
        }
    }
    for word in ["launcher", "desktop", "app"] {
        if let Some((head, last)) = s.rsplit_once(char::is_whitespace) {
            if last.eq_ignore_ascii_case(word) {
                s = head.trim_end().to_string();
                break;
            }
        }
    }
    let s = s.trim().to_string();
    if s.is_empty() { trimmed.to_string() } else { s }
}

pub fn face(tile: &Tile, f: &Facts) -> Face {
    let plain = |icon, color, title: String, sub: String| Face { icon, color, title, sub, playing: None };
    let label = if tile.label.is_empty() { base_name(&tile.target) } else { tile.label.clone() };
    match tile.kind {
        Kind::App => plain(initial(&label), 0xA78BFA, if tile.label.is_empty() { short_app_name(&label) } else { tile.label.clone() }, t("App")),
        Kind::Site => {
            let host = tile.target.split("://").nth(1).unwrap_or(&tile.target).split('/').next().unwrap_or_default().to_string();
            plain(Icon::Globe, 0x3B9EFF, if tile.label.is_empty() { host } else { tile.label.clone() }, t("Website"))
        }
        Kind::Folder => plain(Icon::Folder, 0xF7B32B, label, t("Folder")),
        Kind::Service => {
            let def = f.services.iter().find(|s| s.0 == tile.target);
            let name = def.map_or(tile.target.clone(), |d| d.1.clone());
            let title = if tile.label.is_empty() { name.clone() } else { tile.label.clone() };
            plain(initial(&name), def.map_or(0x8E939C, |d| d.2), title, t("Service"))
        }
        Kind::Mail => match (&f.inboxes, &f.mail_note) {
            (Some((unread, top)), _) => plain(
                Icon::Mail,
                0x3B9EFF,
                if *unread > 0 { tf("Mail · {n} unread", &[("n", &unread.to_string())]) } else { t("Mail") },
                top.as_ref().map_or_else(|| t("No new emails"), |(from, subject)| format!("{from}: {subject}")),
            ),
            (None, Some((app, title, body))) => plain(
                Icon::Mail,
                0x3B9EFF,
                if title.is_empty() { app.clone() } else { title.clone() },
                if body.is_empty() { app.clone() } else { body.clone() },
            ),
            (None, None) => plain(Icon::Mail, 0x3B9EFF, t("Mail"), t("New mail pops up here")),
        },
        Kind::Music => match &f.track {
            Some((title, artist, playing)) => Face { icon: Icon::Music, color: 0x1DB954, title: title.clone(), sub: artist.clone(), playing: Some(*playing) },
            None => plain(
                Icon::Music,
                0x1DB954,
                t("Spotify"),
                if f.spotify_installed { t("Play something in the Spotify app and it appears here") } else { t("Get Spotify") },
            ),
        },
        Kind::Agents => plain(
            Icon::Agents,
            0xE07950,
            t("Agents"),
            if f.agents_busy > 0 { tf("{n} at work", &[("n", &f.agents_busy.to_string())]) } else { t("Claude Code, Codex…") },
        ),
        Kind::Reminders => plain(Icon::Clock, 0xF7B32B, t("Reminders"), f.reminder.clone().unwrap_or_else(|| t("Nothing due"))),
        Kind::Clipboard => plain(Icon::Clipboard, 0x60A5FA, t("Clipboard"), f.clip.clone().unwrap_or_else(|| t("Nothing copied yet."))),
        Kind::Instagram => {
            let (title, sub) = f.instagram.clone().unwrap_or_else(|| ("Instagram".into(), t("Turn on Instagram in Settings")));
            plain(Icon::Instagram, 0xE1306C, title, sub)
        }
        Kind::Discord => {
            let (title, sub) = f.discord.clone().unwrap_or_else(|| ("Discord".into(), t("Set up in Settings → Discord")));
            plain(Icon::Headset, 0x5865F2, title, sub)
        }
        Kind::Creative => {
            let (title, sub) = f.creative.clone().unwrap_or_else(|| (t("Creative apps"), t("No creative apps found")));
            plain(Icon::Video, 0xF97316, title, sub)
        }
        Kind::System => plain(
            Icon::Pc,
            0x34D399,
            t("This PC"),
            f.system.map_or("…".into(), |(cpu, mem)| tf("CPU {cpu} % · memory {mem} %", &[("cpu", &cpu.to_string()), ("mem", &mem.to_string())])),
        ),
    }
}

/// The "+ Add tile" cell at the end of the last page.
pub fn add_face() -> Face {
    Face { icon: Icon::Add, color: 0, title: t("Add a tile"), sub: String::new(), playing: None }
}

/// What a screen reader says for a tile (AccessKit's name): its title and line.
pub fn spoken(face: &Face) -> String {
    if face.sub.is_empty() { face.title.clone() } else { format!("{}, {}", face.title, face.sub) }
}

#[cfg_attr(not(windows), allow(dead_code))]
/// The Discord tile's face (core/discord.ts discordFace), from discord.rs's state.
pub fn discord_face(s: &crate::discord::State) -> (String, String) {
    let title = "Discord".to_string();
    let note = s.notes.first().map(|n| format!("{}: {}", n.title, n.body));
    let (title, sub) = if !s.set_up {
        (title, t("Set up in Settings → Discord"))
    } else if !s.authorised || s.status == "needs-auth" {
        (title, t("Connect in Settings → Discord"))
    } else if s.status == "not-running" {
        (title, note.unwrap_or_else(|| t("Discord isn't open.")))
    } else if s.status == "bad-client-id" {
        (title, if s.message.is_empty() { t("Set up in Settings → Discord") } else { s.message.clone() })
    } else if s.status == "refused" {
        (title, if s.message.is_empty() { t("Discord refused voice control.") } else { s.message.clone() })
    } else if let Some(ch) = &s.channel {
        let who: Vec<&str> = s.members.iter().filter(|m| m.speaking && !m.me).map(|m| m.name.as_str()).collect();
        let sub = if s.deaf {
            t("Deafened")
        } else if s.mute {
            t("Muted")
        } else if !who.is_empty() {
            tf("Speaking: {names}.", &[("names", &who.join(", "))])
        } else {
            tf("{n} in the call", &[("n", &s.members.len().to_string())])
        };
        (if ch.name.is_empty() { title } else { format!("\u{1F50A} {}", ch.name) }, sub)
    } else {
        (title, note.unwrap_or_else(|| t("Not in a call")))
    };
    if s.unread > 0 && s.set_up {
        let n = tf("{n} new", &[("n", &s.unread.to_string())]);
        return (title, format!("{n} \u{b7} {sub}"));
    }
    (title, sub)
}

#[cfg_attr(not(windows), allow(dead_code))]
/// The Instagram tile's face (instagram/store.ts instagramFace): the newest DM.
pub fn instagram_face(on: bool, newest: Option<(String, String)>) -> (String, String) {
    match (on, newest) {
        (false, _) => ("Instagram".into(), t("Turn on Instagram in Settings")),
        (true, None) => ("Instagram".into(), t("New messages pop up here")),
        (true, Some((who, preview))) => (who, if preview.is_empty() { t("Sent you a message") } else { preview }),
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
/// The creative tile's face (core/creative.ts creativeFace).
pub fn creative_face(s: &crate::creative::Snapshot, ago: impl Fn(i64) -> String) -> (String, String) {
    let title = t("Creative apps");
    let installed: Vec<&str> = s.apps.iter().filter(|a| a.installed).map(|a| a.name.as_str()).collect();
    if installed.is_empty() {
        return (title, t("No creative apps found"));
    }
    if let Some(w) = s.exports.iter().find(|e| e.writing) {
        return (title, tf("Rendering {name}…", &[("name", &w.name)]));
    }
    if let Some(last) = s.exports.first() {
        return (title, format!("{} \u{b7} {}", last.name, ago(last.at)));
    }
    (title, installed.into_iter().take(3).collect::<Vec<_>>().join(", "))
}

#[cfg(test)]
mod tests {
    use super::super::model::tile;
    use super::*;

    #[test]
    fn each_kind_says_what_the_web_tile_says() {
        let f = Facts::default();
        let app = face(&tile(Kind::App, "C:\\Start Menu\\Microsoft Word.lnk", "", false), &f);
        assert_eq!((app.icon, app.title.as_str(), app.sub.as_str()), (Icon::Letter('M'), "Word", "App"));
        for (raw, short) in [("Discord - Shortcut", "Discord"), ("Blender 4.2", "Blender"), ("Steam (x64)", "Steam"), ("Epic Games Launcher", "Epic Games"), ("Notion", "Notion"), ("App", "App")] {
            assert_eq!(short_app_name(raw), short, "{raw}");
        }
        let site = face(&tile(Kind::Site, "https://github.com/WavezFX", "", false), &f);
        assert_eq!((site.icon, site.title.as_str()), (Icon::Globe, "github.com"));
        assert_eq!(face(&tile(Kind::Folder, "C:\\Work", "", false), &f).title, "Work");
        assert_eq!(face(&tile(Kind::Mail, "", "", false), &f).sub, "New mail pops up here");
        assert_eq!(face(&tile(Kind::Music, "", "", false), &f).sub, "Get Spotify");
        assert_eq!(face(&tile(Kind::System, "", "", false), &f).sub, "…");
        assert_eq!(face(&tile(Kind::Agents, "", "", false), &f).sub, "Claude Code, Codex…");
        assert_eq!(face(&tile(Kind::Discord, "", "", false), &f).title, "Discord");
    }

    #[test]
    fn the_facts_fill_the_tiles() {
        let f = Facts {
            track: Some(("Midnight City".into(), "M83".into(), true)),
            inboxes: Some((3, Some(("Sam Carter".into(), "Slides".into())))),
            agents_busy: 2,
            system: Some((23, 41)),
            reminder: Some("Send the slides".into()),
            services: vec![("integration_linear".into(), "Linear".into(), 0x5E6AD2)],
            ..Default::default()
        };
        let music = face(&tile(Kind::Music, "", "", false), &f);
        assert_eq!((music.title.as_str(), music.sub.as_str(), music.playing), ("Midnight City", "M83", Some(true)));
        let mail = face(&tile(Kind::Mail, "", "", false), &f);
        assert_eq!((mail.title.as_str(), mail.sub.as_str()), ("Mail · 3 unread", "Sam Carter: Slides"));
        assert_eq!(face(&tile(Kind::Agents, "", "", false), &f).sub, "2 at work");
        assert_eq!(face(&tile(Kind::System, "", "", false), &f).sub, "CPU 23 % · memory 41 %");
        assert_eq!(face(&tile(Kind::Reminders, "", "", false), &f).sub, "Send the slides");
        let linear = face(&tile(Kind::Service, "integration_linear", "", false), &f);
        assert_eq!((linear.icon, linear.color, linear.title.as_str()), (Icon::Letter('L'), 0x5E6AD2, "Linear"));
        assert_eq!(spoken(&mail), "Mail · 3 unread, Sam Carter: Slides");
    }

    #[test]
    fn discord_instagram_and_creative_tiles_say_what_their_web_tiles_say() {
        let mut s = crate::discord::State::default();
        assert_eq!(discord_face(&s).1, t("Set up in Settings → Discord"));
        s.set_up = true;
        assert_eq!(discord_face(&s).1, t("Connect in Settings → Discord"));
        s.authorised = true;
        s.status = "ready".into();
        assert_eq!(discord_face(&s), ("Discord".to_string(), t("Not in a call")));
        s.channel = Some(crate::discord::Channel { id: "1".into(), name: "Lounge".into(), guild_id: None });
        s.members = vec![
            crate::discord::Member { name: "Sam".into(), speaking: true, ..Default::default() },
            crate::discord::Member { name: "Me".into(), speaking: true, me: true, ..Default::default() },
        ];
        assert_eq!(discord_face(&s), ("\u{1F50A} Lounge".to_string(), "Speaking: Sam.".to_string()));
        s.unread = 2;
        assert_eq!(discord_face(&s).1, "2 new \u{b7} Speaking: Sam.");

        assert_eq!(instagram_face(false, Some(("a".into(), "b".into()))).1, t("Turn on Instagram in Settings"));
        assert_eq!(instagram_face(true, None), ("Instagram".to_string(), t("New messages pop up here")));
        assert_eq!(instagram_face(true, Some(("Sam".into(), String::new()))), ("Sam".to_string(), t("Sent you a message")));

        let mut c = crate::creative::Snapshot::default();
        assert_eq!(creative_face(&c, |_| String::new()).1, t("No creative apps found"));
        for n in ["Blender", "Resolve", "OBS", "Krita"] {
            c.apps.push(crate::creative::App { name: n.into(), installed: true, ..Default::default() });
        }
        assert_eq!(creative_face(&c, |_| String::new()).1, "Blender, Resolve, OBS");
        c.exports.push(crate::creative::Item { name: "clip.mp4".into(), at: 5, ..Default::default() });
        assert_eq!(creative_face(&c, |_| "2 min ago".into()).1, "clip.mp4 \u{b7} 2 min ago");
        c.exports[0].writing = true;
        assert_eq!(creative_face(&c, |_| String::new()).1, "Rendering clip.mp4…");
    }
}
