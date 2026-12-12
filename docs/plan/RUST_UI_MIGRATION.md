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
