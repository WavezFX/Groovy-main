// The speed bench (docs/perf/SPEED.md, which holds its before and after): a fixed set of requests, each timed
// through the code the app runs, and a table of median and p95 per stage.
// Report only: CI runs it on Windows (`cargo test speed_bench -- --ignored
// --nocapture`) and prints the table; nothing here gates a build. Where a real
// brain can't be asked (CI has no account), a mock brain on this PC answers
// in Claude's streamed shape after fixed delays, so only Groovy's own share
// changes between runs.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use crate::perf;

/// The commands every run times, as the user would say or type them.
pub const COMMANDS: &[&str] = &[
    "search for rust tauri windows",
    "open notepad",
    "type hello from groovy",
    "pause the music",
    "set a timer for 5 minutes",
    "what time is it",
    "remind me to stretch in 10 minutes",
    "open github.com",
    "what's the date",
    "volume up",
];

/// The mock brain's delays: to its first word, and from there to the end.
pub const MOCK_FIRST: Duration = Duration::from_millis(250);
pub const MOCK_REST: Duration = Duration::from_millis(150);

const RUNS: usize = 10;

#[cfg(windows)]
/// The whole bench stops adding rows after this (CI's step has its own limit).
const BUDGET: Duration = Duration::from_secs(240);

#[cfg(windows)]
fn over(started: Instant) -> bool {
    started.elapsed() > BUDGET
}

fn ms(at: Instant) -> f64 {
    at.elapsed().as_secs_f64() * 1000.0
}

/// One request on a kept-alive connection: headers, then the body by its length.
fn read_request(s: &mut TcpStream) -> bool {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        match s.read(&mut byte) {
            Ok(1) => buf.push(byte[0]),
            _ => return false,
        }
    }
    let head = String::from_utf8_lossy(&buf).to_ascii_lowercase();
    let len = head.lines().find_map(|l| l.strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok())).unwrap_or(0);
    let mut body = vec![0u8; len];
    s.read_exact(&mut body).is_ok()
}

/// A brain on this PC that answers every request like Claude's stream: a
/// tool call to search the web, its first event after MOCK_FIRST, the rest
/// after MOCK_REST. Returns its address.
pub fn mock_brain() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut s = conn;
                while read_request(&mut s) {
                    let first = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"content\":[],\"stop_reason\":null}}\n\n\
event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n\
event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Searching.\"}}\n\n";
                    let rest = "event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n\
event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":1,\"content_block\":{\"type\":\"tool_use\",\"id\":\"t1\",\"name\":\"browser\",\"input\":{}}}\n\n\
event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"action\\\":\\\"search\\\",\\\"query\\\":\\\"x\\\"}\"}}\n\n\
event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":1}\n\n\
event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"tool_use\"}}\n\n\
event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";
                    let head = format!("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: keep-alive\r\n\r\n", first.len() + rest.len());
                    std::thread::sleep(MOCK_FIRST);
                    if s.write_all(head.as_bytes()).and_then(|_| s.write_all(first.as_bytes())).and_then(|_| s.flush()).is_err() {
                        break;
                    }
                    std::thread::sleep(MOCK_REST);
                    if s.write_all(rest.as_bytes()).is_err() {
                        break;
                    }
                }
            });
        }
    });
    format!("http://{addr}/v1/messages")
}

/// One turn with the mock brain through Groovy's shared client and stream
/// reader: (first word, tool call complete, done) in ms.
async fn brain_turn(url: &str) -> (f64, f64, f64) {
    let url = reqwest::Url::parse(url).unwrap();
    let at = Instant::now();
    let reply = crate::net::client(&url, Duration::from_secs(30)).unwrap().post(url.clone()).json(&serde_json::json!({ "stream": true })).send().await.unwrap();
    let (mut first, mut tool) = (None, None);
    crate::brains::stream::data_lines(
        reply,
        |data| {
            let v: serde_json::Value = serde_json::from_str(data).unwrap_or_default();
            if v["type"] == "content_block_delta" && first.is_none() {
                first = Some(ms(at));
            }
            if v["type"] == "content_block_stop" && v["index"] == 1 {
                tool = Some(ms(at));
            }
            Ok(())
        },
        |e| e,
    )
    .await
    .unwrap();
    (first.unwrap_or(0.0), tool.unwrap_or(0.0), ms(at))
}

/// What a typed or spoken request costs before anything is done: decided on
/// this PC (the fast path), or a brain's turn when nothing here knows it.
fn decide_all(url: &str) {
    let mut to_brain = [0usize; 2];
    for _ in 0..RUNS {
        for c in COMMANDS {
            let at = Instant::now();
            let voice = crate::okgroovy::basic::parse(c).is_some();
            perf::record("decide", "voice fast path", ms(at));
            let at = Instant::now();
            let typed = crate::tools::parse(c).is_some() || crate::music::parse_command(c).filter(crate::music::worth_handling).is_some() || typed_basic(c);
            perf::record("decide", "typed fast path", ms(at));
            // Not known here: the brain's turn is what it costs to decide.
            for (i, (known, flow)) in [(voice, "voice"), (typed, "typed")].into_iter().enumerate() {
                to_brain[i] += usize::from(!known);
                let total = if known {
                    0.0
                } else {
                    let (_, tool, _) = tauri::async_runtime::block_on(brain_turn(url));
                    tool
                };
                perf::record(flow, "intent (all 10 commands)", total);
            }
        }
    }
    perf::record("voice", "of the 10 sent to a brain", (to_brain[0] / RUNS) as f64);
    perf::record("typed", "of the 10 sent to a brain", (to_brain[1] / RUNS) as f64);
}

/// The typed chat's own local answers beyond tools.rs and music (time, date,
/// timers, volume), when the chat has them.
fn typed_basic(c: &str) -> bool {
    crate::chat::local_basic(c).is_some()
}

#[cfg(windows)]
fn w_notepad() -> windows::core::PCWSTR {
    windows::core::w!("Notepad")
}

#[cfg(windows)]
fn tools_on_windows(started: Instant) {
    // The browser list is found once a run; its first use is what a first search waits for.
    let at = Instant::now();
    let _ = crate::browser::installed();
    perf::record("tool", "browser list (first use)", ms(at));
    for i in 0..5 {
        let at = Instant::now();
        let _ = crate::browser::search(&format!("groovy speed bench {i}"));
        perf::record("tool", "web search (launch)", ms(at));
        let at = Instant::now();
        let _ = crate::browser::open(&format!("https://example.com/?groovy-bench={i}"));
        perf::record("tool", "open URL (launch)", ms(at));
        std::thread::sleep(Duration::from_millis(400));
    }
    // Until Notepad's window is there: explorer.exe (as before) beside Groovy's way now.
    let notepad = crate::tools::best_app(&crate::tools::app_shortcuts(), "notepad").map(|(_, p)| p.clone());
    for _ in 0..3 {
        if over(started) {
            break;
        }
        for stage in ["open app, explorer.exe (until its window)", "open app, Groovy's way (until its window)"] {
            let _ = std::process::Command::new("taskkill").args(["/IM", "notepad.exe", "/F"]).output();
            std::thread::sleep(Duration::from_millis(500));
            let at = Instant::now();
            if stage.contains("explorer") {
                let Some(p) = &notepad else { continue };
                let _ = std::process::Command::new("explorer.exe").arg(p).spawn();
            } else {
                let _ = crate::tools::open_app("notepad");
            }
            if target::wait_window(w_notepad(), Duration::from_secs(8)) {
                perf::record("tool", stage, ms(at));
            }
        }
    }
    let short = "hello from groovy";
    let long: String = "The quick brown fox jumps over the lazy dog. ".repeat(40);
    match target::Edit::open() {
        Some(edit) => {
            // Until every character is in the box: one SendInput batch (as before) beside Groovy's way now.
            let ways: [(&'static str, &'static str, fn(&str) -> Result<(), String>); 4] = [
                ("type 17 chars, SendInput batch", "s", crate::flow::os::send_text),
                ("type 17 chars, Groovy's way", "s", crate::pc::type_text),
                ("type 1800 chars, SendInput batch", "l", crate::flow::os::send_text),
                ("type 1800 chars, Groovy's way", "l", crate::pc::type_text),
            ];
            'typing: for _ in 0..RUNS {
                for (stage, which, way) in ways {
                    if over(started) {
                        break 'typing;
                    }
                    let text = if which == "s" { short } else { long.as_str() };
                    edit.clear();
                    let at = Instant::now();
                    let _ = way(text);
                    if !edit.wait_for(text.encode_utf16().count(), Duration::from_secs(5)) {
                        println!("speed bench: the typed text didn't all arrive in 5 s ({stage}); typing not timed further");
                        break 'typing;
                    }
                    perf::record("tool", stage, ms(at));
                    // The clipboard comes back 700 ms after a paste.
                    std::thread::sleep(Duration::from_millis(800));
                }
            }
        }
        None => println!("speed bench: no window of its own in front, typing not timed"),
    }
    for _ in 0..RUNS {
        if over(started) {
            break;
        }
        let at = Instant::now();
        let _ = crate::tools::search_files("groovy-speed-bench-none");
        perf::record("tool", "file search", ms(at));
        let at = Instant::now();
        let _ = crate::browser::act(&crate::browser::Action::Press("Groovy bench button".into()));
        perf::record("tool", "click (find by name)", ms(at));
    }
    // Close what the bench opened.
    for exe in ["notepad.exe", "msedge.exe"] {
        let _ = std::process::Command::new("taskkill").args(["/IM", exe, "/F"]).output();
    }
}

/// A text box of the bench's own in front, so typing is timed until every
/// character has arrived, not only until Windows took the keystrokes.
#[cfg(windows)]
mod target {
    use std::time::{Duration, Instant};
    use windows::core::w;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    use windows::Win32::UI::WindowsAndMessaging::*;

    pub struct Edit(HWND);

    impl Edit {
        pub fn open() -> Option<Edit> {
            unsafe {
                let module = GetModuleHandleW(None).ok()?;
                // No system menu: Alt (or a stray key) can't start a menu's
                // modal loop inside the pump (build 51862653533's bench hung).
                let style = WS_POPUP | WS_BORDER | WS_VISIBLE | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL) as u32);
                let hwnd = CreateWindowExW(WINDOW_EX_STYLE::default(), w!("EDIT"), w!(""), style, 50, 50, 700, 500, None, None, Some(module.into()), None).ok()?;
                // Any input from this process lets it bring its window to the
                // front: F24, which nothing reads.
                let _ = crate::flow::os::send_keys(&[0x87]);
                for _ in 0..20 {
                    let _ = SetForegroundWindow(hwnd);
                    pump();
                    if GetForegroundWindow() == hwnd {
                        let _ = SetFocus(Some(hwnd));
                        return Some(Edit(hwnd));
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                let _ = DestroyWindow(hwnd);
                None
            }
        }

        pub fn clear(&self) {
            unsafe {
                let _ = SetWindowTextW(self.0, w!(""));
            }
            pump();
        }

        /// Pumps this thread's messages until the box holds `chars` UTF-16 units.
        pub fn wait_for(&self, chars: usize, limit: Duration) -> bool {
            let until = Instant::now() + limit;
            while Instant::now() < until {
                pump();
                if unsafe { GetWindowTextLengthW(self.0) } as usize >= chars {
                    return true;
                }
                std::thread::yield_now();
            }
            false
        }
    }

    impl Drop for Edit {
        fn drop(&mut self) {
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }

    /// Waits for a top-level window of this class.
    pub fn wait_window(class: windows::core::PCWSTR, limit: Duration) -> bool {
        let until = Instant::now() + limit;
        while Instant::now() < until {
            if unsafe { FindWindowW(class, None) }.is_ok_and(|h| !h.is_invalid()) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    fn pump() {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

#[test]
#[ignore = "the speed bench: CI runs it on Windows with --ignored"]
fn speed_bench() {
    let started = Instant::now();
    let url = mock_brain();
    // The mock brain's own turn, through the shared client (connection kept).
    for _ in 0..RUNS {
        let (first, tool, done) = tauri::async_runtime::block_on(brain_turn(&url));
        perf::record("mock brain", "first token", first);
        perf::record("mock brain", "tool call complete", tool);
        perf::record("mock brain", "done", done);
    }
    decide_all(&url);
    // The tools run on a thread of their own (their window's thread too); the
    // table is printed when they finish or the budget is spent, whichever is first.
    #[cfg(windows)]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            tools_on_windows(started);
            let _ = tx.send(());
        });
        if rx.recv_timeout(BUDGET + Duration::from_secs(30)).is_err() {
            println!("speed bench: the tools hadn't finished within the budget; the table has what was timed");
        }
    }
    #[cfg(not(windows))]
    let _ = started;
    // How long after the last word a command is handed on (the end-pointing wait).
    let hangover = crate::okgroovy::wake::Vad::default().hangover;
    perf::record("voice", "end of speech → handed on", (hangover * crate::okgroovy::wake::FRAME * 1000 / crate::speech::SAMPLE_RATE as usize) as f64);
    let s: Vec<_> = perf::samples().into_iter().filter(|(f, _, _)| !f.starts_with("bench-")).collect();
    println!("\nGroovy speed bench (median and p95, ms; mock brain {} + {} ms)\n{}", MOCK_FIRST.as_millis(), MOCK_REST.as_millis(), perf::table(&s));
}
