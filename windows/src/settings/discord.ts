// Settings → Accounts → Discord (round 6, FIXES_ROUND6.md item 5; guided in
// round 8 item 2): four numbered steps, each with a live tick — the Discord
// app is open, the owner's own Discord app (client ID, optional secret) is
// saved, Groovy is approved in Discord, and voice control answers. Groovy
// ships no app and no secret: Discord lets an unapproved app's RPC work only
// for its owner and testers.
//
// The live check (discord_check) runs every 3 s only while this page is on
// screen and the window visible, and stops once everything works or after
// two minutes; "Check again" starts it once more. Nothing runs otherwise.

import { Bridge } from "../core/bridge";
import { nextStep, parseCheck, parseDiscord } from "../core/discord";
import { t } from "../i18n/i18n";
import { clear, h } from "../views/dom";
import { errorText } from "../views/toast";
import { confirmClick } from "./parts";

const PORTAL = "https://discord.com/developers/applications";
const CHECK_EVERY_MS = 3000;
const CHECKS_MAX = 40;

export function discordSection(): HTMLElement {
  const message = h("div", {});
  const say = (text: string, ok: boolean) => {
    clear(message);
    if (text) message.append(h("div", { class: ok ? "notice ok" : "notice err", text }));
  };
  const next = h("div", { class: "hint dsetup-next", role: "status", "aria-live": "polite" });
  const id = h("input", { type: "text", inputmode: "numeric", placeholder: t("Client ID"), "aria-label": t("Client ID"), autocomplete: "off", spellcheck: "false" }) as HTMLInputElement;
  const secret = h("input", { type: "password", placeholder: t("Client secret (only if Discord asks)"), "aria-label": t("Client secret (only if Discord asks)"), autocomplete: "off" }) as HTMLInputElement;
  const save = h("button", { text: t("Save") }) as HTMLButtonElement;
  const connect = h("button", { class: "primary", text: t("Connect") }) as HTMLButtonElement;
  const forget = h("button", { class: "danger", text: t("Disconnect") }) as HTMLButtonElement;
  const again = h("button", { text: t("Check again") }) as HTMLButtonElement;

  const step = (n: number, title: string, ...body: Node[]) => {
    const mark = h("span", { class: "dsetup-mark", "aria-hidden": "true", text: String(n) });
    const li = h("li", { class: "dsetup-step" }, mark, h("div", { class: "dsetup-body" }, h("b", { text: title }), ...body));
    return { li, mark };
  };
  const s1 = step(1, t("Open the Discord app on this PC"),
    h("div", { class: "hint", text: t("Open the Discord app and sign in. Groovy works with the app, not the website.") }));
  const s2 = step(2, t("Make your own Discord app"),
    h("div", { class: "hint" },
      h("a", { href: "#", text: t("Open the Discord Developer Portal"), onclick: (e: Event) => {
        e.preventDefault();
        void Bridge.openUrl(PORTAL);
      } }),
      document.createTextNode(` ${t("and make a New Application (any name, for example Groovy).")} ${t("Under OAuth2, copy the Client ID, and add the redirect http://127.0.0.1.")}`),
    ),
    h("div", { class: "row" }, id, save));
  const s3 = step(3, t("Approve Groovy in Discord"),
    h("div", { class: "hint", text: t("Paste it here, press Connect, and approve Groovy in Discord. Only if Discord refuses, paste the Client secret too.") }),
    h("div", { class: "row" }, secret, connect, forget));
  const s4 = step(4, t("Check voice control"), next, h("div", { class: "row" }, again));
  const steps = [s1, s2, s3, s4];

  let timer = 0;
  let checks = 0;
  const stop = () => {
    window.clearTimeout(timer);
    timer = 0;
  };
  async function check() {
    timer = 0;
    const c = parseCheck(await Bridge.discordCheck());
    const hasSecret = (await Bridge.discordHasSecret()) === true;
    secret.placeholder = hasSecret ? t("Client secret saved") : t("Client secret (only if Discord asks)");
    const done = [c.running, c.setUp, c.authorised, c.working];
    const at = nextStep(c);
    steps.forEach((s, i) => {
      s.li.classList.toggle("done", done[i]);
      s.li.classList.toggle("current", at === i + 1);
      s.mark.textContent = done[i] ? "✓" : String(i + 1);
    });
    connect.disabled = !c.setUp || !c.running;
    forget.hidden = !c.authorised && !hasSecret;
    next.textContent = at === 0
      ? [c.user ? t("Working: signed in as {user}.", { user: c.user }) : t("Working."), c.channel ? `🔊 ${c.channel}` : t("Not in a call")].join(" ")
      : c.message;
    // Live while the page is seen and something is still to do.
    if (at !== 0 && ++checks < CHECKS_MAX && (el.isConnected || checks < 3) && document.visibilityState === "visible") {
      timer = window.setTimeout(() => void check(), CHECK_EVERY_MS);
    }
  }
  const restart = () => {
    stop();
    checks = 0;
    void check();
  };
  document.addEventListener("visibilitychange", () => {
    if (!el.isConnected) return;
    if (document.visibilityState === "visible" && !timer) restart();
    else if (document.visibilityState !== "visible") stop();
  });

  const store = async () => {
    const pass = secret.value;
    secret.value = "";
    await Bridge.discordConfigure(id.value, pass || null);
  };
  save.addEventListener("click", () => void store().then(() => say(t("Saved."), true), (e) => say(errorText(e), false)).then(restart));
  again.addEventListener("click", restart);
  connect.addEventListener("click", () => {
    connect.disabled = true;
    stop();
    say(t("Discord is asking you to approve Groovy: look at the Discord window."), true);
    void (id.value.trim() || secret.value ? store() : Promise.resolve())
      .then(() => Bridge.discordAuthorise())
      .then((s) => {
        const ok = parseDiscord(s).status !== "refused";
        say(ok ? t("Connected. Put the Discord tile on the island and say “mute Discord”.") : parseDiscord(s).message, ok);
      }, (e) => say(errorText(e), false))
      .then(restart);
  });
  confirmClick(forget, t("Sure?"), async () => {
    try {
      await Bridge.discordForget();
      say(t("Disconnected. Groovy's Discord sign-in and the saved secret are deleted."), true);
    } catch (e) {
      say(errorText(e), false);
    }
    restart();
  });

  const el = h(
    "section",
    { id: "discord" },
    h("h2", { text: "Discord" }),
    message,
    h("ol", { class: "dsetup" }, ...steps.map((s) => s.li)),
    h("div", { class: "hint", text: t("Mute, deafen, the call and who's speaking come from the Discord app on this PC, only while the Discord tile is shown or you ask. Messages come from Discord's Windows notifications and stay in memory. Groovy opens the conversation and drafts your reply; you press Enter. It never uses your Discord account's token.") }),
  );
  // The first check once the section is in the page.
  queueMicrotask(restart);
  return el;
}
