import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { GLASS_RGB, glassAlpha, glassStrength, glassVars } from "../src/core/glass.ts";

test("the glass island is see-through: a light tint over the blur, a little more without it", () => {
  const blur = glassAlpha("blur", "balanced");
  const css = glassAlpha("css", "balanced");
  assert.equal(blur, 0.48, "Balanced over a blur: rgba(20,22,28,0.48)");
  assert.ok(css >= 0.78 && css <= 0.82, `no blur: opaque enough (${css})`);
  assert.equal(glassAlpha("solid", "clear"), 1);
});

test("Clear < Balanced < Frosted, and a bright backdrop only raises it so far", () => {
  for (const look of ["blur", "css"]) {
    assert.ok(glassAlpha(look, "clear") < glassAlpha(look, "balanced"));
    assert.ok(glassAlpha(look, "balanced") < glassAlpha(look, "frosted"));
    assert.ok(glassAlpha(look, "balanced", 1) > glassAlpha(look, "balanced"));
    assert.equal(glassAlpha(look, "balanced", 5), glassAlpha(look, "balanced", 1));
    assert.equal(glassAlpha(look, "balanced", Number.NaN), glassAlpha(look, "balanced"));
    assert.ok(glassAlpha(look, "frosted", 1) <= 0.97, "never quite solid");
  }
});

test("an unknown strength is Balanced", () => {
  assert.equal(glassStrength(undefined), "balanced");
  assert.equal(glassStrength("frosted"), "frosted");
  assert.equal(glassStrength("opaque"), "balanced");
});

test("white text keeps 4.5:1 over a white page at every strength (round 3C item 1)", () => {
  // The tint and the white layers over it (views/glass.css, body.glass[data-glass]).
  const css = readFileSync(new URL("../src/views/glass.css", import.meta.url), "utf8").replace(/\r\n/g, "\n");
  const lin = (c) => ((c /= 255) <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  const lum = (rgb) => 0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2]);
  const over = (top, a, under) => top.map((t, i) => a * t + (1 - a) * under[i]);
  for (const strength of ["clear", "balanced", "frosted"]) {
    const at = css.indexOf(`body.glass[data-glass="${strength}"] #island,`);
    assert.ok(at >= 0, strength);
    const rule = css.slice(at);
    const block = rule.slice(0, rule.indexOf("}"));
    // The CSS fallback colour is the one core/glass.ts sends.
    assert.ok(block.includes(`var(--glass-rgb, ${GLASS_RGB[strength].join(", ")})`), `${strength}: style.css and glass.ts agree`);
    // Every white layer on top (the haze), at its brightest.
    const whites = [...block.matchAll(/rgba\(255, 255, 255, ([\d.]+)\), rgba\(255, 255, 255, [\d.]+\)/g)].map((m) => Number(m[1]));
    for (const look of ["blur", "css"]) {
      // Rust raises the boost to 1 over a bright backdrop.
      const a = glassAlpha(look, strength, 1);
      let bg = over(GLASS_RGB[strength], a, [255, 255, 255]);
      for (const w of whites) bg = over([255, 255, 255], w, bg);
      const ratio = 1.05 / (lum(bg) + 0.05);
      assert.ok(ratio >= 4.5, `${look}/${strength}: ${ratio.toFixed(2)}:1`);
    }
  }
});

test("each strength looks its own (owner, 2 Dec 2026: Clear and Balanced looked the same)", () => {
  for (const look of ["blur", "css"]) {
    const [c, b, f] = ["clear", "balanced", "frosted"].map((s) => glassAlpha(look, s));
    assert.ok(b - c >= 0.2 || (look === "css" && b - c >= 0.15), `${look}: Clear is clearly clearer (${c} vs ${b})`);
    assert.ok(f > b, `${look}: Frosted is the most tinted`);
  }
  // Frosted is milky: a lighter tint, not just more of the dark one.
  assert.ok(lumOf(GLASS_RGB.frosted) > 2 * lumOf(GLASS_RGB.balanced));
  assert.deepEqual(glassVars("blur", "frosted"), { rgb: "46, 52, 64", a: "0.64" });
});

const lumOf = (rgb) => rgb.reduce((s, v) => s + v, 0);

test("the Settings preview is drawn by the island's own rules", () => {
  const css = readFileSync(new URL("../src/views/glass.css", import.meta.url), "utf8").replace(/\r\n/g, "\n");
  for (const strength of ["clear", "balanced", "frosted"]) {
    assert.ok(css.includes(`body.glass[data-glass="${strength}"] #island,\n.glass-preview[data-glass="${strength}"] {`), strength);
  }
  // Nothing on the island moves or filters (backdrop-filter is the preview's alone).
  const island = css.replace(/\/\*[\s\S]*?\*\//g, "").split("\n").filter((l) => /animation|transition|filter/.test(l));
  assert.ok(island.every((l) => l.startsWith(".glass-preview")), island.join("\n"));
  const page = readFileSync(new URL("../src/settings/islandpage.ts", import.meta.url), "utf8");
  assert.ok(page.includes("glassVars(") && page.includes("views/glass.css"), "the preview uses the island's tint");
});
