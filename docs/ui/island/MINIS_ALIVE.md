# Little Groovys, alive (branch groovy-ai-minis-alive, 5 Dec 2026)

**The owner:** the minis on the folded island showed up, but as "just a still image of Night, Ember and Frost". They should be alive: little Groovys that look around by themselves (left, right, up, down), blink, and make small idle moves, without following the mouse, so the island doesn't look bland.

Preview (headless Chrome at 2×, the folded island with Looks on): `minis-alive/minis-alive.gif` (4 s, about real time) and `minis-alive/strip-1s-apart.png` (three frames a second apart). CI's Windows step "Little Groovys show on the closed island" now also takes `1-folded-b.png` and `1-folded-c.png` a second after `1-folded.png` each (artifact `island-minis`).

## What Coucou's minis do (studied for behaviour only)
Coucou (github.com/Louis-CFM/coucou) is MIT for its code; its name, character and art are not covered by that licence (its `LICENSE-ASSETS.md`). Nothing of it is copied here: no code, art or numbers. In our own words, what its corner minis do:
- They never follow the pointer. Each picks a new random spot to look at every second or so, across most of the eye's range sideways and less of it up and down, and drifts there with a plain exponential smoothing (no springs, no overshoot).
- They blink every few seconds, sometimes twice in a row, and breathe with a small continuous pulse whose phase differs per mini, so they don't pulse together.
- An emote shown on a mini repeats every few seconds as a small set piece (a hop with squash, a head shake, a wink, floating hearts).
- States change the gaze: thinking looks up to one side, searching sweeps back and forth, a mini waiting for approval keeps bouncing, a sleeping one looks down.
- They animate continuously: the frame loop runs every frame while they are on show.

## What Groovy does differently
- **Bursts, not a loop.** A mini moves only during its *turn*: a glance is about 0.44 s of frames, a hop or the element's move 0.5–0.8 s, then up to 0.2 s while its springs land, then **no frames at all** until its next turn. The frames run at 24 fps (a 13 px mini needs no more), on the island's own frame loop in a light path that draws only the minis (not Groovy, the geometry or the views) and doesn't count as "moving" for the island's sleep.
- **One timer for all of them** (`core/minilife.ts`, `LifeClock`): every mini has its own personality timer (a due time), but the page holds a single `setTimeout` for whichever is due first. Turns are staggered: the first ones 0.6 s, 1.5 s and 2.4 s after the minis appear (plus a little chance), and no two turns ever start closer than 0.42 s, so they never move in step. Coming back from a pause spreads them out again instead of firing the overdue ones together.
- **Groovy's motion.** Eyes lead on their quick spring and the head follows a beat later (the engine's existing eyes-lead/head-follows springs, quicker for minis so a glance lands inside its turn); the body follows a little too (a small lean and shift toward the gaze). Moves are acts built from `motion.ts`'s `envelope`, `easeOut` and `flicker`, landing on the springs. Glances mostly go back the other way (left after right) and sometimes straight ahead, rather than to random spots. Blinks are the look's own (Night's shutter, Ember's glow-then-lid, Frost's slow ripple). Their breath clock advances only while they are drawn, so a turn never starts with a jump.
- **Each state has its own manner** (`planCue`):
  - idle and the looks: mostly glances (left, right, up, down; a quarter with a blink), some blinks alone, now and then the element's move, a squish or a little hop; a turn every 2.4–5.2 s;
  - **working:** busy little glances down at the work, side to side, now and then a nod; every 1.3–2.6 s;
  - **needs you** (approval, question): looks out at the user and gives two small bounces; every third turn a blink instead; every 1.8–2.8 s;
  - **error:** worried, eyes low and to the side, a small shiver that dies away; every 2.8–4.6 s;
  - **done:** looks up, pleased, and puffs or hops; every 2.6–4.2 s;
  - thinking glances up, searching glances wide; asleep: no turns.
- **Each look's element**, as a hint in the body: Night's **leaf sway** (leans and swings back past centre), Ember's **flame flicker** (two uneven upward licks, the eyes flare), Frost's **droplet wobble** (wide, then tall, settling like jelly).
- **Paused completely** (the timer is cleared, nothing runs) when the island is open, its corner isn't on show (a live strip in its place, no minis), the island hidden or paused, asleep (cleared before it asks Rust to sleep), the page hidden (`visibilitychange`), with reduced motion (Windows' animation effects off), with "Let them look around" off, and while Game Mode is quiet, a full-screen app or presentation has the screen, or battery saver is on. That last one is asked of Rust (`minis_rest`, new command: `gamemode::active()`, `platform::fullscreen_busy()`, battery saver from `glass.rs`) only when a turn is due and the last answer is over 20 s old; while resting, the only thing left is one check every 30 s.
- **The setting:** Settings → Island → Little Groovys → **Let them look around** (on by default) beside Tasks and Looks; saved as `islandMinis.alive` (Rust `IslandMinis { tasks, looks, alive }`, an older settings file reads as alive). The Settings preview's minis look around too, through the same scheduler, only while the preview is on the page and the window is shown.

## Cost
- Measured headless (Chrome for Testing 153, software rendering, Linux; `scripts/minis-alive-check.mjs`): three look minis alive for 30 s: **about 245–320 frames** (about 25 turns), the page's main thread busy 395–405 ms in 30 s (**1.3 % of one core, about 0.17 % of an 8-thread PC**; script alone about 0.3 % of one core, the rest is painting in software). With "Let them look around" off: **0 frames, 0 timers** in 5 s. The scheduler test (`tests/minis.test.mjs`) counts about 400–480 frames per 30 s at 24 fps in its simulation, never more than one timer.
- No RAM growth: no new canvas, process or window; the life state is a few numbers per mini, and the clock forgets a mini as soon as its canvas leaves the page.
- **Windows numbers:** CI's quiet test keeps its idle pass as it was (default settings: no minis, so ~0 frames and timers), and adds a second, report-only pass, `GROOVY_SMOKE_VIEW=quiet-minis`: the same 30 s with Night, Ember and Frost alive, printing frames, timers and CPU (its line starts "three look minis alive, 30 s"). No gate changed.

## Trade-off to know
The island sleeps after 20 s at rest (round 4F: its webview is suspended and a picture stands in, the biggest RAM saving). A mini's turn doesn't keep it awake, so the minis are alive while the island is awake (after the cursor, a task, anything that wakes it) and still in the sleeping island's picture. Keeping the island awake for them would cost the sleeping island's RAM saving, so that is left to the owner to decide.

## Files
`windows/src/core/minilife.ts` (new: `planCue`, `nextGap`, `LifeClock`), `windows/src/mochi/minibots.ts` (the shared clock, `setMiniLife`, `armMiniLife`, turns), `windows/src/mochi/engine.ts` (`lifeDriven`, `miniLook`, `lookTo`, `miniMove`), `windows/src/island/island.ts` (gate, 24 fps light path, sleep), `windows/src/settings/islandpage.ts` and `minispreview.ts`, `windows/src-tauri/src/lib.rs` (`minis_rest`, `quiet-minis`), `settings.rs`, `glass.rs`. Tests: `windows/tests/minilife.test.mjs` (stagger, one timer, pausing, bursts, per-state manner), `windows/tests/minis.test.mjs` (alive integration: 30 s simulated, pausing, reduced motion, off).
