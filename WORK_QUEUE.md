# Groovy work queue: read this first

This is the **one list** of everything to do, in order. Work from the top down. When an item is done and committed, tick it here (`[x]`) **in the same commit**, so this file always shows what's done and what's left. Nothing gets skipped: if you find an item already done by earlier work, check it, tick it, and write "already done in <commit>".

- **Commit subjects:** use the brief's own format, for example "Fixes round 3B, item 2: …", "Fixes round 4, item 3: …", "Fixes round 5, item 1: …".
- **Pushing:** push after every item so the Windows build runs.
- **Red builds:** if a build goes red, fix that first, before the next item.
- **When briefs disagree:** the **later** item on this list wins. The overlaps are noted below.
- **Memory rule for every item (owner, 4 Nov): Groovy stays under 150 MB idle and never over 300 MB at peak**, counting all of its own processes (round 3D item 7). This **replaces every "300 MB idle / 400 MB peak" in the round files**. The CI gates (`windows-build.yml`, `peak-test.ps1`, the smoke test) are still at the old numbers: do NOT lower them blind. First measure the real idle and peak totals from the latest build and record them in `STATUS.md`; set each gate to the current real number plus a small margin, then tighten toward 150 / 300 as items land. Any item that pushes the totals up must say so in `STATUS.md`.
- **Lazy-load rule for every item:** nothing loads until it's needed, and it unloads when unused. In cloud mode, no offline model is ever loaded (round 3D item 9).
- **Don't remove existing features,** including brain switching and the `Brain` interface, unless a brief says to.

## Done (one line per round; details in git history and the history table in STATUS.md)
- [x] 0. Make CI green (build #55 smoke test): `3b181b0` and earlier
- [x] Round 3B, the owner's test feedback (glass, motion, wake spotter, Fish Audio, frame-time test): `3b181b0`–`67b101c`
- [x] Round 3C, the owner's 0.6.0 test (frosted glass, hover, tiles in the island, real mail): `5544d22`–`74952e6`
- [x] Round 3F, dead code and bloat: `f64e0c6`–`3f90cd6`
- [x] Round 3G, security hardening and a tidy CI: `fdadc34`–`1374221`
- [x] Round 3E, the owner's test of the 3D build (tiles, icons, stage 6, wardrobe, per-look growth): `60dae9c`–`420207b`
- [x] Rounds 3K, 3H, 3L, 3M, the pillow body and the wardrobe worn on one head model: `eecdcb0`–`299d471`
- [x] Round 3I, memories as linked markdown notes: `33ccac4`, `eebcb15`
- [x] Round 4, OK Groovy without AI, quick settings, live voice, browser, PC control, own sounds: `217e18a`–`929f74a`
- [x] Round 5, Groovy's own wardrobe (choose and name him): `6377aba`–`51a6e14`
- [x] Round 4C, screen buddy (notes in `docs/plan/SCREEN_BUDDY_NOTES.md`): `5af7170`–`82220bd`
- [x] Round 6, Discord by voice and on the island: `8da6a0d`–`4335485` (branch `groovy-ai-discord`)
- [x] Round 7, Instagram messages by voice: `f3f1dc5`–`c663bbc` (branch `groovy-ai-instagram`)
- [x] Round 8, Discord v2 and creative apps (`docs/plans/CREATIVE_APPS.md`): `3007c87`–`4afdaa8` (branch `groovy-ai-apps-discord`)
- [x] Looks and layout (owner, 2 Dec): `f700723`–`cd57870` (branch `groovy-ai-looks-layout`, notes in `docs/ui/looks-layout/NOTES.md`)

## 1D. Fixes round 3D: `FIXES_ROUND3D.md`. Items 1–10 done (`537c95b`–`f33ed7d`); open:
- [ ] 11. (measure first: STATUS.md says what to read from the next smoke test; no code change made blind) Match Coucou's idle footprint: measure upstream Coucou next to Groovy in CI, profile the main process, move native engines to on-demand helpers, main process ≤ 15 MB idle

## 1N. Fixes round 3N: `FIXES_ROUND3N.md`. Items 1, 3, 5 done (`b42e1c1`–`5387527`); open:
- [ ] Item 2: peak memory down to 300 MB (speech engines in on-demand helpers, then the gates from real numbers)
- [ ] Item 4: Dialog Jump (optional)

## 1J. Fixes round 3J: `FIXES_ROUND3J.md`. Items 1–4 and 7 done (`ebcb002`–`fcf1696`); open:
- [ ] 6. Dialog Jump (optional; not built, see STATUS.md)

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

### 4E. `FIXES_ROUND4E.md` (licence and assets). **Last: item 2 renames many files.**
- [ ] 1. Original motion for the character; growth art unchanged (Opus). Design approved by the owner 20 Nov 2026. **Engine rewritten** (`engine.ts`, new `motion.ts`; `docs/plan/CHARACTER_MOTION.md` §4 has no ported row; contact sheet in `docs/plan/motion-sheet/`). `minibots.ts`, `core/anim.ts` and the desktop flight (`desktop-logic.ts`, curves in `desktop.rs`) rewritten too. Left before ticking: P1/P10/idle-memory numbers from this branch's CI build, and the line comparison against the original engine (source not in this checkout).
- [ ] 2. Remove every mention of other projects and their characters (CI name check)
- [x] 3. The copied-code ledger (`docs/plan/REWRITE_LEDGER.md`, regenerated by `windows/scripts/rewrite-ledger.py`; 122 inherited, 7 rewritten, 173 Groovy's own; `THIRD_PARTY_NOTICES.md` has "Code Groovy started from"). Character files: all rewritten or Groovy's own.
- [x] 4. Asset inventory (`docs/ASSETS.md`): every non-code file has a row, none "unknown"; the app icon (older oval hands) redrawn from Groovy's engine (`scripts/gen-icons.mjs`, `gen-icons.py`).
- [ ] 5. Notices ship; only MIT, BSD, ISC, Apache-2.0 come in. **Done, waiting on CI:** `deny.toml` trimmed to the five plus six listed exceptions; npm gate `scripts/npm-licences.mjs` (only 0BSD excepted, for tslib); Setup, MSI and Portable carry LICENSE, NOTICE, THIRD_PARTY_NOTICES.md, MODELS.md (checked in `windows-build.yml`); About credits Whisper, the keyword spotter and Pyannote. Left: the light offline voice's credit (not in `MODELS.md`: add it there first).
- [ ] 6. Close `docs/LICENSING.md`
- [ ] 7. Checks

## Later (don't start yet)
- `editions/studio/STUDIO_EDITION_BETA.md` goes on its own branch, `studio-edition-beta`, after everything above is done and green.
- **Linux edition:** the owner wants Linux kept and expanded later. Don't remove or break the Linux code (`portal.rs`, `flow/os_linux.rs`, `platform/linux*.rs`, `linux/arch`); a Linux round comes after the Windows rounds.
- The phone edition (Android smoothness, iOS and Mac): waiting on the owner for the Android app's source.
