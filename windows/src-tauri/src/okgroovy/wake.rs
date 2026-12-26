// The wake phrases, "Groovy", "Hey Groovy" and "Yo Groovy" and no others
// (round 4B item 1), in what the speech engine wrote; and telling speech from
// silence on the microphone. Nothing here touches the OS.

/// Lower case, accents gone, everything but letters and digits a space.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        let base = match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ÿ' | 'ý' => 'y',
            'ñ' => 'n',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        };
        out.push(base);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How the speech engine may write "Hey" and "Yo".
fn is_greeting(word: &str) -> bool {
    matches!(word, "hey" | "hay" | "yo")
}

/// What may come before a bare "Groovy" without it being a sentence about him.
fn is_filler(word: &str) -> bool {
    matches!(word, "um" | "uh" | "erm" | "er" | "hmm" | "so" | "oh" | "ah" | "and")
}

/// How Parakeet may write "Groovy", in one word.
fn is_groovy(word: &str) -> bool {
    matches!(
        word,
        "groovy" | "groovie" | "groovey" | "groovee" | "groovi" | "gruvy" | "gruvi" | "grooby" | "grovy" | "groove" | "groovys"
    )
}

/// …or in two.
fn is_groovy_pair(a: &str, b: &str) -> bool {
    matches!((a, b), ("groo", "vy") | ("groove", "y") | ("groove", "e") | ("groove", "ee") | ("grew", "vee") | ("grew", "v"))
}

/// When `text` holds a wake phrase, what was said after it (maybe nothing).
/// "Hey Groovy" and "Yo Groovy" count anywhere; a bare "Groovy" only as the
/// first word (a filler before it is fine), so a sentence that merely
/// mentions the name doesn't wake him. What follows the last wake phrase is
/// the command, with its case and punctuation as the engine wrote them.
pub fn after_wake(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let norm: Vec<String> = words.iter().map(|w| normalize(w)).collect();
    let mut end = None;
    let mut i = 0;
    while i < norm.len() {
        let leading = norm[..i].iter().all(|w| w.is_empty() || is_filler(w));
        let greeted = i > 0 && is_greeting(&norm[i - 1]);
        // The name in one word, or in two ("groo vy").
        let name = if is_groovy(&norm[i]) {
            1
        } else if norm.get(i + 1).is_some_and(|next| is_groovy_pair(&norm[i], next)) {
            2
        } else {
            0
        };
        if name > 0 {
            if greeted || leading {
                end = Some(i + name);
            }
            i += name;
            continue;
        }
        // One token for the whole phrase: "hey,groovy" (two words once the
        // comma is gone) or "heygroovy".
        let parts: Vec<&str> = norm[i].split(' ').collect();
        let glued = (parts.len() == 2 && is_greeting(parts[0]) && is_groovy(parts[1]))
            || norm[i].strip_prefix("hey").or_else(|| norm[i].strip_prefix("yo")).is_some_and(is_groovy);
        if glued {
            end = Some(i + 1);
        }
        i += 1;
    }
    let end = end?;
    Some(words[end..].join(" ").trim_start_matches([',', '.', '!', ' ']).trim().to_string())
}

/// What was said after a wake, given the words the speech engine wrote and
/// what the spotter heard (`spotted`: whether it was a bare "Groovy", and how
/// many words its phrase is). The words decide when they hold a wake phrase.
/// When they don't, the spotter is believed for "Hey Groovy" and "Yo Groovy"
/// (the engine may have written them oddly), but never for a bare "Groovy"
/// and never when what was said begins with "OK": that one is gone.
pub fn command_after(text: &str, spotted: Option<(bool, usize)>) -> Option<String> {
    after_wake(text).or_else(|| spotted.filter(|(bare, _)| !bare && !starts_with_ok(text)).map(|(_, words)| drop_wake_words(text, words)))
}

/// What was said begins with "OK" or "Okay": « OK Groovy », which no longer
/// wakes him, however the spotter took it.
pub fn starts_with_ok(text: &str) -> bool {
    let norm = normalize(text);
    let mut words = norm.split(' ');
    match words.next() {
        Some("ok" | "okay" | "oke" | "okey") => true,
        Some("o") => words.next() == Some("k"),
        _ => false,
    }
}

/// The spotter heard "Hey Groovy" or "Yo Groovy" but the engine wrote it some
/// other way ("Hay Gruby, what time…"): the `words` it took are dropped.
pub fn drop_wake_words(text: &str, words: usize) -> String {
    text.split_whitespace().skip(words).collect::<Vec<_>>().join(" ").trim_start_matches([',', '.', '!', ' ']).to_string()
}

/// Speech or silence, 30 ms at a time, against a noise floor that follows the
/// room. A stretch of speech is handed out once followed by `hangover` frames
/// of silence, or when it gets too long.
pub struct Vad {
    floor: f32,
    in_speech: bool,
    speech_frames: usize,
    silent_frames: usize,
    frame: Vec<f32>,
    /// The current stretch, with a little audio from before it began.
    current: Vec<f32>,
    preroll: std::collections::VecDeque<f32>,
    /// Silence that ends a stretch, in frames.
    pub hangover: usize,
    /// Extra silence, in frames, for a stretch still under `SHORT_STRETCH`
    /// frames (round 4B item 6): "Hey Groovy… play music" isn't cut in two.
    pub short_extra: usize,
    /// Frames since the stretch began.
    stretch_frames: usize,
    /// Silence, in frames, after which the stretch so far is handed out early
    /// to be transcribed ahead (`take_early`); 0: never. The stretch still
    /// ends only after `hangover` (SPEED.md: nobody is cut off sooner).
    pub early: usize,
    early_out: Option<Vec<f32>>,
    /// An early copy was handed out in this stretch and no speech came after it.
    early_live: bool,
    /// The last stretch handed out ended as its early copy did (only silence after).
    ended_as_early: bool,
}

/// 450 ms of silence: the stretch so far is transcribed ahead.
pub const EARLY: usize = 15;

/// A stretch younger than this (1.8 s) waits `short_extra` frames longer.
pub const SHORT_STRETCH: usize = 60;
/// The default `short_extra`: 12 frames, 360 ms (round 4B item 6's benchmark).
pub const SHORT_EXTRA: usize = 12;

pub const FRAME: usize = 480; // 30 ms at 16 kHz
const PREROLL: usize = 16_000 * 3 / 10;
const MAX_SEGMENT: usize = 16_000 * 12;

impl Default for Vad {
    fn default() -> Self {
        Self {
            floor: 0.004,
            in_speech: false,
            speech_frames: 0,
            silent_frames: 0,
            frame: Vec::with_capacity(FRAME),
            current: Vec::new(),
            preroll: std::collections::VecDeque::with_capacity(PREROLL),
            hangover: 25,
            short_extra: SHORT_EXTRA,
            stretch_frames: 0,
            early: EARLY,
            early_out: None,
            early_live: false,
            ended_as_early: false,
        }
    }
}

impl Vad {
    #[cfg(test)]
    pub fn in_speech(&self) -> bool {
        self.in_speech
    }

    /// The stretch so far, once, after `early` frames of silence: transcribing
    /// it now saves that time if the stretch then ends with no more speech.
    pub fn take_early(&mut self) -> Option<Vec<f32>> {
        self.early_out.take()
    }

    /// The stretch just handed out is the last early copy plus silence only,
    /// so that copy's transcript is this stretch's.
    pub fn ended_as_early(&self) -> bool {
        self.ended_as_early
    }

    /// Feeds 16 kHz samples; the stretches of speech that ended.
    pub fn feed(&mut self, samples: &[f32]) -> Vec<Vec<f32>> {
        let mut done = Vec::new();
        for &s in samples {
            self.frame.push(s);
            if self.frame.len() < FRAME {
                continue;
            }
            let rms = (self.frame.iter().map(|x| x * x).sum::<f32>() / FRAME as f32).sqrt();
            let speech = rms > (self.floor * 3.0).max(0.012);
            if !speech && !self.in_speech {
                self.floor = self.floor * 0.97 + rms * 0.03;
            }
            if self.in_speech {
                self.current.extend_from_slice(&self.frame);
                if speech {
                    self.silent_frames = 0;
                    // Speech went on: the early copy is out of date.
                    self.early_live = false;
                } else {
                    self.silent_frames += 1;
                }
                self.stretch_frames += 1;
                let extra = if self.stretch_frames < SHORT_STRETCH { self.short_extra } else { 0 };
                if self.early > 0 && self.silent_frames == self.early && self.early < self.hangover + extra {
                    self.early_out = Some(self.current.clone());
                    self.early_live = true;
                }
                if self.silent_frames >= self.hangover + extra || self.current.len() >= MAX_SEGMENT {
                    self.ended_as_early = std::mem::take(&mut self.early_live) && self.silent_frames >= self.hangover + extra;
                    self.early_out = None;
                    done.push(std::mem::take(&mut self.current));
                    self.in_speech = false;
                    self.speech_frames = 0;
                    self.silent_frames = 0;
                }
            } else if speech {
                self.speech_frames += 1;
                if self.speech_frames >= 3 {
                    self.in_speech = true;
                    self.stretch_frames = 0;
                    self.current = self.preroll.drain(..).collect();
                    self.current.extend_from_slice(&self.frame);
                }
            } else {
                self.speech_frames = 0;
            }
            if !self.in_speech {
                for &x in &self.frame {
                    if self.preroll.len() == PREROLL {
                        self.preroll.pop_front();
                    }
                    self.preroll.push_back(x);
                }
            }
            self.frame.clear();
        }
        done
    }

    /// Forgets what is being heard (Groovy speaks, or dictation starts).
    pub fn reset(&mut self) {
        self.in_speech = false;
        self.speech_frames = 0;
        self.silent_frames = 0;
        self.current.clear();
        self.preroll.clear();
        self.frame.clear();
        self.early_out = None;
        self.early_live = false;
        self.ended_as_early = false;
    }
}

/// "fr-FR" for a French answer, else None (the system's language).
pub fn speech_lang(text: &str) -> Option<&'static str> {
    let n = normalize(text);
    let words: Vec<&str> = n.split(' ').collect();
    let french = ["le", "la", "les", "est", "tu", "vous", "je", "un", "une", "des", "pour", "pas", "c", "et", "sur", "avec", "ton", "ta"];
    let count = words.iter().filter(|w| french.contains(w)).count();
    (count * 6 >= words.len().max(1) && count >= 1).then_some("fr-FR")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_misspelt_wake_phrase_heard_by_the_spotter_is_dropped() {
        assert_eq!(drop_wake_words("Hay Gruby, what time is it?", 2), "what time is it?");
        assert_eq!(drop_wake_words("Hay Gruby.", 2), "");
        assert_eq!(drop_wake_words("Pippa, what time is it?", 1), "what time is it?");
        assert_eq!(drop_wake_words("", 2), "");
    }

    #[test]
    fn the_three_wake_phrases_however_the_engine_writes_them() {
        assert_eq!(after_wake("Hey Groovy, play some music.").as_deref(), Some("play some music."));
        assert_eq!(after_wake("Hey groovy, ça va ?").as_deref(), Some("ça va ?"));
        assert_eq!(after_wake("Yo Groovy next song").as_deref(), Some("next song"));
        assert_eq!(after_wake("yo, groovie! Quelle heure est-il ?").as_deref(), Some("Quelle heure est-il ?"));
        assert_eq!(after_wake("Groovy, what's the weather").as_deref(), Some("what's the weather"));
        assert_eq!(after_wake("Um, groovy what time is it").as_deref(), Some("what time is it"));
        assert_eq!(after_wake("hey groo vy add Stripe").as_deref(), Some("add Stripe"));
        assert_eq!(after_wake("Hey,Groovy open notepad").as_deref(), Some("open notepad"));
        assert_eq!(after_wake("heygroovy open notepad").as_deref(), Some("open notepad"));
        assert_eq!(after_wake("Groovy.").as_deref(), Some(""));
        assert_eq!(after_wake("Hey Groovy.").as_deref(), Some(""));
        // He hears his name twice: what follows the last one is the command.
        assert_eq!(after_wake("Groovy… hey Groovy, what time is it?").as_deref(), Some("what time is it?"));
        assert_eq!(normalize("Ça VA, Élodie ?"), "ca va elodie");
    }

    #[test]
    fn the_words_and_the_spotter_together_decide() {
        // The words hold the phrase: the spotter isn't needed.
        assert_eq!(command_after("Hey Groovy, next song", None).as_deref(), Some("next song"));
        // Written oddly, heard by the spotter as "Hey Groovy": believed.
        assert_eq!(command_after("Hay Gruby, next song", Some((false, 2))).as_deref(), Some("next song"));
        // A bare "Groovy" from the spotter alone is not enough.
        assert_eq!(command_after("that's really gruby", Some((true, 1))), None);
        // « OK Groovy », even when the spotter takes it for "Hey Groovy".
        assert_eq!(command_after("OK Groovy, what time is it?", Some((false, 2))), None);
        assert_eq!(command_after("Okay Gruby, what time is it?", Some((false, 2))), None);
        assert_eq!(command_after("nothing of the kind", None), None);
    }

    #[test]
    fn ok_at_the_start_is_told_apart() {
        assert!(starts_with_ok("OK Groovy, what time is it?"));
        assert!(starts_with_ok("Okay, gruby."));
        assert!(starts_with_ok("O.K. Groovie"));
        assert!(!starts_with_ok("Hey Groovy, is it OK?"));
        assert!(!starts_with_ok("Oklahoma is far"));
        assert!(!starts_with_ok(""));
    }

    #[test]
    fn nothing_else_wakes_him() {
        // « OK Groovy » and « Okay Groovy » are gone (round 4B item 1).
        assert_eq!(after_wake("OK Groovy, play some music."), None);
        assert_eq!(after_wake("Okay, groovy! What time is it?"), None);
        assert_eq!(after_wake("O.K. Groovie what's the weather"), None);
        assert_eq!(after_wake("okgroovy open notepad"), None);
        assert_eq!(after_wake("hi groovy"), None);
        // A sentence that only mentions the name.
        assert_eq!(after_wake("that bass line is groovy"), None);
        assert_eq!(after_wake("I think the groovy one is in the drawer"), None);
        assert_eq!(after_wake("hey, are you coming"), None);
        assert_eq!(after_wake("yo what's up"), None);
        assert_eq!(after_wake(""), None);
    }

    #[test]
    fn speech_is_cut_after_a_pause() {
        let mut vad = Vad::default();
        let silence = vec![0.0f32; 16_000];
        let tone: Vec<f32> = (0..16_000).map(|i| (i as f32 * 0.1).sin() * 0.3).collect();
        assert!(vad.feed(&silence).is_empty());
        assert!(vad.feed(&tone).is_empty());
        assert!(vad.in_speech());
        let out = vad.feed(&silence);
        assert_eq!(out.len(), 1);
        // The tone, a pre-roll before it and the hangover after it.
        // A 1 s stretch is short, so it waits `SHORT_EXTRA` frames more (round 4B item 6).
        assert!(out[0].len() > 16_000 && out[0].len() <= 16_000 + (25 + SHORT_EXTRA) * FRAME + PREROLL + 2 * FRAME);
        assert!(!vad.in_speech());
    }

    #[test]
    fn a_short_start_waits_a_little_longer_than_a_long_one() {
        let tone = |secs: f32| -> Vec<f32> { (0..(16_000.0 * secs) as usize).map(|i| (i as f32 * 0.1).sin() * 0.3).collect() };
        let gap = |ms: usize| vec![0.0f32; 16 * ms];
        // "Hey Groovy", an 850 ms pause, then the command: one stretch, not two.
        let mut vad = Vad::default();
        vad.feed(&gap(500));
        vad.feed(&tone(0.6));
        assert!(vad.feed(&gap(850)).is_empty(), "a short start is not cut at a 850 ms pause");
        vad.feed(&tone(0.8));
        assert_eq!(vad.feed(&gap(1500)).len(), 1);
        // A long stretch ends after the usual 750 ms.
        let mut vad = Vad::default();
        vad.feed(&gap(500));
        vad.feed(&tone(2.5));
        assert_eq!(vad.feed(&gap(850)).len(), 1);
    }

    #[test]
    fn french_answers_are_spoken_in_french() {
        assert_eq!(speech_lang("C'est fait, j'ai ajouté Stripe pour toi."), Some("fr-FR"));
        assert_eq!(speech_lang("Done, Stripe is in the island."), None);
    }

    #[test]
    fn the_early_copy_comes_at_450_ms_and_counts_only_if_no_speech_follows() {
        let tone = |ms: usize| -> Vec<f32> { (0..16 * ms).map(|i| (i as f32 * 0.2).sin() * 0.3).collect() };
        let quiet = |ms: usize| vec![0.0f32; 16 * ms];
        // Said, then silence: the early copy after 450 ms, the stretch at 750 ms (+360 for a short one), the copy valid.
        let mut vad = Vad::default();
        assert!(vad.feed(&tone(2000)).is_empty());
        assert!(vad.feed(&quiet(420)).is_empty());
        assert!(vad.take_early().is_none());
        assert!(vad.feed(&quiet(60)).is_empty());
        let early = vad.take_early().expect("an early copy at 450 ms");
        assert!(vad.take_early().is_none(), "handed out once");
        let done = vad.feed(&quiet(400));
        assert_eq!(done.len(), 1);
        assert!(vad.ended_as_early());
        assert!(done[0].len() > early.len() && done[0][..early.len()] == early[..]);
        // A pause of 500 ms and more words: the early copy is out of date.
        let mut vad = Vad::default();
        vad.feed(&tone(2000));
        vad.feed(&quiet(500));
        let first = vad.take_early().expect("the first pause's copy");
        vad.feed(&tone(800));
        assert!(!vad.early_live, "speech went on");
        // The next pause hands out a newer copy: that one is the stretch's.
        vad.feed(&quiet(470));
        let second = vad.take_early().expect("the second pause's copy");
        assert!(second.len() > first.len() + 16 * 800);
        let done = vad.feed(&quiet(400));
        assert_eq!(done.len(), 1);
        assert!(vad.ended_as_early() && done[0][..second.len()] == second[..]);
        // Speech right up to a stretch that is too long: no early copy counts.
        let mut vad = Vad::default();
        vad.feed(&tone(1000));
        vad.feed(&quiet(500));
        let _ = vad.take_early();
        let done = vad.feed(&tone(12_000));
        assert_eq!(done.len(), 1);
        assert!(!vad.ended_as_early());
        // Off: never.
        let mut vad = Vad { early: 0, ..Vad::default() };
        vad.feed(&tone(2000));
        vad.feed(&quiet(900));
        assert!(vad.take_early().is_none() && !vad.ended_as_early());
    }
}
