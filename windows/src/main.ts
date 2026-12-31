// Entry point: boot the bridge, wire the island, start the greeting.

import "./tokens.css";
import "./style.css";
import "./views/glass.css";
import "./views/capsules.css";
import { miniLifeState, miniLifeTest } from "./mochi/minibots";
import { Bridge, IS_TAURI, onEvent, type MailInbox, type RunState } from "./core/bridge";
import { dropSprites } from "./mochi/sprites";
import { Sound } from "./core/sound";
import { installErrorReporting } from "./views/toast";
import { Mail, wantsMail, type MailNote } from "./views/tiles";
import { Instagram, type InstagramDm } from "./instagram/store";
import { currentTiles, isMailNotification } from "./core/tiles";
import { Discord } from "./core/discord";
import { State, type Settings } from "./core/state";
import { Island } from "./island/island";
import { migrateSettingsOutfit } from "./mochi/appearance";
import { seasonalLaunch } from "./mochi/seasons";
import { lookGrowth, mergeGrowths, migrateGrownLook, migrateToPerLook, shownStage } from "./mochi/growth";
import { registerHookHandlers } from "./island/hooks";
import { registerPhoneLink } from "./island/phone-link";
import { registerIntegrationHandlers, refreshConfigured } from "./island/integrations";
import { registerShortcutHandlers } from "./island/shortcuts";
import { registerVoiceHandlers } from "./island/okgroovy";
import { registerScreenLook } from "./island/screenlook";
import { registerLiveHandlers } from "./island/live";
import { applySpotify, registerSpotifyHandlers } from "./island/spotify";
import { SPOTIFY_ID, Spotify } from "./core/spotify";
import { Recap } from "./recap/recap";
import { loadLanguage, onLanguageChange, resolveLanguage, setLanguage, systemLanguages } from "./i18n/i18n";
import { capsuleAlpha, glassStrength, glassVars, type GlassLook } from "./core/glass";
import { countCallbacks } from "./core/activity";
import { frameStats, frameTour, frameVerdict, type TourStep } from "./core/frametest";

/** Shows the language Settings asks for ("" = the system's, when Groovy has it). */
function applyLanguage() {
  setLanguage(resolveLanguage(State.settings.language, systemLanguages()));
}

async function main() {
  installErrorReporting("notice");
  const root = document.getElementById("root");
  if (!root) return;

  void Sound.preload();

  // Before the island exists: its canvases size their bitmaps from the pixel
  // ratio once, so the zoom correction has to land first. If zoom was adjusted,
  // wait until the ratio updates (or up to 500ms) so nothing is sized against
  // the stale value.
  const dprBefore = window.devicePixelRatio || 1;
  const zoomChanged = await Bridge.fitZoom(dprBefore);
  if (zoomChanged) {
    for (let i = 0; i < 20 && window.devicePixelRatio === dprBefore; i++) {
      await new Promise((r) => setTimeout(r, 25));
    }
  }

  const island = new Island(root);

  const boot = await Bridge.boot();
  if (boot) {
    State.settings = { ...State.settings, ...boot.settings };
    // Round 3: the old single outfit becomes a Head/Face/Neck layer, once.
    if (migrateSettingsOutfit(State.settings)) void Bridge.saveSettings(State.settings);
    // Grove, Blaze and Tide are now Night, Ember and Frost fully grown, once.
    if (migrateGrownLook(State.settings)) void Bridge.saveSettings(State.settings);
    // Each look grows on its own now: the old record goes to the look he wears, once (round 3E item 12).
    if (migrateToPerLook(State.settings)) void Bridge.saveGrowth(State.settings.growths);
    // The season's wardrobe items are earned, and he dresses for it once (round 5 item 4).
    if (seasonalLaunch(State.settings, new Date())) void Bridge.saveSettings(State.settings);
  }
  // Groovy's look grows while he runs here (round 3 item 6); only the look he
  // wears (round 3E item 12). The clock is Rust's (round 3H item 3): each
  // minute's records come here, kept level with this copy.
  void onEvent<unknown>("growth-changed", (g) => {
    const before = shownStage(lookGrowth(State.settings));
    State.settings.growths = mergeGrowths(State.settings.growths, g);
    const grew = shownStage(lookGrowth(State.settings)) > before;
    // Left running into a new season: it is earned (and dressed for) then too.
    const season = seasonalLaunch(State.settings, new Date());
    if (season) void Bridge.saveSettings(State.settings);
    if (grew || season) State.notify();
  });
  // A language change redraws the island in place: the texts given as tl(…)
  // relabel themselves (views/dom.ts) and the views redraw the rest on this
  // sync. Nothing is rebuilt, so tasks, steps and the chat stay as they are.
  onLanguageChange(() => State.notify());
  // Round 3F item 6: the language's file is in before the first draw.
  await loadLanguage(resolveLanguage(State.settings.language, systemLanguages()));
  applyLanguage();
  // Rust shows the tray and its errors in the same language as the webview.
  void Bridge.setSystemLanguages(systemLanguages());
  island.applySettings();
  State.loadIntegrationTasks();
  if (boot && !boot.cursorPoll) island.followPageCursor();
  await island.desktop.init();

  await onEvent<{ x: number; y: number }>("cursor", ({ x, y }) => island.onCursor(x, y));
  await onEvent<boolean>("pointer-inside", (inside) => island.setPointerInside(inside));

  /** Pause has to reach Rust too, or the pollers keep calling out. */
  const setPaused = (on: boolean) => {
    if (State.paused === on) return;
    State.paused = on;
    void Bridge.setPaused(on);
  };

  await onEvent<string>("tray", (what) => {
    switch (what) {
      case "settings":
        setPaused(false);
        island.alert("settings");
        break;
      case "open":
        setPaused(false);
        island.alert(State.defaultView());
        break;
      case "recap":
        setPaused(false);
        void Recap.open(island);
        break;
      case "wardrobe":
        setPaused(false);
        island.alert("wardrobe");
        break;
      case "pause":
        setPaused(!State.paused);
        if (State.paused) island.fsm.forceHidden();
        else island.reveal();
        break;
    }
  });

  const checkZoom = async () => {
    const dpr = window.devicePixelRatio || 1;
    await Bridge.fitZoom(dpr);
  };

  await onEvent<null>("screen-changed", async () => {
    await checkZoom();
    void Bridge.reposition();
  });

  const mediaQuery = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
  mediaQuery.addEventListener?.("change", () => void checkZoom());

  window.addEventListener(
    "wheel",
    (e) => {
      if (e.ctrlKey) e.preventDefault();
    },
    { passive: false }
  );
  window.addEventListener("keydown", (e) => {
    if (e.ctrlKey && (e.key === "+" || e.key === "-" || e.key === "=" || e.key === "0")) {
      e.preventDefault();
    }
  });

  // Glass (Windows' Acrylic behind the island) or solid: Rust decides from the
  // setting, Windows' transparency switch and battery saver (glass.rs).
  // "blur": Windows blurs behind it; "css": the page's own glass, no blur
  // (round 3B item 1: never a grey square around it).
  // How see-through it is: the Glass strength setting, raised a little over a
  // very bright backdrop (round 3B item 1b).
  let glassLook: GlassLook = "solid";
  let glassBoost = 0;
  const paintGlass = () => {
    const strength = glassStrength(State.settings.glassStrength);
    const v = glassVars(glassLook, strength, glassBoost);
    document.body.style.setProperty("--glass-a", v.a);
    document.body.style.setProperty("--glass-rgb", v.rgb);
    // Each capsule's own glass (Backdrop None / Soft, views/capsules.css).
    document.body.style.setProperty("--cap-a", String(capsuleAlpha(glassLook, strength, glassBoost)));
    document.body.dataset.glass = strength;
  };
  const setGlass = (look: string) => {
    glassLook = look === "blur" || look === "css" ? look : "solid";
    document.body.classList.toggle("glass", glassLook !== "solid");
    document.body.classList.toggle("glass-css", glassLook === "css");
    paintGlass();
  };
  setGlass((await Bridge.islandGlass()) ?? "solid");
  await onEvent<string>("island-glass", setGlass);
  await onEvent<number>("island-glass-boost", (b) => {
    glassBoost = b;
    paintGlass();
  });

  // Settings → Reload sounds: read the sounds folder again, and let them hear it.
  await onEvent<null>("sounds-changed", () => {
    void Sound.reload().then(() => Sound.play("pop"));
  });

  // The settings window writes preferences; apply them here without a restart.
  await onEvent<Settings>("settings-changed", (s) => {
    const previousMain = State.mainPillId;
    const growths = mergeGrowths(State.settings.growths, s.growths);
    State.settings = { ...State.settings, ...s, growths };
    // Instagram turned off: the DMs it kept go (round 7).
    if (State.settings.instagram?.on !== true) Instagram.clear();
    applyLanguage();
    island.applySettings();
    paintGlass();
    State.loadIntegrationTasks();
    // A new main tool comes to the front, as on macOS.
    if (State.mainPillId !== previousMain) State.setFocus(State.mainPillId);
    void refreshConfigured();
  });

  registerHookHandlers(island);
  registerPhoneLink(island);
  registerIntegrationHandlers(island);
  // A call asked for by the native home's Call button: the call code loads only then.
  registerShortcutHandlers(island, () => setPaused(false), () => void import("./voice/call").then((m) => m.CallControl.toggle()));
  registerVoiceHandlers();
  registerScreenLook();
  // Dictation, calls being recorded, « Hey Groovy » and Groovy's messages (flow/live.rs).
  void registerLiveHandlers(island);
  // "My island": a new mail from Windows' notifications pops up when the island has a Mail tile.
  await onEvent<MailNote>("mail-notification", (n) => {
    if (!wantsMail() || !isMailNotification(n.app, currentTiles(State.settings).mailApps)) return;
    Mail.push(n);
    island.alert("notify");
  });
  // Round 7: a new Instagram DM (Rust sends one only while Instagram is on with its tile).
  await onEvent<InstagramDm>("instagram-message", (d) => {
    if (State.settings.instagram?.on !== true) return;
    Instagram.push(d);
    State.notify();
    if (!State.settings.doNotDisturb) island.alert("home");
  });
  // Round 6: Discord's voice state and notifications (discord.rs), while the tile is used.
  await onEvent<unknown>("discord-state", (s) => {
    Discord.set(s);
    State.notify();
  });
  // Connected mail accounts (mail/): the tile's unread count and the Mail panel.
  // Standby, Conversation or Offline (round 3D item 10): shown on the island's rim.
  const showState = (s: RunState) => {
    document.body.dataset.run = s;
  };
  await onEvent<RunState>("runtime-state", showState);
  void Bridge.runtimeState().then((r) => r && showState(r.state));
  // Back in Standby: what the page holds only for a conversation goes.
  await onEvent<null>("runtime-release", () => window.dispatchEvent(new Event("groovy-release")));
  await onEvent<MailInbox[]>("mail-inboxes", (inboxes) => {
    Mail.inboxes = inboxes;
    State.notify();
  });
  void Bridge.mailInboxes().then((inboxes) => {
    if (inboxes) {
      Mail.inboxes = inboxes;
      State.notify();
    }
  });
  registerSpotifyHandlers(island);
  // Rust may have read Spotify before this page listened: ask once.
  if (State.settings.activeIntegrations.includes(SPOTIFY_ID)) {
    void Bridge.spotifyRefresh().then((s) => s && applySpotify(island, s));
  }

  // Monday recap: app start (greeting over), an agent starting work, waking up.
  const checkRecap = () => void Recap.check(island);
  island.onGreetingDone = checkRecap;
  island.onWake = checkRecap;
  await onEvent<null>("recap-check", checkRecap);

  // Near Groovy's 400 MB ceiling (resources/ceiling.rs): the cached pictures go.
  void onEvent<number>("memory-pressure", () => dropSprites());
  // In a call (resources/webview.rs call_changed): the call runs in Rust, the island draws less.
  void onEvent<boolean>("call-light", (on) => island.setCallLight(on === true));
  island.launch();
  if (boot?.smokeView === "frames") void frameTest(island);
  else if (boot?.smokeView === "quiet") void quietTest(island);
  else if (boot?.smokeView === "quiet-minis") void quietTest(island, true);
  else if (boot?.smokeView === "peak") peakHold(island);
  else if (boot?.smokeView === "music") musicPlays(island);
  else if (boot?.smokeView) holdForSmokeTest(island, boot.smokeView);
  if (boot?.capsTrial) capsTrial(island, boot.capsTrial);

  // In a plain browser there is no wake strip behind the cursor: make the whole
  // page wake the island so the visuals can be checked with `npm run dev`.
  if (!IS_TAURI) {
    document.addEventListener("click", () => Sound.resume(), { once: true });
    // For checking the views in a browser (`npm run dev`): open any of them.
    (window as unknown as { groovy: unknown }).groovy = { island, State, Spotify };
  }
}

/**
 * CI's smoke test (scripts/corner-test.ps1) photographs the island's corners:
 * hold it open on the tiles ("home"), or with a pretend track and the Spotify
 * tile grown to 4 ("player", round 3D item 8: the island at its grown size).
 */
/**
 * CI's frame-time test (round 3B item 8b): F → E → Spotify and Mail grown and
 * folded (round 3D item 8) → the detail card → quick settings → the wardrobe
 * → F, each held 1.2 s, every frame timed; then the
 * island folds away so CI can read the idle CPU, and the frames go to Rust.
 */
async function frameTest(island: Island) {
  const track = { id: "spotify:track:frames", title: "Frame test", artist: "Groovy", album: "", duration: 200, artUrl: null };
  const music = (playing: boolean) => {
    Spotify.state = playing
      ? { ...Spotify.state, running: true, installed: true, playing: true, track, position: 10, positionAt: Date.now() }
      : { ...Spotify.state, playing: false };
    State.notify();
  };
  await new Promise((r) => setTimeout(r, 4000));
  island.setPinned(true);
  const steps: TourStep[] = [
    { name: "F", run: () => island.alert("home") },
    { name: "E", run: () => music(true) },
    // Round 3D item 8: Spotify grows to 4 tiles, then Mail to 6 beside the music strip.
    { name: "grown Spotify", run: () => { State.homeExpanded = "music"; State.notify(); } },
    { name: "grown Mail", run: () => { State.homeExpanded = "mail"; State.notify(); } },
    { name: "folded", run: () => { State.homeExpanded = null; State.notify(); } },
    { name: "detail card", run: () => island.setView("overview") },
    { name: "quick settings", run: () => island.setView("settings") },
    { name: "wardrobe", run: () => island.setView("wardrobe") },
    { name: "back to F", run: () => { music(false); island.setView("home"); } },
  ];
  const perStep = await frameTour(steps, 1200);
  const all = Object.values(perStep).flat();
  const stats = frameStats(all);
  const report = {
    stats,
    verdict: frameVerdict(stats),
    steps: Object.fromEntries(Object.entries(perStep).map(([k, v]) => [k, frameStats(v)])),
    deltas: perStep,
    refresh: Math.round(1000 / (stats.p95 || 16.7)),
  };
  island.setPinned(false);
  island.collapse();
  await Bridge.frameReport(report);
}

/**
 * CI's quiet test (round 4F item 7, scripts/quiet-test.ps1): the island is
 * folded, left 8 s to settle, then every timer and frame callback the page
 * runs over 30 s is counted, with where each was set. All of it falls inside
 * the first minute, when the island never sleeps, so the page is awake.
 */
async function quietTest(island: Island, minis = false) {
  const wait = (ms: number) => new Promise((r) => window.setTimeout(r, ms));
  await wait(4000);
  // GROOVY_SMOKE_VIEW=quiet-minis (docs/ui/island/MINIS_ALIVE.md): the same
  // 30 s with Night, Ember and Frost in the corner, looking around. This
  // page only; the settings file is not touched.
  if (minis) {
    // Reported as `life.reduced`: the runner's animation effects may be off.
    miniLifeTest.ignoreReducedMotion = true;
    State.settings = { ...State.settings, islandMinis: { tasks: true, looks: true, alive: true } };
    island.applySettings();
  }
  island.setPinned(false);
  island.collapse();
  await wait(8000);
  // The test's own 30 s wait uses the page's timer from before the counter, so it isn't counted.
  const plainTimeout = window.setTimeout.bind(window);
  const stop = countCallbacks();
  await new Promise((r) => plainTimeout(r, 30_000));
  const count = stop();
  // Round 4F item 9: what the island holds after it settled, its JS heap and the files it loaded.
  const heap = (performance as unknown as { memory?: { usedJSHeapSize: number; totalJSHeapSize: number } }).memory;
  const files = (performance.getEntriesByType("resource") as PerformanceResourceTiming[])
    .map((e) => ({ file: e.name.split("/").pop() ?? e.name, kb: Math.round((e.decodedBodySize || 0) / 1024) }))
    .sort((a, b) => b.kb - a.kb);
  const heapMb = (n?: number) => (n == null ? null : Math.round((n / 1048576) * 10) / 10);
  await Bridge.frameReport({
    quiet: { ...count, mode: State.mode, view: State.view, seconds: 30, ...(minis ? { minis: document.querySelectorAll("#mini-grid canvas").length, rest: (await Bridge.minisRest()) === true, still: island.minisStill(), life: miniLifeState() } : {}) },
    island: { jsHeapMb: heapMb(heap?.usedJSHeapSize), jsHeapTotalMb: heapMb(heap?.totalJSHeapSize), domNodes: document.getElementsByTagName("*").length, files: files.slice(0, 15) },
  });
}

/**
 * CI's peak test (round 3D item 7, scripts/peak-test.ps1): the island held
 * open and turned every 3 s through its grown tiles (Spotify, Mail with the
 * music strip, This PC, Reminders) and the wardrobe, while Rust runs the
 * rest of the scenario.
 */
/**
 * CI's capsule-cost trial (a `ci` build, GROOVY_CAPS_TRIAL): "solid" puts the
 * panel back behind the capsules (no transparent island, no capsule region);
 * "plain" draws them with round corners and no edge shadows; "flat" both.
 */
function capsTrial(island: Island, trial: "solid" | "plain" | "flat") {
  if (trial === "solid" || trial === "flat") {
    State.settings = { ...State.settings, islandBackdrop: "solid" };
    island.applySettings();
  }
  if (trial === "plain" || trial === "flat") {
    const style = document.createElement("style");
    style.textContent = "#island * { corner-shape: round !important; box-shadow: none !important; }";
    document.head.append(style);
  }
  void Bridge.log(`caps trial: ${trial}`);
}

function peakHold(island: Island) {
  const track = { id: "spotify:track:peak", title: "Peak test", artist: "Groovy", album: "", duration: 200, artUrl: null };
  // Round 3D item 8: the grown tiles are the island's heaviest views.
  const grow = (k: "music" | "mail" | "system" | "reminders") => () => {
    island.alert("home");
    State.homeExpanded = k;
  };
  const views = [grow("music"), grow("mail"), grow("system"), grow("reminders"), () => island.setView("wardrobe")];
  let i = 0;
  window.setTimeout(() => {
    island.setPinned(true);
    window.setInterval(() => {
      Spotify.state = { ...Spotify.state, running: true, installed: true, playing: true, track, position: 10, positionAt: Date.now() };
      views[i++ % views.length]();
      State.notify();
      // Report only (capsules, Dec 2026): the page's own share, per view, for the peak test's log.
      const mem = (performance as unknown as { memory?: { usedJSHeapSize: number; totalJSHeapSize: number } }).memory;
      void Bridge.log(`peak page: ${State.view}${State.homeExpanded ? `/${State.homeExpanded}` : ""} call=${State.voiceCall} chat=${State.chatHistory.length} nodes=${document.getElementsByTagName("*").length} heap=${mem ? `${(mem.usedJSHeapSize / 1048576).toFixed(1)}/${(mem.totalJSHeapSize / 1048576).toFixed(1)}` : "?"} MB caps=${document.getElementById("island")?.classList.contains("caps")}`);
    }, 3000);
  }, 4000);
}

/**
 * CI's real-use test (scripts/real-use-test.ps1): music plays the way it does
 * on the owner's PC, nothing pinned. The media session's reports arrive every
 * 2 s (position, the same track), a new track every 20 s with a cover sent as
 * a data URL like spotify.rs sends it, so the compact island shows the track
 * and Groovy dances while Settings sits open in front.
 */
function musicPlays(island: Island) {
  if (!State.settings.activeIntegrations.includes(SPOTIFY_ID)) State.settings.activeIntegrations.push(SPOTIFY_ID);
  let n = 0;
  let track = { id: "", title: "", artist: "Real use", album: "CI", duration: 200, artUrl: null as string | null };
  const cover = (seed: number) => {
    const c = document.createElement("canvas");
    c.width = c.height = 300;
    const ctx = c.getContext("2d");
    if (ctx) {
      for (let i = 0; i < 60; i++) {
        ctx.fillStyle = `hsl(${(seed * 47 + i * 13) % 360} 70% ${30 + ((seed + i) % 40)}%)`;
        ctx.fillRect((i * 37 + seed * 11) % 300, (i * 53 + seed * 7) % 300, 40 + (i % 5) * 20, 40 + (i % 7) * 15);
      }
    }
    return c.toDataURL("image/jpeg", 0.8);
  };
  const next = () => {
    n++;
    track = { ...track, id: `spotify:track:real${n}`, title: `Real use ${n}`, artUrl: `https://i.scdn.co/image/real${n}` };
    applySpotify(island, { ...Spotify.state, running: true, installed: true, playing: true, track, position: 0, positionAt: Date.now() });
    Spotify.artwork = { artUrl: track.artUrl as string, dataUrl: cover(n) };
    State.notify();
  };
  window.setTimeout(() => {
    next();
    let ticks = 0;
    window.setInterval(() => {
      if (++ticks % 10 === 0) return next();
      const s = Spotify.state;
      applySpotify(island, { ...s, track: s.track ? { ...s.track } : null, position: (Date.now() - s.positionAt) / 1000 + s.position, positionAt: Date.now() });
    }, 2000);
  }, 4000);
}

function holdForSmokeTest(island: Island, view: "home" | "player") {
  const track = { id: "spotify:track:smoke", title: "Smoke test", artist: "Groovy", album: "", duration: 200, artUrl: null };
  window.setTimeout(() => {
    island.setPinned(true);
    // Held there: a notice (the AI choice, on a fresh install) doesn't move it.
    window.setInterval(() => {
      if (view === "player" && !(Spotify.state.playing && Spotify.state.track?.id === track.id)) {
        Spotify.state = { ...Spotify.state, running: true, installed: true, playing: true, track, position: 10, positionAt: Date.now() };
        State.notify();
      }
      if (State.mode !== "expanded" || State.view !== "home") island.alert("home");
      if (view === "player" && State.homeExpanded !== "music") {
        State.homeExpanded = "music";
        State.notify();
      }
    }, 500);
  }, 4000);
}

void main();
