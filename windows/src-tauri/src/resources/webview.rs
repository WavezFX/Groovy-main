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
    use super::island_wants_low;

    #[test]
    fn the_island_runs_low_unless_it_is_open_and_moving_outside_a_call() {
        assert!(!island_wants_low(false, false, false, false));
        assert!(island_wants_low(true, false, false, false));
        assert!(island_wants_low(false, true, false, false));
        assert!(island_wants_low(false, false, true, false));
        assert!(island_wants_low(false, false, false, true));
    }
}
