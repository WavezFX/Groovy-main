// Rust UI stage 4: what a call and a dictation decide, without the OS. Ports of
// the web call's pure parts, with their tests: voice/call-state.ts (the call's
// states, barge-in, the level meter), voice/vad.ts (the energy detector),
// voice/controller.ts (one turn: wait, hear, cut), voice/sentences.ts and
// voice/speak.ts (what is read aloud, sentence by sentence), voice/stages.ts
// (the call bar's words) and voice/wake.ts's end phrases.

use crate::i18n::{t, tf};

pub const SAMPLE_RATE: usize = 16_000;
/// The microphone's frames, as the web call's controller takes them.
pub const FRAME: usize = 1024;

// ── The call's states (call-state.ts) ────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CallState {
    #[default]
    Idle,
    Listening,
    Processing,
    Speaking,
    Muted,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallEvent {
    Start,
    Heard,
    Answered,
    Silent,
    Spoke,
    Interrupt,
    Mute,
    Unmute,
    Fail,
    End,
}

/// The state after `e`; an event that doesn't apply leaves it unchanged.
pub fn next_state(s: CallState, e: CallEvent) -> CallState {
    use CallEvent as E;
    use CallState as S;
    match (s, e) {
        (_, E::End) => S::Idle,
        (S::Idle, E::Fail) => S::Idle,
        (_, E::Fail) => S::Error,
        (S::Idle | S::Error, E::Start) => S::Listening,
        (S::Listening, E::Heard) => S::Processing,
        (S::Listening | S::Processing | S::Speaking, E::Mute) => S::Muted,
        (S::Processing, E::Answered) => S::Speaking,
        (S::Processing, E::Silent) => S::Listening,
        (S::Speaking, E::Spoke | E::Interrupt) => S::Listening,
        (S::Muted, E::Unmute) => S::Listening,
        (s, _) => s,
    }
}

/// The user speaking over Groovy: a frame clearly louder than the room, held
/// for a few frames in a row, so a click or a cough doesn't cut him off.
pub struct BargeIn {
    run: u32,
    hold: u32,
    ratio: f32,
    floor: f32,
}

impl Default for BargeIn {
    fn default() -> Self {
        BargeIn { run: 0, hold: 4, ratio: 24.0, floor: 1e-4 }
    }
}

impl BargeIn {
    pub fn reset(&mut self) {
        self.run = 0;
    }

    pub fn feed(&mut self, power: f32, noise: f32) -> bool {
        let threshold = self.floor.max(noise * self.ratio);
        self.run = if power > threshold { self.run + 1 } else { 0 };
        if self.run >= self.hold {
            self.run = 0;
            return true;
        }
        false
    }
}

/// The level for the call bar's bands, 0…1: fast up, slow down, log scale.
#[derive(Default)]
pub struct LevelMeter {
    pub level: f32,
}

impl LevelMeter {
    pub fn feed(&mut self, power: f32) -> f32 {
        let db = 10.0 * power.max(1e-10).log10();
        let target = ((db + 60.0) / 50.0).clamp(0.0, 1.0);
        self.level = if target > self.level { target } else { self.level * 0.85 + target * 0.15 };
        self.level
    }
}

/// A frame's mean-square power.
pub fn power(frame: &[f32]) -> f32 {
    if frame.is_empty() {
        return 0.0;
    }
    frame.iter().map(|v| v * v).sum::<f32>() / frame.len() as f32
}

// ── The energy detector (vad.ts) ─────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vad {
    None,
    Start,
    End,
}

const REF_RATE: f32 = 43.0;
const SHORT_START_S: f32 = 1.8;
const SHORT_EXTRA_S: f32 = 0.36;

pub struct EnergyVad {
    pub active: bool,
    pub noise: f32,
    calib: u32,
    silent: u32,
    count: u32,
    seg_sum: f32,
    seg_n: u32,
    calib_limit: u32,
    silence_limit: u32,
    active_limit: u32,
    k_calib: f32,
    k_idle: f32,
    k_silent: f32,
    fps: f32,
}

impl EnergyVad {
    pub fn new(fps: f32, silence: f32) -> EnergyVad {
        let r = fps / REF_RATE;
        let k = |per: f32| 1.0 - (1.0 - per).powf(1.0 / r);
        EnergyVad {
            active: false,
            noise: 1e-7,
            calib: 0,
            silent: 0,
            count: 0,
            seg_sum: 0.0,
            seg_n: 0,
            calib_limit: ((22.0 * r).round() as u32).max(1),
            silence_limit: ((silence * fps).round() as u32).max(1),
            active_limit: ((1300.0 * r).round() as u32).max(1),
            k_calib: k(0.15),
            k_idle: k(0.005),
            k_silent: k(0.001),
            fps,
        }
    }

    pub fn set_silence(&mut self, seconds: f32) {
        self.silence_limit = ((seconds * self.fps).round() as u32).max(1);
    }

    pub fn reset(&mut self) {
        self.active = false;
        self.silent = 0;
        self.count = 0;
        self.seg_sum = 0.0;
        self.seg_n = 0;
    }

    pub fn feed(&mut self, p: f32) -> Vad {
        if self.calib < self.calib_limit {
            self.calib += 1;
            self.noise = self.noise * (1.0 - self.k_calib) + p * self.k_calib;
            return Vad::None;
        }
        if !self.active {
            self.noise = self.noise * (1.0 - self.k_idle) + p * self.k_idle;
            if p > self.noise * 8.0 {
                self.active = true;
                self.silent = 0;
                self.count = 0;
                self.seg_sum = p;
                self.seg_n = 1;
                return Vad::Start;
            }
            return Vad::None;
        }
        self.count += 1;
        self.seg_sum += p;
        self.seg_n += 1;
        if self.count >= self.active_limit {
            self.noise = self.seg_sum / self.seg_n as f32;
            self.reset();
            return Vad::End;
        }
        if p < self.noise * 2.0 {
            self.silent += 1;
            self.noise = self.noise * (1.0 - self.k_silent) + p * self.k_silent;
            let short = self.count < (SHORT_START_S * self.fps).round() as u32;
            let limit = self.silence_limit + if short { (SHORT_EXTRA_S * self.fps).round() as u32 } else { 0 };
            if self.silent >= limit {
                self.reset();
                return Vad::End;
            }
        } else {
            self.silent = 0;
        }
        Vad::None
    }
}

// ── One turn (controller.ts's command phase) ─────────────────────────────────

const PRE_ROLL: f32 = 0.35;
const MIN_SEGMENT: f32 = 0.3;
const COMMAND_SILENCE: f32 = 1.6;
const COMMAND_MAX: f32 = 15.0;
/// A call's turn waits this long for you to speak (island/voice.ts CALL_TURN_WAIT).
pub const CALL_TURN_WAIT: f32 = 30.0;
/// A dictation waits as long as the web one (controller.ts COMMAND_WAIT).
pub const DICTATE_WAIT: f32 = 6.0;

#[derive(Debug, PartialEq)]
pub enum Turn {
    /// Still listening.
    None,
    /// What was said, to transcribe.
    Said(Vec<f32>),
    /// Nothing was said in time.
    Quiet,
}

/// Listens for one thing said: waits up to `wait` s for speech, keeps a little
/// from before it began, and cuts it at 1.6 s of silence or 15 s.
pub struct Listener {
    vad: EnergyVad,
    pre: std::collections::VecDeque<Vec<f32>>,
    seg: Vec<f32>,
    clock: f32,
    started: bool,
    wait: f32,
    pub armed: bool,
}

impl Listener {
    pub fn new(wait: f32) -> Listener {
        let mut vad = EnergyVad::new(SAMPLE_RATE as f32 / FRAME as f32, COMMAND_SILENCE);
        vad.set_silence(COMMAND_SILENCE);
        Listener { vad, pre: Default::default(), seg: Vec::new(), clock: 0.0, started: false, wait, armed: true }
    }

    pub fn noise(&self) -> f32 {
        self.vad.noise
    }

    /// Ready for the next turn (after he spoke, or after an interruption).
    pub fn listen(&mut self, wait: f32) {
        self.vad.reset();
        self.seg.clear();
        self.clock = 0.0;
        self.started = false;
        self.wait = wait;
        self.armed = true;
    }

    /// Not listening (he thinks or speaks, or muted): frames are ignored.
    pub fn pause(&mut self) {
        self.armed = false;
        self.vad.reset();
        self.seg.clear();
    }

    pub fn feed(&mut self, frame: &[f32]) -> Turn {
        if !self.armed {
            return Turn::None;
        }
        let secs = frame.len() as f32 / SAMPLE_RATE as f32;
        if !self.started {
            self.clock += secs;
            if self.clock > self.wait {
                self.pause();
                return Turn::Quiet;
            }
        }
        let ev = self.vad.feed(power(frame));
        let mut out = Turn::None;
        if self.vad.active || ev == Vad::End {
            if ev == Vad::Start {
                self.seg = self.pre.iter().flatten().copied().collect();
                self.started = true;
            }
            self.seg.extend_from_slice(frame);
            if ev == Vad::End || self.seg.len() as f32 / SAMPLE_RATE as f32 > COMMAND_MAX {
                self.vad.reset();
                let seg = std::mem::take(&mut self.seg);
                if seg.len() as f32 / SAMPLE_RATE as f32 >= MIN_SEGMENT {
                    self.armed = false;
                    out = Turn::Said(seg);
                }
            }
        }
        self.pre.push_back(frame.to_vec());
        let keep = (PRE_ROLL * SAMPLE_RATE as f32 / frame.len().max(1) as f32).ceil() as usize;
        while self.pre.len() > keep {
            self.pre.pop_front();
        }
        out
    }
}

// ── What is read aloud (sentences.ts, speak.ts) ──────────────────────────────

/// The sentences finished in `text` after byte `from`, and where the next starts.
pub fn finished_sentences(text: &str, from: usize) -> (Vec<String>, usize) {
    let mut out = Vec::new();
    let mut start = from;
    let b = text.as_bytes();
    let mut i = from;
    let is_end = |c: char| matches!(c, '.' | '!' | '?' | '…');
    let is_close = |c: char| matches!(c, '"' | '\'' | '”' | '’' | ')');
    while i < text.len() {
        let c = text[i..].chars().next().unwrap();
        if c == '\n' {
            let mut j = i;
            while j < b.len() && b[j] == b'\n' {
                j += 1;
            }
            let s = text[start..i].trim();
            if s.chars().count() >= 3 {
                out.push(s.to_string());
            }
            if s.chars().count() >= 3 || s.is_empty() {
                start = j;
            }
            i = j;
            continue;
        }
        if is_end(c) {
            let mut j = i;
            while let Some(c2) = text[j..].chars().next().filter(|&c2| is_end(c2)) {
                j += c2.len_utf8();
            }
            while let Some(c2) = text[j..].chars().next().filter(|&c2| is_close(c2)) {
                j += c2.len_utf8();
            }
            let stop = j;
            let mut k = j;
            while let Some(c2) = text[k..].chars().next().filter(|c2| c2.is_whitespace() && *c2 != '\n') {
                k += c2.len_utf8();
            }
            if k == j {
                i = j.max(i + c.len_utf8());
                continue;
            }
            let Some(after) = text[k..].chars().next() else { break };
            if after.is_lowercase() {
                i = k;
                continue;
            }
            let s = text[start..stop].trim();
            if s.chars().count() >= 3 {
                out.push(s.to_string());
            }
            if s.chars().count() >= 3 || s.is_empty() {
                start = k;
            }
            i = k;
            continue;
        }
        i += c.len_utf8();
    }
    (out, start)
}

/// An answer about the screen: only step 1 is read, and no [[mark]] tags.
pub fn speakable_steps(text: &str) -> String {
    let lower = text.to_lowercase();
    let mut starts = Vec::new();
    for (i, _) in lower.match_indices("step ") {
        let line_start = lower[..i].rfind('\n').map_or(0, |n| n + 1);
        if !lower[line_start..i].chars().all(|c| matches!(c, ' ' | '*' | '#')) {
            continue;
        }
        let rest = &lower[i + 5..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() && rest[digits.len()..].starts_with([':', '.', ')', ' ', '-']) {
            starts.push((line_start, digits));
        }
    }
    let mut cut = text.to_string();
    if starts.len() >= 2 && starts[0].1 == "1" {
        cut.truncate(starts[1].0);
    }
    // Tags gone, with the spaces before them; an unfinished one and what follows too.
    let mut out = String::new();
    let mut rest = cut.as_str();
    while let Some(o) = rest.find("[[") {
        out.push_str(rest[..o].trim_end());
        match rest[o..].find("]]") {
            Some(c) => rest = &rest[o + c + 2..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out.trim_end().to_string()
}

/// Markdown and code turned into something worth hearing (speak.ts).
pub fn speakable(md: &str, max: usize) -> String {
    let mut s = String::new();
    let mut rest = md;
    while let Some(o) = rest.find("```") {
        s.push_str(&rest[..o]);
        match rest[o + 3..].find("```") {
            Some(c) => {
                s.push_str(" (code in the chat) ");
                rest = &rest[o + 3 + c + 3..];
            }
            None => {
                s.push_str(&rest[o..]);
                rest = "";
            }
        }
    }
    s.push_str(rest);
    let lines: Vec<String> = s
        .lines()
        .map(|l| {
            let l = l.trim_start();
            let l = l.trim_start_matches('#').trim_start();
            let l = if let Some(r) = l.strip_prefix(['-', '*', '+']).filter(|r| r.starts_with(' ')) { r.trim_start() } else { l };
            let digits = l.chars().take_while(|c| c.is_ascii_digit()).count();
            if digits > 0 && l[digits..].starts_with(". ") { l[digits + 2..].trim_start() } else { l }.to_string()
        })
        .collect();
    let s = lines.join("\n");
    // Links and images: [text](url) → text, ![alt](url) → nothing.
    let mut out = String::new();
    let mut chars = s.char_indices().peekable();
    let mut skip_to = 0;
    while let Some((i, c)) = chars.next() {
        if i < skip_to {
            continue;
        }
        let image = c == '!' && s[i + 1..].starts_with('[');
        if c == '[' || image {
            let open = if image { i + 1 } else { i };
            if let Some(close) = s[open..].find("](").map(|c| open + c) {
                if let Some(end) = s[close + 2..].find(')').map(|e| close + 2 + e) {
                    if !image {
                        out.push_str(&s[open + 1..close]);
                    }
                    skip_to = end + 1;
                    continue;
                }
            }
        }
        if c == '`' || matches!(c, '*' | '_' | '~' | '>' | '|') {
            continue;
        }
        out.push(c);
    }
    let words: Vec<String> = out.split_whitespace().map(|w| if w.starts_with("http://") || w.starts_with("https://") { "the link in the chat".to_string() } else { w.to_string() }).collect();
    let mut s = words.join(" ");
    if s.chars().count() > max {
        let cut: String = s.chars().take(max).collect();
        let end = [". ", "! ", "? "].iter().filter_map(|p| cut.rfind(p)).max();
        let cut = match end {
            Some(e) if e as f32 > cut.len() as f32 * 0.4 => cut[..e + 1].to_string(),
            _ => cut,
        };
        s = format!("{cut} The rest is in the chat.");
    }
    s
}

// ── The call bar's words (stages.ts) ─────────────────────────────────────────

/// What fixes a failed stage, and the Settings page it opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    Speech,
    Ai,
    Voice,
}

impl Fix {
    pub fn label(self) -> String {
        t(match self {
            Fix::Speech => "Download speech model",
            Fix::Ai => "Choose an AI",
            Fix::Voice => "Pick a voice",
        })
    }

    pub fn page(self) -> &'static str {
        match self {
            Fix::Speech => "speechsetup",
            Fix::Ai => "assistant",
            Fix::Voice => "calls",
        }
    }
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    } else {
        s.to_string()
    }
}

pub fn stage_text(state: CallState, heard: Option<&str>, brain: &str, reason: Option<&str>) -> String {
    match state {
        CallState::Listening => t("Listening…"),
        CallState::Processing => {
            let thinking = tf("Thinking ({brain})…", &[("brain", brain)]);
            match heard {
                Some(h) => format!("{} · {thinking}", tf("Heard “{text}”", &[("text", &clip(h, 40))])),
                None => thinking,
            }
        }
        CallState::Speaking => t("Speaking…"),
        CallState::Muted => t("Muted"),
        CallState::Error => reason.map(str::to_string).unwrap_or_else(|| t("Something went wrong")),
        CallState::Idle => String::new(),
    }
}

/// Who answers, as a person reads it ("Gemini", "Local gemma 3 1b it").
pub fn brain_name(provider: &str, local_model: &str, provider_name: &str) -> String {
    match provider {
        "llamacpp" => {
            let mut f = local_model.trim_end_matches(".gguf").trim_end_matches(".GGUF").to_string();
            // The quantisation at the end ("-Q4_K_M"), as stages.ts's /[-_](Q\d\w*)$/ cuts it.
            let cut = f.char_indices().find(|&(i, c)| {
                let rest = &f[i + 1..];
                matches!(c, '-' | '_') && rest.starts_with(['Q', 'q']) && rest[1..].starts_with(|d: char| d.is_ascii_digit()) && rest.chars().all(|c| c.is_alphanumeric() || c == '_')
            });
            if let Some((i, _)) = cut {
                f.truncate(i);
            }
            let pretty = f.split(['-', '_']).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
            if pretty.is_empty() {
                t("the local model")
            } else {
                tf("Local {model}", &[("model", &pretty)])
            }
        }
        "google" => "Gemini".into(),
        _ => t(provider_name),
    }
}

/// "0:07", "12:30": the call pill's time.
pub fn clock(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

// ── Hanging up by voice (wake.ts) ────────────────────────────────────────────

pub fn is_end_phrase(text: &str) -> bool {
    let n = crate::okgroovy::wake::normalize(&text.replace(['’', '\''], "'"));
    // normalize turns the apostrophe into a space: compare without it.
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    const SAID: [&str; 11] = ["stop", "cancel", "never mind", "nevermind", "that s all", "thats all", "thanks that s all", "bye", "goodbye", "nothing", "forget it"];
    if SAID.contains(&n.as_str()) {
        return true;
    }
    let mut w = n.as_str();
    for p in ["thank you ", "ok ", "okay ", "alright ", "right ", "cool ", "thanks "] {
        if let Some(r) = w.strip_prefix(p) {
            w = r;
            break;
        }
    }
    const CORE: [&str; 21] = [
        "bye bye", "bye", "goodbye", "see you later", "see you", "see ya", "talk to you later", "talk later", "that s it", "thats it", "that s all", "thats all", "hang up", "end the call", "end call", "stop the call", "stop call", "we re done", "were done", "i m done", "im done",
    ];
    for c in CORE {
        if let Some(r) = w.strip_prefix(c) {
            let r = r.trim();
            if ["", "groovy", "now", "then", "for now", "thanks", "thank you"].contains(&r) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(events: &[CallEvent]) -> CallState {
        events.iter().fold(CallState::Idle, |s, e| next_state(s, *e))
    }

    // call-state.test.mjs
    #[test]
    fn a_call_goes_listening_processing_speaking_listening() {
        use CallEvent::*;
        assert_eq!(run(&[Start]), CallState::Listening);
        assert_eq!(run(&[Start, Heard]), CallState::Processing);
        assert_eq!(run(&[Start, Heard, Answered]), CallState::Speaking);
        assert_eq!(run(&[Start, Heard, Answered, Spoke]), CallState::Listening);
        assert_eq!(run(&[Start, Heard, Silent]), CallState::Listening);
    }

    #[test]
    fn speaking_can_be_interrupted_and_mute_holds() {
        use CallEvent::*;
        assert_eq!(run(&[Start, Heard, Answered, Interrupt]), CallState::Listening);
        assert_eq!(run(&[Start, Mute]), CallState::Muted);
        assert_eq!(run(&[Start, Heard, Mute, Answered, Spoke]), CallState::Muted);
        assert_eq!(run(&[Start, Mute, Heard]), CallState::Muted);
        assert_eq!(run(&[Start, Mute, Unmute]), CallState::Listening);
    }

    #[test]
    fn failures_and_hanging_up() {
        use CallEvent::*;
        assert_eq!(run(&[Start, Fail]), CallState::Error);
        assert_eq!(run(&[Start, Fail, Start]), CallState::Listening);
        assert_eq!(run(&[Fail]), CallState::Idle);
        for s in [CallState::Listening, CallState::Processing, CallState::Speaking, CallState::Muted, CallState::Error] {
            assert_eq!(next_state(s, End), CallState::Idle);
        }
        assert_eq!(next_state(CallState::Idle, Heard), CallState::Idle);
        assert_eq!(next_state(CallState::Listening, Spoke), CallState::Listening);
    }

    #[test]
    fn barge_in_needs_speech_held_well_above_the_noise() {
        let mut b = BargeIn::default();
        let noise = 1e-6;
        assert!(![1e-6, 1e-3, 1e-6].iter().any(|&p| b.feed(p, noise)));
        assert_eq!([1e-3; 4].iter().map(|&p| b.feed(p, noise)).collect::<Vec<_>>(), [false, false, false, true]);
        assert!(![1e-3; 5].iter().any(|&p| b.feed(p, 1e-4)));
    }

    #[test]
    fn the_level_meter_rises_fast_and_falls_slowly() {
        let mut m = LevelMeter::default();
        assert_eq!(m.feed(1e-12), 0.0);
        let loud = m.feed(0.1);
        assert!(loud > 0.9 && loud <= 1.0);
        let after = m.feed(1e-12);
        assert!(after > 0.7 && after < loud);
    }

    // voice.test.mjs: synthetic audio
    fn quiet(seed: &mut u32) -> Vec<f32> {
        (0..FRAME)
            .map(|_| {
                *seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                ((*seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.002
            })
            .collect()
    }
    fn loud() -> Vec<f32> {
        (0..FRAME).map(|i| (i as f32 / 3.0).sin() * 0.4).collect()
    }
    fn frames(secs: f32) -> usize {
        (secs * SAMPLE_RATE as f32 / FRAME as f32).round() as usize
    }

    #[test]
    fn the_vad_calibrates_then_cuts_speech_into_one_segment() {
        let mut vad = EnergyVad::new(SAMPLE_RATE as f32 / FRAME as f32, 0.7);
        let mut seed = 7;
        let mut events = Vec::new();
        for (kind, secs) in [(0, 1.0), (1, 1.0), (0, 1.5)] {
            for _ in 0..frames(secs) {
                let f = if kind == 1 { loud() } else { quiet(&mut seed) };
                let e = vad.feed(power(&f));
                if e != Vad::None {
                    events.push(e);
                }
            }
        }
        assert_eq!(events, [Vad::Start, Vad::End]);
    }

    #[test]
    fn in_a_call_the_next_turn_is_heard_and_a_long_quiet_gives_up() {
        let mut seed = 3;
        let mut l = Listener::new(CALL_TURN_WAIT);
        let mut said = None;
        for (kind, secs) in [(0, 1.0), (1, 1.2), (0, 2.5)] {
            for _ in 0..frames(secs) {
                let f = if kind == 1 { loud() } else { quiet(&mut seed) };
                if let Turn::Said(s) = l.feed(&f) {
                    said = Some(s.len() as f32 / SAMPLE_RATE as f32);
                }
            }
        }
        let secs = said.expect("the turn was heard");
        assert!(secs > 1.2 && secs < 3.5, "the speech, its pre-roll and the silence that ended it: {secs}");
        // Paused after a turn: nothing more until asked to listen.
        assert_eq!(l.feed(&loud()), Turn::None);
        l.listen(2.0);
        let mut quiet_at = None;
        for n in 0..frames(3.0) {
            if l.feed(&quiet(&mut seed)) == Turn::Quiet {
                quiet_at = Some(n);
                break;
            }
        }
        assert!(quiet_at.is_some(), "silence after being asked to listen gives up");
    }

    #[test]
    fn a_click_is_not_a_turn() {
        let mut seed = 5;
        let mut l = Listener::new(DICTATE_WAIT);
        let mut got = Vec::new();
        for _ in 0..frames(1.0) {
            l.feed(&quiet(&mut seed));
        }
        // One loud frame (64 ms), then quiet: under MIN_SEGMENT of speech, but the
        // segment includes its pre-roll and silence, so the click must not deliver
        // a turn shorter than MIN_SEGMENT of audio. It may deliver one with silence.
        got.push(l.feed(&loud()));
        for _ in 0..frames(0.2) {
            got.push(l.feed(&quiet(&mut seed)));
        }
        assert!(got.iter().all(|t| *t == Turn::None), "nothing cut yet within 0.2 s");
    }

    // voice.test.mjs: end phrases
    #[test]
    fn end_phrases_are_recognised() {
        assert!(is_end_phrase("Never mind."));
        assert!(is_end_phrase("stop"));
        assert!(!is_end_phrase("stop the music"));
        for bye in ["Okay bye!", "bye Groovy", "Hang up.", "end the call", "That's it thanks", "talk later", "goodbye groovy"] {
            assert!(is_end_phrase(bye), "{bye}");
        }
        for not in ["say bye to Sam", "end the meeting at five", "that's it for the shopping list right"] {
            assert!(!is_end_phrase(not), "{not}");
        }
    }

    // voicecall.test.mjs
    #[test]
    fn finished_sentences_come_out_as_the_reply_streams_in() {
        let (s, next) = finished_sentences("Hello there! I'm Gro", 0);
        assert_eq!(s, ["Hello there!"]);
        let (s, _) = finished_sentences("Hello there! I'm Groovy. How are", next);
        assert_eq!(s, ["I'm Groovy."]);
        assert_eq!(finished_sentences("Try e.g. a walk. Or tea", 0).0, ["Try e.g. a walk."]);
        assert_eq!(finished_sentences("Line one\nLine two\n", 0).0, ["Line one", "Line two"]);
    }

    #[test]
    fn each_stage_of_a_call_reads_as_what_is_happening() {
        assert_eq!(stage_text(CallState::Listening, None, "Gemini", None), "Listening…");
        assert_eq!(stage_text(CallState::Processing, Some("what's the time"), "Gemini", None), "Heard “what's the time” · Thinking (Gemini)…");
        assert_eq!(stage_text(CallState::Speaking, Some("x"), "Gemini", None), "Speaking…");
        assert_eq!(stage_text(CallState::Error, None, "", Some("Calls need the speech model.")), "Calls need the speech model.");
        assert_eq!(brain_name("llamacpp", "gemma-3-1b-it-Q4_K_M.gguf", ""), "Local gemma 3 1b it");
        assert_eq!(brain_name("google", "", "Google"), "Gemini");
        assert_eq!(clock(7), "0:07");
        assert_eq!(clock(750), "12:30");
    }

    #[test]
    fn an_answer_about_the_screen_says_step_1_and_no_tag() {
        let reply = "Here's how.\nStep 1: Click File [[arrow 300 200 -80 -60 red File]] at the top.\nStep 2: Then Save as [[box 40 120 200 30 green]].";
        assert_eq!(speakable_steps(reply), "Here's how.\nStep 1: Click File at the top.");
        assert_eq!(speakable_steps("Click here [[arrow 1 2"), "Click here");
        assert_eq!(speakable_steps("No steps at all."), "No steps at all.");
        assert_eq!(speakable_steps("Take one step 2 the left."), "Take one step 2 the left.");
    }

    // speak.test.mjs
    #[test]
    fn markdown_becomes_plain_speech() {
        assert_eq!(speakable("**Sure!** Here's how:\n\n```js\nx()\n```\n- one\n- two", 700), "Sure! Here's how: (code in the chat) one two");
        assert_eq!(speakable("See [the docs](https://x.dev) or https://y.dev/a", 700), "See the docs or the link in the chat");
    }

    #[test]
    fn a_long_answer_is_cut_at_a_sentence() {
        let long = "One sentence here. ".repeat(80);
        let s = speakable(&long, 100);
        assert!(s.len() < 140);
        assert!(s.ends_with("The rest is in the chat."));
    }
}
