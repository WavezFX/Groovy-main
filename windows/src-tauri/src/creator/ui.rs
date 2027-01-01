// The Creator Studio's glue on Windows: what the two native pages read (the
// PC's keys, GPU, tools and brain, the spending log), what their controls do,
// and the plan card under the pill (a native sheet in the capsule look, as the
// reminders and approvals are) with Go / Cheaper / Better. Nothing runs at
// rest: a plan is made when asked (on a thread), the GPU is read once, and the
// pages' state goes with them.

use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use tauri::AppHandle;

use super::i18n::{ct, ctf};
use super::planner::{self, Env, Go, JobKind, Outcome, Parsed, Plan};
use super::{catalogue, page, store};
use crate::native_island::draw::Rgba;
use crate::native_island::settings::model::Act;
use crate::native_island::sheet::{self, view};

const TINT: Rgba = Rgba::rgb8(0xb2, 0x7c, 0xff, 1.0);

/// The pages' own state: "creator" (ask, message, result, armed) and "skillslib".
static STATE: Mutex<Option<Value>> = Mutex::new(None);

fn state(page: &str) -> Value {
    STATE.lock().unwrap().as_ref().map(|v| v[page].clone()).unwrap_or_else(|| json!({}))
}

fn put(page: &str, f: impl FnOnce(&mut Value)) {
    let mut g = STATE.lock().unwrap();
    let v = g.get_or_insert_with(|| json!({}));
    if !v[page].is_object() {
        v[page] = json!({});
    }
    f(&mut v[page]);
}

fn redraw(app: &AppHandle, page: &'static str) {
    crate::native_island::settings::redraw_if(app, page);
}

fn thread(name: &str, f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(format!("groovy-creator-{name}")).spawn(f);
}

// ── What this PC has ─────────────────────────────────────────────────────────

/// The largest dedicated video memory of any adapter, in GB (read once).
fn vram_gb() -> f32 {
    static V: OnceLock<f32> = OnceLock::new();
    *V.get_or_init(|| {
        use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
        let mut most = 0usize;
        unsafe {
            if let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() {
                let mut i = 0;
                while let Ok(a) = f.EnumAdapters1(i) {
                    if let Ok(d) = a.GetDesc1() {
                        most = most.max(d.DedicatedVideoMemory);
                    }
                    i += 1;
                }
            }
        }
        most as f32 / (1024.0 * 1024.0 * 1024.0)
    })
}

const KEYS: [&str; 4] = ["google-api-key", "openai-api-key", "kling-api-key", "elevenlabs-api-key"];

fn env(s: &store::CreatorSettings, log: &[store::Spend]) -> Env {
    let mut tools: Vec<&str> = vec!["groovy-motion", "windows-voice"];
    if crate::platform::find_on_path("ffmpeg").is_some() || crate::platform::local_dir().join("tools").join("ffmpeg.exe").is_file() {
        tools.push("ffmpeg");
    }
    if !s.comfyui_url.trim().is_empty() {
        tools.push("comfyui");
    }
    if crate::speech::tts::KOKORO.is_present() {
        tools.push("kokoro");
    }
    if crate::platform::find_on_path("filmcraft-cli").is_some() {
        tools.push("filmcraft");
    }
    Env {
        keys: KEYS.iter().filter(|k| crate::secrets::present(k)).map(|k| k.to_string()).collect(),
        vram_gb: vram_gb(),
        tools: tools.into_iter().map(str::to_string).collect(),
        online: true,
        brain: crate::brain_ai::available(),
        used: store::used(log, super::resources(), store::now()),
        limited: limited(),
    }
}

/// Resources that hit a limit this session (limit-based switching).
static LIMITED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn limited() -> std::collections::HashSet<String> {
    LIMITED.lock().unwrap().iter().cloned().collect()
}

/// Who writes (the Brain interface's first brain) and an estimate of its price per 1k tokens:
/// subscriptions, Gemini's free tier and local brains are £0.
fn writer() -> Option<(String, f64)> {
    let name = crate::brain_ai::active_name()?;
    let per_k = match name {
        "Claude" => 0.004,
        "OpenAI" | "OpenRouter" => 0.002,
        _ => 0.0,
    };
    Some((name.to_string(), per_k))
}

// ── The Creator page ─────────────────────────────────────────────────────────

/// The Creator page's facts (page_extra).
pub fn extra(app: &AppHandle, id: &str) -> Value {
    match id {
        "creator" => creator_extra(),
        _ => {
            let x = library_extra();
            if x["installed"].is_null() && x["reading"] != true {
                put("skillslib", |v| v["reading"] = json!(true));
                library_load(app);
            }
            x
        }
    }
}

fn creator_extra() -> Value {
    let s = store::load_settings();
    let log = store::read_log(&store::log_path());
    let e = env(&s, &log);
    let resources: Vec<Value> = super::resources().iter().map(|r| json!({ "id": r.id, "missing": planner::check(r, &e).err().map(|m| page::missing_words(&m)) })).collect();
    let mut x = state("creator");
    x["settings"] = serde_json::to_value(&s).unwrap_or_default();
    x["spent"] = json!(store::month_total(&log, store::now()));
    x["resources"] = json!(resources);
    x["log"] = serde_json::to_value(log.iter().rev().take(8).collect::<Vec<_>>()).unwrap_or_default();
    x["keys"] = json!({ "kling-api-key": crate::secrets::present("kling-api-key") });
    x
}

/// The plan on the Creator page and the card.
pub fn current() -> Option<Plan> {
    super::current_plan()
}

fn set_plan(p: Option<Plan>) {
    *super::PLAN.lock().unwrap() = p;
}

/// Plans `request`: rules first, the brain's one word only when they can't tell. Off the main thread.
pub fn ask(app: &AppHandle, request: String) {
    let request = request.trim().chars().take(600).collect::<String>();
    if request.is_empty() {
        return;
    }
    put("creator", |v| {
        v["ask"] = json!(request);
        v["message"] = json!(ct("Planning…"));
        v["result"] = Value::Null;
        v["armed"] = Value::Null;
    });
    redraw(app, "creator");
    let app = app.clone();
    thread("plan", move || {
        let started = std::time::Instant::now();
        let mut note = String::new();
        let job = match planner::parse(&request, &[]) {
            Parsed::Sure(j) => j,
            Parsed::Unsure { guess, job } => {
                if crate::brain_ai::available() {
                    put("creator", |v| v["message"] = json!(ct("Asking your brain what this is…")));
                    redraw(&app, "creator");
                    let (system, user) = planner::classify_prompt(&request);
                    let answer = tauri::async_runtime::block_on(crate::brain_ai::complete(&system, &user, 8, Duration::from_secs(20)));
                    match answer.ok().and_then(|a| planner::from_brain(&request, &a, &[])) {
                        Some(j) => j,
                        None => {
                            note = ct("Your brain couldn't tell, so Groovy guessed from the words.");
                            let _ = guess;
                            job
                        }
                    }
                } else {
                    note = ct("No brain is set up, so Groovy guessed from the words.");
                    job
                }
            }
        };
        let s = store::load_settings();
        let log = store::read_log(&store::log_path());
        let e = env(&s, &log);
        let learned = store::load_learned();
        let t0 = std::time::Instant::now();
        let p = planner::plan(job, super::resources(), &planner::Ask { mode: s.mode, limits: s.limits, spent: store::month_total(&log, store::now()), env: &e, learned: &learned, writer: writer() });
        crate::log::line(format!(
            "creator: planned {} in {:.2} ms ({} options, {}; {} ms with reading the PC)",
            p.job.kind.id(),
            t0.elapsed().as_secs_f64() * 1000.0,
            p.ranked.len(),
            if p.job.via_brain { "the brain said the kind" } else { "by the rules" },
            started.elapsed().as_millis()
        ));
        set_plan(Some(p));
        put("creator", |v| v["message"] = json!(note));
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            redraw(&a, "creator");
            card(&a);
        });
    });
}

/// The plan card under the pill: what, who/where/cost/time, Cheaper / Better / Go.
fn card(app: &AppHandle) {
    let Some(p) = current() else { return };
    let (who, line) = page::plan_words(&p);
    let mut buttons: Vec<(String, bool)> = Vec::new();
    let mut acts: Vec<&'static str> = Vec::new();
    if p.cheaper().is_some() {
        buttons.push((ct("Cheaper"), false));
        acts.push("cheaper");
    }
    if p.better().is_some() {
        buttons.push((ct("Better"), false));
        acts.push("better");
    }
    if p.pick().is_some() {
        buttons.push((ct("Go"), true));
        acts.push("go");
    }
    let mut sh = view::ask(TINT, &who, &page::mode_name(p.mode), &line, &buttons);
    sh.chips = page::plan_chips(&p);
    let shown = sheet::ask(
        app,
        sh,
        45,
        Box::new(move |a, answer| {
            if let Some(what) = answer.and_then(|i| acts.get(i)) {
                press(a, what, true);
            }
        }),
    );
    if shown {
        crate::log::line("creator: plan card shown");
    }
}

/// Go / Cheaper / Better, from the page or the card (`from_card`: show the card again after a move).
fn press(app: &AppHandle, what: &str, from_card: bool) {
    let Some(mut p) = current() else { return };
    match what {
        "cheaper" | "better" => {
            let next = if what == "cheaper" { p.cheaper() } else { p.better() };
            if let Some(i) = next {
                p.at = i;
                set_plan(Some(p));
                put("creator", |v| v["armed"] = Value::Null);
                redraw(app, "creator");
                if from_card {
                    card(app);
                }
            }
        }
        _ => go(app, from_card),
    }
}

fn go(app: &AppHandle, from_card: bool) {
    let Some(p) = current() else { return };
    let s = store::load_settings();
    let spent = store::month_total(&store::read_log(&store::log_path()), store::now());
    match p.go(&s.limits, spent) {
        Go::OverCap => {
            put("creator", |v| v["message"] = json!(ctf("This would pass your monthly cap of {cap}.", &[("cap", &page::money(s.limits.monthly_cap))])));
            redraw(app, "creator");
            return;
        }
        Go::Ask if state("creator")["armed"] != true => {
            let cost = page::money(p.total());
            put("creator", |v| {
                v["armed"] = json!(true);
                v["message"] = json!(ctf("This costs about {cost}. Press Go again to start.", &[("cost", &cost)]));
            });
            redraw(app, "creator");
            if from_card {
                let buttons = [(ct("Not now"), false), (ct("Start"), true)];
                let sh = view::ask(TINT, &ct(p.job.what), "", &ctf("This costs about {cost}. Start it?", &[("cost", &cost)]), &buttons);
                sheet::ask(app, sh, 45, Box::new(|a, answer| if answer == Some(1) { go(a, false) }));
            }
            return;
        }
        _ => {}
    }
    put("creator", |v| v["armed"] = Value::Null);
    run(app, p);
}

/// Makes it. Writing goes through the Brain interface now; the other kinds arrive with their items.
fn run(app: &AppHandle, p: Plan) {
    let Some(pick) = p.pick().cloned() else { return };
    if p.job.kind != JobKind::Text {
        let msg = if p.job.kind == JobKind::Motion { ct("Groovy's motion renderer arrives in the next beta item: the plan is saved.") } else { ct("Making this arrives in a later beta item: the plan is saved.") };
        put("creator", |v| v["message"] = json!(msg));
        crate::log::line(format!("creator: go on {} ({}), not built yet", p.job.kind.id(), pick.id));
        redraw(app, "creator");
        return;
    }
    put("creator", |v| v["message"] = json!(ct("Writing…")));
    redraw(app, "creator");
    let request = state("creator")["ask"].as_str().unwrap_or("").to_string();
    let app = app.clone();
    thread("write", move || {
        let system = "You write for a video creator: scripts, titles, descriptions, hooks and captions. Answer with the text itself, ready to use, in the language of the request.";
        let answer = tauri::async_runtime::block_on(crate::brain_ai::complete(system, &request, 1200, Duration::from_secs(120)));
        match answer {
            Ok(text) => {
                if p.total() > 0.0 {
                    let entry = store::Spend { at: store::now(), resource: pick.id.clone(), job: p.job.kind, units: p.job.units(), gbp: p.total(), reported: false };
                    if let Err(e) = store::append(&store::log_path(), &entry) {
                        crate::log::line(format!("creator: spending log: {e}"));
                    }
                }
                put("creator", |v| {
                    v["result"] = json!({ "text": text, "resource": pick.id, "job": p.job.kind.id() });
                    v["message"] = json!(ct("Written. Keep it, redo it, or delete it."));
                });
            }
            Err(e) if crate::brain_ai::is_limit(&e) => {
                // Limit-based switching, as brain_ai.rs does: the next-ranked resource, and say so.
                let mut env = Env { limited: limited(), ..Default::default() };
                let next = planner::switch_after(&p, &pick.id, &mut env);
                *LIMITED.lock().unwrap() = env.limited.into_iter().collect();
                let msg = match next.and_then(|i| p.ranked.get(i)) {
                    Some(c) => ctf("{from} hit its limit: switched to {to}.", &[("from", &ct(&pick.name)), ("to", &ct(&c.name))]),
                    None => ctf("{from} hit its limit, and nothing else can make this right now.", &[("from", &ct(&pick.name))]),
                };
                if let Some(i) = next {
                    let mut q = p.clone();
                    q.at = i;
                    set_plan(Some(q));
                }
                put("creator", |v| v["message"] = json!(msg));
            }
            Err(e) => put("creator", |v| v["message"] = json!(e)),
        }
        redraw(&app, "creator");
    });
}

fn learn(app: &AppHandle, outcome: Outcome) {
    let x = state("creator");
    let (Some(id), Some(kind)) = (x["result"]["resource"].as_str(), x["result"]["job"].as_str().and_then(JobKind::from_id)) else { return };
    let mut l = store::load_learned();
    let v = planner::learn(&mut l, id, kind, outcome);
    let _ = store::save_learned(&l);
    crate::log::line(format!("creator: learned {id}:{} {v:+.2}", kind.id()));
    let msg = if outcome == Outcome::Keep { ct("Thanks: Groovy will choose like this more often.") } else { ct("Groovy will choose differently next time.") };
    put("creator", |v| {
        v["message"] = json!(msg);
        v["result"] = Value::Null;
    });
    if outcome == Outcome::Redo {
        if let Some(p) = current() {
            run(app, p);
            return;
        }
    }
    redraw(app, "creator");
}

fn save(app: &AppHandle, f: impl FnOnce(&mut store::CreatorSettings)) {
    let mut s = store::load_settings();
    f(&mut s);
    if let Err(e) = store::save_settings(&s) {
        put("creator", |v| v["message"] = json!(e));
    }
    redraw(app, "creator");
}

// ── The Skills library ───────────────────────────────────────────────────────

fn project() -> std::path::PathBuf {
    let s = store::load_settings();
    if !s.skills_project.trim().is_empty() {
        return std::path::PathBuf::from(s.skills_project);
    }
    let home = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).unwrap_or_else(|| crate::platform::local_dir());
    home.join("Documents").join("Groovy Studio")
}

fn library_extra() -> Value {
    let mut x = state("skillslib");
    x["project"] = json!(project().to_string_lossy());
    x
}

/// Reads what is installed in the project (off the main thread), then draws the page again.
pub fn library_load(app: &AppHandle) {
    let app = app.clone();
    thread("skills-list", move || {
        let p = project();
        let names: Vec<String> = if p.is_dir() {
            tauri::async_runtime::block_on(crate::skills::manage::skills_list(p.to_string_lossy().into_owned(), None)).map(|l| l.into_iter().map(|s| s.installed.name).collect()).unwrap_or_default()
        } else {
            Vec::new()
        };
        put("skillslib", |v| {
            v["installed"] = json!(names);
            v["reading"] = Value::Null;
        });
        redraw(&app, "skillslib");
    });
}

fn ensure_project() -> Result<String, String> {
    let p = project();
    std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
    Ok(p.to_string_lossy().into_owned())
}

fn skill(id: &str) -> Option<&'static catalogue::Skill> {
    catalogue::get().skills.iter().find(|s| s.id == id)
}

fn preview_json(id: &str, p: &crate::skills::manage::Preview) -> Value {
    json!({ "id": id, "content": p.content, "files": p.files, "scripts": p.scripts, "allowedTools": p.frontmatter.allowed_tools, "token": p.token })
}

fn install(app: &AppHandle, items: Vec<(&'static catalogue::Skill, String)>) {
    let app = app.clone();
    thread("skills-install", move || {
        let project = match ensure_project() {
            Ok(p) => p,
            Err(e) => {
                put("skillslib", |v| v["message"] = json!(e));
                redraw(&app, "skillslib");
                return;
            }
        };
        let (mut ok, n) = (0, items.len());
        let mut last_err = String::new();
        for (i, (s, token)) in items.into_iter().enumerate() {
            put("skillslib", |v| v["message"] = json!(ctf("Installing {name} ({i} of {n})…", &[("name", &s.name), ("i", &(i + 1).to_string()), ("n", &n.to_string())])));
            redraw(&app, "skillslib");
            let request = crate::skills::manage::InstallRequest { project: project.clone(), source: s.source.clone(), skills: vec![s.name.clone()], agents: vec!["claude-code".into()], scope: Default::default(), tokens: vec![token] };
            match tauri::async_runtime::block_on(crate::skills::manage::skills_install(app.clone(), request)) {
                Ok(r) if r.iter().all(|x| x.status != "failed") => ok += 1,
                Ok(r) => last_err = r.into_iter().find_map(|x| x.error).unwrap_or_default(),
                Err(e) => last_err = e,
            }
        }
        crate::log::line(format!("creator: skills library installed {ok} of {n}"));
        let msg = if ok == n { ctf("Installed {n} skills into {folder}.", &[("n", &ok.to_string()), ("folder", &project)]) } else { ctf("Installed {ok} of {n}. The last problem: {error}", &[("ok", &ok.to_string()), ("n", &n.to_string()), ("error", &last_err)]) };
        put("skillslib", |v| {
            v["message"] = json!(msg);
            v["open"] = Value::Null;
            v["preview"] = Value::Null;
            v["all"] = Value::Null;
            v["tokens"] = Value::Null;
        });
        library_load(&app);
    });
}

fn library_press(app: &AppHandle, what: &str) {
    if what == "sl:pick" {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Ok(Some(p)) = crate::skills::manage::skills_pick_project(app.clone()).await {
                let mut s = store::load_settings();
                s.skills_project = p;
                let _ = store::save_settings(&s);
                put("skillslib", |v| v["installed"] = Value::Null);
                library_load(&app);
            }
        });
        return;
    }
    if what == "sl:all" {
        let x = state("skillslib");
        if x["all"]["ready"].is_u64() {
            let tokens = x["tokens"].clone();
            let items: Vec<_> = catalogue::get().skills.iter().filter_map(|s| tokens[&s.id].as_str().map(|t| (s, t.to_string()))).collect();
            install(app, items);
            return;
        }
        let installed: Vec<String> = x["installed"].as_array().map(|l| l.iter().filter_map(|n| n.as_str().map(str::to_string)).collect()).unwrap_or_default();
        let todo: Vec<&'static catalogue::Skill> = catalogue::get().skills.iter().filter(|s| s.recommended && !installed.contains(&s.name)).collect();
        let app = app.clone();
        thread("skills-preview-all", move || {
            let mut tokens = serde_json::Map::new();
            let n = todo.len();
            for (i, s) in todo.iter().enumerate() {
                put("skillslib", |v| v["message"] = json!(ctf("Fetching {name}'s SKILL.md ({i} of {n})…", &[("name", &s.name), ("i", &(i + 1).to_string()), ("n", &n.to_string())])));
                redraw(&app, "skillslib");
                if let Ok(p) = tauri::async_runtime::block_on(crate::skills::manage::skills_preview(s.source.clone(), s.name.clone(), None)) {
                    tokens.insert(s.id.clone(), json!(p.token));
                }
            }
            let got = tokens.len();
            put("skillslib", |v| {
                v["tokens"] = Value::Object(tokens);
                v["all"] = json!({ "ready": got });
                v["message"] = json!(if got < n { ctf("{got} of {n} could be fetched (GitHub may be busy): press again to install those.", &[("got", &got.to_string()), ("n", &n.to_string())]) } else { String::new() });
            });
            redraw(&app, "skillslib");
        });
        return;
    }
    let (verb, id) = what.trim_start_matches("sl:").split_once(':').unwrap_or(("", ""));
    let Some(s) = skill(id) else { return };
    match verb {
        "get" => {
            put("skillslib", |v| {
                v["open"] = json!(s.id);
                v["preview"] = Value::Null;
            });
            redraw(app, "skillslib");
            let app = app.clone();
            thread("skills-preview", move || {
                match tauri::async_runtime::block_on(crate::skills::manage::skills_preview(s.source.clone(), s.name.clone(), None)) {
                    Ok(p) => put("skillslib", |v| v["preview"] = preview_json(&s.id, &p)),
                    Err(e) => put("skillslib", |v| v["message"] = json!(e)),
                }
                redraw(&app, "skillslib");
            });
        }
        "install" => {
            let token = state("skillslib")["preview"]["token"].as_str().map(str::to_string);
            if let Some(t) = token {
                install(app, vec![(s, t)]);
            }
        }
        "remove" => {
            let sure = state("skillslib")["remove"] == s.name.as_str();
            put("skillslib", |v| v["remove"] = if sure { Value::Null } else { json!(s.name) });
            redraw(app, "skillslib");
            if sure {
                let app = app.clone();
                thread("skills-remove", move || {
                    let r = tauri::async_runtime::block_on(crate::skills::manage::skills_remove(app.clone(), project().to_string_lossy().into_owned(), vec![s.name.clone()], None, None));
                    put("skillslib", |v| v["message"] = json!(match r {
                        Ok(()) => ctf("Removed: {name}. The Skills page's Undo brings it back.", &[("name", &s.name)]),
                        Err(e) => e,
                    }));
                    library_load(&app);
                });
            }
        }
        "web" => crate::platform::open_url(&s.source),
        _ => {}
    }
}

// ── Controls ─────────────────────────────────────────────────────────────────

/// The Studio pages' controls; false: not one of theirs.
pub fn act(app: &AppHandle, act: &Act) -> bool {
    match act {
        Act::Go(id @ ("creator" | "skillslib")) => {
            if *id == "skillslib" {
                put("skillslib", |v| v["installed"] = Value::Null);
                library_load(app);
            }
            false
        }
        Act::Set(key, value) => {
            let text = value.as_str().unwrap_or("").to_string();
            match key.as_str() {
                "creator:ask" => ask(app, text),
                "creator:mode" => save(app, |s| s.mode = planner::Mode::from_id(&text)),
                "creator:auto" | "creator:cap" => match store::pounds(&text) {
                    Some(v) => save(app, |s| if key == "creator:auto" { s.limits.auto_under = v } else { s.limits.monthly_cap = v }),
                    None => {
                        put("creator", |v| v["message"] = json!(ct("Type an amount in pounds, like 0.10 or 5.")));
                        redraw(app, "creator");
                    }
                },
                "creator:comfyui" => {
                    let url = text.trim().to_string();
                    if url.is_empty() || url.starts_with("http://") || url.starts_with("https://") {
                        save(app, |s| s.comfyui_url = url);
                    }
                }
                "sl:filter" => {
                    put("skillslib", |v| {
                        v["filter"] = json!(text);
                        v["open"] = Value::Null;
                    });
                    redraw(app, "skillslib");
                }
                _ => return false,
            }
            true
        }
        Act::Press(p) => match p.as_str() {
            "creator:go" => {
                go(app, false);
                true
            }
            "creator:cheaper" | "creator:better" => {
                press(app, p.trim_start_matches("creator:"), false);
                true
            }
            "creator:keep" | "creator:redo" | "creator:delete" => {
                learn(app, match p.as_str() {
                    "creator:keep" => Outcome::Keep,
                    "creator:redo" => Outcome::Redo,
                    _ => Outcome::Delete,
                });
                true
            }
            p if p.starts_with("sl:") => {
                library_press(app, p);
                true
            }
            _ => false,
        },
        _ => false,
    }
}

/// `groovy --plan "<request>"`: the Creator page with that request planned and its card shown.
pub fn plan_from_args(app: &AppHandle, request: String) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        if crate::native_island::settings::open(&a, Some("creator")) {
            ask(&a, request);
        }
    });
}
