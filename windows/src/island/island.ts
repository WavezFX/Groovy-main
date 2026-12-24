// The island: DOM shell, sizing animation, Groovy placement, mouse handling.
// Mirrors IslandRootView.swift + IslandWindowController.swift.

import { MAX_STAGE, freshGrowth, highestReached, lookGrowth, lookStarted, setLookGrowth, shownStage } from "../mochi/growth";
import { available } from "../mochi/wardrobe";
import { nameOf } from "../mochi/naming";
import { parseEarned } from "../mochi/seasons";
import { flavorOf } from "../core/sounds-synth";
import { showError } from "../views/toast";
import { Tracked, Spring, clamp } from "../core/anim";
import { CLICK_AWAY } from "../core/autoclose";
import { Bridge, IS_TAURI, onDragDrop, onEvent, type TaskItem } from "../core/bridge";
import {
  EXPANDED_CORNER, EXPANDED_W, LIVE_STRIP_H, LIVE_STRIP_W, NOTCH_W, PANEL_H, PANEL_W,
  ROUNDED_CORNER, botGlowColor, botGlowOpacity, botPosition, chatPromptHeight,
  islandSize,
  HOME_GROWN,
  QUESTION_PICKER_H,
  type BotEmoteName, type IslandMode, type IslandViewName,
} from "../core/layout";
import { Sound } from "../core/sound";
import { State } from "../core/state";
import { SPOTIFY_ID, islandDances } from "../core/spotify";
import { BotEngine } from "../mochi/engine";
import { SEED_ISLAND, SeedIntro, seedKind } from "../mochi/seed";
import { MOTION, duration, easeOut, reducedMotion } from "../core/motion";
import { DebouncedSave, chooseLook, shownLook } from "../core/lookchoice";
import { armMiniLife, createMiniBot, miniBotsMoving, pruneMiniBots, onMiniRedraw, onMiniRest, redrawQuietMinis, setMiniLife, syncMiniBotStates, tickMiniBots } from "../mochi/minibots";
import { parseSkin } from "../mochi/skins";
import { clearSlot, currentWardrobe, tryOn, wear } from "../mochi/appearance";
import { VoiceHost } from "./voice";
import { Notices, liveBusy } from "./live";
import { buildLiveBar } from "../views/livebar";
import { BreakControl, Breaks, BREAKS, ReminderControl, snoozeReminder } from "./breaks";
import { speak } from "../voice/speak";
import { t } from "../i18n/i18n";
import { UploadCanvas } from "../upload/canvas";
import { USC, UploadSeq } from "../upload/sequence";
import { closePlanCard } from "../views/usage";
import { CAPSULE_VIEWS, CapsuleLayer, setLookAccent } from "./capsules";
import { installTips, type Tips } from "../views/tip";
import { buildHeader, buildViews, type ViewActions, type ViewHost } from "../views/views";
import { h } from "../views/dom";
import { IslandStateMachine } from "./fsm";
import { IslandSleep, QUIET_MS, type Quiet } from "./sleep";
import { dropSprites } from "../mochi/sprites";
import { refreshHookPills } from "./integrations";
import { DesktopLink } from "./desktop";
import type { ViewCommand } from "./shortcuts";
import { DRAG_THRESHOLD } from "../mochi/desktop-logic";
import {
  PILL_BOT, PILL_GAP, PILL_HIT_MARGIN, PILL_MINI_INSET, PILL_MORPH_MS, PILL_OPEN_R, PILL_OVERSHOOT, PILL_W_ALONE,
  cornerShapeSupported, easeOutSoftBack, insideSquircle, morphPlan, parseShape, pillRadii, pillRestSize, squirclePath, type Leg,
} from "../core/pill";
import { DEFAULT_ANCHOR, PILL_DOUBLE_CLICK_MS, anchorStyle, anchoredRect, isDrag, nudgeFor, parseAnchor, type PillAnchor } from "../core/pillmove";
import { capMinis, maxChatHeight, maxIslandHeight, miniItems, parseDepth, parseMiniPrefs, viewHeight, type LiveActivity, type MiniItem } from "../core/islandprefs";

const BOT_OVERHANG = 40;
const CLAUDE_DESKTOP_ID = "agent_claude-desktop";
/** Extra canvas on each side of Groovy, for wide items (the straw sun hat, the pool ring). */
const BOT_SIDE = 24;
/** One frame in ten (10 fps) for his looping animation in the small island. */
const SLOW_FRAME_MS = 100;
/** In a call, the island's fastest pace: the slow pace's (10 frames a second). */
const CALL_FRAME_MS = SLOW_FRAME_MS;
/**
 * The corner's minis' turns (docs/ui/island/MINIS_ALIVE.md) draw at 24 fps:
 * a 13 px mini needs no more, and it halves the frames of each burst.
 */
const MINI_FRAME_MS = 42;
/** The glow around Groovy is drawn this big once, then scaled by transform. */
const GLOW_BOX = 100;
/** A look try-on ends by itself after this, should its mouseleave be lost. */
const LOOK_PREVIEW_MS = 4000;
/** Same margin as the Rust hit test (src-tauri/src/island.rs). */
const HIT_MARGIN = 14;

/** The three views the drop sequence owns; leaving them stops the engine. */
const UPLOAD_VIEWS: ReadonlySet<IslandViewName> = new Set(["upload", "uploading", "choose"]);

/** Seconds between the drop and the moment the progress bar starts filling. */
const PRE_PROGRESS = USC.T_PROG_START - USC.T_DROP;

export class Island {
  readonly fsm = new IslandStateMachine();
  /** Groovy on the desktop: his life cycle and the drag out of the island. */
  readonly desktop: DesktopLink;

  private root: HTMLElement;
  private islandEl!: HTMLElement;
  private clipEl!: HTMLElement;
  private contentEl!: HTMLElement;
  /** The open island's floating capsules (capsules.ts): the backdrop and the region. */
  private caps!: CapsuleLayer;
  /** The island's one tooltip capsule (views/tip.ts). */
  private tips!: Tips;
  /** Where the open view's .face-slot is (island coordinates), measured when the view changes. */
  private faceAt: { cx: number; cy: number; d: number } | null = null;
  private faceDirty = true;
  private viewsEl!: HTMLElement;
  private botCanvas!: HTMLCanvasElement;
  private botGlow!: HTMLElement;
  private greetingCanvas!: HTMLCanvasElement;
  private miniGrid!: HTMLElement;
  /** The name of the little Groovy under the pointer (or focused), beside the corner. */
  private miniLabel!: HTMLElement;
  /** The corner's minis as last drawn, by key. */
  private miniShown: MiniItem[] = [];
  /** Where the corner sits, in island coordinates, for the hover check. */
  private miniBox = { x: 0, y: 0, w: 0, h: 0 };
  private overMinis = false;
  private countdown!: HTMLElement;
  private wakeStrip!: HTMLElement;

  private header!: ViewHost;
  private views!: Map<IslandViewName, ViewHost>;
  private uploadCanvas!: UploadCanvas;

  private width = new Tracked(NOTCH_W);
  private height = new Tracked(0);
  private radius = new Tracked(ROUNDED_CORNER);
  /** The pill's corners are wider than tall when folded: their height (radius is their width). */
  private radiusY = new Tracked(ROUNDED_CORNER);
  private botCx = new Spring(46);
  private botCy = new Spring(16);
  private botSize = new Spring(10);
  /** Settings → Island → Shape is Pill (core/pill.ts): a floating squircle capsule. */
  private pill = false;
  /** CSS draws the squircle itself (`corner-shape`); else a clip-path and an SVG edge. */
  private readonly cornerShape = cornerShapeSupported();
  /** The fallback's edge highlight, made only when it is needed. */
  private pillEdge: SVGPathElement | null = null;
  private pillEdgeSvg: SVGSVGElement | null = null;
  private lastClip = "";
  /** How the island grows from a moved pill (pill move; Rust's pill_place.rs). */
  private anchor: PillAnchor = DEFAULT_ANCHOR;
  /** The anchor the island's CSS was last placed for ("" for Classic). */
  private placedFor = "";
  /** The folded pill's size as last told to Rust. */
  private foldedSent = "";
  /** Hidden away ("Hide for 1 hour", "Hide until I call Groovy"). */
  private away = false;
  /** When the folded pill was last clicked open (a second click soon after: double-click). */
  private foldedClickAt = -Infinity;

  private engine = new BotEngine();
  /** Held open by a brain setup or a voice call (see the update loop). */
  private holding = false;
  private voice = new VoiceHost(this.engine, { openChat: () => this.alert("prompt") });
  private breaks = new Breaks({
    show: () => {
      Sound.play("greet");
      this.engine.triggerEmote("happy", 1.5);
      this.alert("note");
      const kind = State.breakDue;
      if (kind && State.settings.voiceEnabled && State.settings.voiceSpeak) {
        void speak(`${t(BREAKS[kind].title)} ${t(BREAKS[kind].detail)}`, State.settings.voiceTts);
      }
    },
  });
  /** Look choices are saved once after 300 ms of quiet (round 3B item 4). */
  private lookSave = new DebouncedSave(() => void Bridge.saveSettings(State.settings));
  private lookPreviewTimer: number | null = null;

  /** The launch intro ("Seed"): made at launch, let go when it ends. */
  private intro: SeedIntro | null = null;
  private introUsed = false;
  private greetingShown = false;

  private running = false;
  /**
   * The loop runs only for the corner minis' turn: it draws just them (not
   * Groovy, the geometry or the views) and doesn't count as "moving" for
   * sleep, so a glance never keeps the island awake.
   */
  private minisOnly = false;
  /** The island asked to sleep (or sleeps): the minis' turns stop. */
  private minisAsleep = false;
  /**
   * A call is on (Rust's "call-light"): the call runs in Rust and the island only
   * shows it, so it draws at most CALL_FRAME_MS (100 ms) apart (geometry still morphs at
   * full rate), its cached pictures go, and its webview is at the Low memory target.
   */
  private callLight = false;
  /** Round 4F item 1: the resting island asks to sleep; Rust wakes it. */
  // Round 4F item 9: the wardrobe's cached pictures (up to 64 canvases) go
  // before he sleeps; they are drawn again when the wardrobe next opens.
  private readonly sleep = new IslandSleep(() => this.quiet(), async () => {
    dropSprites();
    // Asleep, nothing of the page runs: the minis' one timer is cleared first.
    this.minisAsleep = true;
    armMiniLife();
    const slept = (await Bridge.islandSleep()) === true;
    if (!slept) {
      this.minisAsleep = false;
      armMiniLife();
    }
    return slept;
  }, QUIET_MS, (resting) => {
    // At rest the page keeps nothing it can draw again (the wardrobe's pictures),
    // and its webview runs at the Low memory target until he moves.
    if (resting) dropSprites();
    void Bridge.islandRest(resting).catch(() => {});
  });

  private quiet(): Quiet {
    const live = State.live.phase !== "idle";
    return {
      expanded: State.mode === "expanded",
      moving: this.running && !this.minisOnly,
      talking: live || State.voiceCall || State.voiceListening || State.voiceSpeaking || State.dictating || State.callState !== "idle",
      asking: State.pendingApproval != null || State.reminderDue != null || State.breakDue != null || State.brainSetup != null,
      notice: Notices.current != null,
      strip: this.stripActive(),
      away: State.mochiOnDesktop || State.fileDragOver || UploadSeq.isActive,
    };
  }
  private lastFrame = 0;
  private dirty = true;
  private canvasPx = 0;

  // Rust starts the window at full size so the launch greeting has room.
  private collapsed = false;
  private keysWanted = false;
  private tileGrown = false;
  /** A full-screen app or game has the screen: hovering doesn't open the island (round 3C item 2). */
  private fullScreenBusy = false;
  /** The island asked for keyboard focus (chat, quick settings, "Click away"). */
  private focusWanted = false;
  private collapseTimer: number | null = null;
  private wasInIsland = false;
  /** Last shape handed to Rust for the click-through test. */
  private pushedRect = { x: -1, y: -1, w: -1, h: -1, r: -1, ry: -1 };

  // Bot hover → love (IslandWindowController.botHoverIn)
  private botHovering = false;
  private botHoverTimer: number | null = null;
  private lastLoveTime = 0;
  private botHoverStart = { x: 0, y: 0 };

  private confusedRecovery: number | null = null;
  private prevViewBeforeConfused: IslandViewName = "overview";
  private lastSyncedView: IslandViewName | null = null;

  /** The launch greeting ended, or the island came out of hidden — two of the
   *  moments the Monday recap may open (see src/recap/recap.ts). */
  onGreetingDone: (() => void) | null = null;
  onWake: (() => void) | null = null;

  /** Where a press on Groovy started: moving past DRAG_THRESHOLD drags him out. */
  private botPress: { x: number; y: number } | null = null;

  /** The next reveal from hidden makes no peek (music starting, as on macOS). */
  private silentReveal = false;

  /** Drop sequence bookkeeping: last tick played, and whether the ✓ has fired. */
  private uploadTens = 0;
  private uploadDone = false;

  constructor(root: HTMLElement) {
    this.root = root;
    this.desktop = new DesktopLink({
      reveal: () => this.reveal(),
      wardrobeFromDesktop: () => this.wardrobeFromDesktop(),
      dizzyFromDesktop: () => this.handleDizzy(),
    });
    this.build();
    this.wireFsm();
    this.wireInput();
    this.engine.onDizzy = () => this.handleDizzy();
    this.engine.onWake = () => this.ensureRunning();
    State.subscribe(() => {
      this.dirty = true;
      this.ensureRunning();
      this.voice.sync();
      this.syncLive();
    });
    this.voice.sync();
    BreakControl.done = () => {
      this.breaks.done();
      Sound.play("pop");
      this.setView(State.defaultView());
    };
    BreakControl.snooze = () => {
      this.breaks.snooze();
      this.setView(State.defaultView());
    };
    // Reminders come due in Rust (tasks.rs), once each.
    void onEvent<TaskItem>("reminder", (task) => this.showReminder(task));
    // Moving the pill (pill move): which way it grows from where it was put,
    // and whether it is hidden away for now.
    void onEvent<unknown>("island-anchor", (a) => this.setAnchor(parseAnchor(a)));
    void Bridge.islandAnchor().then((a) => a && this.setAnchor(parseAnchor(a)));
    void onEvent<number | null>("island-away", () => {
      this.away = true;
      if (State.mode === "expanded") this.collapse();
    });
    void onEvent<null>("island-back", () => (this.away = false));
    // Back from sleep (round 4F item 1): draw once, then rest again.
    // The corner's quiet minis draw one frame again too: a resumed webview may
    // have dropped their pixels, and they don't redraw at rest.
    onMiniRedraw(() => this.ensureRunning(true));
    // The minis look around only while the corner is on show, folded, awake and
    // seen, with the setting on; Rust says when the PC wants quiet (Game Mode,
    // a full-screen app, battery saver). Anything else: no timer at all.
    setMiniLife(() => this.minisMayMove(), async () => (await Bridge.minisRest()) === true);
    onMiniRest((r) => void Bridge.log(`island: minis ${r ? "keep still (Game Mode, full screen or battery saver)" : "may look around again"}`));
    // Native island (Rust UI stage 1): the folded island goes back to the native pill soon after it folds.
    void Bridge.nativeIsland().then((on) => { if (on === true) this.sleep.native((why) => void Bridge.log(`island: the folded web island is kept (${why})`).catch(() => {})); }).catch(() => {});
    void onEvent<number>("island-woke", () => {
      this.minisAsleep = false;
      redrawQuietMinis();
      this.ensureRunning();
      armMiniLife();
    });
    document.addEventListener("visibilitychange", () => {
      armMiniLife();
      if (document.visibilityState !== "visible") return;
      redrawQuietMinis();
      this.ensureRunning();
    });
    const endReminder = () => {
      State.reminderDue = null;
      State.notify();
      this.setView(State.defaultView());
    };
    ReminderControl.done = () => {
      const r = State.reminderDue;
      if (r) void Bridge.taskSetDone(r.id, true).catch(showError);
      Sound.play("pop");
      endReminder();
    };
    ReminderControl.snooze = () => {
      const r = State.reminderDue;
      if (r) void snoozeReminder(Bridge, r).catch(showError);
      endReminder();
    };
  }

  /** A reminder came due: Groovy pops out with it, and says it when voice is on. */
  private showReminder(task: TaskItem) {
    if (State.pendingApproval || State.voiceCall) {
      // Never on top of something that needs you: it waits a minute.
      setTimeout(() => this.showReminder(task), 60_000);
      return;
    }
    State.breakDue = null;
    State.reminderDue = { id: task.id, text: task.text };
    State.noteMessage = task.text;
    Sound.play("greet");
    this.engine.triggerEmote("happy", 1.5);
    this.alert("note");
    if (State.settings.voiceEnabled && State.settings.voiceSpeak) {
      void speak(`${t("Reminder")}: ${task.text}`, State.settings.voiceTts);
    }
    State.notify();
  }

  private noticeTimer: number | null = null;

  /** The badge and the live strip while Groovy listens (views/livebar.ts). */
  private topCap: HTMLElement | null = null;
  private liveBar = buildLiveBar({ setStrip: (on) => this.setLiveStrip(on) });
  /** The strip instead of the badge, for what is listening now. */
  private liveStrip = false;
  private liveShown: string | null = null;

  /** The strip shows (compact island) rather than the badge. */
  private stripActive(): boolean {
    return this.liveStrip && this.liveShown !== null && State.mode === "compact";
  }

  setLiveStrip(on: boolean) {
    this.liveStrip = on;
    Sound.play("blip");
    if (on) {
      if (State.mode === "expanded") this.collapse();
      else if (State.mode === "hidden") this.fsm.reveal();
    } else {
      this.alert(State.defaultView());
    }
    this.syncLive();
    this.animateGeometry();
  }

  /** Something started or stopped listening: badge, strip, and staying on screen. */
  private syncLive() {
    const view = this.liveBar.sync(this.liveStrip);
    const kind = view && view.kind !== "message" ? view.kind : null;
    if (kind !== this.liveShown) {
      const started = kind !== null && this.liveShown === null;
      this.liveShown = view ? view.kind : null;
      // Settings → Voice → While listening, show: the badge (default) or the strip.
      if (started) this.liveStrip = State.settings.listeningView === "strip";
      if (!view) this.liveStrip = false;
      if (started && this.fsm.state === "hidden") this.fsm.reveal();
      this.animateGeometry();
    } else if (view) {
      this.liveShown = view.kind;
    }
    document.body.classList.toggle("live-on", view !== null);
    this.liveBar.el.classList.toggle("in-compact", State.mode === "compact");
    // Open, the badge ("Talking with Groovy 1:23") takes the model chip's place
    // in the top bar instead of floating over it; folded or as the strip it
    // stays on the island itself.
    const inBar = !!view && State.mode === "expanded" && !this.liveStrip;
    const home = inBar ? this.header.el.querySelector<HTMLElement>(".live-home") : this.islandEl;
    if (home && this.liveBar.el.parentElement !== home) {
      this.liveBar.el.remove();
      home.append(this.liveBar.el);
    }
    this.liveBar.el.classList.toggle("in-bar", inBar);
    this.header.el.classList.toggle("live-in-bar", inBar);
  }

  /**
   * A message from Groovy (flow/live.rs, what the bottom pill used to say):
   * the island opens on it, unless a card waits for an answer or a call is on,
   * then it waits its turn. It goes by itself after its time, not while the
   * pointer is on the island.
   */
  /** Quick settings folds back, and with "Click away" the island folds too. */
  private clickedAway() {
    if (State.mode !== "expanded" || !this.focusWanted) return;
    const clickAway = State.settings.autoCloseInterval === CLICK_AWAY;
    if (State.view === "settings") {
      this.setView("home");
      if (!clickAway) return;
    }
    // A grown tile folds back first (round 3D item 8).
    if (State.view === "home" && State.homeExpanded) {
      this.foldTile();
      if (!clickAway) return;
    }
    if (clickAway && !State.isPinned && !State.pendingApproval && State.view !== "prompt") this.collapse();
  }

  showNotice() {
    const n = Notices.current;
    if (!n) return;
    if (State.pendingApproval || State.voiceCall || State.reminderDue || (State.mode === "expanded" && State.view === "greeting")) {
      window.setTimeout(() => this.showNotice(), 3000);
      return;
    }
    this.alert("notify");
    State.notify();
    if (this.noticeTimer !== null) clearTimeout(this.noticeTimer);
    const expire = () => {
      this.noticeTimer = null;
      if (Notices.current?.id !== n.id) return;
      if (this.wasInIsland) {
        this.noticeTimer = window.setTimeout(expire, 1000);
        return;
      }
      Notices.dismiss(n.id);
      if (Notices.current) this.showNotice();
      else if (State.mode === "expanded" && State.view === "notify") this.collapse();
    };
    this.noticeTimer = window.setTimeout(expire, Math.max(3, n.seconds) * 1000);
  }

  /** The request has its answer: the card goes and the session carries on. */
  private closeApproval() {
    State.endApproval();
    this.fsm.pinned = false;
    this.setView(State.defaultView());
  }

  /**
   * Folds a card that is waiting for an answer down to the compact island,
   * without answering it (Mac #290). Nothing is decided: the request keeps
   * waiting, the island stays on screen, and opening it shows the card again.
   */
  foldApproval() {
    if (!State.pendingApproval || State.mode !== "expanded") return;
    State.isPinned = true;
    this.fsm.pinned = true;
    this.fsm.forcePetit();
  }

  // ── DOM ─────────────────────────────────────────────────────────────────────

  private build() {
    const actions: ViewActions = {
      setView: (v) => this.setView(v),
      cancelDrop: () => this.discardDrop(),
      collapse: () => this.collapse(),
      foldApproval: () => this.foldApproval(),
      setFocus: (id) => {
        State.setFocus(id);
        Sound.play("blip");
        // A pill with a waiting request opens on its card: going back to it
        // after looking at another pill brings the card up again.
        const req = State.pendingApproval;
        if (req?.pillId === id) this.setView(req.questions ? "question" : "approval");
      },
      openTerminal: () => {
        const task = State.focusTask;
        // Sessions from the Claude desktop app live there, not in a terminal.
        if (task?.id === CLAUDE_DESKTOP_ID) void Bridge.openClaudeDesktop();
        else void Bridge.openSession(task?.sessionId ?? null, task?.sessionCwd ?? null);
      },
      // The ↗ button — same targets as openAgentTarget() on macOS.
      openTarget: () => {
        const task = State.focusTask;
        if (!task) return;
        const urls: Record<string, string> = {
          integration_resend: "https://resend.com/emails",
          integration_vercel: "https://vercel.com/dashboard",
          integration_github: "https://github.com/pulls",
          integration_stripe: "https://dashboard.stripe.com/payments",
          integration_notion: "https://notion.so",
          integration_calcom: "https://app.cal.com/bookings",
          integration_neon: "https://console.neon.tech/app/projects",
        };
        if (task.id === CLAUDE_DESKTOP_ID) void Bridge.openClaudeDesktop();
        else if (task.id === "integration_claude" || task.sessionId) {
          void Bridge.openSession(task.sessionId ?? null, task.sessionCwd ?? null);
        } else if (task.id === "integration_n8n") void Bridge.openN8n();
        else if (task.id === SPOTIFY_ID) void Bridge.spotifyOpen();
        else if (urls[task.id]) void Bridge.openUrl(urls[task.id]);
      },
      openUrl: (url) => {
        if (url) void Bridge.openUrl(url);
      },
      decide: (d) => {
        const req = State.pendingApproval;
        void Bridge.log(`decide ${d} req=${req?.requestId ?? "none"}`);
        if (!req) return;
        Sound.play(d === "deny" ? "blip" : "approve");
        void Bridge.approvalDecision(req.requestId, d);
        this.closeApproval();
      },
      answer: (answers) => {
        const req = State.pendingApproval;
        if (!req) return;
        Sound.play("approve");
        void Bridge.approvalAnswer(req.requestId, answers);
        this.closeApproval();
      },
      answerInTerminal: () => {
        const req = State.pendingApproval;
        if (!req) return;
        Sound.play("blip");
        void Bridge.approvalDecline(req.requestId);
        this.closeApproval();
      },
      toggleSound: () => {
        State.settings.soundEnabled = !State.settings.soundEnabled;
        Sound.setEnabled(State.settings.soundEnabled);
    Sound.quiet = !!State.settings.doNotDisturb;
        void Bridge.saveSettings(State.settings);
        State.notify();
      },
      setVolume: (v) => {
        State.settings.soundVolume = v;
        Sound.setVolume(v);
        void Bridge.saveSettings(State.settings);
        State.notify();
      },
      setAutoClose: (s) => {
        State.settings.autoCloseInterval = s;
        this.fsm.homeToPetitDelay = s;
        void Bridge.saveSettings(State.settings);
        State.notify();
      },
      openSettingsWindow: () => void Bridge.openSettingsWindow(),
      blip: () => Sound.play("blip"),
      dress: (change) => {
        // Head, face and neck each on their own (round 3): only that slot changes.
        const prefs = currentWardrobe(State.settings.wardrobe);
        // A locked item (a stage to reach, a season to come) is not put on; one worn can come off.
        const isItem = change !== "all" && change !== "head" && change !== "face" && change !== "neck";
        if (isItem && !prefs.appearance.layers.includes(change)
          && !available(change, highestReached(State.settings), parseEarned(State.settings.seasonalEarned))) {
          Sound.play("blip");
          return;
        }
        const layers = change === "all" || change === "head" || change === "face" || change === "neck"
          ? clearSlot(prefs.appearance.layers, change)
          : wear(prefs.appearance.layers, change).layers;
        State.settings.wardrobe = { ...prefs, appearance: { ...prefs.appearance, layers } };
        State.wardrobePreview = null;
        void Bridge.saveSettings(State.settings);
        Sound.play("pop");
        this.engine.triggerEmote("proud");
        State.notify();
      },
      previewOutfit: (outfit) => {
        State.wardrobePreview = outfit;
        State.notify();
      },
      chooseLook: (look) => {
        // Chosen: the try-on ends, the choice shows at once and is saved once.
        this.clearLookPreview();
        if (parseSkin(State.settings.groovyLook) === look) return;
        chooseLook(State.settings, look);
        this.lookSave.schedule();
        Sound.setFlavor(flavorOf(look));
        Sound.play("pop");
        this.engine.triggerEmote("proud");
        State.notify();
      },
      hatch: (look, name) => {
        // Round 5 item 6: his look and his name, chosen as he hatches; saved once.
        this.clearLookPreview();
        // Only the chosen hatchling's clock starts (round 3E item 12): the
        // minute the intro gave the look he hatched as is not kept.
        State.settings.growths = { [look]: freshGrowth(undefined, 0) };
        chooseLook(State.settings, look);
        State.settings.assistant = { ...State.settings.assistant, name };
        State.settings.hatchDone = true;
        void Bridge.saveSettings(State.settings);
        Sound.setFlavor(flavorOf(look));
        Sound.play("pop");
        this.engine.triggerEmote("happy", 1.2);
        this.dropPin();
        this.setView(State.defaultView());
        State.notify();
      },
      previewLook: (look) => {
        State.lookPreview = look;
        // A lost mouseleave never pins a try-on: it ends by itself.
        if (this.lookPreviewTimer !== null) window.clearTimeout(this.lookPreviewTimer);
        this.lookPreviewTimer = look ? window.setTimeout(() => this.clearLookPreview(), LOOK_PREVIEW_MS) : null;
        State.notify();
      },
    };

    this.wakeStrip = h("div", { id: "wake-strip" });
    this.botGlow = h("div", { id: "bot-glow" });
    this.botCanvas = h("canvas", { id: "bot-canvas" });
    this.greetingCanvas = h("canvas", { id: "greeting-canvas" });
    this.miniGrid = h("div", { id: "mini-grid", role: "toolbar", "aria-label": t("Little Groovys") });
    this.miniLabel = h("div", { id: "mini-label", "aria-hidden": "true" });
    this.countdown = h("div", { id: "countdown" });

    this.header = buildHeader(actions);
    this.views = buildViews(actions, () => this.animateGeometry());
    // The chat's model chip lives in the top bar's capsule.
    const chip = this.views.get("prompt")?.headerItem;
    if (chip) this.header.el.querySelector(".header-slot")?.append(chip);
    this.topCap = this.header.el.querySelector<HTMLElement>(".top-cap");
    this.viewsEl = h("div", { id: "views" });
    for (const v of this.views.values()) this.viewsEl.append(v.el);
    this.contentEl = h("div", { id: "content" }, this.header.el, this.viewsEl);

    // The drop sequence draws the card, the bar and its own Groovy. It sits under
    // the header, which stays visible on top of it exactly as on macOS.
    this.uploadCanvas = new UploadCanvas({
      ask: () => {
        State.promptContext = State.droppedFile
          ? { kind: "file", name: State.droppedFile.name, path: State.droppedFile.path }
          : null;
        this.setView("prompt");
      },
      cancel: () => this.discardDrop(),
    });

    this.clipEl = h(
      "div",
      { id: "island-clip" },
      this.greetingCanvas,
      this.uploadCanvas.el,
      this.contentEl,
    );
    this.islandEl = h(
      "div",
      { id: "island" },
      this.clipEl,
      this.botGlow,
      this.botCanvas,
      this.miniGrid,
      this.miniLabel,
      this.countdown,
      this.liveBar.el,
    );
    // Measured against where the island is going, so a morph sets the region once (capsules.ts).
    this.caps = new CapsuleLayer(this.islandEl, this.contentEl, () => this.goalRect());
    // The capsules have faded out of a fold: the folded shape and its region now.
    this.caps.onReleased = () => {
      this.pushedRect = { x: -1, y: -1, w: -1, h: -1, r: -1, ry: -1 };
      this.applyGeometry();
      this.ensureRunning();
    };
    // A streamed word or the picker moved the capsules: his face may have moved too.
    this.contentEl.addEventListener("capsules-changed", () => (this.faceDirty = true));
    // Groovy's own tooltip for everything in the island (views/tip.ts), in the region while it shows.
    this.tips = installTips(this.islandEl, () => this.caps.refresh());
    // The conversation scrolled: his face moved with his latest reply.
    this.contentEl.addEventListener("scroll", () => (this.faceDirty = true), { capture: true, passive: true });

    const dpr = Math.min(2, window.devicePixelRatio || 1);
    this.greetingCanvas.width = Math.round(EXPANDED_W * dpr);
    this.greetingCanvas.height = Math.round(150 * dpr);
    this.greetingCanvas.style.width = `${EXPANDED_W}px`;
    this.greetingCanvas.style.height = "150px";

    this.root.append(this.wakeStrip, this.islandEl);
    this.applyGeometry();
  }

  // ── FSM ─────────────────────────────────────────────────────────────────────

  private wireFsm() {
    this.fsm.homeToPetitDelay = State.settings.autoCloseInterval;
    // Typing in the island (the chat, a search) or dictating keeps it open.
    this.fsm.holdOpen = () => {
      const a = document.activeElement as HTMLElement | null;
      const typing = !!a && (a.tagName === "INPUT" || a.tagName === "TEXTAREA" || a.isContentEditable);
      return typing || State.dictating;
    };
    // While Groovy listens, the compact island (with its badge or strip) stays.
    this.fsm.stayVisible = () => liveBusy() || State.voiceCall;
    this.fsm.openOnHover = State.settings.openOnHover;
    this.fsm.hoverAllowed = () => !this.fullScreenBusy && !this.overMinis;
    this.fsm.keepVisible = State.settings.keepVisible !== false;
    if (this.fsm.keepVisible && this.fsm.state === "hidden" && this.greetingShown) this.fsm.reveal();
    this.fsm.onTransition = (from, to) => {
      // The greeting is over, however it ended: back to his desktop spot.
      if (from === "groovy" && to !== "groovy") this.desktop.launch();
      switch (to) {
        case "hidden":
          this.setMode("hidden");
          break;
        case "petit":
          if (from === "groovy") this.intro?.interrupt();
          else if (from === "hidden" && !this.silentReveal) Sound.play("peek");
          this.setMode("compact");
          if (from === "groovy") State.view = State.defaultView();
          if (!this.wasInIsland) this.fsm.mouseLeft();
          break;
        case "home":
          this.expand(State.defaultView());
          if (!this.wasInIsland) this.fsm.mouseLeft();
          // Hooks may have been installed in a terminal since: the idle cards
          // say so on the next open, without polling while the island is shut.
          void refreshHookPills();
          break;
        case "groovy":
          this.expand("greeting");
          // Once per launch: a second "groovy" goes straight on to the open island.
          if (!this.startIntro()) queueMicrotask(() => this.fsm.greetComplete());
          break;
      }
      State.notify();
      if (from === "hidden") this.onWake?.();
    };
  }

  launch() {
    this.fsm.launch();
  }

  /** Ends a look try-on (the wardrobe closed, a look was chosen, or it timed out). */
  private clearLookPreview(notify = true) {
    if (this.lookPreviewTimer !== null) window.clearTimeout(this.lookPreviewTimer);
    this.lookPreviewTimer = null;
    if (State.lookPreview === null) return;
    State.lookPreview = null;
    if (notify) State.notify();
  }

  /**
   * The Seed intro, once per launch: the first one ever, one with a stage
   * reached since the last launch, or a plain hello; a still fade-in when
   * Windows' animations are off.
   */
  private startIntro(): boolean {
    if (this.introUsed) return false;
    this.introUsed = true;
    const g = lookGrowth(State.settings);
    const reduced = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
    const kind = seedKind(g.seen, g.reached, reduced);
    // The very first hatching: he is chosen and named once it ends (round 5 item 6).
    const choose = g.seen < 0 && !State.settings.hatchDone;
    const name = nameOf(State.settings);
    const appearance = currentWardrobe(State.settings.wardrobe).appearance;
    const worn = tryOn(appearance.layers, null);
    const intro = new SeedIntro(kind, {
      skin: parseSkin(State.settings.groovyLook),
      stage: kind === "grew" ? Math.min(g.seen, shownStage(g)) : shownStage(g),
      next: shownStage(g),
      appearance,
      outfit: worn[0] ?? "none",
      layers: worn.slice(1),
      lite: State.settings.assistant.performanceProfile === "lightweight",
    }, kind === "grew" && shownStage(g) === MAX_STAGE
      // Round 5 item 2: the final form, six months after he hatched.
      ? { title: t("Six months together. Thank you."), sub: t("{name} is fully grown.", { name }) }
      : kind === "grew"
      ? { title: t("{name} reached stage {n}!", { name, n: shownStage(g) }), sub: t("I grew while you were away.") }
      : { title: choose ? t("Hi, I'm Groovy.") : t("Hi, I'm {name}.", { name }), sub: t("I'll grow the longer we work together.") });
    intro.onGrow = () => this.animateGeometry();
    intro.onComplete = () => {
      if (this.intro === intro) this.intro = null;
      // Nothing of it is kept: its canvas gives its pixels back too.
      this.greetingCanvas.width = 1;
      this.greetingCanvas.height = 1;
      this.fsm.greetComplete();
      this.onGreetingDone?.();
      // Asked again at the end: another window may have hatched him meanwhile.
      if (choose && !State.settings.hatchDone) {
        // Open on the three hatchlings until one is chosen and named.
        this.fsm.pinned = true;
        this.fsm.forceHome();
        this.expand("hatch");
      }
    };
    this.intro = intro;
    intro.start();
    // Greeted at this stage: the next launch knows what is new. The first
    // hatching is also when his six months start (round 5 item 2): saved now.
    // Each look has its own record (round 3E item 12): the one he wears.
    const look = parseSkin(State.settings.groovyLook);
    if (g.seen !== g.reached || !lookStarted(State.settings, look)) {
      setLookGrowth(State.settings, look, { ...g, seen: g.reached });
      void Bridge.saveGrowth(State.settings.growths);
    }
    return true;
  }

  // ── Mode / view ─────────────────────────────────────────────────────────────

  private setMode(mode: IslandMode) {
    const prev = State.mode;
    if (mode === prev) return;
    State.mode = mode;
    // Hidden away until called (pill move): anything that opens it is a call.
    if (mode === "expanded" && this.away) {
      this.away = false;
      void Bridge.islandBack();
    }
    if (mode === "expanded") Sound.play("open");
    if (prev === "expanded") {
      Sound.play("close");
      // A folded card is still waiting: it keeps the island pinned.
      if (!State.pendingApproval) State.isPinned = false;
      void Bridge.focusWindow(false);
    }
    if (mode !== "expanded") {
      closePlanCard();
      this.engine.resetMorph();
      // Nothing can be seen of the sequence once the island is shut, and leaving
      // it running would keep the frame loop awake — the island must cost
      // nothing while hidden.
      UploadSeq.deactivate();
    }
    this.updateWindowCollapsed();
    this.animateGeometry();
    // Native island: the folded web island hands back to the native pill.
    if (prev === "expanded") this.sleep.folded();
    State.notify();
  }

  /** True while the drop sequence owns the island body. */
  private get uploadActive(): boolean {
    return State.mode === "expanded" && UploadSeq.isActive && UPLOAD_VIEWS.has(State.view);
  }

  /** Navigating out of the drop flow ends the sequence, as on macOS. */
  private stopSequenceIfLeaving(view: IslandViewName) {
    if (UploadSeq.isActive && !UPLOAD_VIEWS.has(view)) UploadSeq.deactivate();
  }

  expand(view: IslandViewName) {
    this.stopSequenceIfLeaving(view);
    if (view !== "overview") closePlanCard();
    State.view = view;
    if (State.mode !== "expanded") this.setMode("expanded");
    else this.animateGeometry();
    State.lastActivity = performance.now();
    State.notify();
  }

  setView(view: IslandViewName) {
    this.stopSequenceIfLeaving(view);
    if (view !== "overview") closePlanCard();
    if (State.mode !== "expanded") {
      this.fsm.forceHome();
      State.view = view;
      this.animateGeometry();
      State.notify();
      return;
    }
    State.view = view;
    State.lastActivity = performance.now();
    this.animateGeometry();
    State.notify();
  }

  /** A grown tile goes back to one tile (round 3D item 8). */
  foldTile() {
    State.homeExpanded = null;
    State.notify();
  }

  collapse() {
    // A waiting card is only ever folded, never dropped by a close.
    if (State.pendingApproval) {
      this.foldApproval();
      return;
    }
    State.isPinned = false;
    this.fsm.pinned = false;
    // Drive the state machine rather than the mode: setting the mode behind its
    // back left it thinking the island was still open, and a click on the compact
    // island then did nothing — the island could never be reopened.
    this.fsm.forcePetit();
  }

  /** Alert from the hook server: open on this view. Pinned alerts never auto-close. */
  alert(view: IslandViewName) {
    // Do not disturb: notifications and the recap wait; agents' questions don't.
    if (State.settings.doNotDisturb && (view === "notify" || view === "recap")) return;
    this.fsm.pinned = State.isPinned;
    this.fsm.forceHome();
    this.expand(view);
  }

  reveal() {
    this.fsm.reveal();
  }

  /** Music started playing: the compact island, without the peek sound (musicReveal). */
  revealSilently() {
    this.silentReveal = true;
    this.fsm.reveal();
    this.silentReveal = false;
  }

  /** Right-click on Groovy: wardrobe open ↔ back to the usual view. */
  toggleWardrobe() {
    if (State.paused || State.mode === "hidden") return;
    // The greeting and the drop sequence draw a Groovy of their own.
    if (State.mode === "expanded" && (State.view === "greeting" || this.uploadActive)) return;
    if (State.mode === "expanded" && State.view === "wardrobe") this.setView(State.defaultView());
    else this.setView("wardrobe");
  }

  /**
   * Right-click on the desktop Groovy (macOS openWardrobeFromDesktop): opens the
   * wardrobe from any state, or goes back if it is already open.
   */
  wardrobeFromDesktop() {
    this.wardrobeAnywhere();
  }

  /**
   * The wardrobe from any state — compact or hidden island included — or back
   * to the usual view if it is already open. The desktop Groovy's right-click
   * and the wardrobe shortcut (`open-wardrobe`) both land here.
   */
  wardrobeAnywhere() {
    if (State.mode === "expanded" && State.view === "wardrobe") {
      this.setView(State.defaultView());
      return;
    }
    if (State.paused) return;
    this.alert("wardrobe");
  }

  /** An alert stopped waiting for an answer: let the island auto-close again. */
  dropPin() {
    this.fsm.pinned = false;
    // The countdown the pin held back starts now, if the mouse is elsewhere.
    if (!this.wasInIsland) this.fsm.mouseLeft();
  }

  // ── Keyboard shortcuts (island/shortcuts.ts) ────────────────────────────────

  emote(name: BotEmoteName) {
    this.engine.triggerEmote(name);
    this.ensureRunning();
  }

  /** Ctrl+P: keep the open island from folding away, or let it fold again. */
  setPinned(on: boolean) {
    State.isPinned = on;
    this.fsm.pinned = on;
    if (on) {
      // The countdown bar reads the state machine's deadline, cleared with it.
      this.fsm.cancelTimers();
    } else if (!this.wasInIsland && this.fsm.state === "home") {
      this.fsm.mouseLeft();
    }
    State.notify();
  }

  /** The island takes the keyboard, so its own shortcuts work (Mac: makeKey).
   *  It gives it back when it closes, or when the chat is left. */
  takeKeyboard() {
    void Bridge.focusWindow(true);
  }

  /** The desktop shortcut needs a desktop Groovy: none on GNOME's Wayland. */
  canLeaveIsland(): boolean {
    return this.desktop.supported;
  }

  /** The desktop shortcut (macOS DesktopMochiController.flyOutOrHome). */
  flyOutOrHome() {
    // The greeting and the drop sequence draw a Groovy of their own: he stays
    // for them, as he does for a drag (canDragOut).
    const busy = State.mode === "expanded" && (State.view === "greeting" || this.uploadActive);
    if (busy && !State.mochiOnDesktop) return;
    this.desktop.flyOutOrHome();
  }

  /** Ctrl+O / Ctrl+E go to the view on screen. */
  viewCommand(command: ViewCommand) {
    this.views.get(State.view)?.command?.(command);
  }

  // ── File drop ───────────────────────────────────────────────────────────────

  private onDragDrop(e: { type: string; paths?: string[] }) {
    if (e.type !== "over") void Bridge.log(`drag ${e.type} ${e.paths?.length ?? 0} file(s)`);
    if (State.paused) return;
    switch (e.type) {
      case "enter":
      case "over": {
        if (State.fileDragOver) return;
        State.fileDragOver = true;
        this.engine.animateMorph(1);
        // enterZone must run before the island expands, so the sequence is
        // already active by the time the view becomes `upload`.
        UploadSeq.enterZone(State.mouseInIsland.x, State.mouseInIsland.y);
        this.alert("upload");
        break;
      }
      case "leave": {
        if (!State.fileDragOver) return;
        State.fileDragOver = false;
        this.engine.animateMorph(0);
        // The island deliberately stays open: the drag session is still alive.
        UploadSeq.exitZone();
        State.notify();
        break;
      }
      case "drop": {
        State.fileDragOver = false;
        const path = e.paths?.[0];
        if (!path) {
          this.engine.animateMorph(0);
          this.setView(State.defaultView());
          return;
        }
        this.swallow(path);
        break;
      }
    }
  }

  /**
   * Groovy eats the file. Nothing here waits on the file system: the copy into
   * the inbox runs in the background and swaps the path in when it lands, so a
   * slow disk can never stall the animation — same as FileDropHandler on macOS.
   */
  private swallow(path: string) {
    const name = path.split(/[\\/]/).pop() || "file";
    State.droppedFile = { name, path };
    State.promptContext = { kind: "file", name, path };
    State.chatHistory = [];
    void Bridge.chatReset();

    UploadSeq.performDrop(State.uploadDuration);
    this.uploadTens = 0;
    this.uploadDone = false;

    this.engine.gulp();
    Sound.play("approve");
    this.engine.triggerEmote("happy");
    this.engine.animateMorph(0);

    State.uploadProgress = 0;
    this.setView("uploading");
    this.ensureRunning();

    void Bridge.ingestFile(path)
      .then((file) => {
        // Cancelled (or replaced by another drop) while the copy was running.
        if (State.droppedFile?.path !== path) return;
        State.droppedFile = { name: file.name, path: file.path };
        State.promptContext = { kind: "file", name: file.name, path: file.path };
        State.notify();
      })
      .catch((err) => {
        if (State.droppedFile?.path !== path) return;
        UploadSeq.deactivate();
        State.noteMessage = String(err).replace(/^Error:\s*/, "");
        this.engine.animateMorph(0);
        this.setView("note");
        Sound.play("error");
        window.setTimeout(() => this.setView(State.defaultView()), 2400);
      });
  }

  /** "Cancel" on the dropped file: forget it, so the chat does not pick it up. */
  private discardDrop() {
    State.droppedFile = null;
    State.promptContext = null;
    this.setView(State.defaultView());
  }

  /**
   * Sounds and view changes hung off the canvas timeline: a `tick` every 10 %,
   * the ✓ chime when the bar completes, then `choose` once Groovy has grown back.
   */
  private stepSequence() {
    const since = UploadSeq.sinceDrop();
    if (since == null) return;
    const dur = State.uploadDuration;
    const p = Math.max(0, Math.min(1, (since - PRE_PROGRESS) / dur));

    const tens = Math.floor(p * 10);
    if (tens > this.uploadTens && tens < 10) {
      this.uploadTens = tens;
      Sound.play("tick");
    }

    if (!this.uploadDone && since >= PRE_PROGRESS + dur) {
      this.uploadDone = true;
      Sound.play("approve");
      this.engine.triggerEmote("happy");
    }
    // The extra second is the grow-back, after which the choose card is up.
    if (since >= PRE_PROGRESS + dur + 1 && State.view === "uploading") {
      this.setView("choose");
    }
  }

  // ── Geometry ────────────────────────────────────────────────────────────────

  private targetSize(): { w: number; h: number; r: number; ry: number } {
    const size = this.classicTarget();
    if (!this.pill) return { ...size, ry: size.r };
    // The pill (core/pill.ts): folded, just Groovy's face and the minis; open,
    // the same sizes as Classic, its corners squircles; hidden, it draws in.
    if (this.stripActive()) return { ...size, ry: size.r };
    if (State.mode === "compact") {
      const { w, h, rx, ry } = pillRestSize(this.miniShown.length);
      // Rust places and snaps the folded pill by its size (pill_place.rs).
      const folded = `${w}x${h}`;
      if (folded !== this.foldedSent) {
        this.foldedSent = folded;
        void Bridge.pillFolded(w, h);
      }
      return { w, h, r: rx, ry };
    }
    if (State.mode === "hidden") return { w: PILL_W_ALONE * 0.6, h: 0, r: PILL_OPEN_R, ry: PILL_OPEN_R };
    return { w: size.w, h: size.h, r: PILL_OPEN_R, ry: PILL_OPEN_R };
  }

  private classicTarget(): { w: number; h: number; r: number } {
    let { w, h } = islandSize(State.mode, State.view, State.chatHistory.length);
    // The intro's seed falls into a small island, which grows around Groovy.
    if (State.mode === "expanded" && State.view === "greeting" && this.intro && !this.intro.grown) {
      return { w: SEED_ISLAND.w, h: SEED_ISLAND.h, r: EXPANDED_CORNER };
    }
    if (State.mode === "expanded" && State.view === "question" && State.pendingApproval?.questions) {
      h = QUESTION_PICKER_H;
    }
    // A grown tile (round 3D item 8): the island makes room for it.
    const grownTile = State.mode === "expanded" && State.view === "home" && !!State.homeExpanded;
    if (grownTile) {
      w = HOME_GROWN.w;
      h = HOME_GROWN.h;
    }
    // Island depth (Settings → Island): how far down the open island reaches
    // on the screen it is on (its CSS pixels: DPI and the monitor applied).
    if (State.mode === "expanded") {
      const depth = parseDepth(State.settings.islandDepth);
      const chat = State.view === "prompt";
      // The chat may grow past the other views (capsules: 360 on Normal),
      // except during a voice call: the call bar needs no room, and a call
      // keeps the webview at its smallest (the cloud call's 135 MB gate).
      const inCall = State.voiceCall || State.callState !== "idle";
      const cap = chat && !inCall ? maxChatHeight(depth, screenHeight()) : maxIslandHeight(depth, screenHeight());
      h = viewHeight(h, cap, depth, { chat: chat ? State.chatHistory.length : undefined, grownTile });
    }
    // A recorded call's strip holds "Stop & write notes": a little wider.
    if (this.stripActive()) return { w: this.liveShown === "recording" ? LIVE_STRIP_W + 64 : LIVE_STRIP_W, h: LIVE_STRIP_H, r: LIVE_STRIP_H / 2 };
    const r = State.mode === "expanded" ? EXPANDED_CORNER : ROUNDED_CORNER;
    return { w, h, r };
  }

  /** The window's size as last asked (island::fit). */
  private fitted = { w: 0, h: 0 };

  /** Sizes the window to `w`×`h`: the island and nothing around it (round 3 §8 B). */
  private fitWindow(w: number, h: number) {
    w = Math.ceil(w);
    // The pill floats PILL_GAP under the top edge: the window holds the gap too.
    h = Math.ceil(this.pill && h > 0 ? h + PILL_GAP : h);
    if (w === this.fitted.w && h === this.fitted.h) return;
    this.fitted = { w, h };
    void Bridge.fitIsland(w, h);
  }

  private animateGeometry() {
    const { w, h, r, ry } = this.targetSize();
    this.goal = { w, h, r, ry };
    // Folding out of the capsules: no panel shrinks on screen (it would be a
    // dark shape at the open size); the capsules fade where they are and the
    // folded island is simply there after them (capsules.ts holds the window).
    if (this.caps?.active && State.mode !== "expanded") {
      this.width.jump(w);
      this.height.jump(h);
      this.radius.jump(r);
      this.radiusY.jump(ry);
      this.contentEl.style.transitionDelay = "0ms";
      this.contentEl.style.transitionDuration = "120ms";
      this.ensureRunning();
      return;
    }
    // The content is laid out once, at the size the island is heading for,
    // and the island's edge reveals or hides it as it moves: nothing inside
    // is laid out again on every frame (round 3B item 8b).
    // Folding the pill, the content stays laid out as it was while it fades
    // (re-laid out at the small size it would bunch up as it goes).
    if (!this.pill || State.mode === "expanded") {
      this.contentEl.style.width = `${w}px`;
      this.contentEl.style.height = `${h}px`;
      this.faceDirty = true;
    }
    if (this.pill) {
      this.morphPill(w, h, r, ry);
      return;
    }
    // Grown first to whichever is larger, now or after; shrunk when it settles (frame).
    this.fitWindow(Math.max(w, this.width.value), Math.max(h, this.height.value));
    // One ease-out curve each way (round 3B item 2): no overshoot past the
    // window, which was just grown to the larger size, so nothing is cut.
    const ms = duration(MOTION.island);
    const now = performance.now();
    this.width.curveTowards(w, ms, now, easeOut);
    this.height.curveTowards(h, ms, now, easeOut);
    this.radius.curveTowards(r, ms, now, easeOut);
    this.radiusY.curveTowards(r, ms, now, easeOut);
    this.ensureRunning();
  }

  /**
   * The pill's morph (core/pill.ts morphPlan): opening, the width leads with
   * a slight overshoot and the height follows; closing, the height folds
   * first. The content fades in once the shape has settled (a CSS delay, no
   * timer). Corners stay squircles at every size: they are drawn from the
   * current size each frame, never scaled.
   */
  private morphPill(w: number, h: number, r: number, ry: number) {
    const reduced = reducedMotion();
    const plan = morphPlan({ w: this.width.value, h: this.height.value }, { w, h }, duration(PILL_MORPH_MS), reduced);
    // Room for the overshoot before it happens; shrunk when it settles (frame).
    const room = plan.w.ease === "back" ? w * (1 + PILL_OVERSHOOT) : w;
    this.fitWindow(Math.max(room, this.width.value), Math.max(h, this.height.value));
    const now = performance.now();
    const go = (t: Tracked, to: number, leg: Leg) => t.curveTowards(to, leg.dur, now + leg.delay, leg.ease === "back" ? easeOutSoftBack : easeOut);
    go(this.width, w, plan.w);
    go(this.height, h, plan.h);
    go(this.radius, r, plan.r);
    go(this.radiusY, ry, plan.r);
    // Opening: the content waits for the shape; closing: it goes at once.
    const opening = State.mode === "expanded" && h > this.height.value + 0.5;
    // Capsules (Backdrop None) don't wait for a panel that isn't drawn: they
    // come in at once, one after another (capsules.ts), while the shape moves.
    const capsules = opening && document.body.dataset.backdrop === "none" && CAPSULE_VIEWS.has(State.view);
    this.contentEl.style.transitionDelay = opening && !capsules ? `${plan.contentDelay}ms` : "0ms";
    this.contentEl.style.transitionDuration = opening ? "200ms" : "120ms";
    this.ensureRunning();
  }

  /** Settings → Island → Shape changed (or read at start): the island's class and size. */
  private setShape(pill: boolean) {
    if (pill === this.pill) return;
    this.pill = pill;
    this.islandEl.classList.toggle("pill", pill);
    this.islandEl.classList.toggle("pill-clip", pill && !this.cornerShape);
    this.placedFor = "";
    this.placeIsland();
    if (!pill) {
      this.islandEl.style.clipPath = "";
      this.lastClip = "";
      this.contentEl.style.transitionDelay = "";
      this.contentEl.style.transitionDuration = "";
    }
    this.pillEdgeSvg?.remove();
    this.pillEdgeSvg = null;
    this.pillEdge = null;
    if (pill && !this.cornerShape) this.makePillEdge();
    this.pushedRect = { x: -1, y: -1, w: -1, h: -1, r: -1, ry: -1 };
    this.animateGeometry();
  }

  /**
   * Without `corner-shape`, the island is clipped to the squircle path and its
   * edge highlight is this SVG line along the same path (an inset box-shadow
   * would follow a circle and peek out at the corners).
   */
  private makePillEdge() {
    const NS = "http://www.w3.org/2000/svg";
    const el = document.createElementNS(NS, "svg");
    el.setAttribute("id", "pill-edge");
    el.setAttribute("aria-hidden", "true");
    const defs = document.createElementNS(NS, "defs");
    const grad = document.createElementNS(NS, "linearGradient");
    grad.setAttribute("id", "pill-edge-grad");
    grad.setAttribute("x1", "0");
    grad.setAttribute("y1", "0");
    grad.setAttribute("x2", "0");
    grad.setAttribute("y2", "1");
    for (const [off, a] of [["0", "0.42"], ["0.35", "0.2"], ["1", "0.1"]] as const) {
      const stop = document.createElementNS(NS, "stop");
      stop.setAttribute("offset", off);
      stop.setAttribute("stop-color", "#fff");
      stop.setAttribute("stop-opacity", a);
      grad.append(stop);
    }
    defs.append(grad);
    const path = document.createElementNS(NS, "path");
    path.setAttribute("fill", "none");
    path.setAttribute("stroke", "url(#pill-edge-grad)");
    path.setAttribute("stroke-width", "1");
    el.append(defs, path);
    this.islandEl.append(el);
    this.pillEdgeSvg = el;
    this.pillEdge = path;
  }

  private applyGeometry() {
    // Capsules: the island's own box is drawn by nothing, so it takes the
    // size it is heading for at once, and nothing in it is laid out again
    // on each frame of the morph (the springs still run: Groovy and the window).
    const capsBox = this.caps?.active === true && this.goal.w > 0;
    const w = capsBox ? this.goal.w : this.width.value;
    const hh = capsBox ? this.goal.h : this.height.value;
    // The pill's corners as drawn at this size (CSS's scaling rule, core/pill.ts).
    const pr = pillRadii(w, hh, this.radius.value, this.radiusY.value);
    const r = this.pill ? pr.rx : this.radius.value;
    const ry = this.pill ? pr.ry : r;
    this.islandEl.style.width = `${w}px`;
    this.islandEl.style.height = `${hh}px`;
    this.islandEl.style.borderRadius = this.pill ? `${r}px / ${ry}px` : `0 0 ${r}px ${r}px`;
    this.placeIsland();
    if (this.pill && !this.cornerShape) {
      // The squircle as a path, from this frame's size (only while it moves).
      const d = squirclePath(w, hh, r, ry);
      if (d !== this.lastClip) {
        this.lastClip = d;
        this.islandEl.style.clipPath = d ? `path("${d}")` : "";
        this.pillEdge?.setAttribute("d", squirclePath(w - 1, hh - 1, Math.max(0, r - 0.5), Math.max(0, ry - 0.5), 0.5, 0.5));
      }
    }
    // These follow the island as it resizes, so they belong here rather than in
    // the state-driven DOM sync.
    // Its right edge where the old 2 × 2 grid's was; three columns wide.
    this.miniBox = { x: w - (this.pill ? PILL_MINI_INSET : 25.5) - MINI_GRID_W, y: hh / 2 - 14.5, w: MINI_GRID_W, h: 29 };
    this.miniGrid.style.left = `${this.miniBox.x}px`;
    this.miniGrid.style.top = `${this.miniBox.y}px`;
    this.miniLabel.style.right = `${w - this.miniBox.x + 6}px`;
    this.greetingCanvas.style.left = `${(w - EXPANDED_W) / 2}px`;
    this.uploadCanvas.el.style.left = `${(w - EXPANDED_W) / 2}px`;

    // Capsules (Backdrop None): the window's shape is where the island is
    // going, sent once as a morph starts, not on every frame (the region and
    // Windows' blur were reset ~60 times a second while it opened); the
    // capsules' own region is measured against the same rect (capsules.ts).
    // Folding out of the capsules: the window keeps its shape until they have faded.
    if (this.caps?.holding) return;
    const caps = this.caps?.active === true;
    const at = caps ? this.goalRect() : this.islandRect();
    const rect = caps ? { x: at.x, y: at.y, w: at.w, h: at.h, r: this.goal.r, ry: this.goal.ry } : { x: at.x, y: at.y, w, h: hh, r, ry };
    if (caps !== this.pushedCaps) {
      this.pushedCaps = caps;
      this.pushedRect = { x: -1, y: -1, w: -1, h: -1, r: -1, ry: -1 };
    }
    const p = this.pushedRect;
    if (Math.abs(p.x - rect.x) > 0.5 || Math.abs(p.y - rect.y) > 0.5 || Math.abs(p.w - rect.w) > 0.5 || Math.abs(p.h - rect.h) > 0.5 || Math.abs(p.r - rect.r) > 0.5 || Math.abs(p.ry - rect.ry) > 0.5) {
      this.pushedRect = rect;
      this.pushRegion(rect);
    }
  }

  private glowBackground = "";

  /** The region asked for while the last one is still on its way. */
  private queuedRect: { x: number; y: number; w: number; h: number; r: number; ry: number } | null = null;
  /** Where the island is heading (animateGeometry), and whether the last rect sent was it (capsules). */
  private goal = { w: 0, h: 0, r: 0, ry: 0 };
  private pushedCaps = false;
  private regionInFlight = false;

  /**
   * The window region (and the glass) follow the island's shape: from this one
   * place, at most one request in flight and only the newest one waiting, so
   * an animation never queues up native work behind its frames (round 3B item 8b).
   */
  private pushRegion(rect: { x: number; y: number; w: number; h: number; r: number; ry: number }) {
    if (this.regionInFlight) {
      this.queuedRect = rect;
      return;
    }
    this.regionInFlight = true;
    void Bridge.setIslandRect(rect.x, rect.y, rect.w, rect.h, rect.r, this.pill ? "pill" : "classic", rect.ry).finally(() => {
      this.regionInFlight = false;
      const next = this.queuedRect;
      this.queuedRect = null;
      if (next) this.pushRegion(next);
    });
  }

  /** Island rect in window coordinates (origin top-left of the window). */
  private islandRect(): { x: number; y: number; w: number; h: number } {
    const w = this.width.value;
    const hh = this.height.value;
    const viewportW = window.innerWidth > 0 ? window.innerWidth : PANEL_W;
    if (!this.pill) return { x: (viewportW - w) / 2, y: 0, w, h: hh };
    // A moved pill sits at the side of its window it grows from (pill move).
    const viewportH = window.innerHeight > 0 ? window.innerHeight : hh + PILL_GAP;
    const { x, y } = anchoredRect(this.anchor, viewportW, viewportH, w, hh);
    return { x, y, w, h: hh };
  }

  /** Where the island is heading (window coordinates): its size once the morph ends. */
  private goalRect(): { x: number; y: number; w: number; h: number } {
    const { w, h } = this.goal.w > 0 ? this.goal : { w: this.width.value, h: this.height.value };
    const viewportW = window.innerWidth > 0 ? window.innerWidth : PANEL_W;
    if (!this.pill) return { x: (viewportW - w) / 2, y: 0, w, h };
    const viewportH = window.innerHeight > 0 ? window.innerHeight : h + PILL_GAP;
    const { x, y } = anchoredRect(this.anchor, viewportW, viewportH, w, h);
    return { x, y, w, h };
  }

  /** Rust chose how the island grows from the pill: drawn from that side. */
  private setAnchor(a: PillAnchor) {
    if (a.h === this.anchor.h && a.v === this.anchor.v) return;
    this.anchor = a;
    this.placeIsland();
    this.pushedRect = { x: -1, y: -1, w: -1, h: -1, r: -1, ry: -1 };
    this.dirty = true;
    this.ensureRunning();
  }

  /**
   * The island's CSS place in its window: Classic and the top-centre pill at
   * the top centre; a moved pill pinned to the side it grows from, so the
   * browser keeps it there as the window grows (no frame at the old place).
   * Written only when it changes.
   */
  private placeIsland() {
    const key = this.pill ? `${this.anchor.h}/${this.anchor.v}` : "classic";
    if (key === this.placedFor) return;
    this.placedFor = key;
    const st = this.islandEl.style;
    if (!this.pill) {
      st.left = st.right = st.bottom = st.top = "";
      st.transform = "translateX(-50%)";
      return;
    }
    const a = anchorStyle(this.anchor);
    st.left = a.left;
    st.right = a.right;
    st.top = a.top;
    st.bottom = a.bottom;
    st.transform = a.transform;
  }

  // ── Window collapse (hidden → tiny wake strip, zero polling) ────────────────

  private updateWindowCollapsed() {
    if (this.collapseTimer != null) {
      window.clearTimeout(this.collapseTimer);
      this.collapseTimer = null;
    }
    if (State.mode === "hidden") {
      // Let the island finish retracting, then drop the window to the wake strip:
      // from there the OS delivers no cursor events, so nothing polls at all.
      this.collapseTimer = window.setTimeout(() => {
        this.collapseTimer = null;
        if (State.mode !== "hidden") return;
        this.collapsed = true;
        void Bridge.setCollapsed(true);
      }, 420);
    } else if (this.collapsed) {
      // Grow the window back before the island animates open.
      this.collapsed = false;
      void Bridge.setCollapsed(false);
    }
  }

  // ── Input ───────────────────────────────────────────────────────────────────

  // ── Sliding the island along the top of the screen ─────────────────────────
  /**
   * A press on the closed island: where it started, and where the island was.
   * `free`: the pill, dragged anywhere (pill move); else Classic's slide along
   * the top. `folded`: the press was on the folded island (a click opens it).
   */
  private slide: { x0: number; y0: number; from: number; travel: number; moved: boolean; frame: number; free: boolean; folded: boolean; alt: boolean; at: [number, number] } | null = null;

  private startSlide(screenX: number, screenY = 0) {
    const free = this.pill;
    const slide = { x0: screenX, y0: screenY, from: 0.5, travel: 1, moved: false, frame: 0, free, folded: State.mode !== "expanded", alt: false, at: [screenX, screenY] as [number, number] };
    this.slide = slide;
    // Rust notes where the press began (the cursor, physical px): the pill then
    // keeps the same place under the pointer all the way (no jump at the threshold).
    if (free) {
      void Bridge.pillDrag("start", false, screenX, screenY);
      return;
    }
    void Bridge.islandTrack().then((t) => {
      if (t && this.slide === slide) [slide.from, slide.travel] = t;
    });
  }

  /** The pill follows the pointer (Rust reads the cursor itself; pill_place.rs snaps it). */
  private movePill(s: NonNullable<Island["slide"]>, screenX: number, screenY: number, alt: boolean): boolean {
    s.at = [screenX, screenY];
    s.alt = alt;
    if (!s.moved) {
      if (!isDrag(screenX - s.x0, screenY - s.y0)) return true;
      s.moved = true;
      // A hover-opened island folds into the pill being carried.
      if (State.mode === "expanded" && this.fsm.openedByHover) this.collapse();
      this.fsm.holdHover();
    }
    if (!s.frame) {
      s.frame = requestAnimationFrame(() => {
        s.frame = 0;
        if (this.slide === s) void Bridge.pillDrag("move", s.alt, s.at[0], s.at[1]);
      });
    }
    return true;
  }

  private slideFraction(screenX: number): number {
    const s = this.slide!;
    return Math.max(0, Math.min(1, s.from + (screenX - s.x0) / s.travel));
  }

  /** True while the press is a slide (so nothing else handles the move). */
  private moveSlide(screenX: number, buttons: number, screenY = 0, alt = false): boolean {
    const s = this.slide!;
    if (!(buttons & 1)) {
      if (s.moved && s.free) void Bridge.pillDrag("end", s.alt, s.at[0], s.at[1]);
      this.slide = null;
      return false;
    }
    if (s.free) return this.movePill(s, screenX, screenY, alt);
    if (!s.moved && Math.abs(screenX - s.x0) <= DRAG_THRESHOLD) return true;
    s.moved = true;
    if (!s.frame) {
      s.frame = requestAnimationFrame(() => {
        s.frame = 0;
        if (this.slide === s) void Bridge.islandMove(this.slideFraction(screenX), false);
      });
    }
    return true;
  }

  private endSlide(screenX: number, screenY = 0, alt = false) {
    const s = this.slide!;
    this.slide = null;
    if (s.frame) cancelAnimationFrame(s.frame);
    if (s.moved && s.free) {
      void Bridge.pillDrag("end", alt, screenX, screenY);
      Sound.play("pop");
    } else if (s.moved) {
      void Bridge.islandMove(this.slideFraction(screenX), true);
      Sound.play("pop");
    } else if (State.mode !== "expanded") {
      // A click without movement still opens it.
      if (s.folded) this.foldedClickAt = performance.now();
      this.fsm.click();
    }
  }

  private wireInput() {
    // The wake strip is the only thing the OS can hit while the island is hidden.
    this.wakeStrip.addEventListener("mouseenter", () => {
      Sound.resume();
      if (State.mode === "hidden") this.fsm.mouseEntered();
    });

    this.islandEl.addEventListener("mousedown", (e) => {
      Sound.resume();
      State.lastActivity = performance.now();
      // A click makes a hover-opened island an ordinary open one.
      this.fsm.userInteracted();
      // A press on Groovy may become a drag out to the desktop.
      if (e.button === 0 && this.isBotHit(e.clientX, e.clientY)) {
        this.botPress = { x: e.clientX, y: e.clientY };
      }
      // Right-click: the menu (contextmenu below), not a press.
      if (e.button === 2) return;
      // A little Groovy in the corner opens its own task (its click handler).
      if (e.target instanceof Element && e.target.closest("#mini-grid")) return;
      if (this.pill && e.button === 0 && !isControl(e.target)) {
        // A double-click on the pill (its first click opened it): back to the top centre.
        if (e.detail >= 2 && performance.now() - this.foldedClickAt < PILL_DOUBLE_CLICK_MS) {
          this.foldedClickAt = -Infinity;
          this.botPress = null;
          void Bridge.pillHome();
          if (State.mode === "expanded") this.collapse();
          return;
        }
        // The folded pill, Groovy's face included: a press may be a drag
        // (pill move); without movement it opens on release, as before.
        if (State.mode !== "expanded") {
          this.botPress = null;
          this.fsm.holdHover();
          this.startSlide(e.screenX, e.screenY);
          return;
        }
      }
      // A click skips the intro.
      if (State.mode === "expanded" && State.view === "greeting") {
        this.intro?.skip();
        return;
      }
      // Pressed on an empty part of the island (not Groovy, not a button or
      // field): it may be a slide along the top of the screen. A plain click on
      // the closed island still opens it, on release.
      if (e.button === 0 && !this.isBotHit(e.clientX, e.clientY) && !isControl(e.target)) {
        this.startSlide(e.screenX, e.screenY);
        return;
      }
      if (State.mode !== "expanded") {
        this.fsm.click();
        return;
      }
      if (this.isBotHit(e.clientX, e.clientY)) {
        this.cancelBotHover();
        this.engine.slap();
      }
    });

    // Right-click anywhere on the island but a text field: Groovy's menu
    // (Open Groovy, Settings, Wardrobe, Coding Studio). Text fields keep the
    // webview's own menu, for copy and paste.
    this.islandEl.addEventListener("contextmenu", (e) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest("input, textarea, [contenteditable]")) return;
      e.preventDefault();
      this.cancelBotHover();
      void Bridge.contextMenu();
    });

    // Dragging Groovy out of the island puts him on the desktop.
    window.addEventListener("mousemove", (e) => {
      if (this.slide && this.moveSlide(e.screenX, e.buttons, e.screenY, e.altKey)) return;
      if (this.desktop.carrying) {
        this.desktop.carry(e.clientX, e.clientY);
        return;
      }
      const press = this.botPress;
      if (!press) return;
      if (!(e.buttons & 1)) {
        this.botPress = null;
        return;
      }
      if (Math.hypot(e.clientX - press.x, e.clientY - press.y) <= DRAG_THRESHOLD) return;
      this.botPress = null;
      if (!this.canDragOut()) return;
      this.cancelBotHover();
      this.desktop.pickUp(e.clientX, e.clientY);
    });
    window.addEventListener("mouseup", (e) => {
      if (this.slide) this.endSlide(e.screenX, e.screenY, e.altKey);
      this.botPress = null;
      if (this.desktop.carrying) this.desktop.carryEnd(e.clientX, e.clientY);
    });

    // Round 4 item 2: a click outside the island (it had focus) closes quick
    // settings, and with "Click away" chosen, folds the island too.
    window.addEventListener("blur", () => this.clickedAway());
    // A press outside the island, seen by Rust's cursor poll: the same as the
    // blur, for views that never took the keyboard (quick settings, panels).
    void onEvent<null>("click-outside", () => this.clickedAway());


    // Only keys typed into the island itself land here, never Escape typed in
    // a terminal — so it may fold a waiting card away, as Escape in the notch
    // does on macOS.
    window.addEventListener("keydown", (e) => {
      // The arrow keys move the folded pill while it has the keyboard (pill move).
      const nudge = this.pill && State.mode === "compact" && !isControl(e.target) ? nudgeFor(e.key, e.shiftKey) : null;
      if (nudge) {
        e.preventDefault();
        void Bridge.pillNudge(nudge[0], nudge[1]);
        return;
      }
      if (e.key === "Escape" && State.mode === "expanded") {
        if (State.pendingApproval) this.foldApproval();
        // A grown tile or quick settings folds back to the tiles first.
        else if (State.view === "home" && State.homeExpanded) this.foldTile();
        else if (State.view === "settings") this.setView("home");
        // A card opened from a tile goes back to the tiles first, as its Back button does.
        else if (BACK_TO_HOME.has(State.view) && State.view !== State.defaultView()) this.setView("home");
        else if (!State.isPinned) this.collapse();
      }
      State.lastActivity = performance.now();
    });

    void onDragDrop((e) => this.onDragDrop(e));

    // Outside Tauri (plain browser) drive the cursor from DOM events so the
    // island can be inspected with `npm run dev`.
    if (!IS_TAURI) this.followPageCursor();
  }

  /**
   * Takes the cursor from the page's own mouse events instead of Rust's poll.
   * Used where the OS has no global cursor position (Wayland): the events only
   * fire while the pointer is over the island, so leaving the window is
   * reported as a cursor far away, which is what the poll would have said.
   */
  followPageCursor() {
    window.addEventListener("mousemove", (e) => this.onCursor(e.clientX, e.clientY));
    window.addEventListener("mouseout", (e) => {
      if (e.relatedTarget == null) this.onCursor(-10_000, -10_000);
    });
  }

  /**
   * Pointer on/off the island as the compositor sees it (Linux only). Null
   * until the first report, so a platform that never sends it is not gated.
   */
  private pointerInside: boolean | null = null;

  setPointerInside(inside: boolean) {
    this.pointerInside = inside;
  }

  /** Cursor in window-logical coordinates. */
  onCursor(x: number, y: number) {
    // WebKitGTK can deliver a mousemove after the pointer has left the layer
    // surface; trusting it re-enters the island and the auto-close never runs.
    if (this.pointerInside === false) {
      x = -10_000;
      y = -10_000;
    }
    State.mouse = { x, y };
    const rect = this.islandRect();
    State.mouseInIsland = { x: x - rect.x, y: y - rect.y };
    this.caps.pointer(State.mouseInIsland.x, State.mouseInIsland.y);

    // Windows sends no cursor position with an OLE drag, so the drop sequence is
    // fed from the Win32 cursor poll instead — it runs throughout the drag.
    if (UploadSeq.isActive && !UploadSeq.dropped) {
      UploadSeq.updateCursor(State.mouseInIsland.x, State.mouseInIsland.y);
    }

    // The pill's own squircle and a small margin (its gap to the top edge
    // included), the same test as Rust's (island.rs on_island).
    const inIsland = this.pill
      ? insideSquircle(x - rect.x, y - rect.y, rect.w, rect.h, this.radius.value, this.radiusY.value, PILL_HIT_MARGIN)
      : x >= rect.x - HIT_MARGIN && x <= rect.x + rect.w + HIT_MARGIN &&
        y >= rect.y - HIT_MARGIN && y <= rect.y + rect.h + HIT_MARGIN;

    // Recorded before the state machine hears of it: a transition it makes
    // right away (open on hover) reads where the pointer is, and must not see
    // the pointer as still outside.
    const wasIn = this.wasInIsland;
    this.wasInIsland = inIsland;
    // Over the little Groovys the closed island doesn't open on hover, so they
    // can be read and clicked; moving off them onto the island opens it as usual.
    const b = this.miniBox;
    const mi = State.mouseInIsland;
    const overMinis = inIsland && State.mode === "compact" && this.miniShown.length > 0 && this.miniGrid.style.opacity === "1" &&
      mi.x >= b.x - 2 && mi.x <= b.x + b.w + 2 && mi.y >= b.y - 2 && mi.y <= b.y + b.h + 2;
    const leftMinis = this.overMinis && !overMinis;
    this.overMinis = overMinis;
    if (inIsland && wasIn && leftMinis) this.fsm.mouseEntered();
    if (inIsland && !wasIn) {
      if (this.fsm.state === "groovy") this.intro?.hover();
      // Asked now, answered within the hover intent's 150 ms.
      if (State.settings.openOnHover) void Bridge.fullscreenBusy().then((b) => (this.fullScreenBusy = b === true));
      this.fsm.mouseEntered();
    }
    if (!inIsland && wasIn) {
      this.fsm.mouseLeft();
    }

    // Bot hover → love
    const overBot = State.mode === "expanded" && State.stateOverride == null && this.isBotHit(x, y);
    if (overBot && !this.botHovering) this.botHoverIn(x, y);
    if (!overBot && this.botHovering) this.cancelBotHover();
    this.botHovering = overBot;
    if (this.botHovering) {
      const d = Math.hypot(x - this.botHoverStart.x, y - this.botHoverStart.y);
      if (d > 40) {
        this.botHoverStart = { x, y };
        this.scheduleLove();
      }
    }

    this.ensureRunning();
  }

  /** The greeting and the drop sequence draw a Groovy of their own: not that one. */
  private canDragOut(): boolean {
    if (State.mode === "hidden" || !this.desktop.canPickUp()) return false;
    return !(State.mode === "expanded" && (State.view === "greeting" || this.uploadActive));
  }

  private isBotHit(x: number, y: number): boolean {
    // Out on the desktop, the island's Groovy is invisible: nothing to hit.
    if (State.mochiOnDesktop) return false;
    const rect = this.islandRect();
    const cx = rect.x + this.botCx.value;
    const cy = rect.y + this.botCy.value;
    const radius = this.botSize.value / 2;
    return (x - cx) ** 2 + (y - cy) ** 2 <= radius * radius;
  }

  private botHoverIn(x: number, y: number) {
    if (performance.now() / 1000 - this.lastLoveTime < 6) return;
    this.botHoverStart = { x, y };
    this.engine.blink();
    this.engine.tgEs = 1.08;
    Sound.play("hover");
    this.scheduleLove();
  }

  private scheduleLove() {
    if (this.botHoverTimer != null) window.clearTimeout(this.botHoverTimer);
    this.botHoverTimer = window.setTimeout(() => {
      this.botHoverTimer = null;
      if (!this.botHovering || State.stateOverride != null) return;
      if (performance.now() / 1000 - this.lastLoveTime < 6) return;
      this.lastLoveTime = performance.now() / 1000;
      this.engine.triggerEmote("love");
      Sound.play("love");
    }, 1900);
  }

  private cancelBotHover() {
    if (this.botHoverTimer != null) window.clearTimeout(this.botHoverTimer);
    this.botHoverTimer = null;
    this.engine.tgEs = 1;
  }

  /** Three slaps → dizzy + confused view for 3.3 s, then back. */
  handleDizzy() {
    this.prevViewBeforeConfused = State.view;
    State.stateOverride = "dizzy";
    this.engine.setState("dizzy");
    Sound.play("dizzy");
    this.alert("confused");
    if (this.confusedRecovery != null) window.clearTimeout(this.confusedRecovery);
    this.confusedRecovery = window.setTimeout(() => {
      this.confusedRecovery = null;
      State.stateOverride = null;
      this.engine.setState(State.effectiveState);
      if (State.view === "confused") {
        const fallback = State.defaultView();
        this.setView(this.prevViewBeforeConfused === "confused" ? fallback : this.prevViewBeforeConfused);
      }
      this.engine.triggerEmote("happy");
    }, 3300);
  }

  // ── Frame loop ──────────────────────────────────────────────────────────────

  /** A call started or ended (Rust's "call-light"). */
  setCallLight(on: boolean) {
    if (this.callLight === on) return;
    this.callLight = on;
    if (on) dropSprites();
  }

  /** Whether the corner's minis may take their turns now (MINIS_ALIVE.md). */
  private minisMayMove(): boolean {
    return this.minisStill() === "";
  }

  /** Why the corner's minis keep still now ("" when they may move); logged when it changes. */
  minisStill(): string {
    const why = State.mode !== "compact" ? `island ${State.mode}` : this.liveShown !== null ? `strip ${this.liveShown}` : this.miniShown.length === 0 ? "no minis"
      : State.paused ? "paused" : this.minisAsleep ? "asleep" : document.visibilityState !== "visible" ? "page hidden"
      : !parseMiniPrefs(State.settings.islandMinis).alive ? "setting off" : "";
    if (why !== this.minisWhy && (this.miniShown.length > 0 || this.minisWhy === "")) {
      this.minisWhy = why;
      void Bridge.log(`island: minis ${why ? `still (${why})` : "look around"}`);
    }
    return why;
  }
  private minisWhy = "-";

  /** `forMinis`: only a corner mini's turn wants frames (see `minisOnly`). */
  ensureRunning(forMinis = false) {
    if (!forMinis) this.minisOnly = false;
    if (this.running) return;
    this.minisOnly = forMinis;
    if (!forMinis) this.sleep.stir();
    this.running = true;
    this.lastFrame = performance.now();
    requestAnimationFrame(this.frame);
  }

  private frame = (nowMs: number) => {
    const dt = Math.min(0.05, (nowMs - this.lastFrame) / 1000);
    this.lastFrame = nowMs;

    if (this.minisOnly) {
      // A mini's turn and nothing else: draw the minis only, at 24 fps.
      tickMiniBots(dt);
      if (miniBotsMoving()) {
        window.setTimeout(() => requestAnimationFrame(this.frame), MINI_FRAME_MS);
      } else {
        this.running = false;
        this.minisOnly = false;
        this.sleep.rest();
      }
      return;
    }

    this.width.step(dt, nowMs);
    this.height.step(dt, nowMs);
    this.radius.step(dt, nowMs);
    this.radiusY.step(dt, nowMs);
    this.applyGeometry();

    if (this.dirty) {
      this.dirty = false;
      this.syncDom();
      this.faceDirty = true;
      this.caps.refresh();
    }

    this.updateBotTargets();
    this.botCx.step(dt);
    this.botCy.step(dt);
    this.botSize.step(dt);
    // In the pill he never pokes out below its edge as it folds (the window
    // region would cut him): his height follows the shape's, not his spring.
    if (this.pill && this.height.animating) {
      const limit = Math.max(PILL_BOT.cy, this.height.value - (this.botSize.value * 0.6) / 2 - 3);
      if (this.botCy.value > limit) this.botCy.value = limit;
    }

    const greetingActive = State.mode === "expanded" && State.view === "greeting";
    if (greetingActive) {
      const gctx = this.greetingCanvas.getContext("2d");
      if (gctx) {
        const dpr = Math.min(2, window.devicePixelRatio || 1);
        gctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        this.intro?.draw(gctx);
      }
    } else {
      // Kept running even while the drop canvas is up, so the island's own Groovy
      // is already in the right place the moment the canvas fades out.
      this.drawBot(dt);
    }

    const uploadActive = this.uploadActive;
    if (uploadActive) this.uploadCanvas.draw(UploadSeq.frame(), nowMs / 1000);
    this.uploadCanvas.el.classList.toggle("on", uploadActive);
    this.viewsEl.classList.toggle("hidden-by-upload", uploadActive);

    tickMiniBots(dt);
    // A ticker scroll that loses its frames freezes mid-way, rows overlapping.
    const viewAnimating = this.views.get(State.view)?.tick?.(nowMs) === true;
    if (UploadSeq.isActive) this.stepSequence();
    this.updateCountdown(nowMs);

    // Nothing is drawn while the island is hidden, so nothing may keep the loop
    // alive either. This used to read `... || this.engine.busy || State.mode !==
    // "hidden"`, and engine.busy is permanently true for any state with a
    // looping animation — breathing, ratelimit sweat, sleeping z's, the search
    // sweep — so a hidden island went on burning frames in exactly the states it
    // spends most of its life in. Geometry still has to finish retracting.
    const settling =
      this.width.animating || this.height.animating || this.radius.animating || this.radiusY.animating;
    // Capsules once a capsule view is open and still (capsules.ts), calls
    // included: the cloud call measured ~59 MB with the late collection fixed,
    // so the panel no longer comes back for a call (owner's photo 15).
    // On from the first frame of the opening, measured against where it is going.
    const goal = this.goal.w > 0 ? this.goal : { w: this.width.value, h: this.height.value };
    this.caps.update(State.mode === "expanded" && CAPSULE_VIEWS.has(State.view) && !this.uploadActive, settling, goal.w, goal.h, State.mode !== "expanded");
    const moving = settling ||
      !this.botCx.settled || !this.botCy.settled || !this.botSize.settled ||
      greetingActive || this.engine.moving || UploadSeq.isActive || viewAnimating;
    // The corner minis' turns don't hold the full pace: 24 fps is theirs.
    const minisMoving = miniBotsMoving();
    // Folded into the small island (round 3 §9: idle CPU ~0): his looping
    // animation runs at a tenth of the frames while he works, and not at all
    // while he just rests; open, it runs at full rate.
    const pace = State.mode === "hidden" ? (settling ? "full" : "stop")
      : moving ? "full"
      : !this.engine.ambient ? "stop"
      : State.mode === "expanded" ? "full"
      : State.effectiveState !== "idle" ? "slow" : "stop";

    // Not while the capsules fade out of a fold: the window keeps them whole.
    if (!settling && !this.caps.holding) this.fitWindow(this.width.value, this.height.value);
    if (pace === "full" && this.callLight && !settling) {
      window.setTimeout(() => requestAnimationFrame(this.frame), CALL_FRAME_MS);
    } else if (pace === "full") {
      requestAnimationFrame(this.frame);
    } else if (pace === "slow") {
      window.setTimeout(() => requestAnimationFrame(this.frame), minisMoving ? MINI_FRAME_MS : SLOW_FRAME_MS);
    } else if (minisMoving) {
      // Only a corner mini still moves: the light path from the next frame.
      this.minisOnly = true;
      window.setTimeout(() => requestAnimationFrame(this.frame), MINI_FRAME_MS);
      Sound.idle();
      this.sleep.rest();
    } else {
      this.running = false;
      Sound.idle();
      this.sleep.rest();
    }
  };

  /** In a capsule view with a face slot (the chat), he sits in it, small (capsules, Dec 2026). */
  private facePlace(): { cx: number; cy: number; diameter: number; opacity: number } | null {
    if (State.mode !== "expanded" || (State.view !== "prompt" && State.view !== "settings")) return null;
    if (this.faceDirty) {
      this.faceDirty = false;
      const slots = this.contentEl.querySelectorAll<HTMLElement>(".view.on .face-slot");
      const c = this.contentEl.getBoundingClientRect();
      this.faceAt = null;
      const log = this.contentEl.querySelector<HTMLElement>(".view.on .chat-log")?.getBoundingClientRect();
      for (const slot of slots) {
        const r = slot.getBoundingClientRect();
        if (r.width <= 0 || slot.hidden) continue;
        let cy = r.top + r.height / 2;
        // Scrolled out of the conversation: he waits at its edge.
        if (log && log.height > r.height) cy = Math.max(log.top + r.height / 2, Math.min(log.bottom - r.height / 2, cy));
        this.faceAt = { cx: r.left - c.left + r.width / 2, cy: cy - c.top, d: r.width * 0.86 };
      }
    }
    const f = this.faceAt;
    return f ? { cx: f.cx, cy: f.cy, diameter: f.d, opacity: 1 } : null;
  }

  private updateBotTargets() {
    const p = this.stripActive()
      ? { cx: 24, cy: LIVE_STRIP_H / 2, diameter: 22, opacity: this.liveShown === "recording" ? 0 : 1 }
      : this.pill && State.mode === "compact"
        ? { ...PILL_BOT, opacity: 1 }
        : this.facePlace() ?? botPosition(State.mode, State.view, this.height.value, State.uploadProgress);
    // The pill opens wide first and tall after: he waits inside its outline
    // (the window region would cut off what pokes out) and drops in as it grows.
    const cy = this.pill && p.diameter > 0
      ? Math.max(PILL_BOT.cy, Math.min(p.cy, this.height.value - p.diameter / 2 - 3))
      : p.cy;
    this.botCx.target = p.cx;
    this.botCy.target = cy;
    this.botSize.target = p.diameter / 0.6;

    const greetingActive = State.mode === "expanded" && State.view === "greeting";
    // The drop canvas draws its own Groovy; two of them would overlap. Out on the
    // desktop, he isn't here at all.
    const away = State.mochiOnDesktop;
    const visible = p.opacity > 0 && !greetingActive && !this.uploadActive && !away;
    this.botCanvas.style.opacity = visible ? "1" : "0";

    if (visible && State.mode === "expanded" && State.view !== "uploading") {
      const d = p.diameter;
      const color = botGlowColor(State.effectiveState);
      // A fixed-size glow, moved and scaled by transform only: no layout and
      // no blur filter redrawn on every frame (round 3B item 8b).
      const scale = (d * 2.2) / GLOW_BOX;
      this.botGlow.style.display = "block";
      this.botGlow.style.transform = `translate(${(this.botCx.value - d * 1.1).toFixed(1)}px, ${(this.botCy.value - d * 1.1).toFixed(1)}px) scale(${scale.toFixed(3)})`;
      const background = `radial-gradient(circle, ${color} 0%, transparent 62%)`;
      if (this.glowBackground !== background) {
        this.glowBackground = background;
        this.botGlow.style.background = background;
      }
      this.botGlow.style.opacity = String(botGlowOpacity(State.effectiveState));
    } else {
      this.botGlow.style.display = "none";
    }
  }

  private drawBot(dt: number) {
    const size = this.botSize.value;
    const w = Math.max(1, Math.round(size));
    const hCss = w + BOT_OVERHANG;
    const wCss = w + BOT_SIDE * 2;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    if (this.canvasPx !== w) {
      this.canvasPx = w;
      this.botCanvas.width = Math.round(wCss * dpr);
      this.botCanvas.height = Math.round(hCss * dpr);
      this.botCanvas.style.width = `${wCss}px`;
      this.botCanvas.style.height = `${hCss}px`;
    }
    this.botCanvas.style.left = `${this.botCx.value - wCss / 2}px`;
    this.botCanvas.style.top = `${this.botCy.value - BOT_OVERHANG / 2 - hCss / 2}px`;

    const ctx = this.botCanvas.getContext("2d");
    if (!ctx) return;

    // Groovy always wears his own look's colours (round 3B item 3): never a
    // tile's, a plan's or the theme's. Only the user's colours change them.
    this.engine.bodyColor = null;
    this.engine.particleOverhang = BOT_OVERHANG;
    this.engine.lookX = this.lookX();
    this.engine.lookY = this.lookY();
    if (this.engine.morph > 0.3) {
      this.engine.slotHTarget = State.fileDragOver ? 0.2 : 0;
    } else {
      this.engine.slotHTarget = 0;
      if (this.engine.morph < 0.05) {
        this.engine.slotH = 0;
        this.engine.slotHVel = 0;
      }
    }
    // Only the main Groovy is dressed — the one of the main tool's pill (Settings →
    // Active pills): a focused integration pill shows its own colours, unless
    // the wardrobe is open (BotCanvasView.showOutfit, macOS).
    // In the wardrobe the hovered outfit swaps in at once, without the drop-in.
    const inWardrobe = State.mode === "expanded" && State.view === "wardrobe";
    const mainFocused = State.focusId == null || State.focusId === State.mainPillId;
    const showOutfit = mainFocused || State.mode !== "expanded" || inWardrobe;
    // Head, face and neck, with the item under the pointer tried on in its slot.
    const appearance = State.appearancePreview ?? currentWardrobe(State.settings.wardrobe).appearance;
    const worn = tryOn(appearance.layers, State.wardrobePreview);
    this.engine.setOutfit(showOutfit ? (worn[0] ?? "none") : "none", !inWardrobe);
    this.engine.layers = showOutfit ? worn.slice(1) : [];
    this.engine.appearance = appearance;
    this.engine.setSkin(shownLook(State.lookPreview, State.settings.groovyLook), !inWardrobe);
    this.engine.setStage(shownStage(lookGrowth(State.settings)), !inWardrobe);
    // Fewer particles and calmer motion when asked to, and in the small island.
    this.engine.lite = State.settings.assistant.performanceProfile === "lightweight" || State.mode !== "expanded";
    // Dances while music plays: always in the compact island, expanded only on
    // the music pill's card (BotCanvasView, macOS). Asked every frame.
    this.engine.setDancing(islandDances({
      music: State.spotifyPlaying,
      state: State.effectiveState,
      mode: State.mode,
      view: State.view,
      focusId: State.focusTask?.id,
    }));

    this.engine.update(dt);
    ctx.setTransform(dpr, 0, 0, dpr, BOT_SIDE * dpr, 0);
    ctx.clearRect(-BOT_SIDE, 0, wCss, hCss);
    ctx.save();
    this.engine.applyDance(ctx, w, hCss);
    this.engine.draw(ctx, w, hCss);
    ctx.restore();
  }

  /** BotCanvasView.lookX / lookY — tanh of the distance to the bot. */
  private lookX(): number {
    const rect = this.islandRect();
    const botScreenX = rect.x + this.botCx.value;
    return Math.tanh((State.mouse.x - botScreenX) / 260);
  }

  private lookY(): number {
    return -Math.tanh((State.mouse.y - this.islandRect().y - this.botCy.value) / 200);
  }

  private updateCountdown(nowMs: number) {
    // The state machine's own deadline, so the bar follows an auto-close delay
    // edited while the countdown runs.
    const dueAt = this.fsm.homeCollapseDueAt;
    if (State.mode !== "expanded" || State.isPinned || dueAt == null) {
      this.countdown.style.width = "0px";
      return;
    }
    const autoClose = this.fsm.homeToPetitDelay;
    // Under 3 s the bar would only flash.
    if (autoClose < 3) {
      this.countdown.style.width = "0px";
      return;
    }
    const windowS = Math.min(10, autoClose * 0.6);
    const remaining = (dueAt - nowMs) / 1000;
    this.countdown.style.width =
      remaining < windowS ? `${Math.max(0, clamp(remaining / windowS, 0, 1) * 160)}px` : "0px";
  }

  // ── DOM sync ────────────────────────────────────────────────────────────────

  private syncDom() {
    const expanded = State.mode === "expanded";
    const greetingActive = expanded && State.view === "greeting";
    setLookAccent(parseSkin(State.settings.groovyLook));
    // A call: no soft glows (blurred shadows are raster memory), capsules plain.
    const inCall = State.voiceCall || State.callState !== "idle";
    if (document.body.classList.contains("in-call") !== inCall) document.body.classList.toggle("in-call", inCall);

    const live = expanded && !greetingActive;
    this.contentEl.style.opacity = live ? "1" : "0";
    // While the drop sequence owns the body its buttons are painted on the canvas
    // underneath, so only the header may keep taking clicks up here.
    this.contentEl.style.pointerEvents = live && !this.uploadActive ? "auto" : "none";
    // Only the top bar takes clicks: beside it the conversation scrolls on under the bar.
    this.header.el.style.pointerEvents = "none";
    if (this.topCap) this.topCap.style.pointerEvents = live ? "auto" : "none";
    this.greetingCanvas.style.display = greetingActive ? "block" : "none";

    // Leaving the greeting, however it ends, lets its sound fade out.
    if (this.greetingShown && !greetingActive) this.intro?.leave();
    this.greetingShown = greetingActive;
    // A wardrobe try-on never outlives the wardrobe.
    if (State.wardrobePreview && !(expanded && State.view === "wardrobe")) State.wardrobePreview = null;
    if (State.lookPreview && !(expanded && State.view === "wardrobe")) this.clearLookPreview(false);
    // Closing the island stops listening for a command (and hangs up a call).
    if (!expanded && State.voiceListening) this.voice.dismiss();
    // Setting up the brain or on a call: the island stays open until it's over.
    const hold = !!State.brainSetup || State.voiceCall;
    if (hold !== this.holding) {
      this.holding = hold;
      this.fsm.pinned = hold || State.isPinned;
    }
    // A reminder closed without an answer comes back a little later.
    if (State.breakDue && !(expanded && State.view === "note")) this.breaks.snooze();
    if (State.reminderDue && !(expanded && State.view === "note")) {
      const r = State.reminderDue;
      State.reminderDue = null;
      void snoozeReminder(Bridge, r).catch(showError);
    }

    this.header.sync();
    if (!expanded || this.lastSyncedView !== State.view) this.tips.hide();
    for (const [name, view] of this.views) {
      const on = name === State.view;
      view.el.classList.toggle("on", on);
      if (on) view.sync();
    }

    // The island takes keyboard focus only for the chat's text field, and
    // (round 4 item 2) while quick settings or "Click away" need to know when
    // you click somewhere else: that click is the window's blur.
    // Closed or on another view, a grown tile is folded: it opens on the tiles next time.
    if ((!expanded || State.view !== "home") && State.homeExpanded) State.homeExpanded = null;
    const grownTile = expanded && State.view === "home" ? State.homeExpanded : null;
    // Growing or folding a tile changes the island's size (HOME_GROWN), with the same morph.
    if ((grownTile !== null) !== this.tileGrown) {
      this.tileGrown = grownTile !== null;
      this.animateGeometry();
    }
    const wantsFocus = expanded && (State.view === "prompt" || State.view === "settings" || grownTile !== null || State.settings.autoCloseInterval === CLICK_AWAY);
    // Typing a reply or a reminder needs the keyboard too.
    const takesKeys = State.view === "prompt" || grownTile === "mail" || grownTile === "reminders";
    if (this.lastSyncedView !== State.view || wantsFocus !== this.focusWanted || takesKeys !== this.keysWanted) {
      const toChat = State.view === "prompt" && this.lastSyncedView !== "prompt";
      this.lastSyncedView = State.view;
      if (wantsFocus !== this.focusWanted || takesKeys !== this.keysWanted) {
        this.focusWanted = wantsFocus;
        this.keysWanted = takesKeys;
        // Only the chat and the tiles you type in take the keyboard at once (round
        // 3B item 8b: activating the window cost a 60-110 ms frame as quick settings opened).
        void Bridge.focusWindow(wantsFocus, takesKeys);
      }
      if (toChat) window.setTimeout(() => this.views.get("prompt")?.focus?.(), 120);
    }

    // The little Groovys in the closed island's corner: one per running task
    // and, if chosen, one per look (Settings → Island). The badge takes their place.
    const showGrid = State.mode === "compact" && this.liveShown === null;
    this.miniGrid.style.opacity = showGrid ? "1" : "0";
    this.miniGrid.classList.toggle("on", showGrid);
    if (showGrid) this.syncMinis();
    else this.showMiniLabel(null);

    syncMiniBotStates(State.tasks);
    syncMiniBotStates(this.miniShown.map((m) => ({ id: m.key, state: m.state, color: m.color })));
    armMiniLife();
    this.engine.setState(State.effectiveState);
  }

  /** Applies settings coming from Rust at boot. */
  applySettings() {
    Sound.setEnabled(State.settings.soundEnabled);
    Sound.quiet = !!State.settings.doNotDisturb;
    Sound.setVolume(State.settings.soundVolume);
    Sound.setFlavor(flavorOf(parseSkin(State.settings.groovyLook)));
    this.fsm.homeToPetitDelay = State.settings.autoCloseInterval;
    this.fsm.openOnHover = State.settings.openOnHover;
    this.fsm.keepVisible = State.settings.keepVisible !== false;
    if (this.fsm.keepVisible && this.fsm.state === "hidden" && this.greetingShown) this.fsm.reveal();
    // Island depth and the minis' choice apply at once; so does the shape.
    this.setShape(parseShape(State.settings.islandShape) === "pill");
    this.miniGrid.dataset.key = "";
    if (State.mode === "expanded") this.animateGeometry();
    State.notify();
    // The backdrop behind the capsules and the look's accent, at once.
    this.caps.setBackdrop(State.settings.islandBackdrop);
    setLookAccent(parseSkin(State.settings.groovyLook));
  }

  /** What the island is busy with besides agents, each a mini of its own. */
  private liveActivity(): LiveActivity {
    const live = State.live;
    return {
      call: State.voiceCall || State.callState !== "idle",
      recording: live.noteStartedAt !== null,
      dictating: State.dictating || live.phase === "listening" || live.phase === "locked" || live.phase === "thinking",
      uploading: UploadSeq.isActive,
      downloading: State.brainSetup === "working",
      reminder: State.reminderDue !== null,
      breakDue: State.breakDue !== null,
    };
  }

  /** Rebuilds the corner only when what it shows changes; the names follow on every sync. */
  private syncMinis() {
    const items = miniItems(State.tasks, this.liveActivity(), parseMiniPrefs(State.settings.islandMinis), parseSkin(State.settings.groovyLook));
    const { shown, more } = capMinis(items);
    const hadMinis = this.miniShown.length > 0;
    this.miniShown = shown;
    // The folded pill is sized to hold them: it widens or draws in as they come and go.
    if (this.pill && hadMinis !== shown.length > 0 && State.mode === "compact") this.animateGeometry();
    const key = `${shown.map((m) => m.key).join("|")}|+${more}`;
    if (this.miniGrid.dataset.key !== key) {
      this.miniGrid.dataset.key = key;
      this.miniGrid.replaceChildren();
      const alive = parseMiniPrefs(State.settings.islandMinis).alive;
      for (const m of shown) {
        const b = h("button", { class: `mini-btn mini-${m.kind}`, type: "button", "data-key": m.key },
          createMiniBot({ id: m.key, color: m.color, state: m.state, emote: m.emote ?? null, miniEye: m.miniEye ?? null, look: m.look }, 13, undefined, true, alive));
        b.addEventListener("click", (e) => {
          e.stopPropagation();
          this.openMini(m);
        });
        this.wireMiniLabel(b, () => this.miniShown.find((x) => x.key === m.key) ?? m);
        this.miniGrid.append(b);
      }
      if (more > 0) {
        const b = h("button", { class: "mini-btn mini-more", type: "button", text: `+${more}` });
        b.addEventListener("click", (e) => {
          e.stopPropagation();
          this.setView("overview");
        });
        this.wireMiniLabel(b, () => t("{n} more", { n: more }));
        this.miniGrid.append(b);
      }
      this.miniGrid.classList.toggle("one-row", shown.length + (more > 0 ? 1 : 0) <= 3);
      pruneMiniBots();
      // One line per change of what the corner shows (rare): CI's minis step reads it.
      const prefs = parseMiniPrefs(State.settings.islandMinis);
      void Bridge.log(`island: minis ${shown.length}${more > 0 ? ` +${more}` : ""} (tasks ${prefs.tasks ? "on" : "off"}, looks ${prefs.looks ? "on" : "off"})${shown.length ? `: ${shown.map((m) => m.key).join(", ")}` : ""}`);
    }
    // Names and states change without a rebuild: the labels read them fresh.
    for (const b of Array.from(this.miniGrid.children) as HTMLElement[]) {
      const m = this.miniShown.find((x) => x.key === b.dataset.key);
      if (!m) continue;
      const text = miniText(m);
      if (b.getAttribute("aria-label") !== text) b.setAttribute("aria-label", text);
    }
  }

  private wireMiniLabel(b: HTMLElement, what: () => MiniItem | string) {
    const show = () => {
      const m = what();
      this.showMiniLabel(typeof m === "string" ? m : miniText(m));
    };
    const hide = () => this.showMiniLabel(null);
    b.addEventListener("mouseenter", show);
    b.addEventListener("focus", show);
    b.addEventListener("mouseleave", hide);
    b.addEventListener("blur", hide);
    if (typeof what() === "string") b.setAttribute("aria-label", what() as string);
  }

  private showMiniLabel(text: string | null) {
    if (text === null) {
      if (this.miniLabel.classList.contains("on")) this.miniLabel.classList.remove("on");
      return;
    }
    this.miniLabel.textContent = text;
    this.miniLabel.classList.add("on");
  }

  /** A click on a little Groovy: its task (on its card if it waits for you), the wardrobe for a look. */
  private openMini(m: MiniItem) {
    Sound.play("blip");
    this.showMiniLabel(null);
    if (m.kind === "task" && m.taskId) {
      State.setFocus(m.taskId);
      const req = State.pendingApproval;
      this.setView(req?.pillId === m.taskId ? (req.questions ? "question" : "approval") : "overview");
    } else if (m.kind === "look") {
      this.setView("wardrobe");
    } else {
      this.setView(State.defaultView());
    }
  }

  get panelSize() {
    return { w: PANEL_W, h: PANEL_H };
  }

  get chatHeight() {
    return chatPromptHeight(State.chatHistory.length);
  }
}

/** Views opened from a tile: Escape goes back to the tiles, not shut. */
const BACK_TO_HOME = new Set<string>(["overview", "mail", "wardrobe", "recap"]);

/** The corner's width: three 13 px minis and two 3 px gaps. */
const MINI_GRID_W = 45;

/** "Claude Code · Working…": a mini's name and what it is doing, translated. */
function miniText(m: MiniItem): string {
  const name = m.nameKey ? t(m.name) : m.name;
  return m.detail ? `${name} · ${t(m.detail)}` : name;
}

/** The height of the screen the island is on, in CSS pixels (DPI applied). */
function screenHeight(): number {
  const s = typeof window !== "undefined" ? window.screen : undefined;
  return s && s.height > 0 ? s.height : 1080;
}

/** Something in the island that takes its own clicks: never the start of a slide. */
function isControl(target: EventTarget | null): boolean {
  return (
    target instanceof Element &&
    // `.pill` is a service pill in a view; the island itself has the class when its shape is Pill.
    !!target.closest("button, input, select, textarea, a, label, [contenteditable], .chat-log, .wardrobe-grid, .pill:not(#island)")
  );
}
