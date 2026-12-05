# Island UX (branch groovy-ai-island-ux, Dec 2026)

The owner's four island requests. Screenshots in this folder were rendered headless (Vite + Chrome, 2x) from the browser harness, so they show layout, not Windows glass.

## 1. Paging bug: stuck on page 1 with a tile open
- **Cause:** in `views/home.ts`, `turn()` and the wheel handler both returned early while a tile was grown (`State.homeExpanded`), and the grown layout hid the page dots (`dots.hidden = true`). With Spotify (or Mail, This PC…) open, nothing could reach page 2.
- **Fix:** the dots stay visible while a tile is grown, and the lit dot is the page that tile is on. A dot, the wheel, a horizontal swipe or a key folds the grown tile and turns to that page (`core/home.ts` `turnPage()`). Inside a grown tile, its own sliders, fields and vertical scrolling keep the wheel and drags. New keys: ← → and Page Up / Page Down turn pages whenever the tiles are on screen (not while typing).
- Escape on a card opened from a tile (detail card, mail, wardrobe, recap) now goes back to the tiles first, the way its Back button does; a second Escape closes the island.
- Tests: `windows/tests/island-ux.test.mjs` (turnPage, keys, and a source guard that the grown branch keeps the dots and the turn).
- Before / after: `before-grown-spotify-dots.png` (no dots), `after-grown-spotify-dots.png`, `after-after-arrow-page2.png` (→ pressed with Spotify grown).

## 2. Island depth
- Settings → Island → Layout & tiles → Look and feel → **Island depth: Compact / Normal / Tall**. Saved as `islandDepth` (Rust `island_depth`, default `normal`); applied live through `settings-changed`.
- `core/islandprefs.ts`: Compact caps the open island at 264 px; Normal is today's 300 px (no change for anyone who doesn't choose); Tall lets the chat grow with the conversation and a grown tile take the room, up to 50 % of the screen and at most 640 px. The cap reads `window.screen.height`, which is in CSS pixels of the monitor the island is on, so DPI and multi-monitor are applied by WebView2.
- Rust (`island.rs`): the window may now be up to `PANEL_MAX_H` (720) tall, and never past 60 % of the monitor it is on (`island_max_h`, in logical pixels of that monitor). Normal and Compact never ask for more than before.
- RAM: Compact and Normal: none. Tall: a taller WebView2 surface only while the island is open and that tall (a few MB of GPU/compositor memory); nothing at idle.
- Screens: `after-tall-grown.png`, `after-compact-depth-grown.png`.

## 3. Little Groovys (mini Groovys in the corner)
- The corner of the closed island now shows **one mini per running task**: every Claude Code / Codex / Gemini session, any service pill that is busy, and the island's own activity (call, recording, dictation, upload, a download of the offline brain, a reminder or break that came due). What needs you comes first.
- **One mini per look** (Night, Ember, Frost), each in the look's own colour; the one he wears says "Wearing".
- Settings → Island → **Little Groovys: Tasks (on) / Looks (off)**, saved as `islandMinis` (Rust `IslandMinis { tasks: true, looks: false }`).
- Each is a tiny Groovy (the existing mini engine, his face in the task's or look's colour). Hover or keyboard focus shows "Codex · Needs you" beside the corner; hovering the minis no longer opens the island, so they can be read and clicked. Click: a task opens its card (or its waiting approval/question), a look opens the wardrobe, an activity opens the usual view.
- Cap: 3 × 2 cells; with more, the last cell is "+N" (opens the detail card). The grid fills from the right edge, where the old 2 × 2 grid sat.
- **Animate only on state change:** the corner's minis are "quiet" (`mochi/minibots.ts`): drawn once, then they move for 0.9 s only when their state or colour changes, and hold still (no frames) at rest. Reduced motion shortens that to a fade-length.
- Hit area: each 13 px mini has a 17 px target, so the gaps belong to a mini.
- Screens: `before-compact-two-tasks.png` / `after-compact-two-tasks.png`, `before-compact-overflow.png` / `after-compact-overflow.png`, `after-compact-hover-label.png`.

## 4. Small wins
- Page dots work in every state (above); keys for pages; Escape goes back before it closes.
- Mini buttons are real buttons with `aria-label`s and a focus ring; the corner is a labelled toolbar.

## 5. Minis fix (branch groovy-ai-minis-fix, 5 Dec 2026)
- **The owner's report** (`owner-report-no-minis.png`): the folded island with nothing in its corner, the switches seemingly doing nothing.
- **Ruled out, with evidence:** the save → settings-changed → island path (headless, the real page with a mocked Tauri bus firing the real `settings-changed` handler: Looks on → 3 minis drawn, off → 0); Rust carries `islandMinis` both ways (new test); `State.mode` is `compact` when folded and nothing hides `#mini-grid` (no glass rule, inside the window and its region); the switch flips its class and `aria-pressed`.
- **Causes:** (e) with only Tasks on (the default) and nothing running, the corner is empty by design, and Settings didn't say so. (a, Windows) quiet minis are drawn once and never again at rest; a canvas that comes back blank after the island's webview is suspended and resumed (island sleep) or hidden stays blank, while the big Groovy is redrawn on wake.
- **Fix:** `redrawQuietMinis()` (one settled frame, no movement) on `island-woke`, when the page becomes visible, and on a canvas's `contextrestored`. Settings shows a preview of the corner under the switches and "Task minis appear while something runs."
- **Cost at rest:** 0 frames in 1 s with three minis shown (`scripts/minis-check.mjs`); one frame per wake.
- Screens: `minis-fix-1-folded-looks-on.png`, `minis-fix-2-folded-looks-off.png`, `minis-fix-3-folded-looks-on.png`, `minis-fix-4-settings-looks-off.png`, `minis-fix-5-settings-looks-on.png`. CI's Windows shots (folded, asleep, woken): `ci-minis-*.png` when downloaded.

## 6. Minis alive (branch groovy-ai-minis-alive, 5 Dec 2026)
- The owner: "just a still image of Night, Ember and Frost". The corner's minis now look around by themselves in short bursts on one shared timer, each state in its own manner, each look with its element's hint; Settings → Island → Little Groovys → **Let them look around** (on). Details, what Coucou's minis do and what Groovy does differently, cost and the sleep trade-off: `MINIS_ALIVE.md`; preview `minis-alive/`.

## Not done / to check on Windows
- Moving the island to another monitor applies the new screen's cap at the next open or view change, not mid-animation.
- The minis' label uses the compact island's middle; on a very narrow island (Compact width 288) long names are cut with an ellipsis at 150 px.
