// Settings → Phone → iPhone: Groovy on the iPhone as a web app the laptop serves (docs/IPHONE_WEB.md).
// The switch, the one-time QR, the Tailscale guide and the paired iPhones. Off until turned on.

import { Bridge, type IphonePairing, type IphoneStatus, type TailscaleState } from "../core/bridge";
import { h } from "../views/dom";
import { t } from "../i18n/i18n";

type Toggle = (on: boolean, onChange: (v: boolean) => void) => HTMLElement;

/** The QR drawn from its modules on a canvas (no markup from anywhere). */
function qrCanvas(p: IphonePairing): HTMLCanvasElement {
  const scale = 6, quiet = 4;
  const size = (p.side + quiet * 2) * scale;
  const c = h("canvas", { class: "qr", width: String(size), height: String(size), role: "img", "aria-label": t("Pairing QR code") });
  const x = c.getContext("2d");
  if (!x) return c;
  x.fillStyle = "#fff";
  x.fillRect(0, 0, size, size);
  x.fillStyle = "#000";
  p.dark.forEach((d, i) => {
    if (d) x.fillRect((quiet + (i % p.side)) * scale, (quiet + Math.floor(i / p.side)) * scale, scale, scale);
  });
  return c;
}

function tailscaleSteps(ts: TailscaleState | null | undefined, serve: () => void): HTMLElement {
  const box = h("div", { class: "iphone-tailscale" });
  const step = (done: boolean, text: string) => h("li", { class: done ? "done" : "" }, h("span", { text: done ? "✓ " : "○ " }), h("span", { text }));
  if (!ts) {
    box.append(h("div", { class: "hint", text: t("Checking Tailscale…") }));
    return box;
  }
  const button = h("button", { text: t("Set it up for me") });
  button.addEventListener("click", serve);
  box.append(
    h("div", { class: "hint", text: t("Away from home (and for the microphone and the Screen tab), the iPhone reaches this computer through Tailscale: free for personal use, private to your own devices, with a real HTTPS address. Nothing is opened to the internet.") }),
    h(
      "ol",
      {},
      step(ts.installed, t("Install Tailscale on this computer and on the iPhone (App Store), and sign in to both with the same account.")),
      step(ts.running, t("Turn Tailscale on here.")),
      step(ts.https, t("In the Tailscale admin console → DNS, turn on MagicDNS and HTTPS Certificates.")),
      step(ts.served, t("Let Tailscale pass HTTPS to Groovy (tailscale serve). Only your own devices can reach it.")),
    ),
  );
  if (ts.served && ts.dnsName) box.append(h("div", { class: "hint", text: t("Your iPhone's address: {url}", { url: `https://${ts.dnsName}` }) }));
  else if (ts.running) box.append(h("div", { class: "row" }, button, h("code", { text: "tailscale serve --bg http://127.0.0.1:47830" })));
  if (ts.enableUrl) box.append(h("div", { class: "hint", text: t("Tailscale asks you to allow it first: open {url}, then press Set it up for me again.", { url: ts.enableUrl }) }));
  return box;
}

export function iphoneSection(makeToggle: Toggle): HTMLElement {
  const body = h("div", {});
  const note = h("div", { class: "hint" });
  const pairBox = h("div", {});
  let status: IphoneStatus | null = null;
  let ts: TailscaleState | null = null;

  const draw = () => {
    body.replaceChildren();
    if (!status?.running) return;
    const show = h("button", { text: t("Show QR code") });
    show.addEventListener("click", async () => {
      try {
        const p = await Bridge.iphonePairing();
        pairBox.replaceChildren(
          h("div", { class: "hint", text: t("Scan it with the iPhone Camera. Safari opens Groovy and pairs; then tap Share → Add to Home Screen. The code works once, for 10 minutes.") }),
          qrCanvas(p),
          p.secure ? h("span") : h("div", { class: "hint", text: t("This code uses the home Wi-Fi address: text chat only. Voice and the Screen tab need the Tailscale address.") }),
        );
      } catch (e) {
        pairBox.replaceChildren(h("div", { class: "hint", text: String(e) }));
      }
    });
    const wifi = makeToggle(status.wifi, async (on) => {
      status = await Bridge.iphoneSetEnabled(true, on).catch(() => status);
      draw();
    });
    const list = h("div", { class: "iphone-devices" });
    if (!status.devices.length) list.append(h("div", { class: "hint", text: t("No iPhone paired yet.") }));
    for (const d of status.devices) {
      const remove = h("button", { text: t("Remove") });
      remove.addEventListener("click", async () => {
        await Bridge.iphoneRemove(d.id);
        status = await Bridge.iphoneStatus(false);
        draw();
      });
      const seen = d.seen ? new Date(d.seen).toLocaleString() : "—";
      const perms = [d.view ? t("may view the screen") : "", d.control ? t("may control it") : ""].filter(Boolean).join(", ");
      list.append(h("div", { class: "row" }, h("label", { text: d.name }), h("small", { class: "hint", text: `${t("Last seen {when}", { when: seen })}${perms ? ` · ${perms}` : ""}` }), remove));
    }
    const stopBtn = h("button", { text: t("Stop viewing") });
    stopBtn.addEventListener("click", () => void Bridge.iphoneStopViewing());
    body.append(
      h("div", { class: "row" }, h("label", { text: t("Also on home Wi-Fi (text chat only)") }), wifi),
      status.wifiUrl ? h("div", { class: "hint", text: t("On the home Wi-Fi: {url}. Messages there aren't encrypted on the Wi-Fi (requests are signed, so no one else can send any).", { url: status.wifiUrl }) }) : h("span"),
      tailscaleSteps(ts, async () => {
        ts = await Bridge.iphoneTailscaleServe().catch(() => ts);
        draw();
      }),
      h("div", { class: "row" }, show),
      pairBox,
      h("h3", { text: t("Paired iPhones") }),
      list,
      status.watching ? h("div", { class: "row" }, h("label", { text: t("An iPhone is viewing this screen now.") }), stopBtn) : h("span"),
    );
  };

  const refresh = async (withTailscale: boolean) => {
    status = await Bridge.iphoneStatus(withTailscale);
    if (status?.tailscale) ts = status.tailscale;
    note.textContent = status?.error ? t("Could not turn it on: {error}", { error: status.error }) : "";
    draw();
  };

  const change = async (on: boolean) => {
    try {
      status = await Bridge.iphoneSetEnabled(on);
      note.textContent = "";
      if (on) void refresh(true);
    } catch (e) {
      note.textContent = t("Could not turn it on: {error}", { error: String(e) });
    }
    draw();
  };
  // The switch appears once the state is known.
  const sw = h("span", {});
  void Bridge.iphoneStatus(false).then((s) => {
    status = s;
    sw.replaceChildren(makeToggle(!!s?.enabled, (on) => void change(on)));
    if (s?.running) void refresh(true);
    else draw();
  });

  return h(
    "section",
    {},
    h("h2", {}, h("span", { text: t("iPhone") })),
    h("div", { class: "hint", text: t("Groovy on your iPhone: chat, talk, see and control this computer's screen, and answer its approvals. The AI, the voices and the actions stay on this computer. Off by default.") }),
    h("div", { class: "row" }, h("label", { text: t("iPhone app") }), sw),
    note,
    body,
  );
}
