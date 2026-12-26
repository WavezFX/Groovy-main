// Rust UI stage 6, item 1: the home's full cards, drawn as pages of the native Settings window
// (the Clipboard card's way): Spotify (views/expand.ts's musicGrown), the hub's Music page
// (settings/music.ts), Mail (mailGrown: inbox → message → reply), Discord (discordGrown),
// Creative apps (creativeGrown), the overview of agents and services (views.ts's buildOverview
// and views/integrations.ts's cards) and the weekly recap (views/recap.ts, recap/summary.ts).
// Pure: each page from its JSON (Facts.extra, read by the glue from the same Rust state the web
// cards read); every button is an `Act::Press("card:…")` the glue runs through the same commands.

use serde_json::Value;

use super::model::{Card, Ctl, Row};
use crate::i18n::{n_, t, tf};

fn info(name: impl Into<String>, detail: Option<String>) -> Row {
    Row { name: name.into(), detail: detail.filter(|d| !d.is_empty()), ctl: Ctl::None }
}

fn press(name: impl Into<String>, detail: Option<String>, id: impl Into<String>, label: String, primary: bool) -> Row {
    Row { name: name.into(), detail: detail.filter(|d| !d.is_empty()), ctl: Ctl::Button { id: id.into(), label, primary } }
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// m:ss, as the players show a position.
pub fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn said(x: &Value, rows: &mut Vec<Row>) {
    if let Some(n) = x["note"].as_str().filter(|n| !n.is_empty()) {
        rows.push(info(n, None));
    }
}

// ── Spotify (musicGrown) ─────────────────────────────────────────────────────

/// `x`: {"player": spotify's PlayerState | null, "now": Unix ms}.
pub fn spotify(x: &Value) -> Vec<Card> {
    let p = &x["player"];
    let running = p["running"] == true;
    let tr = &p["track"];
    let playing = p["playing"] == true;
    let mut rows = vec![];
    let (title, sub) = if tr.is_object() {
        (s(&tr["title"]).to_string(), s(&tr["artist"]).to_string())
    } else if running {
        (t("Nothing playing"), String::new())
    } else {
        ("Spotify".to_string(), t("Open Spotify"))
    };
    rows.push(info(title, Some(sub)));
    let d = tr["duration"].as_f64().unwrap_or(0.0);
    if d > 0.0 {
        let mut at = p["position"].as_f64().unwrap_or(0.0);
        if playing {
            at += ((x["now"].as_f64().unwrap_or(0.0) - p["positionAt"].as_f64().unwrap_or(0.0)) / 1000.0).max(0.0);
        }
        let at = at.min(d);
        rows.push(Row { name: t("Position"), detail: None, ctl: Ctl::Meter { value: (at / d) as f32, label: format!("{} / {}", clock(at), clock(d)) } });
    }
    if running || tr.is_object() {
        rows.push(press("", None, "card:sp:previous", t("Previous"), false));
        rows.push(press("", None, "card:sp:playPause", if playing { t("Pause") } else { t("Play") }, true));
        rows.push(press("", None, "card:sp:next", t("Next"), false));
        rows.push(press("", None, "card:sp:shuffle", t("Shuffle"), p["shuffle"] == true));
        rows.push(press("", None, "card:sp:repeat", t("Repeat"), p["repeat"] == true));
    } else {
        rows.push(press("", None, "card:sp:open", t("Open Spotify"), true));
    }
    vec![Card { title: None, rows }]
}

// ── The hub's Music page (settings/music.ts) ─────────────────────────────────

/// music.ts's NEXT_REPEAT: off → all → one → off.
pub fn next_repeat(r: &str) -> &'static str {
    match r {
        "off" => "all",
        "all" => "one",
        _ => "off",
    }
}

/// Shown at most (music.ts's MAX_ROWS is the web list's; this one is a page of rows).
pub const MUSIC_ROWS: usize = 30;

/// `x`: {"state": music's PlayerState, "tracks": [Track], "query", "favourites": bool,
/// "folders": [Folder], "playlists": [Playlist], "armed": "folder:<id>" | "list:<id>", "note"}.
pub fn music(x: &Value) -> Vec<Card> {
    let st = &x["state"];
    let tr = &st["track"];
    let mut player = vec![];
    if tr.is_object() {
        let more = [s(&tr["artist"]), s(&tr["album"])].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" · ");
        player.push(info(s(&tr["title"]), Some(more)));
        let d = st["duration"].as_f64().unwrap_or(0.0);
        if d > 0.0 {
            let at = st["position"].as_f64().unwrap_or(0.0).min(d);
            player.push(Row { name: t("Position"), detail: None, ctl: Ctl::Meter { value: (at / d) as f32, label: format!("{} / {}", clock(at), clock(d)) } });
        }
        let fav = tr["favourite"] == true;
        player.push(press("", None, format!("card:mu:fav:{}", tr["id"].as_i64().unwrap_or(0)), if fav { t("Remove from favourites") } else { t("Add to favourites") }, fav));
    } else {
        player.push(info(t("Nothing playing"), Some(t("Pick a track below, or ask Groovy to play something."))));
    }
    if let Some(e) = st["error"].as_str().filter(|e| !e.is_empty()) {
        player.push(info(e, None));
    }
    let playing = st["playing"] == true;
    player.push(press("", None, "card:mu:previous", t("Previous"), false));
    player.push(press("", None, "card:mu:toggle", if playing { t("Pause") } else { t("Play") }, true));
    player.push(press("", None, "card:mu:next", t("Next"), false));
    player.push(press("", None, "card:mu:shuffle", t("Shuffle"), st["shuffle"] == true));
    let rep = s(&st["repeat"]);
    player.push(press("", None, "card:mu:repeat", t("Repeat"), rep == "all" || rep == "one"));
    let vol = st["volume"].as_f64().unwrap_or(0.7);
    let levels = [0.25, 0.5, 0.7, 1.0];
    let at = levels.iter().enumerate().min_by(|a, b| (a.1 - vol).abs().total_cmp(&(b.1 - vol).abs())).map(|(i, _)| i).unwrap_or(2);
    player.push(Row { name: t("Volume"), detail: None, ctl: Ctl::Choice { key: "card:mu:volume".into(), options: levels.iter().map(|l| (serde_json::json!(l), format!("{} %", (l * 100.0).round()))).collect(), at } });
    said(x, &mut player);
    player.push(info(t("Plays files on this computer, with no internet. Ask Groovy: “play my favourite songs”, “next song”, “lower the volume”, “play the playlist I made yesterday”."), None));

    let armed = s(&x["armed"]);
    let mut folders = vec![];
    let fl = x["folders"].as_array().cloned().unwrap_or_default();
    if fl.is_empty() {
        folders.push(info(t("Add the folders where your music is. MP3, FLAC, Ogg, WAV and M4A files are played."), None));
    }
    for f in &fl {
        let id = f["id"].as_i64().unwrap_or(0);
        let detail = if f["exists"] == true { tf("{count} tracks", &[("count", &f["tracks"].as_i64().unwrap_or(0).to_string())]) } else { t("Folder not found") };
        let key = format!("folder:{id}");
        folders.push(press(s(&f["path"]), Some(detail), format!("card:mu:rmfolder:{id}"), if armed == key { t("Click again: files stay on disk") } else { t("Remove") }, armed == key));
    }
    folders.push(press("", None, "card:mu:addfolder", t("Add a folder…"), true));
    folders.push(press("", None, "card:mu:rescan", t("Rescan"), false));
    if let Some(p) = x["scan"].as_str().filter(|p| !p.is_empty()) {
        folders.push(info(p, None));
    }

    let mut lists = vec![Row { name: String::new(), detail: None, ctl: Ctl::Field { key: "card:mu:newlist".into(), value: String::new(), hint: t("New playlist"), secret: false, stored: false } }];
    let pl = x["playlists"].as_array().cloned().unwrap_or_default();
    if pl.is_empty() {
        lists.push(info(t("No playlists yet."), None));
    }
    for p in &pl {
        let id = p["id"].as_i64().unwrap_or(0);
        let count = tf("{count} tracks", &[("count", &p["tracks"].as_i64().unwrap_or(0).to_string())]);
        lists.push(press(s(&p["name"]), Some(count), format!("card:mu:playlist:{id}"), t("Play"), true));
        let key = format!("list:{id}");
        lists.push(press("", None, format!("card:mu:rmlist:{id}"), if armed == key { t("Click again to delete") } else { t("Delete") }, armed == key));
    }

    let mut lib = vec![
        Row { name: String::new(), detail: None, ctl: Ctl::Field { key: "card:mu:search".into(), value: s(&x["query"]).to_string(), hint: t("Search title, artist, album or genre"), secret: false, stored: false } },
        press("", None, "card:mu:favonly", t("Favourites only"), x["favourites"] == true),
    ];
    let tracks = x["tracks"].as_array().cloned().unwrap_or_default();
    lib.push(info(tf("{count} tracks", &[("count", &tracks.len().to_string())]), None));
    if tracks.is_empty() {
        lib.push(info(if s(&x["query"]).is_empty() && x["favourites"] != true { t("No music yet: add a folder above.") } else { t("No track matches.") }, None));
    } else {
        lib.push(press("", None, "card:mu:playall", t("Play all"), true));
    }
    for (i, tr) in tracks.iter().take(MUSIC_ROWS).enumerate() {
        let star = if tr["favourite"] == true { "★ " } else { "" };
        let more = [s(&tr["artist"]), s(&tr["album"])].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" · ");
        lib.push(press(format!("{star}{}", s(&tr["title"])), Some(more), format!("card:mu:play:{i}"), t("Play"), false));
    }
    if tracks.len() > MUSIC_ROWS {
        lib.push(info(tf("Showing the first {n}: search to narrow it down.", &[("n", &MUSIC_ROWS.to_string())]), None));
    }
    vec![
        Card { title: Some(t("Music")), rows: player },
        Card { title: Some(t("Music folders")), rows: folders },
        Card { title: Some(t("Playlists")), rows: lists },
        Card { title: Some(t("Library")), rows: lib },
    ]
}

// ── Mail (mailGrown) ─────────────────────────────────────────────────────────

/// mailApp: the web mail a message opens in, by account.
pub fn mail_app(kind: &str) -> String {
    match kind {
        "gmail" => "Gmail".into(),
        "outlook" => "Outlook".into(),
        "icloud" => "iCloud Mail".into(),
        _ => t("the browser"),
    }
}

/// inboxRows: every inbox's messages, newest first, with the inbox each is in.
pub fn inbox_rows(inboxes: &[Value]) -> Vec<(&Value, &Value)> {
    let mut v: Vec<(&Value, &Value)> = inboxes.iter().flat_map(|i| i["messages"].as_array().into_iter().flatten().map(move |m| (m, i))).collect();
    v.sort_by_key(|(m, _)| std::cmp::Reverse(m["at"].as_i64().unwrap_or(0)));
    v
}

pub const DAYS: [&str; 7] = [n_("Sunday"), n_("Monday"), n_("Tuesday"), n_("Wednesday"), n_("Thursday"), n_("Friday"), n_("Saturday")];

/// Local day number (days since 1970-01-01, local) and seconds into it.
fn local_day(at: i64, offset: i64) -> (i64, i64) {
    let l = at + offset;
    (l.div_euclid(86_400), l.rem_euclid(86_400))
}

/// Civil date of a day number (Howard Hinnant's algorithm): (year, month 1..=12, day).
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// mailTime: today its time, this week its day, else its date (local; `offset` local − UTC, s).
pub fn mail_time(at: i64, now: i64, offset: i64) -> String {
    let (day, secs) = local_day(at, offset);
    let (today, _) = local_day(now, offset);
    if day == today {
        return format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60);
    }
    if now - at < 6 * 86_400 {
        return t(DAYS[(day + 4).rem_euclid(7) as usize]);
    }
    let (_, m, d) = civil(day);
    format!("{d}/{m}")
}

/// `x`: {"inboxes": [Inbox], "step": inbox | read | reply, "open": {account, id, from, subject,
/// text, canModify, kind, link}, "draft", "note", "now", "offset", "busy"}.
pub fn mail(x: &Value) -> Vec<Card> {
    let inboxes = x["inboxes"].as_array().cloned().unwrap_or_default();
    let mut rows = vec![];
    let o = &x["open"];
    match (s(&x["step"]), o.is_object()) {
        ("read", true) => {
            rows.push(press(s(&o["from"]), None, "card:mail:inbox", t("Inbox"), false));
            let subject = if s(&o["subject"]).is_empty() { t("(no subject)") } else { s(&o["subject"]).to_string() };
            rows.push(info(subject, None));
            // The message, a paragraph per row (each wraps on its own), as much as a page shows.
            for para in s(&o["text"]).split('\n').map(str::trim).filter(|p| !p.is_empty()).take(14) {
                rows.push(info(para.chars().take(600).collect::<String>(), None));
            }
            rows.push(press("", None, "card:mail:reply", t("Reply"), true));
            if o["canModify"] == true {
                rows.push(press("", None, "card:mail:archive", t("Archive"), false));
            }
            if !s(&o["link"]).is_empty() || s(&o["kind"]) != "imap" {
                rows.push(press("", None, "card:mail:web", tf("Open in {app}", &[("app", &mail_app(s(&o["kind"])))]), false));
            }
        }
        ("reply", true) => {
            rows.push(press(t("Reply"), None, "card:mail:back", t("Inbox"), false));
            rows.push(info(tf("Reply to {name}", &[("name", s(&o["from"]))]), None));
            rows.push(Row { name: String::new(), detail: None, ctl: Ctl::Field { key: "card:mail:draft".into(), value: s(&x["draft"]).to_string(), hint: tf("Reply to {name}", &[("name", s(&o["from"]))]), secret: false, stored: false } });
            let busy = x["busy"] == true;
            if !busy {
                rows.push(press("", None, "card:mail:send", t("Send"), true));
                rows.push(press("", None, "card:mail:polish", t("Groovy, polish it"), false));
            }
        }
        _ => {
            let unread: i64 = inboxes.iter().map(|i| i["unread"].as_i64().unwrap_or(0)).sum();
            let head = if unread > 0 { tf("Inbox · {n} unread", &[("n", &unread.to_string())]) } else { t("Inbox") };
            if inboxes.is_empty() {
                rows.push(info(head, None));
                rows.push(info(t("No new mail. Connect an account to see your inbox here."), None));
                for name in ["Gmail", "Outlook", "iCloud", "IMAP"] {
                    rows.push(press("", None, "card:mail:connect", tf("Connect {name}", &[("name", name)]), name == "Gmail"));
                }
            } else {
                rows.push(press(head, None, "card:mail:refresh", t("Refresh"), false));
                if let Some(f) = inboxes.iter().find(|i| !s(&i["error"]).is_empty()) {
                    rows.push(info(format!("{}: {}", s(&f["account"]["email"]), s(&f["error"])), None));
                }
                let now = x["now"].as_i64().unwrap_or(0);
                let off = x["offset"].as_i64().unwrap_or(0);
                for (i, (m, _)) in inbox_rows(&inboxes).into_iter().take(8).enumerate() {
                    let subject = if s(&m["subject"]).is_empty() { t("(no subject)") } else { s(&m["subject"]).to_string() };
                    let dot = if m["unread"] == true { "● " } else { "" };
                    rows.push(press(format!("{dot}{}", s(&m["from"])), Some(format!("{} · {subject}", mail_time(m["at"].as_i64().unwrap_or(0), now, off))), format!("card:mail:open:{i}"), t("Open"), m["unread"] == true));
                }
            }
        }
    }
    said(x, &mut rows);
    vec![Card { title: None, rows }]
}

// ── Discord (discordGrown) ───────────────────────────────────────────────────

/// core/discord.ts's groupNotes: by server, group and DMs, in the order they came.
pub fn group_notes(notes: &[Value]) -> Vec<(String, Vec<&Value>)> {
    let mut out: Vec<(String, Vec<&Value>)> = vec![];
    for n in notes {
        let place = s(&n["place"]).to_string();
        match out.iter_mut().find(|(p, _)| *p == place) {
            Some((_, l)) => l.push(n),
            None => out.push((place, vec![n])),
        }
    }
    out
}

/// `x`: {"state": discord's State, "sub": the tile's line (discordFace), "note"}.
pub fn discord(x: &Value) -> Vec<Card> {
    let st = &x["state"];
    let ready = s(&st["status"]) == "ready";
    let ch = &st["channel"];
    let members = st["members"].as_array().cloned().unwrap_or_default();
    let title = if !s(&ch["name"]).is_empty() { format!("🔊 {}", s(&ch["name"])) } else { "Discord".to_string() };
    let status = if !ready { String::new() } else if ch.is_object() { tf("{n} in the call", &[("n", &members.len().to_string())]) } else { t("Not in a call") };
    let mut rows = vec![info(title, Some(status))];
    if ready {
        let (mute, deaf) = (st["mute"] == true, st["deaf"] == true);
        rows.push(press("", None, if mute { "card:dc:unmute" } else { "card:dc:mute" }, if mute { t("Unmute") } else { t("Mute") }, mute));
        rows.push(press("", None, if deaf { "card:dc:undeafen" } else { "card:dc:deafen" }, if deaf { t("Undeafen") } else { t("Deafen") }, deaf));
        for m in members.iter().take(8) {
            let name = if m["me"] == true { t("You") } else { s(&m["name"]).to_string() };
            let detail = (m["speaking"] == true).then(|| tf("Talking now: {names}.", &[("names", s(&m["name"]))]));
            rows.push(info(name, detail));
        }
        for (i, c) in st["nearby"].as_array().into_iter().flatten().take(4).enumerate() {
            rows.push(press(format!("🔊 {}", s(&c["name"])), None, format!("card:dc:join:{i}"), tf("Join {channel}", &[("channel", s(&c["name"]))]), false));
        }
    }
    let notes = st["notes"].as_array().cloned().unwrap_or_default();
    let mut shown = 0;
    for (place, list) in group_notes(&notes) {
        if shown >= 4 {
            break;
        }
        rows.push(info(if place.is_empty() { t("Direct messages") } else { place }, None));
        for n in list.into_iter().take(2) {
            if shown >= 4 {
                break;
            }
            shown += 1;
            let who = if s(&n["channel"]).is_empty() { s(&n["who"]).to_string() } else { format!("{} · {}", s(&n["who"]), s(&n["channel"])) };
            rows.push(press(who, Some(s(&n["body"]).to_string()), format!("card:dc:reply:{}", n["id"].as_u64().unwrap_or(0)), t("Reply"), false));
        }
    }
    if !ready && notes.is_empty() {
        rows.push(info(s(&x["sub"]), None));
    }
    said(x, &mut rows);
    rows.push(press("", None, "card:dc:open", t("Open Discord"), !ready));
    if ready && ch.is_object() {
        rows.push(press("", None, "card:dc:leave", t("Leave call"), false));
    }
    vec![Card { title: None, rows }]
}

// ── Creative apps (creativeGrown) ────────────────────────────────────────────

/// `x`: {"state": creative's Snapshot | null while read, "ago": {at: words}, "note"}.
/// `ago` is the glue's (creative::ago); here, the words for each item's time.
pub fn creative(x: &Value, ago: &dyn Fn(i64) -> String) -> Vec<Card> {
    let st = &x["state"];
    let mut apps = vec![];
    if !st.is_object() {
        apps.push(info("…", None));
        return vec![Card { title: None, rows: apps }];
    }
    let found: Vec<&Value> = st["apps"].as_array().into_iter().flatten().filter(|a| a["installed"] == true).collect();
    if found.is_empty() {
        apps.push(info(t("No creative apps found"), None));
    }
    for a in found.into_iter().take(6) {
        apps.push(press(s(&a["name"]), Some(s(&a["allows"]).to_string()), format!("card:cr:app:{}", s(&a["id"])), t("Open"), false));
    }
    said(x, &mut apps);
    let name_of = |id: &str| st["apps"].as_array().into_iter().flatten().find(|a| s(&a["id"]) == id).map(|a| s(&a["name"]).to_string()).unwrap_or_default();
    let item = |i: &Value| {
        let when = if i["writing"] == true { t("Being written…") } else { ago(i["at"].as_i64().unwrap_or(0)) };
        [name_of(s(&i["app"])), when].into_iter().filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" · ")
    };
    let mut projects = vec![];
    for (n, p) in st["projects"].as_array().into_iter().flatten().take(4).enumerate() {
        projects.push(press(s(&p["name"]), Some(item(p)), format!("card:cr:project:{n}"), t("Open"), false));
    }
    if projects.is_empty() {
        projects.push(info("—", None));
    }
    let mut exports = vec![];
    for (n, e) in st["exports"].as_array().into_iter().flatten().take(4).enumerate() {
        exports.push(press(s(&e["name"]), Some(item(e)), format!("card:cr:export:{n}"), t("Show"), false));
    }
    if exports.is_empty() {
        exports.push(info("—", None));
    }
    exports.push(press("", None, "card:cr:refresh", t("Refresh"), false));
    vec![Card { title: None, rows: apps }, Card { title: Some(t("Recent projects")), rows: projects }, Card { title: Some(t("Exports")), rows: exports }]
}

// ── The overview: agents at work, a service's card (buildOverview) ──────────

/// integrations.ts's timeAgo (`at`, `now` Unix s).
pub fn time_ago(at: i64, now: i64) -> String {
    let d = now - at;
    if d < 60 {
        t("just now")
    } else if d < 3600 {
        tf("{n}m", &[("n", &(d / 60).to_string())])
    } else if d < 86_400 {
        tf("{n}h", &[("n", &(d / 3600).to_string())])
    } else {
        tf("{n}d", &[("n", &(d / 86_400).to_string())])
    }
}

/// An ISO date or Unix ms (what the services send) as Unix s.
pub fn when(v: &Value) -> Option<i64> {
    if let Some(ms) = v.as_f64() {
        return Some((ms / 1000.0) as i64);
    }
    let raw = v.as_str()?;
    let (date, time) = raw.split_once('T').unwrap_or((raw, "00:00:00Z"));
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut tm = time.trim_end_matches('Z').split([':', '.', '+']).map(|p| p.parse::<i64>().ok());
    let (h, mi, sec) = (tm.next().flatten().unwrap_or(0), tm.next().flatten().unwrap_or(0), tm.next().flatten().unwrap_or(0));
    // Days from civil (the inverse of `civil`).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400 + h * 3600 + mi * 60 + sec)
}

/// `x`: {"service": id | "" (the Agents tile), "name": the service's name, "tasks": [{id, name,
/// state, line}], "data": the service's last update {data, error} | null, "now": Unix s}.
pub fn overview(x: &Value) -> Vec<Card> {
    let now = x["now"].as_i64().unwrap_or(0);
    let service = s(&x["service"]);
    let tasks: Vec<&Value> = x["tasks"].as_array().into_iter().flatten().filter(|k| service.is_empty() || s(&k["id"]) == service).collect();
    let mut cards = vec![];
    let mut agents = vec![];
    for k in &tasks {
        let st = s(&k["state"]);
        let words = match st {
            "approval" | "question" => t("Needs you"),
            "error" => t("Error"),
            "finished" => t("Done"),
            _ => t("Working…"),
        };
        let line = s(&k["line"]);
        let detail = if line.is_empty() { words } else { format!("{words} · {line}") };
        agents.push(press(s(&k["name"]), Some(detail), format!("card:ov:term:{}", s(&k["id"])), t("Open terminal"), matches!(st, "approval" | "question")));
    }
    if service.is_empty() {
        if agents.is_empty() {
            agents.push(info(t("Nothing running right now."), None));
        }
        cards.push(Card { title: Some(t("Coding agents")), rows: agents });
        return cards;
    }
    cards.extend((!agents.is_empty()).then(|| Card { title: None, rows: agents }));
    let up = &x["data"];
    let d = &up["data"];
    let list = |k: &str| d[k].as_array().cloned().unwrap_or_default();
    let mut rows = vec![];
    let (kind, items): (String, Vec<Row>) = match service {
        "integration_vercel" => (t("Deployments"), list("deployments").iter().take(5).map(|v| info(s(&v["projectName"]), Some([s(&v["state"]).to_lowercase(), when(&v["createdAt"]).map(|a| time_ago(a, now)).unwrap_or_default()].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" · ")))).collect()),
        "integration_resend" => (t("Emails"), list("emails").iter().take(5).map(|v| info(v["to"].get(0).and_then(Value::as_str).unwrap_or("?"), Some([s(&v["subject"]).to_string(), when(&v["createdAt"]).map(|a| time_ago(a, now)).unwrap_or_default()].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" · ")))).collect()),
        "integration_github" => (t("Overview"), vec![info(t("Total stars"), Some(d["totalStars"].as_i64().unwrap_or(0).to_string())), info(t("Repositories"), Some(d["totalRepos"].as_i64().unwrap_or(0).to_string()))]),
        "integration_stripe" => (t("Payments"), list("payments").iter().take(5).map(|v| info(if s(&v["description"]).is_empty() { t("Payment") } else { s(&v["description"]).to_string() }, Some(format!("+{:.2} {} · {}", v["amount"].as_f64().unwrap_or(0.0) / 100.0, s(&d["currency"]).to_uppercase(), when(&v["createdAt"]).map(|a| time_ago(a, now)).unwrap_or_default())))).collect()),
        "integration_notion" => (t("Recent"), list("pages").iter().take(5).map(|v| info(if s(&v["title"]).is_empty() { t("Untitled") } else { s(&v["title"]).to_string() }, when(&v["lastEditedAt"]).map(|a| time_ago(a, now)))).collect()),
        "integration_calcom" => {
            let mut b = list("bookings");
            b.sort_by_key(|v| when(&v["start"]).unwrap_or(0));
            let off = x["offset"].as_i64().unwrap_or(0);
            let r: Vec<Row> = b.iter().take(5).map(|v| {
                let at = when(&v["start"]).unwrap_or(0);
                let (day, secs) = local_day(at, off);
                let (_, m, dd) = civil(day);
                info(if s(&v["title"]).is_empty() { t("Meeting") } else { s(&v["title"]).to_string() }, Some(format!("{dd:02}/{m:02} {:02}:{:02}", secs / 3600, secs % 3600 / 60)))
            }).collect();
            (t("Schedule"), if r.is_empty() { vec![info(t("No calls scheduled"), None)] } else { r })
        }
        _ => (t("Overview"), vec![]),
    };
    if let Some(e) = up["error"].as_str().filter(|e| !e.is_empty()) {
        rows.push(info(e, None));
    }
    rows.extend(items);
    if rows.is_empty() {
        rows.push(info(t("Nothing here"), None));
    }
    rows.push(press("", None, "card:ov:refresh", t("Refresh"), false));
    rows.push(press("", None, "card:ov:settings", t("Settings"), false));
    cards.push(Card { title: Some(format!("{} · {kind}", s(&x["name"]))), rows });
    cards
}

// ── The weekly recap (recap/summary.ts, views/recap.ts) ─────────────────────

#[derive(Debug, Default, PartialEq)]
pub struct Week {
    pub total_minutes: i64,
    pub sessions: usize,
    pub files: i64,
    pub added: i64,
    pub removed: i64,
    pub commands: i64,
    pub questions: i64,
    pub allowed: usize,
    pub denied: usize,
    pub top_agent: Option<String>,
    pub top_project: Option<String>,
    /// 0 Sunday … 6 Saturday.
    pub busiest: Option<usize>,
    pub longest_minutes: i64,
}

/// summary.ts's agentName.
pub fn agent_name(id: &str) -> String {
    let known = [
        ("integration_claude", "Claude Code"),
        ("agent_cursor", "Cursor"),
        ("agent_antigravity", "Antigravity"),
        ("agent_codex", "Codex"),
        ("agent_gemini", "Gemini CLI"),
        ("agent_copilot", "Copilot CLI"),
        ("agent_muse", "Muse Code"),
        ("agent_opencode", "OpenCode"),
        ("agent_amp", "Amp"),
        ("agent_hermes", "Hermes"),
        ("agent_claude-desktop", "Claude Desktop"),
    ];
    if let Some((_, n)) = known.iter().find(|(k, _)| *k == id) {
        return n.to_string();
    }
    let raw = id.trim_start_matches("agent_");
    let mut c = raw.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => id.to_string(),
    }
}

/// summary.ts's mergedSeconds: overlapping sessions counted once.
pub fn merged_seconds(turns: &[(i64, i64)]) -> i64 {
    let mut v: Vec<(i64, i64)> = turns.iter().copied().filter(|(a, b)| b > a).collect();
    v.sort();
    let (mut total, mut seg) = (0, None::<(i64, i64)>);
    for (a, b) in v {
        seg = match seg {
            Some((s0, e0)) if a <= e0 => Some((s0, e0.max(b))),
            Some((s0, e0)) => {
                total += e0 - s0;
                Some((a, b))
            }
            None => Some((a, b)),
        };
    }
    total + seg.map(|(a, b)| b - a).unwrap_or(0)
}

/// topKey: the most counted, ties to the first by `order`.
fn top<K: Clone + PartialEq>(counts: &[(K, usize)], order: impl Fn(&K, &K) -> std::cmp::Ordering) -> Option<K> {
    let mut best: Option<(K, usize)> = None;
    for (k, n) in counts {
        let better = match &best {
            None => *n > 0,
            Some((bk, bn)) => *n > *bn || (*n == *bn && order(k, bk).is_lt()),
        };
        if better {
            best = Some((k.clone(), *n));
        }
    }
    best.map(|b| b.0)
}

fn bump<K: PartialEq>(v: &mut Vec<(K, usize)>, k: K) {
    match v.iter_mut().find(|(x, _)| *x == k) {
        Some((_, n)) => *n += 1,
        None => v.push((k, 1)),
    }
}

/// summary.ts's summarize: the week from `from` (local Monday 00:00, Unix s) for 7 days; None
/// without a session. `history`: recap_history's view; `offset`: local − UTC (s).
pub fn summarize(history: &Value, from: i64, offset: i64) -> Option<Week> {
    let to = from + 7 * 86_400;
    let turns: Vec<&Value> = history["turns"].as_array().into_iter().flatten().filter(|t| t["start"].as_i64().is_some_and(|s| s >= from && s < to)).collect();
    if turns.is_empty() {
        return None;
    }
    let decisions: Vec<&Value> = history["decisions"].as_array().into_iter().flatten().filter(|d| d["date"].as_i64().is_some_and(|s| s >= from && s < to)).collect();
    let n = |t: &Value, k: &str| t[k].as_i64().unwrap_or(0);
    let sum = |k: &str| turns.iter().map(|t| n(t, k)).sum::<i64>();
    let (mut agents, mut projects, mut days) = (vec![], vec![], vec![]);
    for t in &turns {
        bump(&mut agents, s(&t["agent"]).to_string());
        if !s(&t["project"]).is_empty() {
            bump(&mut projects, s(&t["project"]).to_string());
        }
        bump(&mut days, (local_day(n(t, "start"), offset).0 + 4).rem_euclid(7) as usize);
    }
    let spans: Vec<(i64, i64)> = turns.iter().map(|t| (n(t, "start"), n(t, "end"))).collect();
    Some(Week {
        total_minutes: merged_seconds(&spans) / 60,
        sessions: turns.len(),
        files: sum("filesChanged"),
        added: sum("linesAdded"),
        removed: sum("linesRemoved"),
        commands: sum("commandsRun"),
        questions: sum("questions"),
        allowed: decisions.iter().filter(|d| matches!(s(&d["decision"]), "allow" | "always")).count(),
        denied: decisions.iter().filter(|d| s(&d["decision"]) == "deny").count(),
        top_agent: top(&agents, |a, b| a.cmp(b)).map(|a| agent_name(&a)),
        top_project: top(&projects, |a, b| a.cmp(b)),
        busiest: top(&days, |a, b| ((a + 6) % 7).cmp(&((b + 6) % 7))),
        longest_minutes: spans.iter().map(|(a, b)| b - a).max().unwrap_or(0).max(0) / 60,
    })
}

/// summary.ts's formatDuration.
pub fn duration(minutes: i64) -> String {
    if minutes < 60 {
        return tf("{n}m", &[("n", &minutes.to_string())]);
    }
    let (h, m) = (minutes / 60, minutes % 60);
    if m == 0 { tf("{n}h", &[("n", &h.to_string())]) } else { tf("{h}h {m}m", &[("h", &h.to_string()), ("m", &m.to_string())]) }
}

/// summary.ts's formatCount.
pub fn count(n: i64) -> String {
    if n >= 10_000 {
        return if n >= 100_000 { format!("{:.0}k", n as f64 / 1000.0) } else { format!("{:.1}k", n as f64 / 1000.0) };
    }
    let raw = n.to_string();
    let mut out = String::new();
    for (i, c) in raw.chars().enumerate() {
        if i > 0 && (raw.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The local Monday 00:00 (Unix s) of the week before the one `now` is in (previousWeekStart).
pub fn previous_week_start(now: i64, offset: i64) -> i64 {
    let (day, _) = local_day(now, offset);
    let since_monday = (day + 3).rem_euclid(7);
    (day - since_monday - 7) * 86_400 - offset
}

/// "d/m – d/m" of the week starting at `from` (local Monday 00:00, Unix s).
pub fn week_range(from: i64, off: i64) -> String {
    let (_, m1, d1) = civil(local_day(from, off).0);
    let (_, m2, d2) = civil(local_day(from + 7 * 86_400 - 1, off).0);
    format!("{d1}/{m1} – {d2}/{m2}")
}

/// `x`: {"history": recap_history's view, "now", "offset"}.
pub fn recap(x: &Value) -> Vec<Card> {
    let off = x["offset"].as_i64().unwrap_or(0);
    let from = previous_week_start(x["now"].as_i64().unwrap_or(0), off);
    let Some(w) = summarize(&x["history"], from, off) else {
        return vec![Card { title: None, rows: vec![info(t("No activity last week"), Some(t("Groovy counts your agent sessions as they happen — check back next Monday."))), press("", None, "card:recap:ok", t("OK"), true)] }];
    };
    let range = week_range(from, off);
    let plural = |n: i64, one: &str, many: &str| if n == 1 { t(one) } else { t(many) };
    let mut rows = vec![
        info(t("Weekly recap"), Some(range)),
        info(duration(w.total_minutes), Some(t("coding"))),
        info(count(w.sessions as i64), Some(plural(w.sessions as i64, "session", "sessions"))),
        info(count(w.files), Some(plural(w.files, "file", "files"))),
    ];
    if w.added + w.removed > 0 {
        rows.push(info(format!("+{} / −{}", count(w.added), count(w.removed)), Some(t("lines"))));
    }
    if w.commands > 0 {
        rows.push(info(count(w.commands), Some(t("commands"))));
    }
    let hide = x["history"]["prefs"]["hideProjects"] == true;
    for (label, value) in [
        ("Top agent", w.top_agent.clone()),
        ("Top project", w.top_project.clone().filter(|_| !hide)),
        ("Busiest day", w.busiest.map(|d| t(DAYS[d]))),
        ("Longest session", (w.longest_minutes > 1).then(|| duration(w.longest_minutes))),
        ("Permissions", (w.allowed + w.denied > 0).then(|| tf("{allowed} allowed, {denied} denied", &[("allowed", &w.allowed.to_string()), ("denied", &w.denied.to_string())]))),
        ("Questions", (w.questions > 0).then(|| count(w.questions))),
    ] {
        if let Some(v) = value {
            rows.push(info(t(label), Some(v)));
        }
    }
    rows.push(Row { name: t("Hide project names"), detail: None, ctl: Ctl::Toggle { key: "card:recap:hide".into(), on: hide } });
    // Stage 6: the share picture, drawn natively (share.rs) and saved to Pictures.
    rows.push(press("", None, "card:recap:share", t("Save image"), false));
    rows.push(press("", None, "card:recap:ok", t("OK"), true));
    vec![Card { title: None, rows }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn words(cards: &[Card]) -> Vec<String> {
        let mut w = vec![];
        for c in cards {
            w.extend(c.title.clone());
            for r in &c.rows {
                w.push(r.name.clone());
                w.extend(r.detail.clone());
                if let Ctl::Button { label, .. } = &r.ctl {
                    w.push(label.clone());
                }
            }
        }
        w
    }

    fn ids(cards: &[Card]) -> Vec<String> {
        cards.iter().flat_map(|c| &c.rows).filter_map(|r| if let Ctl::Button { id, .. } = &r.ctl { Some(id.clone()) } else { None }).collect()
    }

    #[test]
    fn spotify_says_what_musicgrown_says() {
        let p = spotify(&json!({ "player": null }));
        assert_eq!(p[0].rows[0].name, "Spotify");
        assert_eq!(ids(&p), ["card:sp:open"]);
        let x = json!({ "now": 11_000.0, "player": { "running": true, "playing": true, "position": 5.0, "positionAt": 1000.0, "shuffle": true, "repeat": false,
            "track": { "id": "a", "title": "Song", "artist": "Band", "album": "", "duration": 60.0 } } });
        let p = spotify(&x);
        assert_eq!((p[0].rows[0].name.as_str(), p[0].rows[0].detail.as_deref()), ("Song", Some("Band")));
        assert!(matches!(&p[0].rows[1].ctl, Ctl::Meter { label, .. } if label == "0:15 / 1:00"));
        assert_eq!(ids(&p), ["card:sp:previous", "card:sp:playPause", "card:sp:next", "card:sp:shuffle", "card:sp:repeat"]);
        assert!(words(&p).contains(&"Pause".to_string()));
        assert!(matches!(&p[0].rows[5].ctl, Ctl::Button { primary: true, .. }), "shuffle on is lit");
    }

    #[test]
    fn the_music_page_is_music_ts() {
        assert_eq!((next_repeat("off"), next_repeat("all"), next_repeat("one")), ("all", "one", "off"));
        let x = json!({ "state": { "playing": false, "volume": 0.5, "repeat": "one", "track": { "id": 3, "title": "T", "artist": "A", "album": "B", "favourite": true }, "duration": 100.0, "position": 50.0 },
            "folders": [{ "id": 1, "path": "C:\\Music", "tracks": 12, "exists": true }, { "id": 2, "path": "D:\\Gone", "tracks": 0, "exists": false }],
            "playlists": [{ "id": 7, "name": "Mix", "tracks": 2 }], "armed": "list:7",
            "tracks": (0..40).map(|i| json!({ "id": i, "title": format!("t{i}"), "artist": "", "album": "" })).collect::<Vec<_>>() });
        let p = music(&x);
        let w = words(&p);
        assert!(w.contains(&"A · B".to_string()) && w.contains(&"Remove from favourites".to_string()));
        assert!(w.contains(&"12 tracks".to_string()) && w.contains(&"Folder not found".to_string()));
        assert!(w.contains(&"Click again to delete".to_string()), "delete asks twice");
        assert!(w.contains(&"Showing the first 30: search to narrow it down.".to_string()));
        let i = ids(&p);
        assert!(i.contains(&"card:mu:play:29".to_string()) && !i.contains(&"card:mu:play:30".to_string()));
        assert!(i.contains(&"card:mu:rmfolder:2".to_string()) && i.contains(&"card:mu:playlist:7".to_string()));
        assert!(p[0].rows.iter().any(|r| matches!(&r.ctl, Ctl::Choice { key, at: 1, .. } if key == "card:mu:volume")));
        let empty = words(&music(&json!({})));
        assert!(empty.contains(&"No music yet: add a folder above.".to_string()) && empty.contains(&"No playlists yet.".to_string()));
    }

    #[test]
    fn mail_goes_inbox_message_reply() {
        let now = 1_766_664_000; // 25 Dec 2025 12:00 UTC
        let m = |id: &str, at: i64, unread: bool| json!({ "account": 1, "id": id, "from": format!("~{id}"), "subject": "", "snippet": "", "at": at, "unread": unread });
        let x = json!({ "now": now, "offset": 0, "inboxes": [
            { "account": { "id": 1, "kind": "gmail", "email": "a@x" }, "unread": 1, "messages": [m("old", now - 9 * 86_400, false), m("new", now - 60, true)], "canModify": true },
            { "account": { "id": 2, "kind": "imap", "email": "b@x" }, "unread": 1, "error": "~login failed", "messages": [m("mid", now - 2 * 86_400, true)] }] });
        let p = mail(&x);
        let r = &p[0].rows;
        assert_eq!(r[0].name, "Inbox · 2 unread");
        assert_eq!(r[1].name, "b@x: ~login failed");
        assert_eq!(r[2].name, "● ~new");
        assert_eq!(r[2].detail.as_deref(), Some("11:59 · (no subject)"));
        assert_eq!(r[3].detail.as_deref(), Some("Tuesday · (no subject)"));
        assert_eq!(r[4].detail.as_deref(), Some("16/12 · (no subject)"));
        let empty = mail(&json!({ "inboxes": [] }));
        assert_eq!(ids(&empty), ["card:mail:connect"; 4]);
        let read = mail(&json!({ "step": "read", "open": { "from": "~Sam", "subject": "", "text": "Hi\n\nSee you", "canModify": true, "kind": "imap", "link": "" } }));
        assert_eq!(ids(&read), ["card:mail:inbox", "card:mail:reply", "card:mail:archive"], "IMAP without a link has no web mail");
        assert_eq!(read[0].rows[2].name, "Hi");
        let reply = mail(&json!({ "step": "reply", "draft": "~ok", "open": { "from": "~Sam" } }));
        assert!(reply[0].rows.iter().any(|r| matches!(&r.ctl, Ctl::Field { key, value, .. } if key == "card:mail:draft" && value == "~ok")));
        assert_eq!(ids(&reply), ["card:mail:back", "card:mail:send", "card:mail:polish"]);
        assert_eq!(mail_app("outlook"), "Outlook");
    }

    #[test]
    fn discord_is_discordgrown() {
        let x = json!({ "state": { "status": "ready", "mute": true, "deaf": false, "channel": { "id": "c", "name": "~Lounge" },
            "members": [{ "name": "~Me", "me": true }, { "name": "~Ana", "speaking": true }],
            "nearby": [{ "id": "n1", "name": "~Games" }],
            "notes": [{ "id": 4, "who": "~Bo", "body": "~hey", "place": "", "channel": "" }, { "id": 5, "who": "~Cy", "body": "~yo", "place": "~Server", "channel": "~general" }] } });
        let p = discord(&x);
        let w = words(&p);
        assert_eq!(p[0].rows[0].name, "🔊 ~Lounge");
        assert_eq!(p[0].rows[0].detail.as_deref(), Some("2 in the call"));
        assert!(w.contains(&"Unmute".to_string()) && w.contains(&"You".to_string()) && w.contains(&"Talking now: ~Ana.".to_string()));
        assert!(w.contains(&"Direct messages".to_string()) && w.contains(&"~Cy · ~general".to_string()));
        assert_eq!(ids(&p), ["card:dc:unmute", "card:dc:deafen", "card:dc:join:0", "card:dc:reply:4", "card:dc:reply:5", "card:dc:open", "card:dc:leave"]);
        let off = discord(&json!({ "state": { "status": "not-running", "notes": [] }, "sub": "~Discord isn't open." }));
        assert_eq!(ids(&off), ["card:dc:open"]);
        assert!(words(&off).contains(&"~Discord isn't open.".to_string()));
    }

    #[test]
    fn creative_lists_apps_projects_and_exports() {
        let x = json!({ "state": { "apps": [{ "id": "blender", "name": "~Blender", "installed": true, "allows": "~3D" }, { "id": "x", "name": "~X", "installed": false }],
            "projects": [{ "app": "blender", "name": "~scene.blend", "at": 1 }], "exports": [{ "app": "blender", "name": "~out.mp4", "writing": true }] } });
        let p = creative(&x, &|_| "~1 min ago".into());
        assert_eq!(ids(&p), ["card:cr:app:blender", "card:cr:project:0", "card:cr:export:0", "card:cr:refresh"]);
        assert_eq!(p[1].rows[0].detail.as_deref(), Some("~Blender · ~1 min ago"));
        assert_eq!(p[2].rows[0].detail.as_deref(), Some("~Blender · Being written…"));
        assert_eq!(creative(&json!({ "state": { "apps": [] } }), &|_| String::new())[0].rows[0].name, "No creative apps found");
    }

    #[test]
    fn the_overview_shows_agents_and_a_services_card() {
        let tasks = json!([{ "id": "agent_codex", "name": "~Codex", "state": "question", "line": "~Pick one" }, { "id": "integration_vercel", "name": "~Vercel", "state": "running", "line": "" }]);
        let a = overview(&json!({ "service": "", "tasks": tasks }));
        assert_eq!(a[0].rows[0].detail.as_deref(), Some("Needs you · ~Pick one"));
        assert_eq!(ids(&a), ["card:ov:term:agent_codex", "card:ov:term:integration_vercel"]);
        assert_eq!(overview(&json!({ "service": "" }))[0].rows[0].name, "Nothing running right now.");
        let now = when(&json!("2026-12-25T12:00:00Z")).unwrap();
        assert_eq!(when(&json!(now as f64 * 1000.0)), Some(now));
        assert_eq!(when(&json!("1970-01-02T00:00:00.000Z")), Some(86_400));
        let v = overview(&json!({ "service": "integration_vercel", "name": "Vercel", "now": now, "tasks": tasks,
            "data": { "data": { "deployments": [{ "projectName": "~site", "state": "READY", "createdAt": "2026-12-25T11:00:00Z" }] } } }));
        assert_eq!(v[1].title.as_deref(), Some("Vercel · Deployments"));
        assert_eq!(v[1].rows[0].detail.as_deref(), Some("ready · 1h"));
        assert!(ids(&v).ends_with(&["card:ov:refresh".to_string(), "card:ov:settings".to_string()]));
        let g = overview(&json!({ "service": "integration_github", "name": "GitHub", "data": { "data": { "totalStars": 5, "totalRepos": 2 } } }));
        assert_eq!(g[0].rows[0].detail.as_deref(), Some("5"));
        let c = overview(&json!({ "service": "integration_calcom", "name": "Cal.com", "data": { "data": { "bookings": [] } } }));
        assert_eq!(c[0].rows[0].name, "No calls scheduled");
    }

    #[test]
    fn the_recap_is_summary_ts() {
        // summary.ts's sampleHistory, the week of Monday 14 Dec 2026 (UTC here).
        let monday = when(&json!("2026-12-14T00:00:00Z")).unwrap();
        let at = |d: i64, h: i64, m: i64| monday + d * 86_400 + h * 3600 + m * 60;
        let turn = |agent: &str, project: &str, s: i64, e: i64, f: i64, a: i64, r: i64, c: i64, q: i64| json!({ "agent": agent, "project": project, "start": s, "end": e, "filesChanged": f, "linesAdded": a, "linesRemoved": r, "commandsRun": c, "questions": q });
        let cl = "integration_claude";
        let h = json!({ "turns": [
            turn(cl, "groovy", at(0, 9, 0), at(0, 11, 30), 8, 312, 87, 14, 2),
            turn(cl, "groovy", at(0, 14, 0), at(0, 15, 45), 3, 95, 20, 5, 0),
            turn("agent_gemini", "side-project", at(1, 10, 0), at(1, 11, 0), 2, 50, 10, 3, 1),
            turn(cl, "groovy", at(2, 9, 30), at(2, 12, 0), 5, 180, 60, 8, 3),
            turn(cl, "groovy", at(3, 16, 0), at(3, 17, 0), 1, 40, 5, 2, 0),
            turn(cl, "groovy", at(4, 8, 0), at(4, 13, 0), 12, 540, 130, 22, 5)],
            "decisions": [{ "date": at(0, 9, 30), "decision": "allow" }, { "date": at(0, 10, 0), "decision": "allow" }, { "date": at(2, 10, 0), "decision": "deny" }, { "date": at(4, 9, 0), "decision": "always" }, { "date": at(4, 10, 0), "decision": "allow" }],
            "prefs": {} });
        let w = summarize(&h, monday, 0).unwrap();
        assert_eq!((w.sessions, w.files, w.added, w.removed, w.commands, w.questions), (6, 31, 1217, 312, 54, 11));
        assert_eq!((w.allowed, w.denied), (4, 1));
        assert_eq!(w.total_minutes, 150 + 105 + 60 + 150 + 60 + 300);
        assert_eq!((w.top_agent.as_deref(), w.top_project.as_deref(), w.busiest), (Some("Claude Code"), Some("groovy"), Some(1)), "Monday wins the tie");
        assert_eq!(w.longest_minutes, 300);
        assert_eq!(previous_week_start(at(7, 9, 0), 0), monday);
        assert_eq!(previous_week_start(at(13, 23, 0), 0), monday, "Sunday is still that week's");
        assert!(summarize(&h, monday + 7 * 86_400, 0).is_none());
        assert_eq!((duration(45), duration(120), duration(825)), ("45m".into(), "2h".into(), "13h 45m".into()));
        assert_eq!((count(1217), count(12_345), count(123_456)), ("1,217".into(), "12.3k".into(), "123k".into()));
        assert_eq!(merged_seconds(&[(0, 10), (5, 20), (30, 40)]), 30);
        let p = recap(&json!({ "history": h, "now": at(7, 9, 0), "offset": 0 }));
        let w = words(&p);
        assert!(w.contains(&"14/12 – 20/12".to_string()) && w.contains(&"Busiest day".to_string()) && w.contains(&"Monday".to_string()));
        assert!(w.contains(&"4 allowed, 1 denied".to_string()));
        let mut hidden = h.clone();
        hidden["prefs"]["hideProjects"] = json!(true);
        assert!(!words(&recap(&json!({ "history": hidden, "now": at(7, 9, 0) }))).contains(&"groovy".to_string()));
        assert_eq!(recap(&json!({ "history": {}, "now": 0 }))[0].rows[0].name, "No activity last week");
        assert_eq!(agent_name("agent_newthing"), "Newthing");
    }

    #[test]
    fn every_cards_word_is_in_all_ten_languages() {
        // What the data says (made up here with a "~") and numbers aren't keys; the rest is.
        let now = 1_766_664_000;
        let mut all = vec![];
        all.extend(words(&spotify(&json!({ "player": null }))));
        all.extend(words(&spotify(&json!({ "player": { "running": true, "playing": false, "track": { "title": "~", "artist": "~", "duration": 0 } } }))));
        all.extend(words(&music(&json!({}))));
        all.extend(words(&music(&json!({ "state": { "playing": true, "track": { "title": "~", "favourite": false } }, "folders": [{ "path": "~", "exists": false }], "playlists": [{ "name": "~" }], "tracks": [{ "title": "~" }] }))));
        all.extend(words(&mail(&json!({ "inboxes": [] }))));
        all.extend(words(&mail(&json!({ "step": "read", "open": { "from": "~", "subject": "", "text": "~", "canModify": true, "kind": "gmail" } }))));
        all.extend(words(&mail(&json!({ "step": "reply", "open": { "from": "~" } }))));
        all.extend(words(&discord(&json!({ "state": { "status": "ready", "mute": false, "deaf": true, "members": [{ "name": "~", "me": true }], "notes": [{ "who": "~", "body": "~" }] } }))));
        all.extend(words(&discord(&json!({ "state": { "status": "ready", "channel": null } }))));
        all.extend(words(&creative(&json!({ "state": { "apps": [] } }), &|_| "~".into())));
        all.extend(words(&creative(&json!({ "state": { "apps": [{ "name": "~", "installed": true, "allows": "~" }], "exports": [{ "name": "~", "writing": true }] } }), &|_| "~".into())));
        all.extend(words(&overview(&json!({ "service": "" }))));
        for sv in ["integration_vercel", "integration_resend", "integration_github", "integration_stripe", "integration_notion", "integration_calcom", "integration_n8n"] {
            all.extend(words(&overview(&json!({ "service": sv, "name": "~", "now": now, "data": { "data": { "payments": [{ "amount": 1 }], "pages": [{}], "bookings": [{}] } } }))));
        }
        all.extend(words(&overview(&json!({ "service": "", "tasks": [{ "name": "~", "state": "error" }, { "name": "~", "state": "finished" }, { "name": "~", "state": "running" }] }))));
        all.extend(words(&recap(&json!({ "history": {}, "now": 0 }))));
        let own = |w: &str| w.is_empty() || w.contains('~') || w.contains(|c: char| c.is_ascii_digit()) || ["Spotify", "Discord", "…", "—", "★ ~"].contains(&w) || w.starts_with("Connect ") || w.starts_with("Open in ");
        let mut missing = vec![];
        for lang in crate::i18n::LANGUAGES.iter().filter(|l| **l != "en") {
            for w in all.iter().filter(|w| !own(w)) {
                if !crate::i18n::has(lang, w) {
                    missing.push(format!("{lang}: {w}"));
                }
            }
            for key in ["Connect {name}", "Join {channel}", "Talking now: {names}.", "Inbox · {n} unread", "{n} in the call", "{count} tracks", "Showing the first {n}: search to narrow it down.", "{allowed} allowed, {denied} denied", "{h}h {m}m", "{n}m", "{n}h", "{n}d", "Open in {app}", "Reply to {name}", "the browser", "Sunday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "session", "file", "Payments", "Nothing here", "Nothing running right now.", "Settings"] {
                if !crate::i18n::has(lang, key) {
                    missing.push(format!("{lang}: {key}"));
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "not translated: {missing:#?}");
    }
}
