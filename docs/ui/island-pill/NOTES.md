# The island pill (branch groovy-ai-island-pill, 5 Dec 2026)

The owner's idea: the island much smaller when not in use, growing smoothly
when used, its look built on squircles (continuous-curvature corners) rather
than plain rounded corners, with room for more later.

## What it is

- **Settings → Island → Look and feel → Island shape: Classic | Pill.** Each
  button carries a small drawing of its shape; the glass preview above the
  row floats with squircle corners when Pill is chosen. Applied live.
- **Pill is everyone's default** (pill move, 6 Dec 2026). A settings file
  can't tell a Classic chosen in Settings from the old default (every save
  wrote "classic"), so every existing install is moved to Pill once
  (`settings::make_pill_default`, flag `pillDefault`); a Classic chosen after
  that stays. A file without the field reads as Pill.
- Classic is untouched: same sizes, same motion, same region and hit test.

## The squircle

- Each corner is a quarter superellipse, `(dx/rx)^n + (dy/ry)^n = 1`, with
  `n = 2^1.5 ≈ 2.83`: exactly CSS `corner-shape: superellipse(1.5)`. For any
  `n > 2` the curvature falls to zero where the corner meets the straight
  side, so the edge never "kinks" from straight to bent (the continuous
  curvature that makes Apple's hardware look expensive; a plain
  `border-radius` jumps from 0 to 1/r there).
- Why 1.5 and not `squircle` (= `superellipse(2)`, n = 4): on a 34 px tall
  capsule n = 4 reads as a boxy rounded rectangle. 1.5 keeps the small pill
  round and still continuous; on the open panel it reads like Classic's 22 px
  corner with a smoother shoulder. Side-by-side renders were compared before
  choosing.
- The folded pill's corners are **wider than tall** (28 / 17 px on a 34 px
  pill), so its ends ease into the long sides instead of a stadium's half
  circles: a squircle capsule. Open, they are 32 / 32.
- Radii follow CSS's rule (if two corners need more than a side, all shrink by
  one factor), so mid-morph shapes (wide and 34 px tall, then growing down)
  stay squircles at every frame.
- **One curve, four places:** `src/core/pill.ts` (page, fallback path, hit
  test), `src-tauri/src/squircle.rs` (window region, cursor hit test, native
  island drawing), CSS `corner-shape`, and their tests, which pin the curve to
  what Chrome 153 actually draws (five rows of a 108 × 34 box, within 0.4 px).

### How it is drawn

- **With `corner-shape` (Chromium 139+; WebView2 follows Edge, and the
  headless Chrome 153 here supports it):** `#island.pill` gets
  `border-radius: rx / ry` (the corners as drawn this frame) and
  `corner-shape: superellipse(1.5)`. Background, all four glass styles' inset
  edge lines and shading, and `#island-clip`'s overflow clip follow the curve.
- **Without it** (feature-detected with `CSS.supports`): `#island` is clipped
  to the same squircle as a `clip-path: path(...)` generated from the current
  size (only while it moves), the glass's inset box-shadows are dropped (they
  would follow a circle and peek out at the corners) and `#pill-edge`, an SVG
  line along the same path with a top-bright gradient, draws the edge
  highlight.
- **Windows' blur and the window region:** the region is the squircle as a
  polygon (`glass::pill_region`, `CreatePolygonRgn`), 8–48 points per corner
  at the monitor's scale (steps under ~2 px, each point within 0.75 px of the
  curve; tested at 100/125/150/200 %). The accent blur, Solid's black, and
  what takes the mouse all stay inside it: no square corner can show through
  blur or borders. A shadow outside the shape would need a region larger than
  the shape (which the accent blur then fills), so the pill's depth is inside
  it: the glass styles' own bottom shading and edge lines, and a faint edge on
  Solid.

## Sizes

| | Classic | Pill |
|---|---|---|
| Folded, no minis | 288 × 32, glued to the top | **62 × 34**, 6 px under the top edge |
| Folded, with minis | 288 × 32 | **112 × 34** (minis 17 px from its right end) |
| Groovy folded | cx 40 | cx 21, centred in the left curve |
| Open / grown tile / live strip | 640 × view height / 700 × 300 / 300 × 40 | the same, all four corners squircles (32 px; the strip 20) |
| Hidden | 184 × 0 | draws in to 37 × 0 |

The window is fitted to the shape plus the 6 px gap (and 2 % width room while
the opening overshoot runs), so the area around a small pill is not covered by
the window at all.

## Hit testing and click-through

- Rust `IslandRect::hit` (island.rs): Classic keeps its rectangle + 14 px
  margin; the pill uses `squircle::contains` with its own 6 px margin, grown
  round with the shape. The margin covers the 6 px gap above it, so pushing
  the cursor against the screen edge over the pill still hovers it; clicks in
  the gap and beside the corners go through to what is underneath (the region
  excludes them). The page's `onCursor` uses the same test (`insideSquircle`),
  and "click outside" uses the shape with no margin.
- Multiple monitors and DPI: the page works in window-logical px; the region
  is built in physical px from the window's own scale factor each time the
  shape or window changes (`glass::reshape`), and the cursor poll divides by
  the window's scale (unchanged code paths). Linux keeps the input-region
  rectangle (the pill's box + 6 px).

## The morph (`morphPlan` in pill.ts, `morphPill` in island.ts)

- **Opening (getting taller):** width leads (0–240 ms) with a soft ~1.8 %
  overshoot (`easeOutSoftBack`), height follows (88–400 ms, ease-out), both
  radii move over the whole 400 ms; the content fades in from 288 ms (a CSS
  `transition-delay`, no timer). Groovy stays inside the outline and drops in
  as it grows.
- **Closing:** content fades out at once (120 ms) and keeps its layout while
  it goes; height folds first (0–248 ms), the width draws in after
  (120–400 ms); Groovy is held inside the shrinking outline.
- Grown tiles use the same order; minis arriving or leaving is one 320 ms
  move. **Reduced motion:** one 120 ms move, no stagger, no overshoot, no
  content delay.
- Everything runs on the island's existing frame loop (`Tracked` curves);
  when the curves settle the loop stops as before: **no frames, timers or CSS
  animation at rest** (tested: the pill's CSS has no animation/transition, the
  morph code no timers).
- Frame cost (headless Chrome, 12 open/close cycles, script time per frame):
  Classic p95 0.9–1.0 ms, Pill p95 0.9–1.6 ms, max 3.0 ms: the same budget.
  The CI frame test (new installs are Pill, so it now measures the pill)
  reports the WebView2 p95 against the 15.7 ms baseline.

## Native island prototype (`--native-island`)

With Pill chosen, the native pill floats 4 px under the edge and is drawn
with the same squircle (`Canvas::squircle`, anti-aliased from
`squircle::distance`, corners in the web pill's 28 / 17 proportion); its hover
band still starts at the screen edge. Classic keeps the bar.

## Pictures

- `before-after-folded.png`: Classic vs Pill folded, each glass (Balanced,
  Clear, Frosted, Solid), the three look minis on.
- `before-after-open.png`, `before-after-grown.png`: open on the tiles and at
  the grown size.
- `morph-open-strip.png`, `morph-close-strip.png`: a frame every 40 ms;
  `morph.gif`: open, hold, close.
- `settings-shape.png`: the Settings row and its preview (Classic, Pill).

Rendered headless (`scripts/pill-screens.mjs`, Chrome 153, a stand-in
desktop, the page's clock and CSS transitions stepped by hand). There is no
window region headless, so the glass looks darker than over a real blur.
On Windows, CI's "The island pill, folded and open (report only)" step
photographs the real window (artifact `island-pill`); from build
47533209282: `ci-pill-folded.png` (the pill over magenta: region, blur and
minis inside the squircle) and `ci-pill-open.png` (clicked open; the click
landed on Groovy, so it opened his wardrobe).

## Moving it (pill move, 6 Dec 2026; pictures in `move/`)

- **Drag** the folded pill (press anywhere on it but the minis, Groovy's face
  included; 5 px before it counts as a drag, so a click still opens it). It
  goes anywhere on any display and snaps within 16 px to the edges, the
  corners and the top edge's centre (6 px from the edge, like the default);
  **Alt** places it freely. A hover-opened island folds into the pill as the
  drag starts. Rust reads the cursor (physical px) and places the window:
  `pill_place.rs` (pure, tested) and `island::drag`.
- **Remembered** in `islandPosition`: the display's `at:` key and the
  pill's centre as fractions of its work area, so it comes back at the same
  place after a restart, a resolution or DPI change or a rearrangement, and
  is clamped onto the island's usual display if that one is gone. Every
  display's size, scale and work area is watched (`current_screen_key`).
- **Opening grows away from the edges** (`pill_place::anchor_for`, with the
  largest open size): downward if it fits below, else upward; centred if half
  the width fits on each side, else from the end nearer an edge. The window is
  placed so that side of the pill stays put (`window_origin`, then kept on
  screen); the page pins the island to the same side of its window with CSS
  (`anchorStyle`), so it never draws a frame at the old place while the
  window grows, and the region (`glass::anchored_left`, bottom-aligned when it
  grows up), the hit test and click-through use the same rectangle
  (`island-anchor` event). The squircle morph is unchanged.
- **Out of the way:** double-click, or right-click → "Move to top centre";
  "Hide for 1 hour" / "Hide until I call Groovy" (the window hides and the
  cursor poll parks; anything that opens the island brings it back); arrow
  keys nudge 8 px (Shift 32) while the folded pill has the keyboard.
- Classic stays top-docked; the native island prototype is drawn at the
  moved place. Dropping it on the top centre of its usual display clears the
  position (as "Move to top centre").
- Pictures: `move/drag-and-open.gif`, `move/frame-strip.png`,
  `move/moved-open.png` (headless, `scripts/pill-move-screens.mjs`: the real
  page, the window played by `#root` from a copy of pill_place.rs's maths);
  `move/rim-before-after.png` (the `.pill` rule that also hit the island).
  On Windows, CI's pill step drags it to the bottom-right corner and opens it
  there (`5-moved-folded.png`, `6-moved-open.png` in artifact `island-pill`;
  from build 47654196807: `move/ci-moved-folded.png`, `move/ci-moved-open.png`).
