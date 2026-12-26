# How fast Groovy does what it's asked

The owner's brief (25 Dec 2026): how fast Groovy searches, types, acts on what it hears and does whatever it's asked, end to end. Every change here is measured. The permission and approval rules are unchanged: a fast-path request still goes through `tools::handle`, so anything set to "Ask first" still asks.

## How it is measured
- **In the app:** `perf.rs`. Each request is a trace of named stages, in ms from its start, written to `groovy.log` as one line, for example `perf: voice endpoint 750 ms, transcript 1012 ms, intent 1013 ms, action 1013 ms, done 1020 ms`, or `perf: typed intent 0 ms, done 3 ms`. Every tool run adds its own line (`perf: tool web_search 2 ms`). Only the names of the flow and its stages and their times are written, never what was said, typed, searched or opened.
  - Voice: from the end of speech (the stretch's last word) → `endpoint` (the stretch handed on) → `transcript` → `intent` (decided on this PC, or the brain's first turn back) → `action` (first tool started) → `done` (answer ready to say). Also `wake→listening`.
  - Typed: from the request → `intent` (a fast path matched) or `to brain` → `first token` → `done`.
- **On CI:** the report-only step "Speed bench, median and p95 per stage" runs `speed_bench.rs` on Windows after the Rust tests (same build, nothing compiled again). It times ten fixed commands through the app's own code; where no real brain can be asked, a **mock brain** on the runner answers in Claude's streamed shape (first token after 250 ms, the rest 150 ms later), so the brain's own time is fixed and only Groovy's share changes. Tools are timed on the runner. Typing is timed until every character has arrived in a text box of the bench's own, and opening an app until its window is there. Each A/B row runs the old way and the new way one after the other in the same run.

## Before and after (Windows CI, median / p95 ms)
Before: build 51802758475 (a8c2b73, only the measuring added). After: build 51873301851 (73eec08). Rows marked A/B ran the old way and the new way one after the other in the after build.

| Stage | Before | After | Item |
|---|---|---|---|
| Typed request → intent, p95 over the ten commands | 401.7 (3 of 10 waited for a brain) | 0.0 (0 of 10) | 1 |
| Typed "what time is it" / "what's the date" / "set a timer" → intent | ≈ 401 (a brain's turn, mock 250 + 150 ms) | 0.3 (fast path) | 1 |
| Voice request → intent, the ten commands | 0.0 (0 of 10 to a brain) | 0.0 | already fast |
| Fast path decision, voice / typed | 0.1 / 0.4 | 0.0 / 0.3 | — |
| Browser list before the first search or address | 2005.1 | 0.5 | 2 |
| Web search / open URL, the call | 1.9 / 1.3 | 0.2 / 0.0 | 3 |
| Open app until its window (A/B: explorer.exe → the Shell) | 216.2, p95 640.4 | 66.8, p95 454.5 | 3 |
| Type 17 chars until all in the box (A/B) | 8.8, p95 35.1 | 8.5, p95 9.6 | 4 |
| Type 1,800 chars until all in the box (A/B: SendInput → paste) | 889.2 | 43.1 | 4 |
| Voice turn with a brain: pills asked first | up to 5,000 with the web island asleep | 0 unless it is awake | 5 |
| Voice: end of recording → words ready, "Hey Groovy, what time is it?" (peak test, real Parakeet) | 980 / 1268 (two runs) | 704 / 1038, same words | 6 |
| End of speech → turn over | 750 (1,110 for a short stretch) | unchanged | — |
| File search / click (find by name) | 18.5 / 0.1 | 2.6 / 44.2 (same code; runner noise) | — |
| Mock brain: first token / tool call complete | 251.3 / 401.3 | 251.2 / 401.3 (the brain's own time) | — |

## What changed
1. **The typed chat's own fast path.** The voice path already did music, volume, the time, the date and timers with no brain (`okgroovy/basic.rs`); the typed chat did only `tools.rs` and music, so "what time is it", "what's the date" and "set a timer for 5 minutes" waited for a brain's whole turn. `chat::local_basic` now answers them on this PC (timers through `tools::handle`, so their permission still applies). Anything not recognised still goes to the brain.
2. **The first search no longer waits for PowerShell.** The browser list (found once a run) started `powershell.exe Get-StartApps` to find DuckDuckGo's Store app: 2.0 s before the first search or address opened. It now runs only when DuckDuckGo's package folder exists, and the list is found on a thread of its own when the browser setting is read at start.
3. **Apps and addresses open through the Shell at once.** Opening an app started a second `explorer.exe`, which hands the shortcut to the running one; an address started `rundll32.exe`. Both now go to `ShellExecuteExW` in this process on a short thread, so the caller goes on at once; the old way runs only if the Shell refuses. The Start menu's app list is kept for a minute instead of walked on every "open X".
4. **Long text is pasted.** Text was already sent in one `SendInput` batch with Unicode characters (no keyboard layout or IME in the way, no per-character sleeps), but the app in front takes each character as its own message. From 200 characters, `pc::type_text` pastes through the clipboard (kept out of the clipboard history) and puts back what the clipboard held right after; if the paste can't be sent, the text is typed as before. Discord drafts use the same path.
5. **A voice turn doesn't wake a WebView2.** Every brain turn of « Hey Groovy » first asked the web island for its pills: with the web island asleep (always, with the native island) that woke a whole WebView2 and held the turn until it answered, up to 5 s. Now the list is asked for only when the web island is awake; otherwise the brain is told to call the pills tool when it needs them.
6. **Words transcribed ahead.** After 450 ms of silence the VAD hands out the stretch so far (`wake::Vad::take_early`); « Hey Groovy » transcribes it on a thread while the 750 ms rule (1,110 ms for a short stretch) still decides that the turn is over, so nobody is cut off sooner. If speech goes on the copy is dropped and the next pause makes a new one; it is used only when the stretch ends with silence after it (`ended_as_early`). Only what a command would transcribe anyway (after the spotter hears the wake phrase in the copy, or while a command or follow-up is awaited) and only on this PC: a cloud engine would be sent the audio twice. Measured in the peak test with the real VAD over the test recording and real Parakeet: 230–276 ms sooner, the same words.

## Looked at and left
- **End of speech (750 ms after the last word; 1,110 ms for a short stretch).** Kept: tuned in round 4B against cut-offs (`windows/scripts/vad-bench.py`: 6 of 20 cut early at 750 ms, more when shorter). The engines take a whole stretch, not streaming partials; item 6 gets the transcription done during the wait instead.
- **Prewarming the brain's connection when the typed chat opens.** Not done (the native chat is the Rust UI work's): it would go where `native_island/chat` opens the chat input, as `resources::state::fire(app, Event::Wake)`, which already opens the cloud connections (`net::warm`) for « Hey Groovy ».
- **Keeping the speech model warm.** Already: Parakeet stays loaded while used and is freed after the idle setting (`resources/idle.rs`), the spotter loads it as soon as it hears the wake word, and the cloud connections are opened then too (`net::warm`). Nothing added, so the RAM numbers are unchanged.
- **Connection reuse.** Already one shared `reqwest` client per timeout with a 60 s idle pool (`net.rs`); the mock brain's first token is its own 250 ms plus about 1 ms.
- **Streaming and parallel tool calls, a shorter prompt.** A voice turn's tool call is the answer's last block, so acting on it at its block's end instead of the message's end saves only the final events (under 1 ms on the mock brain). Running a turn's tools at once would change the order of things that touch the screen (open, then type), so they stay in order. The voice prompt's rules about outside text and email are safety rules and stay.
- **Animations.** No action waits for one: the island's state goes to the page as an event, and the action runs without waiting for it to be drawn.

## The peak test's "can't see your screen during Game Mode"
Failed in builds 51802758475 (call 2) and 51862653533 (call 1), passed in 51873301851. **Groovy did not look**: the refusal is `screen/gate.rs` working (Game Mode always refuses a look). What was wrong is that Game Mode was on at all on the runner, where nothing runs full screen. Game Mode trusts `SHQueryUserNotificationState`, and Windows answers "busy" (QUNS_BUSY) for any window that covers a monitor, not only the window in front. Groovy's own layer for marks (`screen/draw_win.rs`) is an always-on-top window over the whole area looked at and stays 6 s (60 s when kept); each call's looks draw marks; the next look within that time found Groovy in its own Game Mode. Which call failed depended on the 5 s Game Mode poll landing while the layer was up. (The peak test didn't print Game Mode's log lines then, so this is from the code and the timing; its log filter now includes them, with Windows' state and whose window is in front.)

**Fix** (`platform::fullscreen_busy`): Direct3D full screen and presentation mode count as before; "busy" counts only when the window in front fills its monitor and isn't Groovy's. A real full-screen or borderless game still fills the screen in front, so it still puts Groovy in Game Mode and still blocks every look; the check in the test is unchanged. When Windows says "busy" and it isn't counted, the log says so and why (`game mode: Windows says busy, not counted (state 2, in front: …, fills its screen: false)`).

## RAM
| | Before (51802758475) | After (51873301851) | Gate |
|---|---|---|---|
| Idle total | 18.1 / 21.3 MB | 18.5 / 21.3 MB | 125 |
| Cloud call | 71.4 MB | 66.6 MB | 135 |
| Peak (Groovy's meter / Windows' counters) | 198.5 / 202.1 MB | 228.5 / 219.1 MB | 300 |

The after build also holds the Rust UI branch's newer work (merged), so the differences are not all this branch's. Transcribing ahead runs in the speech helper that is already loaded for the command (no second model).
