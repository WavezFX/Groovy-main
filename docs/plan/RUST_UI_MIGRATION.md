# Moving Groovy off WebView2: the plan (Rust UI, 11 Dec 2026)

**Owner's decision:** Groovy moves from WebView2 to native Rust, in stages, and stays shippable after each one. This file is the plan; stage 1 is built (branch `groovy-ai-rust-stage1`, Settings → Island → **Native island (preview)**, off by default). The prototype it grew from is `NATIVE_ISLAND.md`.

## 1. The stack: Win32 windows + Direct2D/DirectWrite + a small widget layer of our own

Chosen over iced + tiny-skia, on the evidence below. In one sentence: it is the only option that can live **inside today's groovy.exe next to Tauri** for stages 1–5, it typed every script and emoji, it has UI Automation through AccessKit already, and it adds 0.4 MB to the exe and no new crate family. What it costs: we hand-build widgets that iced gives for free (section 3).

### Measured (Windows CI, the same small floating-capsule chat in each spike)
`windows/native-spikes`, workflow "Native UI spikes", report only. Private working set summed over every process (as the spec's §8 counts Groovy).

| Spike | exe MB | idle MB at 30 s | processes | idle CPU | frame p95 | typed text came back whole |
|---|---|---|---|---|---|---|
| **Win32 + Direct2D + DirectWrite** | **0.43** | **8.7** | 1 | 0 % | 4.5 ms (5.1 on 0a7bb5e) | **yes** (Latin, Arabic, Hindi, emoji) |
| iced 0.14 + tiny-skia | 2.69 | **4.5** | 1 | 0 % | (counts updates, not frames) | **no: the emoji was lost** |
| iced 0.14 + wgpu | 5.27 | 15.8 (16.4 on 0a7bb5e) | 1 | 0 % | – | no (same emoji loss) |
| egui + wgpu | 7.58 | 19.5 | 1 | 0 % | max 2372 ms (wakes at idle) | no |
| egui + glow | 4.54 | crashed at start ("egui_glow requires opengl 2.0+") | | | | |
| WebView2 (wry + tao, today's) | 0.59 | 60.5 | 7 | 0.08 % | – | yes |

Runs: 0a7bb5e (the owner's table) and 48843318675 (this branch, with the new typing tests).

### Typing (new in the harness: `measure.ps1` types, sends and reads back each test)
| Spike | arrows | selection | select + delete | paste | IME ja | IME zh | emoji panel |
|---|---|---|---|---|---|---|---|
| Win32 + D2D | **no** (no caret movement built) | **no** | **no** | ok | n/t | n/t | n/t |
| iced + tiny-skia | ok | ok | ok | ok | n/t | n/t | n/t |
| iced + wgpu | ok | ok | ok | ok | n/t | n/t | n/t |
| egui + wgpu | ok | ok | ok | late (arrived in the next test) | n/t | n/t | n/t |
| WebView2 | ok | ok | ok | ok | n/t | n/t | n/t |

- **iced's typing now reports** (the harness fix): the focused `text_input` captured Escape, and `keyboard::listen` only sees uncaptured keys, so the spike was killed before it wrote its stats ("no stats"). It now listens with `event::listen_with` and writes its stats after every send.
- **iced drops emoji typed as a surrogate pair** (two `WM_CHAR`s, what SendInput's Unicode path and many IMEs send): "Hi Groovy 😀 …" arrived as "Hi Groovy  …" in both iced builds; Win32 + D2D and WebView2 kept it. A paste with 🎉 worked in iced (the clipboard path).
- **IME (n/t, not testable on the hosted runner):** the harness installs Microsoft IME (Japanese) and Microsoft Pinyin (`InstallLayoutOrTip` returned true), switches the window to each and types `nihongo` / `nihao` + Space + Enter. In **every** spike, WebView2 included (whose IME support is known good), the keys were swallowed by the IME and nothing was committed, so the runner's session can't drive a TSF IME. The verdict rests on the code: iced 0.14's `text_input` has input-method support (preedit + commit through winit's IME events); the Win32 path gets IMM32 by default (`WM_IME_CHAR` → `WM_CHAR`) and the spike places the composition window at the caret (`ImmSetCompositionWindow`). **The owner should check by hand** (he is learning Japanese and Chinese): the spike exes are in the workflow's artifacts; type 日本語 and 你好 with candidates, and Win+. for an emoji.
- **Emoji panel (Win+.):** never opened on the runner (no spike got anything, WebView2 included). Same manual check.
- **Accessibility:** upstream iced 0.14 has no AccessKit or UI Automation at all (its accessibility issue, iced-rs/iced#552, is open; only forks such as toddy-iced add a tree). The Win32 spike exposes its window, log, input and Send to UI Automation through AccessKit's Windows adapter (`accesskit_windows`, MIT/Apache-2.0), which works with any HWND.

### Why not iced, though it idles 4 MB lower
1. **It can't share the process during the migration.** iced runs winit's event loop, which owns the main thread; Tauri's tao already does. Until stage 6 the native UI and the web island must live side by side, so iced would need a second process (its own runtime, IPC for every setting and event, a second tray of state), which costs more than the 4 MB it saves. Win32 windows simply live on tao's thread: stage 1 is exactly that.
2. **The emoji loss** above, in the input path we can't patch without forking winit/iced.
3. **No accessibility** upstream; the Win32 path has it today.
4. **Floating capsules with per-capsule blur fit both the same way**, so they don't decide it: one window per island, Windows' accent blur cut to the union of the capsules' squircles with a window region (`glass::parts_region` already computes it for the web island; stage 1 cuts the pill the same way). Win32 gives direct control of when the region and the pixels change together; through winit that timing is the toolkit's.

The 4 MB difference is mostly Direct2D's and DirectWrite's own working set (d2d1, dwrite, the font cache), which loads only with text-heavy views: stage 1's pill draws with Groovy's own tiny rasteriser and GDI text, so it doesn't pay it at all.

## 2. What gets harder
- **Text editing** (stage 3): caret, selection, IME candidates, clipboard, undo, the emoji panel, accessibility. Plan: the system's RichEdit control (`MSFTEDIT_CLASS`, in every Windows) as the chat input, skinned to the capsule, which brings all of that; hand-build only if it can't be made to look right. The spike harness's typing tests become a CI step for it.
- **Layout and rich text:** Markdown, code blocks with highlighting, links, RTL (Arabic) mixed with LTR, long-list virtualisation. DirectWrite shapes and does bidi per run; paragraph layout, wrapping around images and selection across bubbles are ours.
- **Design iteration:** CSS changes become Rust. Every capsule, spring and easing (`motion.ts`, `capsules`) is re-expressed in Rust; screenshots on CI replace the browser preview.
- **Tests:** the DOM tests (`windows/tests/*.mjs`) can't run against native views. Each view's layout and hit testing becomes a pure Rust function with unit tests (as `draw::layout`/`draw::hit` now), plus CI screenshots per stage.
- **Two UIs at once** until stage 6: features must not drift. Strings stay in the shared i18n tables (Rust reads them with `i18n::t`); state stays in Rust (settings, tasks, island_sleep's queue), never in either UI alone.
- **Windows quirks:** DWM blur on layered windows (fine on Windows 10 and 11, laggy acrylic while dragging on some 11 builds), per-monitor DPI, the hosted runner being Windows Server.

## 3. How much is hand-built
| Needed | Win32 + D2D (ours) | iced |
|---|---|---|
| Capsule glass, squircles, rims, glow | ours (draw.rs now; D2D paths later) | style closures |
| Text labels (all scripts, colour emoji) | DirectWrite layout | built in (cosmic-text) |
| Buttons, toggles, segmented, sliders, tooltips | ours, ~150 lines each | built in, restyled |
| Scrolling lists with inertia, virtualised chat | ours | `scrollable` (no virtualisation) |
| Text input | RichEdit control | `text_input` (emoji bug) |
| Menus, tray | native Win32 (already) | not in iced |
| Animation (springs, morphs) | ours (life.rs style: from time, no per-frame state) | `animation` module + subscriptions |
| Accessibility | AccessKit, a node per widget | none upstream |

Roughly 4–6 thousand lines of widget layer over stages 2–5, against 1.5–2.5 thousand lines of glue and restyling with iced, plus the process split iced would need.

## 4. Stages (each one ships)
Today's numbers (Windows CI): idle 18.6 MB with the island asleep (WebView2 suspended), the web island awake about 115 MB, cloud call 128.6 MB (gate 135), peak 299.6 MB (gate 300), Settings open about 190 MB. Expected numbers are estimates until CI measures them; the stage-1 row is measured (section 5).

| Stage | What becomes native | Rough size | Expected RAM after it | Tests that move | Main risks |
|---|---|---|---|---|---|
| **1** (built) | Folded pill, its face and minis, notices on it; the web island only while opened | 1.6 k lines Rust (draw, life, tasks, win, handoff) | **idle: groovy.exe alone, no WebView2 process at all** (section 5); opening costs today's ~115 MB until it sleeps | minis scheduling (`minilife.test.mjs` → `life.rs`), pill geometry/hit test (`pill.test`-style → `draw.rs`), the handoff (`mod.rs`), hook routing (`island_sleep`) | blur on a layered window; hover-open now waits for a WebView2 cold start (~1 s) |
| 2 | Home tiles and cards (Spotify, Mail, Reminders, This PC, the agent card, tooltips) | 4–6 k | a glance at the island ~20–30 MB instead of ~115 (D2D + DirectWrite + WIC load on open, unload on fold) | tile layout and island-screens screenshots | artwork decoding (WIC), animation polish |
| 3 | Chat: input (RichEdit), Markdown, code blocks, streaming, the model picker | 6–8 k | chat open ~30–40 MB; typing harness becomes a CI step | chat rendering tests, frame-time test | IME and emoji (manual checks), RTL, long chats |
| 4 | Calls, the live strip, approvals (Allow / Not now), screen-look ask | 3 k | cloud call ~45–60 MB (today 128.6; the island's renderer ~75 MB goes) | peak and call tests (`peak-test.ps1`) | voice bands at 30 fps must stay cheap |
| 5 | Settings pages, one at a time (each page native, the rest still web) | 10–15 k | Settings open ~30–40 MB (today ~190) | settings-keys, every page's screenshot | 40-odd pages; parity of every control |
| 6 | Remove WebView2, wry and the bundled front-end; maybe Tauri itself (tray, single instance, updater, deep links in Win32 or small MIT crates) | −(front-end + wry + webview2-com) | idle ~10–12 MB, peak well under 150 (S1–S3 met) | smoke test without WebView2 | updater and installer paths; Linux build (GTK) needs its own plan |

Gates never change; each stage's numbers are report-only CI steps until they are met, then the owner decides.

## 5. Stage 1 as built
- **Setting:** Settings → Island → **Native island (preview)** (`nativeIsland`, off by default, read at start; `--native-island` turns it on for one run). Strings in all ten languages.
- **The pill:** the capsule look's Pill shape (squircle, corners 28 / 17, 62 × 34 alone, 112 × 34 with minis, 6 px under the edge), drawn by `native_island/draw.rs`; **glass** is Windows' blur (`glass::native_blur`, the same accent policy as the web island, off for Solid, transparency off or battery saver) cut to the squircle with a window region; without it, an 88 % dark glass and an invisible band take the mouse.
- **Groovy's face** in the current look's colours (`bodyTop`/`bodyBottom`, ink eyes, the look's glow), blinking and glancing; **the minis** (task minis from the agents' hook events, then the three look minis, at most three) **alive by `MINIS_ALIVE.md`'s rules**: one timer for all, bursts of 24 fps frames (glances, blinks, hops, the look's element), staggered turns at least 0.42 s apart, each state's manner and pace; **paused with no timer at all** when the web island is open, the pill is hidden away, "Let them look around" is off, Windows' animations are off, or a game / full-screen app / battery saver (checked again every 30 s).
- **Notices** grow the pill to 300 px with a dot in their tint and the text; they also wait for the web island.
- **Mouse:** hover (Groovy notices: a blink and a glance), click or a mini opens the island, "open on hover" opens it after 280 ms; **drag** (5 px threshold, snapping to edges, corners and the top centre, Alt for free, per-monitor position saved, the same `pill_place.rs`), double-click home, right-click → the island's menu (Open, Settings, Wardrobe, Coding Studio, Move to top centre, Hide for 1 hour, Hide until I call Groovy).
- **The handoff** (`native_island::step`): opening builds the web island once; the pill stays until the page has drawn (no blink), then steps aside; when the web island folds and sleeps it is destroyed and the pill comes back. An agent's hook opens it only to ask (a permission request or a question); its other events move the task mini and wait (the newest 512).
- **Zero frames at rest:** no timer runs between turns; no allocation per frame beyond the scene's small mini list.
- **Measured** (Windows CI, build 48847251074, report-only steps; private working set of all of Groovy's processes):

| | MB | processes | CPU % of the machine |
|---|---|---|---|
| Web island, idle at 30 s (default settings) | 120.2 | 8 | 0.1 |
| **Native pill, idle at 30 s** (default settings) | **3.7** | **1** | **0** |
| **Native pill with three look minis alive, 30 s** | **3.7** | 1 | **0.039** (30 s, turns included) |
| the same at 120 s (no growth at rest) | **2.8** | 1 | |

  **Build 48859120515 (region fix):** web island 132.6 MB / 8 processes vs native pill 3.7 MB / 1 process (CPU 0.05 %); with three minis alive 3.7 MB at 30 s, **2.7 MB at 120 s, CPU 0.013 %**. The squircle region now cuts the pill (`ci-native-pill-notice.png`: the start-up notice on it). A click opened the web island 1 s later and the pill stepped aside (`ci-opened-from-pill.png`; 127.7 MB open). **Not yet seen:** the swap back. The web island folded (40.3 MB) but hadn't asked to sleep within the test's 90 s, so it was never destroyed (`ci-folded-web-pill-not-yet-swapped.png`). Next: check the sleep request's timing in native mode, then close sooner after folding.

  In the first run the pill's blur filled the window's whole rectangle (a layered window's region doesn't cut Windows' blur), so the window is now a DWM-composited popup cut by the region, the way the web island's is; the screenshots and the open-and-back numbers come from the next build (`docs/ui/rust-stage1/`). `local-render-2x.png` there is draw.rs's own output at 200 % (Linux, a stand-in desktop).

## 6. Stage 1 finished, stage 2 begun (12 Dec 2026)
- **Swap back:** the folded web island hands back to the pill 1.5 s after folding (`FOLD_GRACE_MS`, sleep.ts) and is destroyed (~0 MB); CI's native step measures the pill 10 s after.
- **Peak:** a helper that is busy when the other asks for its pages releases them right after its job (speech/helper.rs `pending`); build 48964166198 peak 211.1 MB.
- **Stage 2, the native home** (`native_island/home/`): `model.rs` (home.ts and parseTiles, with home.test.mjs's tests), `face.rs` (each tile's face from Rust facts), `layout.rs` (geometry and hit test, RTL), `paint.rs` (capsules, Up next, tiles, dots, tooltip; text through a trait), `a11y.rs` (AccessKit tree), `win.rs` (Windows window, GDI text, region + blur, AccessKit adapter), `facts.rs` (Spotify, mail, agents, the PC's load, every 5 s only while open). **Text:** GDI, not DirectWrite, for now: the home needs no colour emoji, it keeps D2D/DWrite out of the working set, and paint.rs renders on Linux for tests and local looks; DirectWrite comes with the chat (stage 3) behind the same `Text` trait. Not native yet: the grown cards (they open the web island's card), Discord/Instagram/creative/reminders/clipboard facts.

## 7. Stage 2 finished, stage 3 built (21–24 Dec 2026)
- **Stage 2 fixes** (build 50815121268, 8e2e36a): Groovy ended when the folded web island was destroyed (it was the last webview window, so Tauri exited: the "0 MB, not visible" reading); the exit is now prevented while the native island runs (an explicit Quit still ends it). Measured after the fix: the pill is back, **10.2 MB, 1 process**. Discord, Instagram and Creative tiles show their live faces from Rust (`home/face.rs`), the creative scan at most every 20 s; a grown card and its buttons are in the AccessKit tree (UI Automation listed "Open | Close"). Native home 9.3 MB, card grown 9.5 MB, pill 4.2 / 2.9 MB (CPU 0.026 %). Unused code removed (`rounded_rim`, `marks::bounds`, test-only `Clock` helpers).
- **Hand-back delay:** not Rust's back-off: the folded web island's page kept itself up while a notice showed (its own start-up notice, 30 s), retrying at 1.5, 3, 6, 10, 10 s. With the native pill standing in, a notice no longer holds it (the pill shows notices), and whatever does is logged once (`island: the folded web island is kept (…)`). A notice the pill showed in full also leaves island_sleep's queue.
- **Stage 3, the native chat** (`native_island/chat/`): the home's Ask opens it (the web island's chat stays the fallback). `markdown.rs` (views/markdown.ts and its tests), `model.rs` (the conversation, Stop, errors, a tool's question and Y / N; core/providers.ts and its tests), `layout.rs` (capsules, text, buttons, links, sideways-scrolling code blocks, the region, the screen reader's names; RTL mirrored; tested with a stand-in measure), `paint.rs` (the capsules on the canvas), `win.rs` (the window; **text by DirectWrite** through a Direct2D DC render target, colour emoji; **the field is the system RichEdit**: IME, emoji panel, paste, selection, undo; Enter sends, Shift+Enter a new line, Esc closes the picker then the chat, Y / N answer a question when the field is empty). It calls the same `chat_turn` as the web chat (lib.rs; the switcher, brains and tools) and shows the same `chat-delta` stream. Direct2D, DirectWrite and Msftedit.dll load on open and unload on close; no timer at rest. CI (`native-island-test.ps1`): shots of the empty chat, a turn, every state at once (the ci build's `GROOVY_CHAT_DEMO=demo`) and the picker; native chat MB beside the web chat's (`=web`), report only.
- **Measured, build 51488927101 (f6871eb):** the folded web island hands back to the pill in **3.5 s** (was 32.3); pill again 10.9 MB, 1 process. **Native chat open 14.1 MB, 1 process, CPU 0.039 % at rest; after one turn 14.3 MB; with every state 14.0 MB; web chat open 129.6 MB, 8 processes.** Typed text and Enter went through the RichEdit field to the real chat turn (its error capsule, `5-chat-reply.png`); `6-chat-states.png` shows yours in the accent, the tool's question with Deny N / Always allow / Allow once Y, the error with Fix in Settings, his face by the streaming answer and its caret. Fixed after it: the field's background matched the bar's glass; the CI now shoots the picker from the idle chat (it doesn't open while he answers, as on the web) and scrolls the states shot up to the Markdown answer and its code block. The run went red only on `minis.test.mjs`, a random count that crossed its line about 1 run in 8; the minis' clock now reads `Math.random` at each turn, and the test fixes the sequence. Shots: `docs/ui/rust-stage3/`.
- **Build 51500436897 (fb8e531): green.** Hand-back 3.5 s; native chat 14.1 MB open (CPU 0.039 %), 14.5 after a turn, 13.8 with every state; web chat 129.8 MB, 8 processes; peak PASS. `ci-chat-markdown-code.png`: bold, italic, a numbered and a bullet list, inline code, an accent link, the code block with its header, Copy and its cut-off long line, Arabic and an emoji in your message. `ci-chat-picker.png`: the chips and a wrapped reason, whose Open Settings overlapped it; fixed after (the button goes under the whole reason, tested).

## 8. Stage 4 begun: calls and dictation (24 Dec 2026)
- **Merged** groovy-ai-phase2 (clean-up, call fixes, the speech-helper release fix): phase2's listen → release → speak (`release_with` / `finish_with`) replaces this branch's earlier `pending` flag; the minis test keeps the clean-up's ordered `spread` and its file-wide seed; "Not playing" is back in all ten languages (the native home card uses it).
- **Native call** (`native_island/call/`): the native chat's phone starts it. `voice.rs` (pure, tested on Linux): call-state.ts (states, barge-in, level meter), vad.ts (`EnergyVad`), the controller's turn (`Listener`: waits up to 30 s, 0.35 s pre-roll, cut at 1.6 s of silence or 15 s), sentences.ts and speak.ts (what is read aloud, sentence by sentence while the answer streams), stages.ts (the bar's words, `brain_name`), wake.ts's end phrases ("okay bye" hangs up). `engine.rs` (Windows): the microphone through `speech::audio` (as callmic.rs gives the page), `voice_call_active`, `voice_transcribe` (cloud speech first on a call, as on the web), `voice_basic` (music, the time… without the AI), `chat_turn` spoken with its `chat-delta` stream, `tts_say` per sentence, Stop talking (`tts_stop`, also by talking over him when "interrupt" is on), Mute, End, the call summary. A worker thread and the microphone exist only during the call; the bar redraws on a change, the level (≤ 15/s) and the clock's second.
- **The look** (the web fixes, `docs/ui/capsules/call/`): on a call its pill ("Talking with Groovy 0:01", green dot and rim) takes the model chip's place in the top bar; the call bar is a glass capsule floating above the field with the bands, what the call is doing or "Heard “…” · Thinking (Gemini)…" (the only transcript; the field stays an ordinary field), the failed stage's fix, Stop talking while he speaks, Mute, End in red; the messages scroll under it (room added at the end), no dark panel. Arabic mirrors it; the bands stand still with Windows' animations off; every button has its name in the AccessKit tree. Clicking away keeps the chat open on a call (Esc or Close hang up).
- **Dictation:** the bar's microphone listens for one thing said (6 s to start) and puts the words in the RichEdit field to edit and send.
- **Still web:** instant voice (OpenAI Realtime over WebRTC, Gemini Live) and LiveKit: the phone opens the web island with its call (`voice-call-start` kept for the wake). When none of Groovy's own voices can speak, the web call falls back to Windows' speechSynthesis; the native call stays silent and logs it.
- **CI** (`native-island-test.ps1`, report only): `7-call.png` (GROOVY_CHAT_DEMO=call: the web fix's state), `7-call-live.png` (the phone pressed: a real native call; the runner has no microphone, so the bar may say so), `7-dictate.png`, `7-web-call.png`; rows "native call, live" and "web call, for comparison".
- **Left for stage 4:** approvals outside the chat (an agent's PermissionRequest still opens the web island; the one-card rule, ack and 110 s timeout live in hooks.ts), notices with their buttons (the pill shows their text; the button still waits for the web island), the drop panel.
- **Build 51514251636 (f71c041):** compiled and ran; **native call 13.8 MB, 1 process, vs the web call 81.1 MB, 8 processes** (report only); cloud call gate 77.1 MB (PASS, gate 135), peak 203.9 MB (PASS, gate 300). Red only on the peak test's "two looks at the screen in call 2" refused "during Game Mode" (the runner looked full-screen for a moment, the known flake of build 46945867162; the look code is untouched). Shots `docs/ui/rust-stage4/`: `ci-call.png` (pill in the top bar, the transcript only in the call bar, messages above it), `ci-call-live-no-mic.png` (the phone pressed on the runner, which has no microphone: the bar says so, Mute and End stay). Fixed after it: the call's start and end lines go to the main log (the CI waited for them there), and the pill's name is in the screen reader's tree once, not twice.
- **Build 51558332089 (06b2cdf): green.** Native call 13.8 MB, 1 process (started, ended and a dictation all seen in the log) vs the web call 83 MB, 8 processes; peak 187.4 MB (gate 300), cloud call gate PASS (135).
