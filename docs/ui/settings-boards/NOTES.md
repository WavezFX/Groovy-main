# Settings boards

A small dark "board" at the top of each main Settings page, Groovy's own take
on the Dictation card the owner liked: a headline, one or two lines on what
the page does, the page's main action, and on the right a small live picture
of what the page is about, over drifting particles in the page's colours. A
little Groovy reacts where it fits. All drawing is original (canvas paths
written for this; no images, no copied designs).

Screenshots (headless Chrome against `vite`, no Tauri, so the data is the
empty/default state): `before/` and `after/` are the top of each page at
1000×640, dark; `interactive/` shows the pointer over a board (the mini
island open, the brain orbit, the rings) and the wardrobe with an item
pointed at (Groovy wearing the toadstool he is trying on), plus Speaking in
the light theme (the board stays dark in both themes).

## The component: `windows/src/hub/board.ts`

`board({ page, accent, second, motes, title, text, body, actions, scene | side })`
returns `{ el, react(mood), poke(), setTitle(), theme(accent, second) }`.

- **Theme:** `accent` and `second` colour the glow, the border, the primary
  button and the particles; `theme()` changes them live (the wardrobe follows
  the look being shown).
- **Particle style per page (`motes`):** `embers` (rise, Dictation), `sparks`
  (twinkling four-point glints, Wardrobe, Skills), `drift` (left to right,
  Brains, Accounts), `rise` (small rings, Speaking), `grid` (move along a
  24 px lattice, Layout). 14 to 32 particles by size (`moteCount`), against
  24 to 90 before; the remaining glow cards (Notetaker promo) use the same
  limit now.
- **Pointer:** particles move gently away and brighten near the pointer;
  each scene reacts to it (below).
- **Groovy, small (`Face`):** a soft square with two eyes that follow the
  pointer, blink, hop with happy arcs (`react("happy")`), look surprised
  (`"wow"`) or talk (mouth follows the voice wave).
- **Scenes:** `rippleScene` (Dictation: rings go out when the pointer is near,
  always softly once dictation is on), `orbitScene` (Brains), `waveScene`
  (Speaking), `islandScene` (Layout & tiles), `cardsScene` (Skills),
  `linksScene` (Accounts). The wardrobe uses `side`: its existing live
  preview (the one BotEngine on that page) sits in the board.
- The board is a `div` with `role="region"` and the headline as its label,
  so the section tidier (`templatize`) leaves it alone. Styles: `.hub-board*`
  at the end of `hub/hub.css`; the board redefines the theme variables inside
  it, so switches and buttons stay readable on the dark card in the light theme.

## The boards

| Page | Colours, particles | Picture | Main action | Groovy |
|---|---|---|---|---|
| Dictation | orange, embers | rings around him | the on/off switch, and the model download until set up | happy when turned on |
| Character & wardrobe | the look's iris and eye colours, sparks | his live preview: **pointing at any item tries it on** (nothing saved; leaving puts back what he wears), clicking wears it | Surprise me | a surprised look on each try-on; click him to say hi |
| Brains | violet/sky, drift | the connected brains orbit him (lit, linked, the first in the Auto order with a dot running to him); others dim; pointing at one names it | Connect a brain (scrolls to the list) | looks at the brain you point at |
| Speaking | teal/violet, rising rings | a 26-bar wave; it follows the test phrase word by word (`phraseEnvelope`: a bump a word, longer words louder, rests at commas and full stops) timed to the real sample's length; any card's ▶ drives it too | Play the test phrase (the chosen voice) | talks: his mouth follows the wave |
| Layout & tiles | sky, grid | the island in the chosen glass (clear / balanced / frosted / solid), folded; pointing at it opens it and the tiles pop in on a mini grid in their colours, each named on hover | the Glass choice (moved here from Look and feel, so it stays in one place) | sits in the mini island; happy when the glass changes |
| Skills | amber/pink, sparks | the project's installed skills drift in as cards and fan out; dashed "+" cards when none; the pointed card lifts and is named | Analyse now | surprised when analysing; looks at the pointed card |
| Accounts | Discord blurple/blue, drift | Mail, Discord and every key service around him; connected ones send him dots, others dashed | Connect Discord / Discord settings (scrolls to it) | looks at the app you point at |

Headline/explainer strings: 18 new, in all ten languages (`i18n/extra.json`);
"Surprise me", "Analyse now" and the Dictation lines already existed.

Not given a board in this round (candidates, same component): Listening &
calls (rippleScene fits), Memory, Reminders & breaks, Browser & agents,
Permissions, General, System, Home.

## Cost rules and how they are kept

One loop for the whole Settings window: `animate()` in `hub/hero.ts` (every
board, the wardrobe preview, the sidebar and empty-state Groovys).

- **Only while a board is visible:** an `IntersectionObserver` marks each
  canvas; one scrolled out of view is skipped and its backing pixels are
  dropped (`width = height = 0`, made again on return). With nothing visible
  the loop asks for no frame.
- **Only while the window is focused:** after a frame, if
  `document.hasFocus()` is false the loop stops (it used to go on at 2 fps);
  focus, the pointer or a key wakes it. Hidden window (`visibilitychange`):
  stops, as before. Settings closed: the window and its page are destroyed,
  nothing is left.
- **Calm and still:** full rate for 3 s after the last input, then 8 fps, and
  nothing after 20 s untouched (unchanged).
- **Reduced motion** (`prefers-reduced-motion`, i.e. Windows' "Animation
  effects" off): each canvas is drawn once, still (dt 0, the island shown
  open, the cards in place), and again only after a change (`poke()`).
- **Small:** 14–32 particles; board canvases at most 1.5× the screen scale;
  no images, no new WebView, process, timer or worker. The wardrobe preview
  moved from its own loop (4 fps forever while the page was open, focused or
  not) onto the shared one.
- **No extra RAM at idle:** boards exist only inside the Settings window.
  The island (idle 18.6 MB) is untouched.

Tests: `tests/boards.test.mjs` (drawn while on screen and focused; stops on
blur and comes back with a poke; off screen not drawn, pixels given back, the
loop stops; reduced motion draws once; particle counts; the phrase envelope).

## Memory

The CI step "Idle with Settings open…" (`scripts/settings-idle-test.ps1`)
gained phase 5, report only: Settings opened in front on each board page
(dictation, wardrobe, brains, speaking, island, skills, accounts), 10 s each,
the total per page and the highest. The first build of this branch ran it on
the code before the boards (baseline); the second on the boards. Numbers:
see `STATUS.md` (Settings boards).
