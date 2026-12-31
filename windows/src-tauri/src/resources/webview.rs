// Tells WebView2 how much memory a webview may keep (round 3 §9: under 300 MB).
//
// A hidden webview (the island folded into its wake strip, the desktop Groovy
// back in the island) is asked for the Low memory target
// (ICoreWebView2_19::MemoryUsageTargetLevel): its renderer gives back caches
// and decoded images until it is shown again, when it is set back to Normal.
// Older WebView2 runtimes without the interface simply keep their memory.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Manager, WebviewWindow};

/// The island's page is at rest: its frame loop stopped a few seconds ago and
/// nothing is open (`island_rest`, from island/sleep.ts).
static RESTING: AtomicBool = AtomicBool::new(false);
/// A voice call is on: the call runs in Rust, the page only shows it.
static IN_CALL: AtomicBool = AtomicBool::new(false);

/// Whether the island's webview should run at the Low memory target: folded
/// away, squeezed by a model that only just fits, at rest, or in a call
/// (WebView2 157 left about 60 MB more in the island's renderer than 1xx did
/// at Normal; Low gives it back, STATUS.md "WebView2 157").
pub fn island_wants_low(folded: bool, squeezed: bool, resting: bool, in_call: bool) -> bool {
    folded || squeezed || resting || in_call
}

/// Sets the island's memory target from everything that decides it.
pub fn island_refresh(app: &AppHandle) {
    let folded = app.try_state::<crate::Shared>().is_some_and(|s| s.gate.collapsed.load(Ordering::Relaxed));
    let low = island_wants_low(folded, super::ceiling::squeezed(), RESTING.load(Ordering::Relaxed), IN_CALL.load(Ordering::Relaxed));
    if let Some(win) = crate::island::window(app) {
        set_low(&win, low);
    }
}

/// The island's page is at rest (true) or moving again (false).
#[tauri::command]
pub fn island_rest(app: AppHandle, resting: bool) {
    if RESTING.swap(resting, Ordering::Relaxed) != resting {
        island_refresh(&app);
    }
}

pub fn in_call() -> bool {
    IN_CALL.load(Ordering::Relaxed)
}

/// A voice call started or ended. The call runs in Rust: the island and the
/// desktop Groovy (out on the desktop after a look at the screen, 89 MB at
/// Normal on WebView2 157) run at the Low memory target until it ends.
pub fn call_changed(app: &AppHandle, on: bool) {
    if IN_CALL.swap(on, Ordering::Relaxed) != on {
        // The call starts with the island's garbage gone (collect_then_trim).
        if on {
            if let Some(win) = crate::island::window(app) {
                collect_then_trim(&win);
            }
        }
        island_refresh(app);
        // The page draws less while the call is on (island.ts setCallLight).
        let _ = tauri::Emitter::emit_to(app, crate::island::WINDOW_LABEL, "call-light", on);
        if let Some(win) = crate::desktop::window(app) {
            set_low(&win, on || !crate::desktop::shown(app));
        }
    }
}

/// A call starting: the page lets go of its garbage first (a full
/// collection, HeapProfiler.collectGarbage), then Groovy's WebView2 processes
/// hand their working sets back to Windows (ceiling::trim_webviews), so the call
/// starts from what the page really holds.
///
/// Why (capsules, Dec 2026; CI's cloud call): the island's page kept what it
/// threw away while starting (its JS heap 17 MB, 4 MB of it live) until V8
/// got round to a full collection, often in the middle of the call. That
/// collection walks the whole heap and brings back into the working set every
/// page Windows had taken from the renderer: the island's renderer went
/// 40 → 75 MB the moment its heap went 17 → 4 MB, in every run, whatever the
/// capsules drew (the same with capsule mode off).
#[cfg(windows)]
pub fn collect_then_trim(win: &WebviewWindow) {
    collect_then_trim_signal(win, None);
}

/// The same, `done` told once the collection and the trim are over.
#[cfg(windows)]
fn collect_then_trim_signal(win: &WebviewWindow, done: Option<std::sync::mpsc::Sender<()>>) {
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    let _ = win.with_webview(move |webview| unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else { return };
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, _| {
            if let Err(err) = result {
                crate::log::line(format!("island: garbage not collected: {err}"));
            }
            super::ceiling::trim_webviews();
            if let Some(done) = done {
                let _ = done.send(());
            }
            Ok(())
        }));
        if let Err(err) = core.CallDevToolsProtocolMethod(wv2_core::w!("HeapProfiler.collectGarbage"), wv2_core::w!("{}"), &handler) {
            crate::log::line(format!("island: garbage not collected: {err}"));
        }
    });
}

#[cfg(not(windows))]
pub fn collect_then_trim(_win: &WebviewWindow) {}

/// How long a model load waits for the island's collection and trim at most.
#[cfg_attr(not(windows), allow(dead_code))]
const COLLECT_WAIT: std::time::Duration = std::time::Duration::from_millis(800);

/// Before a local model's big allocation, and after a panel window closed:
/// the island's page (whose renderer Settings and the desktop Groovy share,
/// so one collection takes their garbage too) collects its garbage and the
/// WebView2 processes trim, and the caller waits for it (at most
/// `COLLECT_WAIT`; never on the main thread, which has to run it). Without it
/// CI's peak test read 308 MB at its first dictation: Whisper loading while
/// the shared renderer still held 100.8 MB, Settings having just closed.
pub fn collect_island_and_wait(app: &AppHandle, why: &str) {
    #[cfg(windows)]
    {
        let Some(win) = crate::island::window(app) else { return };
        let before = super::ceiling::total_mb();
        let (tx, rx) = std::sync::mpsc::channel();
        collect_then_trim_signal(&win, Some(tx));
        if std::thread::current().name() == Some("main") {
            return;
        }
        let waited = rx.recv_timeout(COLLECT_WAIT).is_ok();
        crate::log::line(format!(
            "memory: island garbage collected and webviews trimmed ({why}): {before:.0} → {:.0} MB{}",
            super::ceiling::total_mb(),
            if waited { "" } else { " (still going)" }
        ));
    }
    #[cfg(not(windows))]
    let _ = (app, why);
}

/// Settings → System → Free memory now, and the watcher near the ceiling:
/// every webview window (the island, Settings, the desktop Groovy, the
/// Studio) collects its garbage, then all of Groovy's WebView2 processes hand
/// their working sets back and groovy.exe compacts its heaps. Before, "Free
/// memory now" only unloaded the speech and built-in models: with none loaded
/// (the owner's 537 MB, all of it webviews) it gave back nothing.
/// Returns the total before and after (MB). Never on the main thread, which
/// runs the collections.
pub fn collect_all_and_trim(app: &AppHandle, why: &str) -> (f64, f64) {
    let before = super::ceiling::total_mb();
    #[cfg(windows)]
    {
        let windows: Vec<WebviewWindow> = app.webview_windows().into_values().collect();
        let (tx, rx) = std::sync::mpsc::channel();
        for win in &windows {
            collect_then_trim_signal(win, Some(tx.clone()));
        }
        drop(tx);
        if std::thread::current().name() != Some("main") {
            let until = std::time::Instant::now() + COLLECT_WAIT;
            for _ in 0..windows.len() {
                let left = until.saturating_duration_since(std::time::Instant::now());
                if rx.recv_timeout(left).is_err() {
                    break;
                }
            }
        }
        super::ceiling::trim_webviews();
    }
    super::ceiling::give_back();
    let after = super::ceiling::total_mb();
    super::ceiling::note(before);
    crate::log::line(format!("memory: every webview collected and trimmed ({why}): {before:.0} → {after:.0} MB"));
    #[cfg(not(windows))]
    let _ = app;
    (before, after)
}

/// What each WebView2 process is and which window it serves, for CI's
/// real-use test and the log ("Free memory now"): one line per process (its
/// kind, private working set, private bytes and the pages it renders), the
/// browser process each window runs in (one shared browser, or several), and
/// each page's JS heap and DOM counters.
#[cfg(windows)]
pub fn report(app: &AppHandle, when: &str) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Environment13, ICoreWebView2_2, COREWEBVIEW2_PROCESS_KIND};
    use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, GetProcessExtendedInfosCompletedHandler};
    use wv2_core::{Interface, PWSTR};
    let windows: Vec<(String, WebviewWindow)> = app.webview_windows().into_iter().collect();
    let browsers = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let count = windows.len();
    for (i, (label, win)) in windows.iter().enumerate() {
        let label = label.clone();
        let when = when.to_string();
        let browsers = browsers.clone();
        let first = i == 0;
        let _ = win.with_webview(move |webview| unsafe {
            let Ok(core) = webview.controller().CoreWebView2() else { return };
            let mut pid = 0u32;
            let _ = core.BrowserProcessId(&mut pid);
            {
                let mut b = browsers.lock().unwrap();
                b.push(format!("{label} {pid}"));
                if b.len() == count {
                    crate::log::line(format!("webview report ({when}): browser process per window: {}", b.join(", ")));
                }
            }
            // The page's own share: JS heap and DOM counters (CDP).
            for (method, what) in [("Runtime.getHeapUsage", "heap"), ("Memory.getDOMCounters", "dom")] {
                let (label, when) = (label.clone(), when.clone());
                let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, json| {
                    if result.is_ok() {
                        crate::log::line(format!("webview report ({when}): {label} {what} {}", page_counters(&json)));
                    }
                    Ok(())
                }));
                let m: Vec<u16> = method.encode_utf16().chain(Some(0)).collect();
                let _ = core.CallDevToolsProtocolMethod(wv2_core::PCWSTR(m.as_ptr()), wv2_core::w!("{}"), &handler);
            }
            // The environment's processes, once (every window shares it when there is one browser).
            if !first {
                return;
            }
            let Ok(core2) = core.cast::<ICoreWebView2_2>() else { return };
            let Ok(env) = core2.Environment() else { return };
            let Ok(env13) = env.cast::<ICoreWebView2Environment13>() else {
                crate::log::line(format!("webview report ({when}): this WebView2 has no process list"));
                return;
            };
            let when2 = when.clone();
            let handler = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |result, infos| {
                let (Ok(()), Some(infos)) = (result, infos) else { return Ok(()) };
                let mut n = 0u32;
                let _ = infos.Count(&mut n);
                let mut lines = Vec::new();
                for i in 0..n {
                    let Ok(info) = infos.GetValueAtIndex(i) else { continue };
                    let Ok(p) = info.ProcessInfo() else { continue };
                    let mut pid = 0i32;
                    let mut kind = COREWEBVIEW2_PROCESS_KIND::default();
                    let _ = p.ProcessId(&mut pid);
                    let _ = p.Kind(&mut kind);
                    let mut pages = Vec::new();
                    if let Ok(frames) = info.AssociatedFrameInfos().and_then(|f| f.GetIterator()) {
                        let mut has = wv2_core::BOOL(0);
                        let _ = frames.HasCurrent(&mut has);
                        while has.as_bool() && pages.len() < 16 {
                            if let Ok(frame) = frames.GetCurrent() {
                                let mut src = PWSTR::null();
                                if frame.Source(&mut src).is_ok() {
                                    pages.push(page_of(&webview2_com::take_pwstr(src)));
                                }
                            }
                            if frames.MoveNext(&mut has).is_err() {
                                break;
                            }
                        }
                    }
                    let pid = pid as u32;
                    lines.push(format!(
                        "{pid} {} {:.1} MB ws / {:.1} MB private{}",
                        kind_name(kind.0),
                        super::ceiling::process_mb(pid).unwrap_or(0.0),
                        super::ceiling::process_private_mb(pid).unwrap_or(0.0),
                        if pages.is_empty() { String::new() } else { format!(" [{}]", pages.join(", ")) }
                    ));
                }
                crate::log::line(format!("webview report ({when2}): processes: {}", lines.join("; ")));
                Ok(())
            }));
            let _ = env13.GetProcessExtendedInfos(&handler);
        });
    }
}

#[cfg(not(windows))]
pub fn report(_app: &AppHandle, _when: &str) {}

/// COREWEBVIEW2_PROCESS_KIND as a word.
#[cfg_attr(not(windows), allow(dead_code))]
fn kind_name(kind: i32) -> &'static str {
    match kind {
        0 => "browser",
        1 => "renderer",
        2 => "utility",
        3 => "sandbox-helper",
        4 => "gpu",
        5 => "ppapi-plugin",
        6 => "ppapi-broker",
        _ => "other",
    }
}

/// Which of Groovy's pages a frame shows: "island" (index.html), "settings",
/// "studio", "desktop" (mochi.html) or the page's file name.
#[cfg_attr(not(windows), allow(dead_code))]
fn page_of(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let file = path.rsplit('/').next().unwrap_or("");
    match file {
        "" | "index.html" => "island".into(),
        "settings.html" => "settings".into(),
        "studio.html" => "studio".into(),
        "mochi.html" => "desktop".into(),
        other => other.into(),
    }
}

/// A CDP answer (Runtime.getHeapUsage, Memory.getDOMCounters) in a few words.
#[cfg_attr(not(windows), allow(dead_code))]
fn page_counters(json: &str) -> String {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return json.chars().take(120).collect() };
    let mb = |k: &str| v[k].as_f64().map(|b| format!("{:.1}", b / 1048576.0));
    if let (Some(used), Some(total)) = (mb("usedSize"), mb("totalSize")) {
        return format!("{used}/{total} MB");
    }
    ["documents", "nodes", "jsEventListeners"].iter().map(|k| format!("{k} {}", v[*k].as_i64().unwrap_or(-1))).collect::<Vec<_>>().join(" ")
}

#[cfg(windows)]
pub fn set_low(win: &WebviewWindow, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use wv2_core::Interface;
    let label = win.label().to_string();
    let _ = win.with_webview(move |webview| unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else { return };
        let Ok(core19) = core.cast::<ICoreWebView2_19>() else { return };
        let level = if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
        if let Err(err) = core19.SetMemoryUsageTargetLevel(level) {
            crate::log::line(format!("{label}: memory target not set: {err}"));
        }
    });
}

#[cfg(not(windows))]
pub fn set_low(_win: &WebviewWindow, _low: bool) {}

/// Round 3D item 10's WebView2 audit: features Groovy never uses are off in
/// every window — the password and form autofill prompts, the status bar for
/// link targets, and (in release builds) the developer tools.
#[cfg(windows)]
pub fn trim(win: &WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings4;
    use wv2_core::Interface;
    let label = win.label().to_string();
    let _ = win.with_webview(move |webview| unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else { return };
        let Ok(settings) = core.Settings() else { return };
        let _ = settings.SetIsStatusBarEnabled(false);
        if cfg!(not(debug_assertions)) {
            let _ = settings.SetAreDevToolsEnabled(false);
        }
        match settings.cast::<ICoreWebView2Settings4>() {
            Ok(s4) => {
                let _ = s4.SetIsPasswordAutosaveEnabled(false);
                let _ = s4.SetIsGeneralAutofillEnabled(false);
            }
            Err(err) => crate::log::line(format!("{label}: autofill left as it is: {err}")),
        }
    });
}

#[cfg(not(windows))]
pub fn trim(_win: &WebviewWindow) {}

#[cfg(test)]
mod tests {
    use super::{island_wants_low, page_counters, page_of};

    #[test]
    fn each_webview_process_is_named_by_the_page_it_renders() {
        assert_eq!(page_of("http://tauri.localhost/"), "island");
        assert_eq!(page_of("http://tauri.localhost/index.html"), "island");
        assert_eq!(page_of("http://tauri.localhost/settings.html?page=system"), "settings");
        assert_eq!(page_of("tauri://localhost/mochi.html#x"), "desktop");
        assert_eq!(page_of("http://tauri.localhost/studio.html"), "studio");
        assert_eq!(page_of("about:blank"), "about:blank");
    }

    #[test]
    fn the_pages_counters_read_in_a_few_words() {
        assert_eq!(page_counters(r#"{"usedSize":4194304,"totalSize":8388608}"#), "4.0/8.0 MB");
        assert_eq!(page_counters(r#"{"documents":2,"nodes":1500,"jsEventListeners":120}"#), "documents 2 nodes 1500 jsEventListeners 120");
    }

    #[test]
    fn the_island_runs_low_unless_it_is_open_and_moving_outside_a_call() {
        assert!(!island_wants_low(false, false, false, false));
        assert!(island_wants_low(true, false, false, false));
        assert!(island_wants_low(false, true, false, false));
        assert!(island_wants_low(false, false, true, false));
        assert!(island_wants_low(false, false, false, true));
    }
}
