// The native call and dictation at work (Windows): the microphone, one turn
// at a time, the answer read aloud sentence by sentence as it streams in, Stop
// talking, Mute, End. All of it ends with the call: no thread, timer or
// microphone is left behind.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Listener, Manager};

use super::voice::{self, next_state, BargeIn, CallEvent, CallState, LevelMeter, Listener as Ears, Turn};
use super::CallBar;
use crate::i18n::t;
use crate::native_island::chat;
use crate::speech::audio;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Call,
    Dictate,
}

enum Cmd {
    Frame(Vec<f32>),
    Heard(Result<String, String>),
    Delta(String),
    Answer(Option<String>),
    SaidOne(u64),
    /// Instant voice's model said something (instant.rs).
    Live(super::instant::Ev),
    Mute,
    Interrupt,
    End,
}

struct Live {
    mode: Mode,
    tx: mpsc::Sender<Cmd>,
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);
/// Bumped by Stop talking and the end: sentences queued before it are dropped.
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// The chat-delta listener, set once; it forwards only while a call waits for an answer.
static AWAITING: AtomicBool = AtomicBool::new(false);

pub fn mode() -> Option<Mode> {
    LIVE.lock().unwrap().as_ref().map(|l| l.mode)
}

fn send(c: Cmd) {
    if let Some(l) = LIVE.lock().unwrap().as_ref() {
        let _ = l.tx.send(c);
    }
}

pub fn mute() {
    send(Cmd::Mute);
}

pub fn interrupt() {
    send(Cmd::Interrupt);
}

/// Hangs up, or stops a dictation.
pub fn end() {
    send(Cmd::End);
}

/// Starts a call or a dictation; false if one runs already (the button then ends it).
pub fn start(app: &AppHandle, mode: Mode) -> bool {
    let mut live = LIVE.lock().unwrap();
    if live.is_some() {
        return false;
    }
    static DELTAS: std::sync::Once = std::sync::Once::new();
    DELTAS.call_once(|| {
        app.listen_any("chat-delta", |event| {
            if AWAITING.load(Ordering::SeqCst) {
                if let Ok(text) = serde_json::from_str::<String>(event.payload()) {
                    send(Cmd::Delta(text));
                }
            }
        });
    });
    let (tx, rx) = mpsc::channel();
    *live = Some(Live { mode, tx: tx.clone() });
    drop(live);
    let app = app.clone();
    let _ = std::thread::Builder::new().name("groovy-native-call".into()).spawn(move || {
        run(&app, mode, tx, rx);
        LIVE.lock().unwrap().take();
    });
    true
}

/// The microphone picked for dictation (Settings → Voice), as the web call opens it.
fn open_mic(app: &AppHandle, tx: mpsc::Sender<Cmd>) -> Result<audio::Capture, String> {
    let mic = crate::flow::get(app).map(|f| f.store.lock().unwrap().prefs.mic.clone()).unwrap_or_default();
    let mut buf: Vec<f32> = Vec::with_capacity(voice::FRAME * 2);
    audio::Capture::start(audio::Source::Mic(if mic.is_empty() { None } else { Some(mic) }), move |s| {
        buf.extend_from_slice(s);
        while buf.len() >= voice::FRAME {
            let _ = tx.send(Cmd::Frame(buf.drain(..voice::FRAME).collect()));
        }
    })
}

fn transcribe(app: &AppHandle, pcm: Vec<f32>, tx: mpsc::Sender<Cmd>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let samples = crate::callmic::to_i16(&pcm);
        let r = crate::voice_transcribe(app.clone(), app.state::<crate::Shared>(), samples, false, None).await;
        let _ = tx.send(Cmd::Heard(r));
    });
}

/// One sentence in Groovy's own voice, or Windows' when none of his can (the web call's
/// speechSynthesis fallback). Blocks until it is said or stopped.
pub fn say_one(app: &AppHandle, sentence: String) {
    let lang = crate::okgroovy::wake::speech_lang(&sentence);
    let said = tauri::async_runtime::block_on(crate::speech::tts::tts_say(app.clone(), sentence.clone()));
    if said.is_none() {
        let gender = crate::flow::get(app).map(|f| f.store.lock().unwrap().prefs.voice_gender.clone()).unwrap_or_else(|| "female".into());
        if !crate::speech::tts::say_with_system(&sentence, lang, &gender) {
            crate::log::voice("native voice: none of Groovy's voices nor Windows' could speak (Settings → Speaking)");
        }
    }
}

/// A whole answer read aloud, sentence by sentence, as a call reads it (speak.ts).
pub fn say_answer(app: &AppHandle, md: &str) {
    let text = voice::speakable_steps(md);
    let (sentences, _) = voice::finished_sentences(&format!("{text}\n"), 0);
    for s in sentences {
        let s = voice::speakable(&s, 700);
        if !s.is_empty() {
            say_one(app, s);
        }
    }
}

/// Words heard by « Hey Groovy » for the call that is on (or just started): its next turn.
pub fn heard(text: String) {
    send(Cmd::Heard(Ok(text)));
}

/// One sentence after another in Groovy's own voice; each reports back when said.
fn speaker(app: &AppHandle, tx: mpsc::Sender<Cmd>) -> mpsc::Sender<(u64, String)> {
    let (stx, srx) = mpsc::channel::<(u64, String)>();
    let app = app.clone();
    let _ = std::thread::Builder::new().name("groovy-native-call-voice".into()).spawn(move || {
        for (generation, sentence) in srx {
            if generation == GENERATION.load(Ordering::SeqCst) {
                say_one(&app, sentence);
            }
            let _ = tx.send(Cmd::SaidOne(generation));
        }
    });
    stx
}

struct Call<'a> {
    app: &'a AppHandle,
    mode: Mode,
    bar: CallBar,
    state: CallState,
    heard: Option<String>,
    brain: String,
    reason: Option<String>,
    began: Instant,
    drawn: Instant,
    drawn_level: f32,
    /// The answer streaming in: what of it was queued, sentences queued and said.
    next: usize,
    queued: u32,
    said: u32,
    answered: bool,
    speak: bool,
    turns: Vec<(String, String)>,
}

impl Call<'_> {
    fn draw(&mut self) {
        self.bar.state = (self.mode == Mode::Call).then_some(self.state);
        self.bar.dictating = self.mode == Mode::Dictate;
        self.bar.speaking = self.state == CallState::Speaking;
        self.bar.secs = self.began.elapsed().as_secs();
        if self.mode == Mode::Call {
            self.bar.text = voice::stage_text(self.state, self.heard.as_deref(), &self.brain, self.reason.as_deref());
        }
        self.drawn = Instant::now();
        self.drawn_level = self.bar.level;
        chat::set_call(self.app, self.bar.clone());
    }

    fn event(&mut self, e: CallEvent) {
        self.state = next_state(self.state, e);
    }
}

fn run(app: &AppHandle, mode: Mode, tx: mpsc::Sender<Cmd>, rx: mpsc::Receiver<Cmd>) {
    let s = app.state::<crate::Shared>().settings.lock().unwrap().clone();
    let provider = crate::native_island::chat::model::provider(&s.chat_provider);
    let mut c = Call {
        app,
        mode,
        bar: CallBar::default(),
        state: CallState::Idle,
        heard: None,
        brain: voice::brain_name(&s.chat_provider, &s.assistant.local_model, provider.name),
        reason: None,
        began: Instant::now(),
        drawn: Instant::now(),
        drawn_level: 0.0,
        next: 0,
        queued: 0,
        said: 0,
        answered: false,
        speak: s.voice_speak,
        turns: Vec::new(),
    };
    let wait = if mode == Mode::Call { voice::CALL_TURN_WAIT } else { voice::DICTATE_WAIT };
    let mut ears = Ears::new(wait);
    let mut barge = BargeIn::default();
    let mut meter = LevelMeter::default();
    if mode == Mode::Call {
        crate::calls::voice_call_active(app.clone(), true);
        c.event(CallEvent::Start);
        crate::log::line(format!("native call started (brain {}, speech {})", c.brain, if c.speak { "on" } else { "off" }));
    } else {
        crate::log::line("native dictation started");
    }
    c.draw();
    let mic = match open_mic(app, tx.clone()) {
        Ok(m) => Some(m),
        Err(e) => {
            crate::log::voice(format!("native call: no microphone: {e}"));
            c.reason = Some(t("Groovy can't use the microphone."));
            c.event(CallEvent::Fail);
            c.draw();
            None
        }
    };
    let voice_tx = speaker(app, tx.clone());
    // Instant voice when chosen and keyed (a WebSocket, no WebRTC); Groovy's own voice if it
    // can't start, as the web call does.
    let live = if mode == Mode::Call && mic.is_some() {
        super::instant::Provider::of(&s.instant_voice).and_then(|p| {
            let tx2 = tx.clone();
            match super::instant::start(app, p, move |e| {
                let _ = tx2.send(Cmd::Live(e));
            }) {
                Ok(sess) => Some(sess),
                Err(e) => {
                    crate::log::voice(format!("native call: instant voice could not start ({e}); Groovy's own voice instead"));
                    None
                }
            }
        })
    } else {
        None
    };
    if let Some(l) = &live {
        c.brain = if l.provider == super::instant::Provider::Gemini { "Gemini Live".into() } else { "OpenAI Realtime".into() };
        c.draw();
    }
    let mut ending = mic.is_none() && mode == Mode::Dictate;
    while !ending {
        let cmd = match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(cmd) => Some(cmd),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(_) => break,
        };
        match cmd {
            None => {}
            Some(Cmd::End) => ending = true,
            Some(Cmd::Frame(f)) if live.is_some() => {
                let l = live.as_ref().unwrap();
                let p = voice::power(&f);
                c.bar.level = if c.state == CallState::Muted { 0.0 } else { meter.feed(p) };
                let speaking = l.speaking();
                // No echo cancelling here: while he speaks the microphone is held back unless
                // "Let me interrupt him" is on (headphones advised, as the setting says).
                if c.state != CallState::Muted && (!speaking || s.voice_interrupt) {
                    l.send(&f);
                }
                if c.state == CallState::Speaking && !speaking {
                    c.event(CallEvent::Spoke);
                    c.heard = None;
                    c.draw();
                }
            }
            Some(Cmd::Live(e)) => {
                use super::instant::Ev;
                let Some(l) = live.as_ref() else { continue };
                match e {
                    Ev::Ready | Ev::Groovy(_) => {}
                    Ev::You(t) => {
                        c.heard = Some(t);
                        if c.state == CallState::Listening {
                            c.event(CallEvent::Heard);
                        }
                        c.draw();
                    }
                    Ev::Audio(a) => {
                        if c.state != CallState::Muted {
                            l.play(a);
                            if c.state == CallState::Listening {
                                c.event(CallEvent::Heard);
                            }
                            if c.state == CallState::Processing {
                                c.event(CallEvent::Answered);
                                c.draw();
                            }
                        }
                    }
                    Ev::Interrupted => {
                        l.stop_voice();
                        if c.state == CallState::Speaking {
                            c.event(CallEvent::Interrupt);
                            c.draw();
                        }
                    }
                    Ev::Turn(you, him) => {
                        if !you.is_empty() || !him.is_empty() {
                            chat::basic_turn(app, you.clone(), him.clone());
                            if voice::is_end_phrase(&you) {
                                ending = true;
                            }
                            c.turns.push((you, him));
                        }
                    }
                    Ev::Closed(why) => match why {
                        Some(w) => {
                            crate::log::voice(format!("native call: instant voice ended: {w}"));
                            c.reason = Some(w);
                            c.event(CallEvent::Fail);
                            c.draw();
                        }
                        None => ending = true,
                    },
                }
            }
            Some(Cmd::Frame(f)) => {
                let p = voice::power(&f);
                c.bar.level = if c.state == CallState::Muted { 0.0 } else { meter.feed(p) };
                if c.state == CallState::Speaking && s.voice_interrupt && barge.feed(p, ears.noise()) {
                    let _ = tx.send(Cmd::Interrupt);
                }
                if c.state != CallState::Muted {
                    match ears.feed(&f) {
                        Turn::None => {}
                        Turn::Said(pcm) => {
                            c.heard = None;
                            if mode == Mode::Call {
                                c.event(CallEvent::Heard);
                            }
                            transcribe(app, pcm, tx.clone());
                            c.draw();
                        }
                        Turn::Quiet => {
                            // A long quiet ends a call or a dictation (the web call's "long silence").
                            crate::log::voice("native call: nothing said, ended");
                            ending = true;
                        }
                    }
                }
            }
            Some(Cmd::Heard(r)) => {
                let text = match r {
                    Ok(text) => text.trim().to_string(),
                    Err(e) => {
                        crate::log::voice(format!("native call: not heard: {e}"));
                        if mode == Mode::Call {
                            c.reason = Some(e.clone());
                            c.bar.fix = (!crate::speech::is_ready()).then_some(voice::Fix::Speech);
                            c.event(CallEvent::Fail);
                            c.draw();
                        }
                        String::new()
                    }
                };
                if mode == Mode::Dictate {
                    if !text.is_empty() {
                        chat::dictated(app, text);
                    }
                    ending = true;
                } else if c.state == CallState::Error {
                    // The bar says why, with its fix; End hangs up.
                } else if text.is_empty() {
                    c.event(CallEvent::Silent);
                    ears.listen(voice::CALL_TURN_WAIT);
                    c.draw();
                } else if voice::is_end_phrase(&text) {
                    ending = true;
                } else {
                    c.heard = Some(text.clone());
                    c.draw();
                    c.next = 0;
                    c.queued = 0;
                    c.said = 0;
                    c.answered = false;
                    if let Some(basic) = crate::calls::voice_basic(app.clone(), text.clone()) {
                        chat::basic_turn(app, text.clone(), basic.clone());
                        c.turns.push((text, basic.clone()));
                        let _ = tx.send(Cmd::Answer(Some(basic)));
                    } else {
                        AWAITING.store(true, Ordering::SeqCst);
                        let (app2, tx2) = (app.clone(), tx.clone());
                        std::thread::spawn(move || {
                            let reply = chat::spoken_turn(&app2, text.clone());
                            let _ = tx2.send(Cmd::Answer(reply.ok()));
                        });
                    }
                }
            }
            Some(Cmd::Delta(so_far)) => {
                if c.speak && !c.answered && matches!(c.state, CallState::Processing | CallState::Speaking) {
                    let text = voice::speakable_steps(&so_far);
                    let from = c.next.min(text.len());
                    if text.is_char_boundary(from) {
                        let (sentences, next) = voice::finished_sentences(&text, from);
                        c.next = next;
                        queue(&mut c, &voice_tx, sentences);
                    }
                }
            }
            Some(Cmd::Answer(reply)) => {
                AWAITING.store(false, Ordering::SeqCst);
                if c.state != CallState::Processing && c.state != CallState::Speaking && c.state != CallState::Muted {
                    continue;
                }
                c.answered = true;
                if let (Some(r), Some(h)) = (&reply, &c.heard) {
                    if !c.turns.iter().any(|(q, a)| q == h && a == r) {
                        c.turns.push((h.clone(), r.clone()));
                    }
                }
                let text = reply.map(|r| voice::speakable_steps(&r)).unwrap_or_default();
                if c.speak && !text.is_empty() {
                    let rest = if c.queued > 0 { text.get(c.next..).unwrap_or("").to_string() } else { text.clone() };
                    let (sentences, _) = voice::finished_sentences(&format!("{rest}\n"), 0);
                    queue(&mut c, &voice_tx, sentences);
                }
                if c.queued == c.said {
                    // Nothing to say (speech off, or an empty answer): back to listening.
                    c.event(CallEvent::Silent);
                    if c.state == CallState::Listening {
                        ears.listen(voice::CALL_TURN_WAIT);
                    }
                    c.heard = None;
                    c.draw();
                }
            }
            Some(Cmd::SaidOne(generation)) => {
                if generation != GENERATION.load(Ordering::SeqCst) {
                    continue;
                }
                c.said += 1;
                if c.answered && c.said >= c.queued {
                    c.event(CallEvent::Spoke);
                    if c.state == CallState::Listening {
                        ears.listen(voice::CALL_TURN_WAIT);
                        barge.reset();
                    }
                    c.heard = None;
                    c.draw();
                }
            }
            Some(Cmd::Interrupt) => {
                if let Some(l) = &live {
                    l.stop_voice();
                }
                if c.state == CallState::Speaking {
                    crate::speech::tts::tts_stop();
                    GENERATION.fetch_add(1, Ordering::SeqCst);
                    c.queued = 0;
                    c.said = 0;
                    c.answered = true;
                    c.event(CallEvent::Interrupt);
                    c.heard = None;
                    ears.listen(voice::CALL_TURN_WAIT);
                    crate::log::voice("native call: interrupted");
                    c.draw();
                }
            }
            Some(Cmd::Mute) => {
                if c.state == CallState::Muted {
                    c.event(CallEvent::Unmute);
                    ears.listen(voice::CALL_TURN_WAIT);
                } else {
                    c.event(CallEvent::Mute);
                    ears.pause();
                    c.bar.level = 0.0;
                }
                c.draw();
            }
        }
        // The bands follow the level at most ~15 times a second; the pill's clock each second.
        let level_moved = (c.bar.level - c.drawn_level).abs() > 0.03 && c.drawn.elapsed() >= Duration::from_millis(66);
        let second = c.mode == Mode::Call && c.began.elapsed().as_secs() != c.bar.secs;
        if level_moved || second {
            c.draw();
        }
    }
    // The end: the voice stops, the microphone closes, the call's models go.
    AWAITING.store(false, Ordering::SeqCst);
    GENERATION.fetch_add(1, Ordering::SeqCst);
    crate::speech::tts::tts_stop();
    drop(voice_tx);
    drop(live);
    drop(mic);
    if mode == Mode::Call {
        crate::calls::voice_call_active(app.clone(), false);
        if s.call_summary && !c.turns.is_empty() {
            let turns = std::mem::take(&mut c.turns);
            tauri::async_runtime::spawn(async move {
                if let Err(e) = crate::calls::call_summary(turns).await {
                    crate::log::voice(format!("native call: summary not saved: {e}"));
                }
            });
        }
        crate::log::line(format!("native call ended after {} s", c.began.elapsed().as_secs()));
    } else {
        crate::log::line("native dictation ended");
    }
    chat::set_call(app, CallBar::default());
}

fn queue(c: &mut Call, voice_tx: &mpsc::Sender<(u64, String)>, sentences: Vec<String>) {
    let generation = GENERATION.load(Ordering::SeqCst);
    for s in sentences {
        let s = voice::speakable(&s, 700);
        if s.is_empty() {
            continue;
        }
        if voice_tx.send((generation, s)).is_ok() {
            c.queued += 1;
            if c.state == CallState::Processing {
                c.event(CallEvent::Answered);
                c.draw();
            }
        }
    }
}
