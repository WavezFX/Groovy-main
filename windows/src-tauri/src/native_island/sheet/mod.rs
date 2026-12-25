// Rust UI stage 4, the rest: what asks for the user outside the chat, native.
// An agent's permission request or question (approval.rs: hooks.ts's rules),
// a notice with its button (flow/live.rs's notices), the drop panel and what
// follows a drop. Each is a sheet (view.rs) in a small window under the pill
// (win.rs), made when it is needed and destroyed when it goes: nothing runs
// at rest. They use the same Rust state as the web island: pipe.rs's pending
// requests (ack, decline, answer), live.rs's notices and their actions,
// files.rs's inbox. The web island stays the fallback (the setting off), and
// takes over a waiting card if it opens (`hand_to_web`).

#[cfg_attr(not(windows), allow(dead_code))]
pub mod approval;
#[cfg(windows)]
pub mod dropwin;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod view;
#[cfg(windows)]
pub mod win;

#[cfg(windows)]
pub use os::{answered_elsewhere, ask, close_for_web, hand_to_web, notice, reopen, start};
#[cfg(all(windows, feature = "ci"))]
pub use os::ci_demo;

#[cfg(windows)]
mod os {
    use std::collections::HashMap;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use serde_json::{json, Value};
    use tauri::{AppHandle, Listener, Manager};

    use super::approval::{Approvals, Effect};
    use super::dropwin::{self, DropEvent};
    use super::view::{self, Act, Kind, Sheet};
    use super::win::{self, Config, Input};
    use crate::native_island::home::paint::{accent, Backdrop, Look};

    static APP: OnceLock<AppHandle> = OnceLock::new();
    static CLOCK: OnceLock<Instant> = OnceLock::new();
    /// The request on the card, and the hook payload it came in (handed to the web island if it opens).
    static APPROVALS: Mutex<Approvals> = Mutex::new(Approvals { pending: None });
    static ASKED: Mutex<Option<Value>> = Mutex::new(None);
    /// Folded with Esc: the card waits, the pill's click brings it back.
    static FOLDED: Mutex<bool> = Mutex::new(false);
    /// The notice on show: its id and seconds; a generation for its timer.
    static NOTICE: Mutex<Option<(u64, u64, String)>> = Mutex::new(None);
    static NOTICE_GEN: AtomicU64 = AtomicU64::new(0);
    /// The drop panel: files over it (true) or just left (false); the dropped file (name, path).
    static OVER: Mutex<Option<bool>> = Mutex::new(None);
    static DROPPED: Mutex<Option<(String, String)>> = Mutex::new(None);
    /// The sheet window that takes dropped files too.
    static DROP_ON: Mutex<Option<isize>> = Mutex::new(None);

    fn now_ms() -> u64 {
        CLOCK.get_or_init(Instant::now).elapsed().as_millis() as u64
    }

    fn app() -> Option<&'static AppHandle> {
        APP.get()
    }

    fn settings(app: &AppHandle) -> crate::settings::Settings {
        app.state::<crate::Shared>().settings.lock().unwrap().clone()
    }

    fn look(s: &crate::settings::Settings) -> Look {
        Look { blur: false, backdrop: Backdrop::parse(&s.island_backdrop), accent: accent(&s.groovy_look), palette: crate::native_island::draw::palette(&s.groovy_look) }
    }

    /// Under the pill, or over it when the pill sits in the lower half of its screen. Physical px.
    fn place(app: &AppHandle, sheet: &Sheet, scale: f32) -> Option<(i32, i32)> {
        let (centre, area, _) = crate::island::native_spot(app)?;
        let rtl = crate::i18n::current() == "ar";
        let (w, h) = ((view::W * scale) as f64, (win::height_of(sheet, scale, rtl) * scale) as f64);
        let pill_h = crate::native_island::draw::PILL_H as f64 * scale as f64;
        let gap = 6.0 * scale as f64;
        let x = (centre.0 - w / 2.0).clamp(area.0, (area.0 + area.2 - w).max(area.0));
        let low = centre.1 > area.1 + area.3 / 2.0;
        let y = if low { centre.1 - pill_h / 2.0 - gap - h } else { centre.1 + pill_h / 2.0 + gap };
        let y = y.clamp(area.1, (area.1 + area.3 - h).max(area.1));
        Some((x.round() as i32, y.round() as i32))
    }

    /// Shows `sheet` under the pill. Main thread.
    fn show(app: &AppHandle, sheet: Sheet) -> bool {
        let Some((_, _, scale)) = crate::island::native_spot(app) else { return false };
        let scale = scale as f32;
        let Some(pos) = place(app, &sheet, scale) else { return false };
        let s = settings(app);
        let handle = app.clone();
        let kind = sheet.kind;
        let cfg = Config { scale, rtl: crate::i18n::current() == "ar", look: look(&s), style: s.island_style.clone(), on_input: Rc::new(move |i| on_input(&handle, i)) };
        let was = win::kind();
        if !win::show(cfg, sheet, pos) {
            return false;
        }
        // The drop panel takes files too: the drag goes on over it (once per window).
        if matches!(kind, Kind::Drop) {
            if let Some(h) = win::hwnd() {
                let mut on = DROP_ON.lock().unwrap();
                if *on != Some(h.0 as isize) && dropwin::register(h, on_drop) {
                    *on = Some(h.0 as isize);
                }
            }
        }
        if was != Some(kind) {
            crate::log::line(format!("native sheet: {} shown ({} native frames)", name(kind), win::frames()));
        }
        true
    }

    fn name(k: Kind) -> &'static str {
        match k {
            Kind::Approval => "approval",
            Kind::Question => "question",
            Kind::Notice => "notice",
            Kind::Drop => "drop panel",
            Kind::Uploading => "upload",
            Kind::Choose => "dropped file",
        }
    }

    fn close_sheet(why: &str) {
        if let Some(k) = win::kind() {
            let frames = win::frames();
            win::close();
            *DROP_ON.lock().unwrap() = None;
            crate::log::line(format!("native sheet: {} closed ({why}, {frames} frames drawn)", name(k)));
        }
    }

    /// The request the sound and the phones' copy were last made for (a card that changes, a
    /// question's next page, is not a new one).
    static ANNOUNCED: Mutex<Option<String>> = Mutex::new(None);

    /// A card came up: its sound (hooks.ts's Sound.play(view)) and its copy for the phones
    /// (phone-link.ts: an approval to every phone, a question to those that can answer), once.
    fn announce(app: &AppHandle) {
        let Some(p) = APPROVALS.lock().unwrap().pending.clone() else { return };
        let mut last = ANNOUNCED.lock().unwrap();
        if last.as_deref() == Some(p.request_id.as_str()) {
            return;
        }
        *last = Some(p.request_id.clone());
        drop(last);
        crate::native_island::sound::play(app, if p.questions.is_some() { "question" } else { "approval" });
        match &p.questions {
            None => {
                // phone-link.ts's bareCommand: the tool is sent apart.
                let prefix = format!("{} · ", p.tool);
                let command = p.command.strip_prefix(&prefix).unwrap_or(&p.command).to_string();
                let a = crate::phone_link::hub::ApprovalIn { request_id: p.request_id, session_id: p.session_id, pill_id: p.pill_id, tool: p.tool, command };
                crate::phone_link::publish_approval_native(app, Some(a));
            }
            Some(qs) => {
                let questions = qs
                    .iter()
                    .map(|q| crate::phone_link::hub::QuestionItemIn {
                        question: q.question.clone(),
                        options: q.options.iter().map(|(label, description)| crate::phone_link::hub::OptionIn { label: label.clone(), description: description.clone() }).collect(),
                        multi_select: q.multi,
                    })
                    .collect();
                let q = crate::phone_link::hub::QuestionIn { request_id: p.request_id, session_id: p.session_id, pill_id: p.pill_id, questions };
                crate::phone_link::publish_question_native(app, Some(q));
            }
        }
        crate::log::line("native sheet: the card's sound and its copy for the phones".to_string());
    }

    /// The card went: the phones' copy is taken back.
    fn unannounce(app: &AppHandle) {
        if ANNOUNCED.lock().unwrap().take().is_some() {
            crate::phone_link::publish_approval_native(app, None);
            crate::phone_link::publish_question_native(app, None);
        }
    }

    /// The phone answered (phone_link's decide / answer): the card it answered goes.
    pub fn answered_elsewhere(app: &AppHandle, id: &str) {
        let (app, id) = (app.clone(), id.to_string());
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            let effects = APPROVALS.lock().unwrap().answered_elsewhere(&id);
            if !effects.is_empty() {
                crate::log::line("native sheet: answered on the phone".to_string());
            }
            apply(&a, effects);
        });
    }

    /// Something else takes the place (the web island opens): every sheet goes.
    pub fn close_for_web() {
        close_sheet("the web island opens");
        *OVER.lock().unwrap() = None;
    }

    pub fn start(app: &AppHandle) {
        let _ = APP.set(app.clone());
        now_ms();
        let handle = app.clone();
        app.listen_any("hook", move |event| {
            let Ok(payload) = serde_json::from_str::<Value>(event.payload()) else { return };
            let h = handle.clone();
            let _ = handle.run_on_main_thread(move || on_hook(&h, payload));
        });
        if let Some(h) = crate::native_island::win::hwnd() {
            if dropwin::register(h, on_drop) {
                crate::log::line("native island: files can be dropped on the pill".to_string());
            }
        }
    }

    // ── Approvals ────────────────────────────────────────────────────────────

    fn on_hook(app: &AppHandle, payload: Value) {
        // The web island is open: its hooks.ts has the event (and the card).
        if crate::native_island::web_open() {
            return;
        }
        let paused = crate::integrations::PAUSED.load(Ordering::Relaxed);
        let request = payload.get("hook_event_name").and_then(Value::as_str) == Some("PermissionRequest");
        let effects = APPROVALS.lock().unwrap().on_hook(&payload, paused, now_ms());
        if request && effects.contains(&Effect::Show) {
            *ASKED.lock().unwrap() = Some(payload);
            *FOLDED.lock().unwrap() = false;
        }
        apply(app, effects);
    }

    fn folder(payload: &Value) -> String {
        let cwd = payload.get("cwd").and_then(Value::as_str).unwrap_or_default().trim_end_matches(['\\', '/']);
        cwd.rsplit(['\\', '/']).next().unwrap_or_default().to_string()
    }

    fn approval_sheet() -> Option<Sheet> {
        let a = APPROVALS.lock().unwrap();
        let p = a.pending.as_ref()?;
        let asked = ASKED.lock().unwrap();
        let name = view::agent_name(&p.pill_id, &asked.as_ref().map(folder).unwrap_or_default());
        Some(view::approval(p, &name))
    }

    /// The card's pill mini goes back to work once it is answered or withdrawn (as State.endApproval).
    fn back_to_work(app: &AppHandle) {
        let Some(asked) = ASKED.lock().unwrap().take() else { return };
        let mut ev = json!({ "hook_event_name": "PostToolUse", "session_id": asked.get("session_id").cloned().unwrap_or(Value::Null) });
        for k in ["groovy_agent", "term_editor", "cwd"] {
            if let Some(v) = asked.get(k) {
                ev[k] = v.clone();
            }
        }
        if crate::native_island::win::hook(&ev) {
            crate::native_island::replace(app);
        }
    }

    fn apply(app: &AppHandle, effects: Vec<Effect>) {
        for e in effects {
            match e {
                Effect::Ack(id) => crate::pipe::acknowledge(app, &id),
                Effect::Decline(id) => {
                    crate::recap::forget_request(app, &id);
                    crate::pipe::decline(app, &id);
                }
                Effect::Decide(id, d) => {
                    crate::recap::record_decision(app, &id, d);
                    crate::pipe::answer(app, &id, d);
                }
                Effect::Answer(id, answers) => {
                    crate::recap::forget_request(app, &id);
                    let map: HashMap<String, Value> = answers.as_object().map(|m| m.clone().into_iter().collect()).unwrap_or_default();
                    crate::pipe::answer_question(app, &id, &map);
                }
                Effect::Show => {
                    let Some(sheet) = approval_sheet() else { continue };
                    if *FOLDED.lock().unwrap() {
                        continue;
                    }
                    // The card comes up over whatever was there: a notice waits for the web island, the drop panel goes.
                    if matches!(win::kind(), Some(Kind::Notice)) {
                        end_notice(app, false);
                    }
                    crate::native_island::home::close();
                    if !show(app, sheet) {
                        // No window: the terminal asks, at once.
                        let effects = APPROVALS.lock().unwrap().terminal();
                        apply(app, effects);
                        continue;
                    }
                    arm_timeout(app);
                    announce(app);
                }
                Effect::Drop => {
                    unannounce(app);
                    if matches!(win::kind(), Some(Kind::Approval | Kind::Question)) {
                        close_sheet("answered or withdrawn");
                    }
                    *FOLDED.lock().unwrap() = false;
                    back_to_work(app);
                }
            }
        }
    }

    /// The 110 s withdrawal: one sleeping thread per card, which does nothing if it was answered.
    fn arm_timeout(app: &AppHandle) {
        let Some(deadline) = APPROVALS.lock().unwrap().deadline() else { return };
        let app = app.clone();
        let _ = std::thread::Builder::new().name("groovy-approval-timeout".into()).spawn(move || {
            std::thread::sleep(Duration::from_millis(deadline.saturating_sub(now_ms())));
            let a = app.clone();
            let _ = app.run_on_main_thread(move || {
                let effects = APPROVALS.lock().unwrap().tick(now_ms());
                if !effects.is_empty() {
                    crate::log::line("native sheet: the card was withdrawn after 110 s (the terminal has it)".to_string());
                }
                apply(&a, effects);
            });
        });
    }

    /// The pill was clicked: a card folded away comes back (true), else the usual opening.
    pub fn reopen(app: &AppHandle) -> bool {
        // A card on show stays as it is (the home would cover the pill it hangs from).
        if matches!(win::kind(), Some(Kind::Approval | Kind::Question)) {
            return true;
        }
        if !*FOLDED.lock().unwrap() {
            return false;
        }
        *FOLDED.lock().unwrap() = false;
        approval_sheet().is_some_and(|s| show(app, s))
    }

    /// The web island opens: a waiting card goes with it, unacknowledged again
    /// (pipe.rs takes one ack) and with the time it has left; the native card goes.
    pub fn hand_to_web() -> Option<String> {
        let left = {
            let mut a = APPROVALS.lock().unwrap();
            let d = a.deadline()?;
            a.pending = None;
            d.saturating_sub(now_ms())
        };
        *FOLDED.lock().unwrap() = false;
        let mut payload = ASKED.lock().unwrap().take()?;
        payload["groovy_native_handoff"] = json!(true);
        payload["groovy_wait_ms"] = json!(left);
        crate::log::line(format!("native sheet: the waiting card goes to the web island ({} s left)", left / 1000));
        Some(payload.to_string())
    }

    // ── Notices ──────────────────────────────────────────────────────────────

    /// A notice with a button (`island-notice` with an action): the sheet, for its
    /// seconds, longer while the cursor is on it. False: the pill shows it as before.
    pub fn notice(app: &AppHandle, n: &Value, raw: &str) -> bool {
        let text = n.get("text").and_then(Value::as_str).unwrap_or_default();
        let action = n.get("action").and_then(Value::as_str).filter(|a| !a.is_empty());
        let Some(id) = n.get("id").and_then(Value::as_u64) else { return false };
        if action.is_none() || text.is_empty() || matches!(win::kind(), Some(Kind::Approval | Kind::Question | Kind::Drop | Kind::Uploading | Kind::Choose)) {
            return false;
        }
        let tint = n.get("tint").and_then(Value::as_str).and_then(crate::native_island::draw::hex).unwrap_or(view::CYAN);
        let seconds = n.get("seconds").and_then(Value::as_u64).unwrap_or(8).clamp(3, 60);
        if matches!(win::kind(), Some(Kind::Notice)) {
            end_notice(app, false);
        }
        if !show(app, view::notice(text, tint, action)) {
            return false;
        }
        *NOTICE.lock().unwrap() = Some((id, seconds, raw.to_string()));
        arm_notice(app, seconds * 1000);
        true
    }

    /// What an ask sheet's answer does: Some(its button), or None (✕, Esc, its time, another card).
    pub type AskDone = Box<dyn FnOnce(&AppHandle, Option<usize>) + Send>;
    static ASK: Mutex<Option<AskDone>> = Mutex::new(None);

    /// Stage 6: asks the user something outside the chat on a sheet under the pill (view::ask),
    /// for `seconds` (longer under the cursor), then `done` with the answer. Main thread.
    /// False: not now (a card waits for an answer, or no window): the caller decides.
    pub fn ask(app: &AppHandle, sheet: Sheet, seconds: u64, done: AskDone) -> bool {
        if matches!(win::kind(), Some(Kind::Approval | Kind::Question | Kind::Drop | Kind::Uploading | Kind::Choose)) {
            return false;
        }
        if matches!(win::kind(), Some(Kind::Notice)) {
            end_notice(app, false);
        }
        if !show(app, sheet) {
            return false;
        }
        *ASK.lock().unwrap() = Some(done);
        arm_notice(app, seconds.clamp(3, 120) * 1000);
        true
    }

    fn arm_notice(app: &AppHandle, ms: u64) {
        let gen = NOTICE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let app = app.clone();
        let _ = std::thread::Builder::new().name("groovy-notice".into()).spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            let a = app.clone();
            let _ = app.run_on_main_thread(move || {
                // Not while the cursor is on it: it goes a little after the cursor leaves.
                if NOTICE_GEN.load(Ordering::SeqCst) == gen && !win::hovered() {
                    end_notice(&a, true);
                }
            });
        });
    }

    /// The notice goes. `seen`: it was on show for its time, or answered (Rust forgets it,
    /// the web island won't show it again); otherwise it waits for the web island.
    fn end_notice(app: &AppHandle, seen: bool) {
        let ask = ASK.lock().unwrap().take();
        if let Some(done) = ask {
            NOTICE_GEN.fetch_add(1, Ordering::SeqCst);
            if matches!(win::kind(), Some(Kind::Notice)) {
                close_sheet(if seen { "seen" } else { "another card" });
            }
            done(app, None);
            return;
        }
        let Some((id, _, payload)) = NOTICE.lock().unwrap().take() else { return };
        NOTICE_GEN.fetch_add(1, Ordering::SeqCst);
        if matches!(win::kind(), Some(Kind::Notice)) {
            close_sheet(if seen { "seen" } else { "another card" });
        }
        if seen {
            crate::flow::live::dismiss(app, id);
            crate::island_sleep::forget_kept("island-notice", &payload);
        }
    }

    // ── The drop panel ───────────────────────────────────────────────────────

    /// The drop target's events (main thread, inside the drag's loop).
    fn on_drop(e: DropEvent) -> bool {
        let Some(app) = app() else { return false };
        // A card waiting for an answer is not covered; the web island has its own drop.
        if matches!(win::kind(), Some(Kind::Approval | Kind::Question)) || crate::native_island::web_open() || crate::integrations::PAUSED.load(Ordering::Relaxed) {
            return false;
        }
        let a = look(&settings(app)).accent;
        match e {
            DropEvent::Enter => {
                *OVER.lock().unwrap() = Some(true);
                if matches!(win::kind(), Some(Kind::Notice)) {
                    end_notice(app, false);
                }
                crate::native_island::home::close();
                show(app, view::drop_panel(true, a))
            }
            DropEvent::Leave => {
                // From the pill to the panel is a leave and an enter: the panel goes only if nothing came back.
                *OVER.lock().unwrap() = Some(false);
                let app = app.clone();
                let _ = std::thread::Builder::new().name("groovy-drop-leave".into()).spawn(move || {
                    std::thread::sleep(Duration::from_millis(300));
                    let _ = app.run_on_main_thread(|| {
                        if *OVER.lock().unwrap() == Some(false) && matches!(win::kind(), Some(Kind::Drop)) {
                            *OVER.lock().unwrap() = None;
                            close_sheet("the files left");
                        }
                    });
                });
                true
            }
            DropEvent::Drop(paths) => {
                *OVER.lock().unwrap() = None;
                let Some(path) = paths.first().cloned() else { return false };
                crate::log::line(format!("native sheet: {} file(s) dropped on the pill", paths.len()));
                dropped(app, path, paths);
                true
            }
        }
    }

    /// Groovy takes the file: copied into the inbox in the background (files.rs), then "what do you want to do with it?".
    fn dropped(app: &AppHandle, path: String, all: Vec<String>) {
        crate::files::allow_dropped(all);
        let name = path.rsplit(['\\', '/']).next().unwrap_or("file").to_string();
        let a = look(&settings(app)).accent;
        *DROPPED.lock().unwrap() = Some((name.clone(), path.clone()));
        show(app, view::uploading(&name, a));
        let app = app.clone();
        let _ = std::thread::Builder::new().name("groovy-drop-ingest".into()).spawn(move || {
            let got = crate::files::ingest(&path);
            let a2 = app.clone();
            let _ = app.run_on_main_thread(move || {
                // Cancelled, or another drop, while it copied.
                if DROPPED.lock().unwrap().as_ref().map(|d| d.1.as_str()) != Some(path.as_str()) {
                    return;
                }
                match got {
                    Ok(file) => {
                        *DROPPED.lock().unwrap() = Some((file.name.clone(), file.path.clone()));
                        show(&a2, view::choose(&file.name, a));
                    }
                    Err(e) => {
                        *DROPPED.lock().unwrap() = None;
                        crate::log::line(format!("native sheet: the dropped file could not be added: {e}"));
                        show(&a2, view::notice(&e, crate::native_island::draw::hex("#F05252").unwrap_or(view::AMBER), None));
                        *NOTICE.lock().unwrap() = Some((0, 5, String::new()));
                        arm_notice(&a2, 5000);
                    }
                }
            });
        });
    }

    /// "Ask a question": the native chat opens about the file, where the pill is.
    fn ask_about(app: &AppHandle) {
        let Some((name, path)) = DROPPED.lock().unwrap().take() else { return };
        close_sheet("asked about the file");
        let Some((centre, area, scale)) = crate::island::native_spot(app) else { return };
        let scale = scale as f32;
        use crate::native_island::chat::layout::{H, W};
        let (cw, ch) = ((W * scale) as f64, (H * scale) as f64);
        let pill_h = crate::native_island::draw::PILL_H as f64 * scale as f64;
        let x = (centre.0 - cw / 2.0).clamp(area.0, (area.0 + area.2 - cw).max(area.0));
        let y = if centre.1 > area.1 + area.3 / 2.0 { centre.1 + pill_h / 2.0 - ch } else { centre.1 - pill_h / 2.0 };
        let y = y.clamp(area.1, (area.1 + area.3 - ch).max(area.1));
        if crate::native_island::chat::open_with_file(app, (x.round() as i32, y.round() as i32), scale, name, path) {
            crate::native_island::win::show(false);
        }
    }

    // ── Input ────────────────────────────────────────────────────────────────

    fn on_input(app: &AppHandle, input: Input) {
        let kind = win::kind();
        match input {
            Input::Hover(true) => {}
            Input::Hover(false) => {
                if matches!(kind, Some(Kind::Notice)) {
                    arm_notice(app, 2500);
                }
            }
            Input::Escape => match kind {
                // Later: the card folds away, the request keeps waiting; the pill brings it back.
                Some(Kind::Approval | Kind::Question) => {
                    *FOLDED.lock().unwrap() = true;
                    close_sheet("folded, still waiting");
                }
                Some(Kind::Notice) => end_notice(app, true),
                _ => {
                    *DROPPED.lock().unwrap() = None;
                    close_sheet("Esc");
                }
            },
            Input::Act(act) => {
                let effects = {
                    let mut a = APPROVALS.lock().unwrap();
                    match act {
                        // A card that just popped up under a busy cursor ignores its first moments.
                        Act::Allow | Act::Deny if !a.clickable(now_ms()) => return,
                        Act::Allow => a.decide(true),
                        Act::Deny => a.decide(false),
                        Act::Pick(i) => a.pick(i),
                        Act::Done => a.done(),
                        Act::Terminal => a.terminal(),
                        _ => vec![],
                    }
                };
                match act {
                    Act::Notice => {
                        // Its button: live.rs does what it says (and forgets it), as the web island's does.
                        let Some((id, _, payload)) = NOTICE.lock().unwrap().take() else { return };
                        NOTICE_GEN.fetch_add(1, Ordering::SeqCst);
                        close_sheet("its button");
                        crate::island_sleep::forget_kept("island-notice", &payload);
                        let flow = app.state::<std::sync::Arc<crate::flow::Flow>>();
                        crate::flow::live_action(app.clone(), flow, "announcement".into(), Some(id));
                    }
                    Act::Dismiss => end_notice(app, true),
                    Act::Choice(i) => {
                        let done = ASK.lock().unwrap().take();
                        NOTICE_GEN.fetch_add(1, Ordering::SeqCst);
                        close_sheet("answered");
                        if let Some(done) = done {
                            done(app, Some(i));
                        }
                    }
                    Act::Ask => ask_about(app),
                    Act::Cancel => {
                        *DROPPED.lock().unwrap() = None;
                        close_sheet("cancelled");
                    }
                    _ => apply(app, effects),
                }
            }
        }
    }

    // ── CI ───────────────────────────────────────────────────────────────────

    /// CI only (the `ci` feature): GROOVY_SHEET_DEMO shows one sheet a few seconds
    /// after start, the way the real event would: "approval" and "question" (a hook
    /// event as pipe.rs emits it), "notice" (a notice with its button), "drop" (files
    /// over the pill, then one dropped).
    /// Called at start whether the native island runs or not: with the web island, only "approval".
    #[cfg(feature = "ci")]
    pub fn ci_demo(app: &AppHandle) {
        use tauri::Emitter;
        let Ok(mode) = std::env::var("GROOVY_SHEET_DEMO") else { return };
        if !crate::native_island::active() && mode != "approval" {
            return;
        }
        let app = app.clone();
        let _ = std::thread::Builder::new().name("groovy-sheet-demo".into()).spawn(move || {
            std::thread::sleep(Duration::from_secs(8));
            let base = json!({ "hook_event_name": "PermissionRequest", "request_id": "ci-1", "session_id": "ci", "cwd": "C:\\Users\\me\\groovy" });
            match mode.as_str() {
                "approval" => {
                    let mut p = base;
                    p["tool_name"] = json!("Bash");
                    p["tool_input"] = json!({ "command": "npm publish --access public" });
                    let _ = app.emit("hook", p);
                }
                "question" => {
                    let mut p = base;
                    p["tool_name"] = json!("AskUserQuestion");
                    p["tool_input"] = json!({ "questions": [
                        { "question": "Which build should I ship?", "options": [{ "label": "Release" }, { "label": "Preview" }, { "label": "Both" }] },
                        { "question": "Notify?", "multiSelect": true, "options": [{ "label": "Discord" }, { "label": "Mail" }] }] });
                    let _ = app.emit("hook", p);
                }
                "notice" => {
                    crate::flow::live::announce(&app, "bolt", "#7C5CFF", crate::i18n::t("You can now give him a name: Settings → Groovy"), Some((crate::i18n::t("Name him"), "openWardrobe")), 40);
                }
                "drop" => {
                    let file = std::env::temp_dir().join("groovy-ci-notes.txt");
                    let _ = std::fs::write(&file, "Groovy CI: a file dropped on the native pill.\n");
                    let _ = app.run_on_main_thread(|| {
                        on_drop(DropEvent::Enter);
                    });
                    std::thread::sleep(Duration::from_secs(10));
                    let path = file.to_string_lossy().to_string();
                    let _ = app.run_on_main_thread(move || {
                        on_drop(DropEvent::Drop(vec![path]));
                    });
                }
                _ => {}
            }
        });
    }
}
