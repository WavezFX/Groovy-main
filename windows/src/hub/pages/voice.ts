// « Hey Groovy »: say it, then ask anything. Turning it on, how Groovy answers
// out loud, and what leaves the computer. Port of the Mac's Settings → Voice.

import { needsSetup } from "./speechsetup";
import { h, clear } from "../../views/dom";
import { t } from "../../i18n/i18n";
import { Bridge, onEvent } from "../../core/bridge";
import { FlowBridge, type FlowPrefs, type OkTestStep, type VoiceOutput } from "../../core/flow";
import type { HubContext } from "../shell";
import { button, card, divider, label, row, segmented, select, toggle } from "../ui";
import { showError } from "../../views/toast";
import { speak } from "../../voice/speak";
import { modelsControl } from "./flowsettings";
import { board, waveScene } from "../board";
import { nameOf, wakeName } from "../../mochi/naming";

const ELEVEN = "elevenlabs-api-key";
/** Where secrets.rs keeps the keys on this OS (same words as Groovy → Chat). */
const KEY_STORE = navigator.userAgent.includes("Windows") ? "Windows Credential Manager" : "Secret Service (GNOME Keyring, KWallet)";

function elevenKey(): HTMLElement {
  return keyBox(ELEVEN, t("ElevenLabs key"));
}

/** A key saved in the OS store, or a field to paste one: never shown back. */
function keyBox(secret: string, placeholder: string, onChange?: () => void): HTMLElement {
  const box = h("div", { style: "display:flex;align-items:center;gap:8px" });
  const draw = async () => {
    const present = (await Bridge.secretPresent(secret)) ?? false;
    clear(box);
    if (present) {
      box.append(
        h("span", { class: "hub-note", style: "color:var(--hub-green)", text: `✓ ${t("Key saved in the {store}.", { store: KEY_STORE })}` }),
        button(t("Remove"), () => void Bridge.secretClear(secret).then(draw).then(() => onChange?.()), "", true),
      );
      return;
    }
    const input = h("input", { class: "hub-input", type: "password", placeholder, autocomplete: "off", spellcheck: "false", style: "width:220px" }) as HTMLInputElement;
    const save = button(t("Save key"), () => {
      const value = input.value.trim();
      if (!value) return;
      void Bridge.secretSet(secret, value).then(draw, () => input.classList.add("err")).then(() => onChange?.());
    }, "primary", true);
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter") save.click();
    });
    box.append(input, save);
  };
  void draw();
  return box;
}

/** ✓/✗ for the microphone, the speech model and the AI, and "Test Hey Groovy" (round 4 item 1). */
function checkCard(): HTMLElement {
  const list = h("div", { class: "ok-checks" });
  const mark = (ok: boolean, text: string) => h("div", { class: ok ? "ok-check ok" : "ok-check bad" }, h("span", { text: ok ? "✓" : "✗" }), h("span", { text }));
  const draw = async () => {
    const s = await FlowBridge.okStatus();
    clear(list);
    if (!s) return;
    list.append(
      mark(s.on, s.on ? (s.listening ? t("« Hey Groovy » is on and listening") : t("« Hey Groovy » is on, not listening yet")) : t("« Hey Groovy » is off")),
      mark(!s.micError && !!s.mic, s.micError ? t("Microphone “{mic}” didn't open: {error}", { mic: s.mic, error: s.micError }) : t("Listening to “{mic}”", { mic: s.mic || t("the default microphone") })),
      mark(s.speech, s.speech ? t("Speech model ready") : t("Speech model not downloaded")),
      mark(!!s.ai, s.ai ? t("AI: {name}", { name: s.ai }) : t("No AI: music, volume, the time, timers and opening apps still work")),
    );
  };
  const steps = h("ol", { class: "ok-steps" });
  const STEPS: [OkTestStep["step"], string][] = [
    ["wake", t("Heard « Hey Groovy »")],
    ["words", t("Understood the words")],
    ["answer", t("Got an answer")],
    ["spoken", t("Said it out loud")],
  ];
  const test = button(t("Test Hey Groovy"), () => {
    clear(steps);
    for (const [id, text] of STEPS) steps.append(h("li", { class: "ok-step", "data-step": id, text: `… ${text}` }));
    hint.textContent = t("Say « Hey Groovy, what time is it? »");
    FlowBridge.okTest().catch((err: unknown) => {
      clear(steps);
      hint.textContent = String(err);
    });
  }, "primary", true);
  const hint = h("div", { class: "hub-note" });
  void onEvent<OkTestStep>("okgroovy-test", (step) => {
    const li = steps.querySelector<HTMLElement>(`[data-step="${step.step}"]`);
    const text = STEPS.find(([id]) => id === step.step)?.[1] ?? step.step;
    if (li) {
      li.textContent = `${step.ok ? "✓" : "✗"} ${text}${step.detail ? `: ${step.detail}` : ""}`;
      li.className = step.ok ? "ok-step ok" : "ok-step bad";
    }
    if (step.step === "spoken" || !step.ok) void draw();
  });
  void draw();
  return card(list, divider(), row(t("Test Hey Groovy"), t("Shows each step of the next « Hey Groovy »."), test), steps, hint);
}

const FISH = "fish-audio-api-key";

/**
 * Groovy's own voice (round 3B item 8c): Fish Audio with the user's key and a
 * voice id, first whenever it is set up; Kokoro, offline, after it.
 */
function groovyVoiceCard(ctx: HubContext, prefs: FlowPrefs): HTMLElement {
  const body = card();
  const status = h("div", { class: "hub-note" });
  const kokoroBox = h("div", { style: "display:flex;align-items:center;gap:8px" });
  const usage = h("span", { class: "hub-note" });
  const voiceId = h("input", { class: "hub-input", placeholder: t("Voice ID from fish.audio"), spellcheck: "false", style: "width:240px", value: prefs.fishVoice }) as HTMLInputElement;
  voiceId.addEventListener("change", () => void ctx.setPrefs((p) => (p.fishVoice = voiceId.value.trim())).then(draw));
  const model = h("select", { class: "hub-input" }) as HTMLSelectElement;
  const testOut = h("span", { class: "hub-note" });
  const test = button(t("Test voice"), () => {
    testOut.textContent = "…";
    FlowBridge.fishTest().then(
      (a) => {
        testOut.textContent = "";
        void new Audio(`data:${a.mime};base64,${a.data}`).play();
      },
      (err: unknown) => (testOut.textContent = String(err)),
    );
  }, "", true);
  async function draw() {
    const s = await FlowBridge.ttsStatus();
    if (!s) return;
    if (model.options.length === 0) {
      for (const m of s.fishModels) model.append(h("option", { value: m, text: m }));
      model.value = s.fishModels.includes(prefs.fishModel) ? prefs.fishModel : s.fishModels[0];
    }
    const who = s.speaking === "fish" ? "Fish Audio" : s.speaking === "kokoro" ? "Kokoro" : t("the voice chosen below");
    status.textContent = s.fishNote ?? t("Groovy speaks with {who}.", { who });
    status.className = s.fishNote ? "hub-warn" : "hub-note";
    usage.textContent = s.fishKey ? t("About £{gbp} this month ({chars} characters sent)", { gbp: s.monthGbp.toFixed(2), chars: String(s.monthChars) }) : "";
    clear(kokoroBox);
    const k = s.kokoro;
    if (k.state === "ready") {
      kokoroBox.append(h("span", { class: "hub-note", style: "color:var(--hub-green)", text: `✓ ${t("Downloaded")}` }), button(t("Remove"), () => void FlowBridge.kokoroRemove(), "", true));
    } else if (k.state === "downloading") {
      kokoroBox.append(h("span", { class: "hub-note", text: t("Downloading… {pct}%", { pct: String(Math.round(k.fraction * 100)) }) }));
    } else {
      if (k.state === "failed") kokoroBox.append(h("span", { class: "hub-warn", text: k.error }));
      kokoroBox.append(button(t("Download ({mb} MB)", { mb: String(s.kokoroMb) }), () => void FlowBridge.kokoroDownload(), "primary", true));
    }
  }
  model.addEventListener("change", () => void ctx.setPrefs((p) => (p.fishModel = model.value)));
  void onEvent<null>("tts-status-changed", () => void draw());
  body.append(
    status,
    divider(),
    row(t("Fish Audio key"), t("Your own key, kept in the {store}. Fish Audio bills by text length; its terms apply.", { store: KEY_STORE }), keyBox(FISH, t("Fish Audio key"), () => void draw())),
    divider(),
    row(t("Voice ID"), t("The model ID on the voice's page at fish.audio."), voiceId),
    divider(),
    row(t("Model"), null, model, test),
    h("div", { style: "display:flex;justify-content:space-between;gap:8px" }, testOut, usage),
    divider(),
    row(t("Kokoro, on your computer"), t("Groovy's offline voice: used when Fish Audio isn't set up or doesn't answer. Downloaded only when you ask."), kokoroBox),
  );
  void draw();
  return body;
}

/** Voice → Listening (round 3D item 1): « Hey Groovy », its check, and what leaves the PC. */
export async function listeningPage(page: HTMLElement, ctx: HubContext) {
  const status = await ctx.refresh();
  const prefs = status.prefs;
  page.append(ctx.hero("listening", t("Listening"), t("Say « Hey Groovy », then ask anything: add a pill, play music, the weather, an email to prepare.")));

  const ready = status.models.parakeet.state === "ready";
  page.append(label(t("Listening")));
  const main = card(
    row(t("Listen for « Hey Groovy »"), t("The microphone stays open; only what follows « Hey Groovy » goes further."),
      toggle(prefs.voice, (on) => {
        if (on && needsSetup(ctx, "voice")) return;
        void ctx.setPrefs((p) => (p.voice = on)).then(() => ctx.navigate("listening"));
      })),
    divider(),
    row(t("Parakeet, on your computer"), t("Hears « Hey Groovy » here, without the internet."), modelsControl(ctx, () => ctx.navigate("voice"))),
  );
  if (prefs.voice && !ready) {
    main.append(h("div", { class: "hub-warn", text: t("Download the voice model so Groovy can hear you.") }));
  }
  // Round 5 item 6: his own name as a wake word too; « Hey Groovy » always works.
  const settings = (await Bridge.boot())?.settings;
  if (settings) {
    const name = nameOf(settings);
    const fit = wakeName(name);
    const hint = h("div", { class: "hub-note" });
    hint.textContent = fit === "ok" ? t("Say “{name}” or “Hey {name}” as well as « Hey Groovy ».", { name })
      : fit === "groovy" ? t("He is called Groovy: « Hey Groovy » already wakes him. Give him a name in Settings → Groovy.")
      : fit === "short" ? t("“{name}” is short: a name of two syllables or more is heard more reliably.", { name })
      : t("The wake word spotter knows English letters only, so “{name}” can't be listened for.", { name });
    main.append(divider(), row(t("Also wake to his name"), null,
      toggle(!!settings.wakeToName && fit === "ok", (on) => {
        settings.wakeToName = on;
        void Bridge.saveSettings(settings);
      }, fit !== "ok")), hint);
  }
  page.append(main);
  page.append(label(t("Check")));
  page.append(checkCard());

  page.append(label(t("Privacy")));
  page.append(privacyCard());

  // Round 3F item 8: the call options were a second page ("Live calls"); they are here now.
  page.append(label(t("Calls and recognition")));
  page.append(await ctx.callsSection());
}

function privacyCard(): HTMLElement {
  return card(
    h("div", { class: "hub-note", text: t("Your voice never leaves this computer: Parakeet turns it into text here. What follows « Hey Groovy » is answered by the local model; it goes to Anthropic only if you chose Claude as the brain, and to ElevenLabs only if you picked it for the answers.") }),
    divider(),
    h("div", { class: "hub-note", text: t("An email is never sent by Groovy: your mail app opens with it written, and you send it.") }),
  );
}

/** Voice → Speaking (round 3D item 1): his voice (Fish Audio, Kokoro, the test) and how he answers. */
/** A Speaking card's waveform: still bars, the selected one in the accent. */
function wave(seed: number): HTMLElement {
  const w = h("div", { class: "hub-v-wave", "aria-hidden": "true" });
  for (let k = 0; k < 22; k++) w.append(h("span", { style: `height:${6 + Math.round(14 * Math.abs(Math.sin((k + seed) * 0.9)))}px` }));
  return w;
}

/**
 * Voice → Speaking (docs/design/settings-v2/Voice, round 3D item 3): pick
 * his voice from four cards, then Delivery (speed, the offline voice, the
 * Fish Audio account) and Listening (wake words, microphone, recognition).
 */
export async function speakingPage(page: HTMLElement, ctx: HubContext) {
  const status = await ctx.refresh();
  const prefs = status.prefs;
  const tts = await FlowBridge.ttsStatus();
  page.append(ctx.hero("speaking", t("Speaking"), null));

  // ── The four voices ──
  const fishReady = !!tts?.fishKey && !!prefs.fishVoice;
  // The offline voice (round 4A item 1): the light one by default, Kokoro if chosen
  // (or, on "auto", if it was downloaded before the light voice existed).
  const ov: "light" | "kokoro" = tts?.offlineVoice ?? (prefs.offlineVoice === "kokoro" ? "kokoro" : "light");
  const offlineReady = (ov === "kokoro" ? tts?.kokoro : tts?.light)?.state === "ready";
  const offlinePreview = (gender: "female" | "male") => (ov === "kokoro" ? FlowBridge.kokoroPreview(gender) : FlowBridge.lightPreview(gender));
  const [herName, hisName] = ov === "kokoro" ? [t("Heart"), t("Michael")] : ["Ivy", "Leo"];
  const offlineDesc = ov === "kokoro" ? t("Kokoro · offline") : t("Light voice · offline");
  // The board (Settings boards): the wave follows each sample as it plays.
  const phrase = t("Hi, I'm Groovy. This is how I sound.");
  const voiceWave = waveScene();
  const play = (audio: Promise<{ mime: string; data: string }>) =>
    audio.then((a) => {
      const sound = new Audio(`data:${a.mime};base64,${a.data}`);
      sound.addEventListener("playing", () => {
        voiceWave.say(phrase, Number.isFinite(sound.duration) ? sound.duration : 0);
        top.poke();
      }, { once: true });
      void sound.play();
    }, (e: unknown) => showError(e));
  type Card = { id: string; name: string; desc: string; seed: number; selected: boolean; pick: () => void; preview: () => void };
  const cards: Card[] = [
    { id: "fish", name: "Fish Audio", desc: fishReady ? t("Fish Audio · your pick") : t("Fish Audio · add your key below"), seed: 7,
      selected: prefs.voiceMode === "cloud" && (prefs.voicePick === "fish" || !prefs.voicePick),
      pick: () => void ctx.setPrefs((p) => { p.voicePick = "fish"; p.voiceMode = "cloud"; }).then(() => ctx.navigate("speaking")),
      preview: () => (fishReady ? void play(FlowBridge.fishTest()) : (fishBox.hidden = false)) },
    { id: "kokoro-female", name: herName, desc: offlineDesc, seed: 3,
      selected: (prefs.voicePick === "kokoro" || (prefs.voicePick !== "system" && prefs.voiceMode !== "cloud")) && prefs.voiceGender !== "male",
      pick: () => void ctx.setPrefs((p) => { p.voicePick = "kokoro"; p.voiceGender = "female"; p.voiceMode = "local"; }).then(() => ctx.navigate("speaking")),
      preview: () => void play(offlinePreview("female")) },
    { id: "kokoro-male", name: hisName, desc: offlineDesc, seed: 11,
      selected: (prefs.voicePick === "kokoro" || (prefs.voicePick !== "system" && prefs.voiceMode !== "cloud")) && prefs.voiceGender === "male",
      pick: () => void ctx.setPrefs((p) => { p.voicePick = "kokoro"; p.voiceGender = "male"; p.voiceMode = "local"; }).then(() => ctx.navigate("speaking")),
      preview: () => void play(offlinePreview("male")) },
    { id: "system", name: t("Windows"), desc: t("System voice · built in"), seed: 5,
      selected: prefs.voicePick === "system",
      pick: () => void ctx.setPrefs((p) => { p.voicePick = "system"; p.voiceMode = "local"; }).then(() => ctx.navigate("speaking")),
      preview: () => {
        voiceWave.say(phrase, 0);
        top.poke();
        void speak(phrase);
      } },
  ];
  const hear = button(t("Play the test phrase"), () => {
    (cards.find((c) => c.selected) ?? cards[1]).preview();
    top.react("happy", 0.8);
  }, "primary");
  const top = board({
    page: "speaking",
    accent: "#5EEAD4",
    second: "#A78BFA",
    motes: "rise",
    title: t("Hear how Groovy sounds"),
    text: t("Pick a voice below, then play the test phrase: the wave follows every word he says."),
    actions: [hear],
    scene: voiceWave,
  });
  page.append(top.el);
  const grid = h("div", { class: "hub-v-cards" });
  for (const c of cards) {
    const playBtn = h("span", { class: "hub-v-play", role: "button", tabindex: "0", "aria-label": t("Play {name}", { name: c.name }) });
    playBtn.innerHTML = '<svg viewBox="0 0 24 24" width="12" height="12" aria-hidden="true"><path d="M8 5v14l11-7z" fill="currentColor"/></svg>';
    playBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      c.preview();
    });
    const card_ = h("button", { class: c.selected ? "hub-v-card on" : "hub-v-card", type: "button", "aria-pressed": String(c.selected), onclick: c.pick },
      h("div", { class: "hub-v-card-top" }, h("span", { class: "hub-v-name", text: c.name }), playBtn),
      wave(c.seed),
      h("span", { class: "hub-v-desc", text: c.desc }),
    );
    grid.append(card_);
  }
  page.append(h("div", { class: "hub-home-col" }, h("span", { class: "hub-label", text: t("Voice") }), grid));

  // ── Delivery ──
  const speed = h("input", { type: "range", min: "0.5", max: "2", step: "0.05", value: String(prefs.voiceSpeed || 1), "aria-label": t("Speed") }) as HTMLInputElement;
  const speedLine = h("span", { class: "hub-b-detail", text: `${(prefs.voiceSpeed || 1).toFixed(2)}×` });
  speed.addEventListener("input", () => (speedLine.textContent = `${Number(speed.value).toFixed(2)}×`));
  speed.addEventListener("change", () => void ctx.setPrefs((p) => (p.voiceSpeed = Number(speed.value))));
  const offline = h("select", { "aria-label": t("Offline voice") }) as HTMLSelectElement;
  for (const [id, text] of [["light", t("Light voice (smaller, faster)")], ["kokoro", t("Kokoro (richer, uses more memory)")]]) offline.append(h("option", { value: id, text }));
  offline.value = ov;
  offline.addEventListener("change", () => void ctx.setPrefs((p) => (p.offlineVoice = offline.value as "light" | "kokoro")).then(() => ctx.navigate("speaking")));
  const missing = ov === "kokoro" ? t("Kokoro isn't downloaded yet") : t("The light voice isn't downloaded yet");
  const offlineLine = offlineReady ? t("Used when Fish Audio can't answer") : missing;
  const mb = ov === "kokoro" ? tts?.kokoroMb : tts?.lightMb;
  const download = () => (ov === "kokoro" ? FlowBridge.kokoroDownload() : FlowBridge.lightDownload());
  const offlineGet = offlineReady ? offline : h("div", { style: "display:flex;gap:8px;align-items:center" },
    offline, button(t("Download ({mb} MB)", { mb: String(mb ?? 0) }), () => void download().then(() => ctx.navigate("speaking")), "primary", true));
  const fishBox = groovyVoiceCard(ctx, prefs);
  fishBox.classList.add("hub-v-fish");
  fishBox.hidden = true;
  const usage = tts?.fishKey ? t("About £{gbp} this month", { gbp: tts.monthGbp.toFixed(2) }) : t("No key yet");
  const manage = button(t("Manage"), () => (fishBox.hidden = !fishBox.hidden));
  const delivery = h("div", { class: "hub-card hub-b-list" },
    homeRowV(t("Speed"), speedLine, speed),
    homeRowV(t("Offline voice"), h("span", { class: "hub-b-detail", text: offlineLine }), offlineGet),
    homeRowV(t("Fish Audio account"), h("span", { class: "hub-b-detail", text: usage }), manage),
  );

  // ── Listening ──
  const chips = h("div", { class: "hub-v-chips" }, ...["Groovy", "Hey Groovy", "Yo Groovy"].map((w) => h("span", { class: "hub-v-chip", text: w })));
  const mics: [string, string][] = [["", t("System default")], ...status.mics.map((m): [string, string] => [m.name, m.name])];
  if (prefs.mic && !mics.some(([id]) => id === prefs.mic)) mics.push([prefs.mic, prefs.mic]);
  const mic = select(mics, prefs.mic, (m) => void ctx.setPrefs((p) => (p.mic = m)));
  const recognition = prefs.cloudSpeech ? t("Cloud first · small offline model as backup") : t("On this PC only");
  // Round 4B item 2: what turned the last sentence into text.
  const lastHeard = status.heardBy ? t("Last sentence heard by {who}", { who: status.heardBy }) : t("Nothing heard yet");
  const listening = h("div", { class: "hub-card hub-b-list" },
    h("div", { class: "hub-v-wake" }, h("span", { class: "hub-b-name", text: t("Wake words") }), chips),
    homeRowV(t("Microphone"), h("span", { class: "hub-b-detail", text: t("The one Groovy listens to") }), mic),
    homeRowV(t("Speech recognition"), h("span", { class: "hub-b-detail", text: recognition }), button(t("Change"), () => ctx.navigate("dictation", "flowsettings"))),
    h("div", { class: "hub-note", text: lastHeard }),
  );
  page.append(h("div", { class: "hub-home-two" },
    h("div", { class: "hub-home-col" }, h("span", { class: "hub-label", text: t("Delivery") }), delivery),
    h("div", { class: "hub-home-col" }, h("span", { class: "hub-label", text: t("Listening") }), listening),
  ));
  page.append(fishBox);

  // ── How answers are spoken (kept from before) ──
  const outputs: [VoiceOutput, string][] = [["system", t("System voice")], ["elevenlabs", "ElevenLabs"], ["off", t("Text only")]];
  const answers = card(
    // Round 4B item 3: his voice is made on this PC unless a cloud voice is chosen.
    row(t("Where his voice is made"), t("On this PC needs no network. A cloud voice uses your own key, with this PC's voice as the backup."),
      segmented<"local" | "cloud">([["local", t("On this PC")], ["cloud", t("Cloud voice")]], prefs.voiceMode === "cloud" ? "cloud" : "local",
        (m) => void ctx.setPrefs((p) => (p.voiceMode = m)).then(() => ctx.navigate("speaking")))),
    divider(),
    row(t("Groovy answers out loud"), null, segmented(outputs, prefs.voiceOutput, (v) => void ctx.setPrefs((p) => { p.voiceOutput = v; if (v === "elevenlabs") p.voiceMode = "cloud"; }).then(() => ctx.navigate("speaking")))),
  );
  if (prefs.voiceOutput === "elevenlabs") {
    answers.append(
      divider(),
      row(t("Voice"), null, segmented([["female", t("Female")], ["male", t("Male")]], prefs.voiceGender, (g) => void ctx.setPrefs((p) => (p.voiceGender = g)))),
      divider(),
      row(t("ElevenLabs key"), null, elevenKey()),
    );
  }
  page.append(label(t("Answers")), answers);
}

/** A row of a design card: name and line on the left, the control on the right. */
function homeRowV(name: string, detail: HTMLElement | null, control: HTMLElement): HTMLElement {
  return h("div", { class: "hub-home-row" }, h("div", { class: "hub-b-text" }, h("span", { class: "hub-b-name", text: name }), detail), control);
}
