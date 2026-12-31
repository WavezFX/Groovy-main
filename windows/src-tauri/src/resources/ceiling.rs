// Groovy's memory ceiling (round 3D item 7): never more than 400 MB, even at
// peak, counting every process Groovy owns as Task Manager's "Memory" column
// does (the private working set): groovy.exe, its WebView2 processes, and the
// helpers it starts (llama-server, ffmpeg). Apps the user installed
// themselves (Ollama, LM Studio, Spotify) are their own and don't count, even
// when Groovy started them.
//
// A watcher reads the total every few seconds. Near the ceiling (380 MB) it
// frees what is idle (speech models, the voice), asks the pages to drop their
// caches, sets hidden webviews to WebView2's Low memory target and closes the
// panel window used longest ago. Loading a model first makes room for it
// (`make_room`): speech recognition and the voice are never in memory
// together when both would cross the line.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

/// The owner's rule (4 Nov): never above this, even at peak (was 400).
pub const CEILING_MB: f64 = 300.0;
/// Where Groovy starts giving memory back.
pub const PRESSURE_MB: f64 = 285.0;

/// About what each model adds once loaded, measured on Windows (MB), now that each
/// runs in its helper process (round 3N item 2, CI's peak test, 8 Nov).
/// Whisper's helper while it transcribes.
pub const WHISPER_MB: f64 = 150.0;
/// Moonshine tiny's helper while it transcribes (round 4F item 2): about 200 MB less
/// working memory than Whisper base on Linux; an estimate until Windows measures it.
pub const MOONSHINE_MB: f64 = 80.0;
/// Kokoro's helper while it speaks (about 165 MB), plus what a call adds to the
/// island and Groovy meanwhile (about 70 MB: 105 MB before the call, 342 at its end).
pub const KOKORO_MB: f64 = 235.0;
/// The light offline voice's helper while it speaks, plus what a call adds
/// (round 4A item 1; estimate until the Windows build measures it).
pub const LIGHT_MB: f64 = 150.0;

/// How often the watcher reads the total.
pub const EVERY: Duration = Duration::from_secs(3);
/// At most one round of giving back per this long.
const COOLDOWN: Duration = Duration::from_secs(20);

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// "groovy.exe", "webview2", "built-in model", or the helper's file name.
    pub kind: String,
    pub mb: f64,
}

/// What a process is, for the System page and the log.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn kind_of(exe: &str, ours: bool) -> Option<String> {
    let e = exe.to_ascii_lowercase();
    if ours {
        return Some("groovy.exe".into());
    }
    // The user's own apps, whoever started them.
    if ["ollama", "lm studio", "lms.exe", "spotify"].iter().any(|n| e.contains(n)) {
        return None;
    }
    Some(match e.as_str() {
        "msedgewebview2.exe" => "webview2".into(),
        "llama-server.exe" | "llama-server" => "built-in model".into(),
        _ => e,
    })
}

/// Groovy's own processes and their private working set.
pub fn parts() -> Vec<Part> {
    os::parts()
}

/// The same with each process's id (the peak test's per-role log).
#[cfg_attr(not(feature = "worktest"), allow(dead_code))]
pub fn parts_by_pid() -> Vec<(u32, Part)> {
    os::parts_by_pid()
}

/// The parts added up by kind, largest first.
pub fn by_kind(parts: &[Part]) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::new();
    for p in parts {
        match out.iter_mut().find(|o| o.kind == p.kind) {
            Some(o) => o.mb += p.mb,
            None => out.push(p.clone()),
        }
    }
    for o in &mut out {
        o.mb = (o.mb * 10.0).round() / 10.0;
    }
    out.sort_by(|a, b| b.mb.total_cmp(&a.mb));
    out
}

/// This process's own private memory (the voice test, run in-process).
#[cfg(test)]
pub fn own_mb() -> f64 {
    #[cfg(windows)]
    return os::private_working_set(std::process::id()).unwrap_or(0.0);
    // Elsewhere: anonymous memory only (mapped weights are file pages, which
    // Windows' private working set doesn't count either).
    #[cfg(not(windows))]
    return std::fs::read_to_string("/proc/self/smaps_rollup")
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with("Anonymous:"))
        .filter_map(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())
        .sum::<f64>()
        / 1024.0;
}

pub fn total_mb() -> f64 {
    parts().iter().map(|p| p.mb).sum()
}

/// Whether `extra_mb` more still fits under the pressure line, given `now`.
pub fn fits(now: f64, extra_mb: f64) -> bool {
    now + extra_mb <= PRESSURE_MB
}

/// Before a model loads: if it wouldn't fit, the other speech model goes
/// first ("one model at a time"), its memory is handed back to Windows at
/// once, and if it still wouldn't fit the panel window used longest ago
/// closes. `loading` is "speech" or "voice".
pub fn make_room(loading: &str, extra_mb: f64) {
    let parts = by_kind(&parts());
    let now: f64 = parts.iter().map(|p| p.mb).sum();
    // Each process's share, so the peak test's log shows what a model really costs.
    crate::log::line(format!("memory before {loading}: {}", parts.iter().map(|p| format!("{} {:.0}", p.kind, p.mb)).collect::<Vec<_>>().join(", ")));
    // Whatever happens next, the webviews' garbage goes before the model's
    // allocation (webview.rs collect_island_and_wait).
    if let Some(app) = APP.get() {
        super::webview::collect_island_and_wait(app, &format!("{loading} loading"));
    }
    if now <= 0.0 || fits(now, extra_mb) {
        return;
    }
    match loading {
        "voice" => {
            crate::speech::unload();
            crate::voice::free_now();
        }
        _ => crate::speech::tts::free(),
    }
    give_back();
    let after = total_mb();
    crate::log::line(format!("memory: {now:.0} MB, making room for {loading} (+{extra_mb:.0} MB) by freeing the other model: {after:.0} MB"));
    if !fits(after, extra_mb) {
        if let Some(app) = APP.get() {
            close_oldest_panel(app);
            squeeze(app, after);
        }
    }
}

/// While a model that only just fits is loaded, the island gives back what it
/// can: its pages drop their caches, and its WebView runs at WebView2's Low
/// memory target. Back to normal as soon as the model is freed (`start`).
static SQUEEZED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn squeeze(app: &AppHandle, now: f64) {
    let _ = app.emit("memory-pressure", now);
    if let Some(win) = app.get_webview_window(crate::island::WINDOW_LABEL) {
        super::webview::set_low(&win, true);
        if !SQUEEZED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            crate::log::line("memory: the island runs light while the model is loaded");
        }
    }
}

pub fn squeezed() -> bool {
    SQUEEZED.load(std::sync::atomic::Ordering::Relaxed)
}

pub(super) fn models_loaded() -> bool {
    crate::speech::is_loaded() || crate::voice::is_loaded() || crate::speech::tts::is_loaded()
}

fn unsqueeze(app: &AppHandle) {
    if SQUEEZED.load(std::sync::atomic::Ordering::Relaxed) && !models_loaded() {
        SQUEEZED.store(false, std::sync::atomic::Ordering::Relaxed);
        // Folded, at rest or in a call, the island keeps its Low target (webview.rs island_refresh).
        super::webview::island_refresh(app);
        crate::log::line("memory: the model is freed, the island is back to normal");
    }
}

/// Hands memory a freed model leaves behind back to Windows straight away:
/// the heaps' free blocks are released and the pages left are trimmed from
/// the working set (they come back on use). Without it a freed model's
/// memory stayed counted for seconds, long enough to cross the ceiling when
/// the next model loaded (CI's peak test, 446 MB).
/// Hands the working sets of Groovy and every process under it back to
/// Windows (the sleeping island, island_sleep.rs): the pages come back as each
/// process touches them again.
#[cfg(windows)]
pub fn trim_tree() {
    os::trim_tree();
}

/// The same for Groovy's WebView2 processes only (a call starting, webview.rs).
#[cfg(windows)]
pub fn trim_webviews() {
    os::trim_webviews();
}

pub fn give_back() {
    os::give_back();
}

/// One process's private working set in MB (Task Manager's Memory column; None off Windows).
pub fn process_mb(pid: u32) -> Option<f64> {
    os::private_working_set(pid)
}

/// One process's private bytes in MB (resident or paged out; None off Windows).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn process_private_mb(pid: u32) -> Option<f64> {
    os::private_bytes(pid)
}

/// Records a reading taken outside the watcher (the System page's own, "Free
/// memory now"), so "highest since start" never reads lower than a total the
/// page has already shown. Before: the watcher only sampled every 3 s, so the
/// owner's System page showed 537 MB "highest since start 537 MB" and, two
/// minutes later on a fresh page, "highest since start 392 MB" (no restart).
pub fn note(now: f64) {
    let mut peak = PEAK.lock().unwrap();
    if now > *peak {
        *peak = now;
    }
}

/// Round 4F item 8: a window (Settings, the desktop Groovy) was destroyed.
/// Once its renderer has had time to exit, groovy.exe compacts its heaps and
/// hands back what the window used, and the log says what is left, so CI can
/// check nothing of the window stayed alive.
pub fn after_window_closed(what: &'static str) {
    let _ = std::thread::Builder::new().name("groovy-closed-hand-back".into()).spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        give_back();
        let parts = parts();
        let webviews = parts.iter().filter(|p| p.kind == "webview2").count();
        let total: f64 = parts.iter().map(|p| p.mb).sum();
        let split: Vec<String> = by_kind(&parts).iter().map(|p| format!("{} {:.1}", p.kind, p.mb)).collect();
        crate::log::line(format!("{what} closed: {total:.1} MB after the hand-back, {webviews} WebView2 processes ({})", split.join(", ")));
    });
}

static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

/// When each panel window was last focused, to close the oldest first.
static USED: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

pub fn panel_used(label: &str) {
    let mut used = USED.lock().unwrap();
    used.retain(|(l, _)| l != label);
    used.push((label.to_string(), Instant::now()));
}

/// The panel windows besides the island: Settings, the Coding Studio and the desktop Groovy.
pub const PANELS: &[&str] = &[crate::HUB_LABEL, crate::studio::LABEL, crate::desktop::LABEL];

fn close_panel(app: &AppHandle, label: &str) {
    if label == crate::desktop::LABEL {
        crate::desktop::put_away(app);
    } else if let Some(win) = app.get_webview_window(label) {
        let _ = win.close();
    }
    // The closed page's garbage sits in the renderer it shares with the
    // island until a collection: one now, once the page is gone.
    let app = app.clone();
    let what = format!("{label} closed");
    let _ = std::thread::Builder::new().name("groovy-panel-collect".into()).spawn(move || {
        std::thread::sleep(PANEL_GONE);
        super::webview::collect_island_and_wait(&app, &what);
    });
}

/// How long a closed panel's page takes to go from its renderer.
const PANEL_GONE: Duration = Duration::from_millis(300);

/// At most one extra WebView besides the island: opening `label` closes the
/// other panel windows (the desktop Groovy goes back into the island).
pub fn one_panel(app: &AppHandle, label: &str) {
    panel_used(label);
    for other in PANELS.iter().filter(|l| **l != label) {
        if app.get_webview_window(other).is_some() {
            crate::log::line(format!("memory: {other} closed, {label} opens (one panel window at a time)"));
            close_panel(app, other);
        }
    }
}

/// The panel to close under pressure: the open one used longest ago, never
/// one that has the focus.
pub fn oldest_panel(open: &[String], focused: Option<&str>, used: &[(String, Instant)]) -> Option<String> {
    open.iter()
        .filter(|l| Some(l.as_str()) != focused)
        .min_by_key(|l| used.iter().find(|(u, _)| u == *l).map(|(_, t)| *t))
        .cloned()
}

/// Near the ceiling: give back what can be given back.
fn relieve(app: &AppHandle, now: f64) {
    crate::log::line(format!("memory: {now:.0} MB, near the {CEILING_MB:.0} MB ceiling: dropping caches and idle models"));
    crate::speech::unload_idle_now();
    crate::speech::tts::free();
    let _ = app.emit("memory-pressure", now);
    let mut open = Vec::new();
    let mut focused = None;
    for (label, win) in app.webview_windows() {
        let visible = win.is_visible().unwrap_or(false);
        if !visible {
            super::webview::set_low(&win, true);
        }
        if PANELS.contains(&label.as_str()) {
            if win.is_focused().unwrap_or(false) {
                focused = Some(label.clone());
            }
            open.push(label);
        }
    }
    close_oldest(app, open, focused);
    // The open windows' garbage and resident pages go too (Settings in front
    // and the island dancing to music never sleep, so nothing else trims them).
    super::webview::collect_all_and_trim(app, "near the ceiling");
}

fn close_oldest(app: &AppHandle, open: Vec<String>, focused: Option<String>) {
    let used = USED.lock().unwrap().clone();
    if let Some(label) = oldest_panel(&open, focused.as_deref(), &used) {
        crate::log::line(format!("memory: closing {label}, the panel used longest ago"));
        close_panel(app, &label);
    }
}

fn close_oldest_panel(app: &AppHandle) {
    let mut open = Vec::new();
    let mut focused = None;
    for (label, win) in app.webview_windows() {
        if PANELS.contains(&label.as_str()) {
            if win.is_focused().unwrap_or(false) {
                focused = Some(label.clone());
            }
            open.push(label);
        }
    }
    close_oldest(app, open, focused);
}

/// The highest total seen since Groovy started, for the System page.
static PEAK: Mutex<f64> = Mutex::new(0.0);

pub fn peak_mb() -> f64 {
    *PEAK.lock().unwrap()
}

pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

/// When the watcher last gave memory back.
#[derive(Default)]
pub struct Watch {
    last: Option<Instant>,
    /// When the webviews last handed their pages back (`wants_settle`).
    settled: Option<Instant>,
}

/// The idle target the System page shows (MB).
pub const IDLE_TARGET_MB: f64 = 125.0;
/// Above the idle target, at most one settle per this long.
const SETTLE_EVERY: Duration = Duration::from_secs(45);

/// Whether the webviews hand their resident pages back now: above the idle
/// target, with no model loaded and no call on (those have their own rules),
/// at most once per `SETTLE_EVERY`.
///
/// Why (the owner's System page, 31 Dec: 537 MB, then 287 MB two minutes
/// later, all but 6 MB of it webviews): with music playing the island dances
/// and never falls asleep, and Settings in front never gets the Low target,
/// so nothing trimmed the WebView2 processes; only the island's sleep and
/// Settings losing the focus ever did. Their working sets grew with whatever
/// the renderer and the GPU process touched once and kept resident.
pub fn wants_settle(now: f64, models_loaded: bool, in_call: bool, since_last: Option<Duration>) -> bool {
    now > IDLE_TARGET_MB && !models_loaded && !in_call && since_last.is_none_or(|d| d >= SETTLE_EVERY)
}

/// CI's real-use test measures the same pattern without the settle (GROOVY_NO_SETTLE).
#[cfg(feature = "ci")]
fn settle_on() -> bool {
    std::env::var_os("GROOVY_NO_SETTLE").is_none()
}

#[cfg(not(feature = "ci"))]
fn settle_on() -> bool {
    true
}

/// Groovy's WebView2 processes hand their working sets back (the pages come
/// back as each process touches them again) and groovy.exe compacts.
fn settle(now: f64) {
    let _ = std::thread::Builder::new().name("groovy-settle".into()).spawn(move || {
        #[cfg(windows)]
        trim_webviews();
        give_back();
        let after = total_mb();
        if now - after >= 50.0 {
            crate::log::line(format!("memory: settled above the {IDLE_TARGET_MB:.0} MB idle target: {now:.0} → {after:.0} MB"));
        }
    });
}

/// One reading of the total, on the resources thread every `EVERY`.
pub fn check(app: &AppHandle, watch: &mut Watch) {
    let now = total_mb();
    note(now);
    unsqueeze(app);
    if now >= PRESSURE_MB && watch.last.is_none_or(|t| t.elapsed() >= COOLDOWN) {
        watch.last = Some(Instant::now());
        watch.settled = Some(Instant::now());
        relieve(app, now);
    } else if settle_on() && wants_settle(now, models_loaded(), super::webview::in_call(), watch.settled.map(|t| t.elapsed())) {
        watch.settled = Some(Instant::now());
        settle(now);
    }
}

#[cfg(windows)]
mod os {
    use super::{kind_of, Part};
    use std::collections::HashMap;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    pub(super) fn private_working_set(pid: u32) -> Option<f64> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut c = PROCESS_MEMORY_COUNTERS_EX2 { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
            let r = GetProcessMemoryInfo(h, &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, c.cb);
            let _ = CloseHandle(h);
            r.ok()?;
            Some(c.PrivateWorkingSetSize as f64 / (1024.0 * 1024.0))
        }
    }

    /// Private bytes (committed private memory, resident or not), MB.
    pub(super) fn private_bytes(pid: u32) -> Option<f64> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut c = PROCESS_MEMORY_COUNTERS_EX2 { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
            let r = GetProcessMemoryInfo(h, &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, c.cb);
            let _ = CloseHandle(h);
            r.ok()?;
            Some(c.PrivateUsage as f64 / (1024.0 * 1024.0))
        }
    }

    pub fn give_back() {
        use windows::Win32::System::Memory::{GetProcessHeaps, HeapCompact, HEAP_FLAGS};
        use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
        use windows::Win32::System::Threading::GetCurrentProcess;
        unsafe {
            let mut heaps = vec![Default::default(); 64];
            let n = (GetProcessHeaps(&mut heaps) as usize).min(heaps.len());
            for heap in &heaps[..n] {
                HeapCompact(*heap, HEAP_FLAGS(0));
            }
            let _ = EmptyWorkingSet(GetCurrentProcess());
        }
    }

    pub fn trim_tree() {
        trim_where(|_| true);
    }

    pub fn trim_webviews() {
        trim_where(|exe| exe.eq_ignore_ascii_case("msedgewebview2.exe"));
    }

    fn trim_where(pick: impl Fn(&str) -> bool) {
        use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
        use windows::Win32::System::Threading::{PROCESS_QUERY_INFORMATION, PROCESS_SET_QUOTA};
        for (pid, _) in tree().into_iter().filter(|(_, exe)| pick(exe)) {
            unsafe {
                if let Ok(h) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_INFORMATION, false, pid) {
                    let _ = EmptyWorkingSet(h);
                    let _ = CloseHandle(h);
                }
            }
        }
    }

    pub fn parts() -> Vec<Part> {
        parts_by_pid().into_iter().map(|(_, p)| p).collect()
    }

    pub fn parts_by_pid() -> Vec<(u32, Part)> {
        let me = std::process::id();
        tree()
            .into_iter()
            .filter_map(|(pid, exe)| {
                // The speech helpers (round 3N item 2) are copies of groovy.exe: named for what they run.
                let kind = match crate::speech::helper::label(pid) {
                    Some(l) => l.to_string(),
                    None => kind_of(&exe, pid == me)?,
                };
                Some((pid, Part { kind, mb: private_working_set(pid)? }))
            })
            .collect()
    }

    /// Groovy and everything under it, however deep: (pid, executable name).
    fn tree() -> Vec<(u32, String)> {
        let me = std::process::id();
        let mut table: HashMap<u32, (u32, String)> = HashMap::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return Vec::new() };
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(snap, &mut e).is_ok();
            while more {
                let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                table.insert(e.th32ProcessID, (e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..len])));
                more = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        // Groovy and everything under it, however deep.
        let mut tree = vec![me];
        let mut i = 0;
        while i < tree.len() {
            let parent = tree[i];
            tree.extend(table.iter().filter(|(pid, (pp, _))| *pp == parent && **pid != me && !tree.contains(pid)).map(|(pid, _)| *pid).collect::<Vec<_>>());
            i += 1;
        }
        tree.into_iter().map(|pid| (pid, table.get(&pid).map(|(_, e)| e.clone()).unwrap_or_default())).collect()
    }
}

#[cfg(not(windows))]
mod os {
    use super::Part;

    /// Elsewhere: Groovy's own process (its resident memory).
    pub fn parts() -> Vec<Part> {
        let mut sys = sysinfo::System::new();
        let pid = sysinfo::Pid::from_u32(std::process::id());
        sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
        sys.process(pid).map(|p| vec![Part { kind: "groovy".into(), mb: p.memory() as f64 / (1024.0 * 1024.0) }]).unwrap_or_default()
    }

    pub fn parts_by_pid() -> Vec<(u32, Part)> {
        parts().into_iter().map(|p| (std::process::id(), p)).collect()
    }

    pub fn give_back() {}

    pub(super) fn private_working_set(_pid: u32) -> Option<f64> {
        None
    }

    pub(super) fn private_bytes(_pid: u32) -> Option<f64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_own_apps_dont_count_and_helpers_do() {
        assert_eq!(kind_of("groovy.exe", true).as_deref(), Some("groovy.exe"));
        assert_eq!(kind_of("msedgewebview2.exe", false).as_deref(), Some("webview2"));
        assert_eq!(kind_of("llama-server.exe", false).as_deref(), Some("built-in model"));
        assert_eq!(kind_of("ffmpeg.exe", false).as_deref(), Some("ffmpeg.exe"));
        for theirs in ["ollama.exe", "ollama app.exe", "LM Studio.exe", "Spotify.exe"] {
            assert_eq!(kind_of(theirs, false), None, "{theirs} is the user's own app");
        }
    }

    #[test]
    fn parts_add_up_by_kind() {
        let parts = [
            Part { kind: "webview2".into(), mb: 40.0 },
            Part { kind: "groovy.exe".into(), mb: 60.04 },
            Part { kind: "webview2".into(), mb: 30.0 },
        ];
        let k = by_kind(&parts);
        assert_eq!(k[0], Part { kind: "webview2".into(), mb: 70.0 });
        assert_eq!(k[1], Part { kind: "groovy.exe".into(), mb: 60.0 });
    }

    #[test]
    fn a_model_loads_only_when_it_fits_under_the_line() {
        assert!(fits(130.0, WHISPER_MB), "the island alone and Whisper fit");
        assert!(!fits(200.0, WHISPER_MB), "with Settings open too, Settings closes first");
        assert!(!fits(105.0, KOKORO_MB), "a call with Settings open doesn't fit: Settings closes and the island runs light");
        assert!(fits(45.0, KOKORO_MB), "with nothing else open, the call fits");
        assert!(PRESSURE_MB < CEILING_MB);
    }

    #[test]
    fn under_pressure_the_panel_used_longest_ago_closes_never_the_focused_one() {
        let t0 = Instant::now();
        let used = vec![("studio".to_string(), t0), ("settings".to_string(), t0 + Duration::from_secs(5))];
        let open = vec!["settings".to_string(), "studio".to_string()];
        assert_eq!(oldest_panel(&open, None, &used).as_deref(), Some("studio"));
        assert_eq!(oldest_panel(&open, Some("studio"), &used).as_deref(), Some("settings"));
        assert_eq!(oldest_panel(&["settings".into()], Some("settings"), &used), None);
    }

    #[test]
    fn above_the_idle_target_the_webviews_settle_once_in_a_while() {
        assert!(wants_settle(287.0, false, false, None), "the owner's 287 MB with Settings in front and music");
        assert!(!wants_settle(100.0, false, false, None), "under the idle target nothing happens");
        assert!(!wants_settle(287.0, true, false, None), "a loaded model has its own rules");
        assert!(!wants_settle(287.0, false, true, None), "so does a call");
        assert!(!wants_settle(287.0, false, false, Some(Duration::from_secs(10))), "at most once per 45 s");
        assert!(wants_settle(287.0, false, false, Some(Duration::from_secs(45))));
        assert!(IDLE_TARGET_MB < PRESSURE_MB);
    }

    #[test]
    fn a_reading_the_system_page_showed_is_never_above_the_highest() {
        note(12.0);
        let before = peak_mb();
        note(before + 100.0);
        assert_eq!(peak_mb(), before + 100.0);
        note(1.0);
        assert_eq!(peak_mb(), before + 100.0, "a lower reading leaves the highest");
    }

    #[test]
    fn this_process_is_measured() {
        let p = parts();
        assert!(!p.is_empty() && p[0].mb > 0.0, "{p:?}");
    }
}
