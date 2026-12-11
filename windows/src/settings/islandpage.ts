// Island → Layout & tiles, as approved (docs/design/settings-v2/Island, round
// 3D item 3): a live preview of the island, the tiles to show or hide, how it
// looks and when it opens and closes, and the accounts behind its tiles. The
// detailed list (order, sizes, presets, the mail apps) follows below it.

import { Bridge, type MailInbox } from "../core/bridge";
import type { Settings } from "../core/state";
import { AUTO_CLOSE_CHOICES, CLICK_AWAY, nearestChoice } from "../core/autoclose";
import { capsuleAlpha, glassStrength, glassVars } from "../core/glass";
import "../views/glass.css";
import { availablePills, sanitizeDeclared } from "../core/pills";
import { currentTiles, withServices } from "../core/tiles";
import { N_, t } from "../i18n/i18n";
import { clear, h } from "../views/dom";
import { btn, statusPill, toggle } from "../hub/ui";
import { BACKDROPS, BACKDROP_LABELS, DEPTHS, SOFT_BACKDROP_A, parseBackdrop, parseDepth, parseMiniPrefs, type IslandBackdrop, type IslandDepth } from "../core/islandprefs";
import { tileColor, tileMark, tileName, tilesCard } from "./tilesgrid";
import { board, islandScene } from "../hub/board";
import { parseSkin } from "../mochi/skins";
import { minisPreview } from "./minispreview";
import { PILL_H, PILL_REST_RX, PILL_W_MINIS, parseShape, squirclePath, type IslandShape } from "../core/pill";

export const ISLAND_STRINGS = {
  tiles: N_("Tiles"),
  feel: N_("Look and feel"),
  accounts: N_("Accounts"),
  glass: N_("Glass"),
  clear: N_("Clear"),
  balanced: N_("Balanced"),
  frosted: N_("Frosted"),
  solid: N_("Solid"),
  opens: N_("Opens"),
  onHover: N_("On hover"),
  onClick: N_("On click"),
  hoverLine: N_("On hover, after 150 ms"),
  clickLine: N_("When you click it"),
  closes: N_("Closes"),
  upNext: N_("Up next"),
  hello: N_("Good to see you"),
  helloLine: N_("Your tiles, live"),
  connect: N_("+ Connect an account"),
  noAccounts: N_("No accounts yet"),
  signIn: N_("Sign in again"),
  depth: N_("Island depth"),
  depthLine: N_("How far down the screen the open island can reach."),
  compact: N_("Compact"),
  normal: N_("Normal"),
  tall: N_("Tall"),
  minis: N_("Little Groovys"),
  minisLine: N_("Small Groovys in the closed island's corner: one for each running task, and one for each look."),
  minisTasks: N_("Tasks"),
  minisLooks: N_("Looks"),
  shape: N_("Island shape"),
  shapeLine: N_("Classic hangs from the top edge. Pill floats as a small capsule and grows when you use it."),
  classic: N_("Classic"),
  pill: N_("Pill"),
  backdrop: N_("Backdrop"),
  backdropLine: N_("What sits behind the open island's capsules: nothing, a faint glass, or a solid panel."),
  minisAlive: N_("Let them look around"),
  minisAliveLine: N_("They glance around, blink and hop now and then; still while a game or full-screen app runs, on battery saver or with animations off."),
  native: N_("Native island (preview)"),
  nativeLine: N_("The folded island is drawn by Groovy himself, without a web view, so he uses far less memory at rest. The full island opens as before. Takes effect the next time Groovy starts."),
};

/**
 * The Backdrop's preview: the open chat as capsules over the stand-in desktop,
 * with nothing, a faint glass or the solid panel behind them, in the glass
 * chosen above (core/glass.ts capsuleAlpha, the island's own numbers).
 */
function backdropPreview(backdrop: IslandBackdrop, glass: "clear" | "balanced" | "frosted" | "solid"): HTMLElement {
  const cap = (cls: string) => h("i", { class: `hub-cap ${cls}` });
  const scene = h("div", { class: "hub-i-bd-scene", "data-backdrop": backdrop, "data-glass": glass, "aria-hidden": "true" },
    h("div", { class: "hub-i-desk" }, h("div", { class: "hub-i-desk-win a" }, h("i"), h("i"), h("i")), h("div", { class: "hub-i-desk-sun" })),
    h("div", { class: "hub-i-bd-panel" }),
    cap("top"), cap("me"), cap("him"), cap("input"),
  );
  if (glass !== "solid") {
    const v = glassVars("blur", glass);
    scene.style.setProperty("--glass-rgb", v.rgb);
    scene.style.setProperty("--cap-a", String(capsuleAlpha("blur", glass)));
  }
  scene.style.setProperty("--soft-a", String(SOFT_BACKDROP_A));
  return scene;
}

/** A small drawing of each shape for its button: the bar under the edge, or the floating squircle. */
function shapeIcon(shape: IslandShape): SVGSVGElement {
  const NS = "http://www.w3.org/2000/svg";
  const el = document.createElementNS(NS, "svg");
  el.setAttribute("width", "30");
  el.setAttribute("height", "14");
  el.setAttribute("viewBox", "0 0 30 14");
  el.setAttribute("aria-hidden", "true");
  const edge = document.createElementNS(NS, "path");
  edge.setAttribute("d", "M0 0.5H30");
  edge.setAttribute("stroke", "currentColor");
  edge.setAttribute("stroke-opacity", "0.35");
  const body = document.createElementNS(NS, "path");
  // The pill at its folded proportions; Classic as a bar hanging from the edge.
  const k = 26 / PILL_W_MINIS;
  body.setAttribute("d", shape === "pill" ? squirclePath(26, PILL_H * k, PILL_REST_RX * k, (PILL_H * k) / 2, 2, 3.5) : "M4 0H26V6.5Q26 10 22.5 10H7.5Q4 10 4 6.5Z");
  body.setAttribute("fill", "currentColor");
  el.append(edge, body);
  return el;
}

const DEPTH_LABELS: Record<IslandDepth, string> = { compact: ISLAND_STRINGS.compact, normal: ISLAND_STRINGS.normal, tall: ISLAND_STRINGS.tall };

export async function islandPage(settings: Settings, save: () => Promise<void> | void, redrawBelow: () => void, go: (page: string) => void, connected: Record<string, boolean> = {}): Promise<HTMLElement> {
  const root = h("div", { class: "hub-i", "data-own": "" });
  const inboxes: MailInbox[] = (await Bridge.mailInboxes()) ?? [];

  // ── Tiles: the one list (round 3E item 3), made once so an open menu or
  // the focused tile stays as the rest of the page redraws around it ──
  const grid = tilesCard(settings, save, () => {
    draw();
    redrawBelow();
  });

  // The board (Settings boards): the island, small and live, in the chosen
  // style; the glass choice sits in it. Made once: draw() refills it.
  const mini = islandScene();
  const glassSlot = h("div", { class: "hub-board-slot" });
  const top = board({
    page: "island",
    accent: "#7DD3FC",
    second: "#F5F6F8",
    motes: "grid",
    title: t("Your island, live"),
    text: t("Point at the mini island to open it. The glass, the tiles and the timings below change it as you choose."),
    actions: [glassSlot],
    scene: mini,
  });

  const draw = () => {
    clear(root);
    const declared = sanitizeDeclared(settings);
    const cur = withServices(currentTiles(settings), declared.activeIntegrations, declared.mainPill);

    // ── Preview: the board's mini island ──
    const solid = settings.islandStyle === "solid";
    const strength = glassStrength(settings.glassStrength);
    mini.set({
      solid,
      tint: strength === "clear" ? 0 : strength === "frosted" ? 0.75 : 0.4,
      tiles: cur.tiles.slice(0, 8).map((x) => ({ color: tileColor(x), name: tileName(x) })),
    });
    top.poke();
    root.append(top.el);
    // Under the board, the island's own glass (views/glass.css, core/glass.ts)
    // over a stand-in desktop with detail behind it, so Clear, Balanced,
    // Frosted and Solid look here as they do on the island (looks and layout,
    // 2 Dec 2026). The board above already shows Groovy, so no portrait here.
    const shown = cur.tiles.slice(0, 5);
    const shape = parseShape(settings.islandShape);
    const island = h("div", { class: `hub-i-island glass-preview${shape === "pill" ? " pill" : ""}`, "data-glass": solid ? "solid" : strength },
      h("div", { class: "hub-i-words" }, h("span", { class: "hub-i-up", text: t(ISLAND_STRINGS.upNext) }), h("span", { class: "hub-b-name", text: t(ISLAND_STRINGS.hello) }), h("span", { class: "hub-b-detail", text: t(ISLAND_STRINGS.helloLine) })),
      ...shown.map((x) => h("div", { class: "hub-i-mini" }, tileMark(x, 18), h("small", { text: tileName(x).split(" ")[0] }))),
    );
    if (!solid) {
      const v = glassVars("blur", strength);
      island.style.setProperty("--glass-rgb", v.rgb);
      island.style.setProperty("--glass-a", v.a);
    }
    const desk = h("div", { class: "hub-i-desk", "aria-hidden": "true" },
      h("div", { class: "hub-i-desk-win a" }, h("i"), h("i"), h("i")),
      h("div", { class: "hub-i-desk-win b" }, h("i"), h("i")),
      h("div", { class: "hub-i-desk-sun" }),
    );
    root.append(h("div", { class: "hub-i-preview", "aria-label": t("Preview") }, desk, island));

    // ── Look and feel ──
    const seg = h("div", { class: "hub-segmented", role: "radiogroup", "aria-label": t(ISLAND_STRINGS.glass) });
    const current = solid ? "solid" : strength;
    for (const [id, label] of [["clear", ISLAND_STRINGS.clear], ["balanced", ISLAND_STRINGS.balanced], ["frosted", ISLAND_STRINGS.frosted], ["solid", ISLAND_STRINGS.solid]] as const) {
      const b = h("button", { class: id === current ? "on" : "", type: "button", role: "radio", "aria-checked": String(id === current), text: t(label) });
      b.addEventListener("click", () => {
        if (id === "solid") settings.islandStyle = "solid";
        else {
          settings.islandStyle = "glass";
          settings.glassStrength = id;
        }
        void save();
        draw();
        top.react("happy", 0.8);
      });
      seg.append(b);
    }
    const opens = h("select", { "aria-label": t(ISLAND_STRINGS.opens) }, h("option", { value: "hover", text: t(ISLAND_STRINGS.onHover) }), h("option", { value: "click", text: t(ISLAND_STRINGS.onClick) })) as HTMLSelectElement;
    opens.value = settings.openOnHover === false ? "click" : "hover";
    opens.addEventListener("change", () => {
      settings.openOnHover = opens.value === "hover";
      void save();
      draw();
    });
    const closes = h("select", { "aria-label": t(ISLAND_STRINGS.closes) },
      ...AUTO_CLOSE_CHOICES.map((c) => h("option", { value: String(c), text: c === 0 ? t("When I leave") : c === CLICK_AWAY ? t("When I click away") : t("{seconds} s after I leave", { seconds: c }) })),
    ) as HTMLSelectElement;
    closes.value = String(nearestChoice(settings.autoCloseInterval));
    closes.addEventListener("change", () => {
      settings.autoCloseInterval = nearestChoice(Number(closes.value));
      void save();
    });
    const feelRow = (name: string, line: string | null, control: HTMLElement) =>
      h("div", { class: "hub-home-row" }, h("div", { class: "hub-b-text" }, h("span", { class: "hub-b-name", text: name }), line ? h("span", { class: "hub-b-detail", text: line }) : null), control);
    // Island depth (the owner, Dec 2026): applied live, on the screen the island is on.
    const depth = parseDepth(settings.islandDepth);
    const depthSeg = h("div", { class: "hub-segmented", role: "radiogroup", "aria-label": t(ISLAND_STRINGS.depth) });
    for (const id of DEPTHS) {
      const b = h("button", { class: id === depth ? "on" : "", type: "button", role: "radio", "aria-checked": String(id === depth), text: t(DEPTH_LABELS[id]) });
      b.addEventListener("click", () => {
        settings.islandDepth = id;
        void save();
        draw();
      });
      depthSeg.append(b);
    }
    // The island's shape (the owner, Dec 2026): applied live, and the preview above follows.
    const shapeSeg = h("div", { class: "hub-segmented", role: "radiogroup", "aria-label": t(ISLAND_STRINGS.shape) });
    for (const [id, label] of [["classic", ISLAND_STRINGS.classic], ["pill", ISLAND_STRINGS.pill]] as const) {
      const b = h("button", { class: id === shape ? "on" : "", type: "button", role: "radio", "aria-checked": String(id === shape), "data-shape": id },
        h("span", { class: "hub-i-shape" }, shapeIcon(id), h("span", { text: t(label) })));
      b.addEventListener("click", () => {
        if (parseShape(settings.islandShape) === id) return;
        settings.islandShape = id;
        void save();
        draw();
        top.react("happy", 0.8);
      });
      shapeSeg.append(b);
    }
    // Backdrop (the owner's "Floating capsules", Dec 2026): what sits behind
    // the open island's capsules, with a preview over the stand-in desktop.
    const backdrop = parseBackdrop(settings.islandBackdrop);
    const backdropSeg = h("div", { class: "hub-segmented", role: "radiogroup", "aria-label": t(ISLAND_STRINGS.backdrop) });
    for (const id of BACKDROPS) {
      const b = h("button", { class: id === backdrop ? "on" : "", type: "button", role: "radio", "aria-checked": String(id === backdrop), "data-backdrop": id, text: t(BACKDROP_LABELS[id]) });
      b.addEventListener("click", () => {
        if (parseBackdrop(settings.islandBackdrop) === id) return;
        settings.islandBackdrop = id;
        void save();
        draw();
      });
      backdropSeg.append(b);
    }
    const backdropCtl = h("div", { class: "hub-i-backdrop-ctl" }, backdropSeg, backdropPreview(backdrop, solid ? "solid" : strength));
    // Which little Groovys show: tasks on, looks off unless chosen.
    const minis = parseMiniPrefs(settings.islandMinis);
    // A preview of the corner beside them, so each switch shows what it does.
    const previewSlot = h("div", { class: "hub-i-minis-slot" });
    const showPreview = () => {
      clear(previewSlot);
      previewSlot.append(minisPreview(settings.islandMinis, parseSkin(settings.groovyLook)));
    };
    const setMinis = (key: "tasks" | "looks" | "alive", v: boolean) => {
      settings.islandMinis = { ...parseMiniPrefs(settings.islandMinis), [key]: v };
      void save();
      showPreview();
    };
    const minisCtl = h("div", { class: "hub-i-minis" },
      h("label", {}, h("span", { text: t(ISLAND_STRINGS.minisTasks) }), toggle(minis.tasks, (v) => setMinis("tasks", v))),
      h("label", {}, h("span", { text: t(ISLAND_STRINGS.minisLooks) }), toggle(minis.looks, (v) => setMinis("looks", v))),
      h("label", { title: t(ISLAND_STRINGS.minisAliveLine) }, h("span", { text: t(ISLAND_STRINGS.minisAlive) }), toggle(minis.alive, (v) => setMinis("alive", v))),
      previewSlot,
    );
    showPreview();
    clear(glassSlot);
    glassSlot.append(seg);
    const feel = h("div", { class: "hub-card hub-b-list" },
      feelRow(t(ISLAND_STRINGS.shape), t(ISLAND_STRINGS.shapeLine), shapeSeg),
      feelRow(t(ISLAND_STRINGS.backdrop), t(ISLAND_STRINGS.backdropLine), backdropCtl),
      feelRow(t(ISLAND_STRINGS.depth), t(ISLAND_STRINGS.depthLine), depthSeg),
      feelRow(t(ISLAND_STRINGS.minis), t(ISLAND_STRINGS.minisLine), minisCtl),
      feelRow(t(ISLAND_STRINGS.opens), settings.openOnHover === false ? t(ISLAND_STRINGS.clickLine) : t(ISLAND_STRINGS.hoverLine), opens),
      feelRow(t(ISLAND_STRINGS.closes), null, closes),
      feelRow(t(ISLAND_STRINGS.native), t(ISLAND_STRINGS.nativeLine), toggle(settings.nativeIsland === true, (v) => {
        settings.nativeIsland = v;
        void save();
      })),
    );

    // ── Accounts ──
    const accounts = h("div", { class: "hub-card hub-b-list" });
    accounts.append(h("div", { class: "hub-home-row hub-i-none" }, h("span", { class: "hub-b-detail", text: t(ISLAND_STRINGS.noAccounts) })));
    for (const box of inboxes) {
      const name = box.account.kind === "gmail" ? "Gmail" : box.account.kind === "outlook" ? "Outlook" : box.account.kind === "icloud" ? "iCloud Mail" : t("Mail");
      const color = box.account.kind === "gmail" ? "#E5484D" : box.account.kind === "outlook" ? "#2F6FD1" : "#4C8DF6";
      accounts.append(h("div", { class: "hub-i-account" },
        h("span", { class: "hub-i-acc-swatch", style: `background:${color}` }),
        h("div", { class: "hub-b-text" }, h("span", { class: "hub-b-name", text: name }), h("span", { class: "hub-b-detail", text: box.account.email })),
        box.error ? statusPill("warn", t(ISLAND_STRINGS.signIn)) : statusPill("connected"),
      ));
    }
    // The services behind the tiles that are signed in (a key or a hook).
    for (const p of availablePills().filter((p) => connected[p.id] && p.category !== "workspace")) {
      accounts.append(h("div", { class: "hub-i-account" },
        h("span", { class: "hub-i-acc-swatch", style: `background:${p.color}` }),
        h("div", { class: "hub-b-text" }, h("span", { class: "hub-b-name", text: p.name })),
        statusPill("connected"),
      ));
    }
    if (inboxes.length || accounts.childElementCount > 1) accounts.querySelector(".hub-i-none")?.remove();
    accounts.append(h("div", { class: "hub-i-connect" }, btn(t(ISLAND_STRINGS.connect), () => go("accounts"))));

    root.append(h("span", { class: "hub-label", text: t(ISLAND_STRINGS.tiles) }), grid);
    root.append(h("div", { class: "hub-home-two" },
      h("div", { class: "hub-home-col" }, h("span", { class: "hub-label", text: t(ISLAND_STRINGS.feel) }), feel),
      h("div", { class: "hub-home-col" }, h("span", { class: "hub-label", text: t(ISLAND_STRINGS.accounts) }), accounts),
    ));
  };
  draw();
  return root;
}
