# Looks and layout (branch groovy-ai-looks-layout, 2 Dec 2026)

Three owner requests: layout presets that never overwrite Custom, island styles that each look their own, and wardrobe fit fixes.

## 1. Layout & tiles: Developer, Everyday and Custom are three saved layouts

**Before:** `islandTiles` held one list. If you picked Developer or Everyday, that preset's tiles replaced the list, so your Custom layout was gone. Any edit to a preset also switched it to Custom without asking.

**Now (the simplest clear model: each layout keeps its own edits):**
- `islandTiles.saved` holds the list for each layout. `tiles` is still the list on the island, so Rust's mail and Discord checks don't change.
- Switching layouts saves the one you leave and brings back the one you pick exactly as you left it. Nothing is ever overwritten.
- An edit (add, hide, move, resize, rename) changes only the layout on the island, and that layout stays selected.
- Developer and Everyday show **Reset to Groovy's Developer/Everyday** once they have been edited. It asks first ("Your Custom layout isn't touched") and resets only that preset. Custom has no reset.
- The first time you open Custom, it starts as a copy of the layout you were on.
- Switching never turns a service back on. If a layout has a tile for a service that was turned off since, that tile is dropped.
- **Migration:** done when the settings are read, with no version bump. Settings saved before `saved` existed put the list that is on the island into its own layout. So an existing Custom layout survives its first preset pick.
- Code: `windows/src/core/tiles.ts` (`applyPreset`, `resetPreset`, `presetEdited`, `parseTiles`) and `windows/src/settings/tilesgrid.ts`. Tests: `windows/tests/tiles.test.mjs` (+5). Strings: 3 new, in all ten languages.
- Screenshot: `layouts-reset.png` (Everyday edited, the reset confirm open).

## 2. Look & feel: four distinct island styles

| Style | Over Windows' blur | Without it (CSS fallback) | Character |
|---|---|---|---|
| Clear | Windows' **plain** blur, dark tint 0.20 | 0.60 | See-through glass, thin bright 1px edge, no sheen, shadowed text |
| Balanced | acrylic, dark tint 0.48 | 0.80 | Medium tint with soft depth: top sheen and a shaded bottom edge |
| Frosted | acrylic, **milky** blue-grey tint 0.64 + white haze | 0.86 | Strong, milky; the backdrop shows only as light and shape |
| Solid | – | – | Opaque black (unchanged) |

- **One set of rules:** `windows/src/views/glass.css` holds them, shared by the island (`body.glass[data-glass]`) and the Settings preview (`.glass-preview[data-glass]`). Both get their tint from `glassVars()` in `core/glass.ts`, so the preview is drawn by the island's own CSS.
- **The preview** sits over a stand-in desktop (windows with lines of text, a sun), so you can see how much shows through. It has the island's shape (square top, rounded bottom). Its `backdrop-filter` stands in for Windows' blur and is used only in Settings.
- **Readability:** the boost Rust adds over a bright backdrop can now be different for each style (Clear goes up to +0.42). White text keeps 4.5:1 over a white page in every style and both looks, haze included (`tests/glass.test.mjs`).
- **Rust (`glass.rs`):** Clear asks for `ACCENT_ENABLE_BLURBEHIND` and the others ask for acrylic. Changing the strength on a blurred island sets the accent again, once. The corner-leak check and the CSS fallback are unchanged. Windows 10 still gets the plain blur.
- **Idle cost:** none. All static CSS: no animation, no timer, no filter on the island (a test checks this).
- **Screenshot:** `island-styles-before-after.png`. Columns: island before, preview before, island after, preview after. This is a browser render, and Windows' blur is simulated there with `backdrop-filter`.
- **Needs a look on a real PC:** how much plain blur and acrylic actually differ on the owner's Windows build.

## 3. Wardrobe fit

I checked every item on every look (Night, Ember, Frost) at stages 0–6 facing front, plus stage 3 turned ±0.5 and nodding ±0.25. All looks share one body shape (`SHAPE`), so the per-look differences are colour and growth art.

Fixes in `windows/src/mochi/outfits.ts` (growth art untouched):
- **Straw sun hat:** brim 1.9 → 1.55 × its edge. It was almost twice his width and ran off the island.
- **Backwards cap:** the peak is shorter (1.75 → 1.5) and bent down, so turned it reads as a peak, not a thin red line.
- **Neck phones:** raised 8 → 3.5 board units. The cups hung below his body. 3.5 is as high as items-check's neck line allows.
- **Antenna:** moved to one side of his head. It stood exactly where his sprout grows, so from stage 2 the leaves hid it.

Checked and left as they are:
- Pirate patch at a strong turn: clipped to his outline, as designed.
- Face items when he nods: within items-check's 2 % lens rule.
- Cloud buddy and bobble beanie meeting the stage 4+ tree: the growth art is fixed by the spec.

**Proof:**
- `windows/scripts/items-check.mjs` passes: 0 problems, the same 210 far-turn warnings as before. Its straw-hat brim factor was updated to match.
- Sheets in `docs/ui/wardrobe/`: `<look>-before.png` and `<look>-after.png` (45 items + none × 11 poses), and `fixes-before-after.png` (the four fixed items, larger).
- Regenerate: `CHROME=… node scripts/wardrobe-sheet.mjs http://127.0.0.1:1420 <out> <tag> [items] [px] [looks]` against `npx vite --port 1420`.
