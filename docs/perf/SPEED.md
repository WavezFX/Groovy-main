# How fast Groovy does what it's asked

The owner's brief (25 Dec 2026): how fast Groovy searches, types, acts on what it hears and does whatever it's asked, end to end. Every change here is measured. The permission and approval rules are unchanged: a fast-path request still goes through `tools::handle`, so anything set to "Ask first" still asks.

## How it is measured
- **In the app:** `perf.rs`. Each request is a trace of named stages, in ms from its start, written to `groovy.log` as one line, for example `perf: voice endpoint 750 ms, transcript 1012 ms, intent 1013 ms, action 1013 ms, done 1020 ms`, or `perf: typed intent 0 ms, done 3 ms`. Every tool run adds its own line (`perf: tool web_search 2 ms`). Only the names of the flow and its stages and their times are written, never what was said, typed, searched or opened.
  - Voice: from the end of speech (the stretch's last word) → `endpoint` (the stretch handed on) → `transcript` → `intent` (decided on this PC, or the brain's first turn back) → `action` (first tool started) → `done` (answer ready to say). Also `wake→listening`.
  - Typed: from the request → `intent` (a fast path matched) or `to brain` → `first token` → `done`.
- **On CI:** the report-only step "Speed bench, median and p95 per stage" runs `speed_bench.rs` on Windows after the Rust tests (same build, nothing compiled again). It times ten fixed commands through the app's own code; where no real brain can be asked, a **mock brain** on the runner answers in Claude's streamed shape (first token after 250 ms, the rest 150 ms later), so the brain's own time is fixed and only Groovy's share changes. Tools are timed on the runner. Typing is timed until every character has arrived in a text box of the bench's own, and opening an app until its window is there. Each A/B row runs the old way and the new way one after the other in the same run.

## Before and after (Windows CI, median / p95 ms)
Before: build 51802758475 (a8c2b73, only the measuring added). After: the decide rows are from the same bench on Linux (the code is the same; the mock brain is the same); **the Windows tool rows after the changes are not measured yet**: build 51814154133 was cancelled at the job's 90-minute limit and build 51862653533's bench step hit its 8-minute limit, most likely because the bench's own text box went into its system menu's modal loop (an Alt press it sent to bring itself to the front; the box now has no system menu, gets F24 instead, and the tools run on a watched thread; not yet built). The next `[build]` run's step prints the after column.

| Stage | Before | After | What changed |
|---|---|---|---|
| Typed request, intent, p95 over the ten commands | 401.7 (3 of 10 waited for a brain) | 0.0 (0 of 10) | 1 |
| Typed "what time is it" / "what's the date" / "set a timer", to intent | ≈ 401 (a brain's turn; 250 + 150 ms mock) | ≈ 0.4 (fast path) | 1 |
| Voice request, intent, the ten commands | 0.0 (0 of 10 to a brain) | 0.0 | already fast |
| Fast path decision (voice / typed) | 0.1 / 0.4, p95 0.7 / 0.6 | 0.0 / 0.4, p95 0.5 / 0.5 | — |
| Browser list before the first search or address | 2005 | not built yet (no PowerShell unless DuckDuckGo's package is there) | 2 |
| Web search / open URL, the call | 1.9 / 1.3 | not built yet (now a thread, at once) | 3 |
| Open app, the call | 9.1, p95 236.8 | not built yet; the A/B row times until Notepad's window, explorer.exe vs the Shell | 3 |
| Type 17 / 1800 chars, the call only | 0.3 / 17.3 | not built yet; the A/B rows time until every character is in the box | 4 |
| File search | 18.5, p95 81.2 | unchanged code | — |
| Click (find by name) | 0.1 | unchanged code | — |
| Voice turn with a brain, the pills asked first | up to 5,000 with the web island asleep (its 5 s wait) | 0 asked unless the web island is awake | 5 |
| End of speech → handed on | 750 | 750 (kept: see below) | — |
| Mock brain: first token / tool call complete | 251.3 / 401.3 | same (the brain's own time) | — |

## What changed
1. **The typed chat's own fast path.** The voice path already did music, volume, the time, the date and timers with no brain (`okgroovy/basic.rs`); the typed chat did only `tools.rs` and music, so "what time is it", "what's the date" and "set a timer for 5 minutes" waited for a brain's whole turn. `chat::local_basic` now answers them on this PC (timers through `tools::handle`, so their permission still applies). Anything not recognised still goes to the brain.
2. **The first search no longer waits for PowerShell.** The browser list (found once a run) started `powershell.exe Get-StartApps` to find DuckDuckGo's Store app: 2.0 s before the first search or address opened. It now runs only when DuckDuckGo's package folder exists, and the list is found on a thread of its own when the browser setting is read at start.
3. **Apps and addresses open through the Shell at once.** Opening an app started a second `explorer.exe`, which hands the shortcut to the running one; an address started `rundll32.exe`. Both now go to `ShellExecuteExW` in this process on a short thread, so the caller goes on at once; the old way runs only if the Shell refuses. The Start menu's app list is kept for a minute instead of walked on every "open X".
4. **Long text is pasted.** Text was already sent in one `SendInput` batch with Unicode characters (no keyboard layout or IME in the way, no per-character sleeps), but the app in front takes each character as its own message. From 200 characters, `pc::type_text` pastes through the clipboard (kept out of the clipboard history) and puts back what the clipboard held right after; if the paste can't be sent, the text is typed as before. Discord drafts use the same path.
5. **A voice turn doesn't wake a WebView2.** Every brain turn of « Hey Groovy » first asked the web island for its pills: with the web island asleep (always, with the native island) that woke a whole WebView2 and held the turn until it answered, up to 5 s. Now the list is asked for only when the web island is awake; otherwise the brain is told to call the pills tool when it needs them.

## Looked at and left
- **End of speech (750 ms after the last word; 1,110 ms for a short stretch).** Tuned in round 4B against cut-offs (`windows/scripts/vad-bench.py`: 6 of 20 cut early at 750 ms, more when shorter), so shortening it would cut people off. Groovy's engines (Parakeet, Whisper) take a whole stretch, not streaming partials, so there is no partial to act on early. The next step would be a speculative transcript at ~450 ms of silence, thrown away if speech goes on: it saves the transcription time, not the wait, and needs the voice files the Rust UI work is changing now.
- **Keeping the speech model warm.** Already: Parakeet stays loaded while used and is freed after the idle setting (`resources/idle.rs`), the spotter loads it as soon as it hears the wake word, and the cloud connections are opened then too (`net::warm`). Nothing added, so the RAM numbers are unchanged.
- **Connection reuse.** Already one shared `reqwest` client per timeout with a 60 s idle pool (`net.rs`); the mock brain's first token is its own 250 ms plus about 1 ms.
- **Streaming and parallel tool calls, a shorter prompt.** A voice turn's tool call is the answer's last block, so acting on it at its block's end instead of the message's end saves only the final events (under 1 ms on the mock brain). Running a turn's tools at once would change the order of things that touch the screen (open, then type), so they stay in order. The voice prompt's rules about outside text and email are safety rules and stay.
- **Animations.** No action waits for one: the island's state goes to the page as an event, and the action runs without waiting for it to be drawn.

## RAM
Idle, peak and cloud-call numbers come from the same builds' own steps; nothing loaded at idle was added (the samples kept for the log are at most 512 small entries).
| | Before (51802758475) | After (51862653533) | Gate |
|---|---|---|---|
| Idle total | 18.1 / 21.3 MB | 16.3 / 21.8 MB | 125 |
| Cloud call | 71.4 MB | 47.4 MB | 135 |
| Peak (Groovy's meter / Windows' counters) | 198.5 / 202.1 MB | 214.2 / 213.8 MB | 300 |

The after build also holds the Rust UI branch's newer work (merged), so the differences are not all this branch's. Both builds' peak step failed the same check, "two looks at the screen in call N: I can't see your screen during Game Mode", in the baseline too, which changed nothing but logging: the runner reported a full-screen app at that moment; not caused by this work.
