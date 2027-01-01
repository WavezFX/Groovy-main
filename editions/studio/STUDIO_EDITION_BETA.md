# Groovy Studio Edition (Beta)

**Status:** a separate, paid edition, released as a beta. Work on the branch `studio-edition-beta`, **cut on 1 Jan 2027 from `groovy-ai-iphone`** (the newest branch, with every earlier branch merged, including the Rust UI stages 1–6), and merge the newest working branch into it regularly. Commit each item separately with "Studio beta, item N: …" as the subject. **Item 1 is built** (see "Progress" at the end).

## Owner decisions (31 Dec 2026 / 1 Jan 2027)

- **Build the Planner first** (item 1).
- **Motion designs use a fully Rust renderer:** no web view at all. Regular Groovy is dropping WebView2, so Studio never brings it back. Item 2 below is rewritten for this.
- **Services: free and local first.** Paid services (Veo, Kling, GPT Image, ElevenLabs…) only with the user's own key, and always under the monthly spending cap.
- **A Skills library:** the relevant, helpful agent skills on GitHub for creator work, in a catalogue the owner picks from and downloads himself (nothing bundled).
- **No web UI for Studio:** every Studio page and card is native, in the capsule look, like the rest of the Rust UI.

The **standard Groovy edition must not change**. It keeps the same memory, CPU and installer size. Everything Studio-only goes behind the Cargo feature `studio` (the build flag: `npm run pack:studio`, or `GROOVY_EDITION=studio` for `scripts/pack.mjs`; there is no Vite flag, because Studio has no web UI). CI builds a second set of installers named `Groovy-Studio-Beta-Windows-Setup / Portable / MSI` in its own `studio` job.

> **Naming.** Groovy already has a **Coding Studio** window (`src/studio/`, `studio.rs`). Leave it alone. This edition's code is the **Creator Studio** (`src-tauri/src/creator/`), so the two are never mixed up.

## What it is

You tell Groovy what to make, for example "make me a 20-second motion intro for my channel", "make a thumbnail" or "post this to YouTube". His **planner** instantly decides how to make it: free and local, a free cloud tier, or a paid service such as Claude, Veo or Kling. He shows you the plan and its cost, makes the content, and only posts with your yes.

---

## Item 1: The Planner, Groovy's instant brain

This is the heart of the edition. It is **not** an AI call: it's a deterministic scorer in Rust (`creator/planner.rs`) that answers in under 10 ms, so choosing a resource never costs anything.

### 1a. Understanding the request

- Turn the request into a **Job** using local rules (keywords, plus what's attached or selected):
  - `motion` (animated text, intros, lyric videos, explainers);
  - `image` (pictures, thumbnails);
  - `video_clip` (AI-filmed footage);
  - `voiceover`;
  - `edit` (cut, caption or resize an existing video);
  - `post` (publish).
- Pull out the details: length, aspect ratio (16:9 / 9:16 / 1:1), style words and the target platform.
- **Only if the rules can't tell** does it ask the active brain one short classification question, using the existing `Brain` interface and the cheapest available model. The plan says when this happened.

### 1b. The resource catalogue

Each resource that can do a job is a small manifest: `creator/resources/*.json`, built in, plus user and plugin ones. Fields:

- `id`, `name`, `jobs` (the jobs it can do);
- `runs`: local or cloud;
- `cost`: per image, per second of video or per 1k tokens, in GBP;
- `free_quota` (per day or month, if any);
- `quality` (1–5 per job), `speed` (seconds per unit);
- `needs`: an API key, a GPU with N GB of VRAM, or an installed tool;
- `licence_ok`: true only if Groovy may use it in a paid product;
- `max_length`, `aspect_ratios`.

The planner skips any resource that isn't available right now: missing key, missing hardware, quota used up, or offline.

### 1c. Choosing

- The user picks a **mode** in Creator settings and can override it per request ("do this one properly"):
  - **Free only:** £0. Local tools and free tiers only.
  - **Balanced (default):** the cheapest option that meets the job's quality bar (motion 3, thumbnail 3, video clip 4).
  - **Best:** the highest quality, within the budget cap.
- **Score:** `quality_weight × quality − cost_weight × estimated_cost − speed_weight × estimated_time`. The weights come from the mode.
- **Plan card.** Before anything runs, a native sheet under the pill (the capsule look, like the reminders and approvals) shows the plan, for example "Motion intro · Claude writes it, made on your PC · about £0.04 · 1 min", with **Go**, **Cheaper** and **Better** buttons. Cheaper and Better jump to the next resource in the ranking.
- **Spending limits:**
  - Runs **under £0.10** (configurable, default £0.10) start straight away in Balanced and Free modes.
  - Anything above that always asks first.
  - There's a **monthly cap** (default £5) that the planner never goes over.
  - Spending is recorded locally with each provider's reported cost, where available.
- **Limit-based switching stays.** If a resource hits its quota or limit mid-job, the planner moves to the next-ranked one and tells you. This follows the same rule as `brain_ai.rs`.
- **Learning.** When a result is kept, redone or deleted, that resource's quality score for that job is nudged up or down (stored locally, with a small step). Groovy gets better at choosing for *you* over time.

### 1d. The text brains

When a job needs writing (motion code, scripts, titles), the planner asks for a *model choice per job* through the existing `Brain` interface. It doesn't pick a provider itself. Claude, Gemini's free tier, OpenAI-compatible APIs and Ollama/LM Studio all appear as resources, in the usual order: cloud and subscription first, local last. When the owner's **router plugin** arrives, it plugs in here and decides the model, and the planner keeps deciding everything else. **Don't remove anything** from the existing brain switching.

---

## Item 2: Motion designs, made by Groovy's own Rust renderer

This is the main Studio feature. It's fully in-house, cheap and legally clean. **Owner's decision (31 Dec): fully Rust, no web view.**

- **Making it.** The chosen brain (through the `Brain` interface) writes the animation as a **scene file**: JSON that names layers (text, shapes, images, the user's footage), keyframes, easing and effects from the Groovy motion kit. It never writes HTML or JavaScript, so nothing needs a browser to play it.
  - **The motion kit, in Rust:** a timeline (layers, keyframes, nesting), easing curves, text effects (typewriter, kinetic words, per-letter springs, masks), shape presets, transitions and the templates below. Written from scratch in this repo, with no copied animation code.
  - Don't use Remotion. It needs a company licence for paid products.
- **Drawing it.** The same renderer draws the preview and the export:
  - **Direct2D + DirectWrite** on Windows (the GPU, and the same text stack as the native UI), or
  - **tiny-skia** (pure Rust, CPU) where there is no GPU, on Linux, and in headless CI.
  - The planner's motion resource (`creator/resources/groovy-motion.json`, `engine`) points at this renderer.
- **Preview.** It plays in a native Creator window, with a scrubber and an "ask for a change" box, where each change is a new version. Frames are drawn only while it plays or scrubs.
- **Export.** Frames are rendered one by one and piped raw into **ffmpeg** (downloaded on first use, LGPL build) for MP4 or WebM, with optional transparent WebM and a GIF.
- **Sizes:** 16:9, 9:16 and 1:1.
- **Audio:** an optional Kokoro voiceover (already in Groovy) and music from a file you supply.
- **Templates:** intro, outro, lower third, lyric video, countdown, quote card and explainer.
- **Memory.** The Creator window is created only when it's opened and destroyed when it's closed, following round 3 item 9. An export runs in a short-lived helper process (the renderer and ffmpeg) that exits when it's done.

## Item 3: Images and video clips

- **Free resources:**
  - **Local, optional, only offered if the hardware fits:** a ComfyUI install that the user points Groovy at. Groovy talks to it over its HTTP API as a separate program and never bundles it. Built-in workflows cover FLUX.1 [schnell] (Apache-2.0) for images and LTX-Video or Wan for short clips. The planner checks VRAM first and won't offer them on a laptop without a suitable GPU.
  - **Free cloud tiers** where a provider offers one. Check the current terms at build time, and only add a resource as `licence_ok` if commercial use is allowed.
- **Paid resources (BYOK, the user's own key):** Veo, Kling, Flux Pro, GPT Image and similar, plus **Open Higgsfield-style aggregators** as an *external* plugin.
  - Open Higgsfield has no licence file, so **don't copy its code**. Talk only to the services it calls, or to a running instance of it, over HTTP.
- **Thumbnails** are made with the motion kit (text and shapes, free) or with an image model plus a text overlay.

## Item 3b: Editing with ArtCraft and free tools (photo, video, motion, design)

The owner has **ArtCraft** installed: Brandon Thomas's open-source suite of Adobe replacements (getartcraft.com, github.com/storytold), for Windows, macOS and Linux. It includes:

| ArtCraft app | Replaces |
|---|---|
| PhotoCraft | Photoshop |
| LightCraft | Lightroom |
| VectorCraft | Illustrator |
| FilmCraft | Premiere Pro |
| EffectCraft | After Effects |
| DesignCraft | InDesign |
| PdfCraft | Acrobat |

Groovy Studio should be able to edit as well as generate, using ArtCraft and other free tools as **resources in the Planner** (item 1). Every one is opt-in and detected automatically.

- **Licence first:** ArtCraft calls itself open source, but check each repository's licence before relying on it. Never copy ArtCraft code into Groovy; talk to it as a separate program, the same rule as Open Higgsfield.
- **Detection:** find installed ArtCraft apps (install paths, Start-menu entries, registry App Paths) and show them in Creator settings as "ArtCraft: PhotoCraft ✓, FilmCraft ✓ …". Check whether each app has a **command line, an automation/scripting interface, a plugin API or an open project format**, and record what each one supports in `STATUS.md`.
- **Three levels of integration, best available first:**
  1. **Automate it** (if ArtCraft has a CLI, scripting or plugins): Groovy runs the edit inside ArtCraft, for example "PhotoCraft: remove the background, export PNG" or "FilmCraft: cut to 30 s, add captions, export 9:16".
  2. **Hand off a ready project:** Groovy prepares the files ArtCraft opens (layered images, an edit list or project file, SVG, a PDF) and opens them in the right ArtCraft app, so the user finishes the edit by hand.
  3. **Groovy does it itself:** quick edits that need no app. Use **ffmpeg** for trim, cut, join, resize to 9:16 / 1:1 / 16:9, captions from Groovy's own speech-to-text, loudness normalising, colour LUTs and speed changes. Use an image library (the Rust `image` crate, or libvips) for crop, resize, background removal with a small open model, and basic colour or light adjustments, like Lightroom's quick controls.
- **Voice and island flow:** "Groovy, cut this video to 30 seconds and add subtitles" → the Planner picks level 3 (free, local), shows the plan card, does it, and offers "Open in FilmCraft" to fine-tune.
  - Photos: "edit this photo like Lightroom: warmer and brighter" → level 3, or LightCraft for more.
  - Motion: Groovy's own motion kit (item 2) first, or EffectCraft if it can be automated.
- **Generation resources:**
  - **Open Higgsfield / "Open Generative AI"**: as an external plugin, as in item 3.
  - **Any other free or open-source generator the owner names:** each is added as a resource manifest after a licence and terms check (commercial use allowed?).
  - Only tools the user has installed or connected are offered.
- **Planner integration:** each ArtCraft app and local tool is a resource with `cost: 0`, a quality score per job and its speed. In Free mode the Planner prefers them; in Best mode it may still pick a paid generator for footage and then hand off to ArtCraft for the edit.
- **Memory:** ArtCraft runs as its own program, so Groovy's 300 MB budget is unaffected. ffmpeg and image work run as short-lived helper processes.
- **Tests:** detection with fake install paths; level 3 edits produce correct outputs (duration, size, captions burned in); a handoff opens the right app with the right file; the Planner prefers free local resources in Free mode.

## Item 4: Posting, starting with YouTube

- **Accounts.** In Creator settings, sign in with OAuth 2.0 using the platform's own sign-in page in the default browser (DuckDuckGo, as in round 4). Tokens are stored in Windows Credential Manager, never in settings.
- **YouTube first:** `youtube.upload` scope, resumable upload, then title, description, tags, thumbnail, privacy and schedule time.
  - Until SSD's Google Cloud project passes the YouTube API audit, uploads can only be **private**. Show "Uploaded as private: make it public in YouTube Studio" and link to the video.
  - The owner will apply for the audit before the paid launch.
- **The flow:** "Groovy, post this to YouTube" → he drafts the title, description and tags with the planner's text brain → a preview card on the island → **Post** only after the user taps yes. Nothing is ever posted without that tap, the same rule as round 4's permissions.
- **Later:** TikTok (Content Posting API, needs app review), Instagram (Business or Creator accounts, Graph API) and X (paid API). Each one is its own resource manifest and its own item when it's added.

## Item 5: The paid tier

- **Licence check.** A licence key is a signed file: an Ed25519 signature over email, edition, expiry and a beta flag. It's verified **offline** against a public key built into the app.
  - No account server is needed.
  - Without a valid key, the Studio features are hidden and the standard edition works as normal.
- **Selling.** Use a merchant-of-record shop that handles UK VAT and issues the keys, for example Lemon Squeezy or Paddle. The owner picks one. Add a "Get Studio" button that opens the shop page.
- **Beta.** Keys are flagged `beta`. Show "Studio Beta" in the island's quick settings, with a feedback button that opens a pre-filled GitHub issue or email.
- **Generation costs belong to the user.** Groovy never resells API calls in the beta: users bring their own keys or use free resources. Groovy credits may come later.

> **Licence note for the owner (not a code task).** Groovy is published under **GPL-2.0**, and Coucou's code inside it is MIT. You can charge for GPL software, but anyone who receives a GPL program can share its source. Two common ways to handle this:
> 1. SSD owns the Studio code, so it can be released under a **different licence** as a separate add-on program that talks to Groovy over IPC.
> 2. Sell the **builds, updates and support** while the code stays GPL.
>
> Decide before the paid launch, and get proper legal advice. Until then, keep Studio code in `editions/studio` and `src/creator`, with its own licence header left as `TBD`.

## Item 6: Tests and checks

- **Planner unit tests:**
  - mode × job → expected resource, using fixture catalogues;
  - quota exhaustion moves to the next resource;
  - the budget cap is never exceeded;
  - learning nudges are bounded;
  - ambiguous requests go to a brain call; clear ones don't.
- **Motion export:** a 3-second template renders to MP4 in CI (headless, with tiny-skia) and the frame count is checked.
- **YouTube:** a mocked upload, private by default, posting only after confirmation (also tested in the UI).
- **Licence checks:** valid, expired, wrong signature, and the standard edition when there's no key.
- **Memory:**
  - the standard edition's idle smoke test stays **under 300 MB**;
  - the Studio edition's idle memory with the Creator window closed is also under 300 MB;
  - while rendering it can go higher, but must drop back after the window closes.

## Item 1b: The Skills library (owner, 1 Jan 2027)

A catalogue of agent skills (SKILL.md folders, the format of Vercel's `skills` CLI that Groovy's Skills manager already uses) that help with creator work: motion design, video editing, ffmpeg, images and thumbnails, scriptwriting, captions and subtitles, YouTube and social posting, SEO and titles, audio and voiceover, design systems, brand, Obsidian and notes, research.

- **Checked before listing:** each repository's licence (it must allow use in a paid product; recorded per skill), when it was last updated, what it does, and a skim of every file in the skill's folder for piped installers (`curl … | sh`), prompt injection, exfiltration and obfuscated code. Anything that fails is **left out**, with the reason.
- **`creator/skills-catalogue.json`:** name, repository, the pinned commit, licence, last update, description, category, a `recommended` flag and what it needs. Nothing of theirs is bundled in the installer.
- **The native "Skills library" page** (Settings → Studio Beta): browse by category (or Recommended / Installed / All), each skill's licence, update date and repository; **Download** fetches its SKILL.md first and shows it with its files, scripts and the tools it lets an agent run, then **Install** adds it through the Skills manager at the pinned commit; **Download all recommended** (fetch all, then one press to install them); **Remove** (twice, with the Skills page's Undo). Installs go to `Documents\Groovy Studio` unless another project folder is picked.

## Progress

**1 Jan 2027, item 1 (the Planner) and item 1b (the Skills library): built and unit-tested** (branch `studio-edition-beta`).
- `windows/src-tauri/src/creator/`: `planner.rs` (jobs by local rules and the brain's one word only when they can't tell; manifests; availability; Free / Balanced / Best; the score; Go / Cheaper / Better; spend limits; limit-based switching; bounded learning), 15 built-in manifests in `resources/` plus the user's own in the app folder's `creator\resources\`, `store.rs` (Creator settings, the spending log, what was learned, in `%LOCALAPPDATA%\Groovy\creator\`, never in `settings.json`), `page.rs` (the two native pages), `ui.rs` (the Windows glue and the plan card), `strings.json` (every word in ten languages), `skills-catalogue.json`.
- A plan takes **0.025 ms** in a debug build (test `a_plan_takes_under_ten_milliseconds`, 600 plans); the log line `creator: planned … in … ms` reports it on Windows.
- Writing jobs go through `brain_ai::complete`, i.e. the Brain interface and its switching; brain switching is unchanged.
- Skills found: 976 SKILL.md files in 52 repositories scanned; **102 catalogued** from 32 repositories, **27 recommended**, **145 left out** (the reasons are in the catalogue's `excluded` list).
- Also `groovy --plan "<request>"` opens the Creator page with that request planned and its card shown.
- Not built yet: making anything but writing (motion is item 2; images, clips, edits and posting are items 3, 3b and 4): Go says so and the plan is kept.
