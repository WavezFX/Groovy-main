// The iPhone server end to end, with a mock brain and a mock screen: pairing, signed requests,
// streaming chat, a fast-path action with its approval, voice, the Screen tab (first-time OK,
// frames, a tap that lands where it should, the laptop's Stop). The headless client in
// windows/tests/iphone-client.mjs runs the same flow from the web app's own code when node is here.

use super::*;
use std::net::SocketAddr;
use std::sync::atomic::AtomicUsize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Default)]
struct Mock {
    clicks: Mutex<Vec<Input>>,
    approvals: AtomicUsize,
    allow: AtomicBool,
    watching: Mutex<Vec<Option<Watch>>>,
    saved: Mutex<Vec<Saved>>,
    logs: Mutex<Vec<String>>,
}

struct MockScreen(Arc<Mock>);
struct MockCap(u32);

impl Capture for MockCap {
    fn grab(&mut self, w: u32, h: u32, _wait: Duration) -> Result<Option<Vec<u8>>, Blocked> {
        self.0 += 1;
        if self.0 > 3 {
            // Nothing changes after a few frames: nothing is sent.
            std::thread::sleep(Duration::from_millis(20));
            return Ok(None);
        }
        Ok(Some(vec![(self.0 * 40) as u8; (w * h * 3) as usize]))
    }
}

impl Screen for MockScreen {
    fn monitors(&self) -> Vec<Monitor> {
        vec![Monitor { left: 0, top: 0, width: 1920, height: 1080 }, Monitor { left: -2560, top: 0, width: 2560, height: 1440 }]
    }
    fn open(&self, _m: usize) -> Result<Box<dyn Capture>, Blocked> {
        Ok(Box::new(MockCap(0)))
    }
    fn input(&self, ev: Input) -> Result<(), Blocked> {
        self.0.clicks.lock().unwrap().push(ev);
        Ok(())
    }
    fn encode(&self, _bgr: &[u8], w: u32, h: u32, _q: f32) -> Result<Vec<u8>, String> {
        Ok(format!("JPEG{w}x{h}").into_bytes())
    }
}

struct MockBackend(Arc<Mock>);

impl Backend for MockBackend {
    fn status(&self) -> Value {
        json!({ "online": true, "brain": "Mock brain", "local": true, "ramMb": 42, "models": [{ "id": "ollama/gemma3:1b", "label": "Gemma 3 1B" }] })
    }
    fn chat(&self, _model: Option<String>, text: String, deltas: mpsc::UnboundedSender<String>) -> BoxFuture<Result<Reply, String>> {
        Box::pin(async move {
            // The fast path the real chat takes for "open Notepad" (tools.rs): it waits for the owner's OK.
            if text.to_lowercase().starts_with("open notepad") {
                return Ok(Reply { text: "Open Notepad?".into(), action: Some((77, "Open Notepad".into())) });
            }
            let _ = deltas.send("Hel".into());
            let _ = deltas.send("Hello from".into());
            tokio::time::sleep(Duration::from_millis(30)).await;
            Ok(Reply { text: format!("Hello from the mock brain: {text}"), action: None })
        })
    }
    fn reset(&self) {}
    fn decide(&self, id: u64, decision: &str) -> Result<String, String> {
        self.0.approvals.fetch_add(1, Ordering::SeqCst);
        if id == 77 && decision == "once" {
            Ok("Opened Notepad.".into())
        } else {
            Err("That request has expired: ask again.".into())
        }
    }
    fn agent_decide(&self, _id: &str, _allow: bool) -> bool {
        false
    }
    fn transcribe(&self, pcm: Vec<i16>) -> BoxFuture<Result<String, String>> {
        Box::pin(async move { Ok(if pcm.len() > 8000 { "show me my laptop screen".into() } else { "what time is it".into() }) })
    }
    fn speak(&self, text: String) -> BoxFuture<Option<(String, Vec<u8>)>> {
        Box::pin(async move { Some(("audio/wav".into(), text.into_bytes())) })
    }
    fn ask_laptop(&self, _name: &str, _what: Ask) -> BoxFuture<bool> {
        let ok = self.0.allow.load(Ordering::SeqCst);
        Box::pin(async move { ok })
    }
    fn screen(&self) -> Option<Arc<dyn Screen>> {
        Some(Arc::new(MockScreen(self.0.clone())))
    }
    fn watching(&self, who: Option<Watch>) {
        self.0.watching.lock().unwrap().push(who);
    }
    fn save(&self, devices: &[Saved]) {
        *self.0.saved.lock().unwrap() = devices.to_vec();
    }
    fn log(&self, line: String) {
        self.0.logs.lock().unwrap().push(line);
    }
    fn asset(&self, path: &str) -> Option<(Vec<u8>, &'static str)> {
        (path == "/index.html").then(|| (b"<!doctype html><title>Groovy</title>".to_vec(), "text/html; charset=utf-8"))
    }
}

struct Phone {
    base: SocketAddr,
    device: String,
    key: Vec<u8>,
    n: u64,
}

async fn raw(addr: SocketAddr, req: String, body: &[u8]) -> (u16, String) {
    let mut s = TcpStream::connect(addr).await.unwrap();
    s.write_all(req.as_bytes()).await.unwrap();
    s.write_all(body).await.unwrap();
    let mut out = Vec::new();
    s.read_to_end(&mut out).await.unwrap();
    let text = String::from_utf8_lossy(&out).to_string();
    let status = text.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0);
    (status, text)
}

impl Phone {
    async fn pair(addr: SocketAddr, offer: &auth::Offer) -> Phone {
        let time = now_ms();
        let sig = auth::sign(&offer.secret, &auth::pair_message(&offer.id, time, "a1a1a1a1a1a1a1a1", "Test iPhone"));
        let body = json!({ "offer": offer.id, "time": time, "nonce": "a1a1a1a1a1a1a1a1", "name": "Test iPhone", "sig": sig }).to_string();
        let (status, text) = raw(addr, format!("POST /api/pair HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n", body.len()), body.as_bytes()).await;
        assert_eq!(status, 200, "{text}");
        let v: Value = serde_json::from_str(text.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        let device = v["device"].as_str().unwrap().to_string();
        Phone { base: addr, key: auth::device_key(&offer.secret, &device), device, n: 0 }
    }

    fn nonce(&mut self) -> String {
        self.n += 1;
        format!("{:016x}", self.n)
    }

    async fn call(&mut self, method: &str, path: &str, body: &[u8]) -> (u16, String) {
        let (time, nonce) = (now_ms(), self.nonce());
        let sig = auth::sign(&self.key, &auth::request_message(method, path, time, &nonce, &auth::sha256_hex(body)));
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://127.0.0.1\r\nX-Groovy-Device: {}\r\nX-Groovy-Time: {time}\r\nX-Groovy-Nonce: {nonce}\r\nX-Groovy-Sig: {sig}\r\nContent-Length: {}\r\n\r\n",
            self.device,
            body.len()
        );
        raw(self.base, head, body).await
    }

    async fn ws(&mut self) -> WebSocketStream<TcpStream> {
        let (time, nonce) = (now_ms(), self.nonce());
        let sig = auth::sign(&self.key, &auth::request_message("GET", "/api/ws", time, &nonce, &auth::sha256_hex(b"")));
        let url = format!("ws://127.0.0.1:{}/api/ws?d={}&t={time}&n={nonce}&s={sig}", self.base.port(), self.device);
        let tcp = TcpStream::connect(self.base).await.unwrap();
        tokio_tungstenite::client_async(url, tcp).await.unwrap().0
    }
}

async fn start(mock: Arc<Mock>) -> (Arc<Shared>, Handle, SocketAddr) {
    let shared = Shared::new(Arc::new(MockBackend(mock)), Vec::new());
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    shared.hosts.lock().unwrap().push("127.0.0.1".into());
    // The loopback listener is the one behind `tailscale serve`.
    let h = serve(vec![(l, true)], shared.clone());
    (shared, h, addr)
}

fn offer(shared: &Shared) -> auth::Offer {
    let o = auth::Offer::new(now_ms()).unwrap();
    shared.auth.lock().unwrap().set_offer(o.clone());
    o
}

fn lines(text: &str) -> Vec<Value> {
    text.split("\r\n").filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|v| v.is_object()).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pairs_chats_and_runs_a_fast_path_action() {
    let mock = Arc::new(Mock::default());
    let (shared, h, addr) = start(mock.clone()).await;
    // The shell loads before pairing, with the safe headers.
    let (s, text) = raw(addr, "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".into(), b"").await;
    assert_eq!(s, 200);
    assert!(text.contains("frame-ancestors 'none'") && !text.to_lowercase().contains("access-control-allow-origin"));
    // Nothing else without a signature.
    assert_eq!(raw(addr, "GET /api/status HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n".into(), b"").await.0, 401);
    // Another site's name (DNS rebinding) is refused.
    assert_eq!(raw(addr, "GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n".into(), b"").await.0, 421);

    let o = offer(&shared);
    let mut phone = Phone::pair(addr, &o).await;
    assert_eq!(mock.saved.lock().unwrap().len(), 1, "the device is stored");
    // The QR is used up.
    let again = auth::sign(&o.secret, &auth::pair_message(&o.id, now_ms(), "b2b2b2b2b2b2b2b2", "x"));
    let body = json!({ "offer": o.id, "time": now_ms(), "nonce": "b2b2b2b2b2b2b2b2", "name": "x", "sig": again }).to_string();
    assert_eq!(raw(addr, format!("POST /api/pair HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n", body.len()), body.as_bytes()).await.0, 410);

    let (s, text) = phone.call("GET", "/api/status", b"").await;
    assert_eq!(s, 200);
    assert!(text.contains("Mock brain") && text.contains("\"secure\":true"), "{text}");

    // Streaming chat.
    let (s, text) = phone.call("POST", "/api/chat", br#"{"text":"hi there"}"#).await;
    assert_eq!(s, 200);
    let l = lines(&text);
    assert_eq!(l.first().unwrap()["t"], "delta");
    assert_eq!(l.last().unwrap()["text"], "Hello from the mock brain: hi there");

    // A laptop action: asked, then allowed from the phone.
    let (_, text) = phone.call("POST", "/api/chat", br#"{"text":"open Notepad"}"#).await;
    let done = lines(&text).pop().unwrap();
    assert_eq!(done["action"]["id"], "77");
    let (s, text) = phone.call("POST", "/api/decide", br#"{"id":"77","decision":"once"}"#).await;
    assert_eq!(s, 200, "{text}");
    assert!(text.contains("Opened Notepad."));

    // "Show me my laptop screen" opens the Screen tab with no AI turn.
    let (_, text) = phone.call("POST", "/api/chat", br#"{"text":"show me my laptop screen"}"#).await;
    assert_eq!(lines(&text).pop().unwrap()["open"], "screen");

    // Voice: words heard, the answer, Groovy's voice.
    let pcm = vec![0u8; 6400];
    let (_, text) = phone.call("POST", "/api/voice", &pcm).await;
    let l = lines(&text);
    assert_eq!(l[0]["t"], "heard");
    assert!(l.iter().any(|v| v["t"] == "audio"));
    // By voice too, the screen opens at once.
    let (_, text) = phone.call("POST", "/api/voice", &vec![0u8; 20000]).await;
    assert!(lines(&text).iter().any(|v| v["open"] == "screen"), "{text}");

    // A cross-site page can't post.
    let (time, nonce) = (now_ms(), phone.nonce());
    let sig = auth::sign(&phone.key, &auth::request_message("POST", "/api/reset", time, &nonce, &auth::sha256_hex(b"")));
    let head = format!("POST /api/reset HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.example\r\nX-Groovy-Device: {}\r\nX-Groovy-Time: {time}\r\nX-Groovy-Nonce: {nonce}\r\nX-Groovy-Sig: {sig}\r\nContent-Length: 0\r\n\r\n", phone.device);
    assert_eq!(raw(addr, head.clone(), b"").await.0, 403);
    // A replayed request is refused.
    let replay = head.replace("Origin: https://evil.example\r\n", "");
    assert_eq!(raw(addr, replay.clone(), b"").await.0, 200);
    assert_eq!(raw(addr, replay, b"").await.0, 401);

    // Removed on the laptop: refused.
    assert!(shared.remove(&phone.device));
    assert_eq!(phone.call("GET", "/api/status", b"").await.0, 401);
    h.stop();
}

async fn next_text(ws: &mut WebSocketStream<TcpStream>) -> Value {
    loop {
        match tokio::time::timeout(Duration::from_secs(5), ws.next()).await.expect("a message").unwrap().unwrap() {
            Message::Text(t) => return serde_json::from_str(t.as_str()).unwrap(),
            _ => continue,
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn views_the_screen_and_a_tap_lands() {
    let mock = Arc::new(Mock::default());
    let (shared, h, addr) = start(mock.clone()).await;
    let mut phone = Phone::pair(addr, &offer(&shared)).await;
    let mut ws = phone.ws().await;
    assert_eq!(next_text(&mut ws).await["t"], "hello");

    // The laptop says no the first time: nothing is streamed.
    ws.send(Message::text(json!({ "t": "view", "w": 1170 }).to_string())).await.unwrap();
    assert_eq!(next_text(&mut ws).await["t"], "asking");
    assert_eq!(next_text(&mut ws).await["t"], "denied");

    mock.allow.store(true, Ordering::SeqCst);
    ws.send(Message::text(json!({ "t": "view", "w": 1170, "monitor": 1 }).to_string())).await.unwrap();
    assert_eq!(next_text(&mut ws).await["t"], "asking");
    // Frames arrive; each acknowledged.
    let mut frames = 0;
    let mut viewing = false;
    let t0 = Instant::now();
    while frames < 3 && t0.elapsed() < Duration::from_secs(5) {
        match tokio::time::timeout(Duration::from_secs(5), ws.next()).await.unwrap().unwrap().unwrap() {
            Message::Binary(b) => {
                let seq = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                assert_eq!(&b[16..20], b"JPEG");
                if seq & 0x8000_0000 != 0 {
                    frames += 1;
                    ws.send(Message::text(json!({ "t": "ack", "seq": seq & 0x7fff_ffff }).to_string())).await.unwrap();
                }
            }
            Message::Text(t) => viewing |= t.as_str().contains("viewing"),
            _ => {}
        }
    }
    assert!(viewing && frames == 3, "viewing {viewing}, frames {frames}");
    assert!(matches!(mock.watching.lock().unwrap().last(), Some(Some(Watch::Viewing(_)))), "the laptop shows it's being viewed");

    // No control until it's turned on (and the laptop said yes).
    ws.send(Message::text(json!({ "t": "tap", "x": 0.5, "y": 0.5 }).to_string())).await.unwrap();
    assert_eq!(next_text(&mut ws).await["t"], "nocontrol");
    ws.send(Message::text(json!({ "t": "control", "on": true }).to_string())).await.unwrap();
    assert_eq!(next_text(&mut ws).await["t"], "asking");
    assert_eq!(next_text(&mut ws).await["on"], true);
    assert!(matches!(mock.watching.lock().unwrap().last(), Some(Some(Watch::Controlling(_)))));
    // A tap in the middle of the second monitor (left of the primary, 2560×1440).
    ws.send(Message::text(json!({ "t": "tap", "x": 0.5, "y": 0.25 }).to_string())).await.unwrap();
    assert_eq!(next_text(&mut ws).await["t"], "done");
    ws.send(Message::text(json!({ "t": "key", "k": "copy" }).to_string())).await.unwrap();
    assert_eq!(next_text(&mut ws).await["t"], "done");
    assert_eq!(mock.clicks.lock().unwrap()[0], Input::Click { x: -1280, y: 360, right: false });
    assert_eq!(mock.clicks.lock().unwrap()[1], Input::Key("copy"));
    // Allowed once: remembered for this phone.
    assert!(mock.saved.lock().unwrap()[0].view && mock.saved.lock().unwrap()[0].control);

    // The laptop's Stop ends the session.
    shared.stop_viewing();
    assert_eq!(next_text(&mut ws).await["t"], "stopped");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(mock.watching.lock().unwrap().last(), Some(&None), "the indicator goes");
    assert!(mock.logs.lock().unwrap().iter().any(|l| l.contains("started viewing")));
    assert!(mock.logs.lock().unwrap().iter().all(|l| !l.contains("JPEG")), "never what was seen");
    h.stop();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_wifi_address_gets_no_screen() {
    let mock = Arc::new(Mock::default());
    let shared = Shared::new(Arc::new(MockBackend(mock.clone())), Vec::new());
    shared.hosts.lock().unwrap().push("127.0.0.1".into());
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    // Not the Tailscale listener: plain HTTP on the home Wi-Fi.
    let h = serve(vec![(l, false)], shared.clone());
    let mut phone = Phone::pair(addr, &offer(&shared)).await;
    let mut ws = phone.ws().await;
    assert_eq!(next_text(&mut ws).await["t"], "insecure");
    let (_, text) = phone.call("GET", "/api/status", b"").await;
    assert!(text.contains("\"secure\":false"));
    h.stop();
}

/// The headless client (the web app's own signing and protocol code, run by node) against this
/// server: pair from the QR link, chat, a fast-path action, "show me my laptop screen", view and tap.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn headless_client() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let script = root.join("tests/iphone-client.mjs");
    let node_ok = std::process::Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success());
    if !node_ok || !script.exists() {
        eprintln!("headless client skipped: no node here");
        return;
    }
    let mock = Arc::new(Mock::default());
    mock.allow.store(true, Ordering::SeqCst);
    let (shared, h, addr) = start(mock.clone()).await;
    let link = format!("http://127.0.0.1:{}/#{}", addr.port(), offer(&shared).fragment());
    let out = tokio::task::spawn_blocking(move || std::process::Command::new("node").arg("--experimental-strip-types").arg("--no-warnings").arg(&script).arg(&link).current_dir(&root).output().unwrap()).await.unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{text}");
    assert!(text.contains("OK headless"), "{text}");
    assert!(mock.clicks.lock().unwrap().contains(&Input::Click { x: 960, y: 540, right: false }), "the click landed: {:?}", mock.clicks.lock().unwrap());
    h.stop();
}

#[test]
fn the_keystore_accepts_the_phones_entry() {
    assert!(crate::secrets::is_internal(crate::iphone::DEVICES_KEY));
}

#[test]
fn four_phones_fit_in_one_keystore_entry() {
    let one = Saved { id: "0123456789abcdef".into(), name: "x".repeat(40), key: "ab".repeat(32), added: u64::MAX, view: true, control: true, seen: u64::MAX };
    let all = serde_json::to_string(&vec![one; auth::MAX_DEVICES]).unwrap();
    // Credential Manager keeps at most 2560 bytes, and the text may be stored as UTF-16.
    assert!(all.len() * 2 <= 2560, "{} bytes", all.len());
}

#[test]
fn sentences_for_the_voice() {
    assert_eq!(sentences("**Hi** there, Sam. It's 5 o'clock! Anything else?"), vec!["Hi there, Sam.", "It's 5 o'clock!", "Anything else?"]);
}

// ── Screenshots (docs/ui/iphone/): the real web app from windows/dist, a pretend desktop ──────────

/// A pretend desktop: wallpaper, two windows, a taskbar (drawn here, nothing real is captured).
fn desktop(w: u32, h: u32) -> Vec<u8> {
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    let mut fill = |x0: u32, y0: u32, x1: u32, y1: u32, c: [u8; 3]| {
        for y in y0.min(h)..y1.min(h) {
            for x in x0.min(w)..x1.min(w) {
                let o = ((y * w + x) * 3) as usize;
                rgb[o..o + 3].copy_from_slice(&c);
            }
        }
    };
    for y in 0..h {
        let t = y as f32 / h as f32;
        fill(0, y, w, y + 1, [(20.0 + 40.0 * t) as u8, (40.0 + 30.0 * t) as u8, (90.0 + 60.0 * t) as u8]);
    }
    let (sx, sy) = (w as f32 / 1920.0, h as f32 / 1080.0);
    let r = |a: f32, b: f32, c: f32, d: f32| ((a * sx) as u32, (b * sy) as u32, (c * sx) as u32, (d * sy) as u32);
    let (a, b, c, d) = r(160.0, 120.0, 1180.0, 780.0);
    fill(a, b, c, d, [245, 246, 248]);
    let (a, b, c, d) = r(160.0, 120.0, 1180.0, 160.0);
    fill(a, b, c, d, [225, 228, 233]);
    for i in 0..9 {
        let (a, b, c, d) = r(210.0, 210.0 + i as f32 * 50.0, 210.0 + 500.0 + (i % 3) as f32 * 120.0, 230.0 + i as f32 * 50.0);
        fill(a, b, c, d, [180, 186, 196]);
    }
    let (a, b, c, d) = r(900.0, 660.0, 1120.0, 730.0);
    fill(a, b, c, d, [70, 235, 120]);
    let (a, b, c, d) = r(1000.0, 300.0, 1760.0, 900.0);
    fill(a, b, c, d, [32, 34, 40]);
    let (a, b, c, d) = r(1000.0, 300.0, 1760.0, 340.0);
    fill(a, b, c, d, [52, 55, 62]);
    for i in 0..10 {
        let (a, b, c, d) = r(1040.0, 380.0 + i as f32 * 44.0, 1300.0 + (i % 4) as f32 * 90.0, 396.0 + i as f32 * 44.0);
        fill(a, b, c, d, if i % 3 == 0 { [255, 122, 47] } else { [120, 200, 255] });
    }
    let (a, b, c, d) = r(0.0, 1032.0, 1920.0, 1080.0);
    fill(a, b, c, d, [24, 26, 30]);
    for i in 0..6 {
        let (a, b, c, d) = r(820.0 + i as f32 * 48.0, 1042.0, 856.0 + i as f32 * 48.0, 1072.0);
        fill(a, b, c, d, [90, 96, 110]);
    }
    rgb
}

struct PictureScreen;
struct PictureCap(bool);
impl Capture for PictureCap {
    fn grab(&mut self, w: u32, h: u32, _wait: Duration) -> Result<Option<Vec<u8>>, Blocked> {
        if self.0 {
            std::thread::sleep(Duration::from_millis(50));
            return Ok(None);
        }
        self.0 = true;
        Ok(Some(desktop(w, h)))
    }
}
impl Screen for PictureScreen {
    fn monitors(&self) -> Vec<Monitor> {
        vec![Monitor { left: 0, top: 0, width: 1920, height: 1080 }, Monitor { left: 1920, top: 0, width: 2560, height: 1440 }]
    }
    fn open(&self, _m: usize) -> Result<Box<dyn Capture>, Blocked> {
        Ok(Box::new(PictureCap(false)))
    }
    fn input(&self, _ev: Input) -> Result<(), Blocked> {
        Ok(())
    }
    // PNG here (no JPEG encoder off Windows); the browser decodes by its content.
    fn encode(&self, bgr: &[u8], w: u32, h: u32, _q: f32) -> Result<Vec<u8>, String> {
        let rgba: Vec<u8> = bgr.chunks_exact(3).flat_map(|p| [p[2], p[1], p[0], 255]).collect();
        crate::tile_icons::encode_png(w, h, &rgba).ok_or_else(|| "png".into())
    }
}

struct ScreensBackend(MockBackend);
impl Backend for ScreensBackend {
    fn status(&self) -> Value {
        json!({ "online": true, "brain": "Gemma 3 1B", "local": true, "ramMb": 61, "freeMb": 6240, "look": "night",
            "models": [{ "id": "ollama/gemma3:1b", "label": "Gemma 3 1B (Ollama)" }, { "id": "anthropic/claude-sonnet", "label": "Claude Sonnet" }], "tailscaleUrl": "https://sams-laptop.tail1234.ts.net" })
    }
    fn chat(&self, model: Option<String>, text: String, deltas: mpsc::UnboundedSender<String>) -> BoxFuture<Result<Reply, String>> {
        if text.contains("RAM") {
            return Box::pin(async move { Ok(Reply { text: "Chrome is using 1.4 GB and I'm using 61 MB. You have 6.1 GB free, so you're fine.".into(), action: None }) });
        }
        if text.contains("close") {
            return Box::pin(async move { Ok(Reply { text: "Close Notepad? It has unsaved changes.".into(), action: Some((78, "Close Notepad".into())) }) });
        }
        self.0.chat(model, text, deltas)
    }
    fn reset(&self) {}
    fn decide(&self, id: u64, d: &str) -> Result<String, String> {
        self.0.decide(id, d)
    }
    fn agent_decide(&self, _id: &str, _allow: bool) -> bool {
        false
    }
    fn transcribe(&self, pcm: Vec<i16>) -> BoxFuture<Result<String, String>> {
        self.0.transcribe(pcm)
    }
    fn speak(&self, _text: String) -> BoxFuture<Option<(String, Vec<u8>)>> {
        Box::pin(async { None })
    }
    fn ask_laptop(&self, _name: &str, _what: Ask) -> BoxFuture<bool> {
        Box::pin(async { true })
    }
    fn screen(&self) -> Option<Arc<dyn Screen>> {
        Some(Arc::new(PictureScreen))
    }
    fn watching(&self, _who: Option<Watch>) {}
    fn save(&self, _d: &[Saved]) {}
    fn log(&self, _l: String) {}
    fn asset(&self, path: &str) -> Option<(Vec<u8>, &'static str)> {
        let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dist");
        let file = if path == "/index.html" { dist.join("iphone.html") } else if path.starts_with("/assets/") { dist.join(path.trim_start_matches('/')) } else { return None };
        let mime = if path.ends_with(".js") { "text/javascript" } else if path.ends_with(".css") { "text/css" } else { "text/html; charset=utf-8" };
        std::fs::read(file).ok().map(|b| (b, mime))
    }
}

/// `cargo test iphone_screens_server -- --ignored`: the app on 127.0.0.1:47899 for
/// scripts/iphone-screens.mjs, with a new pairing link in $TMPDIR/iphone-screens-link.txt for 5 minutes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn iphone_screens_server() {
    let shared = Shared::new(Arc::new(ScreensBackend(MockBackend(Arc::new(Mock::default())))), Vec::new());
    shared.hosts.lock().unwrap().push("127.0.0.1:47899".into());
    let l = TcpListener::bind("127.0.0.1:47899").await.unwrap();
    let h = serve(vec![(l, true)], shared.clone());
    let link_file = std::env::temp_dir().join("iphone-screens-link.txt");
    for _ in 0..60 {
        if shared.auth.lock().unwrap().offer().is_none() {
            let o = offer(&shared);
            std::fs::write(&link_file, format!("http://127.0.0.1:47899/#{}", o.fragment())).unwrap();
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
    h.stop();
}
