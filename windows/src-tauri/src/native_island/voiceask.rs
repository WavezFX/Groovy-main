// Rust UI stage 6, item 3: what « Hey Groovy »'s AI asks the island (okgroovy's ask_island,
// the web's island/okgroovy.ts), answered natively: the pills (list, add, remove, set the
// main one: core/pills.ts's catalog, sanitizeDeclared, toggleDeclared, chooseMainPill) and
// the user's own data (the agents at work and the services' last updates). Pure first.

#![cfg_attr(not(windows), allow(dead_code))]

use serde_json::{json, Value};

/// core/pills.ts's PILL_CATALOG on Windows: id, name, can be the main pill (a workspace).
/// Apple Music ("no") is left out; Claude Desktop is Windows' own.
pub const PILLS: &[(&str, &str, bool)] = &[
    ("integration_claude", "Claude Code", true),
    ("agent_cursor", "Cursor", true),
    ("agent_antigravity", "Antigravity", true),
    ("agent_codex", "Codex", true),
    ("agent_gemini", "Gemini CLI", false),
    ("agent_copilot", "Copilot CLI", false),
    ("agent_muse", "Muse Code", false),
    ("agent_opencode", "OpenCode", false),
    ("agent_amp", "Amp", false),
    ("agent_hermes", "Hermes", false),
    ("agent_claude-desktop", "Claude Desktop", false),
    ("ai_anthropic", "Anthropic", false),
    ("ai_google", "Google AI", false),
    ("ai_openai", "OpenAI", false),
    ("ai_ollama", "Ollama", false),
    ("ai_lmstudio", "LM Studio", false),
    ("integration_resend", "Resend", false),
    ("integration_n8n", "n8n", false),
    ("integration_vercel", "Vercel", false),
    ("integration_github", "GitHub", false),
    ("integration_notion", "Notion", false),
    ("integration_calcom", "Cal.com", false),
    ("integration_stripe", "Stripe", false),
    ("integration_neon", "Neon", false),
    ("integration_spotify", "Spotify", false),
];

pub const DEFAULT_MAIN: &str = "integration_claude";

fn norm(s: &str) -> String {
    s.chars().filter_map(|c| deunicode_char(c)).flat_map(|c| c.to_lowercase()).filter(|c| c.is_ascii_alphanumeric()).collect()
}

/// The accents dropped (NFD's base letter) for the common Latin ones; others as they are.
fn deunicode_char(c: char) -> Option<char> {
    const FROM: &str = "àáâãäåçèéêëìíîïñòóôõöùúûüýÿÀÁÂÃÄÅÇÈÉÊËÌÍÎÏÑÒÓÔÕÖÙÚÛÜÝ";
    const TO: &str = "aaaaaaceeeeiiiinooooouuuuyyAAAAAACEEEEIIIINOOOOOUUUUY";
    Some(FROM.chars().position(|f| f == c).and_then(|i| TO.chars().nth(i)).unwrap_or(c))
}

fn name(id: &str) -> String {
    PILLS.iter().find(|p| p.0 == id).map(|p| p.1.to_string()).unwrap_or_else(|| id.to_string())
}

/// findPill: exact (name or id), then the start, then anywhere in it.
pub fn find_pill(spoken: &str) -> Option<&'static str> {
    let w = norm(spoken);
    if w.is_empty() {
        return None;
    }
    let short = |id: &str| norm(id.trim_start_matches("integration_").trim_start_matches("agent_"));
    PILLS
        .iter()
        .find(|p| norm(p.1) == w || short(p.0) == w)
        .or_else(|| PILLS.iter().find(|p| norm(p.1).starts_with(&w)))
        .or_else(|| PILLS.iter().find(|p| norm(p.1).contains(&w) || w.contains(&norm(p.1))))
        .map(|p| p.0)
}

/// sanitizeDeclared: a main pill that can be one, the shown ones known, once, without it.
pub fn sanitize(main: &str, active: &[String]) -> (String, Vec<String>) {
    let main = if PILLS.iter().any(|p| p.0 == main && p.2) { main.to_string() } else { DEFAULT_MAIN.to_string() };
    let mut out: Vec<String> = vec![];
    for id in active {
        if *id != main && PILLS.iter().any(|p| p.0 == id) && !out.contains(id) {
            out.push(id.clone());
        }
    }
    (main, out)
}

fn describe(main: &str, active: &[String]) -> Value {
    json!({ "main": name(main), "shown": active.iter().map(|a| name(a)).collect::<Vec<_>>(), "available": PILLS.iter().map(|p| p.1).collect::<Vec<_>>() })
}

/// okgroovy.ts's pills(): the answer, and the (main, shown) to save when anything changed.
pub fn pills(main: &str, active: &[String], input: &Value) -> (String, Option<(String, Vec<String>)>) {
    let (mut main, mut active) = sanitize(main, active);
    let action = input["action"].as_str().unwrap_or("list");
    if action == "list" {
        return (describe(&main, &active).to_string(), None);
    }
    let (mut done, mut failed) = (vec![], vec![]);
    for spoken in input["names"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let Some(id) = find_pill(spoken) else {
            failed.push(format!("{spoken}: unknown pill"));
            continue;
        };
        let label = name(id);
        if action == "set_main" {
            if !PILLS.iter().any(|p| p.0 == id && p.2) {
                failed.push(format!("{label}: cannot be the main pill (only workspace tools can)"));
                continue;
            }
            main = id.to_string();
            active.retain(|x| x != id);
            done.push(label);
            continue;
        }
        let shown = id == main || active.iter().any(|a| a == id);
        if (action == "add" && shown) || (action == "remove" && !shown) {
            done.push(label);
            continue;
        }
        if id == main {
            failed.push(format!("{label}: the main pill cannot be removed"));
            continue;
        }
        if shown {
            active.retain(|x| x != id);
        } else {
            active.push(id.to_string());
        }
        done.push(label);
    }
    let changed = (!done.is_empty()).then(|| (main.clone(), active.clone()));
    (json!({ "done": done, "failed": failed, "now": describe(&main, &active) }).to_string(), changed)
}

/// core/plan.ts's parseClaudeWindow: `used_percentage` 0–200 (shown at most 100) and
/// `resets_at` in epoch seconds (a date over 400 days away is not one).
fn claude_window(w: &Value, now_ms: f64) -> Option<f64> {
    let pct = w.get("used_percentage")?.as_f64()?;
    let epoch = w.get("resets_at")?.as_f64()?;
    if !(0.0..=200.0).contains(&pct) || epoch <= 0.0 || epoch * 1000.0 > now_ms + 400.0 * 86_400_000.0 {
        return None;
    }
    Some(pct.min(100.0))
}

/// okgroovy.ts's plan(): Claude's numbers from a status line's `rate_limits`, or None.
pub fn claude_plan(rate_limits: &Value, now_ms: f64) -> Option<Value> {
    let five = claude_window(&rate_limits["five_hour"], now_ms);
    let week = claude_window(&rate_limits["seven_day"], now_ms);
    if five.is_none() && week.is_none() {
        return None;
    }
    Some(json!({ "fiveHourPercent": five, "weekPercent": week }))
}

/// okgroovy.ts's plan() over core/plan.ts's parseCodexPlan: `account/rateLimits/read`'s
/// windows sorted by length (a day or less is the 5-hour one, anything else the week).
pub fn codex_plan(result: &Value) -> Option<Value> {
    let limits = result.get("rateLimits")?.as_object()?;
    let (mut five, mut week) = (None, None);
    for key in ["primary", "secondary"] {
        let w = &limits.get(key).cloned().unwrap_or_default();
        let (Some(pct), Some(_)) = (w["usedPercent"].as_f64(), w["resetsAt"].as_f64()) else { continue };
        let pct = pct.clamp(0.0, 100.0);
        if w["windowDurationMins"].as_u64().is_some_and(|m| m <= 24 * 60) {
            five = Some(pct);
        } else {
            week = Some(pct);
        }
    }
    Some(json!({ "fiveHourPercent": five, "weekPercent": week }))
}

/// The last Claude numbers a status line brought (the relay's StatusLine hook).
static CLAUDE_PLAN: std::sync::Mutex<Option<Value>> = std::sync::Mutex::new(None);

/// A hook event: keeps Claude's plan numbers when it is a status line (hooks.ts).
pub fn note_hook(payload: &Value) {
    if payload["hook_event_name"].as_str() != Some("StatusLine") {
        return;
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64);
    if let Some(p) = claude_plan(&payload["rate_limits"], now) {
        *CLAUDE_PLAN.lock().unwrap() = Some(p);
    }
}

/// okgroovy.ts's info(): the sessions and each service's card (title, what it is, its items).
/// `tasks`: [{name, state, line}]; `services`: [(name, the overview card's rows as (label, detail))].
pub fn info(tasks: &[Value], claude: Value, codex: Value, spotify: Value, services: &[(String, Vec<(String, String)>)]) -> String {
    json!({
        "sessions": tasks.iter().map(|t| json!({ "pill": t["name"], "state": t["state"], "doing": if t["line"].as_str().unwrap_or("").is_empty() { Value::Null } else { t["line"].clone() } })).collect::<Vec<_>>(),
        "claudePlan": claude,
        "codexPlan": codex,
        "spotify": spotify,
        "services": services.iter().map(|(n, items)| json!({ "service": n, "items": items.iter().map(|(l, d)| json!({ "label": l, "detail": d })).collect::<Vec<_>>() })).collect::<Vec<_>>(),
    })
    .to_string()
}

#[cfg(windows)]
pub fn answer(app: &tauri::AppHandle, kind: &str, input: &Value) -> String {
    use tauri::Manager;
    let shared = app.state::<crate::Shared>();
    let s = shared.settings.lock().unwrap().clone();
    if kind == "pills" {
        let (text, changed) = pills(&s.main_pill, &s.active_integrations, input);
        if let Some((main, active)) = changed {
            let mut raw = serde_json::to_value(&s).unwrap_or_default();
            raw["mainPill"] = json!(main);
            raw["activeIntegrations"] = json!(active);
            // One list: the island's tiles follow the services turned on or off.
            raw["islandTiles"] = crate::native_island::settings::model::with_services(&raw["islandTiles"], &active, &main);
            if let Ok(next) = serde_json::from_value::<crate::settings::Settings>(raw) {
                crate::save_settings(app.clone(), app.state::<crate::Shared>(), next);
            }
        }
        crate::log::line(format!("native voice: pills {}", input["action"].as_str().unwrap_or("list")));
        return text;
    }
    // The tasks live on the main thread (the pill's state).
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = app.run_on_main_thread(move || {
        let _ = tx.send(crate::native_island::win::all_tasks().iter().map(|k| json!({ "name": crate::native_island::sheet::view::agent_name(&k.id, crate::native_island::events::folder(&k.cwd)), "state": k.state, "line": k.line })).collect::<Vec<_>>());
    });
    let tasks = rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or_default();
    let spotify = crate::spotify::known().filter(|p| p.running).and_then(|p| p.track.map(|t| json!({ "playing": p.playing, "title": t.title, "artist": t.artist }))).unwrap_or(Value::Null);
    let mut services = vec![];
    for id in &s.active_integrations {
        let last = crate::integrations::last(id);
        if last.is_null() || !last["error"].is_null() {
            continue;
        }
        let nm = crate::native_island::settings::model::tile_name(&json!({ "kind": "service", "target": id }));
        let cards = crate::native_island::settings::cards::overview(&json!({ "service": id, "name": nm, "data": last, "now": crate::db::now() }));
        let items = cards.iter().flat_map(|c| &c.rows).filter(|r| matches!(r.ctl, crate::native_island::settings::model::Ctl::None)).map(|r| (r.name.clone(), r.detail.clone().unwrap_or_default())).collect();
        services.push((nm, items));
    }
    let claude = CLAUDE_PLAN.lock().unwrap().clone().unwrap_or(Value::Null);
    // Codex is asked now (blocking, this is a worker thread); None when it isn't installed or signed in.
    let codex = crate::codex_plan::read().as_ref().and_then(codex_plan).unwrap_or(Value::Null);
    crate::log::line(format!("native voice: service info (Claude plan: {}, Codex plan: {})", !claude.is_null(), !codex.is_null()));
    info(&tasks, claude, codex, spotify, &services)
}

#[cfg(test)]
mod plan_tests {
    use super::*;

    #[test]
    fn claude_and_codex_plan_numbers_as_okgroovy_gives_them() {
        let now = 1_800_000_000_000.0;
        let p = claude_plan(&json!({ "five_hour": { "used_percentage": 42.5, "resets_at": 1_800_003_600 }, "seven_day": { "used_percentage": 150, "resets_at": 1_800_100_000 } }), now).unwrap();
        assert_eq!(p, json!({ "fiveHourPercent": 42.5, "weekPercent": 100.0 }));
        assert!(claude_plan(&json!({ "five_hour": { "used_percentage": 300, "resets_at": 1 } }), now).is_none());
        // Milliseconds in disguise are no date.
        assert!(claude_plan(&json!({ "five_hour": { "used_percentage": 3, "resets_at": 1_800_003_600_000.0 } }), now).is_none());
        let c = codex_plan(&json!({ "rateLimits": { "primary": { "usedPercent": 12, "resetsAt": 5, "windowDurationMins": 300 }, "secondary": { "usedPercent": 70, "resetsAt": 9, "windowDurationMins": 10080 } } })).unwrap();
        assert_eq!(c, json!({ "fiveHourPercent": 12.0, "weekPercent": 70.0 }));
        assert!(codex_plan(&json!({})).is_none());
        note_hook(&json!({ "hook_event_name": "StatusLine", "rate_limits": { "five_hour": { "used_percentage": 1, "resets_at": 1_900_000_000 } } }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pills_are_found_and_changed_as_okgroovy_ts_does() {
        assert_eq!(find_pill("GitHub"), Some("integration_github"));
        assert_eq!(find_pill("codex"), Some("agent_codex"));
        assert_eq!(find_pill("verc"), Some("integration_vercel"));
        assert_eq!(find_pill("Cal com"), Some("integration_calcom"));
        assert_eq!(find_pill("zzz"), None);
        assert_eq!(sanitize("integration_github", &["integration_github".into(), "x".into()]), (DEFAULT_MAIN.into(), vec!["integration_github".to_string()]));
        let (text, changed) = pills(DEFAULT_MAIN, &[], &json!({ "action": "add", "names": ["GitHub", "nothing"] }));
        assert_eq!(changed, Some((DEFAULT_MAIN.to_string(), vec!["integration_github".to_string()])));
        assert!(text.contains("nothing: unknown pill") && text.contains("\"shown\":[\"GitHub\"]"));
        let (text, changed) = pills(DEFAULT_MAIN, &[], &json!({ "action": "remove", "names": ["Codex"] }));
        assert!(changed.is_some() && text.contains("\"done\":[\"Codex\"]"), "not shown: already done");
        let (text, changed) = pills(DEFAULT_MAIN, &["agent_codex".into()], &json!({ "action": "remove", "names": ["Claude Code"] }));
        assert!(text.contains("the main pill cannot be removed") && changed.is_none());
        let (_, changed) = pills(DEFAULT_MAIN, &["agent_codex".into()], &json!({ "action": "set_main", "names": ["Codex"] }));
        assert_eq!(changed, Some(("agent_codex".to_string(), vec![])));
        let (text, _) = pills(DEFAULT_MAIN, &[], &json!({ "action": "set_main", "names": ["Stripe"] }));
        assert!(text.contains("only workspace tools can"));
        assert!(pills(DEFAULT_MAIN, &[], &json!({})).0.contains("\"main\":\"Claude Code\""));
    }

    #[test]
    fn info_is_what_the_ai_reads() {
        let i: Value = serde_json::from_str(&info(&[json!({ "name": "Codex", "state": "running", "line": "" })], Value::Null, Value::Null, Value::Null, &[("GitHub".into(), vec![("Total stars".into(), "5".into())])])).unwrap();
        assert_eq!(i["sessions"][0]["doing"], Value::Null);
        assert_eq!(i["services"][0]["items"][0]["detail"], "5");
    }
}
