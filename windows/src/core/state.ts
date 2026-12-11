// App state — mirror of AppState.swift (the parts the island needs).

import type { BotEmoteName, BotStateName, IslandMode, IslandViewName } from "./layout";
import type { GlassStrength } from "./glass";
import type { EyeShape } from "../mochi/engine";
import {
  DEFAULT_MAIN_PILL, HOST_OS, availablePills, orderPills, pillDefinition, sanitizeDeclared,
  toggleDeclared, type HostOs, type PillDefinition,
} from "./pills";
import type { CodexPlanUsage, PlanUsage } from "./plan";
import type { ProviderId } from "./providers";
import type { FileDiff } from "./diff";
import type { Bindings } from "./shortcuts";
import { DEFAULT_OUTFIT, type Outfit } from "../mochi/wardrobe";
import { DEFAULT_SKIN, type Skin } from "../mochi/skins";
import { pillColor } from "./pill-colors";
import { currentTiles, withServices } from "./tiles";
import { Spotify, musicPlaying } from "./spotify";
import { DEFAULT_INSTAGRAM, type InstagramPrefs } from "../instagram/store";

export type AgentSource = "claudeCode" | "n8n" | "agent";
export type PillBadge = "approval" | "finished" | "error";

export interface AgentTask {
  id: string;
  name: string;
  color: string;
  state: BotStateName;
  stepIndex: number;
  steps: string[];
  /**
   * Position of the newest step in the whole session. `steps` is capped, so
   * `stepIndex` stops moving once it is full; this keeps counting.
   */
  stepSeq?: number;
  source: AgentSource;
  isIntegration: boolean;
  emote?: BotEmoteName | null;
  miniEye?: EyeShape | null;
  pillBadge?: PillBadge | null;
  sessionCwd?: string | null;
  /** Claude Code's session, so "Open terminal" can find the window it runs in. */
  sessionId?: string | null;
  /** Claude's final message after Stop, one line; cleared when a new turn starts. */
  finalLine?: string | null;
}

export interface ApprovalInfo {
  requestId: string;
  sessionId: string;
  /** The pill the request belongs to: VS Code's or Cursor's (Claude Code), or an agent's (Codex…). */
  pillId: string;
  tool: string;
  command: string;
  /** Set when Claude Code is asking a question rather than for a permission. */
  questions?: AskedQuestion[];
}

/** One question of an AskUserQuestion call. */
export interface AskedQuestion {
  question: string;
  options: { label: string; description: string }[];
  multiSelect: boolean;
}

export interface ChatMessage {
  id: number;
  role: "user" | "assistant";
  content: string;
  /** A desktop tool waiting for approval (tools.rs); dropped once answered. */
  action?: { id: number; tool: string; label: string };
  /** The turn failed: shown inline as a red capsule (views/chat.ts), never spoken or sent on. */
  error?: boolean;
}

export type PromptContext =
  | { kind: "window"; appName: string; title: string; url?: string }
  | { kind: "file"; name: string; path?: string };

export interface ResultItem {
  label: string;
  detail: string;
  url?: string;
}

export interface SearchResult {
  title: string;
  items: ResultItem[];
  note?: string;
}

/** A fresh, idle task for a catalog pill, in the colour the user gave it if any. */
function taskFor(def: PillDefinition, colors: unknown, name = def.name): AgentTask {
  return {
    id: def.id, name, color: pillColor(def.id, def.color, colors), state: "idle", stepIndex: 0, steps: [],
    source: def.source, isIntegration: true,
  };
}

/** What an integration poller last reported. */
export interface IntegrationInfo {
  data: Record<string, unknown>;
  error: string | null;
  loaded: boolean;
  configured: boolean;
}

/** Personality, AI mode, memory and performance (assistant.rs). */
export interface AssistantPrefs {
  name: string;
  personality: "friendly" | "professional" | "sarcastic" | "energetic" | "quiet" | "assistant";
  /** 0 … 10 */
  humour: number;
  responseLength: "short" | "balanced" | "detailed";
  proactivity: "low" | "normal" | "high";
  /** A language name to always answer in; "" = the user's language. */
  language: string;
  customInstructions: string;
  aiMode: "hybrid" | "local" | "online";
  /** "auto": Ollama when it answers, then LM Studio, then Groovy's own model (round 3D item 5). */
  localProvider: "auto" | "llamacpp" | "ollama" | "lmstudio" | "custom";
  /** Set once "auto" was offered to an install from before it (assistant.rs). */
  localAutoSet: boolean;
  /** GGUF file in the models folder; "" = the first one found. */
  localModel: string;
  gpuLayers: number;
  /** Online messages per day; 0 = no limit. */
  dailyOnlineLimit: number;
  /** What answers « Hey Groovy », cleans up dictation and summarises notes (brain_ai.rs). */
  brain: "auto" | "local" | "claude" | "google" | "openai" | "openrouter" | "claude-code" | "codex" | "gemini-cli";
  /** The AI setup's choice: "" (not asked yet), "cloud", "subscription" or "local" (assistant.rs). */
  aiSetup: "" | "cloud" | "subscription" | "local";
  memoryEnabled: boolean;
  historyEnabled: boolean;
  /** Days; 0 = keep forever. */
  historyRetentionDays: number;
  performanceProfile: "lightweight" | "balanced" | "performance";
  /** The Auto order set in Brains, by brain id (assistant.rs). Empty: the built-in order. */
  brainOrder: string[];
  /** On a usage limit the next brain answers; off: Groovy stops and says so. */
  switchOnLimit: boolean;
  /** Who does each job ("writing", "commands"); missing or "auto": the Auto order. */
  jobBrains: Record<string, string>;
  /** The router plugin's program (docs/ROUTER_PLUGIN.md); not enabled yet, always "". */
  routerPlugin: string;
  /** Signed-in plans turned off on their card in Brains (assistant.rs); signing in is the consent. */
  plansOff: string[];
}

export const DEFAULT_ASSISTANT: AssistantPrefs = {
  name: "Groovy",
  personality: "friendly",
  humour: 4,
  responseLength: "balanced",
  proactivity: "normal",
  language: "",
  customInstructions: "",
  aiMode: "hybrid",
  localProvider: "auto",
  localAutoSet: true,
  localModel: "",
  gpuLayers: 0,
  dailyOnlineLimit: 0,
  brain: "auto",
  aiSetup: "",
  memoryEnabled: true,
  historyEnabled: true,
  historyRetentionDays: 90,
  performanceProfile: "balanced",
  brainOrder: [],
  switchOnLimit: true,
  jobBrains: {},
  routerPlugin: "",
  plansOff: [],
};

export interface Settings {
  soundEnabled: boolean;
  soundVolume: number;
  autoCloseInterval: number;
  /** Hovering the island opens it all the way (off: hovering only peeks). */
  openOnHover: boolean;
  absenceInterval: number;
  /** Declared pills next to the main one (at most 4), in the order they were added. */
  activeIntegrations: string[];
  /** The always-on workspace pill: VS Code, Cursor, Codex or Antigravity. */
  mainPill: string;
  /** "primary", "cursor", or `at:<x>,<y>` for one display (logical origin). */
  screen: string;
  autostart: boolean;
  /** Stop listening and ticking during full-screen games and presentations. */
  quietDuringGames: boolean;
  /** Round 4C: look at the screen when asked: "ask" (Allow each time), "allowed" or "off". */
  screenLook: "ask" | "allowed" | "off";
  /** Round 4C item 4: in a call, a new look at most every 5 s while the screen changes. */
  screenWatch: boolean;
  /** Keep the last 20 copied texts in memory (off by default). */
  clipboardHistory: boolean;
  /** Round 7: Instagram messages (off by default). */
  instagram: InstagramPrefs;
  hooksInstalled: boolean;
  /** Claude model used by the chat. */
  model: string;
  /** Show the Claude plan pill (5 h and weekly limits) in the island's header. */
  showPlanInNotch: boolean;
  /** Groovy's status line relay is installed in Claude Code's settings. */
  planRelayInstalled: boolean;
  /** Show the Codex plan pill in the island's header. */
  showCodexPlanInNotch: boolean;
  /** Who the chat talks to (see core/providers.ts); picked in the chat view. */
  chatProvider: ProviderId;
  /** The model picked for each provider other than Anthropic, by provider id. */
  chatModels: Record<string, string>;
  /** Model server addresses once connected; empty means not connected. */
  ollamaUrl: string;
  lmstudioUrl: string;
  customUrl: string;
  /** Global shortcuts the user changed, by action id (see core/shortcuts.ts). */
  shortcuts: Bindings;
  /**
   * Groovy's outfit: "auto" (dresses for the season), "none" or an outfit id.
   * Same raw values as the Mac's "mochiOutfit"; read it through parseOutfit.
   */
  mochiOutfit: string;
  /** Groovy's look (src/mochi/skins.ts); read it through parseSkin. */
  groovyLook: string;
  /** When the look was last chosen (ms): the newer choice wins between windows. */
  lookAt: number;
  /** Voice (Settings → Voice): listening for the wake words. */
  voiceEnabled: boolean;
  /** "local" (Whisper on this computer) or "livekit". */
  voiceEngine: "local" | "livekit";
  /** Whisper model: "base" (the default), "base.en", "tiny", "tiny.en" or "small". */
  voiceModel: string;
  /** Set once the quantized speech models were offered (round 3D item 7). */
  smallSpeechSet: boolean;
  /** The user's LiveKit server and room; the key and secret stay in the keychain. */
  livekitUrl: string;
  livekitRoom: string;
  /** After the wake word, keep the conversation going like a call. */
  voiceCall: boolean;
  /** Read answers to spoken questions aloud. */
  voiceSpeak: boolean;
  /** The Windows voice he speaks with ("" = the best offline English one). */
  voiceTts: string;
  /** ISO 639-1 code a multilingual Whisper model listens for; "" = detect. */
  voiceLanguage: string;
  /** The microphone's deviceId; "" = the system default. */
  voiceMic: string;
  /** Speaking over him stops him (barge-in). */
  voiceInterrupt: boolean;
  /** Break reminders, minutes between them; 0 is off. */
  breakWater: number;
  /** The closed island stays on screen as a small pill instead of hiding. */
  keepVisible: boolean;
  breakStretch: number;
  breakEyes: number;
  /**
   * A colour of the user's own for a pill's Groovy, by pill ID ("#RRGGBB").
   * Empty means the catalog's colours; read it through core/pill-colors.ts.
   * Same key and values as the Mac's "pillColors".
   */
  pillColors: Record<string, string>;
  /**
   * Interface language: "" follows the system (when Groovy has its language,
   * else English), or one of src/i18n's ten codes ("fr", "pt-BR", "zh-Hans"…).
   */
  language: string;
  /**
   * The phone link for Groovy for Android is on. Rust owns it (only the switch in
   * Settings → Android phone turns it on): whatever the page sends back is ignored.
   */
  phoneLink?: boolean;
  /** The phone may chat through this computer's API keys. Rust owns it too. */
  phoneChat?: boolean;
  /** The phone may see session details (steps, last line, folder name, colour). Rust owns it too. */
  phoneDetails?: boolean;
  /** Which models the phone may use, "provider/model". Rust owns it too. */
  phoneChatModels?: string[];
  /** Groovy on the desktop. Rust owns it: whatever the page sends back is ignored. */
  desktopMochi?: {
    onDesktop: boolean;
    spot: { x: number; y: number; space: string } | null;
  };
  assistant: AssistantPrefs;
  /** Colours, layered accessories, presets and favourites (mochi/appearance.ts); read it through parseWardrobe. */
  wardrobe: unknown;
  /** "My island": preset, tiles, mail apps (core/tiles.ts); read it through parseTiles. */
  islandTiles: unknown;
  /** "When I leave" was offered once to a user with another auto-close delay. */
  closeOnLeaveOffered: boolean;
  /** Control Centre → Appearance → Island style: "glass" (default) or "solid". */
  islandStyle: "glass" | "solid";
  /** How much tint the glass island has (round 3B item 1b). */
  glassStrength: GlassStrength;
  /** Settings → Voice → While listening, show: "badge" (default) or "strip". */
  listeningView: "badge" | "strip";
  /** Round 3B item 10: how long an unused speech model or the local AI stays loaded. */
  unloadAfter: "30s" | "2m" | "5m" | "keep";
  /** Round 4 item 3: a real-time voice model for Talk to Groovy, when chosen and keyed. */
  instantVoice: "off" | "openai" | "gemini";
  /** Round 4 item 3: a short summary of each conversation goes to chat history. */
  callSummary: boolean;
  bargeInDefault: boolean;
  hoverDefault: boolean;
  /** Round 4 item 4: "default" (Windows' own) or a browser's id. */
  browser: string;
  /** Round 4 item 4: the search engine's id, DuckDuckGo by default. */
  searchEngine: string;
  /** The single growth record of earlier versions: read once, to move it to his look (mochi/growth.ts). */
  growth: unknown;
  /** Each look's own growth (round 3E item 12); read it through lookGrowth. */
  growths: unknown;
  /** Groovy's own Do not disturb: no sounds, no notification or recap pop-ups. */
  doNotDisturb: boolean;
  /** Seasonal wardrobe items earned for good (mochi/seasons.ts); Rust keeps the union. */
  seasonalEarned: string[];
  /** Round 5 item 6: he was hatched with a chosen look and name (or told he can be named now). */
  hatchDone: boolean;
  /** « Also wake to his name »: the spotter hears his name as well as « Hey Groovy ». */
  wakeToName: boolean;
  /** What grows his looks (round 3H item 3): "running" (the default) or "days". */
  growthRule: string;
  /** How far down the open island may reach: "compact", "normal" or "tall" (core/islandprefs.ts). */
  islandDepth?: string;
  /**
   * The island's shape (core/pill.ts): "pill" (new installs) or "classic".
   * An older settings file has none: Rust reads that as "classic".
   */
  islandShape?: string;
  /** What sits behind the open island's capsules: "none" (default), "soft" or "solid" (core/islandprefs.ts). */
  islandBackdrop?: string;
  /** Which little Groovys sit in the closed island's corner (core/islandprefs.ts). */
  islandMinis?: { tasks: boolean; looks: boolean; alive?: boolean };
  /** Settings → Island → "Native island (preview)": the folded pill drawn by Rust (read at start). */
  nativeIsland?: boolean;
}

export const DEFAULT_SETTINGS: Settings = {
  soundEnabled: true,
  soundVolume: 0.12,
  autoCloseInterval: 0,
  openOnHover: true,
  absenceInterval: 180,
  activeIntegrations: [
    "integration_resend", "integration_n8n", "integration_vercel", "integration_github",
  ],
  mainPill: DEFAULT_MAIN_PILL,
  screen: "primary",
  autostart: false,
  quietDuringGames: true,
  screenLook: "ask",
  screenWatch: false,
  clipboardHistory: false,
  instagram: { ...DEFAULT_INSTAGRAM },
  hooksInstalled: false,
  model: "claude-opus-5",
  showPlanInNotch: false,
  planRelayInstalled: false,
  showCodexPlanInNotch: false,
  chatProvider: "anthropic",
  chatModels: {},
  ollamaUrl: "",
  lmstudioUrl: "",
  customUrl: "",
  shortcuts: {},
  mochiOutfit: DEFAULT_OUTFIT,
  groovyLook: DEFAULT_SKIN,
  lookAt: 0,
  voiceEnabled: false,
  voiceEngine: "local",
  voiceModel: "base",
  smallSpeechSet: true,
  livekitUrl: "",
  livekitRoom: "groovy",
  voiceCall: true,
  voiceSpeak: true,
  voiceTts: "",
  voiceLanguage: "",
  voiceMic: "",
  voiceInterrupt: true,
  breakWater: 45,
  keepVisible: true,
  breakStretch: 60,
  breakEyes: 0,
  pillColors: {},
  language: "",
  assistant: DEFAULT_ASSISTANT,
  wardrobe: {},
  islandTiles: {},
  closeOnLeaveOffered: false,
  islandStyle: "glass",
  glassStrength: "balanced",
  listeningView: "badge",
  unloadAfter: "2m",
  instantVoice: "off",
  callSummary: true,
  bargeInDefault: true,
  hoverDefault: true,
  browser: "default",
  searchEngine: "duckduckgo",
  growth: {},
  growths: {},
  doNotDisturb: false,
  seasonalEarned: [],
  hatchDone: false,
  wakeToName: false,
  growthRule: "days",
  islandDepth: "normal",
  islandShape: "pill",
  islandBackdrop: "none",
  islandMinis: { tasks: true, looks: false, alive: true },
  nativeIsland: false,
};

type Listener = () => void;

/** Live diffs kept per pill (oldest dropped first) — same cap as macOS. */
export const MAX_DIFFS_PER_PILL = 50;
/** A pill's diffs are forgotten after an hour without a new one, as on macOS. */
export const DIFF_TTL_MS = 3_600_000;

class AppState {
  mode: IslandMode = "hidden";
  view: IslandViewName = "overview";
  /** The tile grown in the island's home view (round 3D item 8), if any. */
  homeExpanded: import("./home").Expanded | null = null;
  /** Mail grown to all 8 instead of 6. */
  mailFull = false;

  tasks: AgentTask[] = [];
  focusId: string | null = null;

  stateOverride: BotStateName | null = null;

  /** Cursor in logical screen pixels, origin top-left (like AppState.mousePosition). */
  mouse = { x: 0, y: 0 };
  /** Cursor relative to the island's top-left corner. */
  mouseInIsland = { x: 0, y: 0 };

  isPinned = false;
  paused = false;

  uploadProgress = 0;
  uploadDuration = 2.4;
  fileDragOver = false;

  promptContext: PromptContext | null = null;
  droppedFile: { name: string; path: string } | null = null;
  noteMessage: string | null = null;

  // ── Voice (island/voice.ts) ──
  /** "Groovy" was heard: the chat is open and listening for the command. */
  voiceListening = false;
  /** A spoken command waiting for the chat view to send it. */
  voiceQuery: string | null = null;
  /** What the controller is doing, for the listening indicator. */
  voicePhase: "off" | "wake" | "command" | "transcribing" | "paused" = "off";
  /** A live LiveKit conversation's latest line. */
  voiceCaption: string | null = null;
  /** Why voice couldn't start (no model, no microphone), shown in the chat. */
  voiceProblem: string | null = null;
  /** A voice call is going: he keeps listening after each answer. */
  voiceCall = false;
  /** He is reading an answer aloud. */
  voiceSpeaking = false;
  /** Where the voice call is (voice/call-state.ts). */
  callState: import("../voice/call-state").CallState = "idle";
  /** The call's last turn, as heard (shown while Groovy thinks). */
  callHeard: string | null = null;
  /** Who answers the call ("Gemini", "Local Gemma 3 1B"). */
  callBrain = "";
  /** Why the call stopped working, and the button that fixes it. */
  callReason: string | null = null;
  callFix: import("../voice/stages").CallFix | null = null;
  /** Colours and accessories being tried on in the Wardrobe Studio (not saved yet). */
  appearancePreview: import("../mochi/appearance").Appearance | null = null;
  /** Dictation is listening for one message to put in the text field. */
  dictating = false;
  /** Flow dictation (the hotkey), a recorded call and « Hey Groovy », from flow/live.rs. */
  live: import("./flow").LiveState = { phase: "idle", key: "", noteStartedAt: null, enabled: false, voice: null };
  /** What dictation heard, waiting for the chat view to put in the text field. */
  dictation: string | null = null;
  /** The offline brain's setup on the note card (island/brain.ts). */
  brainSetup: "offer" | "working" | null = null;
  /** The question waiting for the brain to be ready. */
  brainThen: (() => void) | null = null;
  /** A break reminder on show (island/breaks.ts). */
  breakDue: "water" | "stretch" | "eyes" | null = null;
  /** A reminder that came due (tasks.rs), on show on the note card. */
  reminderDue: { id: number; text: string } | null = null;
  searchResult: SearchResult | null = null;
  chatHistory: ChatMessage[] = [];
  pendingApproval: ApprovalInfo | null = null;
  /** The pill that was in front when the card came up; it comes back after. */
  focusBeforeApproval: string | null = null;

  integrations: Record<string, IntegrationInfo> = {};

  /** Claude's 5 h / weekly limits, from the status line (null until the first call). */
  planUsage: PlanUsage | null = null;
  /** Codex's limits, from `codex app-server` (null until it has answered). */
  codexPlanUsage: CodexPlanUsage | null = null;
  /** A plan card is open in place of the overview's left card. */
  showingPlanDetail = false;
  /** Which one: the Codex card rather than Claude's. */
  planDetailIsCodex = false;
  /** Per-pill file diffs, in order of reception. Steps carry their ids. */
  sessionDiffs = new Map<string, FileDiff[]>();
  private sessionDiffTimers = new Map<string, number>();
  /** Never reset, so an id can never point at a newer diff than the one tapped. */
  private nextDiffId = 0;
  /** Ctrl+↑ / Ctrl+↓: the highlighted row of the card's list (AppState.cardSelection). */
  cardSelection: number | null = null;
  /** Rows in the list on screen, 0 when there is none (AppState.cardItemCount). */
  cardItemCount = 0;
  /**
   * Groovy is out of the island — on the desktop, flying, or being dragged
   * there — so the island's own Groovy is hidden (AppState.mochiOnDesktop).
   */
  mochiOnDesktop = false;

  /** Outfit shown on Groovy while the pointer rests on a wardrobe button. */
  wardrobePreview: Outfit | null = null;
  /** Look shown on Groovy while the pointer rests on a look in the wardrobe. */
  lookPreview: Skin | null = null;

  lastActivity = performance.now();

  settings: Settings = { ...DEFAULT_SETTINGS };

  /** Which pills this build offers depends on it (Claude Desktop is Windows only). */
  os: HostOs = HOST_OS;

  private listeners = new Set<Listener>();

  subscribe(fn: Listener): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  /** Marks the UI dirty; the island re-renders on the next frame. */
  notify() {
    for (const fn of this.listeners) fn();
  }

  get focusTask(): AgentTask | null {
    return this.tasks.find((t) => t.id === this.focusId) ?? this.tasks[0] ?? null;
  }

  get effectiveState(): BotStateName {
    return this.stateOverride ?? this.focusTask?.state ?? "idle";
  }

  /** Spotify plays on a declared pill: Groovy dances (Linux; never on Windows yet). */
  get spotifyPlaying(): boolean {
    return musicPlaying(Spotify.state, sanitizeDeclared(this.settings, this.os).activeIntegrations);
  }

  get otherTasks(): AgentTask[] {
    return this.tasks.filter((t) => t.id !== this.focusId);
  }

  setFocus(id: string) {
    const t = this.tasks.find((x) => x.id === id);
    if (!t) return;
    this.focusId = id;
    this.showingPlanDetail = false;
    t.pillBadge = null;
    this.notify();
  }

  /**
   * A permission card or a question comes up: its pill comes to the front, and
   * the pill that was there is remembered (HookServer.focusBeforeApproval).
   */
  beginApproval(info: ApprovalInfo) {
    this.pendingApproval = info;
    this.isPinned = true;
    if (this.focusBeforeApproval == null) this.focusBeforeApproval = this.focusId;
    this.setFocus(info.pillId);
  }

  /**
   * The card has its answer, or is withdrawn: the session carries on, and the
   * pill you were on comes back — unless you moved to another one meanwhile.
   */
  endApproval() {
    const req = this.pendingApproval;
    if (!req) return;
    this.pendingApproval = null;
    this.isPinned = false;
    this.updateTask(req.pillId, "working");
    this.setPillBadge(req.pillId, null);
    const previous = this.focusBeforeApproval;
    this.focusBeforeApproval = null;
    if (previous && this.focusId === req.pillId && this.tasks.some((t) => t.id === previous)) {
      this.focusId = previous;
    }
    this.notify();
  }

  updateTask(id: string, state: BotStateName) {
    const t = this.tasks.find((x) => x.id === id);
    if (!t) return;
    t.state = state;
    this.notify();
  }

  appendStep(id: string, step: string) {
    const t = this.tasks.find((x) => x.id === id);
    if (!t) return;
    const newest = t.stepSeq ?? t.steps.length - 1;
    t.steps.push(step);
    if (t.steps.length > 20) t.steps.shift();
    t.stepIndex = t.steps.length - 1;
    t.stepSeq = newest + 1;
    this.notify();
  }

  setPillBadge(id: string, badge: PillBadge | null) {
    const t = this.tasks.find((x) => x.id === id);
    if (!t) return;
    t.pillBadge = badge;
    this.notify();
  }

  /** Stores a diff for a pill and returns its id (for the ticker step). */
  appendSessionDiff(pillId: string, diff: FileDiff): number {
    const id = this.nextDiffId++;
    const list = this.sessionDiffs.get(pillId) ?? [];
    list.push({ ...diff, id });
    while (list.length > MAX_DIFFS_PER_PILL) list.shift();
    this.sessionDiffs.set(pillId, list);
    // One timer per pill, re-armed on every diff — nothing polls.
    const prev = this.sessionDiffTimers.get(pillId);
    if (prev != null) window.clearTimeout(prev);
    this.sessionDiffTimers.set(
      pillId,
      window.setTimeout(() => this.clearSessionDiffs(pillId), DIFF_TTL_MS),
    );
    return id;
  }

  findDiff(pillId: string, id: number): FileDiff | null {
    return this.sessionDiffs.get(pillId)?.find((d) => d.id === id) ?? null;
  }

  clearSessionDiffs(pillId: string) {
    const timer = this.sessionDiffTimers.get(pillId);
    if (timer != null) window.clearTimeout(timer);
    this.sessionDiffTimers.delete(pillId);
    this.sessionDiffs.delete(pillId);
  }

  /** The always-on workspace pill, once the setting has been checked. */
  get mainPillId(): string {
    return sanitizeDeclared(this.settings, this.os).mainPill;
  }

  /**
   * True for a pill that stays when its session ends: the main pill and the
   * declared ones go back to idle instead of going away.
   */
  isKept(id: string): boolean {
    const d = sanitizeDeclared(this.settings, this.os);
    return id === d.mainPill || d.activeIntegrations.includes(id);
  }

  /**
   * Loads the catalog pills: the main pill always, the declared ones, and none
   * of the others — a pill that is mid-session stays until its session ends.
   * Safe to call any number of times. AppState.loadIntegrationTasks on macOS.
   */
  loadIntegrationTasks() {
    const d = sanitizeDeclared(this.settings, this.os);
    this.settings.mainPill = d.mainPill;
    this.settings.activeIntegrations = d.activeIntegrations;
    for (const def of availablePills(this.os)) {
      const shouldLoad = def.id === d.mainPill || d.activeIntegrations.includes(def.id);
      const idx = this.tasks.findIndex((t) => t.id === def.id);
      if (shouldLoad && idx < 0) this.tasks.push(taskFor(def, this.settings.pillColors));
      const busy = idx >= 0 && (this.tasks[idx].state !== "idle" || this.tasks[idx].steps.length > 0);
      if (!shouldLoad && idx >= 0 && !busy) this.tasks.splice(idx, 1);
    }
    // A colour picked in Settings reaches the pills that are already up.
    for (const t of this.tasks) {
      const def = pillDefinition(t.id);
      if (def) t.color = pillColor(def.id, def.color, this.settings.pillColors);
    }
    this.tasks = orderPills(this.tasks, d.mainPill);
    if (!this.focusId || !this.tasks.some((t) => t.id === this.focusId)) this.focusId = d.mainPill;
    this.notify();
  }

  /**
   * A session is over. The main and declared pills are put back as they were;
   * any other pill goes away (AppState.removeTask on macOS).
   */
  removeTask(id: string) {
    const idx = this.tasks.findIndex((t) => t.id === id);
    if (idx < 0) return;
    if (this.isKept(id)) {
      const t = this.tasks[idx];
      t.state = "idle";
      t.steps = [];
      t.stepIndex = 0;
      delete t.stepSeq;
      t.pillBadge = null;
      t.finalLine = null;
      const def = pillDefinition(id);
      if (def) t.name = def.name;
      this.clearSessionDiffs(id);
      this.notify();
      return;
    }
    this.tasks.splice(idx, 1);
    this.clearSessionDiffs(id);
    if (this.focusId === id) this.focusId = this.tasks[0]?.id ?? this.mainPillId;
    this.notify();
  }

  /**
   * Creates the pill of a tagged agent on its first event; no-op if it exists.
   * Inserted right after the main pill so it is in the visible slice(0,4). A
   * catalog agent wears its catalog colour, as on macOS.
   */
  upsertExternalAgent(id: string, name: string, color: string) {
    if (this.tasks.some((t) => t.id === id)) return;
    const def = pillDefinition(id);
    this.insertAfterMain({
      id, name, color: def ? pillColor(def.id, def.color, this.settings.pillColors) : color,
      state: "idle", stepIndex: 0, steps: [],
      source: "agent", isIntegration: false,
    });
  }

  /**
   * The pill a Claude Code session belongs to (VS Code or Cursor). It is made
   * for the session when it is neither the main pill nor declared, as
   * upsertWorkspaceTask does on macOS.
   */
  upsertWorkspacePill(id: string, name: string, cwd: string): AgentTask | null {
    let t = this.tasks.find((x) => x.id === id);
    if (!t) {
      const def = pillDefinition(id);
      if (!def) return null;
      t = taskFor(def, this.settings.pillColors, name);
      this.insertAfterMain(t);
    }
    t.name = name;
    if (cwd) t.sessionCwd = cwd;
    return t;
  }

  private insertAfterMain(t: AgentTask) {
    const at = this.tasks.findIndex((x) => x.id === this.mainPillId) + 1;
    this.tasks.splice(at, 0, t);
    if (!this.focusId) this.focusId = t.id;
    this.notify();
  }

  /** Declares or undeclares a pill (max 4 next to the main one). */
  toggleIntegration(id: string) {
    const next = toggleDeclared(sanitizeDeclared(this.settings, this.os), id, this.os);
    if (!next) return;
    this.settings.activeIntegrations = next;
    // One list (round 3): the island's tiles follow.
    const main = sanitizeDeclared(this.settings, this.os).mainPill;
    this.settings.islandTiles = withServices(currentTiles(this.settings), next, main);
    if (!next.includes(id) && this.focusId === id) this.focusId = this.mainPillId;
    this.loadIntegrationTasks();
  }

  /**
   * What the island opens on. A card waiting for an answer comes first, so
   * reopening a folded island shows it again (Mac #117, #290).
   */
  defaultView(): IslandViewName {
    if (this.pendingApproval) return this.pendingApproval.questions ? "question" : "approval";
    // The normal state (round 3): "Up next" and the tiles; the agents are one of them.
    return "home";
  }
}

export const State = new AppState();
