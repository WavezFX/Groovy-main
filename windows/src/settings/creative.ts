// Settings → General → Creative apps (round 8, FIXES_ROUND8.md item 4): the
// apps found on this PC from the app-definition list, what Groovy can do with
// each, and the owner's own list to add apps (Blender, OBS… or anything with
// project files and an export folder). One look when the page opens or on
// "Look again"; nothing runs otherwise.

import { Bridge } from "../core/bridge";
import { parseCreative } from "../core/creative";
import { t } from "../i18n/i18n";
import { clear, h } from "../views/dom";
import { errorText } from "../views/toast";

export function creativeSection(): HTMLElement {
  const list = h("div", { class: "capps" });
  const message = h("div", {});
  const where = h("div", { class: "hint" });
  const again = h("button", { text: t("Look again") }) as HTMLButtonElement;
  const edit = h("button", { text: t("Edit the app list") }) as HTMLButtonElement;
  async function draw() {
    again.disabled = true;
    const s = parseCreative(await Bridge.creativeState());
    again.disabled = false;
    clear(list);
    const sorted = [...s.apps].sort((a, b) => Number(b.installed) - Number(a.installed));
    for (const a of sorted) {
      list.append(h("div", { class: `capp${a.installed ? " found" : ""}` },
        h("span", { class: "capp-mark", "aria-hidden": "true", text: a.installed ? "✓" : "–" }),
        h("div", { class: "capp-body" },
          h("b", { text: a.name }),
          h("span", { class: "hint", text: a.installed ? a.allows : t("Not found on this PC") }),
        ),
      ));
    }
    where.textContent = s.listPath ? t("Your own list: {path}", { path: s.listPath }) : "";
  }
  again.addEventListener("click", () => void draw());
  edit.addEventListener("click", () => {
    clear(message);
    void Bridge.creativeEditList().then(
      () => message.append(h("div", { class: "notice ok", text: t("Add an app to the list, save it, then press Look again.") })),
      (e) => message.append(h("div", { class: "notice err", text: errorText(e) })),
    );
  });
  void draw();
  return h(
    "section",
    { id: "creative" },
    h("h2", { text: t("Creative apps") }),
    h("div", { class: "hint", text: t("Groovy finds these apps, their recent projects and their exports, and opens them by voice: “open FilmCraft”, “open my last EffectCraft project”, “where's my last export?”. It looks only while the Creative apps tile is on screen or you ask, and never changes the apps' files.") }),
    message,
    list,
    where,
    h("div", { class: "row" }, edit, again),
  );
}
