// Groovy for iPhone, phase 1 (docs/IPHONE_WEB.md): a web app the laptop serves to paired iPhones,
// added to the Home Screen from Safari. The AI, the voices and the actions stay on the laptop;
// the phone is a light client that reaches it over Tailscale (HTTPS, anywhere) or the home Wi-Fi.
//
// Off by default. While off nothing listens, nothing is allocated (one empty static) and no timer
// runs. Turning it on binds 127.0.0.1:47830 (for `tailscale serve`) and, if asked, the home Wi-Fi
// address; nothing is ever opened to the internet.

pub mod auth;
pub mod http;
pub mod server;
pub mod stream;
pub mod tailscale;
#[cfg(windows)]
mod win;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tokio::sync::mpsc;

use crate::{log, Shared as AppShared};
use server::{Ask, BoxFuture, Reply, Saved, Watch};

/// The loopback port `tailscale serve` forwards to. Fixed, so the Serve setting keeps working.
pub const PORT: u16 = 47830;
/// The home Wi-Fi port (text chat without Tailscale).
pub const WIFI_PORT: u16 = 47831;
pub(crate) const DEVICES_KEY: &str = "iphone-devices";

struct Running {
    handle: server::Handle,
    shared: Arc<server::Shared>,
    wifi: Option<SocketAddr>,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
static ERROR: Mutex<Option<String>> = Mutex::new(None);
/// The agent approval waiting on the island, for the phone (phone_link publishes it).
static APPROVAL: Mutex<Option<crate::phone_link::hub::ApprovalIn>> = Mutex::new(None);

fn load_devices() -> Vec<Saved> {
    crate::secrets::get_internal(DEVICES_KEY).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// The island's waiting permission request (or none), as the Android link gets it.
pub fn note_approval(a: Option<crate::phone_link::hub::ApprovalIn>) {
    *APPROVAL.lock().unwrap() = a;
}

struct AppBackend {
    app: AppHandle,
    /// The phone's own conversation (the island's chat keeps its own).
    chat: Arc<crate::chat::Chat>,
}

fn settings(app: &AppHandle) -> crate::settings::Settings {
    app.state::<AppShared>().settings.lock().unwrap().clone()
}

/// The brain's name as the phone shows it.
fn brain_label(id: &str) -> String {
    crate::brains::get(id).map(|b| b.name().to_string()).unwrap_or_else(|| crate::phone_link::chat_backend::provider_name(id))
}

impl server::Backend for AppBackend {
    fn status(&self) -> Value {
        let s = settings(&self.app);
        let (who, local) = crate::chat::target(&s);
        let models: Vec<Value> = crate::phone_link::chat_backend::options(&s.phone_chat_models).into_iter().map(|m| json!({ "id": m.id, "label": m.label })).collect();
        let free = {
            let mut sys = sysinfo::System::new();
            sys.refresh_memory();
            sys.available_memory() / (1024 * 1024)
        };
        let approval = APPROVAL.lock().unwrap().clone().map(|a| json!({ "requestId": a.request_id, "tool": a.tool, "command": a.command.chars().take(600).collect::<String>() }));
        json!({
            "online": true,
            "brain": brain_label(&who),
            "local": local,
            "ramMb": crate::resources::ceiling::total_mb().round(),
            "freeMb": free,
            "models": models,
            "look": s.groovy_look,
            "tailscaleUrl": TS_URL.lock().unwrap().clone(),
            "approval": approval,
        })
    }

    fn chat(&self, model: Option<String>, text: String, deltas: mpsc::UnboundedSender<String>) -> BoxFuture<Result<Reply, String>> {
        let app = self.app.clone();
        let chat = self.chat.clone();
        Box::pin(async move {
            let mut s = settings(&app);
            // A model the owner allowed for phones (Settings → Phone): that brain answers this turn.
            if let Some(id) = model.filter(|m| s.phone_chat_models.iter().any(|a| a == m)) {
                if let Some((provider, m)) = crate::phone_link::chat_backend::parse_model_id(&id) {
                    s.chat_provider = provider.to_string();
                    s.chat_models.insert(provider.to_string(), m.to_string());
                }
            }
            let sink = move |t: &str| {
                let _ = deltas.send(t.to_string());
            };
            let r = crate::chat::send_streamed(&app, &chat, &s, text, None, Some(&sink)).await?;
            Ok(Reply { text: r.text, action: r.action.map(|a| (a.id, a.label)) })
        })
    }

    fn reset(&self) {
        self.chat.reset();
    }

    fn decide(&self, id: u64, decision: &str) -> Result<String, String> {
        log::line(format!("iphone: answered an action ({decision})"));
        crate::tools::decide(id, decision)
    }

    fn agent_decide(&self, request_id: &str, allow: bool) -> bool {
        let pending = APPROVAL.lock().unwrap().as_ref().is_some_and(|a| a.request_id == request_id);
        if !pending {
            return false;
        }
        let word = if allow { "allow" } else { "deny" };
        log::line(format!("iphone: agent decision id={request_id} {word}"));
        crate::recap::record_decision(&self.app, request_id, word);
        crate::pipe::answer(&self.app, request_id, word);
        let _ = self.app.emit_to(crate::island::WINDOW_LABEL, "phone-link-decided", request_id.to_string());
        #[cfg(windows)]
        crate::native_island::sheet::answered_elsewhere(&self.app, request_id);
        *APPROVAL.lock().unwrap() = None;
        true
    }

    fn transcribe(&self, pcm: Vec<i16>) -> BoxFuture<Result<String, String>> {
        let app = self.app.clone();
        Box::pin(async move { crate::transcribe_for_phone(&app, pcm).await })
    }

    fn speak(&self, text: String) -> BoxFuture<Option<(String, Vec<u8>)>> {
        let app = self.app.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || crate::speech::tts::synthesize(&app, &text).map(|a| (a.mime.to_string(), a.bytes))).await.ok().flatten()
        })
    }

    fn ask_laptop(&self, name: &str, what: Ask) -> BoxFuture<bool> {
        let name = name.to_string();
        log::line(format!("iphone: asking the laptop to allow {name} to {}", if what == Ask::View { "view" } else { "control" }));
        Box::pin(async move {
            #[cfg(feature = "ci")]
            if std::env::var("GROOVY_IPHONE_TEST").is_ok() {
                return true;
            }
            #[cfg(windows)]
            {
                tokio::task::spawn_blocking(move || win::ask(&name, what == Ask::Control)).await.unwrap_or(false)
            }
            #[cfg(not(windows))]
            {
                let _ = name;
                false
            }
        })
    }

    fn screen(&self) -> Option<Arc<dyn server::Screen>> {
        #[cfg(windows)]
        return Some(Arc::new(win::WinScreen));
        #[cfg(not(windows))]
        None
    }

    fn watching(&self, who: Option<Watch>) {
        let app = self.app.clone();
        let tip = match &who {
            Some(Watch::Viewing(n)) => crate::i18n::tf("{name} is viewing this screen", &[("name", n)]),
            Some(Watch::Controlling(n)) => crate::i18n::tf("{name} is controlling this computer", &[("name", n)]),
            None => String::new(),
        };
        if let Some(tray) = app.tray_by_id("groovy") {
            let name = settings(&app).assistant.name;
            let base = if name.trim().is_empty() || name.eq_ignore_ascii_case("groovy") { "Groovy".to_string() } else { format!("{name} · Groovy") };
            let _ = tray.set_tooltip(Some(if tip.is_empty() { base } else { format!("{base} — {tip}") }));
        }
        let _ = app.emit("iphone-watching", json!({ "who": tip, "controlling": matches!(who, Some(Watch::Controlling(_))) }));
        #[cfg(windows)]
        {
            let a = app.clone();
            win::indicate(who, Arc::new(move || stop_viewing(&a)));
        }
    }

    fn save(&self, devices: &[Saved]) {
        if let Ok(s) = serde_json::to_string(devices) {
            if let Err(e) = crate::secrets::set_internal(DEVICES_KEY, &s) {
                log::line(format!("iphone: could not store the paired phones: {e}"));
            }
        }
        let _ = self.app.emit("iphone-changed", ());
    }

    fn log(&self, line: String) {
        log::line(line);
    }

    fn asset(&self, path: &str) -> Option<(Vec<u8>, &'static str)> {
        asset(&self.app, path)
    }
}

static TS_URL: Mutex<Option<String>> = Mutex::new(None);

const MANIFEST: &str = r##"{"name":"Groovy","short_name":"Groovy","display":"standalone","scope":"/","background_color":"#0b0d10","theme_color":"#0b0d10","icons":[{"src":"/icon-256.png","sizes":"256x256","type":"image/png"},{"src":"/icon-512.png","sizes":"512x512","type":"image/png","purpose":"any"}]}"##;

/// The service worker keeps the app's shell only (never an answer, a frame or a key), so the app
/// opens and says "laptop offline" when the laptop is asleep.
const SW: &str = r#"const C="groovy-shell-v1";
self.addEventListener("install",e=>{e.waitUntil(caches.open(C).then(c=>c.addAll(["/","/manifest.webmanifest","/icon-256.png"])).then(()=>self.skipWaiting()))});
self.addEventListener("activate",e=>{e.waitUntil(caches.keys().then(k=>Promise.all(k.filter(x=>x!==C).map(x=>caches.delete(x)))).then(()=>self.clients.claim()))});
self.addEventListener("fetch",e=>{const u=new URL(e.request.url);if(e.request.method!=="GET"||u.origin!==location.origin||u.pathname.startsWith("/api/"))return;
e.respondWith(fetch(e.request).then(r=>{if(r.ok&&(u.pathname==="/"||u.pathname.startsWith("/assets/"))){const k=r.clone();caches.open(C).then(c=>c.put(u.pathname==="/"?"/":e.request,k))}return r}).catch(()=>caches.match(u.pathname==="/"?"/":e.request)))});
"#;

/// The app's own files from the build Groovy ships (Vite's iphone.html and what it links), the
/// manifest, the service worker and the icons. Nothing else of the app's files is served.
fn asset(app: &AppHandle, path: &str) -> Option<(Vec<u8>, &'static str)> {
    match path {
        "/manifest.webmanifest" => return Some((MANIFEST.as_bytes().to_vec(), "application/manifest+json")),
        "/sw.js" => return Some((SW.as_bytes().to_vec(), "text/javascript")),
        "/icon-512.png" => return Some((include_bytes!("../../icons/icon.png").to_vec(), "image/png")),
        "/icon-256.png" | "/apple-touch-icon.png" => return Some((include_bytes!("../../icons/128x128@2x.png").to_vec(), "image/png")),
        _ => {}
    }
    let html = app.asset_resolver().get("iphone.html".into())?;
    if path == "/index.html" {
        return Some((html.bytes, "text/html; charset=utf-8"));
    }
    // Only the files the page links (its script, its styles, Vite's preload helper).
    let page = String::from_utf8_lossy(&html.bytes);
    if !path.starts_with("/assets/") || !page.contains(&format!("\"{path}\"")) {
        return None;
    }
    let a = app.asset_resolver().get(path.trim_start_matches('/').into())?;
    let mime = if path.ends_with(".js") { "text/javascript" } else if path.ends_with(".css") { "text/css" } else { return None };
    Some((a.bytes, mime))
}

// ── On and off ─────────────────────────────────────────────────────────────────────────────────

fn start(app: &AppHandle) -> Result<(), String> {
    let mut running = RUNNING.lock().unwrap();
    if running.is_some() {
        return Ok(());
    }
    let wifi_on = settings(app).iphone_wifi;
    let backend = Arc::new(AppBackend { app: app.clone(), chat: Arc::new(crate::chat::Chat::default()) });
    let shared = server::Shared::new(backend, load_devices());
    let lan = crate::phone_link::pairing::lan_address();
    {
        let mut hosts = shared.hosts.lock().unwrap();
        for h in ["127.0.0.1", "localhost"] {
            hosts.push(h.to_string());
            hosts.push(format!("{h}:{PORT}"));
        }
        if let Some(ip) = lan {
            hosts.push(format!("{ip}:{WIFI_PORT}"));
        }
    }
    let (handle, wifi) = tauri::async_runtime::block_on(async {
        let local = tokio::net::TcpListener::bind(("127.0.0.1", PORT)).await.map_err(|e| format!("port {PORT} is busy: {e}"))?;
        let mut listeners = vec![(local, true)];
        let mut wifi = None;
        if let (true, Some(ip)) = (wifi_on, lan) {
            match tokio::net::TcpListener::bind((ip, WIFI_PORT)).await {
                Ok(l) => {
                    wifi = l.local_addr().ok();
                    listeners.push((l, false));
                }
                Err(e) => log::line(format!("iphone: not on the home Wi-Fi address: {e}")),
            }
        }
        Ok::<_, String>((server::serve(listeners, shared.clone()), wifi))
    })?;
    log::line(format!("iphone: listening on 127.0.0.1:{PORT}{}", wifi.map(|a| format!(" and {a}")).unwrap_or_default()));
    *running = Some(Running { handle, shared, wifi });
    Ok(())
}

fn stop() {
    if let Some(r) = RUNNING.lock().unwrap().take() {
        r.shared.stop_viewing();
        r.handle.stop();
        log::line("iphone: stopped");
    }
}

/// The laptop's Stop (the bar, the tray): every Screen session ends now.
pub fn stop_viewing(app: &AppHandle) {
    if let Some(r) = RUNNING.lock().unwrap().as_ref() {
        r.shared.stop_viewing();
    }
    let _ = app.emit("iphone-watching", json!({ "who": "", "controlling": false }));
}

fn switch(app: &AppHandle, on: bool, wifi: Option<bool>) -> Result<(), String> {
    {
        let shared = app.state::<AppShared>();
        let mut s = shared.settings.lock().unwrap();
        s.iphone = on;
        if let Some(w) = wifi {
            s.iphone_wifi = w;
        }
        crate::settings::save(&s).map_err(|e| e.to_string())?;
    }
    stop();
    *ERROR.lock().unwrap() = None;
    if on {
        if let Err(e) = start(app) {
            *ERROR.lock().unwrap() = Some(e.clone());
            return Err(e);
        }
    }
    Ok(())
}

/// At launch: back on if the owner left it on.
pub fn start_if_enabled(app: &AppHandle) {
    if settings(app).iphone {
        if let Err(e) = start(app) {
            log::line(format!("iphone: could not start: {e}"));
            *ERROR.lock().unwrap() = Some(e);
        }
    }
    #[cfg(feature = "ci")]
    ci_test(app);
}

pub fn stop_on_exit() {
    stop();
}

/// CI (the `ci` feature): GROOVY_IPHONE_TEST=<file> turns the app on and writes a pairing link there.
#[cfg(feature = "ci")]
fn ci_test(app: &AppHandle) {
    let Ok(file) = std::env::var("GROOVY_IPHONE_TEST") else { return };
    if let Err(e) = start(app) {
        log::line(format!("iphone test: {e}"));
        return;
    }
    if let Some(r) = RUNNING.lock().unwrap().as_ref() {
        let offer = auth::Offer::new(server::now_ms()).expect("random");
        let link = format!("http://127.0.0.1:{PORT}/#{}", offer.fragment());
        r.shared.auth.lock().unwrap().set_offer(offer);
        let _ = std::fs::write(file, link);
    }
}

// ── Settings ───────────────────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub added: u64,
    pub seen: u64,
    pub view: bool,
    pub control: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub enabled: bool,
    pub running: bool,
    pub wifi: bool,
    pub wifi_url: Option<String>,
    pub error: Option<String>,
    pub devices: Vec<Device>,
    pub watching: usize,
    pub tailscale: Option<tailscale::Tailscale>,
}

fn devices_now() -> Vec<Saved> {
    RUNNING.lock().unwrap().as_ref().map(|r| r.shared.devices()).unwrap_or_else(load_devices)
}

/// Status for Settings. `check_tailscale` runs the Tailscale CLI (only when the page asks).
pub fn status(app: &AppHandle, check_tailscale: bool) -> Status {
    let s = settings(app);
    let (running, wifi, watching) = match RUNNING.lock().unwrap().as_ref() {
        Some(r) => (true, r.wifi, r.shared.watching_now()),
        None => (false, None, 0),
    };
    let ts = check_tailscale.then(|| tailscale::detect(PORT));
    if let Some(t) = &ts {
        *TS_URL.lock().unwrap() = t.served.then(|| t.url()).flatten();
    }
    Status {
        enabled: s.iphone,
        running,
        wifi: s.iphone_wifi,
        wifi_url: wifi.map(|a| format!("http://{a}")),
        error: ERROR.lock().unwrap().clone(),
        devices: devices_now().into_iter().map(|d| Device { id: d.id, name: d.name, added: d.added, seen: d.seen, view: d.view, control: d.control }).collect(),
        watching,
        tailscale: ts,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pairing {
    pub link: String,
    pub qr_svg: String,
    /// The QR as modules, for the native Settings.
    pub side: usize,
    pub dark: Vec<bool>,
    pub secure: bool,
    pub expires: u64,
}

/// A new one-time QR (10 minutes). Its address: the Tailscale one when Serve is set up, else the
/// home Wi-Fi one when that is on, else the Tailscale name anyway (it works once Serve is on).
pub fn pairing(app: &AppHandle) -> Result<Pairing, String> {
    if RUNNING.lock().unwrap().is_none() {
        return Err(crate::i18n::t("Turn on the iPhone app first."));
    }
    let st = status(app, true);
    let ts = st.tailscale.clone().unwrap_or_default();
    let (base, secure) = match (ts.served.then(|| ts.url()).flatten(), st.wifi_url.clone(), ts.url()) {
        (Some(t), _, _) => (t, true),
        (None, Some(w), _) => (w, false),
        (None, None, Some(t)) => (t, true),
        _ => return Err(crate::i18n::t("Set up Tailscale (below), or turn on \"Also on home Wi-Fi\", so the phone has an address to reach.")),
    };
    let offer = auth::Offer::new(server::now_ms())?;
    let link = format!("{base}/#{}", offer.fragment());
    let expires = offer.expires;
    if let Some(r) = RUNNING.lock().unwrap().as_ref() {
        r.shared.auth.lock().unwrap().set_offer(offer);
    }
    let qr_svg = crate::phone_link::pairing::qr_svg(&link).ok_or("QR")?;
    let (side, dark) = crate::phone_link::pairing::qr_modules(&link).ok_or("QR")?;
    log::line("iphone: a new pairing code was shown");
    Ok(Pairing { link, qr_svg, side, dark, secure, expires })
}

pub fn remove_device(app: &AppHandle, id: &str) {
    let r = RUNNING.lock().unwrap().as_ref().map(|r| r.shared.clone());
    match r {
        Some(shared) => {
            shared.remove(id);
        }
        None => {
            let mut list = load_devices();
            list.retain(|d| d.id != id);
            if let Ok(s) = serde_json::to_string(&list) {
                let _ = crate::secrets::set_internal(DEVICES_KEY, &s);
            }
        }
    }
    log::line("iphone: a paired phone was removed");
    let _ = app.emit("iphone-changed", ());
}

fn only_settings(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == "settings" {
        Ok(())
    } else {
        Err("not allowed from this window".into())
    }
}

#[tauri::command]
pub async fn iphone_status(window: WebviewWindow, app: AppHandle, tailscale: bool) -> Result<Status, String> {
    only_settings(&window)?;
    tokio::task::spawn_blocking(move || status(&app, tailscale)).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn iphone_set_enabled(window: WebviewWindow, app: AppHandle, enabled: bool, wifi: Option<bool>) -> Result<Status, String> {
    only_settings(&window)?;
    tokio::task::spawn_blocking(move || {
        switch(&app, enabled, wifi)?;
        Ok(status(&app, false))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn iphone_pairing(window: WebviewWindow, app: AppHandle) -> Result<Pairing, String> {
    only_settings(&window)?;
    tokio::task::spawn_blocking(move || pairing(&app)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn iphone_remove(window: WebviewWindow, app: AppHandle, id: String) -> Result<(), String> {
    only_settings(&window)?;
    remove_device(&app, &id);
    Ok(())
}

/// "Set up for me": `tailscale serve --bg http://127.0.0.1:47830` (tailnet only, never Funnel).
#[tauri::command]
pub async fn iphone_tailscale_serve(window: WebviewWindow) -> Result<tailscale::Tailscale, String> {
    only_settings(&window)?;
    let t = tokio::task::spawn_blocking(|| tailscale::serve(PORT)).await.map_err(|e| e.to_string())?;
    *TS_URL.lock().unwrap() = t.served.then(|| t.url()).flatten();
    log::line(format!("iphone: tailscale serve {}", if t.served { "is on" } else { "isn't on yet" }));
    Ok(t)
}

#[tauri::command]
pub fn iphone_stop_viewing(app: AppHandle) {
    stop_viewing(&app);
}

// The native Settings page (native_island/settings) uses these without a window.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn native_status(app: &AppHandle, tailscale: bool) -> Status {
    status(app, tailscale)
}
#[cfg_attr(not(windows), allow(dead_code))]
pub fn native_switch(app: &AppHandle, on: bool, wifi: Option<bool>) -> Result<(), String> {
    switch(app, on, wifi)
}
#[cfg_attr(not(windows), allow(dead_code))]
pub fn native_serve() -> tailscale::Tailscale {
    let t = tailscale::serve(PORT);
    *TS_URL.lock().unwrap() = t.served.then(|| t.url()).flatten();
    t
}
