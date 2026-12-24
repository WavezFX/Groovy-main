// An agent's permission request outside the chat, native (Rust UI stage 4):
// the rules of island/hooks.ts's PermissionRequest, ported with its tests
// (tests/hooks.test.mjs). One card, one request: a second request goes back
// to the terminal at once; the card is acknowledged the moment it is up (the
// relay's 800 ms ack window, pipe.rs); it is withdrawn after 110 s (the relay
// answers within 108 s or not at all); the end of the turn that asked, or the
// question answered in the terminal, takes it down. Paused, or an agent the
// relay can't answer for: declined, so the terminal asks. Pure, no window:
// what to tell the relay comes back as `Effect`s.

use serde_json::Value;

use super::super::tasks::pill_of;

/// Agents whose requests get a card (island/agents.ts APPROVAL_AGENTS,
/// the relay's `takes_decisions`): anyone else's goes back to its terminal.
pub const APPROVAL_AGENTS: [&str; 3] = ["codex", "copilot", "muse"];

/// After this long (ms) the terminal has taken over and the card would be lying.
pub const TIMEOUT_MS: u64 = 110_000;

/// Clicks this soon (ms) after a card came up are ignored: it popped up under
/// a cursor that was busy with something else (views.ts CLICK_GUARD_MS).
pub const CLICK_GUARD_MS: u64 = 600;

/// Events after which a pending request of the same session is moot.
const TURN_OVER: [&str; 5] = ["Stop", "StopFailure", "UserPromptSubmit", "SessionEnd", "Interrupt"];

/// The fields that name what a tool call does, most specific first (hooks.ts APPROVAL_FIELDS).
const APPROVAL_FIELDS: [&str; 7] = ["command", "file_path", "notebook_path", "url", "query", "pattern", "prompt"];

#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub question: String,
    /// (label, description)
    pub options: Vec<(String, String)>,
    pub multi: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub request_id: String,
    pub session_id: String,
    /// The pill it belongs to (`integration_claude`, `agent_codex`…).
    pub pill_id: String,
    pub tool: String,
    /// What it authorises: "Bash · npm publish".
    pub command: String,
    pub questions: Option<Vec<Asked>>,
    /// When it came up (ms, the caller's clock).
    pub since: u64,
    /// The question on screen, the answers so far, the options ticked in a pick-several one.
    pub index: usize,
    pub answers: Vec<(String, Value)>,
    pub picked: Vec<usize>,
}

/// What the relay is told, and what the card does.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Ack(String),
    Decline(String),
    /// The card comes up (or changes).
    Show,
    /// The card goes.
    Drop,
    /// An answer: Allow / Deny ("allow" / "deny").
    Decide(String, &'static str),
    /// A question's answers, `{ question: label | [labels] }`.
    Answer(String, Value),
}

#[derive(Default, Debug)]
pub struct Approvals {
    pub pending: Option<Pending>,
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// "Bash · rm -rf build": the tool and the most specific thing it carries.
pub fn approval_target(tool: &str, input: &Value) -> String {
    for f in APPROVAL_FIELDS {
        if let Some(v) = input.get(f).and_then(Value::as_str) {
            if !v.trim().is_empty() {
                return format!("{tool} · {}", v.trim());
            }
        }
    }
    tool.to_string()
}

/// An AskUserQuestion's questions, if the card can offer all of them (hooks.ts askedQuestions).
pub fn asked_questions(tool: &str, input: &Value) -> Option<Vec<Asked>> {
    if tool != "AskUserQuestion" {
        return None;
    }
    let mut out = Vec::new();
    for raw in input.get("questions")?.as_array()? {
        let question = s(raw, "question");
        let options: Vec<(String, String)> = raw
            .get("options")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter(|o| !s(o, "label").is_empty()).map(|o| (s(o, "label"), s(o, "description"))).collect())
            .unwrap_or_default();
        // A question cut short by the relay would be answered under the wrong text.
        if question.is_empty() || question.ends_with('…') || options.len() < 2 {
            return None;
        }
        out.push(Asked { question, options, multi: raw.get("multiSelect").and_then(Value::as_bool) == Some(true) });
    }
    (!out.is_empty()).then_some(out)
}

/// The `groovy_agent` tag, if valid (agents.ts validateAgent; "claude" is reserved).
fn agent(payload: &Value) -> Option<String> {
    let a = s(payload, "groovy_agent");
    let ok = !a.is_empty() && a.len() <= 24 && a != "claude" && a.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    ok.then_some(a)
}

impl Approvals {
    /// One hook event at `now` (ms). `paused`: the tray's Pause is on.
    pub fn on_hook(&mut self, payload: &Value, paused: bool, now: u64) -> Vec<Effect> {
        let name = s(payload, "hook_event_name");
        let request_id = s(payload, "request_id");
        if name == "StatusLine" {
            return vec![];
        }
        if paused {
            // The relay would wait for an island that decided not to look: the terminal asks at once.
            return if request_id.is_empty() { vec![] } else { vec![Effect::Decline(request_id)] };
        }
        let session = s(payload, "session_id");
        let pill = if agent(payload).is_some() { pill_of(payload) } else if s(payload, "term_editor") == "cursor" { "agent_cursor".into() } else { "integration_claude".into() };
        let mut out = Vec::new();
        // The turn that asked is over (answered in the terminal, interrupted, a new prompt).
        if let Some(p) = &self.pending {
            if TURN_OVER.contains(&name.as_str()) && p.pill_id == pill && p.session_id == session {
                if !p.request_id.is_empty() {
                    out.push(Effect::Decline(p.request_id.clone()));
                }
                self.pending = None;
                out.push(Effect::Drop);
            }
        }
        match name.as_str() {
            // The question was answered in the terminal.
            "PostToolUse" if s(payload, "tool_name") == "AskUserQuestion" => {
                if self.pending.as_ref().is_some_and(|p| p.questions.is_some() && p.session_id == session) {
                    self.pending = None;
                    out.push(Effect::Drop);
                }
            }
            "PermissionRequest" => {
                let agent = agent(payload);
                if agent.as_deref().is_some_and(|a| !APPROVAL_AGENTS.contains(&a)) {
                    if !request_id.is_empty() {
                        out.push(Effect::Decline(request_id));
                    }
                    return out;
                }
                // One card, one request: a second one never quietly replaces the first.
                if self.pending.as_ref().is_some_and(|p| p.request_id != request_id) {
                    if !request_id.is_empty() {
                        out.push(Effect::Decline(request_id));
                    }
                    return out;
                }
                let tool = payload.get("tool_name").and_then(Value::as_str).unwrap_or("Tool").to_string();
                let input = payload.get("tool_input").cloned().unwrap_or(Value::Null);
                // Only Claude Code asks questions this way.
                let questions = if agent.is_some() { None } else { asked_questions(&tool, &input) };
                self.pending = Some(Pending {
                    request_id: request_id.clone(),
                    session_id: session,
                    pill_id: pill,
                    command: approval_target(&tool, &input),
                    tool,
                    questions,
                    since: now,
                    index: 0,
                    answers: Vec::new(),
                    picked: Vec::new(),
                });
                out.push(Effect::Show);
                // Up before the ack: the relay's short window closes in 800 ms.
                if !request_id.is_empty() {
                    out.push(Effect::Ack(request_id));
                }
            }
            _ => {}
        }
        out
    }

    /// When the card must be withdrawn (ms), if one is up.
    pub fn deadline(&self) -> Option<u64> {
        self.pending.as_ref().map(|p| p.since + TIMEOUT_MS)
    }

    /// The clock moved: an unanswered card goes after 110 s (nothing is said to the relay: it has given up).
    pub fn tick(&mut self, now: u64) -> Vec<Effect> {
        if self.deadline().is_some_and(|d| now >= d) {
            self.pending = None;
            return vec![Effect::Drop];
        }
        vec![]
    }

    /// Whether a click at `now` counts (not in the first moments after it came up).
    pub fn clickable(&self, now: u64) -> bool {
        self.pending.as_ref().is_some_and(|p| now >= p.since + CLICK_GUARD_MS)
    }

    /// Allow (true) or Deny.
    pub fn decide(&mut self, allow: bool) -> Vec<Effect> {
        let Some(p) = self.pending.take() else { return vec![] };
        vec![Effect::Decide(p.request_id, if allow { "allow" } else { "deny" }), Effect::Drop]
    }

    /// Answered on the phone (phone_link's decide or answer, which told the relay itself): the
    /// card goes and nothing is sent again.
    pub fn answered_elsewhere(&mut self, id: &str) -> Vec<Effect> {
        if self.pending.as_ref().is_none_or(|p| p.request_id != id) {
            return vec![];
        }
        self.pending = None;
        vec![Effect::Drop]
    }

    /// "Answer in terminal": released without a decision.
    pub fn terminal(&mut self) -> Vec<Effect> {
        let Some(p) = self.pending.take() else { return vec![] };
        vec![Effect::Decline(p.request_id), Effect::Drop]
    }

    /// An option of the question on screen: picked (one) or ticked (several).
    pub fn pick(&mut self, option: usize) -> Vec<Effect> {
        let Some(p) = self.pending.as_mut() else { return vec![] };
        let Some(q) = p.questions.as_ref().and_then(|qs| qs.get(p.index)).cloned() else { return vec![] };
        let Some((label, _)) = q.options.get(option) else { return vec![] };
        if q.multi {
            if let Some(i) = p.picked.iter().position(|x| *x == option) {
                p.picked.remove(i);
            } else {
                p.picked.push(option);
            }
            return vec![Effect::Show];
        }
        let label = Value::String(label.clone());
        self.next(q.question, label)
    }

    /// "Done" on a pick-several question (nothing ticked: nothing happens).
    pub fn done(&mut self) -> Vec<Effect> {
        let Some(p) = self.pending.as_mut() else { return vec![] };
        let Some(q) = p.questions.as_ref().and_then(|qs| qs.get(p.index)).cloned() else { return vec![] };
        if !q.multi || p.picked.is_empty() {
            return vec![];
        }
        let mut picked = p.picked.clone();
        picked.sort_unstable();
        let labels = Value::Array(picked.iter().filter_map(|i| q.options.get(*i)).map(|o| Value::String(o.0.clone())).collect());
        self.next(q.question, labels)
    }

    fn next(&mut self, question: String, answer: Value) -> Vec<Effect> {
        let Some(p) = self.pending.as_mut() else { return vec![] };
        p.answers.push((question, answer));
        p.picked.clear();
        p.index += 1;
        let total = p.questions.as_ref().map_or(0, Vec::len);
        if p.index < total {
            return vec![Effect::Show];
        }
        let p = self.pending.take().unwrap();
        let map: serde_json::Map<String, Value> = p.answers.into_iter().collect();
        vec![Effect::Answer(p.request_id, Value::Object(map)), Effect::Drop]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ask(a: &mut Approvals, id: &str, extra: Value, now: u64) -> Vec<Effect> {
        let mut p = json!({ "hook_event_name": "PermissionRequest", "request_id": id, "session_id": "s1", "cwd": "C:\\Users\\me\\proj",
            "tool_name": "Write", "tool_input": { "file_path": "C:\\Users\\me\\proj\\.env" } });
        for (k, v) in extra.as_object().cloned().unwrap_or_default() {
            p[k] = v;
        }
        a.on_hook(&p, false, now)
    }

    #[test]
    fn a_paused_island_hands_a_permission_request_straight_back_to_the_terminal() {
        let mut a = Approvals::default();
        let e = a.on_hook(&json!({ "hook_event_name": "PermissionRequest", "request_id": "r1", "tool_name": "Bash" }), true, 0);
        assert_eq!(e, [Effect::Decline("r1".into())]);
        assert!(a.pending.is_none());
    }

    #[test]
    fn a_permission_request_puts_the_card_up_says_exactly_what_it_authorises_and_acknowledges() {
        let mut a = Approvals::default();
        assert_eq!(ask(&mut a, "r1", json!({}), 5), [Effect::Show, Effect::Ack("r1".into())]);
        let p = a.pending.as_ref().unwrap();
        assert_eq!((p.request_id.as_str(), p.session_id.as_str(), p.pill_id.as_str()), ("r1", "s1", "integration_claude"));
        assert_eq!(p.command, "Write · C:\\Users\\me\\proj\\.env");
        assert_eq!(p.questions, None);
    }

    #[test]
    fn the_card_names_the_most_specific_thing_the_tool_carries() {
        assert_eq!(approval_target("Bash", &json!({ "command": "rm -rf build", "file_path": "x" })), "Bash · rm -rf build");
        assert_eq!(approval_target("WebFetch", &json!({ "url": "https://example.com" })), "WebFetch · https://example.com");
        assert_eq!(approval_target("Task", &json!({ "prompt": "do it" })), "Task · do it");
        assert_eq!(approval_target("Odd", &json!({ "command": "   ", "count": 3 })), "Odd");
        let mut a = Approvals::default();
        a.on_hook(&json!({ "hook_event_name": "PermissionRequest", "request_id": "r1" }), false, 0);
        assert_eq!(a.pending.unwrap().command, "Tool");
    }

    #[test]
    fn an_agents_permission_request_is_declined_unless_the_relay_can_answer_for_it() {
        for agent in ["gemini", "antigravity", "cursor", "opencode", "amp", "hermes", "my-tool"] {
            let mut a = Approvals::default();
            assert_eq!(ask(&mut a, "r1", json!({ "groovy_agent": agent }), 0), [Effect::Decline("r1".into())], "{agent}");
            assert!(a.pending.is_none());
        }
        for agent in ["codex", "copilot", "muse"] {
            let mut a = Approvals::default();
            let e = ask(&mut a, "r1", json!({ "groovy_agent": agent, "tool_name": "Bash", "tool_input": { "command": "npm publish" } }), 0);
            assert_eq!(e, [Effect::Show, Effect::Ack("r1".into())], "{agent}");
            let p = a.pending.unwrap();
            assert_eq!((p.pill_id, p.command), (format!("agent_{agent}"), "Bash · npm publish".to_string()));
        }
    }

    #[test]
    fn a_request_from_claude_code_in_cursors_terminal_goes_on_the_cursor_pill() {
        let mut a = Approvals::default();
        ask(&mut a, "r1", json!({ "term_editor": "cursor" }), 0);
        assert_eq!(a.pending.unwrap().pill_id, "agent_cursor");
    }

    #[test]
    fn only_claude_codes_questions_become_a_question_card() {
        let q = json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": [{ "question": "Which?", "options": [{ "label": "A" }, { "label": "B" }] }] } });
        let mut a = Approvals::default();
        ask(&mut a, "r1", q.clone(), 0);
        assert_eq!(a.pending.as_ref().unwrap().questions.as_ref().unwrap()[0].options.len(), 2);
        let mut b = Approvals::default();
        let mut codex = q;
        codex["groovy_agent"] = json!("codex");
        ask(&mut b, "r1", codex, 0);
        assert_eq!(b.pending.unwrap().questions, None);
        // Cut short by the relay, or one option: left to the terminal.
        assert_eq!(asked_questions("AskUserQuestion", &json!({ "questions": [{ "question": "Which…", "options": [{ "label": "A" }, { "label": "B" }] }] })), None);
        assert_eq!(asked_questions("AskUserQuestion", &json!({ "questions": [{ "question": "Which?", "options": [{ "label": "A" }] }] })), None);
    }

    #[test]
    fn a_second_request_never_replaces_the_card_it_goes_back_to_the_terminal() {
        let mut a = Approvals::default();
        ask(&mut a, "r1", json!({}), 0);
        assert_eq!(ask(&mut a, "r2", json!({ "tool_name": "Bash", "tool_input": { "command": "ls" } }), 1), [Effect::Decline("r2".into())]);
        assert_eq!(a.pending.as_ref().unwrap().request_id, "r1");
        assert_eq!(a.pending.as_ref().unwrap().tool, "Write");
    }

    #[test]
    fn a_request_answered_on_the_phone_takes_the_card_down_without_answering_again() {
        let mut a = Approvals::default();
        ask(&mut a, "r1", json!({ "tool_name": "Bash", "tool_input": { "command": "ls" } }), 0);
        assert_eq!(a.answered_elsewhere("other"), vec![], "not this card");
        assert_eq!(a.answered_elsewhere("r1"), vec![Effect::Drop]);
        assert!(a.pending.is_none());
        assert_eq!(a.answered_elsewhere("r1"), vec![]);
    }

    #[test]
    fn the_same_request_arriving_twice_is_acknowledged_again_not_declined() {
        let mut a = Approvals::default();
        ask(&mut a, "r1", json!({}), 0);
        assert_eq!(ask(&mut a, "r1", json!({}), 1), [Effect::Show, Effect::Ack("r1".into())]);
    }

    #[test]
    fn the_end_of_the_turn_takes_a_waiting_card_down_and_releases_the_relay() {
        for end in TURN_OVER {
            let mut a = Approvals::default();
            ask(&mut a, "r1", json!({ "groovy_agent": "codex" }), 0);
            // Another session's turn ending changes nothing.
            assert_eq!(a.on_hook(&json!({ "hook_event_name": end, "session_id": "other", "groovy_agent": "codex" }), false, 1), []);
            assert!(a.pending.is_some(), "{end}");
            let e = a.on_hook(&json!({ "hook_event_name": end, "session_id": "s1", "groovy_agent": "codex" }), false, 2);
            assert_eq!(e, [Effect::Decline("r1".into()), Effect::Drop], "{end}");
            assert!(a.pending.is_none());
        }
    }

    #[test]
    fn a_question_answered_in_the_terminal_takes_the_card_down() {
        let mut a = Approvals::default();
        ask(&mut a, "r1", json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": [{ "question": "Which?", "options": [{ "label": "A" }, { "label": "B" }] }] } }), 0);
        let e = a.on_hook(&json!({ "hook_event_name": "PostToolUse", "tool_name": "AskUserQuestion", "session_id": "s1" }), false, 1);
        assert_eq!(e, [Effect::Drop]);
        assert!(a.pending.is_none());
    }

    #[test]
    fn an_unanswered_card_is_withdrawn_after_110_s() {
        let mut a = Approvals::default();
        ask(&mut a, "r1", json!({}), 1_000);
        assert_eq!(a.deadline(), Some(111_000));
        assert_eq!(a.tick(110_999), []);
        assert!(a.pending.is_some());
        assert_eq!(a.tick(111_000), [Effect::Drop]);
        assert!(a.pending.is_none());
    }

    #[test]
    fn a_card_answered_in_time_leaves_nothing_for_the_timer_to_undo() {
        let mut a = Approvals::default();
        ask(&mut a, "r1", json!({}), 0);
        assert!(!a.clickable(599), "a click in its first moments is ignored");
        assert!(a.clickable(600));
        assert_eq!(a.decide(true), [Effect::Decide("r1".into(), "allow"), Effect::Drop]);
        assert_eq!(a.tick(110_000), []);
        assert_eq!(a.decide(false), []);
        ask(&mut a, "r2", json!({}), 0);
        assert_eq!(a.terminal(), [Effect::Decline("r2".into()), Effect::Drop]);
    }

    #[test]
    fn questions_are_answered_one_after_another_one_or_several_options_each() {
        let mut a = Approvals::default();
        ask(&mut a, "r1", json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": [
            { "question": "Which?", "options": [{ "label": "A" }, { "label": "B" }] },
            { "question": "And?", "multiSelect": true, "options": [{ "label": "X" }, { "label": "Y" }, { "label": "Z" }] }] } }), 0);
        assert_eq!(a.pick(1), [Effect::Show]);
        assert_eq!(a.pending.as_ref().unwrap().index, 1);
        assert_eq!(a.done(), [], "nothing ticked yet");
        a.pick(2);
        a.pick(0);
        a.pick(2);
        a.pick(2);
        assert_eq!(a.pending.as_ref().unwrap().picked, [0, 2]);
        let e = a.done();
        assert_eq!(e, [Effect::Answer("r1".into(), json!({ "Which?": "B", "And?": ["X", "Z"] })), Effect::Drop]);
        assert!(a.pending.is_none());
    }
}
