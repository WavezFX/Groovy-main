// "F · Floating capsules" (the owner's choice, Dec 2026): the Backdrop
// setting and its migration, the design tokens (text contrast on every glass,
// the scales, motion), the capsules' region and the chat's new height.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { CAPSULE_TINT, GLASS_RGB, capsuleAlpha, glassAlpha } from "../src/core/glass.ts";
import {
  BACKDROPS, CHAT_MAX_H, SOFT_BACKDROP_A, chatHeight, maxChatHeight, maxIslandHeight, parseBackdrop, viewHeight,
} from "../src/core/islandprefs.ts";
import { DEFAULT_SETTINGS } from "../src/core/state.ts";
import { CAPSULE_SELECTOR, measureParts } from "../src/island/capsules.ts";

const read = (p) => readFileSync(new URL(p, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const TOKENS = read("../src/tokens.css");
const CAPS = read("../src/views/capsules.css");
const noComments = (css) => css.replace(/\/\*[\s\S]*?\*\//g, "");

// ── Backdrop ──────────────────────────────────────────────────────────────────

test("Backdrop: None is everyone's default, and an older file moves to it", () => {
  assert.deepEqual(BACKDROPS, ["none", "soft", "solid"]);
  assert.equal(DEFAULT_SETTINGS.islandBackdrop, "none");
  // An older settings file has no backdrop at all; anything unknown is None too.
  for (const old of [undefined, null, "", "glass", 3, {}]) assert.equal(parseBackdrop(old), "none");
  // A choice made in Settings stays.
  assert.equal(parseBackdrop("soft"), "soft");
  assert.equal(parseBackdrop("solid"), "solid");
  // Rust: the same default for a file without the field (settings.rs).
  const rs = read("../src-tauri/src/settings.rs");
  assert.match(rs, /island_backdrop: "none"\.into\(\)/);
  assert.match(rs, /fn every_install_gets_the_floating_capsules_and_a_choice_stays/);
  assert.equal(SOFT_BACKDROP_A, 0.28);
});

test("Backdrop: Settings → Island has the row with its preview, and the island applies it at once", () => {
  const page = read("../src/settings/islandpage.ts");
  assert.match(page, /settings\.islandBackdrop = id/);
  assert.match(page, /backdropPreview\(/);
  const island = read("../src/island/island.ts");
  const apply = island.slice(island.indexOf("  applySettings() {"), island.indexOf("  applySettings() {") + 1200);
  assert.match(apply, /this\.caps\.setBackdrop\(State\.settings\.islandBackdrop\)/);
  // The CSS reads the body's attribute, all three values.
  for (const b of BACKDROPS.filter((b) => b !== "solid")) assert.ok(CAPS.includes(`body[data-backdrop="${b}"] #island.caps`), b);
  assert.ok(CAPS.includes('body[data-backdrop="solid"] {'));
});

// ── Contrast ──────────────────────────────────────────────────────────────────

const hex = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
const lin = (c) => ((c /= 255) <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const lum = (rgb) => 0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2]);
const ratio = (a, b) => {
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
};
const over = (top, a, under) => top.map((t, i) => a * t + (1 - a) * under[i]);
/** glass.rs boost_for: nothing up to a mid-bright backdrop, all of it on a white one. */
const boostFor = (l) => Math.round(Math.min(1, Math.max(0, (l - 0.6) / 0.35)) * 20) / 20;
const token = (name) => {
  const m = TOKENS.match(new RegExp(`--${name}: (#[0-9a-f]{6})`));
  assert.ok(m, name);
  return hex(m[1]);
};

/** Every capsule colour over a grey backdrop from black to white, with the boost Rust would send. */
function* capsules(strength, look) {
  for (let g = 0; g <= 255; g += 3) {
    const a = capsuleAlpha(look, strength, boostFor(g / 255));
    yield { g, bg: over(GLASS_RGB[strength], a, [g, g, g]) };
  }
}

test("tokens: the three text greys keep 4.5:1 on every capsule glass, over any backdrop", () => {
  for (const name of ["fg-1", "fg-2", "fg-3"]) {
    const fg = token(name);
    for (const strength of ["clear", "balanced", "frosted"]) {
      for (const look of ["blur", "css"]) {
        let worst = 99;
        for (const { bg } of capsules(strength, look)) worst = Math.min(worst, ratio(fg, bg));
        assert.ok(worst >= 4.5, `${name} on ${look}/${strength}: ${worst.toFixed(2)}:1`);
      }
    }
    // Solid glass: the capsule is --solid-cap; Backdrop Solid: white 8 % on the black panel.
    assert.ok(ratio(fg, token("solid-cap")) >= 4.5, `${name} on Solid`);
    assert.ok(ratio(fg, over([255, 255, 255], 0.08, [0, 0, 0])) >= 4.5, `${name} on the Solid backdrop`);
  }
  // --fg-4 is decoration only: never a text colour in the capsules.
  assert.ok(!/color: var\(--fg-4\)/.test(noComments(CAPS)));
});

test("tokens: the capsule glass is denser than the island's, still see-through, and rises over a bright backdrop", () => {
  for (const strength of ["clear", "balanced", "frosted"]) {
    const a = capsuleAlpha("blur", strength);
    assert.ok(a >= glassAlpha("blur", strength), strength);
    assert.ok(a < 0.8, `${strength} stays glass (${a})`);
    assert.ok(capsuleAlpha("blur", strength, 1) > a);
    assert.equal(a, CAPSULE_TINT[strength].base);
  }
  assert.equal(capsuleAlpha("solid", "balanced"), 1);
  // The page's own glass (no blur) is never clearer than the island's.
  for (const s of ["clear", "balanced", "frosted"]) assert.ok(capsuleAlpha("css", s) >= glassAlpha("css", s));
});

test("tokens: your words on the accent, errors and approvals keep 4.5:1 in every look", () => {
  const fg1 = token("fg-1");
  const fg2 = token("fg-2");
  const accents = { night: "#818cf8", ember: "#f29b38", frost: "#38bdf8" };
  // Night is :root's; Ember and Frost are body[data-look].
  assert.match(TOKENS, /--accent: #818cf8/);
  assert.match(TOKENS, /body\[data-look="ember"\] \{\n  --accent: #f29b38;/);
  assert.match(TOKENS, /body\[data-look="frost"\] \{\n  --accent: #38bdf8;/);
  const washes = {
    ...Object.fromEntries(Object.entries(accents).map(([k, v]) => [k, [hex(v), 0.24]])),
    bad: [[244, 80, 94], 0.2],
    warn: [[245, 165, 36], 0.18],
  };
  for (const [name, [rgb, a]] of Object.entries(washes)) {
    for (const strength of ["clear", "balanced", "frosted"]) {
      let worst = 99;
      // Your words are --fg-1 on the accent; an error's or an approval's line is --fg-2 too.
      const accent = name in accents;
      for (const { bg } of capsules(strength, "blur")) {
        const washed = over(rgb, a, bg);
        worst = Math.min(worst, ratio(fg1, washed), accent ? 99 : ratio(fg2, washed));
      }
      assert.ok(worst >= 4.5, `${name}/${strength}: ${worst.toFixed(2)}:1`);
    }
  }
  // The text on an accent button (Send, Allow once) is dark: 4.5:1 on all three.
  for (const v of Object.values(accents)) assert.ok(ratio(token("on-accent"), hex(v)) >= 4.5, v);
});

test("tokens: one type scale, a 4-pt spacing, concentric radii", () => {
  const sizes = [...TOKENS.matchAll(/--t-\w+: (\d+) ([\d.]+)px\/(\d+)px/g)].map((m) => [Number(m[1]), Number(m[2]), Number(m[3])]);
  assert.deepEqual(sizes.map((s) => s[1]), [10, 10.5, 11.5, 13, 14, 17, 11.5]);
  assert.ok(sizes.every(([w]) => [400, 500, 600, 700].includes(w)));
  const space = [...TOKENS.matchAll(/--s-\d: (\d+)px/g)].map((m) => Number(m[1]));
  assert.deepEqual(space, [2, 4, 8, 12, 16, 24, 32]);
  const px = (n) => Number(TOKENS.match(new RegExp(`--${n}: (\\d+)px`))[1]);
  assert.equal(px("r-cap-in"), px("r-cap") - px("cap-inset"), "inner radius = outer − inset");
  assert.match(TOKENS, /--corner: superellipse\(1\.5\)/);
  // The capsules use the corner shape, with a fallback where it is missing.
  assert.match(CAPS, /corner-shape: var\(--corner\)/);
  assert.match(CAPS, /@supports not \(corner-shape: superellipse\(1\.5\)\)[\s\S]*?clip-path: inset\(0 round var\(--r-cap\)\)/);
  // No raw pixel font sizes in the capsules: the type tokens only (one 15 px headline aside).
  const fonts = [...noComments(CAPS).matchAll(/font: ([^;]+);/g)].map((m) => m[1]);
  assert.ok(fonts.every((f) => f.startsWith("var(--t-")), fonts.filter((f) => !f.startsWith("var(--t-")).join(" | "));
});

test("motion: content fades 90 / 140 ms, nothing loops at rest, all of it off with reduced motion", () => {
  assert.match(TOKENS, /--d-instant: 90ms/);
  assert.match(TOKENS, /--d-fast: 140ms/);
  assert.match(TOKENS, /--ease-spring: cubic-bezier\(0\.34, 1\.3, 0\.64, 1\)/);
  const reduced = TOKENS.slice(TOKENS.indexOf("@media (prefers-reduced-motion: reduce)"));
  for (const d of ["d-instant", "d-fast", "d-base", "d-geo", "d-slow"]) assert.match(reduced, new RegExp(`--${d}: 0ms`));
  // The only loops: the typing dots, while he thinks, and the drop frame's
  // dashes while a file is over it (neither at rest), not with reduced motion.
  // The capsules' entry (cap-in) runs once.
  const css = noComments(CAPS);
  const loops = [...css.matchAll(/animation: ([^;]+);/g)].map((m) => m[1]).filter((a) => /infinite/.test(a));
  assert.deepEqual(loops, ["typing 0.9s ease-in-out infinite", "dash-march 1.1s linear infinite"]);
  assert.match(css, /#views \.drop-card\.over \.drop-frame rect \{\n  stroke: [^;]+;\n  animation: dash-march 1\.1s linear infinite;/);
  assert.match(css.slice(css.indexOf("@media (prefers-reduced-motion: reduce)")), /\.typing i \{\n    animation: none;/);
  // No backdrop-filter on the island's capsules: Windows' one blur does it (glass.rs).
  assert.ok(!/backdrop-filter/.test(css));
});

// ── Region ────────────────────────────────────────────────────────────────────

test("the capsules' region: cut to the island and the log, empty ones dropped, half-pixel steady", () => {
  const island = { x: 40, y: 6, w: 640, h: 360 };
  const log = { x: 50, y: 60, w: 620, h: 200 };
  const parts = measureParts(island, [
    { x: 210, y: 14, w: 300, h: 32, r: 16 }, // the top bar
    { x: 90, y: 40, w: 300, h: 50, r: 18, clip: log }, // a reply scrolled half out of the log
    { x: 90, y: 300, w: 300, h: 40, r: 18, clip: log }, // one below it: not shown
    { x: 50, y: 310.26, w: 620, h: 44, r: 22 }, // the input
    { x: 700, y: 20, w: 40, h: 40, r: 8 }, // outside the island
  ]);
  assert.deepEqual(parts, [
    [170, 8, 300, 32, 16],
    [50, 54, 300, 30, 15],
    [10, 304.5, 620, 44, 22],
  ]);
  // Rust takes them as they are (glass.rs Part, set_island_parts).
  assert.match(read("../src-tauri/src/lib.rs"), /fn set_island_parts\(app: AppHandle, width: f64, height: f64, parts: Vec<glass::Part>\)/);
});

test("every capsule the CSS draws is in the region's list", () => {
  const rule = CAPS.slice(CAPS.indexOf("/* Every capsule."), CAPS.indexOf("{", CAPS.indexOf("/* Every capsule.")));
  const classes = [...rule.matchAll(/\.([a-z-]+)(?=[,\s]|$)/g)].map((m) => m[1]).filter((c) => !c.endsWith("-view"));
  for (const c of classes) assert.ok(CAPSULE_SELECTOR.includes(`.${c}`), c);
});

// ── The chat's height ─────────────────────────────────────────────────────────

test("the chat grows taller than the other views: 360 on Normal, 300 on Compact, Tall's cap on Tall", () => {
  assert.deepEqual(CHAT_MAX_H, { compact: 300, normal: 360, tall: 640 });
  assert.equal(maxChatHeight("normal", 1080), 360);
  assert.equal(maxChatHeight("compact", 1080), 300);
  assert.equal(maxChatHeight("tall", 1080), maxIslandHeight("tall", 1080));
  // A small screen still caps it (60 % of 500 = 300, never under the compact island).
  assert.equal(maxChatHeight("normal", 500), 300);
  assert.equal(chatHeight(0), 240);
  assert.equal(chatHeight(2), 320);
  assert.equal(viewHeight(240, maxChatHeight("normal", 1080), "normal", { chat: 9 }), 360);
  assert.equal(viewHeight(240, maxChatHeight("normal", 1080), "normal", { chat: 1 }), 280);
  // Rust's window ceiling holds it (island.rs PANEL_MAX_H 720).
  assert.match(read("../src-tauri/src/island.rs"), /PANEL_MAX_H: f64 = 720\.0/);
});
