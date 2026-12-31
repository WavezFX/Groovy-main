# Groovy for iPhone, phase 2: a native app (plan only, not built)

Phase 1 (`docs/IPHONE_WEB.md`) is the web app the laptop serves. Phase 2 wraps the same laptop API in
a small SwiftUI app. Its purpose is what a web app on iOS can't do: Siri, Shortcuts, Back Tap, a Lock Screen
widget, a Control Centre button, and a keychain for the key. The laptop side stays the same: the same
`/api/*` and the WebSocket, the same pairing, signing and first-time OKs. The AI stays on the laptop.

All free: GitHub Actions' macOS runners build it, and SideStore installs it from Windows with a free Apple ID.

## The app

- **SwiftUI, iOS 17+** (the owner's iPhone 14 Pro runs current iOS). No third-party packages:
  `URLSession` for the signed requests and `URLSessionWebSocketTask` for the Screen tab, CryptoKit
  for HMAC-SHA256 and SHA-256, the **Keychain** for the device key (better than phase 1's `localStorage`),
  AVAudioEngine for push-to-talk (16 kHz PCM, as now), AVAudioPlayer for Groovy's voice.
- **Pairing:** scan the same QR with the in-app camera (AVFoundation's metadata output), or open the
  link. It reads the same `#p=<offer>.<secret>`, so nothing changes on the laptop.
- **Tabs:** Chat, Screen and Laptop, as in phase 1. The Screen view is a `UIView` that draws the JPEG pieces;
  pinch, pan, tap, long press and two-finger scroll are native gesture recognizers.
- **The address:** the Tailscale `https://<pc>.<tailnet>.ts.net`. The Tailscale iOS app must be on (its VPN). The app
  checks `/api/status` and says "laptop asleep or offline", as phase 1 does.

## Siri and the system (App Intents)

- **`AskGroovyIntent(text)`** with `AppShortcutsProvider` phrases such as "Ask ${applicationName} …"
  and "Tell ${applicationName} …". "Hey Siri, ask Groovy what's using my RAM" sends one `/api/chat` turn and Siri
  speaks the answer (`ProvidesDialog`). For an action that needs OK, Siri says so and opens the app on
  the approval.
- **`ShowLaptopScreenIntent`** ("Hey Siri, show my laptop screen with Groovy") opens the app on the
  Screen tab (`openAppWhenRun`). The laptop's first-time OK and its bar work as in phase 1.
- **`TalkToGroovyIntent`** opens the app straight into push-to-talk.
- **Shortcuts:** every intent appears in the Shortcuts app, so the owner can chain them.
- **Back Tap:** Settings → Accessibility → Touch → Back Tap → double tap → the "Talk to Groovy" shortcut.
- **Lock Screen widget (WidgetKit):** the laptop's state (online, brain), and a tap to talk. Widgets
  refresh on the system's schedule, not live.
- **Control Centre button (iOS 18 `ControlWidget`):** "Talk to Groovy" and "Laptop screen".
- **Action Button (iPhone 15 Pro and later only):** the owner's 14 Pro has the mute switch, so Back
  Tap is the hardware way in.

**Not possible** (so it is not planned): replacing the side button's Siri. Choosing another voice
assistant for the side button is only offered in Japan, and the owner is in the UK. iOS also has no
background wake word for other apps: "Hey Groovy" can't listen while the app is closed, so the
ways in are "Hey Siri, ask Groovy…", Back Tap, the widget, Control Centre and the app icon.

## Building on GitHub (macOS runners)

- A new workflow, `ios-build.yml`, runs on `macos-latest`, only when `ios/**` changes or when started by hand.
  The Windows builds and gates don't change. Minutes: free on a public repo. A private repo's free minutes
  are charged ×10 on macOS, so it builds only when asked.
- `xcodebuild -scheme Groovy -sdk iphoneos -configuration Release CODE_SIGNING_ALLOWED=NO archive`, then
  zip `Payload/Groovy.app` into an **unsigned `.ipa`** and upload it as an artifact (and attach it to a
  release for SideStore's source).
- The project is generated from a checked-in `project.yml` (XcodeGen, MIT) or a plain `.xcodeproj`, so the
  owner never needs a Mac.

## Installing from Windows (SideStore, free)

1. One-off, from Windows: install **SideStore** on the iPhone with its Windows installer
   (iloader/AltServer-style), signed in with a **free Apple ID**. It needs iTunes (or Apple Devices)
   and iCloud for Windows, and the pairing file. Turn on **Developer Mode** on the iPhone.
2. In SideStore, add the unsigned `Groovy.ipa` (from the GitHub artifact, or a SideStore source
   URL from the releases). SideStore signs it with the free Apple ID on the phone itself.
3. **7-day signing:** apps signed with a free Apple ID expire after 7 days. SideStore refreshes them on
   the phone, over its loopback VPN (LocalDevVPN/StosVPN), so no computer is needed. Opening SideStore
   once in a while, or its background refresh, is enough.
4. **3-app limit:** a free Apple ID can have 3 sideloaded apps active at once, SideStore included,
   which leaves 2. Groovy's widget and Control Centre extensions sign under the same app, but each App
   ID counts against the free account's limit of 10 App IDs per 7 days. Keep the extensions to 2 or 3.

## Order of work (when it is picked up)

1. The `ios/` skeleton, `ios-build.yml` and the unsigned IPA on a branch. Install it once with SideStore to prove the path.
2. Pairing (camera), the Keychain, signed `/api/status` and chat, ported from phase 1's `api.ts`.
3. Push-to-talk and Groovy's voice.
4. The Screen tab (WebSocket, gestures).
5. App Intents (ask, show screen, talk), then the widget and the Control Centre button.
6. Docs for the owner: SideStore setup from Windows, the Back Tap shortcut, the Siri phrases.

Risks: SideStore's install steps change with iOS releases, so check the current guide when this
starts. Free signing also turns off push notifications (no APNs entitlement), so approvals still need the app
open, or the widget's refresh.
