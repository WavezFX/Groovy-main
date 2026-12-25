// The task minis on the native pill: one little Groovy per agent at work,
// worked out from the agents' hook events (pipe.rs's "hook"), as the web
// island's tasks are (island/hooks.ts routes each event to its agent's pill).
// Only the state each mini shows is kept here; the events themselves wait in
// island_sleep's queue for the web island, which builds its full task list
// from them when it opens. Pure, no window.

// Only the Windows window uses it; elsewhere only the tests do.
#![cfg_attr(not(windows), allow(dead_code))]

use serde_json::Value;

use super::draw::Rgba;

/// After it finished, a mini stays this long (s), then goes (idle).
pub const DONE_FOR_S: f64 = 60.0;
/// A task with no news for this long (s) is dropped (a crashed session).
pub const STALE_S: f64 = 30.0 * 60.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    /// The pill it belongs to (src/core/pills.ts ids).
    pub id: String,
    pub state: &'static str,
    pub color: Rgba,
    /// When its state last changed (s).
    pub since: f64,
    /// Its session and folder (Open terminal: lib.rs's open_session), as the last event said.
    pub session: String,
    pub cwd: String,
    /// What the task card says: the agent's message, the tool it runs, its last answer.
    pub line: String,
}

/// What an event says for the task card (the web task card's latest line): a notification's
/// message, the tool being run, a failure's error, the last answer when it stopped.
pub fn line_of(payload: &Value) -> Option<String> {
    let s = |k: &str| payload.get(k).and_then(Value::as_str).filter(|x| !x.trim().is_empty()).map(str::to_string);
    let event = payload.get("hook_event_name").and_then(Value::as_str).unwrap_or_default();
    let tool = || {
        let name = s("tool_name")?;
        let input = payload.get("tool_input");
        let detail = ["command", "file_path", "pattern", "url", "description"].iter().find_map(|k| input.and_then(|i| i.get(*k)).and_then(Value::as_str).map(str::to_string));
        Some(match detail {
            Some(d) => format!("{name}: {d}"),
            None => name,
        })
    };
    let line = match event {
        "Notification" => s("message"),
        "PreToolUse" | "PostToolUse" => tool(),
        "PostToolUseFailure" => s("error").or_else(tool),
        "Stop" | "SubagentStop" => s("last_assistant_message"),
        "UserPromptSubmit" => s("prompt"),
        _ => None,
    }?;
    // One short line: the card shows two lines at most.
    let one: String = line.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(if one.chars().count() > 160 { format!("{}…", one.chars().take(159).collect::<String>()) } else { one })
}

#[derive(Default, Debug)]
pub struct Tasks {
    pub items: Vec<Task>,
}

/// The pill an event belongs to: `groovy_agent` (a valid tag), Cursor's
/// terminal, else Claude Code.
pub fn pill_of(payload: &Value) -> String {
    let agent = payload.get("groovy_agent").and_then(Value::as_str).unwrap_or_default();
    let valid = !agent.is_empty() && agent.len() <= 24 && agent.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if valid {
        return format!("agent_{agent}");
    }
    if payload.get("term_editor").and_then(Value::as_str) == Some("cursor") {
        return "agent_cursor".into();
    }
    "integration_claude".into()
}

/// The pill's colour (src/core/pills.ts PILL_CATALOG).
pub fn color_of(id: &str) -> Rgba {
    let hex = match id {
        "agent_cursor" => "#C0C4CC",
        "agent_antigravity" => "#E879F9",
        "agent_codex" => "#2DD4BF",
        "agent_gemini" => "#8AB4F8",
        "agent_copilot" => "#818CF8",
        "agent_muse" => "#38BDF8",
        "agent_opencode" => "#4ADE80",
        "agent_amp" => "#F59E0B",
        "agent_hermes" => "#C084FC",
        _ => "#F5F6F8",
    };
    super::draw::hex(hex).unwrap_or(Rgba(1.0, 1.0, 1.0, 1.0))
}

/// What a hook event means for its mini: Some(state), or None to remove it.
/// Unknown events change nothing (Err).
pub fn state_of(event: &str) -> Result<Option<&'static str>, ()> {
    match event {
        "UserPromptSubmit" | "PreToolUse" | "PostToolUse" | "SubagentStart" | "SubagentStop" | "PreCompact" => Ok(Some("working")),
        "PermissionRequest" => Ok(Some("approval")),
        "Notification" => Ok(Some("question")),
        "PostToolUseFailure" => Ok(Some("error")),
        "Stop" => Ok(Some("finished")),
        "SessionEnd" => Ok(None),
        _ => Err(()),
    }
}

/// Whether a hook event asks for the user (the web island opens for it).
pub fn asks_for_user(event: &str) -> bool {
    matches!(event, "PermissionRequest" | "Notification")
}

impl Tasks {
    /// One hook event at `now` (s). True when what the pill shows changed.
    pub fn on_hook(&mut self, payload: &Value, now: f64) -> bool {
        let event = payload.get("hook_event_name").and_then(Value::as_str).unwrap_or_default();
        let Ok(state) = state_of(event) else { return false };
        let id = pill_of(payload);
        let at = self.items.iter().position(|t| t.id == id);
        let field = |k: &str| payload.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        if let (Some(_), Some(i)) = (state, at) {
            let t = &mut self.items[i];
            for (slot, k) in [(&mut t.session, "session_id"), (&mut t.cwd, "cwd")] {
                let v = field(k);
                if !v.is_empty() {
                    *slot = v;
                }
            }
            if let Some(l) = line_of(payload) {
                t.line = l;
            }
        }
        match (state, at) {
            (None, Some(i)) => {
                self.items.remove(i);
                true
            }
            (None, None) => false,
            (Some(s), Some(i)) => {
                let changed = self.items[i].state != s;
                self.items[i].state = s;
                self.items[i].since = now;
                changed
            }
            (Some(s), None) => {
                self.items.push(Task { color: color_of(&id), id, state: s, since: now, session: field("session_id"), cwd: field("cwd"), line: line_of(payload).unwrap_or_default() });
                true
            }
        }
    }

    /// Drops finished tasks after DONE_FOR_S and silent ones after STALE_S. True when any went.
    pub fn prune(&mut self, now: f64) -> bool {
        let n = self.items.len();
        self.items.retain(|t| now - t.since < if t.state == "finished" { DONE_FOR_S } else { STALE_S });
        n != self.items.len()
    }

    /// Most urgent first (needs you, then errors, then the rest), as the web island orders them.
    pub fn ordered(&self) -> Vec<&Task> {
        let rank = |t: &Task| match t.state {
            "approval" | "question" => 0,
            "error" => 1,
            _ => 2,
        };
        let mut v: Vec<&Task> = self.items.iter().collect();
        v.sort_by_key(|t| rank(t));
        v
    }

    /// When the next prune is due (s), if any task can expire.
    pub fn next_expiry(&self) -> Option<f64> {
        self.items.iter().map(|t| t.since + if t.state == "finished" { DONE_FOR_S } else { STALE_S }).reduce(f64::min)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn hook_events_drive_one_mini_per_agent() {
        let mut t = Tasks::default();
        assert!(t.on_hook(&json!({ "hook_event_name": "UserPromptSubmit" }), 0.0));
        assert!(!t.on_hook(&json!({ "hook_event_name": "PreToolUse" }), 1.0), "still working: nothing new to draw");
        assert!(t.on_hook(&json!({ "hook_event_name": "PreToolUse", "groovy_agent": "codex" }), 2.0));
        assert_eq!(t.items.len(), 2);
        assert_eq!(t.items[1].id, "agent_codex");
        assert!(t.on_hook(&json!({ "hook_event_name": "PermissionRequest", "groovy_agent": "codex" }), 3.0));
        assert_eq!(t.ordered()[0].id, "agent_codex", "needs you comes first");
        assert!(!t.on_hook(&json!({ "hook_event_name": "StatusLine" }), 4.0), "the status line changes no mini");
        assert!(!t.on_hook(&json!({ "hook_event_name": "PreToolUse", "groovy_agent": "Bad Tag!" }), 4.0), "an invalid tag is Claude Code's");
        assert!(t.on_hook(&json!({ "hook_event_name": "SessionEnd", "groovy_agent": "codex" }), 5.0));
        assert_eq!(t.items.len(), 1);
    }

    #[test]
    fn finished_minis_go_after_a_minute() {
        let mut t = Tasks::default();
        t.on_hook(&json!({ "hook_event_name": "Stop" }), 10.0);
        assert_eq!(t.items[0].state, "finished");
        assert_eq!(t.next_expiry(), Some(10.0 + DONE_FOR_S));
        assert!(!t.prune(30.0));
        assert!(t.prune(10.0 + DONE_FOR_S));
        assert!(t.items.is_empty());
        assert_eq!(t.next_expiry(), None);
    }

    #[test]
    fn only_requests_open_the_web_island() {
        assert!(asks_for_user("PermissionRequest") && asks_for_user("Notification"));
        for e in ["PreToolUse", "PostToolUse", "Stop", "StatusLine", "UserPromptSubmit", "SessionEnd"] {
            assert!(!asks_for_user(e), "{e}");
        }
    }

    #[test]
    fn a_task_keeps_what_its_card_shows() {
        let mut t = Tasks::default();
        t.on_hook(&json!({ "hook_event_name": "PreToolUse", "session_id": "s1", "cwd": "C:\\me\\groovy", "tool_name": "Bash", "tool_input": { "command": "npm   test" } }), 1.0);
        let task = &t.items[0];
        assert_eq!((task.session.as_str(), task.cwd.as_str(), task.line.as_str()), ("s1", "C:\\me\\groovy", "Bash: npm test"));
        t.on_hook(&json!({ "hook_event_name": "Notification", "message": "Claude needs your input" }), 2.0);
        assert_eq!(t.items[0].state, "question");
        assert_eq!(t.items[0].line, "Claude needs your input");
        assert_eq!(t.items[0].session, "s1", "kept when the event doesn't say");
        let long = "x".repeat(300);
        assert_eq!(line_of(&json!({ "hook_event_name": "Stop", "last_assistant_message": long })).unwrap().chars().count(), 160);
        assert_eq!(line_of(&json!({ "hook_event_name": "SessionStart" })), None);
    }
}
