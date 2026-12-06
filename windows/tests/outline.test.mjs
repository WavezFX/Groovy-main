// "Why is there a yellow or goldenish outline round the island?" (owner, Dec
// 2026; docs/ui/island/owner-report-no-minis.png: a 1 px #7b5c26 line all
// round it). That was the Offline state's amber rim, rgba(245, 184, 75, 0.5)
// over black. Nothing Groovy draws on the island's edge may be yellow or
// gold: no outline, border or box-shadow on #island, #island-clip or
// #pill-edge, in any glass, look or state. (Windows 11's own accent-coloured
// window border is turned off in Rust: platform::no_frame_border.)

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const css = ["src/style.css", "src/views/glass.css"].map((f) => readFileSync(new URL(`../${f}`, import.meta.url), "utf8")).join("\n");

/** Every rule as [selector, body], comments dropped. */
function rules(text) {
  const out = [];
  const clean = text.replace(/\/\*[\s\S]*?\*\//g, "");
  const re = /([^{}]+)\{([^{}]*)\}/g;
  let m;
  while ((m = re.exec(clean))) out.push([m[1].trim(), m[2]]);
  return out;
}

/** The colours in a declaration value, as [r, g, b]. */
function colours(value, vars) {
  const out = [];
  value = value.replace(/var\((--[\w-]+)[^)]*\)/g, (_, name) => vars[name] ?? "");
  for (const m of value.matchAll(/rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/g)) out.push([+m[1], +m[2], +m[3]]);
  for (const m of value.matchAll(/#([0-9a-f]{6}|[0-9a-f]{3})\b/gi)) {
    const h = m[1].length === 3 ? [...m[1]].map((c) => c + c).join("") : m[1];
    out.push([0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)));
  }
  return out;
}

/** Yellow, amber or gold: a saturated hue between orange and yellow-green. */
export function goldish([r, g, b]) {
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  if (max < 40 || max - min < 0.3 * max) return false;
  let hue;
  if (max === r) hue = (60 * ((g - b) / (max - min)) + 360) % 360;
  else if (max === g) hue = 60 * ((b - r) / (max - min)) + 120;
  else hue = 60 * ((r - g) / (max - min)) + 240;
  return hue >= 25 && hue <= 70;
}

test("the gold test knows gold from Groovy's other colours", () => {
  assert.ok(goldish([123, 92, 38]), "the owner's outline colour");
  assert.ok(goldish([245, 184, 75]));
  assert.ok(goldish([245, 165, 36]), "--amber");
  assert.ok(!goldish([70, 235, 120]), "conversation green");
  assert.ok(!goldish([255, 255, 255]));
  assert.ok(!goldish([20, 22, 28]));
});

test("nothing draws a gold line round the island", () => {
  const vars = {};
  for (const m of css.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) vars[m[1]] ??= m[2];
  const edge = /^(outline|outline-color|border|border-color|box-shadow|stroke)$/;
  const bad = [];
  for (const [selector, body] of rules(css)) {
    // The island's own box and its edge drawings, not the buttons inside.
    const mine = selector.split(",").some((s) => /#(island|island-clip|pill-edge)(?![\w-])(\.[\w-]+|::?[\w-]+|\[[^\]]*\])*\s*$/.test(s.trim()));
    if (!mine) continue;
    for (const decl of body.split(";")) {
      const [prop, ...rest] = decl.split(":");
      if (!prop || !edge.test(prop.trim())) continue;
      for (const c of colours(rest.join(":"), vars)) if (goldish(c)) bad.push(`${selector} { ${decl.trim()} }`);
    }
  }
  assert.deepEqual(bad, []);
});

test("the Offline state is a small neutral dot, not a rim", () => {
  assert.doesNotMatch(css, /data-run="offline"\]\s*#island\s*\{[^}]*outline/);
  assert.match(css, /data-run="offline"\]\s*#island-clip::after/);
});

test("Windows 11's accent border is turned off on every frameless window (Rust)", () => {
  const read = (f) => readFileSync(new URL(`../src-tauri/src/${f}`, import.meta.url), "utf8");
  assert.match(read("platform/mod.rs"), /DWMWA_BORDER_COLOR: u32 = 34/);
  assert.match(read("platform/mod.rs"), /DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE/);
  assert.match(read("lib.rs"), /platform::no_frame_border\(win\)/);
  assert.match(read("desktop.rs"), /no_frame_border\(&win\)/);
  for (const f of ["native_island/win.rs", "screen/draw_win.rs", "screen/circle_win.rs", "island_sleep.rs", "glass.rs"]) {
    assert.match(read(f), /no_frame_border_hwnd\(hwnd\.0 as isize\)/, f);
  }
});
