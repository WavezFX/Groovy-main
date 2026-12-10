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
        island_refresh(app);
        // The page draws less while the call is on (island.ts setCallLight).
        let _ = tauri::Emitter::emit_to(app, crate::island::WINDOW_LABEL, "call-light", on);
        if let Some(win) = crate::desktop::window(app) {
            set_low(&win, on || !crate::desktop::shown(app));
        }
    }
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

/// What each WebView2 process is, by id (the peak test's per-role log):
/// "browser", "gpu", "utility", "renderer index.html" (the island's page; a
/// renderer is named for the pages it runs), … Empty when WebView2 can't say
/// within 2 s.
#[cfg(all(windows, feature = "worktest"))]
pub fn process_roles(app: &AppHandle) -> std::collections::HashMap<u32, String> {
    use webview2_com::GetProcessExtendedInfosCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Environment13, ICoreWebView2_2, COREWEBVIEW2_PROCESS_KIND, COREWEBVIEW2_PROCESS_KIND_BROWSER,
        COREWEBVIEW2_PROCESS_KIND_GPU, COREWEBVIEW2_PROCESS_KIND_RENDERER, COREWEBVIEW2_PROCESS_KIND_UTILITY,
    };
    use wv2_core::Interface;
    let (tx, rx) = std::sync::mpsc::channel::<std::collections::HashMap<u32, String>>();
    let Some(win) = crate::island::window(app) else { return Default::default() };
    let _ = win.with_webview(move |webview| unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else { return };
        let Ok(core2) = core.cast::<ICoreWebView2_2>() else { return };
        let Ok(env) = core2.Environment() else { return };
        let Ok(env13) = env.cast::<ICoreWebView2Environment13>() else { return };
        let handler = GetProcessExtendedInfosCompletedHandler::create(Box::new(move |hr, list| {
            let mut out = std::collections::HashMap::new();
            if let (Ok(()), Some(list)) = (hr, list) {
                let mut n = 0u32;
                let _ = list.Count(&mut n);
                for i in 0..n {
                    let Ok(ext) = list.GetValueAtIndex(i) else { continue };
                    let Ok(info) = ext.ProcessInfo() else { continue };
                    let (mut pid, mut kind) = (0i32, COREWEBVIEW2_PROCESS_KIND::default());
                    let _ = info.ProcessId(&mut pid);
                    let _ = info.Kind(&mut kind);
                    let mut role = match kind {
                        COREWEBVIEW2_PROCESS_KIND_BROWSER => "browser".to_string(),
                        COREWEBVIEW2_PROCESS_KIND_GPU => "gpu".to_string(),
                        COREWEBVIEW2_PROCESS_KIND_UTILITY => "utility".to_string(),
                        COREWEBVIEW2_PROCESS_KIND_RENDERER => "renderer".to_string(),
                        _ => "other".to_string(),
                    };
                    if kind == COREWEBVIEW2_PROCESS_KIND_RENDERER {
                        let mut pages: Vec<String> = Vec::new();
                        if let Ok(it) = ext.AssociatedFrameInfos().and_then(|frames| frames.GetIterator()) {
                            for _ in 0..64 {
                                let mut has = wv2_core::BOOL::default();
                                if it.HasCurrent(&mut has).is_err() || !has.as_bool() {
                                    break;
                                }
                                let Ok(f) = it.GetCurrent() else { break };
                                let mut more = wv2_core::BOOL::default();
                                let _ = it.MoveNext(&mut more);
                                let mut src = wv2_core::PWSTR::null();
                                if f.Source(&mut src).is_ok() && !src.is_null() {
                                    let url = webview2_com::take_pwstr(src);
                                    let page = url.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
                                    if !page.is_empty() && !pages.contains(&page) {
                                        pages.push(page);
                                    }
                                }
                            }
                        }
                        if !pages.is_empty() {
                            role = format!("renderer {}", pages.join("+"));
                        }
                    }
                    out.insert(pid as u32, role);
                }
            }
            let _ = tx.send(out);
            Ok(())
        }));
        let _ = env13.GetProcessExtendedInfos(&handler);
    });
    rx.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or_default()
}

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
