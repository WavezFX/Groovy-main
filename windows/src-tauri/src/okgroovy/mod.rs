// « Hey Groovy » on Windows and Linux: say it, then ask anything. Port of the
// Mac's Voice/ (VoiceEngine.swift and its friends).
//
// While it is on, the microphone is open and a cheap energy detector cuts what
// you say into stretches; only a stretch of speech goes to Parakeet, on this
// computer, and only a stretch that starts with « Hey Groovy » goes further:
// what you said after it goes to Claude with your own key (brain.rs), never
// the audio. Groovy shows it all in the island —
// listening, thinking, then the answer, said out loud by the system's voice
// (the island's speechSynthesis) or ElevenLabs with your key.
//
// It stops listening while you dictate, while a call is recorded and while it
// speaks itself.

pub mod basic;
pub mod brain;
pub mod wake;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::flow::live;
use crate::speech::{self, audio};

/// What the island shows of a conversation.
#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct VoiceView {
    /// "listening", "thinking", "speaking".
    pub phase: String,
    /// What you said (after « Hey Groovy »).
    pub heard: String,
    /// Groovy's answer.
    pub answer: String,
}

struct Running {
    stop: Arc<AtomicBool>,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

/// Rust waits on these for the island's answers and the end of speech.
fn pending() -> &'static Mutex<HashMap<u64, mpsc::Sender<String>>> {
    static P: OnceLock<Mutex<HashMap<u64, mpsc::Sender<String>>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(HashMap::new()))
}
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Whether « Hey Groovy » can listen: the speech model. An AI is not needed
/// to listen: the basic commands work without one, and Groovy says when a
/// question needs one (FIXES_ROUND4 item 1).
pub fn requirements_met() -> bool {
    speech::is_ready()
}

/// The microphone « Hey Groovy » listens to, and why it couldn't open it.
static MIC: Mutex<(String, Option<String>)> = Mutex::new((String::new(), None));
/// "Test Hey Groovy": each step is reported until then.
static TEST_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
/// The missing speech model was told once this run.
static TOLD_NO_SPEECH: AtomicBool = AtomicBool::new(false);

/// One step of "Test Hey Groovy": "wake", "words", "answer", "spoken".
fn test_step(app: &AppHandle, step: &str, ok: bool, detail: &str) {
    let mut until = TEST_UNTIL.lock().unwrap();
    if until.is_none_or(|t| Instant::now() > t) {
        *until = None;
        return;
    }
    if step == "spoken" || !ok {
        *until = None;
    }
    let _ = app.emit("okgroovy-test", json!({ "step": step, "ok": ok, "detail": detail }));
}

/// The answer is out: the follow-up window starts, or "thanks" / "stop" ends the conversation.
fn replied(app: &AppHandle, question: &str) {
    use crate::resources::state::{fire, is_dismissal, Event};
    fire(app, if is_dismissal(question) { Event::Dismissed } else { Event::ReplyDone });
}

/// Says it and shows it in the island, with a button when there is one.
fn tell(app: &AppHandle, heard: &str, text: String, action: Option<(String, &str)>) {
    show(app, Some(VoiceView { phase: "speaking".into(), heard: heard.into(), answer: text.clone() }));
    live::announce(app, "error", "#FFB020", text.clone(), action, 12);
    speak(app, &text);
    crate::resources::state::fire(app, crate::resources::state::Event::ReplyDone);
}

/// Starts or stops listening to follow the preference.
pub fn sync(app: &AppHandle) {
    // A full-screen game or presentation: the microphone loop rests (round 3J item 3).
    // One listener for every wake (round 4B item 1): on for voice commands
    // (« Hey Groovy » in Voice and dictation) and for the island's own
    // "Hey Groovy" (Settings → Voice), which used to listen in the page.
    let wanted = (commands_on(app) || island_voice(app).is_some()) && !crate::gamemode::active();
    // On, but it can't hear anything yet: say so, with the download.
    if wanted && !speech::is_ready() && !TOLD_NO_SPEECH.swap(true, Ordering::Relaxed) {
        live::announce(
            app,
            "download",
            "#FFB020",
            crate::i18n::t("« Hey Groovy » is on, but Groovy can't hear it yet: download the speech model."),
            Some((crate::i18n::t("Download"), "openSpeechSetup")),
            15,
        );
    }
    let mut running = RUNNING.lock().unwrap();
    match (wanted && requirements_met(), running.is_some()) {
        (true, false) => {
            let stop = Arc::new(AtomicBool::new(false));
            let app2 = app.clone();
            let stop2 = stop.clone();
            std::thread::Builder::new().name("groovy-voice".into()).spawn(move || run(app2, stop2)).ok();
            *running = Some(Running { stop });
            speech::fetch_kws();
            crate::log::line("voice: « Hey Groovy » listening");
        }
        (false, true) => {
            if let Some(r) = running.take() {
                r.stop.store(true, Ordering::Relaxed);
            }
            let dictation = crate::flow::get(app).is_some_and(|f| f.store.lock().unwrap().prefs.enabled);
            if !dictation && !crate::notes::is_recording(app) {
                speech::unload();
            }
            crate::log::line("voice: « Hey Groovy » off");
        }
        _ => {}
    }
}

/// Voice commands are on (the tools: music, apps, mail, skills…).
fn commands_on(app: &AppHandle) -> bool {
    crate::flow::get(app).is_some_and(|f| f.store.lock().unwrap().prefs.voice)
}

/// Where a wake goes when the island's own voice is on (Settings → Voice):
/// a question in the chat, or a conversation (a call).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslandVoice {
    Question,
    Conversation,
}

fn island_voice(app: &AppHandle) -> Option<IslandVoice> {
    let shared = app.try_state::<crate::Shared>()?;
    let s = shared.settings.lock().unwrap();
    island_voice_of(s.voice_enabled, s.voice_call)
}

pub fn island_voice_of(enabled: bool, call: bool) -> Option<IslandVoice> {
    enabled.then(|| if call { IslandVoice::Conversation } else { IslandVoice::Question })
}

/// Who takes what was said after a wake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Voice commands, answered here with the tools.
    Commands,
    /// The island's chat: the words are sent to the page.
    Chat,
    /// A conversation: the page takes the microphone from here.
    Conversation,
}

/// Voice commands win when both are on (they can start a conversation too: "let's talk").
pub fn route(commands: bool, island: Option<IslandVoice>) -> Option<Route> {
    match (commands, island) {
        (true, _) => Some(Route::Commands),
        (false, Some(IslandVoice::Question)) => Some(Route::Chat),
        (false, Some(IslandVoice::Conversation)) => Some(Route::Conversation),
        (false, None) => None,
    }
}

/// Tells the island's page about a wake that is its to answer: `text` is what
/// was said after the wake phrase (None: nothing yet), `cancelled` that nothing came.
fn to_island(app: &AppHandle, text: Option<&str>, cancelled: bool) {
    let _ = app.emit_to(crate::island::WINDOW_LABEL, "voice-wake", json!({ "text": text, "cancelled": cancelled }));
}

/// Cloud speech answers first (Settings → Voice), when it has a key.
fn cloud_first(app: &AppHandle) -> bool {
    crate::flow::get(app).is_some_and(|f| f.store.lock().unwrap().prefs.cloud_speech_first()) && !speech::cloud::available().is_empty()
}

/// The words of a command: the cloud engine first when it is set up, the
/// PC's own (loaded now if it isn't) when there is none or it fails.
fn hear(app: &AppHandle, samples: &[f32]) -> Option<String> {
    if cloud_first(app) {
        if let Some((text, service)) = tauri::async_runtime::block_on(speech::cloud::transcribe(samples, &[], None)) {
            speech::heard_by(service.name());
            return Some(text.trim().to_string());
        }
    }
    speech::transcribe(samples).map(|t| t.text.trim().to_string())
}

/// « Hey Groovy » is listening.
pub fn is_listening() -> bool {
    RUNNING.lock().unwrap().is_some()
}

/// Starts again on another microphone.
pub fn restart(app: &AppHandle) {
    if let Some(r) = RUNNING.lock().unwrap().take() {
        r.stop.store(true, Ordering::Relaxed);
    }
    sync(app);
}

fn show(app: &AppHandle, view: Option<VoiceView>) {
    live::update(app, |s| s.voice = view);
}

enum Mode {
    /// Waiting for « Hey Groovy ».
    Wake,
    /// Heard « Hey Groovy » alone: what comes next is the question.
    Command { text: String, until: Instant },
    /// Groovy asked something back: an answer comes without « Hey Groovy ».
    FollowUp { until: Instant },
}

fn run(app: AppHandle, stop: Arc<AtomicBool>) {
    let mic = crate::flow::get(&app).map(|f| f.store.lock().unwrap().prefs.mic.clone()).unwrap_or_default();
    let mic_name = if mic.is_empty() {
        audio::input_devices().into_iter().find(|d| d.default).map(|d| d.name).unwrap_or_else(|| crate::i18n::t("the default microphone"))
    } else {
        mic.clone()
    };
    let (tx, rx) = mpsc::channel::<Vec<f32>>();
    let capture = audio::Capture::start(audio::Source::Mic(if mic.is_empty() { None } else { Some(mic) }), move |s| {
        let _ = tx.send(s.to_vec());
    });
    let mut capture = match capture {
        Ok(c) => {
            *MIC.lock().unwrap() = (mic_name, None);
            c
        }
        Err(err) => {
            crate::log::line(format!("voice: microphone: {err}"));
            let text = crate::i18n::tf("« Hey Groovy » can't hear you: the microphone “{mic}” didn't open.", &[("mic", &mic_name)]);
            *MIC.lock().unwrap() = (mic_name, Some(err));
            tell(&app, "", text, Some((crate::i18n::t("Choose a microphone"), "openVoice")));
            *RUNNING.lock().unwrap() = None;
            return;
        }
    };
    let mut vad = wake::Vad::default();
    // The small spotter hears « Hey Groovy »; the full engine is asked only after it.
    let mut spotter = speech::kws::Spotter::load();
    let mut mode = Mode::Wake;
    let mut brain = brain::Brain::default();
    let mut hide_at: Option<Instant> = None;
    // The island's chat is waiting for the question that follows a bare wake.
    let mut chat_waits = false;
    // The words of the stretch so far, transcribed ahead (SPEED.md).
    let mut ahead: Option<std::thread::JoinHandle<Option<String>>> = None;
    while !stop.load(Ordering::Relaxed) {
        let chunk = match rx.recv_timeout(Duration::from_millis(300)) {
            Ok(c) => Some(c),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let now = Instant::now();
        // The island's last answer goes away after a while.
        if hide_at.is_some_and(|t| now > t) {
            hide_at = None;
            show(&app, None);
        }
        match &mode {
            Mode::Command { until, .. } | Mode::FollowUp { until } if now > *until => {
                mode = Mode::Wake;
                vad.hangover = 25;
                vad.short_extra = wake::SHORT_EXTRA;
                show(&app, None);
                if std::mem::take(&mut chat_waits) {
                    to_island(&app, None, true);
                }
            }
            _ => {}
        }
        // Dictation, recordings and conversations have the microphone: Groovy doesn't listen meanwhile.
        if live::dictating(&app) || crate::notes::is_recording(&app) || crate::calls::active() {
            vad.reset();
            continue;
        }
        let Some(chunk) = chunk else { continue };
        let segments = vad.feed(&chunk);
        // Speed (SPEED.md): after 450 ms of silence the words so far are
        // transcribed ahead, on a thread, while the 750 ms rule still decides
        // whether the turn is over; if more speech comes, that copy is dropped.
        // Only what a command would transcribe anyway (after the wake phrase,
        // or a command or follow-up awaited), and only on this PC: a cloud
        // engine would be sent the audio twice.
        if let Some(copy) = vad.take_early() {
            let worth = !cloud_first(&app)
                && match (&mode, &spotter) {
                    (Mode::Wake, Some(k)) => k.heard(&copy).is_some(),
                    _ => true,
                };
            if worth {
                // The same call as hear() makes on this PC.
                ahead = std::thread::Builder::new().name("voice-ahead".into()).spawn(move || speech::transcribe(&copy).map(|t| t.text.trim().to_string())).ok();
            } else {
                ahead = None;
            }
        }
        let as_early = segments.len() == 1 && vad.ended_as_early();
        for segment in segments {
            if segment.len() < speech::SAMPLE_RATE as usize * 35 / 100 {
                continue;
            }
            // Speed (docs/perf/SPEED.md): the stretch was handed out `hangover` frames after its last word.
            let segment_at = Instant::now();
            let spoke_at = segment_at.checked_sub(Duration::from_millis((vad.hangover * wake::FRAME * 1000 / speech::SAMPLE_RATE as usize) as u64)).unwrap_or(segment_at);
            // Not loaded yet, or his name (to wake to) changed since: load it again.
            if (spotter.is_none() || spotter.as_ref().is_some_and(|k| k.stale())) && speech::kws::is_present() {
                spotter = speech::kws::Spotter::load();
            }
            // Waiting for the wake phrase with the spotter loaded: nothing goes
            // further unless it heard one of the three.
            let spotted = match (&mode, &spotter) {
                (Mode::Wake, Some(k)) => match k.heard(&segment) {
                    Some(hit) => Some(hit),
                    None => continue,
                },
                _ => None,
            };
            if spotted.is_some() {
                // Conversation: the cloud engines are warmed now, in parallel (round 3D item 10).
                crate::resources::state::fire(&app, crate::resources::state::Event::Wake);
                // Loads now, while the command is still being said.
                if !cloud_first(&app) {
                    speech::get_ready(&app);
                }
            }
            // The copy transcribed ahead is this stretch plus silence: its words are these.
            let early = ahead.take().filter(|_| as_early).and_then(|h| h.join().ok().flatten());
            let used_ahead = early.is_some();
            let Some(heard) = early.or_else(|| hear(&app, &segment)) else { continue };
            let heard_at = Instant::now();
            if heard.is_empty() && spotted.is_none() {
                continue;
            }
            // The spotter heard "Hey Groovy" or "Yo Groovy" even if the engine
            // wrote it oddly. A bare "Groovy" has to be the first word written
            // too: the spotter alone can't tell it from « OK Groovy ».
            let wake_rest = wake::command_after(&heard, spotted.map(|hit| (hit.phrase == speech::kws::Phrase::Groovy, hit.phrase.words())));
            let Some(route) = route(commands_on(&app), island_voice(&app)) else { continue };
            let question = match &mut mode {
                Mode::Wake => match wake_rest {
                    Some(rest) => {
                        crate::log::line("voice: « Hey Groovy » heard");
                        crate::perf::record("voice", "wake→listening", segment_at.elapsed().as_secs_f64() * 1000.0);
                        test_step(&app, "wake", true, "");
                        hide_at = None;
                        if route == Route::Conversation {
                            // The page starts the call and
                            // listens from here itself: its microphone cancels his echo.
                            let rest = rest.trim();
                            to_island(&app, (!rest.is_empty()).then_some(rest), false);
                            continue;
                        }
                        if crate::flow::text::word_count(&rest) >= 2 {
                            Some(rest)
                        } else if route == Route::Chat {
                            // The chat opens and shows it is listening; the question is heard here.
                            to_island(&app, None, false);
                            chat_waits = true;
                            mode = Mode::Command { text: rest, until: now + Duration::from_secs(7) };
                            vad.hangover = 40;
                            vad.short_extra = 0;
                            None
                        } else {
                            show(&app, Some(VoiceView { phase: "listening".into(), heard: rest.clone(), answer: String::new() }));
                            mode = Mode::Command { text: rest, until: now + Duration::from_secs(7) };
                            // A question may come with pauses in it.
                            vad.hangover = 40;
                            vad.short_extra = 0;
                            None
                        }
                    }
                    None => None,
                },
                Mode::Command { text, .. } => {
                    let full = format!("{text} {heard}").trim().to_string();
                    Some(full)
                }
                Mode::FollowUp { .. } => Some(heard),
            };
            let Some(question) = question else { continue };
            mode = Mode::Wake;
            vad.hangover = 25;
            vad.short_extra = wake::SHORT_EXTRA;
            if route == Route::Chat {
                // Asked in the island's chat like a typed question, and read out there.
                chat_waits = false;
                to_island(&app, Some(question.trim()), false);
                continue;
            }
            test_step(&app, "words", true, &question);
            crate::perf::begin("voice", spoke_at);
            crate::perf::mark_at("endpoint", segment_at);
            crate::perf::mark_at("transcript", heard_at);
            if used_ahead {
                crate::perf::mark_at("transcribed ahead", heard_at);
            }
            show(&app, Some(VoiceView { phase: "thinking".into(), heard: question.clone(), answer: String::new() }));
            // "Hey Groovy, let's talk": a conversation in the island (round 4 item 3).
            if crate::calls::is_talk(&question) {
                crate::log::line("voice: starting a conversation");
                show(&app, None);
                let _ = app.emit_to(crate::island::WINDOW_LABEL, "voice-call-start", ());
                continue;
            }
            // Music, volume, the time, timers, opening things: no AI needed.
            let answer = if let Some(b) = basic::parse(&question) {
                crate::perf::mark("intent");
                crate::log::line("voice: answered without AI");
                basic::run(&app, &b)
            } else if !crate::brain_ai::available() {
                let text = crate::i18n::t("I heard you, but I need an AI to answer that. Add a free Gemini key in Settings.");
                test_step(&app, "answer", false, &text);
                tell(&app, &question, text, Some((crate::i18n::t("Set up"), "openAssistant")));
                hide_at = Some(Instant::now() + Duration::from_secs(8));
                continue;
            } else {
                match brain.respond(&app, &question) {
                    Ok(r) if r.text.is_empty() && r.acted => "✓".to_string(),
                    Ok(r) if r.text.is_empty() => crate::i18n::t("I have no answer to that."),
                    Ok(r) => r.text,
                    Err(err) => {
                        let name = crate::brain_ai::active_name().unwrap_or("AI");
                        let text = if crate::brain_ai::is_limit(&err) {
                            crate::i18n::tf("{name} has reached its limit for now. Try again later, or add another AI in Settings.", &[("name", name)])
                        } else {
                            crate::i18n::tf("I couldn't reach {name}: {error}", &[("name", name), ("error", err.trim())])
                        };
                        test_step(&app, "answer", false, &text);
                        tell(&app, &question, text, Some((crate::i18n::t("Settings"), "openAssistant")));
                        hide_at = Some(Instant::now() + Duration::from_secs(8));
                        continue;
                    }
                }
            };
            crate::perf::end();
            test_step(&app, "answer", true, &answer);
            if answer == "✓" {
                replied(&app, &question);
                show(&app, Some(VoiceView { phase: "speaking".into(), heard: question, answer }));
                test_step(&app, "spoken", true, "");
                hide_at = Some(Instant::now() + Duration::from_secs(5));
                continue;
            }
            show(&app, Some(VoiceView { phase: "speaking".into(), heard: question.clone(), answer: answer.clone() }));
            speak(&app, &answer);
            test_step(&app, "spoken", true, "");
            replied(&app, &question);
            vad.reset();
            // Drop what the microphone heard of Groovy's own voice.
            while rx.try_recv().is_ok() {}
            if answer.trim_end().ends_with('?') {
                mode = Mode::FollowUp { until: Instant::now() + Duration::from_secs(8) };
                vad.hangover = 40;
                vad.short_extra = 0;
                show(&app, Some(VoiceView { phase: "listening".into(), heard: String::new(), answer }));
            } else {
                hide_at = Some(Instant::now() + Duration::from_secs(6));
            }
        }
    }
    capture.stop();
    show(&app, None);
}

// ── Status and the test (Control Centre → Hey Groovy, quick settings) ──────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OkStatus {
    /// Switched on in Settings.
    pub on: bool,
    pub listening: bool,
    pub speech: bool,
    /// The microphone it listens to (or would), and why it didn't open.
    pub mic: String,
    pub mic_error: Option<String>,
    /// The AI that answers first, if any.
    pub ai: Option<String>,
}

#[tauri::command]
pub fn okgroovy_status(app: AppHandle) -> OkStatus {
    let (prefs_on, mic_pref) = crate::flow::get(&app)
        .map(|f| {
            let s = f.store.lock().unwrap();
            (s.prefs.voice, s.prefs.mic.clone())
        })
        .unwrap_or_default();
    let (mut mic, mic_error) = MIC.lock().unwrap().clone();
    if mic.is_empty() {
        mic = if mic_pref.is_empty() {
            audio::input_devices().into_iter().find(|d| d.default).map(|d| d.name).unwrap_or_default()
        } else {
            mic_pref
        };
    }
    OkStatus {
        on: prefs_on,
        listening: is_listening(),
        speech: speech::is_ready(),
        mic,
        mic_error,
        ai: crate::brain_ai::active_name().map(str::to_string),
    }
}

/// "Test Hey Groovy": the next « Hey Groovy » reports each step for 30 seconds.
#[tauri::command]
pub fn okgroovy_test() -> Result<(), String> {
    if !is_listening() {
        return Err(if !speech::is_ready() {
            crate::i18n::t("Download the speech model first.")
        } else if MIC.lock().unwrap().1.is_some() {
            crate::i18n::t("The microphone didn't open: choose another one.")
        } else {
            crate::i18n::t("Turn on « Hey Groovy » first.")
        });
    }
    *TEST_UNTIL.lock().unwrap() = Some(Instant::now() + Duration::from_secs(30));
    Ok(())
}

// ── Speaking ──────────────────────────────────────────────────────────────────

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Say {
    id: u64,
    text: String,
    lang: Option<&'static str>,
    /// Groovy's voice (Fish Audio's MP3, Kokoro's WAV) or ElevenLabs' MP3, base64.
    audio: Option<String>,
    mime: Option<&'static str>,
    gender: String,
}

/// Says `text` and returns once it is said (or after a sensible time).
fn speak(app: &AppHandle, text: &str) {
    let (output, gender) = crate::flow::get(app)
        .map(|f| {
            let p = &f.store.lock().unwrap().prefs;
            // Round 4B item 3: ElevenLabs only in the cloud voice mode; else Windows' own voice.
            let output = if p.voice_output == "elevenlabs" && !p.cloud_voice() { "system".to_string() } else { p.voice_output.clone() };
            (output, p.voice_gender.clone())
        })
        .unwrap_or_else(|| ("system".into(), "female".into()));
    if output == "off" {
        std::thread::sleep(Duration::from_millis(1500));
        return;
    }
    // Groovy's voice (Fish Audio, then Kokoro) sentence by sentence: the
    // next sentence is made while this one plays, so the first words come
    // quickly (round 3B item 8c). Without either, the whole answer goes as
    // before: ElevenLabs or the system voice in the island.
    let sentences = split_sentences(text);
    let (tx, rx) = mpsc::channel::<(String, Option<crate::speech::tts::Audio>)>();
    let app2 = app.clone();
    let first = crate::speech::tts::synthesize(app, &sentences[0]);
    if first.is_none() {
        let audio = if output == "elevenlabs" { elevenlabs(text, &gender) } else { None };
        say_one(app, text, audio, Some("audio/mpeg"), &gender);
        return;
    }
    let rest: Vec<String> = sentences[1..].to_vec();
    let _ = tx.send((sentences[0].clone(), first));
    std::thread::spawn(move || {
        for s in rest {
            let audio = crate::speech::tts::synthesize(&app2, &s);
            if tx.send((s, audio)).is_err() {
                return;
            }
        }
    });
    for (sentence, audio) in rx {
        let (data, mime) = match audio {
            Some(a) => (Some(a.bytes), Some(a.mime)),
            None => (None, None),
        };
        say_one(app, &sentence, data, mime, &gender);
    }
}

/// Whether the native island answers what the web island's page would (Rust UI stage 6):
/// it stands in and the web island isn't open.
pub fn native_answers() -> bool {
    #[cfg(windows)]
    {
        crate::native_island::active() && !crate::native_island::web_open()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Sends one piece to the island and waits until it has been said. With the native island,
/// played here (Windows' own voice when there is no audio), so no web island wakes for it.
fn say_one(app: &AppHandle, text: &str, audio: Option<Vec<u8>>, mime: Option<&'static str>, gender: &str) {
    if native_answers() {
        let played = audio.is_some_and(|a| crate::speech::tts::play_bytes(a, mime.unwrap_or("audio/mpeg")));
        if !played && !crate::speech::tts::say_with_system(text, wake::speech_lang(text), gender) {
            crate::log::voice("« Hey Groovy »: nothing could speak natively (no voice, no audio device)");
        }
        return;
    }
    let audio = audio.map(|a| base64(&a));
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    pending().lock().unwrap().insert(id, tx);
    let _ = app.emit_to(crate::island::WINDOW_LABEL, "voice-say", Say { id, text: text.into(), lang: wake::speech_lang(text), audio, mime, gender: gender.into() });
    let words = crate::flow::text::word_count(text) as u64;
    let _ = rx.recv_timeout(Duration::from_millis(4000 + words * 600));
    pending().lock().unwrap().remove(&id);
}

/// An answer cut after each sentence (never empty).
pub fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        let end = matches!(c, '.' | '!' | '?' | '。' | '！' | '？');
        let next_space = chars.get(i + 1).is_none_or(|n| n.is_whitespace());
        // "9.05" or "v1.0" are not the end of a sentence.
        if end && next_space && cur.trim().chars().count() > 1 {
            out.push(cur.trim().to_string());
            cur.clear();
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    if out.is_empty() {
        out.push(text.trim().to_string());
    }
    out
}

/// The island says it has finished speaking (`id`), or the island answers a question.
#[tauri::command]
pub fn voice_done(id: u64, text: Option<String>) {
    if let Some(tx) = pending().lock().unwrap().remove(&id) {
        let _ = tx.send(text.unwrap_or_default());
    }
}

/// Where the webview has no voice (WebKitGTK often): speech-dispatcher or
/// espeak-ng, when installed.
#[tauri::command]
pub async fn voice_say_native(text: String, lang: Option<String>) -> bool {
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            let lang = lang.unwrap_or_default();
            let short = lang.split('-').next().unwrap_or("").to_string();
            if let Some(spd) = crate::platform::find_on_path("spd-say") {
                let mut cmd = std::process::Command::new(spd);
                cmd.arg("-w");
                if !short.is_empty() {
                    cmd.args(["-l", &short]);
                }
                return cmd.arg(&text).status().is_ok_and(|s| s.success());
            }
            if let Some(espeak) = crate::platform::find_on_path("espeak-ng") {
                let mut cmd = std::process::Command::new(espeak);
                if !short.is_empty() {
                    cmd.args(["-v", &short]);
                }
                return cmd.arg(&text).status().is_ok_and(|s| s.success());
            }
            false
        }
        #[cfg(windows)]
        {
            let _ = (text, lang);
            false
        }
    })
    .await
    .unwrap_or(false)
}

/// ElevenLabs' MP3 for `text`, with the user's key; None and the system voice speaks.
fn elevenlabs(text: &str, gender: &str) -> Option<Vec<u8>> {
    let key = crate::secrets::get("elevenlabs-api-key")?;
    tauri::async_runtime::block_on(async {
        let client = reqwest::Client::builder().timeout(Duration::from_secs(10)).build().ok()?;
        let voices: Value = client.get("https://api.elevenlabs.io/v1/voices").header("xi-api-key", &key).send().await.ok()?.json().await.ok()?;
        let voice = pick_voice(voices["voices"].as_array()?, gender)?;
        let response = client
            .post(format!("https://api.elevenlabs.io/v1/text-to-speech/{voice}?output_format=mp3_44100_128"))
            .header("xi-api-key", &key)
            .header("accept", "audio/mpeg")
            .json(&json!({ "text": text, "model_id": "eleven_flash_v2_5" }))
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            crate::log::line(format!("voice: ElevenLabs {}", response.status()));
            return None;
        }
        Some(response.bytes().await.ok()?.to_vec())
    })
}

/// First English voice of the gender (a young one first for a man); else any
/// voice of the gender; else the first one. Same choice as the Mac.
pub fn pick_voice(voices: &[Value], gender: &str) -> Option<String> {
    let label = |v: &Value, k: &str| v["labels"][k].as_str().unwrap_or("").to_lowercase();
    let english = |v: &Value| {
        let lang = label(v, "language");
        if !lang.is_empty() {
            return lang.starts_with("en");
        }
        let accent = label(v, "accent");
        accent.is_empty() || ["american", "british", "australian", "irish", "english", "us", "uk"].iter().any(|a| accent.contains(a))
    };
    let of_gender: Vec<&Value> = voices.iter().filter(|v| label(v, "gender") == gender).collect();
    let english_ones: Vec<&&Value> = of_gender.iter().filter(|v| english(v)).collect();
    let young = if gender == "male" { english_ones.iter().find(|v| label(v, "age").contains("young")).copied() } else { None };
    let v = young.or_else(|| english_ones.first().copied()).copied().or_else(|| of_gender.first().copied()).or_else(|| voices.first())?;
    v["voice_id"].as_str().map(String::from)
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

// ── The tools ─────────────────────────────────────────────────────────────────

/// Asks the island (it knows the pills and the services' data) and waits for its answer.
pub fn ask_island(app: &AppHandle, kind: &str, input: Value) -> Option<String> {
    // Rust UI stage 6: the native island knows the pills and the services' data too.
    #[cfg(windows)]
    if native_answers() {
        return Some(crate::native_island::voiceask::answer(app, kind, &input));
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    pending().lock().unwrap().insert(id, tx);
    let _ = app.emit_to(crate::island::WINDOW_LABEL, "voice-ask", json!({ "id": id, "kind": kind, "input": input }));
    let answer = rx.recv_timeout(Duration::from_secs(5)).ok();
    pending().lock().unwrap().remove(&id);
    answer
}

/// Runs one of Claude's tools: what goes back to Claude, and whether something changed.
pub fn run_tool(app: &AppHandle, name: &str, input: &Value) -> (String, bool) {
    crate::perf::mark("action");
    match name {
        "pills" => {
            let answer = ask_island(app, "pills", input.clone()).unwrap_or_else(|| "the island did not answer".into());
            let acted = input["action"].as_str() != Some("list") && !answer.contains("unknown");
            (answer, acted)
        }
        "service_info" => (ask_island(app, "info", json!({})).unwrap_or_else(|| "no data".into()), false),
        "music" => music(app, input),
        "skills" => crate::skills::manage::voice_tool(app, input),
        "open_app" => open_app(input["name"].as_str().unwrap_or("")),
        "pc" => {
            use crate::pc::{Action, Change, Discord, WindowHow};
            let text = |k: &str| input[k].as_str().unwrap_or("").trim().to_string();
            let level = input["level"].as_u64().map(|n| n.min(100) as u8);
            let change = match (input["change"].as_str(), level) {
                (Some("up"), _) => Change::Up,
                (Some("down"), _) => Change::Down,
                (Some("mute"), _) => Change::Mute,
                (Some("unmute"), _) => Change::Unmute,
                (_, Some(n)) => Change::Set(n),
                _ => Change::Up,
            };
            let app = (!text("app").is_empty()).then(|| text("app"));
            let on = input["on"].as_bool().unwrap_or(true);
            let action = match input["action"].as_str().unwrap_or("") {
                "switch_to" => Action::SwitchTo(text("app")),
                "close" => Action::Close(text("app")),
                "minimise" => Action::Window { app, how: WindowHow::Minimise },
                "maximise" => Action::Window { app, how: WindowHow::Maximise },
                "snap_left" => Action::Window { app, how: WindowHow::SnapLeft },
                "snap_right" => Action::Window { app, how: WindowHow::SnapRight },
                "other_monitor" => Action::Window { app, how: WindowHow::OtherMonitor },
                "volume" => match level {
                    Some(n) => Action::Volume(n),
                    None => return ("volume needs a level from 0 to 100".into(), false),
                },
                "app_volume" => Action::AppVolume { app: text("app"), change },
                "output_device" => Action::OutputDevice,
                "discord_open" => Action::Discord(Discord::Open),
                "discord_mute" => Action::Discord(Discord::Mute),
                "discord_deafen" => Action::Discord(Discord::Deafen),
                "discord_unmute" => Action::Discord(Discord::SetMute(false)),
                "discord_undeafen" => Action::Discord(Discord::SetDeaf(false)),
                "discord_who" => Action::Discord(Discord::Who),
                "discord_leave" => Action::Discord(Discord::Leave),
                "discord_speaking" => Action::Discord(Discord::Speaking),
                "discord_join" => Action::Discord(Discord::Join(text("text"))),
                "discord_read" => Action::Discord(Discord::Read),
                "discord_link" => Action::Discord(Discord::Link(text("url"))),
                "spotify_play" => Action::SpotifyPlay(text("text")),
                "open_recent" => Action::OpenRecent((!text("text").is_empty()).then(|| text("text"))),
                "dark_mode" => Action::Theme { dark: true },
                "light_mode" => Action::Theme { dark: false },
                "do_not_disturb" => Action::DoNotDisturb,
                "night_light" => Action::NightLight,
                "wifi" => Action::Radio { wifi: true, on },
                "bluetooth" => Action::Radio { wifi: false, on },
                "brightness" => Action::Brightness(change),
                "set_clipboard" => Action::SetClipboard(text("text")),
                "type" => Action::Type(text("text")),
                "memory_use" => Action::MemoryUse,
                other => return (format!("unknown pc action {other}"), false),
            };
            match crate::tools::handle(crate::tools::Call::Pc(action)) {
                (answer, None) => (answer, true),
                (question, Some(_)) => (format!("Needs the user's permission first: {question}"), false),
            }
        }
        "browser" => {
            use crate::browser::Action;
            use crate::tools::Call;
            let text = |k: &str| input[k].as_str().unwrap_or("").trim().to_string();
            let call = match input["action"].as_str().unwrap_or("") {
                "open" => {
                    let url = text("url");
                    Call::OpenUrl(if url.starts_with("http://") || url.starts_with("https://") { url } else { format!("https://{url}") })
                }
                "search" => Call::WebSearch(text("query")),
                "new_tab" => Call::Browser(Action::NewTab),
                "close_tab" => Call::Browser(Action::CloseTab),
                "back" => Call::Browser(Action::Back),
                "forward" => Call::Browser(Action::Forward),
                "reload" => Call::Browser(Action::Reload),
                "next_tab" => Call::Browser(Action::NextTab),
                "previous_tab" => Call::Browser(Action::PreviousTab),
                "page" => Call::Browser(Action::Page),
                "press" => Call::Browser(Action::Press(text("name"))),
                other => return (format!("unknown browser action {other}"), false),
            };
            match crate::tools::handle(call) {
                (answer, None) => (answer, true),
                (question, Some(_)) => (format!("Needs the user's permission first: {question}"), false),
            }
        }
        "prepare_email" => {
            let to = input["recipient"].as_str().unwrap_or("").trim().to_string();
            if !to.contains('@') {
                return ("No email address: ask the user to spell it.".into(), false);
            }
            let enc = |s: &str| -> String {
                s.bytes()
                    .map(|b| match b {
                        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
                        _ => format!("%{b:02X}"),
                    })
                    .collect()
            };
            let url = format!(
                "mailto:{}?subject={}&body={}",
                enc(&to).replace("%40", "@"),
                enc(input["subject"].as_str().unwrap_or("")),
                enc(input["body"].as_str().unwrap_or(""))
            );
            crate::platform::open_url(&url);
            (format!("The mail app opened with the email to {to}. Nothing is sent until the user sends it."), true)
        }
        _ => (format!("unknown tool {name}"), false),
    }
}

fn music(app: &AppHandle, input: &Value) -> (String, bool) {
    let action = input["action"].as_str().unwrap_or("");
    let (control, value) = match action {
        "play_pause" => ("playPause", None),
        "next" => ("next", None),
        "previous" => ("previous", None),
        "set_volume" => ("volume", Some(input["volume"].as_f64().unwrap_or(50.0).clamp(0.0, 100.0))),
        "search" => {
            let q = input["query"].as_str().unwrap_or("").trim();
            if q.is_empty() {
                return ("missing query".into(), false);
            }
            let encoded: String = q.chars().map(|c| if c.is_alphanumeric() { c.to_string() } else { "%20".into() }).collect();
            crate::platform::open_url(&format!("spotify:search:{encoded}"));
            return (format!("Spotify opened on a search for {q}: the user picks what to play."), true);
        }
        _ => return ("unknown action".into(), false),
    };
    let app2 = app.clone();
    let done = tauri::async_runtime::block_on(crate::spotify::spotify_control(app2, control.into(), value));
    if done {
        ("done".into(), true)
    } else {
        ("Spotify is not running or not playing: tell the user to open it.".into(), false)
    }
}

/// Opens an app whose name matches: a Start menu shortcut on Windows, a
/// .desktop entry on Linux. Nothing else is ever run.
fn open_app(name: &str) -> (String, bool) {
    let wanted = wake::normalize(name);
    if wanted.is_empty() {
        return ("no name".into(), false);
    }
    match find_app(&wanted) {
        Some((label, launch)) => {
            launch();
            (format!("{label} opened"), true)
        }
        None => (format!("No app named {name} on this computer."), false),
    }
}

#[cfg(windows)]
fn find_app(wanted: &str) -> Option<(String, Box<dyn FnOnce()>)> {
    let mut roots = Vec::new();
    if let Some(p) = std::env::var_os("APPDATA") {
        roots.push(std::path::PathBuf::from(p).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    if let Some(p) = std::env::var_os("ProgramData") {
        roots.push(std::path::PathBuf::from(p).join("Microsoft\\Windows\\Start Menu\\Programs"));
    }
    let mut best: Option<(usize, std::path::PathBuf)> = None;
    let mut stack = roots;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                let stem = wake::normalize(&path.file_stem().unwrap_or_default().to_string_lossy());
                let score = if stem == wanted { 0 } else if stem.starts_with(wanted) { 1 } else if stem.contains(wanted) { 2 } else { continue };
                if best.as_ref().is_none_or(|(s, p)| score < *s || (score == *s && path.as_os_str().len() < p.as_os_str().len())) {
                    best = Some((score, path));
                }
            }
        }
    }
    let (_, path) = best?;
    let label = path.file_stem()?.to_string_lossy().to_string();
    Some((label, Box::new(move || crate::platform::reveal_folder(&path.to_string_lossy()))))
}

#[cfg(target_os = "linux")]
fn find_app(wanted: &str) -> Option<(String, Box<dyn FnOnce()>)> {
    let mut dirs = vec![std::path::PathBuf::from("/usr/share/applications"), std::path::PathBuf::from("/var/lib/flatpak/exports/share/applications")];
    dirs.push(crate::platform::home_dir().join(".local/share/applications"));
    dirs.push(crate::platform::home_dir().join(".local/share/flatpak/exports/share/applications"));
    let mut best: Option<(usize, String, String)> = None;
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let path = e.path();
            if path.extension().is_none_or(|x| x != "desktop") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            if text.lines().any(|l| l.trim() == "NoDisplay=true") {
                continue;
            }
            let Some(app_name) = text.lines().find_map(|l| l.strip_prefix("Name=")).map(str::trim) else { continue };
            let n = wake::normalize(app_name);
            let score = if n == wanted { 0 } else if n.starts_with(wanted) { 1 } else if n.contains(wanted) { 2 } else { continue };
            let id = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
            if best.as_ref().is_none_or(|(s, _, _)| score < *s) {
                best = Some((score, app_name.to_string(), id));
            }
        }
    }
    let (_, label, id) = best?;
    Some((label, Box::new(move || {
        let _ = std::process::Command::new("gtk-launch").arg(&id).spawn();
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_listener_sends_a_wake_to_whoever_is_on() {
        use super::{island_voice_of, route, IslandVoice, Route};
        assert_eq!(island_voice_of(false, true), None);
        assert_eq!(island_voice_of(true, false), Some(IslandVoice::Question));
        assert_eq!(island_voice_of(true, true), Some(IslandVoice::Conversation));
        assert_eq!(route(false, None), None, "nothing is on: nothing listens");
        assert_eq!(route(true, None), Some(Route::Commands));
        assert_eq!(route(true, Some(IslandVoice::Conversation)), Some(Route::Commands), "commands win, and can start a conversation");
        assert_eq!(route(false, Some(IslandVoice::Question)), Some(Route::Chat));
        assert_eq!(route(false, Some(IslandVoice::Conversation)), Some(Route::Conversation));
    }

    #[test]
    fn answers_are_spoken_sentence_by_sentence() {
        assert_eq!(split_sentences("It's 9.05 now. Shall I set a timer? Done!"), vec!["It's 9.05 now.", "Shall I set a timer?", "Done!"]);
        assert_eq!(split_sentences("No full stop"), vec!["No full stop"]);
        assert_eq!(split_sentences(""), vec![""]);
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b""), "");
    }

    #[test]
    fn the_voice_is_picked_like_on_the_mac() {
        let voices: Vec<Value> = serde_json::from_str(r#"[
            {"voice_id":"a","labels":{"gender":"male","accent":"american","age":"middle aged"}},
            {"voice_id":"b","labels":{"gender":"male","accent":"british","age":"young"}},
            {"voice_id":"c","labels":{"gender":"female","accent":"american"}},
            {"voice_id":"d","labels":{"gender":"female","language":"fr"}}
        ]"#).unwrap();
        assert_eq!(pick_voice(&voices, "male").as_deref(), Some("b"));
        assert_eq!(pick_voice(&voices, "female").as_deref(), Some("c"));
        assert_eq!(pick_voice(&[], "female"), None);
    }
}

/// With the models downloaded: `GROOVY_TEST_WAKE_WAV=… cargo test -- --ignored wake_in`.
#[cfg(test)]
mod with_models {
    #[test]
    #[ignore]
    fn hears_the_wake_phrase_in_a_recording() {
        let path = std::env::var("GROOVY_TEST_WAKE_WAV").expect("GROOVY_TEST_WAKE_WAV");
        let bytes = std::fs::read(&path).unwrap();
        let rate = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
        let pcm: Vec<f32> = bytes[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        let mut r = crate::speech::audio::Resampler::new(rate);
        let mut samples = Vec::new();
        r.process(&pcm, &mut samples);
        let mut vad = super::wake::Vad::default();
        let mut heard = Vec::new();
        for chunk in samples.chunks(1600) {
            for segment in vad.feed(chunk) {
                let text = crate::speech::transcribe(&segment).expect("models").text;
                println!("segment {:.2} s: {text}", segment.len() as f32 / 16_000.0);
                heard.push(super::wake::after_wake(&text));
            }
        }
        println!("{heard:?}");
        assert!(heard.iter().any(|h| h.as_deref().is_some_and(|q| !q.is_empty())));
    }
}

/// Round 4B item 4: the listener's CPU and the reply's local times, logged in CI
/// (`cargo test -p groovy listening_cpu_and_reply_times -- --ignored --nocapture`,
/// after the models are downloaded). The audio is fed faster than real time through
/// the same energy detector and spotter the listener runs; CPU is this process's
/// CPU time per second of audio, as a share of the whole machine.
#[cfg(test)]
mod timings {
    use std::time::Instant;

    fn cpu_ms() -> u64 {
        let mut sys = sysinfo::System::new();
        let pid = sysinfo::Pid::from_u32(std::process::id());
        sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
        sys.process(pid).map_or(0, |p| p.accumulated_cpu_time())
    }

    fn clip(name: &str) -> Vec<f32> {
        let bytes = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/audio").join(name)).unwrap();
        let data = bytes.windows(4).position(|w| w == b"data").unwrap() + 8;
        bytes[data..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
    }

    /// Room noise, about -50 dBFS, the same every run.
    fn noise(seconds: f32, seed: &mut u32) -> Vec<f32> {
        (0..(seconds * 16_000.0) as usize)
            .map(|_| {
                *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((*seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.01
            })
            .collect()
    }

    /// Feeds `audio` in 30 ms frames; returns CPU ms and, per stretch handed on,
    /// (sample where it was handed on, whether the spotter heard a wake phrase, its ms).
    fn listen(spotter: &crate::speech::kws::Spotter, audio: &[f32]) -> (u64, Vec<(usize, bool, f64)>) {
        let mut vad = super::wake::Vad::default();
        let mut out = Vec::new();
        let cpu = cpu_ms();
        for (i, chunk) in audio.chunks(super::wake::FRAME).enumerate() {
            for segment in vad.feed(chunk) {
                if segment.len() < 16_000 * 35 / 100 {
                    continue;
                }
                let t = Instant::now();
                let hit = spotter.heard(&segment).is_some();
                out.push(((i + 1) * super::wake::FRAME, hit, t.elapsed().as_secs_f64() * 1000.0));
            }
        }
        (cpu_ms() - cpu, out)
    }

    #[test]
    #[ignore]
    fn listening_cpu_and_reply_times() {
        let mut lines = Vec::new();
        let mut say = |line: String| {
            println!("{line}");
            lines.push(line);
        };
        let client = crate::speech::download_client().unwrap();
        tauri::async_runtime::block_on(crate::speech::kws::download(&client)).expect("the spotter downloads");
        let spotter = crate::speech::kws::Spotter::load().expect("the spotter loads");
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let share = |cpu: u64, seconds: f64| cpu as f64 / 1000.0 / seconds / cores * 100.0;
        let mut seed = 7;
        // P2: a quiet room for 60 s.
        let quiet = noise(60.0, &mut seed);
        let (cpu, stretches) = listen(&spotter, &quiet);
        let p2 = share(cpu, 60.0);
        say(format!("P2 listening, room quiet: {p2:.2} % of the machine ({} stretches handed on; target at most 1.0 %)", stretches.len()));
        // P3: someone talking for 60 s, no wake phrase.
        let mut talk = Vec::new();
        while talk.len() < 60 * 16_000 {
            for name in ["not-wake.wav", "dictation.wav"] {
                talk.extend(clip(name));
                talk.extend(noise(0.4, &mut seed));
            }
        }
        talk.truncate(60 * 16_000);
        let (cpu, stretches) = listen(&spotter, &talk);
        let p3 = share(cpu, 60.0);
        say(format!("P3 listening, someone talking: {p3:.2} % ({} stretches, {} heard as a wake; target at most 3.0 %)", stretches.len(), stretches.iter().filter(|s| s.1).count()));
        // P4: end of the wake phrase to the moment the spotter has said yes (the listening cue follows at once).
        let mut p4 = Vec::new();
        for name in ["hey-groovy-time.wav", "hey-groovy-time.wav", "hey-groovy-time.wav"] {
            let mut audio = noise(0.5, &mut seed);
            audio.extend(clip(name));
            let end = audio.len();
            audio.extend(noise(2.0, &mut seed));
            let (_, stretches) = listen(&spotter, &audio);
            if let Some((at, _, ms)) = stretches.iter().find(|s| s.1 && s.0 >= end) {
                p4.push((*at - end) as f64 / 16.0 + ms);
            }
        }
        p4.sort_by(|a, b| a.total_cmp(b));
        say(format!("P4 wake response: {} ms (end of the clip to the spotter's yes; target at most 500 ms p95)", p4.iter().map(|v| format!("{v:.0}")).collect::<Vec<_>>().join(", ")));
        // P6: end of speech to transcript (today's model), plus the light voice's first clause.
        tauri::async_runtime::block_on(crate::speech::fetch(crate::speech::whisper_set(crate::voice::DEFAULT_MODEL).unwrap(), &mut |_| {})).expect("Whisper downloads");
        tauri::async_runtime::block_on(crate::speech::fetch(&crate::speech::tts::LIGHT, &mut |_| {})).expect("the light voice downloads");
        let _ = crate::voice::transcribe_blocking(crate::voice::DEFAULT_MODEL, Some("en"), &clip("dictation.wav"));
        let _ = crate::speech::tts::offline_at(crate::speech::tts::Offline::Light, "Hello.", "female", 1.0);
        let mut p6 = Vec::new();
        for _ in 0..3 {
            let t = Instant::now();
            let heard = crate::voice::transcribe_blocking(crate::voice::DEFAULT_MODEL, Some("en"), &clip("hey-groovy-time.wav")).unwrap();
            let transcript = t.elapsed().as_secs_f64();
            let t = Instant::now();
            crate::speech::tts::offline_at(crate::speech::tts::Offline::Light, "It's a quarter past three,", "female", 1.0).expect("the light voice speaks");
            let clause = t.elapsed().as_secs_f64();
            assert!(heard.to_lowercase().contains("time"), "{heard}");
            p6.push((transcript, clause));
        }
        let p6_sum: Vec<f64> = p6.iter().map(|(a, b)| a + b).collect();
        say(format!("P6 local parts (models loaded): {} s (transcript + first clause: {}; target at most 1.0 s)", p6_sum.iter().map(|v| format!("{v:.2}")).collect::<Vec<_>>().join(", "), p6.iter().map(|(a, b)| format!("{a:.2}+{b:.2}")).collect::<Vec<_>>().join(", ")));
        // P7: with a stub cloud brain that answers in 500 ms; the audio device's start is not counted.
        let mut p7: Vec<f64> = p6_sum.iter().map(|v| v + 0.5).collect();
        p7.sort_by(|a, b| a.total_cmp(b));
        say(format!("P7 end of speech to first sound, stub brain 500 ms: {:.2} s p50 (target at most 2.5 s)", p7[p7.len() / 2]));
        // Listen → release → speak (Dec 2026, speech/helper.rs): before each model works, the
        // other's pages are handed back to Windows, so they fault back in on use. Here both
        // models share one process, so both are trimmed each time: an upper bound on the cost.
        let mut p6r = Vec::new();
        for _ in 0..3 {
            let t = Instant::now();
            crate::resources::ceiling::give_back();
            let heard = crate::voice::transcribe_blocking(crate::voice::DEFAULT_MODEL, Some("en"), &clip("hey-groovy-time.wav")).unwrap();
            let transcript = t.elapsed().as_secs_f64();
            let t = Instant::now();
            crate::resources::ceiling::give_back();
            crate::speech::tts::offline_at(crate::speech::tts::Offline::Light, "It's a quarter past three,", "female", 1.0).expect("the light voice speaks");
            let clause = t.elapsed().as_secs_f64();
            assert!(heard.to_lowercase().contains("time"), "{heard}");
            p6r.push((transcript, clause));
        }
        let p6r_sum: Vec<f64> = p6r.iter().map(|(a, b)| a + b).collect();
        say(format!("P6 with listen → release → speak (pages handed back before each step; upper bound): {} s (transcript + first clause: {})", p6r_sum.iter().map(|v| format!("{v:.2}")).collect::<Vec<_>>().join(", "), p6r.iter().map(|(a, b)| format!("{a:.2}+{b:.2}")).collect::<Vec<_>>().join(", ")));
        let mut p7r: Vec<f64> = p6r_sum.iter().map(|v| v + 0.5).collect();
        p7r.sort_by(|a, b| a.total_cmp(b));
        say(format!("P7 with listen → release → speak, stub brain 500 ms: {:.2} s p50 (target at most 2.5 s)", p7r[p7r.len() / 2]));
        // Kept for CI's log and artifact: groovy-timings.txt in the temp folder.
        let _ = std::fs::write(std::env::temp_dir().join("groovy-timings.txt"), lines.join("\n"));
    }
}
