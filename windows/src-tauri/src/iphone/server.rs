// The iPhone web app's server (docs/IPHONE_WEB.md). Plain HTTP on two kinds of socket, each only
// while the owner has the iPhone app turned on:
//   * 127.0.0.1, for `tailscale serve`, which gives the phone https://<pc>.<tailnet>.ts.net with a
//     real certificate (needed for the microphone and the Screen tab), inside the tailnet only;
//   * optionally the home Wi-Fi address, for text chat when Tailscale isn't set up.
// Nothing is ever opened to the internet: no port forwarding, no Funnel, no relay.
//
// Every /api call but /api/pair is signed with the device key (auth.rs); the WebSocket of the
// Screen tab is signed in its URL, then bound to its connection. Origin and Host are checked, no
// CORS header is ever sent, and the answers carry a strict CSP (http.rs).

use std::collections::HashMap;
use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch, Semaphore};
use tokio_tungstenite::tungstenite::protocol::Role;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

use super::auth::{self, Auth, Device, Refusal, Signed};
use super::http::{self, Request};
use super::stream::{self, Monitor, Pace, Rect};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

pub const MAX_CONNS: usize = 24;
const HEAD_TIMEOUT: Duration = Duration::from_secs(15);
pub const MAX_JSON: usize = 64 * 1024;
/// About 60 s of 16 kHz mono speech.
pub const MAX_VOICE: usize = 2 * 1024 * 1024;
pub const MAX_TEXT: usize = 4000;

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// A brain's answer for the phone.
#[derive(Debug, Clone, Default)]
pub struct Reply {
    pub text: String,
    /// A laptop action waiting for the owner's OK: (id, label).
    pub action: Option<(u64, String)>,
}

/// What a phone may do that needs the laptop's OK the first time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    View,
    Control,
}

/// Who is watching, for the laptop's indicator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Watch {
    Viewing(String),
    Controlling(String),
}

/// Why the screen can't be seen or touched now.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Blocked {
    /// A UAC prompt, the lock screen or another secure desktop: Windows doesn't allow it.
    Secure,
    Other(String),
}

/// Mouse and keys from the phone, already checked and mapped to the desktop.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Click { x: i32, y: i32, right: bool },
    Drag { x: i32, y: i32, phase: u8 },
    Scroll { x: i32, y: i32, dx: i32, dy: i32 },
    Key(&'static str),
    Text(String),
}

/// One capture session of a monitor: the picture at `w`×`h` RGB, None when nothing changed.
pub trait Capture: Send {
    fn grab(&mut self, w: u32, h: u32, wait: Duration) -> Result<Option<Vec<u8>>, Blocked>;
}

pub trait Screen: Send + Sync {
    fn monitors(&self) -> Vec<Monitor>;
    fn open(&self, monitor: usize) -> Result<Box<dyn Capture>, Blocked>;
    fn input(&self, ev: Input) -> Result<(), Blocked>;
    /// BGR rows to JPEG.
    fn encode(&self, bgr: &[u8], w: u32, h: u32, quality: f32) -> Result<Vec<u8>, String>;
}

/// A paired phone as the laptop keeps it (in the OS keystore).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub id: String,
    pub name: String,
    pub key: String,
    pub added: u64,
    #[serde(default)]
    pub view: bool,
    #[serde(default)]
    pub control: bool,
    #[serde(default)]
    pub seen: u64,
}

/// Everything the server needs from Groovy: the real one is in mod.rs, the tests use a mock.
pub trait Backend: Send + Sync + 'static {
    /// The laptop's state for the phone: brain, models, memory, a waiting agent approval.
    fn status(&self) -> Value;
    fn chat(&self, model: Option<String>, text: String, deltas: mpsc::UnboundedSender<String>) -> BoxFuture<Result<Reply, String>>;
    fn reset(&self);
    fn decide(&self, id: u64, decision: &str) -> Result<String, String>;
    fn agent_decide(&self, request_id: &str, allow: bool) -> bool;
    fn transcribe(&self, pcm: Vec<i16>) -> BoxFuture<Result<String, String>>;
    /// Groovy's voice for one sentence: (mime, bytes), None when the phone's own voice should say it.
    fn speak(&self, text: String) -> BoxFuture<Option<(String, Vec<u8>)>>;
    /// The laptop's OK for a phone the first time it views or controls.
    fn ask_laptop(&self, name: &str, what: Ask) -> BoxFuture<bool>;
    fn screen(&self) -> Option<Arc<dyn Screen>>;
    /// The laptop's indicator: who watches now (None: nobody).
    fn watching(&self, who: Option<Watch>);
    fn save(&self, devices: &[Saved]);
    /// Session start and end, who and when; never what was seen or typed.
    fn log(&self, line: String);
    /// The app's files: (bytes, content type).
    fn asset(&self, path: &str) -> Option<(Vec<u8>, &'static str)>;
}

pub struct Shared {
    pub backend: Arc<dyn Backend>,
    pub auth: Mutex<Auth>,
    pub saved: Mutex<Vec<Saved>>,
    /// Hosts the Host header may name (DNS rebinding).
    pub hosts: Mutex<Vec<String>>,
    /// Bumped by the laptop's Stop: every Screen session ends.
    pub stop: watch::Sender<u64>,
    conns: Arc<Semaphore>,
    viewers: Mutex<HashMap<u64, Watch>>,
    next_session: AtomicU64,
}

impl Shared {
    pub fn new(backend: Arc<dyn Backend>, saved: Vec<Saved>) -> Arc<Shared> {
        let devices = saved
            .iter()
            .filter_map(|s| Some(Device { id: s.id.clone(), name: s.name.clone(), key: auth::unhex(&s.key)?, added: s.added }))
            .collect();
        Arc::new(Shared {
            backend,
            auth: Mutex::new(Auth::new(devices)),
            saved: Mutex::new(saved),
            hosts: Mutex::new(Vec::new()),
            stop: watch::channel(0).0,
            conns: Arc::new(Semaphore::new(MAX_CONNS)),
            viewers: Mutex::new(HashMap::new()),
            next_session: AtomicU64::new(1),
        })
    }

    pub fn devices(&self) -> Vec<Saved> {
        self.saved.lock().unwrap().clone()
    }

    pub fn remove(&self, id: &str) -> bool {
        let gone = self.auth.lock().unwrap().remove(id);
        let list = {
            let mut s = self.saved.lock().unwrap();
            s.retain(|d| d.id != id);
            s.clone()
        };
        if gone {
            self.backend.save(&list);
            // A removed phone's Screen session ends too.
            self.stop_viewing();
        }
        gone
    }

    pub fn stop_viewing(&self) {
        self.stop.send_modify(|n| *n += 1);
    }

    fn grant(&self, id: &str, what: Ask) -> bool {
        self.saved.lock().unwrap().iter().any(|d| d.id == id && if what == Ask::View { d.view } else { d.control })
    }

    fn set_grant(&self, id: &str, what: Ask) {
        let list = {
            let mut s = self.saved.lock().unwrap();
            for d in s.iter_mut().filter(|d| d.id == id) {
                match what {
                    Ask::View => d.view = true,
                    Ask::Control => d.control = true,
                }
            }
            s.clone()
        };
        self.backend.save(&list);
    }

    fn name_of(&self, id: &str) -> String {
        self.saved.lock().unwrap().iter().find(|d| d.id == id).map(|d| d.name.clone()).unwrap_or_else(|| "iPhone".into())
    }

    fn touch(&self, id: &str, now: u64) {
        if let Some(d) = self.saved.lock().unwrap().iter_mut().find(|d| d.id == id) {
            d.seen = now;
        }
    }

    fn set_watch(&self, session: u64, w: Option<Watch>) {
        let top = {
            let mut v = self.viewers.lock().unwrap();
            match w {
                Some(w) => v.insert(session, w),
                None => v.remove(&session),
            };
            // Controlling shows over viewing.
            v.values().find(|w| matches!(w, Watch::Controlling(_))).or_else(|| v.values().next()).cloned()
        };
        self.backend.watching(top);
    }

    pub fn watching_now(&self) -> usize {
        self.viewers.lock().unwrap().len()
    }
}

/// A running server: dropping the senders stops its listeners.
pub struct Handle {
    stop: watch::Sender<bool>,
}

impl Handle {
    pub fn stop(self) {
        let _ = self.stop.send(true);
    }
}

/// Serves on each listener until stopped. `secure` per listener: whether it is the one behind
/// `tailscale serve` (HTTPS on the phone's side), which voice and the screen need.
pub fn serve(listeners: Vec<(TcpListener, bool)>, shared: Arc<Shared>) -> Handle {
    let (tx, rx) = watch::channel(false);
    for (listener, secure) in listeners {
        let shared = shared.clone();
        let mut rx = rx.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = rx.changed() => break,
                    accepted = listener.accept() => {
                        let Ok((tcp, peer)) = accepted else { continue };
                        let Ok(permit) = shared.conns.clone().try_acquire_owned() else { continue };
                        let shared = shared.clone();
                        let stop = rx.clone();
                        tokio::spawn(async move {
                            let _permit = permit;
                            one(tcp, peer.ip(), secure, shared, stop).await;
                        });
                    }
                }
            }
        });
    }
    // The Screen sessions end with the server.
    {
        let shared = shared.clone();
        let mut rx = rx.clone();
        tokio::spawn(async move {
            let _ = rx.changed().await;
            shared.stop_viewing();
        });
    }
    Handle { stop: tx }
}

fn max_body(path: &str) -> usize {
    if path == "/api/voice" {
        MAX_VOICE
    } else {
        MAX_JSON
    }
}

fn host_ok(shared: &Shared, req: &Request) -> bool {
    let Some(host) = req.header("host") else { return false };
    let host = host.to_ascii_lowercase();
    let name = host.rsplit_once(':').map_or(host.as_str(), |(h, _)| h);
    name.ends_with(".ts.net") || shared.hosts.lock().unwrap().iter().any(|h| *h == host || h == name)
}

/// A browser's Origin, when it sends one, must be this same site.
fn origin_ok(req: &Request) -> bool {
    match req.header("origin") {
        None => true,
        Some(o) => {
            let host = req.header("x-forwarded-host").or(req.header("host")).unwrap_or("");
            let o = o.to_ascii_lowercase();
            let host = host.to_ascii_lowercase();
            o == format!("https://{host}") || o == format!("http://{host}")
        }
    }
}

/// The phone's address: behind `tailscale serve` everything comes from loopback, so the
/// forwarded address counts there (only there: anywhere else the header is the client's word).
fn client_ip(peer: IpAddr, req: &Request) -> IpAddr {
    if peer.is_loopback() {
        if let Some(ip) = req.header("x-forwarded-for").and_then(|v| v.split(',').next()).and_then(|v| v.trim().parse().ok()) {
            return ip;
        }
    }
    peer
}

async fn one(mut tcp: TcpStream, peer: IpAddr, secure: bool, shared: Arc<Shared>, stop: watch::Receiver<bool>) {
    let _ = tcp.set_nodelay(true);
    let req = match tokio::time::timeout(HEAD_TIMEOUT, http::read_request(&mut tcp, max_body)).await {
        Ok(Ok(r)) => r,
        Ok(Err(http::ReadError::TooBig)) => {
            let _ = http::json(&mut tcp, 413, &json!({ "error": "too-big" })).await;
            return;
        }
        _ => return,
    };
    if !host_ok(&shared, &req) {
        let _ = http::json(&mut tcp, 421, &json!({ "error": "host" })).await;
        return;
    }
    if !origin_ok(&req) {
        let _ = http::json(&mut tcp, 403, &json!({ "error": "origin" })).await;
        return;
    }
    let ip = client_ip(peer, &req);
    if !req.path.starts_with("/api/") {
        return static_file(&mut tcp, &shared, &req).await;
    }
    if req.path == "/api/pair" && req.method == "POST" {
        return pair(&mut tcp, &shared, ip, &req).await;
    }
    if req.path == "/api/ws" && http::is_ws_upgrade(&req) {
        let device = {
            let q = |k: &str| req.query.get(k).map(|s| s.as_str()).unwrap_or("");
            let s = Signed { device: q("d"), time: q("t").parse().unwrap_or(0), nonce: q("n"), sig: q("s") };
            shared.auth.lock().unwrap().verify(ip, &s, "GET", "/api/ws", &auth::sha256_hex(b""), now_ms())
        };
        let device = match device {
            Ok(d) => d,
            Err(r) => return refuse(&mut tcp, r).await,
        };
        let key = req.header("sec-websocket-key").unwrap_or("").to_string();
        if tcp.write_all(&http::ws_response(&key)).await.is_err() {
            return;
        }
        let ws = WebSocketStream::from_raw_socket(tcp, Role::Server, None).await;
        return screen_session(ws, device, secure, shared, stop).await;
    }
    // Everything else is signed.
    let device = {
        let h = |k: &str| req.header(k).unwrap_or("");
        let s = Signed { device: h("x-groovy-device"), time: h("x-groovy-time").parse().unwrap_or(0), nonce: h("x-groovy-nonce"), sig: h("x-groovy-sig") };
        shared.auth.lock().unwrap().verify(ip, &s, &req.method, &req.path, &auth::sha256_hex(&req.body), now_ms())
    };
    let device = match device {
        Ok(d) => d,
        Err(r) => return refuse(&mut tcp, r).await,
    };
    shared.touch(&device, now_ms());
    let body: Value = if req.path == "/api/voice" { Value::Null } else { serde_json::from_slice(&req.body).unwrap_or(Value::Null) };
    let _ = match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/status") => {
            let mut s = shared.backend.status();
            s["secure"] = json!(secure);
            s["name"] = json!(shared.name_of(&device));
            s["screen"] = json!(shared.backend.screen().is_some());
            http::json(&mut tcp, 200, &s).await
        }
        ("POST", "/api/chat") => chat(&mut tcp, &shared, &body).await,
        ("POST", "/api/voice") => voice(&mut tcp, &shared, secure, &req).await,
        ("POST", "/api/decide") => {
            let r = match (body["id"].as_str().and_then(|s| s.parse::<u64>().ok()), body["decision"].as_str()) {
                (Some(id), Some(d @ ("once" | "always" | "deny"))) => shared.backend.decide(id, d),
                _ => Err("bad request".into()),
            };
            match r {
                Ok(text) => http::json(&mut tcp, 200, &json!({ "text": text })).await,
                Err(e) => http::json(&mut tcp, 400, &json!({ "error": e })).await,
            }
        }
        ("POST", "/api/agent") => {
            let ok = body["requestId"].as_str().is_some_and(|id| shared.backend.agent_decide(id, body["allow"] == true));
            http::json(&mut tcp, if ok { 200 } else { 410 }, &json!({ "ok": ok })).await
        }
        ("POST", "/api/reset") => {
            shared.backend.reset();
            http::json(&mut tcp, 200, &json!({ "ok": true })).await
        }
        ("POST", "/api/forget") => {
            // The phone unpairs itself.
            shared.remove(&device);
            http::json(&mut tcp, 200, &json!({ "ok": true })).await
        }
        _ => http::json(&mut tcp, 404, &json!({ "error": "not-found" })).await,
    };
}

async fn refuse(tcp: &mut TcpStream, r: Refusal) {
    // A short pause makes guessing slow even before the lockout.
    if r == Refusal::Denied {
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let _ = http::json(tcp, r.status(), &json!({ "error": r.code() })).await;
}

async fn static_file(tcp: &mut TcpStream, shared: &Shared, req: &Request) {
    if req.method != "GET" {
        let _ = http::json(tcp, 405, &json!({ "error": "method" })).await;
        return;
    }
    let path = if req.path == "/" { "/index.html" } else { req.path.as_str() };
    match shared.backend.asset(path) {
        // The shell is cached by the service worker; the hashed files never change.
        Some((bytes, mime)) => {
            let cache = if path.starts_with("/assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
            let _ = http::respond(tcp, 200, mime, &bytes, cache).await;
        }
        None => {
            let _ = http::json(tcp, 404, &json!({ "error": "not-found" })).await;
        }
    }
}

async fn pair(tcp: &mut TcpStream, shared: &Shared, ip: IpAddr, req: &Request) {
    let b: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    let s = |k: &str| b[k].as_str().unwrap_or("").to_string();
    let name = auth::clean_name(&s("name"));
    let result = shared.auth.lock().unwrap().pair(ip, &s("offer"), b["time"].as_u64().unwrap_or(0), &s("nonce"), &s("name"), &s("sig"), now_ms());
    match result {
        Ok(d) => {
            let list = {
                let mut saved = shared.saved.lock().unwrap();
                saved.push(Saved { id: d.id.clone(), name: name.clone(), key: auth::hex(&d.key), added: d.added, view: false, control: false, seen: d.added });
                saved.clone()
            };
            shared.backend.save(&list);
            shared.backend.log(format!("iphone: paired a new phone ({name})"));
            let _ = http::json(tcp, 200, &json!({ "device": d.id, "name": name })).await;
        }
        Err(r) => refuse(tcp, r).await,
    }
}

async fn ndjson(tcp: &mut TcpStream, v: Value) -> bool {
    let mut line = v.to_string();
    line.push('\n');
    http::chunk(tcp, line.as_bytes()).await.is_ok()
}

/// One chat turn, its text streamed as it is written. "Show me my laptop screen" opens the
/// Screen tab at once, with no AI turn.
async fn chat_turn(tcp: &mut TcpStream, shared: &Shared, model: Option<String>, text: String) -> Option<String> {
    if stream::wants_screen(&text) {
        let ok = shared.backend.screen().is_some();
        let words = if ok { "Here's your laptop screen." } else { "I can't show the screen from this computer." };
        ndjson(tcp, json!({ "t": "done", "text": words, "open": if ok { "screen" } else { "" } })).await;
        return Some(words.to_string());
    }
    let (dtx, mut drx) = mpsc::unbounded_channel::<String>();
    let mut fut = shared.backend.chat(model, text, dtx);
    let mut last = String::new();
    let result = loop {
        tokio::select! {
            r = &mut fut => break r,
            Some(so_far) = drx.recv() => {
                if so_far != last {
                    last = so_far;
                    // A phone that left stops the turn (the future is dropped).
                    if !ndjson(tcp, json!({ "t": "delta", "text": last })).await {
                        return None;
                    }
                }
            }
        }
    };
    match result {
        Ok(r) => {
            let mut v = json!({ "t": "done", "text": r.text });
            if let Some((id, label)) = r.action {
                v["action"] = json!({ "id": id.to_string(), "label": label });
            }
            ndjson(tcp, v).await;
            Some(r.text)
        }
        Err(e) => {
            ndjson(tcp, json!({ "t": "error", "text": e.chars().take(300).collect::<String>() })).await;
            None
        }
    }
}

async fn chat(tcp: &mut TcpStream, shared: &Shared, body: &Value) -> std::io::Result<()> {
    let text = body["text"].as_str().unwrap_or("").trim().to_string();
    if text.is_empty() || text.chars().count() > MAX_TEXT {
        return http::json(tcp, 400, &json!({ "error": "text" })).await;
    }
    let model = body["model"].as_str().filter(|m| !m.is_empty() && m.len() < 200).map(str::to_string);
    tcp.write_all(&http::head_bytes(200, "application/x-ndjson", None, "no-store")).await?;
    chat_turn(tcp, shared, model, text).await;
    http::end_chunks(tcp).await
}

/// The text cut into sentences for the voice, so the first plays while the next is made.
pub fn sentences(text: &str) -> Vec<String> {
    let clean: String = text.chars().filter(|c| !matches!(c, '*' | '_' | '`' | '#')).collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in clean.chars() {
        cur.push(c);
        if matches!(c, '.' | '!' | '?' | '\n') && cur.trim().chars().count() > 12 {
            out.push(cur.trim().to_string());
            cur.clear();
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out.into_iter().filter(|s| !s.is_empty()).take(12).collect()
}

/// Push-to-talk: 16 kHz mono 16-bit PCM in, the words heard, the answer and Groovy's voice out.
async fn voice(tcp: &mut TcpStream, shared: &Shared, secure: bool, req: &Request) -> std::io::Result<()> {
    if req.body.len() < 3200 || req.body.len() % 2 != 0 {
        return http::json(tcp, 400, &json!({ "error": "audio" })).await;
    }
    let _ = secure; // The browser only records on HTTPS; the server takes it either way.
    let pcm: Vec<i16> = req.body.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    tcp.write_all(&http::head_bytes(200, "application/x-ndjson", None, "no-store")).await?;
    let heard = shared.backend.transcribe(pcm).await;
    let heard = match heard {
        Ok(t) if !t.trim().is_empty() => t.trim().to_string(),
        Ok(_) => {
            ndjson(tcp, json!({ "t": "error", "text": "I didn't catch that." })).await;
            return http::end_chunks(tcp).await;
        }
        Err(e) => {
            ndjson(tcp, json!({ "t": "error", "text": e.chars().take(300).collect::<String>() })).await;
            return http::end_chunks(tcp).await;
        }
    };
    if !ndjson(tcp, json!({ "t": "heard", "text": heard })).await {
        return Ok(());
    }
    let model = req.query.get("model").filter(|m| !m.is_empty() && m.len() < 200).cloned();
    if let Some(answer) = chat_turn(tcp, shared, model, heard).await {
        use base64::Engine;
        for s in sentences(&answer) {
            match shared.backend.speak(s.clone()).await {
                Some((mime, bytes)) => {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                    if !ndjson(tcp, json!({ "t": "audio", "mime": mime, "data": b64 })).await {
                        return Ok(());
                    }
                }
                None => {
                    ndjson(tcp, json!({ "t": "say", "text": s })).await;
                }
            }
        }
    }
    http::end_chunks(tcp).await
}

// ── The Screen tab ──────────────────────────────────────────────────────────────────────────────

type Ws = WebSocketStream<TcpStream>;

enum ToWs {
    Text(String),
    Bin(Vec<u8>),
}

/// The capture thread's handle: it stops when this is dropped.
struct Streamer {
    run: Arc<AtomicBool>,
    pace: Arc<Mutex<Pace>>,
    credits: Arc<(Mutex<u32>, std::sync::Condvar)>,
    sent: Arc<Mutex<HashMap<u32, (Instant, usize)>>>,
}

impl Drop for Streamer {
    fn drop(&mut self) {
        self.run.store(false, Ordering::SeqCst);
        self.credits.1.notify_all();
    }
}

fn start_streamer(screen: Arc<dyn Screen>, monitor: usize, want_w: u32, out: mpsc::Sender<ToWs>) -> Result<Streamer, Blocked> {
    let mut cap = screen.open(monitor)?;
    let mon = screen.monitors().get(monitor).copied().ok_or_else(|| Blocked::Other("no such monitor".into()))?;
    let s = Streamer {
        run: Arc::new(AtomicBool::new(true)),
        pace: Arc::new(Mutex::new(Pace::default())),
        credits: Arc::new((Mutex::new(stream::MAX_IN_FLIGHT), std::sync::Condvar::new())),
        sent: Arc::new(Mutex::new(HashMap::new())),
    };
    let (run, pace, credits, sent) = (s.run.clone(), s.pace.clone(), s.credits.clone(), s.sent.clone());
    std::thread::Builder::new()
        .name("iphone-screen".into())
        .spawn(move || {
            let mut prev: Option<Vec<u8>> = None;
            let mut seq = 0u32;
            let mut secure = false;
            while run.load(Ordering::SeqCst) {
                // Wait for the phone to take what was sent (a weak link slows the stream down).
                {
                    let (m, cv) = &*credits;
                    let mut c = m.lock().unwrap();
                    while *c == 0 && run.load(Ordering::SeqCst) {
                        c = cv.wait_timeout(c, Duration::from_millis(500)).unwrap().0;
                    }
                    if !run.load(Ordering::SeqCst) {
                        break;
                    }
                }
                let (interval, q, scale) = {
                    let p = pace.lock().unwrap();
                    (p.interval(), p.quality, p.scale)
                };
                let started = Instant::now();
                let (w, h) = stream::stream_size(mon.width, mon.height, want_w, scale);
                if prev.as_ref().is_some_and(|p| p.len() != (w * h * 3) as usize) {
                    prev = None;
                }
                match cap.grab(w, h, Duration::from_millis(250)) {
                    Err(Blocked::Secure) => {
                        if !secure {
                            secure = true;
                            let _ = out.blocking_send(ToWs::Text(json!({ "t": "secure" }).to_string()));
                        }
                        std::thread::sleep(Duration::from_millis(500));
                        // The secure desktop ends: start again from a whole frame.
                        if let Ok(c) = screen.open(monitor) {
                            cap = c;
                        }
                        prev = None;
                        continue;
                    }
                    Err(Blocked::Other(e)) => {
                        let _ = out.blocking_send(ToWs::Text(json!({ "t": "error", "text": e }).to_string()));
                        break;
                    }
                    Ok(None) => continue,
                    Ok(Some(rgb)) => {
                        if secure {
                            secure = false;
                            let _ = out.blocking_send(ToWs::Text(json!({ "t": "unsecure" }).to_string()));
                        }
                        let rects: Vec<Rect> = stream::changed_rects(prev.as_deref(), &rgb, w, h);
                        if !rects.is_empty() {
                            seq = seq.wrapping_add(1) & 0x7fff_ffff;
                            let mut pieces: Vec<Vec<u8>> = Vec::with_capacity(rects.len());
                            for r in rects {
                                let Ok(jpeg) = screen.encode(&stream::crop_bgr(&rgb, w, r), r.w, r.h, q) else { continue };
                                let mut msg = stream::piece_header(seq, r, w, h).to_vec();
                                msg.extend_from_slice(&jpeg);
                                pieces.push(msg);
                            }
                            // The last piece of a frame is marked, so the phone acknowledges once.
                            if let Some(last) = pieces.last_mut() {
                                last[3] |= 0x80;
                                let bytes = pieces.iter().map(|p| p.len()).sum();
                                // Booked before it is sent: a quick phone's acknowledgement must find it.
                                sent.lock().unwrap().insert(seq, (Instant::now(), bytes));
                                *credits.0.lock().unwrap() -= 1;
                            }
                            for msg in pieces {
                                if out.blocking_send(ToWs::Bin(msg)).is_err() {
                                    return;
                                }
                            }
                            prev = Some(rgb);
                        }
                    }
                }
                // Never faster than the pace allows; nothing at all when nothing changes.
                if let Some(rest) = interval.checked_sub(started.elapsed()) {
                    std::thread::sleep(rest);
                }
            }
        })
        .map_err(|e| Blocked::Other(e.to_string()))?;
    Ok(s)
}

fn map(mons: &[Monitor], monitor: usize, v: &Value) -> Option<(i32, i32)> {
    stream::map_point(*mons.get(monitor)?, v["x"].as_f64()?, v["y"].as_f64()?)
}

async fn screen_session(ws: Ws, device: String, secure: bool, shared: Arc<Shared>, mut stop: watch::Receiver<bool>) {
    let (mut sink, mut source) = ws.split();
    let name = shared.name_of(&device);
    let session = shared.next_session.fetch_add(1, Ordering::Relaxed);
    let (tx, mut rx) = mpsc::channel::<ToWs>(8);
    let writer = tokio::spawn(async move {
        while let Some(m) = rx.recv().await {
            let msg = match m {
                ToWs::Text(t) => Message::text(t),
                ToWs::Bin(b) => Message::binary(b),
            };
            if sink.send(msg).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });
    let say = |v: Value| {
        let tx = tx.clone();
        async move {
            let _ = tx.send(ToWs::Text(v.to_string())).await;
        }
    };
    let Some(screen) = shared.backend.screen() else {
        say(json!({ "t": "error", "text": "This computer can't share its screen." })).await;
        drop(tx);
        let _ = writer.await;
        return;
    };
    // The microphone and the screen go only over the Tailscale address (HTTPS).
    if !secure {
        say(json!({ "t": "insecure" })).await;
        drop(tx);
        let _ = writer.await;
        return;
    }
    let mut stop_all = shared.stop.subscribe();
    let mons = screen.monitors();
    say(json!({ "t": "hello", "monitors": mons.iter().map(|m| json!({ "w": m.width, "h": m.height })).collect::<Vec<_>>() })).await;
    let mut streamer: Option<Streamer> = None;
    let mut monitor = 0usize;
    let mut control = false;
    let mut limit = stream::InputLimit::new(now_ms());
    let started = now_ms();
    let mut logged = false;
    loop {
        let msg = tokio::select! {
            _ = stop.changed() => break,
            _ = stop_all.changed() => {
                say(json!({ "t": "stopped" })).await;
                break;
            }
            m = source.next() => m,
        };
        let Some(Ok(msg)) = msg else { break };
        let Message::Text(t) = msg else { continue };
        let Ok(v) = serde_json::from_str::<Value>(t.as_str()) else { continue };
        match v["t"].as_str().unwrap_or("") {
            "view" => {
                monitor = (v["monitor"].as_u64().unwrap_or(0) as usize).min(mons.len().saturating_sub(1));
                let want = (v["w"].as_u64().unwrap_or(1170) as u32).clamp(stream::MIN_STREAM_W, stream::MAX_STREAM_W);
                if !shared.grant(&device, Ask::View) {
                    say(json!({ "t": "asking" })).await;
                    if !shared.backend.ask_laptop(&name, Ask::View).await {
                        say(json!({ "t": "denied", "what": "view" })).await;
                        continue;
                    }
                    shared.set_grant(&device, Ask::View);
                }
                streamer = None;
                match start_streamer(screen.clone(), monitor, want, tx.clone()) {
                    Ok(s) => {
                        streamer = Some(s);
                        if !logged {
                            shared.backend.log(format!("iphone: {name} started viewing the screen"));
                            logged = true;
                        }
                        shared.set_watch(session, Some(if control { Watch::Controlling(name.clone()) } else { Watch::Viewing(name.clone()) }));
                        say(json!({ "t": "viewing", "monitor": monitor, "control": control })).await;
                    }
                    Err(Blocked::Secure) => say(json!({ "t": "secure" })).await,
                    Err(Blocked::Other(e)) => say(json!({ "t": "error", "text": e })).await,
                }
            }
            "hide" => {
                // The tab was left or the phone locked: capture stops at once.
                streamer = None;
                control = false;
                shared.set_watch(session, None);
            }
            "ack" => {
                if let Some(s) = &streamer {
                    let seq = v["seq"].as_u64().unwrap_or(0) as u32 & 0x7fff_ffff;
                    if let Some((at, bytes)) = s.sent.lock().unwrap().remove(&seq) {
                        s.pace.lock().unwrap().acked(at.elapsed(), bytes);
                        let mut c = s.credits.0.lock().unwrap();
                        *c = (*c + 1).min(stream::MAX_IN_FLIGHT);
                        s.credits.1.notify_all();
                    }
                }
            }
            "stats" => {
                if let Some(s) = &streamer {
                    let p = s.pace.lock().unwrap().clone();
                    say(json!({ "t": "stats", "fps": p.fps, "quality": p.quality, "rtt": p.rtt_ms() })).await;
                }
            }
            "control" => {
                let on = v["on"] == true;
                if on && !shared.grant(&device, Ask::Control) {
                    say(json!({ "t": "asking" })).await;
                    if !shared.backend.ask_laptop(&name, Ask::Control).await {
                        say(json!({ "t": "denied", "what": "control" })).await;
                        continue;
                    }
                    shared.set_grant(&device, Ask::Control);
                }
                control = on;
                shared.backend.log(format!("iphone: {name} turned control {}", if on { "on" } else { "off" }));
                if streamer.is_some() {
                    shared.set_watch(session, Some(if control { Watch::Controlling(name.clone()) } else { Watch::Viewing(name.clone()) }));
                }
                say(json!({ "t": "control", "on": control })).await;
            }
            kind @ ("tap" | "rtap" | "drag" | "scroll" | "key" | "text") => {
                if !control || streamer.is_none() {
                    say(json!({ "t": "nocontrol" })).await;
                    continue;
                }
                let cost = if kind == "text" { 5.0 } else { 1.0 };
                if !limit.allow(now_ms(), cost) {
                    continue;
                }
                let ev = match kind {
                    "tap" | "rtap" => map(&mons, monitor, &v).map(|(x, y)| Input::Click { x, y, right: kind == "rtap" }),
                    "drag" => map(&mons, monitor, &v).map(|(x, y)| Input::Drag { x, y, phase: v["phase"].as_u64().unwrap_or(1).min(2) as u8 }),
                    "scroll" => map(&mons, monitor, &v).map(|(x, y)| Input::Scroll {
                        x,
                        y,
                        dx: v["dx"].as_f64().unwrap_or(0.0).clamp(-2400.0, 2400.0) as i32,
                        dy: v["dy"].as_f64().unwrap_or(0.0).clamp(-2400.0, 2400.0) as i32,
                    }),
                    "key" => stream::KEYS.iter().find(|k| v["k"].as_str() == Some(**k)).map(|k| Input::Key(k)),
                    _ => v["s"].as_str().filter(|s| !s.is_empty() && s.chars().count() <= stream::MAX_TYPED).map(|s| Input::Text(s.to_string())),
                };
                let Some(ev) = ev else { continue };
                let screen = screen.clone();
                let r = tokio::task::spawn_blocking(move || screen.input(ev)).await.unwrap_or(Err(Blocked::Other("input failed".into())));
                match r {
                    Ok(()) => say(json!({ "t": "done", "kind": kind })).await,
                    Err(Blocked::Secure) => say(json!({ "t": "secure" })).await,
                    Err(Blocked::Other(e)) => say(json!({ "t": "error", "text": e })).await,
                }
            }
            _ => {}
        }
    }
    drop(streamer);
    shared.set_watch(session, None);
    if logged {
        shared.backend.log(format!("iphone: {name} stopped viewing after {} s", (now_ms() - started) / 1000));
    }
    drop(tx);
    let _ = writer.await;
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
