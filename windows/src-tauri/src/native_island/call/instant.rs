// Instant voice in the native call (Rust UI stage 6, item 3): a real-time voice model hears
// the microphone and answers in its own voice, instead of speech → AI → voice. No WebRTC:
// Gemini Live and OpenAI Realtime are both spoken over a WebSocket (tokio-tungstenite and
// the tokio-rustls / ring already in the tree), and the keys stay in Rust (Gemini gets a
// one-use token, OpenAI the user's key in a header, as calls.rs sends it). The microphone is
// the call's own (16 kHz); the model's 24 kHz voice is played with rodio. src/voice/instant.ts
// is the web island's version. Pure parts first (tested on Linux), then the session.

#![cfg_attr(not(windows), allow(dead_code))]

use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    OpenAi,
    Gemini,
}

impl Provider {
    pub fn of(instant_voice: &str) -> Option<Provider> {
        match instant_voice {
            "openai" => Some(Provider::OpenAi),
            "gemini" => Some(Provider::Gemini),
            _ => None,
        }
    }
}

/// What the model sends, for the call.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Ready,
    /// What you said so far, what Groovy is saying so far.
    You(String),
    Groovy(String),
    /// His voice: 24 kHz mono.
    Audio(Vec<f32>),
    /// You talked over him: he stops at once.
    Interrupted,
    /// A turn finished: what you said and what he answered (for the summary).
    Turn(String, String),
    /// It ended: None by hanging up, else why.
    Closed(Option<String>),
}

/// Both models speak back at this rate.
pub const OUT_RATE: u32 = 24_000;

/// -1…1 floats → little-endian 16-bit PCM.
pub fn pcm16(samples: &[f32]) -> Vec<u8> {
    samples.iter().flat_map(|v| ((v.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()).collect()
}

/// Little-endian 16-bit PCM → -1…1 floats.
pub fn from_pcm16(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
}

/// 16 kHz → 24 kHz (OpenAI's input), linear.
pub fn up_16_to_24(s: &[f32]) -> Vec<f32> {
    let n = s.len() * 3 / 2;
    (0..n)
        .map(|i| {
            let x = i as f32 * 2.0 / 3.0;
            let (j, f) = (x as usize, x.fract());
            let a = s.get(j).copied().unwrap_or(0.0);
            let b = s.get(j + 1).copied().unwrap_or(a);
            a + (b - a) * f
        })
        .collect()
}

pub fn b64_decode(s: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for v in s.bytes().filter_map(val) {
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

/// A piece of microphone (16 kHz) as the provider takes it.
pub fn input(p: Provider, mic16k: &[f32]) -> String {
    match p {
        Provider::Gemini => json!({ "realtimeInput": { "audio": { "data": crate::okgroovy::base64(&pcm16(mic16k)), "mimeType": "audio/pcm;rate=16000" } } }).to_string(),
        Provider::OpenAi => json!({ "type": "input_audio_buffer.append", "audio": crate::okgroovy::base64(&pcm16(&up_16_to_24(mic16k))) }).to_string(),
    }
}

/// The captions of the turn so far (you, Groovy).
#[derive(Default)]
pub struct Turn {
    pub you: String,
    pub groovy: String,
}

/// One message from the model, as events (instant.ts's onmessage; OpenAI's Realtime events).
pub fn parse(p: Provider, text: &str, turn: &mut Turn) -> Vec<Ev> {
    let Ok(m) = serde_json::from_str::<Value>(text) else { return vec![] };
    let mut out = vec![];
    let done = |turn: &mut Turn, out: &mut Vec<Ev>| {
        if !turn.you.is_empty() || !turn.groovy.is_empty() {
            out.push(Ev::Turn(std::mem::take(&mut turn.you), std::mem::take(&mut turn.groovy)));
        }
    };
    match p {
        Provider::Gemini => {
            if !m["setupComplete"].is_null() {
                out.push(Ev::Ready);
            }
            let c = &m["serverContent"];
            if c["interrupted"] == true {
                out.push(Ev::Interrupted);
                if !turn.groovy.is_empty() {
                    out.push(Ev::Turn(std::mem::take(&mut turn.you), std::mem::take(&mut turn.groovy)));
                }
            }
            if let Some(t) = c["inputTranscription"]["text"].as_str().filter(|t| !t.is_empty()) {
                turn.you.push_str(t);
                out.push(Ev::You(turn.you.clone()));
            }
            if let Some(t) = c["outputTranscription"]["text"].as_str().filter(|t| !t.is_empty()) {
                turn.groovy.push_str(t);
                out.push(Ev::Groovy(turn.groovy.clone()));
            }
            for part in c["modelTurn"]["parts"].as_array().into_iter().flatten() {
                if let Some(d) = part["inlineData"]["data"].as_str() {
                    out.push(Ev::Audio(from_pcm16(&b64_decode(d))));
                }
            }
            if c["turnComplete"] == true {
                done(turn, &mut out);
            }
        }
        Provider::OpenAi => match m["type"].as_str().unwrap_or("") {
            "session.created" | "session.updated" => out.push(Ev::Ready),
            // The GA names and the beta's.
            "response.output_audio.delta" | "response.audio.delta" => out.push(Ev::Audio(from_pcm16(&b64_decode(m["delta"].as_str().unwrap_or(""))))),
            "response.output_audio_transcript.delta" | "response.audio_transcript.delta" => {
                turn.groovy.push_str(m["delta"].as_str().unwrap_or(""));
                out.push(Ev::Groovy(turn.groovy.clone()));
            }
            "conversation.item.input_audio_transcription.completed" => {
                turn.you = m["transcript"].as_str().unwrap_or("").trim().to_string();
                if !turn.you.is_empty() {
                    out.push(Ev::You(turn.you.clone()));
                }
            }
            "input_audio_buffer.speech_started" => out.push(Ev::Interrupted),
            "response.done" => done(turn, &mut out),
            "error" => out.push(Ev::Closed(Some(m["error"]["message"].as_str().unwrap_or("OpenAI Realtime failed.").to_string()))),
            _ => {}
        },
    }
    out
}

#[cfg(windows)]
pub use os::start;

#[cfg(windows)]
mod os {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};
    use std::time::Duration;

    use futures_util::{SinkExt, StreamExt};
    use tauri::AppHandle;
    use tokio::net::TcpStream;
    use tokio_rustls::rustls::pki_types::ServerName;
    use tokio_rustls::rustls::version::{TLS12, TLS13};
    use tokio_rustls::rustls::{crypto::ring as ring_provider, ClientConfig, RootCertStore};
    use tokio_rustls::TlsConnector;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::Message;

    use super::*;

    const GEMINI_WS: &str = "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1alpha.GenerativeService.BidiGenerateContentConstrained";

    enum Play {
        Samples(Vec<f32>),
        Stop,
    }

    /// A connected instant voice: the microphone goes in with `send`, his voice plays here.
    pub struct Session {
        pub provider: Provider,
        up: tokio::sync::mpsc::UnboundedSender<String>,
        play: mpsc::Sender<Play>,
        playing: Arc<AtomicBool>,
    }

    impl Session {
        pub fn send(&self, mic16k: &[f32]) {
            let _ = self.up.send(input(self.provider, mic16k));
        }
        pub fn play(&self, s: Vec<f32>) {
            self.playing.store(true, Ordering::SeqCst);
            let _ = self.play.send(Play::Samples(s));
        }
        /// You talked over him, or Stop talking: what he was saying stops.
        pub fn stop_voice(&self) {
            let _ = self.play.send(Play::Stop);
            self.playing.store(false, Ordering::SeqCst);
        }
        pub fn speaking(&self) -> bool {
            self.playing.load(Ordering::SeqCst)
        }
    }

    fn tls() -> Arc<ClientConfig> {
        let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        Arc::new(
            ClientConfig::builder_with_provider(Arc::new(ring_provider::default_provider()))
                .with_protocol_versions(&[&TLS13, &TLS12])
                .expect("the ring provider supports TLS 1.2 and 1.3")
                .with_root_certificates(roots)
                .with_no_client_auth(),
        )
    }

    /// His voice, on its own thread: the output device is open only during the call.
    fn player(playing: Arc<AtomicBool>) -> mpsc::Sender<Play> {
        let (tx, rx) = mpsc::channel::<Play>();
        let _ = std::thread::Builder::new().name("groovy-instant-voice".into()).spawn(move || {
            let Ok(mut sink) = rodio::DeviceSinkBuilder::open_default_sink() else {
                crate::log::voice("instant voice: no audio output");
                return;
            };
            sink.log_on_drop(false);
            let mut p = rodio::Player::connect_new(sink.mixer());
            loop {
                match rx.recv_timeout(Duration::from_millis(120)) {
                    Ok(Play::Samples(s)) => p.append(rodio::buffer::SamplesBuffer::new(std::num::NonZero::new(1).unwrap(), std::num::NonZero::new(OUT_RATE).unwrap(), s)),
                    Ok(Play::Stop) => {
                        p.stop();
                        p = rodio::Player::connect_new(sink.mixer());
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if p.empty() {
                    playing.store(false, Ordering::SeqCst);
                }
            }
        });
        tx
    }

    /// Connects (up to 15 s) and sends its setup; each event comes back through `on`. Err: why
    /// it couldn't, and the call goes on with Groovy's own voice (as the web call does).
    pub fn start(app: &AppHandle, provider: Provider, on: impl Fn(Ev) + Send + 'static) -> Result<Session, String> {
        let (url, auth, setup) = match provider {
            Provider::Gemini => {
                let v = tauri::async_runtime::block_on(crate::calls::instant_gemini_token(app.clone()))?;
                let token = v["token"].as_str().unwrap_or("").to_string();
                (format!("{GEMINI_WS}?access_token={}", token.replace('/', "%2F")), None, v["setup"].clone())
            }
            Provider::OpenAi => {
                let (url, key, session) = crate::calls::instant_openai_ws(app)?;
                (url, Some(key), session)
            }
        };
        let (up, mut up_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        tauri::async_runtime::spawn(async move {
            let connect = async {
                let host = url.split("://").nth(1).and_then(|r| r.split(['/', '?']).next()).unwrap_or("").to_string();
                let tcp = TcpStream::connect((host.as_str(), 443)).await.map_err(|e| e.to_string())?;
                let _ = tcp.set_nodelay(true);
                let name = ServerName::try_from(host.clone()).map_err(|e| e.to_string())?;
                let stream = TlsConnector::from(tls()).connect(name, tcp).await.map_err(|e| e.to_string())?;
                let mut req = url.as_str().into_client_request().map_err(|e| e.to_string())?;
                if let Some(key) = &auth {
                    req.headers_mut().insert("Authorization", format!("Bearer {key}").parse().map_err(|_| "bad key".to_string())?);
                }
                let (ws, _) = tokio_tungstenite::client_async(req, stream).await.map_err(|e| e.to_string())?;
                Ok::<_, String>(ws)
            };
            let mut ws = match tokio::time::timeout(Duration::from_secs(15), connect).await.unwrap_or(Err("timed out".into())) {
                Ok(ws) => ws,
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            if ws.send(Message::text(setup.to_string())).await.is_err() {
                let _ = ready_tx.send(Err("the setup was refused".into()));
                return;
            }
            let _ = ready_tx.send(Ok(()));
            let mut turn = Turn::default();
            let why = loop {
                tokio::select! {
                    out = up_rx.recv() => match out {
                        Some(m) => if ws.send(Message::text(m)).await.is_err() { break Some("the connection dropped".to_string()) },
                        None => {
                            let _ = ws.close(None).await;
                            break None;
                        }
                    },
                    got = ws.next() => match got {
                        Some(Ok(Message::Text(t))) => for e in parse(provider, t.as_str(), &mut turn) { on(e) },
                        Some(Ok(Message::Binary(b))) => if let Ok(t) = std::str::from_utf8(&b) { for e in parse(provider, t, &mut turn) { on(e) } },
                        Some(Ok(Message::Close(f))) => break f.filter(|f| u16::from(f.code) != 1000).map(|f| f.reason.to_string()).or(None),
                        Some(Ok(_)) => {}
                        Some(Err(e)) => break Some(e.to_string()),
                        None => break None,
                    },
                }
            };
            on(Ev::Closed(why));
        });
        match ready_rx.recv_timeout(Duration::from_secs(20)) {
            Ok(Ok(())) => {
                crate::log::line(format!("native call: instant voice ({provider:?}) connected"));
                let playing = Arc::new(AtomicBool::new(false));
                Ok(Session { provider, up, play: player(playing.clone()), playing })
            }
            Ok(Err(e)) => Err(e),
            Err(_) => Err("timed out".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_and_base64_go_both_ways() {
        let s = [0.0, 0.5, -0.5, 1.0, -1.0];
        let back = from_pcm16(&pcm16(&s));
        assert!(s.iter().zip(&back).all(|(a, b)| (a - b).abs() < 1e-3));
        assert_eq!(b64_decode(&crate::okgroovy::base64(b"hello world")), b"hello world");
        assert_eq!(up_16_to_24(&[0.0; 160]).len(), 240);
        assert_eq!(up_16_to_24(&[0.0, 1.0])[1], 2.0 / 3.0);
    }

    #[test]
    fn gemini_messages_are_instant_ts_s() {
        let mut t = Turn::default();
        assert_eq!(parse(Provider::Gemini, r#"{"setupComplete":{}}"#, &mut t), [Ev::Ready]);
        assert_eq!(parse(Provider::Gemini, r#"{"serverContent":{"inputTranscription":{"text":"hi "}}}"#, &mut t), [Ev::You("hi ".into())]);
        assert_eq!(parse(Provider::Gemini, r#"{"serverContent":{"inputTranscription":{"text":"there"}}}"#, &mut t), [Ev::You("hi there".into())]);
        let audio = crate::okgroovy::base64(&pcm16(&[0.25, -0.25]));
        let e = parse(Provider::Gemini, &format!(r#"{{"serverContent":{{"outputTranscription":{{"text":"Hello"}},"modelTurn":{{"parts":[{{"inlineData":{{"data":"{audio}"}}}}]}}}}}}"#), &mut t);
        assert_eq!(e[0], Ev::Groovy("Hello".into()));
        assert!(matches!(&e[1], Ev::Audio(s) if s.len() == 2));
        assert_eq!(parse(Provider::Gemini, r#"{"serverContent":{"turnComplete":true}}"#, &mut t), [Ev::Turn("hi there".into(), "Hello".into())]);
        assert!(parse(Provider::Gemini, "not json", &mut t).is_empty());
        let m: Value = serde_json::from_str(&input(Provider::Gemini, &[0.0; 4])).unwrap();
        assert_eq!(m["realtimeInput"]["audio"]["mimeType"], "audio/pcm;rate=16000");
    }

    #[test]
    fn openai_messages_are_the_realtime_events() {
        let mut t = Turn::default();
        assert_eq!(parse(Provider::OpenAi, r#"{"type":"session.updated"}"#, &mut t), [Ev::Ready]);
        assert_eq!(parse(Provider::OpenAi, r#"{"type":"input_audio_buffer.speech_started"}"#, &mut t), [Ev::Interrupted]);
        assert_eq!(parse(Provider::OpenAi, r#"{"type":"conversation.item.input_audio_transcription.completed","transcript":" ok "}"#, &mut t), [Ev::You("ok".into())]);
        assert_eq!(parse(Provider::OpenAi, r#"{"type":"response.output_audio_transcript.delta","delta":"Sure"}"#, &mut t), [Ev::Groovy("Sure".into())]);
        assert!(matches!(&parse(Provider::OpenAi, r#"{"type":"response.audio.delta","delta":"AAAA"}"#, &mut t)[0], Ev::Audio(s) if s.len() == 1));
        assert_eq!(parse(Provider::OpenAi, r#"{"type":"response.done"}"#, &mut t), [Ev::Turn("ok".into(), "Sure".into())]);
        assert!(matches!(&parse(Provider::OpenAi, r#"{"type":"error","error":{"message":"bad"}}"#, &mut t)[0], Ev::Closed(Some(m)) if m == "bad"));
        let m: Value = serde_json::from_str(&input(Provider::OpenAi, &[0.0; 160])).unwrap();
        assert_eq!(m["type"], "input_audio_buffer.append");
        assert_eq!(b64_decode(m["audio"].as_str().unwrap()).len(), 240 * 2, "24 kHz");
        assert_eq!(Provider::of("gemini"), Some(Provider::Gemini));
        assert_eq!(Provider::of("off"), None);
    }
}
