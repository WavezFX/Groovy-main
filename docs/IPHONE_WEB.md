# Groovy for iPhone, phase 1: the web app the laptop serves

Groovy on the iPhone, with the AI kept on the laptop. The laptop serves a small web app
(`windows/iphone.html`, `windows/src/iphone/`, about 24 KB of JS and 6 KB of CSS) and the iPhone adds it
to the Home Screen from Safari. Chat, push-to-talk, the laptop's status and approvals, and a live
**Screen** tab that can control the laptop. The laptop acts as the phone's own private "home cloud".
Everything is free: Groovy, Tailscale's personal plan, and Safari.

Code: `windows/src-tauri/src/iphone/` (`auth.rs` pairing and signing, `http.rs` HTTP and WebSocket,
`server.rs` routes and the Screen session, `stream.rs` the pure parts of the stream, `tailscale.rs`,
`win.rs` the Windows capture, input, the "being viewed" bar and the first-time OK).

## Setting it up (the owner)

1. On the laptop, install **Tailscale** (free) and sign in. On the iPhone, install Tailscale from the
   App Store and sign in with the same account.
2. In the Tailscale admin console → **DNS**, turn on **MagicDNS** and **HTTPS Certificates**.
3. Groovy → Settings → **Phone** → **iPhone**: turn on **iPhone app**. The Tailscale steps show as ticks.
   Press **Set it up for me**. This runs `tailscale serve --bg http://127.0.0.1:47830`, which makes the
   address available inside your tailnet only. If Tailscale first asks you to allow Serve, the page
   shows the link to open.
4. Press **Show QR code** and scan it with the iPhone Camera. Safari opens Groovy and pairs.
5. In Safari, tap **Share → Add to Home Screen**. Open Groovy from the Home Screen.
6. To see the screen, open the **Screen** tab or say "show me my laptop screen". The laptop asks
   once per phone ("… wants to see this computer's screen live. Allow it?"). Control has its own
   first-time OK, plus the **Allow control** switch for each session.

Without Tailscale: turn on **Also on home Wi-Fi (text chat only)**. The QR then uses
`http://<laptop's Wi-Fi address>:47831`. That works for text chat only: the iPhone's microphone and the
Screen tab need HTTPS, so they use the Tailscale address.

## What it does

- **Chat.** Answers stream in. The phone has its own conversation with the brain Groovy is set to
  (local such as Ollama/Gemma, or cloud). It goes through the same path as the island's chat
  (`chat::send_streamed`): memory, the fast paths (time, volume, music, timers, "open Notepad"…) and tools with
  their permission prompts. An action waiting for OK shows **Allow once / Always / Don't** on the
  phone. The model picker lists "Groovy's brain" and the models the owner allowed for phones.
- **Push-to-talk.** The phone records 16 kHz PCM. The laptop transcribes it with Groovy's own engine
  (cloud first when Settings say so) and answers. Groovy's voice comes back one sentence at a time
  (Kokoro/Piper/Fish, as set). If the system voice is chosen, the phone's own voice reads the answer.
- **Agent approvals.** A Claude Code permission request that is waiting on the island shows on the
  phone with Allow / Deny.
- **Status.** Online, which brain, Groovy's memory and free memory, and the connection type. When the
  laptop is asleep or offline the app says so: a red banner, and **Not sent** on anything you try.
  Nothing is queued.
- **Screen.** A live view of the laptop with pinch-zoom and pan, and a monitor picker. With control on: tap =
  click, long press = right-click, two-finger drag = scroll, drag = mouse drag. The keyboard button
  opens the iPhone keyboard and types through Groovy's fast typing path (`pc::type_text`). There are
  keys for Esc, Tab, Enter, ⌫, Ctrl+C/V/Z/A, Alt+Tab and Win. The **Tell Groovy** bar (text or mic) over the
  view goes through the normal chat and actions. An action's OK appears over the live view, so you
  watch it happen.
- **"Show me my laptop screen"** (typed or spoken: "let me see my PC", "view my laptop"…) opens the
  Screen tab at once. It is a fast path (`stream::wants_screen`), so no AI turn runs.

## The stream

DXGI Desktop Duplication captures the chosen monitor. It is averaged down to the width the phone asks
for (its own pixels, more when zoomed, at most 1920). The frame is compared in 64-px tiles with the
last one sent, and only the changed rectangles are encoded, with Windows' own WIC JPEG encoder (no
libjpeg). When more than 55 % of the frame changed, the whole frame goes as one piece. The phone acknowledges each frame, and at most 2
frames are in flight, so a weak link slows the stream down by itself. The pace (`stream::Pace`) starts at
10 fps and quality 0.6. A fast link raises it to 15 fps and 0.75; a slow one lowers it to 2 fps, 0.3 and
half the width. When nothing changes, nothing is sent (0 fps). Capture runs only while the tab is open and
the app is in front. Leaving the tab, locking the phone or switching apps sends `hide` and closes the
socket, and the D3D device, the duplication and the staging texture are freed.

Taps arrive as fractions of the picture (0..1). They are mapped to the monitor's rectangle in physical
desktop pixels, which works across DPI scales and monitors with negative origins (`stream::map_point`, tested at
200 % on a monitor left of the primary).

## Security review

| Threat | What stops it |
|---|---|
| Someone on the internet | Nothing listens on the internet. The Tailscale address exists only inside the owner's tailnet; Funnel is never used, and a Serve config with Funnel on is not accepted (`parse_served`). No port forwarding, no relay. |
| Someone on the same Wi-Fi | The Wi-Fi listener is off by default. When on, every request is signed (below), and the Screen tab and the microphone are refused there (`insecure`). Text chat on that address is readable on the Wi-Fi, and Settings says so. |
| Guessing a pairing code | The QR carries a 64-bit offer id and a 256-bit secret after the `#`, which the browser never sends. It works once and expires after 10 minutes. The phone proves it holds the secret with an HMAC, and both sides derive the device key, which never crosses the network. |
| Brute force | 8 failures from one address within 10 minutes lock it out for 10 minutes. Each wrong signature also waits 250 ms. Behind `tailscale serve`, the forwarded address counts, but only when the request came from loopback. At most 24 connections, a 15 s limit to send the request head, and size limits: 16 KB head, 64 KB JSON, 2 MB audio. |
| Replay | Each request signs the method, path, a timestamp (±2 minutes), a one-time nonce and the SHA-256 of the body. A nonce already seen from that device is refused (`Refusal::Replay`, tested). |
| CSRF | There are no cookies. A request needs four custom headers and a valid HMAC, which no other site can make. An `Origin` that isn't this site gets 403, and no CORS header is ever sent. The WebSocket is signed in its URL with a one-time nonce. |
| DNS rebinding | The `Host` must be 127.0.0.1/localhost on Groovy's port, the Wi-Fi address and port, or a `*.ts.net` name. Anything else gets 421. |
| Token storage | On the laptop, the device keys live in the OS keystore (Credential Manager), never in a file or `settings.json`. On the phone, the key is in the web app's `localStorage`, and in the Home Screen copy's address after `#d=`, because a Home Screen app has its own storage. That part of the address is never sent anywhere. A strict CSP (`script-src 'self'`, no inline code, `frame-ancestors 'none'`) and no `innerHTML` keep scripts out. **Remove** on the laptop or **Unpair** on the phone revokes the key at once. |
| Watching or controlling without consent | Each new phone needs the laptop's OK, the first time it views and the first time it controls (a system-modal question). While a phone watches, an amber bar shows at the top of the laptop screen; it turns red while the phone controls. One click on the bar stops every session, and the tray tooltip says it too. Control is off in every new session until it is turned on. |
| Secure desktop | When the input desktop isn't the user's `Default` desktop (a UAC prompt, the lock screen), nothing is captured and no input is sent, and the phone shows why. Windows blocks input into administrator windows (UIPI), and the phone says so. |
| Input flooding | A token bucket allows 40 inputs per second, bursts of 80, and at most 1000 typed characters per message. |
| Logs | Pairing, removal, and when a session starts and stops and who ran it are logged, with how long the session lasted. Nothing seen, typed or said is logged. |

`cargo audit` and `cargo deny check` ran clean on this branch; no crate was added (see the report).

## RAM

While the app is off, there is no listener, no thread and no allocation, only a few empty statics. While it is on and idle, there are 1–2 listening
sockets, measured in the CI step "iPhone app: …". While the Screen tab streams, there is one capture
thread, a staging texture the size of the monitor, and two frames at stream size (about 3 MB at
1170 px). All of it is freed when the phone leaves. The existing gates are unchanged.

## Tests

- Rust (`iphone::`): pairing works once; a wrong secret or an old offer is refused; replay, stale
  and future timestamps, a tampered body or path, brute-force lockout, removed devices; HTTP parsing, the
  WebSocket accept; tiles, merging, the pace, DPI and multi-monitor mapping, the input limit, the screen
  fast path; Tailscale status and Serve parsing; end to end with a mock brain and screen: pair, chat,
  an action and its approval, voice, cross-site and replayed requests, the first-time OK, frames,
  control and a tap that lands, the laptop's Stop, the Wi-Fi address refused the screen.
- `windows/tests/iphone-client.mjs`: the headless client, running the web app's own link code. The Rust test
  `headless_client` runs it against the mock server. CI's `scripts/iphone-test.ps1` runs it against the real app
  (the `ci` exe, `GROOVY_IPHONE_TEST`): pair, a fast path, "show me my laptop screen", stream, control
  and a tap at the middle, checked with the cursor position. It also prints MB, CPU, fps and latency.
- Screenshots: `windows/scripts/iphone-screens.mjs` against `cargo test iphone_screens_server -- --ignored`
  writes `docs/ui/iphone/` (390×844, 3×). The desktop in them is a picture drawn by the test.

## Not in phase 1

The phone app's own text is English only; Settings are in all ten languages. There are no
notifications while the app is closed: a web app can't wake itself on iOS, and phase 2's native app
would add that. Monitor rotation is assumed to be landscape.
