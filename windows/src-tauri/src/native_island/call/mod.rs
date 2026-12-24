// Rust UI stage 4: calls and dictation in the native chat, behind the same
// setting as the rest of the native island. The same Rust as the web call
// (island/voice.ts): the microphone through speech::audio (as callmic.rs gives
// it to the page), voice_call_active, voice_transcribe, voice_basic, chat_turn
// spoken, tts_say / tts_stop and the call summary. What the web call decides in
// TypeScript is ported, with its tests, to voice.rs. Instant voice (WebRTC /
// WebSocket) and LiveKit stay on the web island: a call with either chosen
// opens the web chat as before.
//
// Nothing runs between calls: the microphone, the worker and the speaker exist
// only while a call or a dictation does; the call bar redraws on a change of
// what it says, on the level (only while the microphone is open) and on the
// clock's second.

#[allow(dead_code)]
pub mod voice;

use voice::{CallState, Fix};

/// What the chat draws of a call or a dictation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CallBar {
    /// None: no call (a dictation may still listen).
    pub state: Option<CallState>,
    /// What the bar says: the stage, or the words heard so far.
    pub text: String,
    /// The microphone's level, 0…1, for the bands.
    pub level: f32,
    /// Seconds since the call began (the pill's clock).
    pub secs: u64,
    /// A failed stage's one fix.
    pub fix: Option<Fix>,
    /// He is speaking: Stop talking shows.
    pub speaking: bool,
    /// Dictating: the field's mic is on.
    pub dictating: bool,
}

impl CallBar {
    pub fn on_call(&self) -> bool {
        self.state.is_some()
    }
}

/// Whether a call with these settings runs natively (not instant voice or LiveKit).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn runs_natively(voice_engine: &str, instant_voice: &str) -> bool {
    voice_engine != "livekit" && !matches!(instant_voice, "openai" | "gemini")
}

#[cfg(windows)]
pub mod engine;

#[cfg(test)]
mod tests {
    #[test]
    fn instant_voice_and_livekit_stay_on_the_web_island() {
        assert!(super::runs_natively("whisper", ""));
        assert!(super::runs_natively("whisper", "off"));
        assert!(!super::runs_natively("livekit", ""));
        assert!(!super::runs_natively("whisper", "openai"));
        assert!(!super::runs_natively("whisper", "gemini"));
    }
}
