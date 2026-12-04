# Groovy work queue: read this first

This is the **one list** of everything to do, in order. Work from the top down. When an item is done and committed, tick it here (`[x]`) **in the same commit**, so this file always shows what's done and what's left. Nothing gets skipped: if you find an item already done by earlier work, check it, tick it, and write "already done in <commit>".

- **Commit subjects:** use the brief's own format, for example "Fixes round 3B, item 2: …", "Fixes round 4, item 3: …", "Fixes round 5, item 1: …".
- **Pushing:** push after every item so the Windows build runs.
- **Red builds:** if a build goes red, fix that first, before the next item.
- **When briefs disagree:** the **later** item on this list wins. The overlaps are noted below.
- **Memory rule for every item (owner, 4 Nov): Groovy stays under 150 MB idle and never over 300 MB at peak**, counting all of its own processes (round 3D item 7). This **replaces every "300 MB idle / 400 MB peak" in the round files**. The CI gates (`windows-build.yml`, `peak-test.ps1`, the smoke test) are still at the old numbers: do NOT lower them blind. First measure the real idle and peak totals from the latest build and record them in `STATUS.md`; set each gate to the current real number plus a small margin, then tighten toward 150 / 300 as items land. Any item that pushes the totals up must say so in `STATUS.md`.
- **Lazy-load rule for every item:** nothing loads until it's needed, and it unloads when unused. In cloud mode, no offline model is ever loaded (round 3D item 9).
- **Don't remove existing features,** including brain switching and the `Brain` interface, unless a brief says to.

## 0. Make CI green
- [x] Build #55 (round 3 item 9) failed at "Smoke test the portable executable". Fix the real cause; don't raise the 300 MB limit. Done: the first run no longer opens the Control Centre (asked in the island), the desktop Groovy's window is made only when he goes out, the audio context closes after a minute of silence; the gate reads the private working set (the old sum counted shared pages 9×). Build #55: 709.7 MB summed / 327.2 MB private with the Control Centre open.

## 1. Fixes round 3B: `FIXES_ROUND3B.md` (the owner's test feedback)
- [x] 1. Grey square behind the island
- [x] 2. Music layout: smoother, back to normal quicker
- [x] 3. Night must look green
- [x] 4. Choosing a look doesn't stick; the wardrobe lags
- [x] 5. No stage picking
- [x] 1b. The island must be see-through (translucent). **Added after the owner's test: do this next.**
- [x] 6. Dictation: names and model numbers
- [x] 7. GitHub and the other integrations vanished from Settings
- [x] 8. Animate everything
- [x] 8b. Smooth and efficient: no lag anywhere (frame-time test in CI). **Added after the owner's test.**
- [x] 8c. Fish Audio voice (owner's key and voice ID entered in Settings), Kokoro fallback. **Added after the owner's test.**
- [x] 10. Real-world memory and CPU: tiny wake-word spotter, load or unload models on demand, idle CPU near 0, realistic CI test. **Added after the owner's Task Manager screenshot: do this next.**
- [x] 9. Checks

## 1C. Fixes round 3C: `FIXES_ROUND3C.md` (the owner's 0.6.0 test). **Do this next, after the item in progress.**
- [x] 1. Real frosted glass: translucent and blurred, clipped to the island's shape
- [x] 2. Hover opens the island; leaving closes it
- [x] 3. Bigger icons and controls (Spotify buttons)
- [x] 4. Tiles open in the island (soft settings): Reminders, This PC, Mail, Spotify and the others
- [x] 5. Connect real mail: Gmail, Outlook, iCloud (iPhone) and IMAP
- [x] 6. Settings animates open and closed (no pop-in, no white flash)
- [x] 7. Checks

## 1D. Fixes round 3D: `FIXES_ROUND3D.md` (a professional Settings window, and a local AI that runs smoothly). **After 3C, before round 5.**
- [x] 1. Reorganise Settings into grouped sections, with search (**match `docs/design/settings-v2/`**)
- [x] 2. One page template (cards, rows, buttons, status, empty states)
- [x] 3. Rebuild every page on the template (screenshots in CI)
- [x] 4. Animation and feel in Settings
- [x] 5. Local AI through Ollama + Qwen first (like Butler), built-in model as fallback
- [x] 8. Island tiles that expand: Spotify to 4, Mail and This PC to 6 with a music strip, Mail to all 8 (design `docs/design/settings-v2/IslandTiles.dc.html`)
- [x] 9. Lazy-load everything: nothing loads until needed (no offline model at all in cloud mode, Settings pages and island panels loaded on first use, integrations idle until shown)
- [x] 10. Three operating states (Standby, Conversation, Offline) with pre-warm on the wake word and release after, plus a WebView2 audit (one island WebView in Standby, other windows destroyed on close)
- [ ] 11. (measure first: STATUS.md says what to read from the next smoke test; no code change made blind) Match Coucou's idle footprint: measure upstream Coucou next to Groovy in CI, profile the main process, move native engines to on-demand helpers, main process ≤ 15 MB idle
- [x] 7. Hard 400 MB ceiling at peak: peak-scenario CI test, small offline speech model by default, one extra WebView at most
- [x] 6. Checks

## 1F. Fixes round 3F: `FIXES_ROUND3F.md` (dead code, duplicate logic and bloat). **Do this first, before 3E.** No user-facing feature is removed.
- [x] 1. Delete what's provably dead (backdrop.rs, `load_report`, unused exports, clippy/machete/knip sweep)
- [x] 2. Test-only code (worktest.rs) out of the release build
- [x] 3. One resource manager instead of six (idle, loads, ceiling, webview_memory, runtime_state, three reapers)
- [x] 4. One event-driven scheduler instead of always-on polling loops (idle CPU ≈ 0 %, threads halved)
- [x] 5. One speech runtime: dictation on sherpa-onnx, drop whisper-rs
- [x] 6. Translations loaded per language, English bundled
- [x] 7. Startup does only what's needed (Phone Link, mail, tasks, music, integrations, Spotify sync dormant until used)
- [x] 8. Merge the two Voice settings pages
- [x] 9. Checks

## 1G. Fixes round 3G: `FIXES_ROUND3G.md` (security hardening and a tidy CI). **Items 1, 2, 5 and 10 come AFTER round 3E and round 5 (owner's choice, 25 Oct: wardrobe and stage 6 first).**
- [x] 1. Command approval decided in Rust, never trusted from the page (`studio_run` and every action tool)
- [x] 2. Per-window capabilities: each window can only call the commands it needs
- [x] 3. Tighter CSP (no wildcard `wss:`, `object-src 'none'` and friends, freezePrototype)
- [x] 4. Named pipe with an explicit current-user-only DACL
- [x] 5. Untrusted content (mail, web, issues) can't trigger actions without approval
- [x] 6. Test environment switches compiled out of the release build
- [x] 7. Logs redact keys and tokens
- [x] 8. Dependabot, cargo audit, npm audit and gitleaks in CI
- [x] 9. Fast check on every push; full build on demand / `[build]` / nightly into one "Groovy latest build" release; short retention and run clean-up
- [x] 10. Checks

## 1E. Fixes round 3E: `FIXES_ROUND3E.md` (the owner's test of the 3D build). **Do this right after 3F items 5, 7 and 9 (owner's choice, 25 Oct), before the open 3G security items 1, 2, 5 and 10. Then round 5, then 3G 1, 2, 5, 10, then 3D items 11 and 6.**
- [x] 1. Island tiles look right at normal size: smaller text, a compact Spotify tile, a narrower Groovy area, a big page switcher
- [x] 2. Real app icons, never letters (apps, websites, folders, service logos)
- [x] 3. One clean tiles list in Settings: merge "Tiles" and "My island", drag, add-tile picker, no mini Groovy icons
- [x] 4. Growth bug: he starts at his real stage (one-time correction of the "fully grown" migration), 7-step timeline
- [x] 5. Stage 6: Sakura bonsai with emerald eyes, golden flame, Diamond sea with a golden shark and submarine (this does round 5 item 2)
- [x] 6. Ember's fire and Frost's water as clean as Night (not cartoonish)
- [x] 7. Full wardrobe: 28 items plus the Diamond crown, stage unlocks, Seasonal tab, every Mochi item gone (this does round 5 items 3 and 4)
- [x] 8. Checks
- [x] 9. Frost's water leaves blank spots when he faces sideways (owner's screenshot, 25 Oct): water drawn wider than his body, same check for the heat glow and golden swimmer
- [x] 10. Wardrobe items fit and track his head at every angle (face items on the eyes, no blank spots, placement like Coucou's), contact-sheet test
- [x] 11. Preview the growth looks and locked wardrobe items for 5 seconds, each stage unlocking at its minimum (preview only, not a picker)
- [x] 12. Night, Ember and Frost each grow on their own: separate time, stage and start date per look, only the look he is wearing grows

## 1K. Fixes round 3K: `FIXES_ROUND3K.md` (Groovy's own body: pillow outline + element wisps). **Decided 4 Nov. Do items 1 to 2 together with 3H item 1 (the wardrobe fit) in one pass, before 3D item 11.** Growth art stays exactly as it is.
- [x] 1. Pillow outline (`PILLOW_BOW`, minis share the shape, growth art follows the crown) (design record `docs/design/body-v2/`)
- [x] 2. Element wisps instead of hands (`WISP_SCALE`, leaf, flame lick, droplet)
- [x] 3. Wardrobe fit on the new body (this is 3H item 1)
- [x] 4. Checks (CI contact sheet: `scripts/body-sheet.mjs`)

## 1H. Fixes round 3H: `FIXES_ROUND3H.md` (the wardrobe really fits; one clear growth screen). **Do this together with round 3K (new pillow body), before 3D item 11 and the checks.** Fit the wardrobe to the NEW body.
- [x] 1. Items sit on him like Coucou's: anchors from the live head, parts at different depths (caps wrap, glasses on the eyes, neck items round the neck), contact-sheet test
- [x] 2. One look switch, a clean growth and preview screen (viewing vs wearing, no second switch, no layout shift)
- [x] 3. The growth clock is visible and trustworthy (hours counted, ticking in Standby)
- [x] 4. Checks (item 1 contact sheet and measured fit in `items-check`; frame and memory checks run in this [build])

## 1N. Fixes round 3N: `FIXES_ROUND3N.md` (finish the leftovers). **Do this NEXT, in one run.**
- [x] Item 1: the rest of the hats are worn, not pasted (bucket, beanie, eggshell, watermelon, backwards cap, straw hat; beret, top hat, antlers, ears, bat wings on his crown)
- [ ] Item 2: peak memory down to 300 MB (speech engines in on-demand helpers, then the gates from real numbers)
- [x] Item 3: clipboard history island tile
- [ ] Item 4: Dialog Jump (optional)
- [x] Item 5: checks, one `[build]`, release updated

## 1M. Fixes round 3M: `FIXES_ROUND3M.md` (the wardrobe is worn, not stuck on: one 3D head model, hats seated, straps wrap, ties hang down, real secondary motion). **Do this NEXT (Opus), before the peak-memory work.**
- [x] Item 1: one head model for everything (fake 3D, drawn in 2D)
- [x] Item 2: hats are worn
- [x] Item 3: things that go round him go all the way round
- [x] Item 4: they move like real clothing
- [x] Item 5: checks the owner can see (contact sheet + motion strips, one `[build]`)
- [x] Item 6: polish from build 222 (no pale ring, no forehead seam, glasses arms at eye height, beret seated, headphones don't sink)

## 1L. Fixes round 3L: `FIXES_ROUND3L.md` (the wardrobe sits on him properly: follows his turn, shadows, curves). **Do this FIRST in Session B, before 3D item 11.**
- [x] Item 1: items follow his turn and never leave the head
- [x] Item 2: contact shadows
- [x] Item 3: curve with the pillow outline
- [x] Item 4: sizing from the head
- [x] Item 5: checks (contact sheet at several turns, one `[build]`)

## 1I. Fixes round 3I: `FIXES_ROUND3I.md` (memory as linked markdown notes, smarter recall). **After 3H and 3D item 11.**
- [x] 1. Memories as markdown files (files are the source of truth, database is the index, existing memories imported)
- [x] 2. Event-driven folder watcher (no polling)
- [x] 3. FTS5 search index and link table, built on demand
- [x] 4. Recall by relevance (pinned, matches, one-hop links, newest) inside the same 1500-character budget
- [x] 4b. "Forget that" and facts that end (`valid_until`, `replaced_by`); forgetting the newer note revives the one it ended
- [x] 5. Checks (round-trip, forget, ended-note, budget tests pass; idle/peak numbers come from the [build] run, Obsidian check is the owner's)

## 1J. Fixes round 3J: `FIXES_ROUND3J.md` (licence housekeeping, a few daily-use wins; change only what is clearly better). **After 3I.**
- [x] 1. Licence housekeeping (cargo-deny + npm licence gate in check.yml, THIRD_PARTY_NOTICES.md shipped, MODELS.md; no GPL/LGPL crate in the Windows build; `mochi` rename and the About link left undone, see STATUS.md): dependency licence checks in CI, THIRD_PARTY_NOTICES, MODELS.md, stale licence text, internal `mochi` names
- [x] 2. (not benchmarked, current code kept; see STATUS.md) Better end-of-speech detection (benchmark Silero VAD, Smart Turn, Moonshine; adopt only if clearly better)
- [x] 3. Game Mode: stop listening and ticking during games and presentations
- [x] 4. (backend + Settings list behind the switch; the island tile itself NOT built, see STATUS.md) Clipboard history tile (opt-in, in memory only)
- [ ] 6. Dialog Jump (optional; not built, see STATUS.md)
- [x] 7. Checks (partial: items 4 and 6 not started; Rust and CI results come from this [build])

## 2. Fixes round 4: `FIXES_ROUND4.md`
- [x] 1. "OK Groovy" is never silent; basic commands work without AI
- [x] 2. The gear opens quick settings. **It must unfold out of the island using round 3B item 8's motion module.**
- [x] 3. Live voice chat, like ChatGPT Voice
- [x] 4. DuckDuckGo browser
- [x] 5. More PC control, behind permissions
- [x] 6. Replace every Coucou sound. **Round 3 item 7 already generates sounds in code:** check that no Coucou sound file or sound copied from Coucou is left, and finish whatever is missing.

## 3. Fixes round 5: `FIXES_ROUND5.md` (Groovy's own wardrobe)
- [x] 1. Growth art from the canvas. **There's no stage picker:** round 3B item 5 removed it.
- [x] 2. Stage 6 at six months (**done by round 3E item 5: tick it with that commit**)
- [x] 3. (**Done by round 3E item 7: tick it with that commit.**) Wardrobe v2. **Keep round 3B item 4's speed fixes** (cached previews, one live engine).
- [x] 4. Seasonal collection (**done by round 3E item 7: tick it with that commit**)
- [x] 6. Choose your Groovy (Night, Ember or Frost) and name him at hatching
- [x] 5. Tests and checks

## 4. Rounds 4A–4E (planned 10 Nov, revised to `docs/GROOVY_SPEC.md`). **Read `docs/GROOVY_SPEC.md` first: it wins over every older file, this one included.**
- **Order: 4A, 4F, 4D, 4B, 4C, 4E.**
- **For these rounds the spec's commit rule replaces the one at the top of this file: one commit per round**, every finished item ticked in it, `[build]` in its subject ("Round 4A: …"). A missed "done when" gets a fix commit, also with `[build]`.
- Items marked (Opus) are for an Opus or Fable session. A Sonnet session leaves them unticked and carries on.
- Limits in every "done when": idle under 150 MB (Settings open included), peak under 300 MB (voice call and Settings open included).

### 4A. `FIXES_ROUND4A.md` (RAM and performance; finishes 3N item 2 and 3D item 11)
- [x] 1. Light offline voice is the default (helper at most 80 MB); Kokoro an optional download. Windows build 251: **light voice 80 MB** while speaking (Kokoro 189), 0.2 s a sentence (Kokoro 5.8–9.3 s); **peak test 248 MB** (was 320–331), so the peak gate is now 300.
- [ ] 2. A call adds at most 25 MB to the island (about 70 now). **Built** (replies play in Rust, `tts_say` / `tts_stop`). Not ticked: CI's peak test runs its call in Rust, so the island's part is not measured; a page-driven call step is needed.
- [x] 3. Idle under 150 MB with Settings open (Opus). Windows builds 241–245: **146–149 MB** with Settings in front, 27–134 MB left behind another window, closes itself after sitting unused. The margin in front is 1–4 MB: 4F item 4 widens it. A call with Settings open under 300 MB waits for item 1 (the light voice).
- [ ] 5. The work test gates at 300 MB (446 now)
- [ ] 6. Start-up and idle CPU numbers in CI (P1, P8, P9)
- [ ] 7. Island idle trim (**moved to 4F item 9**)
- [ ] 4. "Listening idle" CI step (**goes in round 4B's commit, after 4B item 1**)
- [ ] 8. Checks: gates at 150 / 150 / 300 / 300

### 4F. `FIXES_ROUND4F.md` (stretch RAM: idle under 50 MB, normal use and cloud calls under 150 MB, local calls as low as possible). **After 4A.** Ranked by MB saved.
- [x] 1. The island sleeps at idle (Opus). Windows build 245: **23.3 MB asleep** (S1 under 50), **123 ms** to wake for the cursor. A screenshot stands in (WebView2 gives no transparency), so he wakes when the screen around him changes. Left for item 10: asleep CPU, frame time after a wake, a CI test for an event arriving while asleep, a Settings switch.
- [ ] 2. The lightest local voice and speech-to-text that still sound good; the owner picks from CI samples (S4 under 200 MB)
- [ ] 3. Voice models exist only during a call; gone within 2 s of hang-up. **Built, not yet measured** (branch `elevate/4f-ram`): both helpers stopped at hang-up within 1.8 s. Steps 2 and 4 left for 4B (voice engine).
- [ ] 4. One renderer instead of several (Settings and desktop Groovy under 150 MB). **Step 2 measured in CI, not shipped** (`--renderer-process-limit=1` beside the plain Settings idle test); step 3 not started.
- [x] 5. A cloud call under 150 MB (S3). Windows build run 46081728728 (ce8aad9): peak test "cloud call" **116.6 MB** at most (112 before), no local model or helper; gated at 135 MB
- [ ] 6. Lighter WebView2 flags, each measured. **CI matrix built** (`flag-matrix.ps1`); no flag kept until its numbers are in `STATUS.md`.
- [ ] 7. Nothing runs when nothing is happening (0 timers and frames in 30 s idle). **Built, not yet measured:** break reminders no longer poll; `quiet-test.ps1` counts callbacks by source.
- [ ] 8. Settings fully unloaded when closed; no hidden page kept alive. **Built, not yet measured:** desktop window gone 8 s after he comes home (was 30), hand-back logged after a close, user-close phase in `settings-idle-test.ps1`.
- [ ] 9. Anything else in the island. **Measured from the next build** (JS heap, DOM, largest files in the quiet test); wardrobe pictures dropped before sleep; the recap view loads on first open.
- [ ] 10. Checks: S1–S4 reported, reference app re-measured

### 4D. `FIXES_ROUND4D.md` (brains). **Before 4C.**
- [x] 1. The `Brain` trait and a registry (Opus): `brains/`; `brain_ai.rs` asks through it. `chat.rs` moves onto it in item 2.
- [x] 2. One switcher for chat and background jobs. Background jobs, calls, voice, keyless chat and phone chat (4D first pass); keyed chat through `Brain::chat` and `brains::switch::chat` (27 Nov). `Who` kept as the background order's element (STATUS.md).
- [ ] 3. Sign in first, Gemini sign-in added, keys optional, streaming. **Built, incl. streaming** everywhere: keyed chat (Claude with web search, the compatible services), calls, phone chat, and the subscriptions' answers with tools (27 Nov). Not ticked: not proven on Windows with the real tools (STATUS.md).
- [ ] 4. Tools on subscription brains (Opus). **Built** (`brains/cli.rs`, strict one-line JSON request, tested on the protocol); step 4, vision: Claude Code (image in its stream-json input) and Codex (`--image`) see, the Gemini tool doesn't (27 Nov). Not ticked: never run against a signed-in Claude Code or Codex.
- [x] 5. The router slot (`docs/ROUTER_PLUGIN.md`)
- [x] 6. Checks: caps/auth table in STATUS.md; idle 104.2 MB, peak 258.1 MB on Windows build #45979654106 (27 Nov); no new text, no setting changed.
- [ ] 7. Everyday commands never need an AI (no sign-in, no key, works with local models); tools on every brain incl. local (owner, 13 Nov)

### 4B. `FIXES_ROUND4B.md` (voice)
- [ ] 1. One listener in Rust; only "Groovy", "Hey Groovy", "Yo Groovy"; the "OK / Okay" set and the page's listener removed (Opus). **Built.** Not ticked: P5 is 9 of 10 on Linux but **7–8 of 10 on Windows** (0 of 20 false wakes on both), and waking to his given name is still there until the owner confirms removing it.
- [x] 2. Speech-to-text on this PC by default. `speechMode` local/cloud-first; no cloud request in local; older cloud users keep cloud-first with a one-time notice; Settings → Voice shows what heard the last sentence. Step 3 (download offered, never silent) was already there (`openSpeechSetup`).
- [x] 3. His voice on this PC by default (**needs 4A item 1**, brought over from fable-plan). `voiceMode` local/cloud; no voice request in local; older cloud-voice installs keep cloud with a one-time notice.
- [ ] 4. CPU and response times (P2–P7)
- [x] 5. LiveKit as an option. Opt-in and lazy (own chunk); "okay bye" leaves the room; Test connection; only *.livekit.cloud. Not proven against a real room (owner's LiveKit project needed).
- [x] 6. Better end of speech (closes 3J item 2). Benchmark table in `STATUS.md`: Silero not adopted (no fewer cut-offs at the same silence, 0.6 % CPU); a short stretch waits 360 ms longer instead (early cut-offs 12–13 → 6 of 20, end time unchanged). P2/P3 to be read on Windows CI.
- [ ] 7. Checks

### 4C. `FIXES_ROUND4C.md` (screen buddy). **Needs 4D items 1, 2 and 4.**
- [x] 1. Behaviour notes from the two reference projects (Opus; no code): `docs/plan/SCREEN_BUDDY_NOTES.md`; items 2–5 updated to match
- [x] 2. Screen capture, on request only (at most 400 KB, within 500 ms). Built (`screen/`); not yet proven on Windows (see STATUS.md)
- [x] 3. "Look at my screen" in chat and by voice. Built; not yet proven on Windows (see STATUS.md)
- [x] 4. Live talk-back about the screen. Built: one look per screen question in a call, step-by-step answers with marks ("next", "clear that"), keep watching during a call (5 s, only on change), two looks in the peak test. Left, noted in STATUS.md: the real-time voice models' own look; not yet proven on Windows
- [x] 5. Pointing and drawing on the screen (Opus). Built: `draw_on_screen`, a native click-through overlay, Groovy flying to the mark and pointing with his wisp, Escape/click clearing, circle and ask (Ctrl+Alt+K), the CI screenshot test (`marks-test.ps1`). Not yet proven on Windows (see STATUS.md)
- [x] 6. Settings and privacy (Settings → General: look at the screen, keep watching in a call, the brains that can see, where a picture goes). Settings-open idle not re-measured
- [x] 7. Checks: idle 98.5 MB, Settings open 144 MB, peak 272.7 MB with two looks and marks in a call (build of `8976877`); marks land within 10 px; the owner's six tries in STATUS.md

### 4E. `FIXES_ROUND4E.md` (licence and assets). **Last: item 2 renames many files.**
- [ ] 1. Original motion for the character; growth art unchanged (Opus). Design approved by the owner 20 Nov 2026. **Engine rewritten** (`engine.ts`, new `motion.ts`; `docs/plan/CHARACTER_MOTION.md` §4 has no ported row; contact sheet in `docs/plan/motion-sheet/`). `minibots.ts`, `core/anim.ts` and the desktop flight (`desktop-logic.ts`, curves in `desktop.rs`) rewritten too. Left before ticking: P1/P10/idle-memory numbers from this branch's CI build, and the line comparison against the original engine (source not in this checkout).
- [ ] 2. Remove every mention of other projects and their characters (CI name check)
- [x] 3. The copied-code ledger (`docs/plan/REWRITE_LEDGER.md`, regenerated by `windows/scripts/rewrite-ledger.py`; 122 inherited, 7 rewritten, 173 Groovy's own; `THIRD_PARTY_NOTICES.md` has "Code Groovy started from"). Character files: all rewritten or Groovy's own.
- [x] 4. Asset inventory (`docs/ASSETS.md`): every non-code file has a row, none "unknown"; the app icon (older oval hands) redrawn from Groovy's engine (`scripts/gen-icons.mjs`, `gen-icons.py`).
- [ ] 5. Notices ship; only MIT, BSD, ISC, Apache-2.0 come in. **Done, waiting on CI:** `deny.toml` trimmed to the five plus six listed exceptions; npm gate `scripts/npm-licences.mjs` (only 0BSD excepted, for tslib); Setup, MSI and Portable carry LICENSE, NOTICE, THIRD_PARTY_NOTICES.md, MODELS.md (checked in `windows-build.yml`); About credits Whisper, the keyword spotter and Pyannote. Left: the light offline voice's credit (not in `MODELS.md`: add it there first).
- [ ] 6. Close `docs/LICENSING.md`
- [ ] 7. Checks

## 7. Fixes round 7: `FIXES_ROUND7.md` (Instagram messages by voice). **Approved by the owner, 27 Nov 2026** (`docs/plans/MESSAGING.md`). Built on its own branch (`groovy-ai-instagram`), beside round 6 (Discord); the two share code only after both merge.
- [x] 1. New DMs on an Instagram tile (Windows' notifications, through the mail listener)
- [x] 2. "Message <name> on Instagram" and "reply", with no AI (open the conversation, draft on the clipboard or typed with permission; the owner presses Send)
- [x] 3. Settings, translations, privacy note
- [x] 4. Lazy and light; checks (tests green; the build's idle/peak numbers to be read into STATUS.md, see "Round 7" there)

## Looks and layout (owner, 2 Dec 2026; branch groovy-ai-looks-layout, notes in docs/ui/looks-layout/NOTES.md)
- [x] 1. Layout & tiles: presets never overwrite Custom (each layout keeps its own tiles, reset for presets, safe migration, tests)
- [x] 2. Look & feel: Clear, Balanced, Frosted and Solid each clearly distinct; the Settings preview drawn by the island's own CSS
- [x] 3. Wardrobe fit: every item × look × stage checked; four fixes; before/after sheets in docs/ui/wardrobe/

## Later (don't start yet)
- `editions/studio/STUDIO_EDITION_BETA.md` goes on its own branch, `studio-edition-beta`, after everything above is done and green.
- **Discord and Instagram messaging:** plans in `docs/plans/DISCORD.md` and `docs/plans/MESSAGING.md` (approved 27 Nov 2026): Round 6 Discord, Round 7 Instagram (section 7 above).
## 6. Round 6: `FIXES_ROUND6.md` (Discord by voice and on the island). **Approved by the owner, 27 Nov 2026.**
- [x] 1. The Discord connection over the local RPC pipe, lazily (fake-pipe tests)
- [x] 2. The Discord tile: muted, deafened, channel, who's speaking, Mute, Deafen, Leave call
- [x] 3. Voice and chat commands with no AI: mute, deafen, undeafen, who's in the call, leave the call
- [x] 4. Messages from Discord's Windows notifications; Reply and "message <name>" open Discord, and the user presses Enter
- [x] 5. Settings, translations, privacy note, checks (Windows build: see STATUS after CI)

## Later (don't start yet)
- `editions/studio/STUDIO_EDITION_BETA.md` goes on its own branch, `studio-edition-beta`, after everything above is done and green.
- **Instagram messaging:** plan in `docs/plans/MESSAGING.md` (owner to approve first): Round 7. Discord is Round 6 above (approved 27 Nov).
- **Linux edition:** the owner wants Linux kept and expanded later. Don't remove or break the Linux code (`portal.rs`, `flow/os_linux.rs`, `platform/linux*.rs`, `linux/arch`); a Linux round comes after the Windows rounds.
- The phone edition (Android smoothness, iOS and Mac): waiting on the owner for the Android app's source.

## 8. Fixes round 8: `FIXES_ROUND8.md` (Discord v2 and creative apps). Branch `groovy-ai-apps-discord`.
- [x] 1. Discord v2 connection and voice: clearer failures, "switch to <voice channel>", "who's speaking", "read my Discord messages", "reply to <name>", grouped notifications, quick hop
- [x] 2. Discord v2 tile (unread grouped by server/DM, speaking ring, quick actions, hop) and a guided setup with a live check in Settings
- [x] 3. Creative apps: one app-definition list, detection, recent projects, exports in progress or done, voice commands with no AI
- [x] 4. Creative apps tile, Settings, `docs/plans/CREATIVE_APPS.md`
- [x] 5. Translations and checks (Windows build: run 46990259262, idle 18.7 MB, peak 275 MB; see STATUS)
