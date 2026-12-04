// One subscription's card on Brains → Subscriptions (brains/signin.rs): a
// Sign in button on every card, the official install first when the tool is
// missing (only after the user agrees), the tool's own sign-in followed live,
// "Signed in as …", Sign out, and what went wrong with the exact next step.
// Groovy never shows a login page of its own: the tool opens the browser.
// Nothing runs at rest: the page asks Rust about once a second only while an
// install or a sign-in is running and the card is on screen.

import { Bridge, type BrainAccount, type BrainInstall } from "../core/bridge";
import { N_, t } from "../i18n/i18n";
import { h, clear } from "../views/dom";
import { btn, dangerBtn, statusPill, toggle, type Status } from "../hub/ui";

export const SIGNIN_STRINGS = {
  signIn: N_("Sign in"),
  signOut: N_("Sign out"),
  signOutSure: N_("Sign out?"),
  signedIn: N_("Signed in"),
  signedInAs: N_("Signed in as {account}"),
  keySet: N_("Key set"),
  notSetUp: N_("Not set up"),
  notInstalled: N_("Not installed"),
  installing: N_("Installing"),
  waiting: N_("Waiting"),
  limit: N_("Limit reached"),
  noAccess: N_("No access"),
  signInAgain: N_("Sign in again"),
  useForGroovy: N_("Use for Groovy"),
  withKey: N_("Signed in with an API key: that key's account pays, not your plan."),
  waitingText: N_("Finish signing in in your browser. Groovy notices by itself."),
  waitingHint: N_("If no browser opened, the sign-in window shows a link to open."),
  cancel: N_("Cancel"),
  cancelled: N_("Sign-in was cancelled. Press Sign in to try again."),
  failed: N_("Sign-in didn't finish ({detail}). Press Sign in to try again."),
  missing: N_("{tool} isn't on this PC yet. To sign in, Groovy installs it with its maker's official installer:"),
  mayAsk: N_("Windows may ask for your permission."),
  installAndSignIn: N_("Install and sign in"),
  copy: N_("Copy"),
  copied: N_("Copied"),
  stepNode: N_("Installing Node.js, which {tool} needs (step {n} of {m})…"),
  stepTool: N_("Installing {tool} (step {n} of {m})…"),
  installFailed: N_("The install didn't finish: {error}"),
  tryAgain: N_("Try again"),
  needNode: N_("{tool} needs Node.js, and Groovy can't install it on this PC. Install Node.js LTS from nodejs.org, then press Sign in again."),
  openNode: N_("Open nodejs.org"),
  limitText: N_("Your plan's usage limit is reached. Groovy uses the next brain until it resets."),
  noAccessText: N_("Your plan doesn't include {tool}. Check your plan on its maker's site, or use an API key instead."),
  signedOutText: N_("{tool} says you're signed out. Press Sign in."),
  useKeyInstead: N_("Use an API key instead"),
  noPassword: N_("Opens the tool's own sign-in in your browser. No password goes through Groovy."),
};
const S = SIGNIN_STRINGS;

/** A subscription and what it is called. */
export interface Plan {
  id: string;
  letter: string;
  tint: string;
  name: string;
  detail: string;
  /** "Uses your Claude plan's usage". */
  usage: string;
  /** The tool's own name: "Claude Code", "Codex", "Gemini CLI". */
  tool: string;
}

/** The card's pill, from what Rust said. */
export function planPill(a: BrainAccount | undefined, hasKey: boolean): { status: Status; text: string } {
  if (a?.installing) return { status: "downloading", text: S.installing };
  if (a?.signingIn) return { status: "warn", text: S.waiting };
  if (a?.signedIn) {
    if (a.problem === "limit") return { status: "warn", text: S.limit };
    if (a.problem === "noAccess") return { status: "error", text: S.noAccess };
    return { status: "connected", text: S.signedIn };
  }
  if (a?.problem === "signedOut") return { status: "warn", text: S.signInAgain };
  if (hasKey) return { status: "connected", text: S.keySet };
  if (a && !a.installed) return { status: "unset", text: S.notInstalled };
  return { status: "unset", text: S.notSetUp };
}

/** What the card says about the last use of the plan, with the next step. */
export function problemText(a: BrainAccount | undefined, tool: string): string | null {
  switch (a?.problem) {
    case "limit": return t(S.limitText);
    case "noAccess": return t(S.noAccessText, { tool });
    case "signedOut": return t(S.signedOutText, { tool });
    default: return null;
  }
}

/** The install's progress line. */
export function installText(s: BrainInstall, tool: string): string {
  const n = String(Math.max(1, s.step));
  const m = String(Math.max(1, s.steps));
  return t(s.kind === "node" ? S.stepNode : S.stepTool, { tool, n, m });
}

/** Calls `tick` about every `ms` while `el` is on screen and `tick` says to go on; waits while the window is hidden. */
function follow(el: HTMLElement, ms: number, tick: () => Promise<boolean>): void {
  const next = () => {
    if (!el.isConnected) return;
    if (document.hidden) {
      document.addEventListener("visibilitychange", next, { once: true });
      return;
    }
    void tick().then((more) => {
      if (more) setTimeout(next, ms);
    });
  };
  setTimeout(next, ms);
}

export interface CardOptions {
  found: BrainAccount | undefined;
  hasKey: boolean;
  /** The plan is turned off for Groovy (assistant.plansOff). */
  off: boolean;
  setOff: (off: boolean) => void;
  /** "Use an API key instead": the key field, collapsed. */
  keyField: HTMLElement;
  /** Draws the tab again (after a sign-in, a sign-out or an install). */
  redraw: () => void;
}

export function planCard(plan: Plan, o: CardOptions): HTMLElement {
  const a = o.found;
  const installed = !!a?.installed;
  const signedIn = !!a?.signedIn;
  const pill = planPill(a, o.hasKey);

  const say = h("span", { class: "hub-b-detail", role: "status", "aria-live": "polite" });
  const extra = h("div", { class: "hub-b-flow" });
  const panel = h("div", { class: "hub-b-panel" }, say, extra);
  const show = (text: string | null, ...more: HTMLElement[]) => {
    say.textContent = text ?? "";
    clear(extra);
    extra.append(...more);
  };

  const detail = signedIn
    ? (a?.account ? t(S.signedInAs, { account: a.account }) : t(S.signedIn)) + (a?.plan ? ` · ${a.plan}` : "")
    : installed ? t(plan.detail) : t(S.notInstalled);

  // ── Sign in, live ──
  const followSignIn = () => {
    const cancel = btn(t(S.cancel), () => {
      void Bridge.brainSignInCancel(plan.id).then(() => show(t(S.cancelled)));
    });
    show(t(S.waitingText), h("span", { class: "hub-b-detail", text: t(S.waitingHint) }), cancel);
    follow(panel, 1000, async () => {
      const s = await Bridge.brainSignInState(plan.id);
      if (!s || s.state === "waiting") return true;
      if (s.state === "signedIn" || s.state === "idle") o.redraw();
      else if (s.state === "cancelled") show(t(S.cancelled));
      else if (s.state === "failed") show(t(S.failed, { detail: s.detail }));
      return false;
    });
  };
  const startSignIn = async () => {
    try {
      await Bridge.brainSignIn(plan.id);
      followSignIn();
    } catch (e) {
      show(t(S.failed, { detail: String(e) }));
    }
  };

  // ── Install first, with the user's yes ──
  const followInstall = () => {
    follow(panel, 1000, async () => {
      const s = await Bridge.brainInstallState(plan.id);
      if (!s) return true;
      if (s.running) {
        show(installText(s, plan.tool), h("code", { class: "hub-b-line", text: s.line }));
        return true;
      }
      if (s.done) {
        void startSignIn();
      } else {
        show(t(S.installFailed, { error: s.error ?? "?" }), btn(t(S.tryAgain), () => void askToInstall()), copyRow());
      }
      return false;
    });
  };
  const copyRow = () => {
    const command = a?.install;
    if (!command) return h("span");
    const copy = btn(t(S.copy), () => {
      void navigator.clipboard.writeText(command).then(() => (copy.textContent = t(S.copied)));
    });
    return h("div", { class: "hub-b-row" }, h("code", { text: command }), copy);
  };
  const askToInstall = async () => {
    let steps: string[];
    try {
      steps = await Bridge.brainInstallPlan(plan.id);
    } catch (e) {
      if (String(e).includes("node")) {
        show(t(S.needNode, { tool: plan.tool }), btn(t(S.openNode), () => void Bridge.openUrl("https://nodejs.org/en/download")));
      } else {
        show(t(S.installFailed, { error: String(e) }));
      }
      return;
    }
    const yes = btn(t(S.installAndSignIn), () => {
      show(installText({ running: true, step: 1, steps: steps.length, kind: "", line: "", done: false, error: null }, plan.tool));
      Bridge.brainInstall(plan.id).then(followInstall, (e) => show(t(S.installFailed, { error: String(e) })));
    }, "primary");
    show(t(S.missing, { tool: plan.tool }),
      ...steps.map((s) => h("code", { class: "hub-b-line", text: s })),
      h("span", { class: "hub-b-detail", text: t(S.mayAsk) }),
      h("div", { class: "hub-b-row" }, yes, btn(t(S.cancel), () => show(null))),
    );
  };

  // ── The card's buttons: Sign in on every card; Sign out once signed in ──
  const actions = h("div", { class: "hub-b-actions" });
  if (signedIn) {
    actions.append(
      toggle(!o.off, (on) => o.setOff(!on)),
      dangerBtn(t(S.signOut), t(S.signOutSure), () => {
        Bridge.brainSignOut(plan.id).then(o.redraw, (e) => show(t(S.failed, { detail: String(e) })));
      }),
    );
    actions.firstElementChild?.setAttribute("aria-label", t(S.useForGroovy));
    actions.firstElementChild?.setAttribute("title", t(S.useForGroovy));
  } else {
    actions.append(btn(t(S.signIn), () => void (installed ? startSignIn() : askToInstall()), "primary"));
  }

  const row = h("div", { class: "hub-b-row" },
    h("div", { class: "hub-b-mono", style: `background:${plan.tint}`, text: plan.letter }),
    h("div", { class: "hub-b-text" }, h("span", { class: "hub-b-name", text: t(plan.name) }), h("span", { class: "hub-b-detail", text: detail })),
    statusPill(pill.status, t(pill.text)),
    actions,
  );

  // What signing in means, said plainly; then the key, collapsed.
  const usage = signedIn ? (a?.withKey ? t(S.withKey) : t(plan.usage)) : t(S.noPassword);
  const keyToggle = h("button", { class: "hub-link", type: "button", "aria-expanded": "false", text: t(S.useKeyInstead) });
  o.keyField.hidden = true;
  keyToggle.addEventListener("click", () => {
    o.keyField.hidden = !o.keyField.hidden;
    keyToggle.setAttribute("aria-expanded", String(!o.keyField.hidden));
  });
  panel.append(h("span", { class: "hub-b-detail hub-b-usage", text: usage }), keyToggle, o.keyField);

  show(problemText(a, plan.tool));
  // Reopened while something runs: follow it again.
  if (a?.installing) followInstall();
  else if (a?.signingIn) followSignIn();
  return h("div", { class: "hub-b-item", "data-plan": plan.id }, row, panel);
}
