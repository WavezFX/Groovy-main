# Coucou's design system, in our own words

Studied 2026-12-07 from a shallow clone of github.com/Louis-CFM/coucou (deleted afterwards).

**Licence.** The code is MIT (`LICENSE`). `LICENSE-ASSETS.md` keeps the names "Coucou" and "Mochi", the
Mochi character, the icons, the sounds and every image/GIF/video in `docs/media/` and `design/` as the
author's property. So: ideas, layout rules and numbers are fine to learn from; **no Coucou picture, icon,
sound or character goes in this repo**. Reference images were looked at in `/tmp` only. The wireframes
below are drawn by us.

What we read: the Mac app's SwiftUI views (`NotchBuddy/Sources/App/IslandViewContent.swift`,
`IslandRootView.swift`, `ChatMarkdownView.swift`, `CoucouKit/IslandTypes.swift`), its Windows web
port's `style.css` (Groovy's own `style.css` started from the same file, so many numbers match), the
README, and the official screenshots (`docs/media/*.png`, `windows/screenshots/*.png`,
`design/captures/*.png`).

## The system

| Area | What Coucou does |
|---|---|
| **Fonts** | The platform UI font (SF on Mac, the system stack on Windows), monospace only for commands, paths and code. One "rounded" design used sparingly for numbers. No display font. |
| **Type scale** | Small and tight: almost everything is 10–13 pt. Counted in the Mac views: 11 (296 uses), 12 (235), 13 (121), 10 (121), 12.5 (113), then a long tail. In practice four jobs: **meta 10–10.5**, **secondary 11–11.5**, **body 12.5–13**, **headline 14–15** (rarely 20 for a big number). |
| **Weights** | Semibold is the default for anything you read first (296 uses), bold for headlines (139), medium for chips and secondary labels (115); regular almost only for long reply text. Hierarchy comes from weight + grey level, not from size jumps. |
| **Spacing** | Roughly a 2-pt grid used as 4/6/8/10/12/16 (spacing 8, 6 and 10 are the three most common; padding 6, 12, 8, 10). Content in an open island starts at a fixed left gutter (~84–108 pt) that belongs to the character. |
| **Radii** | Island 22 open / 14 closed; cards 20; input fields and bubbles 12; code blocks and small rows 8–9; inline code 4; chips and buttons are capsules. Every nested shape is smaller than its parent by about its inset. |
| **Surfaces** | Three dark levels and nothing else: the island is **pure black** (so on a Mac it melts into the notch), cards are a flat near-black `#141518`, controls and bubbles are **white at 5–13 % opacity** on top. Code blocks go *darker* than the card (`#0D0E12`) with a 1 px white-8 % outline. No blur, no translucency; depth comes from these steps alone. |
| **Colour** | Greys do the work: text `#F5F6F8` → `#C5C8CD` → `#8E939C` → `#6B7079` (the four most used colours after white). Colour is reserved for **meaning**: red error, amber "needs you", green done, cyan/indigo info, the provider's own dot. A card gets a soft **radial wash** of its state colour coming from the bottom (amber at ~40 %, red/green ~50 %), so the state is felt before it is read. |
| **Borders** | Almost none. Hairlines at white 3–9 %, only to lift a floating island off the desktop (plus a soft shadow) or to edge a code block. Dividers are space, not lines. |
| **Icons** | One family (SF Symbols), mostly 10–12 pt, semibold, monochrome grey; the active tab sits in a capsule. Coloured squares only for third-party brands (Vercel, n8n, GitHub…), always the same squircle size. |
| **Motion** | Two families: springs for anything that changes size or place (response 0.2–0.5 s, damping 0.7–0.86; the island itself ~0.5/0.72), and short ease-outs (0.12–0.2 s) for fades. View changes are a cross-fade (47 `.opacity` transitions); pop-ins scale from ~0.85–0.92 with the fade, anchored to where they come from. Nothing loops except "working" indicators. |
| **Density** | High but calm: one idea per card, at most two buttons plus an "Always"/secondary, generous empty space on the right. The island is wide (640) and short. |

## The chat

```
┌ island (black) ──────────────────────────────────────────────┐
│  ⌂  [💬]  +                                       ⚙   🔊     │  tabs: grey glyphs, active one in a capsule
│ ┌ card #141518, r20 ───────────────────────────────────────┐ │
│ │        (● Claude)                     ← provider chip on  │ │
│ │                          ┌───────────────────┐   top      │ │
│ │                          │ Résume ma journée │ ← user: pill│ │
│ │                          └───────────────────┘  white-13%  │ │
│ │  ┌────┐  plain reply text, no bubble, grey #B0B5BE       │ │
│ │  │char│  • • •  (typing: three 5 pt dots)                 │ │
│ │  └────┘ ┌──────────────────────────────────────────────┐ │ │
│ │         │ Continue…                                (↑) │ │ │ ← one field, r12, white-7 %,
│ │         └──────────────────────────────────────────────┘ │ │   send = white circle only
│ └──────────────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────────────┘
```

- **No assistant bubbles, no avatars per message, no timestamps.** The character sits once in the left
  gutter and *is* the avatar; the reply is plain text in the content column. Only the user's words get
  a pill (white 13 %, r12, 12.5 pt), right-aligned.
- **Provider chip at the top** of the conversation (dot in the provider's colour + name), not floating
  above the input.
- **Input bar is one quiet field** (white 7 %, r12, 13 pt placeholder) with a single high-contrast
  round send button; mic and other tools appear only when they apply, at 18 pt and grey.
- **Markdown**: headings 13–14 semibold/bold in near-white, body 12.5 grey, bullets as tiny grey dots,
  code blocks darker than the card with an 8 r outline and an 11 pt mono; a small copy button in a
  white-6 % 4 r box. A tool action inside chat is a small r8 row at white 5 % with an amber note.
- **Typing** is three grey 5 pt dots pulsing in turn, no label.

## Tiles and cards

- An agent card: coloured status dot + **bold name** + grey role ("Claude Code veut lancer une commande"),
  then the one thing that matters (a command in a mono chip, a question in 15 pt bold, an error in red),
  then capsule buttons. Primary = white capsule with dark text; secondary = white-10 % capsule; the
  keyboard key is shown as a tiny outlined box inside the button (`N`, `Y`).
- The wash says the state: amber approval, cyan question, red error, green finished. The card shape and
  layout stay identical across states, so changing state never moves anything.
- Integration tiles are small rows: brand squircle + name, all the same height, two columns.
- The right edge of the island carries the other sessions as small coloured characters, stacked.

## Empty states

One sentence in bold ("Nothing is running right now."), one grey line saying what you can do, and
**one** white capsule action on the right. The character changes its face to match. Never an empty box.

## What makes it feel polished

1. **Few surfaces, strictly layered**: black → card → white-x %. Text always sits on a known dark, so
   greys stay readable.
2. **Colour means something.** Neutral UI, colour only for state and brand.
3. **Every state uses the same skeleton** (gutter + title line + content + buttons), so views swap with a
   cross-fade and nothing jumps.
4. **Springs for geometry, short fades for content**, never both on the same element at once.
5. **Concentric corners**: inner radius = outer radius − inset, everywhere.
6. **Restraint**: one primary action, short copy, one-line truncation with the full text on hover.

Where Coucou is *not* a model: its numbers are not tokens either (≈ 20 font sizes and ≈ 15 radii in the
Mac code), and its Windows port copies them by hand. Groovy can beat it by naming the scale once.
