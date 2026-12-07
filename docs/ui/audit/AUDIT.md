# Island UI audit (before the redesign)

Branch `groovy-ai-ui-audit`, from `groovy-ai-phase2` 36b1dae. Research only: **no app code changed.**

- Pictures of every island view today: [`groovy/`](groovy/), named `<nn>-<view>-<glass>.png` (2×) and
  `…@1x.png` (real size), Pill shape, Balanced and Solid glass, over a stand-in dark desktop.
  Rebuild them with [`harness.vite.mjs`](harness.vite.mjs) + [`capture.mjs`](capture.mjs) (a pretend
  backend swapped in at build time; no app file touched). PNGs are palette-reduced to keep the repo small.
- Coucou studied and written up in [`COUCOU_NOTES.md`](COUCOU_NOTES.md) (MIT code; its art is not ours,
  so no Coucou image is stored here).
- Token counts below come from [`tokens.py`](tokens.py) over `style.css`, `views/glass.css`, `views/toast.css`.

## One-page summary

**What's good already.** The skeleton is right: character in a left gutter, a card per state, capsule
buttons, state washes, a real motion system (`--ease-out`, `--motion-*`), named greys (`--ink`, `--dim-*`).
Groovy started from the same CSS as Coucou, so its bones are sound.

**What's wrong, in order of how much it hurts the look:**

1. **Glass made the greys unreadable.** Coucou's greys were tuned for a black island and a `#141518`
   card. On Balanced glass the card is ~`#2B2D33`, and over the indigo chat wash ~`#434461`. Measured:
   `--dim-3 #6B7079` (placeholders, sublines, model chip, timestamps) is **2.8:1** on the glass card and
   **1.9:1** over the wash (needs 4.5); reply text `#B0B5BE` drops to 4.6:1. Solid is fine (8.9:1).
2. **No type/spacing/radius scale.** 15 font sizes (8–20 px, with 9.5/10.5/11.5/12.5 half-steps),
   5 weights (800 used 16× for small labels), 10 line-heights; 21 radii; 17 gaps; 26 paddings;
   23 durations; **82 hex colours + 91 rgba values** in CSS plus 54 hex literals in the island's TS and
   70 inline `.style.` writes. Only colours and motion have variables.
3. **Corners are not concentric and not the same shape.** The island is a squircle (`superellipse(1.5)`,
   r32) but the card inside is a circular r20 at a 10 px inset (concentric would be r22, squircle), the
   input r12, chips r999, tiles ~r10. The double frame (island edge + card edge, both lit) reads as a
   box in a box.
4. **Icons from four families.** Filled header glyphs next to an outlined speaker and a bold gear;
   coloured brand squares on tiles; **emoji** as icons (`🔊 game-night`, `✉ Outlook`, `🎧 📋 🎬 🌐 📁`
   fallbacks); text glyphs (`♪ ✓ ★`). Sizes 10–20 px with no rule.
5. **Things get cut off.** Mail pop-up title overlaps its line; brain offer overflows the top; wardrobe
   and reminders input clipped at the bottom; tile titles ellipsize at 6–8 characters ("Midnight …",
   "Mail · 3 u…"); system tile's "58 MB / 400 MB" runs into the edge.
6. **The chat is a keyhole.** The log is 518 × 81–120 px; a code block fills it. The avatar floats
   mid-card, the model chip floats above the input, four equal round buttons compete with Send, and
   the empty chat is 60 % blank.
7. **The look (Night/Ember/Frost) changes only the character.** Accents and washes stay indigo/green
   whatever he wears, so the island never feels like *his*.

**Biggest wins overall:** (a) one token file (type, space, radius, surface, motion) and a pass replacing
literals; (b) re-tune greys per glass strength so text sits on a known dark; (c) one icon set at three
sizes, no emoji; (d) concentric squircle radii; (e) a chat redesign (directions at the end).

---

## The chat page

### 01 Empty — [balanced](groovy/01-chat-empty-balanced.png) · [solid](groovy/01-chat-empty-solid.png)
- 60 % of the card is empty; nothing suggests what to ask (Coucou at least shows the provider chip on top).
- Model chip sits alone above the input, right-aligned, 10.5 px `--dim-3`: 2.8:1, looks disabled.
- Four 28 px circles (look, dictate, call, send) at equal weight; glyphs inside are ~10 px, too small.
- Indigo wash pools behind the input regardless of look.
- **Wins:** 2–3 suggestion chips + the model chip at the top-left of the log; shrink tools to 18 px grey
  glyphs inside the field, Send the only filled circle; wash follows the look's accent.

### 02 Short conversation — [balanced](groovy/02-chat-short-balanced.png)
- User bubble → reply gap (6 px) equals reply → next user gap: turns don't group.
- Avatar is vertically centred in the card, so it's next to no message in particular.
- Reply 12.5 px `#B0B5BE` vs bubble 12.5 px `#F1F2F4`: the user's words outrank the answer.
- **Wins:** 4 px inside a turn, 12 px between turns; reply text one step brighter than now (`--ink-2` at
  ~85 %); avatar pinned bottom-left next to the latest reply.

### 03 Long conversation, code and list — [bottom](groovy/03-chat-long-balanced.png) · [code block](groovy/03b-chat-long-code-block-balanced.png)
- Log viewport ~120 px tall: a 9-line code block can't be seen whole; no "jump to latest".
- Code font (Cascadia ~13 px) is *bigger* than body text; lines wrap instead of scrolling; no language
  label; the copy button sits on top of the first code line.
- Numbered list markers are grey 12.5 px, bullets are plain dots; spacing above "Why this helps:" is 6 px.
- **Wins:** let the island grow taller for chat (or a "focus" height); mono 11.5/17 with horizontal
  scroll and a header row (language · copy); 8 px before a block, 4 px between list items.

### 04 Thinking — [balanced](groovy/04-chat-thinking-balanced.png) · 05 Streaming — [balanced](groovy/05-chat-streaming-balanced.png)
- The dots are three 5 px grey dots: fine, but the character's purple "thinking" badge is the only
  other sign; the Send button stays white and looks clickable while disabled.
- Streaming text has no caret or soft fade on the newest words, so it looks frozen between tokens.
- **Wins:** Send → Stop (square) while busy; a 2 px caret at the end of streamed text; dots in the accent.

### 06 Error — [balanced](groovy/06-chat-error-balanced.png)
- The error leaves the chat for the generic note view: the conversation disappears, the message is 13 px
  **bold white** with no red, no title/body split and no action ("Open Settings" must be typed by hand).
- **Wins:** show it inline as the last reply in a red-washed row with a "Fix in Settings" button; keep
  the conversation.

### 07 Approval inside chat — [balanced](groovy/07-chat-approval-balanced.png) · [solid](groovy/07-chat-approval-solid.png)
- "Allow once" is a bright green capsule here, but the agent approval card (view 25) uses white for
  Allow: two looks for the same job. No keyboard hints (the agent card has `Y`/`N`).
- What will happen ("Move 14 files") is not shown; only the buttons.
- **Wins:** reuse the agent approval row (command chip + Deny/Allow with keys, amber wash); one primary style.

### 33 Voice call in chat — [balanced](groovy/33-call-strip-balanced.png) · 41 Model picker — [balanced](groovy/41-model-picker-balanced.png)
- The call adds a second input-like row above the input plus a green badge in the header: three places say
  "call". The placeholder reads as an error ("This build of Groovy has no speech engine.") in grey.
- Picker: provider chips each have their own colour dot; the open panel is a darker box with a third
  border style.
- **Wins:** the call replaces the input row (caption + mute + hang-up); the picker is a pop-over list anchored
  to the model chip.

## Tiles and grown tiles

| View | Problems | Biggest wins |
|---|---|---|
| **10 Tiles** [img](groovy/10-home-tiles-balanced.png) | Titles cut at ~8 chars; emoji in "🔊 game-…"; music tile alone is green-tinted with a 26 px pause button that's bigger than any other control; the left "Up next" card is 50 % empty with 3 grey buttons of different widths in 2 rows; page dots overlap the card's bottom edge. | Titles 12/600 single line with subline 10.5; brand squircle 20 px on every tile; Up-next buttons in one row; dots below the card. |
| **11 Page 2** [img](groovy/11-home-tiles-page2-balanced.png) | "Not set up" tiles look the same as live ones; the dashed "+" tile is a different shape language. | Unset tiles at 50 % with a small "Set up" link; "+" as a quiet ghost tile. |
| **12 Music** [img](groovy/12-tile-music-balanced.png) | Green card on grey card; 3 transport sizes; back button bottom-left while other grown tiles put it top-left. | One header row (Back · title · actions) for every grown tile. |
| **13 Mail** [img](groovy/13-tile-mail-balanced.png) | Avatar letters in 5 colours; unread dot blue (not the accent); times in 12 h with leading zero; last row cut. | Unread = bold + accent dot; rows 36 px; fade-out instead of a hard cut. |
| **14 Reminders + music strip** [img](groovy/14-tile-reminders-with-music-strip-balanced.png) | Times clipped ("08:30 F"), add field cut at the bottom; music strip is a second green card. | Two-line rows (text / time); strip as a slim neutral column. |
| **15 System** [img](groovy/15-tile-system-balanced.png) | Four bar colours; "Top apps" header with nothing under it; text overruns. | Bars in one accent with red only over 85 %; hide empty sections. |
| **16 Clipboard** [img](groovy/16-tile-clipboard-balanced.png) | Every item bold 600; rows are buttons with r8 while the card is r12. | Body weight, mono for code-like clips, 2-line max. |
| **17 Discord** [img](groovy/17-tile-discord-balanced.png) | Mute/Deafen huge vs Leave call small red; members row overlaps the channel chip; 3 button styles. | Members as a row of avatars; Mute/Deafen as icon toggles; Leave as the one red button. |
| **18 Creative** [img](groovy/18-tile-creative-balanced.png) | Same header issues; file sizes and app names compete. | Shared list-row component (icon · name · meta). |
| **19 Instagram** [img](groovy/19-instagram-on-tiles-balanced.png) | Sender handle truncates to "maya.dra…"; pink brand square vs the app's palette. | Sender 12/600, preview 10.5, brand mark tinted at 20 %. |

## Notices, pop-ups and strips

| View | Problems | Biggest wins |
|---|---|---|
| **20 Mail pop-up** [img](groovy/20-mail-popup-balanced.png) | Title and body overlap (line-height ~1), emoji "✉" label, Open is a bright blue never used elsewhere. | Same layout as the notice (21) with the mail brand mark; primary = white. |
| **21 Notice** [img](groovy/21-notice-balanced.png) | Good structure; but blue primary again and a 10 px "Groovy" label in a third grey. | Accent primary per look; label 10.5/500 `--dim`. |
| **22 Reminder due** [img](groovy/22-reminder-due-balanced.png) · **23 Break** [img](groovy/23-break-due-balanced.png) | Same job, two layouts (break has a title + body, reminder only a title); the same buttons sit under text of a different size and weight. | One "nudge" card: title 14/600, body 12, two capsules. |
| **31 Dictation** [img](groovy/31-dictation-balanced.png) · **32 strip** [img](groovy/32-dictation-strip-balanced.png) · **34 Hey Groovy** [img](groovy/34-hey-groovy-answer-balanced.png) · **35 Recording** [img](groovy/35-recording-balanced.png) | The live badge is a separate green-outlined capsule floating next to the folded pill; in the open island it squeezes into the header next to the gear. Long answers (34) are one 11 px line. | The live state *becomes* the folded pill's content (dot · label · clock · stop), and the header slot is reserved for it. |
| **36 Folded with minis** [img](groovy/36-folded-minis-balanced.png) | Minis wrap 3 + 2 with uneven gaps, antenna dots clip at the top edge, no labels at rest (only on hover). | One row, 14 px gap, 2 px top margin; a name label on hover with 120 ms fade. |

## Agent views and other states

| View | Problems | Biggest wins |
|---|---|---|
| **24 Overview** [img](groovy/24-agents-overview-balanced.png) | Tabs row ("Home · Claude Code · Codex") is a third tab style; steps list grey on grey; "3/3" counter in the far corner; big empty bottom half. | Steps as the ticker list with ✓/spinner icons from one set; tabs as the header capsule style. |
| **25 Approval** [img](groovy/25-approval-balanced.png) | Good (closest to Coucou). Wash colour is orange-on-glass and muddy on Balanced. | Wash opacity per glass strength. |
| **26 Question** [img](groovy/26-question-balanced.png) | Options are r999 chips but "Answer in terminal" is a grey link on the same line, easy to miss; option descriptions are lost. | Options as rows with their description when ≤ 3. |
| **27 Error** [img](groovy/27-agent-error-balanced.png) · **28 Finished** [img](groovy/28-agent-finished-balanced.png) | Fine skeleton; the red detail line (`--red-text`) sits on a red wash and loses contrast. | Error detail in `--ink-2`, only the title red. |
| **29 Empty** [img](groovy/29-empty-balanced.png) | Matches Coucou; "Ask Claude" names a provider the user may not use. | "Ask Groovy". |
| **30 Quick settings** [img](groovy/30-quick-settings-balanced.png) | Switches on the left for two rows, labels on the left for the other two; the close-delay segmented control is 6 grey words; "No AI yet" in pink. | Rows: label left, control right, 36 px tall, hairline-free spacing. |
| **37 Brain offer** [img](groovy/37-brain-offer-balanced.png) | Title wraps to 2 lines at 14/700 and overflows the card's top. | Short title + body; card grows. |
| **38 Upload** [img](groovy/38-upload-balanced.png) · **39 Confused** [img](groovy/39-confused-balanced.png) | Fine. Dashed drop border is the only dashed line besides the "+" tile. | Keep; use the accent for the drop glow. |
| **40 Wardrobe** [img](groovy/40-wardrobe-balanced.png) | 14 swatches in a row wrap and get clipped at the bottom; "Remove all" at 2:1 contrast. | Scroll row with fade edges; card grows to fit. |
| **42/43 Looks** [ember](groovy/42-chat-short-look-ember-balanced.png) · [frost](groovy/43-chat-short-look-frost-balanced.png) | Only the character changes. | Accent tokens per look (below). |

---

## Proposed design tokens

One file (`src/tokens.css`), everything else uses only these.

**Type** (Segoe UI Variable; weights 400/500/600 only, 700 for display):

| Token | Size / line | Weight | Use |
|---|---|---|---|
| `--t-micro` | 10 / 12 | 600, +0.04em caps | section labels ("UP NEXT"), keys |
| `--t-meta` | 10.5 / 14 | 500 | times, sublines, chips |
| `--t-small` | 11.5 / 16 | 400–500 | tile sublines, secondary text, buttons |
| `--t-body` | 13 / 19 | 400 | chat replies, card text |
| `--t-title` | 14 / 19 | 600 | card titles, tile titles when grown |
| `--t-display` | 17 / 22 | 700 | empty/error headlines |
| `--t-mono` | 11.5 / 17 Cascadia | 400 | code, commands, paths |

**Spacing** (4-pt): `--s-1 2` · `--s-2 4` · `--s-3 8` · `--s-4 12` · `--s-5 16` · `--s-6 24` · `--s-7 32`.
6 px allowed only inside controls (icon-to-label). Character gutter = 84 px (a named token, not a magic number).

**Radii** (all `corner-shape: superellipse(1.5)` where supported; inner = outer − inset):
`--r-island 32` → card at inset 10: `--r-card 22` → controls at inset 10: `--r-field 12` → `--r-row 8` →
`--r-tiny 4` (inline code, keys). Capsules (`999`) only for buttons and chips. Folded pill keeps its own.

**Surfaces / elevation** (per glass strength, so text always sits on a known dark):

| Level | Solid | Balanced | Clear / Frosted |
|---|---|---|---|
| `--surface-0` island | `#000` | glass | glass |
| `--surface-1` card | `#141518` | `rgba(10,11,14,.55)` over the blur | `.65` / `.45` |
| `--surface-2` control, bubble | white 7 % | white 9 % | white 10 % |
| `--surface-3` hover / pressed | white 12 % | white 14 % | white 16 % |
| `--surface-sunk` code, inputs | `#0D0E12` | `rgba(0,0,0,.35)` | `rgba(0,0,0,.4)` |
| edge | one 1 px white 8 % line on the island only; cards have none | | |

Text greys: `--fg-1 #F5F6F8` · `--fg-2 #C5C8CD` (was `#B0B5BE`) · `--fg-3 #9398A1` (lowest for any readable
text, ≥ 4.5:1 on every surface-1) · `--fg-4 #6B7079` only for disabled/decoration.

**Accent per look** (used for: primary button fill when not white, focus ring, unread dot, active tab
indicator, progress, typing dots, the chat wash; never for body text):

| Look | `--accent` | `--accent-soft` (wash, 35 %) | `--on-accent` |
|---|---|---|---|
| Night | `#818CF8` indigo | `rgba(129,140,248,.35)` | `#0B0C0E` |
| Ember | `#F29B38` amber | `rgba(242,155,56,.35)` | `#0B0C0E` |
| Frost | `#38BDF8` sky | `rgba(56,189,248,.35)` | `#0B0C0E` |

State colours stay fixed across looks: `--ok #34D399`, `--warn #F5A524`, `--bad #F4505E`, `--info #22D3EE`.
Brand colours appear only inside the 20 px brand mark.

**Icons:** one stroke set (the existing `hub/ui.ts` `icon()` 24-grid), 1.75 px stroke, sizes `--i-s 12`,
`--i-m 16`, `--i-l 20`; header uses 16 in a 28 px hit area; filled variant only for the active tab.
No emoji or text glyphs as icons. Brand marks: 20 px squircle, r6.

**Motion** (keep `--ease-out`; add): `--ease-spring cubic-bezier(.34,1.3,.64,1)` for geometry only;
`--d-instant 90ms` (press), `--d-fast 140ms` (hover, fade), `--d-base 220ms` (view cross-fade = existing
`--motion-page`), `--d-geo 280ms` (island = `--motion-island`), `--d-slow 420ms` (wash colour change).
Rules: geometry springs, content fades; a view change is fade-out 90 ms → fade-in 140 ms with a 4 px rise;
nothing loops at rest; all of it off under reduced-motion.

---

## Three directions for the chat page

```
A  Calm glass                     B  Bold cards                     C  Minimal terminal
┌───────────────────────────┐    ┌───────────────────────────┐    ┌───────────────────────────┐
│ ⌂ 💬 +              ⚙ 🔊  │    │ ⌂ 💬 +              ⚙ 🔊  │    │ ⌂ 💬 +              ⚙ 🔊  │
│      ● Opus 5 ▾           │    │ ┌ you ──────────────────┐ │    │ › what's on this pm?      │
│           ( user words )  │    │ │ what's on this pm?    │ │    │   two things: review 2pm, │
│ ◉  reply text, no box,    │    │ └───────────────────────┘ │    │   Sam 4:30. remind you?   │
│    13/19, fg-2            │    │ ◉┌ Groovy ──────────────┐ │    │ › yes                     │
│    ┌ ts ─────────── ⧉ ┐   │    │  │ two things… [Remind] │ │    │   done ✓                  │
│    │ code, sunk       │   │    │  └──────────────────────┘ │    │ ◉ › _               opus ↵│
│ ┌ Ask anything…  🎙 ◯↑ ┐  │    │ [suggest] [suggest]   ◯↑ │    └───────────────────────────┘
└───────────────────────────┘    └───────────────────────────┘
```

**A · Calm glass** (closest to Coucou, least risk). Replies stay unboxed text at `--t-body`/`--fg-2`;
only the user gets a pill. Model chip moves to the top of the log. One quiet field (`--surface-sunk`,
r12) with tools as 16 px grey icons inside it and a single accent Send. Character pinned bottom-left
beside the latest reply. Wash = the look's accent, 35 %, behind the field only. Island grows to ~360 px
for chat. *Changes:* layout of chip/avatar/input, greys, wash, sizes; no new components.

**B · Bold cards.** Every turn is a card (`--surface-2`, r12): user cards right with a small "you" label,
Groovy's left with his mini face as the avatar on each card. Actions (approval, reminders, "copy",
"open") live as buttons on the card that produced them; approval cards get the amber wash. Suggestion
chips sit above the input when the chat is empty. *Changes:* new turn-card component, per-message
avatar, inline actions; most visual, uses more height (best with a taller island).

**C · Minimal terminal.** No bubbles, no wash. Left-aligned transcript, user lines prefixed by a `›` in
the accent, replies indented 12 px in `--fg-2`, code in `--t-mono` flush with the text. Input is a single
line at the bottom with the model name and `↵` hint at the right; tools hide behind `/` commands. The
character shrinks to a 28 px head at the input. *Changes:* strips decoration; densest (≈ 2× the text per
height), very calm, suits the coding audience; weakest for the playful side of Groovy.
