// CI's realistic test (round 3B item 10). With GROOVY_WORK_TEST set to a
// folder of 16 kHz recordings (src-tauri/tests/audio), Groovy downloads the
// speech models, the wake word spotter, llama.cpp and the smallest local
// model if they aren't there, then does real work with them: one dictation,
// one « Hey Groovy » command and one local AI reply. Then it waits for the
// idle unload and writes work-test.json, which scripts/work-test.ps1 reads
// before it measures Groovy's idle memory and CPU. Nothing here runs
// without that variable.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::AppHandle;

use crate::speech;

const MODEL: &str = "qwen2.5-0.5b";
/// The idle unload is waited for at most this long.
const UNLOAD_WAIT: Duration = Duration::from_secs(240);

pub fn start(app: &AppHandle) {
    if let Some(secs) = std::env::var("GROOVY_REAL_USE").ok().and_then(|s| s.parse::<u64>().ok()) {
        start_real_use(app, Duration::from_secs(secs));
        return;
    }
    if let Ok(dir) = std::env::var("GROOVY_PEAK_TEST") {
        start_peak(app, PathBuf::from(dir));
        return;
    }
    let Ok(dir) = std::env::var("GROOVY_WORK_TEST") else { return };
    // Hatched, so the growth clock counts and logs each tick (round 3H item 3).
    crate::set_setting(app, |s| s.hatch_done = true);
    // The shortest idle setting a user can choose, so CI doesn't wait 2 minutes.
    crate::resources::idle::set("30s");
    let app = app.clone();
    let _ = std::thread::Builder::new().name("groovy-work-test".into()).spawn(move || {
        let mut steps: Vec<Value> = Vec::new();
        let mut step = |name: &str, started: Instant, result: Result<String, String>| {
            let ok = result.is_ok();
            let detail = result.unwrap_or_else(|e| e);
            crate::log::line(format!("work test: {name}: {} ({} ms) {detail}", if ok { "ok" } else { "FAILED" }, started.elapsed().as_millis()));
            steps.push(json!({ "name": name, "ok": ok, "ms": started.elapsed().as_millis() as u64, "detail": detail }));
        };
        let dir = PathBuf::from(dir);
        let t = Instant::now();
        step("models downloaded", t, tauri::async_runtime::block_on(models(&app)));
        // Round 3D item 9: with every model on disk, none was loaded "just in case".
        let t = Instant::now();
        step("nothing loaded at start-up", t, nothing_loaded());
        let t = Instant::now();
        step("dictation", t, dictation(&app, &dir));
        let t = Instant::now();
        step("Hey Groovy command", t, command(&app, &dir));
        let t = Instant::now();
        step("back to Standby after the follow-up window", t, back_to_standby());
        let t = Instant::now();
        step("local AI reply", t, tauri::async_runtime::block_on(local_reply(&app)));
        let t = Instant::now();
        step("models freed when idle", t, wait_for_unload());
        let ok = steps.iter().all(|s| s["ok"] == true);
        let report = json!({ "done": true, "ok": ok, "steps": steps });
        let path = crate::platform::local_dir().join("work-test.json");
        if let Err(e) = std::fs::write(&path, serde_json::to_vec_pretty(&report).unwrap_or_default()) {
            crate::log::line(format!("work test: could not write the report: {e}"));
        }
    });
}

/// No offline engine, local model or helper was loaded before any work asked for one.
fn nothing_loaded() -> Result<String, String> {
    use crate::resources::loads::{count, Part};
    let loaded: Vec<&str> = [Part::OfflineStt, Part::Kokoro, Part::LocalLlm, Part::LocalServer].into_iter().filter(|p| count(*p) > 0).map(|p| p.name()).collect();
    let visible = crate::resources::loads::report().island_visible_ms.map(|ms| format!("island visible after {ms} ms")).unwrap_or_default();
    if loaded.is_empty() {
        Ok(visible)
    } else {
        Err(format!("loaded before any work: {}", loaded.join(", ")))
    }
}

/// Groovy's default offline speech (round 3D item 7): the small Whisper
/// model, and the wake word spotter.
async fn speech_models(app: &AppHandle) -> Result<(), String> {
    if !speech::kws::is_present() {
        speech::kws::download(&speech::download_client()?).await?;
    }
    let model = crate::voice::DEFAULT_MODEL;
    if !crate::voice::installed(model) {
        crate::voice::download(app, model).await?;
    }
    speech::use_whisper(Some((model.to_string(), Some("en".into()))));
    Ok(())
}

// ── The peak scenario (round 3D item 7) ──────────────────────────────────────
//
// With GROOVY_PEAK_TEST (and GROOVY_SMOKE_VIEW=peak, which holds the island
// open and turns it through the music layout, Reminders and the wardrobe):
// Settings opens on Brains, its heaviest page, and stays open; then a mail
// refresh, a dictation, an « Hey Groovy » command and a live voice call (heard,
// then answered out loud with Kokoro) run, the dictation and the call at the
// same time. Groovy's own meter (resources/ceiling.rs: the private working set of every
// process it owns, as Task Manager counts it) is read every 250 ms the whole
// time; peak-test.json gets the highest total and what it was made of.

/// How often the peak test reads the total.
const PEAK_EVERY: Duration = Duration::from_millis(250);

fn start_peak(app: &AppHandle, dir: PathBuf) {
    crate::resources::idle::set("30s");
    let app = app.clone();
    let _ = std::thread::Builder::new().name("groovy-peak-test".into()).spawn(move || {
        let running = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let peak = std::sync::Arc::new(std::sync::Mutex::new((0.0f64, Vec::new(), 0u32)));
        {
            let (running, peak) = (running.clone(), peak.clone());
            std::thread::spawn(move || {
                while running.load(std::sync::atomic::Ordering::Relaxed) {
                    let parts = crate::resources::ceiling::parts();
                    let total: f64 = parts.iter().map(|p| p.mb).sum();
                    let mut p = peak.lock().unwrap();
                    p.2 += 1;
                    if total > p.0 {
                        p.0 = total;
                        p.1 = crate::resources::ceiling::by_kind(&parts);
                    }
                    drop(p);
                    std::thread::sleep(PEAK_EVERY);
                }
            });
        }
        let mut steps: Vec<Value> = Vec::new();
        let mut step = |name: &str, started: Instant, result: Result<String, String>| {
            let ok = result.is_ok();
            let detail = result.unwrap_or_else(|e| e);
            crate::log::line(format!("peak test: {name}: {} ({} ms) {detail}", if ok { "ok" } else { "FAILED" }, started.elapsed().as_millis()));
            // Report only (capsules, Dec 2026): what every process holds after each step.
            let (mb, parts) = total_now();
            crate::log::line(format!("peak test: memory after {name}: {mb:.1} MB ({})", split(&parts)));
            log_roles(&app, &format!("after {name}"));
            steps.push(json!({ "name": name, "ok": ok, "ms": started.elapsed().as_millis() as u64, "detail": detail }));
        };
        let t = Instant::now();
        let fetched = tauri::async_runtime::block_on(async {
            speech_models(&app).await?;
            crate::speech::tts::offline_fetch().await
        });
        step("models downloaded (Whisper, the spotter, the light voice, Kokoro)", t, fetched.map(|_| "ready".into()));
        let t = Instant::now();
        step("Settings open on Brains", t, open_settings(&app));
        let t = Instant::now();
        let inboxes = tauri::async_runtime::block_on(crate::mail::refresh_all(Some(&app)));
        step("mail refresh", t, Ok(format!("{} inbox(es)", inboxes.len())));
        for round in 1..=2 {
            log_roles(&app, &format!("before dictation {round}"));
            let t = Instant::now();
            let call_app = app.clone();
            let call_dir = dir.clone();
            let call = std::thread::spawn(move || live_call(&call_app, &call_dir));
            // Round 4C item 4: the call with two looks at the screen (and marks drawn).
            let look_app = app.clone();
            let looks = std::thread::spawn(move || crate::screen::peak_looks(&look_app));
            step(&format!("dictation {round}"), t, dictation(&app, &dir));
            step(&format!("live voice call {round}"), t, call.join().unwrap_or_else(|_| Err("the call thread stopped".into())));
            step(&format!("two looks at the screen in call {round}"), t, looks.join().unwrap_or_else(|_| Err("the look thread stopped".into())));
            let t = Instant::now();
            step(&format!("Hey Groovy command {round}"), t, command(&app, &dir));
        }
        // Round 4F item 5: a cloud call (stub cloud speech, brain and voice with fixed
        // delays, two turns) after the local models are let go, as a hang-up lets them go.
        let t = Instant::now();
        let cloud = cloud_call(&app, &dir);
        let cloud_mb = cloud.as_ref().map(|(mb, _)| *mb).unwrap_or(0.0);
        step("cloud call", t, cloud.map(|(_, d)| d));
        // A last look with everything still open.
        std::thread::sleep(Duration::from_secs(3));
        running.store(false, std::sync::atomic::Ordering::Relaxed);
        std::thread::sleep(PEAK_EVERY * 2);
        let (peak_mb, parts, samples) = peak.lock().unwrap().clone();
        let ok = steps.iter().all(|s| s["ok"] == true);
        let report = json!({
            "done": true,
            "ok": ok,
            "peakMb": (peak_mb * 10.0).round() / 10.0,
            "ceilingMb": crate::resources::ceiling::CEILING_MB,
            "samples": samples,
            "everyMs": PEAK_EVERY.as_millis() as u64,
            "peakParts": parts,
            "cloudCallMb": (cloud_mb * 10.0).round() / 10.0,
            "steps": steps,
        });
        let path = crate::platform::local_dir().join("peak-test.json");
        if let Err(e) = std::fs::write(&path, serde_json::to_vec_pretty(&report).unwrap_or_default()) {
            crate::log::line(format!("peak test: could not write the report: {e}"));
        }
    });
}

fn open_settings(app: &AppHandle) -> Result<String, String> {
    use tauri::Manager;
    crate::show_hub(app, Some("brains"));
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(30) {
        if app.get_webview_window(crate::HUB_LABEL).is_some_and(|w| w.is_visible().unwrap_or(false)) {
            std::thread::sleep(Duration::from_secs(3));
            return Ok(format!("shown after {} ms", started.elapsed().as_millis()));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err("Settings never opened".into())
}

/// Groovy's total now, and what it is made of.
fn total_now() -> (f64, Vec<crate::resources::ceiling::Part>) {
    let parts = crate::resources::ceiling::parts();
    (parts.iter().map(|p| p.mb).sum(), parts)
}

/// A cloud call: what the microphone heard goes out as a cloud speech request would
/// (300 ms), the brain answers (500 ms), the cloud voice's clause comes back and is
/// played or held for its length (3 s of 24 kHz speech). No model on this PC may load.
fn cloud_call(app: &AppHandle, dir: &Path) -> Result<(f64, String), String> {
    // A real call starts with voice_call_active(true), which (among the rest)
    // puts the island's webview at the Low memory target for the call; only
    // that part is done here, as the rest would wake the local models.
    crate::resources::webview::call_changed(app, true);
    let windows = {
        use tauri::Manager;
        let mut w: Vec<String> = app.webview_windows().into_keys().collect();
        w.sort();
        w.join(", ")
    };
    log_roles(app, "cloud call: started (Low target set)");
    let result = cloud_call_on(app, dir).map(|(mb, d)| (mb, format!("{d}; windows: {windows}")));
    crate::resources::webview::call_changed(app, false);
    log_roles(app, "cloud call: ended");
    result
}

fn cloud_call_on(app: &AppHandle, dir: &Path) -> Result<(f64, String), String> {
    speech::unload_idle_now();
    speech::tts::free();
    speech::helper::stop(speech::helper::Kind::Tts);
    crate::resources::ceiling::give_back();
    std::thread::sleep(Duration::from_secs(2));
    log_roles(app, "cloud call: before the first turn");
    let (before, before_parts) = total_now();
    let (mut peak, mut helpers) = (before, false);
    let mut peak_parts = before_parts.clone();
    for turn in 1..=2 {
        let request = speech::cloud::wav(&wav(dir, "hey-groovy-time.wav")?);
        watch_parts(Duration::from_millis(300), &mut peak, &mut peak_parts, &mut helpers);
        drop(request);
        watch_parts(Duration::from_millis(500), &mut peak, &mut peak_parts, &mut helpers);
        let clause = speech::cloud::wav_at(&vec![0.0f32; 24_000 * 3], 24_000);
        let played = std::thread::spawn(move || speech::tts::play_for_test(clause));
        watch_parts(Duration::from_secs(3), &mut peak, &mut peak_parts, &mut helpers);
        let _ = played.join();
        log_roles(app, &format!("cloud call: after turn {turn}"));
    }
    if helpers || speech::is_loaded() || crate::voice::is_loaded() {
        return Err(format!("a local model or helper was loaded during the cloud call ({peak:.0} MB at most)"));
    }
    Ok((peak, format!("{before:.0} MB before ({}), {peak:.0} MB at most ({}), no local model or helper", split(&before_parts), split(&peak_parts))))
}

/// Report only (capsules, Dec 2026): every process on its own with its id
/// ("wv1234 75.2" for a WebView2 process), so a step's growth shows which
/// process it is in; peak-test.ps1 names each id by its role (browser, gpu,
/// utility, renderer #n in the order they started: #1 is the island's).
pub fn log_roles(_app: &AppHandle, when: &str) {
    let parts = crate::resources::ceiling::parts_by_pid();
    let total: f64 = parts.iter().map(|(_, p)| p.mb).sum();
    let mut items: Vec<(String, f64)> = parts
        .into_iter()
        .map(|(pid, p)| (if p.kind == "webview2" { format!("wv{pid}") } else { p.kind }, p.mb))
        .collect();
    items.sort_by(|a, b| b.1.total_cmp(&a.1));
    let list = items.iter().map(|(l, mb)| format!("{l} {mb:.1}")).collect::<Vec<_>>().join(", ");
    crate::log::line(format!("peak roles: {when}: {total:.1} MB ({list})"));
}

/// Each process on its own, largest first ("webview2 86.0+27.7+…"), so a
/// change in one WebView2 process shows in the peak test's log.
fn split(parts: &[crate::resources::ceiling::Part]) -> String {
    let mut kinds: Vec<(String, Vec<f64>)> = Vec::new();
    for p in parts {
        match kinds.iter_mut().find(|(k, _)| *k == p.kind) {
            Some((_, v)) => v.push(p.mb),
            None => kinds.push((p.kind.clone(), vec![p.mb])),
        }
    }
    kinds
        .into_iter()
        .map(|(k, mut v)| {
            v.sort_by(|a, b| b.total_cmp(a));
            format!("{k} {}", v.iter().map(|mb| format!("{mb:.1}")).collect::<Vec<_>>().join("+"))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Waits `d`, reading the total every 250 ms; the highest is kept in `peak`,
/// with what it was made of.
fn watch_parts(d: Duration, peak: &mut f64, peak_parts: &mut Vec<crate::resources::ceiling::Part>, helpers: &mut bool) {
    let until = Instant::now() + d;
    while Instant::now() < until {
        let (mb, parts) = total_now();
        if mb > *peak {
            *peak = mb;
            *peak_parts = parts.clone();
        }
        *helpers |= parts.iter().any(|p| p.kind.ends_with("helper"));
        std::thread::sleep(PEAK_EVERY);
    }
}

/// One turn of a live call on this PC: what was said is heard, and the answer
/// is spoken with Groovy's default offline voice (the light one, round 4A item 1).
fn live_call(_app: &AppHandle, dir: &Path) -> Result<String, String> {
    let heard = speech::transcribe(&wav(dir, "hey-groovy-time.wav")?).ok_or("the speech model did not load")?.text;
    let wav = speech::tts::offline_at(speech::tts::Offline::Light, "It is a quarter past three, and the report is on its way to Sam.", "female", 1.0).ok_or("the light voice did not speak")?;
    Ok(format!("heard “{heard}”, answered with {} KB of speech", wav.len() / 1024))
}

async fn models(app: &AppHandle) -> Result<String, String> {
    speech_models(app).await?;
    if crate::models::server_exe().is_none() {
        crate::models::models_install_runtime(app.clone(), "cpu".into()).await?;
    }
    let file = crate::models::models_download(app.clone(), MODEL.into()).await?;
    Ok(format!("Whisper {}, the spotter, llama.cpp and {file}", crate::voice::DEFAULT_MODEL))
}

fn wav(dir: &Path, name: &str) -> Result<Vec<f32>, String> {
    let bytes = std::fs::read(dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
    let data = bytes.windows(4).position(|w| w == b"data").ok_or("no data chunk")? + 8;
    Ok(bytes[data.min(bytes.len())..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect())
}

fn dictation(app: &AppHandle, dir: &Path) -> Result<String, String> {
    let samples = wav(dir, "dictation.wav")?;
    speech::get_ready(app);
    let text = speech::transcribe(&samples).ok_or("the speech model did not load")?.text;
    if text.to_lowercase().contains("report") {
        Ok(text)
    } else {
        Err(format!("heard “{text}”"))
    }
}

fn command(app: &AppHandle, dir: &Path) -> Result<String, String> {
    let spotter = speech::kws::Spotter::load().ok_or("the spotter did not load")?;
    if spotter.heard(&wav(dir, "not-wake.wav")?).is_some() {
        return Err("“OK, let's go to the store” was taken for a wake phrase".into());
    }
    let samples = wav(dir, "hey-groovy-time.wav")?;
    let t = Instant::now();
    let Some(hit) = spotter.heard(&samples) else {
        return Err("the spotter did not hear “Hey Groovy”".into());
    };
    let wake_ms = t.elapsed().as_millis();
    // Round 3D item 10: the wake word starts a conversation.
    crate::resources::state::fire(app, crate::resources::state::Event::Wake);
    let t = Instant::now();
    let heard = speech::transcribe(&samples).ok_or("the speech model did not load")?.text;
    let words_ms = t.elapsed().as_millis();
    let rest = crate::okgroovy::wake::command_after(&heard, Some((hit.phrase == speech::kws::Phrase::Groovy, hit.phrase.words()))).ok_or_else(|| format!("no wake phrase in “{heard}”"))?;
    let basic = crate::okgroovy::basic::parse(&rest).ok_or_else(|| format!("no command in “{heard}”"))?;
    let t = Instant::now();
    let answer = crate::okgroovy::basic::run(app, &basic);
    let answer_ms = t.elapsed().as_millis();
    crate::resources::state::fire(app, crate::resources::state::Event::ReplyDone);
    let ahead = transcribed_ahead(&samples);
    Ok(format!("“{heard}” → {answer} (wake heard in {wake_ms} ms, words on this PC in {words_ms} ms, answer in {answer_ms} ms; {ahead})"))
}

/// SPEED.md item 2: the same recording through « Hey Groovy »'s own VAD, 30 ms
/// at a time, then silence. When the words are ready after the recording
/// ends: transcribed once the stretch ends (before) or from the copy handed
/// out after 450 ms of silence (now; the stretch still ends at the same time).
/// The VAD's times are its frames; the transcriptions are timed for real.
fn transcribed_ahead(samples: &[f32]) -> String {
    use crate::okgroovy::wake::{Vad, FRAME};
    let frame_ms = (FRAME * 1000 / speech::SAMPLE_RATE as usize) as f64;
    let mut vad = Vad::default();
    let mut audio: Vec<f32> = samples.to_vec();
    audio.extend(std::iter::repeat_n(0.0, speech::SAMPLE_RATE as usize * 2));
    let (mut copy, mut ended) = (None, None);
    for (i, chunk) in audio.chunks(FRAME).enumerate() {
        let done = vad.feed(chunk);
        let at = (i + 1) as f64 * frame_ms - samples.len() as f64 * 1000.0 / speech::SAMPLE_RATE as f64;
        if let Some(c) = vad.take_early() {
            copy = Some((at, c));
        }
        if let Some(seg) = done.into_iter().next() {
            ended = Some((at, seg, vad.ended_as_early()));
            break;
        }
    }
    let Some((end_at, segment, as_early)) = ended else { return "transcribed ahead: the VAD never ended the stretch".into() };
    let t = Instant::now();
    let whole = speech::transcribe(&segment).map(|x| x.text).unwrap_or_default();
    let before = end_at + t.elapsed().as_secs_f64() * 1000.0;
    match copy.filter(|_| as_early) {
        Some((copy_at, c)) => {
            let t = Instant::now();
            let early = speech::transcribe(&c).map(|x| x.text).unwrap_or_default();
            let after = end_at.max(copy_at + t.elapsed().as_secs_f64() * 1000.0);
            let same = if early.trim() == whole.trim() { "same words" } else { "different words" };
            crate::log::line(format!("perf: voice ahead before {before:.0} ms, after {after:.0} ms ({same})"));
            format!("words ready {before:.0} ms after the recording before, {after:.0} ms transcribed ahead, {same}")
        }
        None => "transcribed ahead: no early copy counted".into(),
    }
}

/// The conversation ends by itself after the follow-up window, and what it held goes.
fn back_to_standby() -> Result<String, String> {
    use crate::resources::state::{state, RunState, FOLLOW_UP};
    let t = Instant::now();
    while state() == RunState::Conversation && t.elapsed() < FOLLOW_UP + Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(200));
    }
    let s = state();
    if s == RunState::Conversation {
        return Err(format!("still in a conversation after {} s", t.elapsed().as_secs()));
    }
    let clients = crate::net::shared_clients();
    let mem = crate::system::read_now().groovy_memory / (1024 * 1024);
    if clients > 0 {
        return Err(format!("{s:?} but {clients} warmed connection(s) kept"));
    }
    Ok(format!("{s:?} after {:.1} s, connections released, groovy.exe {mem} MB", t.elapsed().as_secs_f64()))
}

async fn local_reply(app: &AppHandle) -> Result<String, String> {
    let file = crate::models::CATALOG.iter().find(|m| m.id == MODEL).ok_or("not in the catalogue")?.file;
    let prefs = crate::assistant::AssistantPrefs { ai_mode: "local".into(), local_model: file.into(), ..Default::default() };
    let url = crate::models::ensure_running(&prefs, Some(app)).await?;
    let body = json!({
        "model": file,
        "messages": [{ "role": "user", "content": "Say hello in five words." }],
        "max_tokens": 24,
    });
    let reply: Value = reqwest::Client::new()
        .post(format!("{url}/v1/chat/completions"))
        .json(&body)
        .timeout(Duration::from_secs(120))
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    crate::models::touch();
    let text = reply["choices"][0]["message"]["content"].as_str().unwrap_or_default().trim().to_string();
    if text.is_empty() {
        Err(format!("no answer: {reply}"))
    } else {
        Ok(text)
    }
}

fn wait_for_unload() -> Result<String, String> {
    let started = Instant::now();
    while started.elapsed() < UNLOAD_WAIT {
        if !speech::is_loaded() && !crate::voice::is_loaded() && crate::models::running_url().is_none() {
            return Ok(format!("the speech model and llama-server gone after {} s", started.elapsed().as_secs()));
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    Err(format!("still loaded: speech {}, llama-server {}", speech::is_loaded() || crate::voice::is_loaded(), crate::models::running_url().is_some()))
}

// ── Real use (the owner's System page, 31 Dec: 537 MB, 509 of it webviews) ──
//
// With GROOVY_REAL_USE=<seconds> (and GROOVY_SMOKE_VIEW=music: music plays,
// the compact island dances, a new track and cover every 20 s), while
// scripts/real-use-test.ps1 keeps Settings open in front on System: every
// 30 s the log gets the total by process; at the end the browser process of
// each window and each page's JS heap and DOM counters, then "Free memory
// now" runs and the same follows it (the script reads every process's role,
// working set and private bytes itself).

/// How often the real-use test reports.
const REAL_USE_EVERY: Duration = Duration::from_secs(30);

fn start_real_use(app: &AppHandle, length: Duration) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("groovy-real-use".into()).spawn(move || {
        let started = Instant::now();
        while started.elapsed() < length {
            std::thread::sleep(REAL_USE_EVERY.min(length.saturating_sub(started.elapsed())).max(Duration::from_secs(1)));
            let (mb, parts) = total_now();
            crate::log::line(format!("real use: t={}s: {mb:.1} MB ({})", started.elapsed().as_secs(), split(&parts)));
        }
        // What the pages hold, before and after "Free memory now".
        crate::resources::webview::report(&app, "before Free memory now");
        std::thread::sleep(Duration::from_secs(3));
        let (before, after) = crate::resources::webview::collect_all_and_trim(&app, "real use: Free memory now");
        crate::log::line(format!("real use: Free memory now: {before:.1} → {after:.1} MB"));
        std::thread::sleep(Duration::from_secs(10));
        let (mb, parts) = total_now();
        crate::log::line(format!("real use: 10 s after Free memory now: {mb:.1} MB ({})", split(&parts)));
        crate::resources::webview::report(&app, "after Free memory now");
        std::thread::sleep(Duration::from_secs(3));
        crate::log::line("real use: done");
    });
}
