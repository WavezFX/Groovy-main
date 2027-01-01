// Groovy Studio Edition (Beta), item 1: the Planner, Groovy's instant brain
// (editions/studio/STUDIO_EDITION_BETA.md). Not an AI call: local rules turn
// a request into a Job, every resource manifest (creator/resources/*.json) is
// checked for what it needs right now (a key, a GPU with enough VRAM, a tool,
// its free quota, the network), and a deterministic score picks one in the
// user's mode (Free / Balanced / Best). Only when the rules can't tell what
// kind of thing is wanted does the caller ask the active brain one short
// question (`classify_prompt` / `from_brain`), through the existing Brain
// interface. Pure: the glue (ui.rs) reads the PC and the stores, this decides.
//
// Licence: Studio code, licence TBD (STUDIO_EDITION_BETA.md item 5).

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

// ── Jobs ──────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum JobKind {
    /// Animated text, intros, lyric videos, explainers: Groovy's own Rust renderer.
    Motion,
    /// Pictures and thumbnails.
    Image,
    /// AI-filmed footage.
    VideoClip,
    Voiceover,
    /// Cut, caption or resize an existing video.
    Edit,
    /// Publish.
    Post,
    /// Writing only: a script, titles, a description (through the Brain interface).
    Text,
}

pub const KINDS: [JobKind; 7] = [JobKind::Motion, JobKind::Image, JobKind::VideoClip, JobKind::Voiceover, JobKind::Edit, JobKind::Post, JobKind::Text];

impl JobKind {
    pub fn id(self) -> &'static str {
        match self {
            JobKind::Motion => "motion",
            JobKind::Image => "image",
            JobKind::VideoClip => "video_clip",
            JobKind::Voiceover => "voiceover",
            JobKind::Edit => "edit",
            JobKind::Post => "post",
            JobKind::Text => "text",
        }
    }

    pub fn from_id(id: &str) -> Option<JobKind> {
        KINDS.iter().copied().find(|k| k.id() == id)
    }

    /// Balanced mode's quality bar (the plan: motion 3, thumbnail 3, video clip 4).
    pub fn bar(self) -> f32 {
        match self {
            JobKind::VideoClip => 4.0,
            JobKind::Post => 1.0,
            _ => 3.0,
        }
    }

    /// How many units a job is when the request doesn't say (seconds, pictures, 1k tokens, runs).
    fn default_units(self) -> f64 {
        match self {
            JobKind::Motion => 15.0,
            JobKind::VideoClip => 5.0,
            JobKind::Voiceover => 30.0,
            JobKind::Edit => 60.0,
            JobKind::Image | JobKind::Post => 1.0,
            JobKind::Text => 2.0,
        }
    }

    /// Whether its units are seconds of the result.
    fn timed(self) -> bool {
        matches!(self, JobKind::Motion | JobKind::VideoClip | JobKind::Voiceover | JobKind::Edit)
    }

    /// Whether a brain writes part of it first (the motion scene, a post's title and description).
    pub fn written(self) -> bool {
        matches!(self, JobKind::Motion | JobKind::Post | JobKind::Text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Aspect {
    #[serde(rename = "16:9")]
    Wide,
    #[serde(rename = "9:16")]
    Tall,
    #[serde(rename = "1:1")]
    Square,
}

impl Aspect {
    pub fn label(self) -> &'static str {
        match self {
            Aspect::Wide => "16:9",
            Aspect::Tall => "9:16",
            Aspect::Square => "1:1",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub kind: JobKind,
    /// Seconds, when the request gave a length.
    pub seconds: Option<f64>,
    /// Pictures asked for (images).
    pub count: u32,
    pub aspect: Aspect,
    pub platform: Option<&'static str>,
    pub styles: Vec<&'static str>,
    /// What it is, in a few words ("motion intro", "thumbnail").
    pub what: &'static str,
    /// The brain said what kind it is (the rules couldn't tell).
    pub via_brain: bool,
    /// "do this one properly" / "as cheap as you can": the mode for this request only.
    pub mode: Option<Mode>,
}

impl Job {
    pub fn units(&self) -> f64 {
        match self.kind {
            JobKind::Image => self.count.max(1) as f64,
            k if k.timed() => self.seconds.unwrap_or(k.default_units()),
            k => k.default_units(),
        }
    }
}

/// The rules' answer: sure, or the best guess and the request for the brain.
#[derive(Clone, Debug, PartialEq)]
pub enum Parsed {
    Sure(Job),
    Unsure { guess: Option<JobKind>, job: Job },
}

/// Words that point at each kind, with their weight. Whole words (or the start of one).
const WORDS: &[(JobKind, &[(&str, u8)])] = &[
    (JobKind::Motion, &[("motion", 3), ("animated", 3), ("animation", 3), ("animate", 3), ("intro", 3), ("outro", 3), ("lyric", 3), ("explainer", 3), ("kinetic", 3), ("lower third", 3), ("countdown", 3), ("title card", 3), ("quote card", 2), ("logo reveal", 3), ("typography", 2), ("text effect", 3)]),
    (JobKind::Image, &[("thumbnail", 3), ("image", 3), ("picture", 3), ("photo", 2), ("poster", 3), ("banner", 3), ("cover", 2), ("illustration", 3), ("logo", 2), ("artwork", 3), ("wallpaper", 3), ("drawing", 3)]),
    (JobKind::VideoClip, &[("footage", 3), ("clip of", 3), ("b-roll", 3), ("broll", 3), ("filmed", 3), ("cinematic shot", 3), ("video of", 3), ("scene of", 2), ("drone shot", 3), ("veo", 3), ("kling", 3)]),
    (JobKind::Voiceover, &[("voiceover", 3), ("voice over", 3), ("voice-over", 3), ("narration", 3), ("narrate", 3), ("read this", 2), ("read it out", 3), ("say this", 2), ("audio of", 2)]),
    (JobKind::Edit, &[("cut", 2), ("trim", 3), ("subtitle", 3), ("caption", 2), ("resize", 3), ("crop", 3), ("shorten", 3), ("speed up", 3), ("slow down", 3), ("edit this", 3), ("edit my", 3), ("make it vertical", 3), ("loudness", 3), ("colour grade", 3), ("color grade", 3)]),
    (JobKind::Post, &[("post", 3), ("upload", 3), ("publish", 3), ("schedule", 2), ("share this", 2)]),
    (JobKind::Text, &[("script", 3), ("title", 2), ("titles", 3), ("description", 3), ("hashtag", 3), ("tags", 2), ("caption ideas", 3), ("write", 2), ("hook", 2), ("outline", 3), ("storyboard", 3)]),
];

const PLATFORMS: &[(&str, &str)] = &[("youtube shorts", "youtube"), ("youtube", "youtube"), ("yt", "youtube"), ("tiktok", "tiktok"), ("tik tok", "tiktok"), ("instagram", "instagram"), ("reel", "instagram"), ("insta", "instagram"), ("twitter", "x"), ("x.com", "x")];

const STYLES: &[&str] = &["cinematic", "minimal", "neon", "retro", "playful", "bold", "kinetic", "glitch", "anime", "dark", "clean", "vox", "3d", "vintage", "pastel", "grunge", "corporate", "cute", "epic", "lo-fi", "halftone"];

const VIDEO_FILES: &[&str] = &[".mp4", ".mov", ".mkv", ".webm", ".avi", ".m4v"];

/// `word` in `text` at a word's start (so "cut" isn't found in "execute", but "captions" has "caption").
fn has_word(text: &str, word: &str) -> bool {
    let mut from = 0;
    while let Some(i) = text[from..].find(word) {
        let at = from + i;
        let before_ok = at == 0 || !text[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric());
        if before_ok {
            return true;
        }
        from = at + word.len();
    }
    false
}

/// The length asked for: "20-second", "20 s", "1.5 minutes", "a 30sec reel".
pub fn seconds_in(text: &str) -> Option<f64> {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) {
            let start = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            let n: f64 = text[start..i].trim_end_matches('.').parse().ok()?;
            let rest = text[i..].trim_start_matches([' ', '-']);
            let unit: String = rest.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
            let s = match unit.as_str() {
                "s" | "sec" | "secs" | "second" | "seconds" => Some(n),
                "m" | "min" | "mins" | "minute" | "minutes" => Some(n * 60.0),
                _ => None,
            };
            if let Some(s) = s.filter(|s| *s > 0.0 && *s <= 3600.0) {
                return Some(s);
            }
        } else {
            i += 1;
        }
    }
    None
}

fn aspect_in(text: &str, platform: Option<&str>, kind: JobKind) -> Aspect {
    if text.contains("9:16") || ["vertical", "portrait", "shorts", "short", "reel", "story", "stories"].iter().any(|w| has_word(text, w)) {
        return Aspect::Tall;
    }
    if text.contains("1:1") || has_word(text, "square") {
        return Aspect::Square;
    }
    if text.contains("16:9") || has_word(text, "widescreen") || has_word(text, "landscape") {
        return Aspect::Wide;
    }
    match platform {
        Some("tiktok") => Aspect::Tall,
        Some("instagram") if kind != JobKind::Image => Aspect::Tall,
        Some("instagram") => Aspect::Square,
        _ => Aspect::Wide,
    }
}

fn what_of(kind: JobKind, text: &str) -> &'static str {
    let pick = |pairs: &[(&str, &'static str)], fallback: &'static str| pairs.iter().find(|(w, _)| has_word(text, w)).map(|(_, l)| *l).unwrap_or(fallback);
    match kind {
        JobKind::Motion => pick(&[("intro", "Motion intro"), ("outro", "Motion outro"), ("lyric", "Lyric video"), ("explainer", "Explainer"), ("lower third", "Lower third"), ("countdown", "Countdown"), ("quote", "Quote card"), ("logo", "Logo reveal")], "Motion design"),
        JobKind::Image => pick(&[("thumbnail", "Thumbnail"), ("poster", "Poster"), ("banner", "Banner"), ("logo", "Logo"), ("cover", "Cover")], "Picture"),
        JobKind::VideoClip => "Video clip",
        JobKind::Voiceover => "Voiceover",
        JobKind::Edit => pick(&[("subtitle", "Subtitles"), ("caption", "Captions"), ("resize", "Resize"), ("vertical", "Resize"), ("trim", "Trim")], "Video edit"),
        JobKind::Post => "Post",
        JobKind::Text => pick(&[("script", "Script"), ("title", "Titles"), ("description", "Description"), ("hashtag", "Hashtags")], "Writing"),
    }
}

fn mode_in(text: &str) -> Option<Mode> {
    if ["properly", "best quality", "highest quality", "the best", "no expense"].iter().any(|w| text.contains(w)) {
        Some(Mode::Best)
    } else if ["for free", "free only", "no cost", "cheap as", "cheapest", "don't spend", "dont spend"].iter().any(|w| text.contains(w)) {
        Some(Mode::Free)
    } else {
        None
    }
}

fn job_of(kind: JobKind, text: &str, platform: Option<&'static str>, via_brain: bool) -> Job {
    let count = if kind == JobKind::Image {
        ["two", "three", "four", "2", "3", "4"].iter().position(|w| has_word(text, w)).map(|i| (i % 3) as u32 + 2).unwrap_or(1)
    } else {
        1
    };
    Job {
        kind,
        seconds: seconds_in(text),
        count,
        aspect: aspect_in(text, platform, kind),
        platform,
        styles: STYLES.iter().copied().filter(|s| has_word(text, s)).collect(),
        what: what_of(kind, text),
        via_brain,
        mode: mode_in(text),
    }
}

/// The request as a Job, by local rules only. `attached`: the names of the files attached or selected.
pub fn parse(request: &str, attached: &[String]) -> Parsed {
    let text = request.to_lowercase();
    let platform = PLATFORMS.iter().find(|(w, _)| has_word(&text, w)).map(|(_, p)| *p);
    // What is asked for comes before « for »; after it is what it is for ("a thumbnail for my motion intro").
    let main = text.split(" for ").next().filter(|m| !m.trim().is_empty()).unwrap_or(&text);
    let mut score: HashMap<JobKind, u32> = HashMap::new();
    for (kind, words) in WORDS {
        for (w, weight) in words.iter() {
            if has_word(main, w) {
                *score.entry(*kind).or_default() += *weight as u32;
            }
        }
    }
    let video_attached = attached.iter().any(|a| {
        let a = a.to_lowercase();
        VIDEO_FILES.iter().any(|e| a.ends_with(e))
    });
    if video_attached {
        // A video to work on: an edit, unless it is to be posted.
        *score.entry(JobKind::Edit).or_default() += 3;
        score.remove(&JobKind::VideoClip);
        score.remove(&JobKind::Motion);
    }
    // "post this video to YouTube": posting wins over the video it names.
    if score.get(&JobKind::Post).copied().unwrap_or(0) >= 3 && (platform.is_some() || video_attached) {
        *score.entry(JobKind::Post).or_default() += 3;
    }
    // A thumbnail is a picture even when it is "for my motion intro".
    if has_word(&text, "thumbnail") {
        *score.entry(JobKind::Image).or_default() += 2;
    }
    // "write a script for my intro" is writing.
    if has_word(&text, "write") || has_word(&text, "script") {
        *score.entry(JobKind::Text).or_default() += 1;
    }
    let mut ranked: Vec<(JobKind, u32)> = score.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    match ranked.as_slice() {
        [(k, s), rest @ ..] if *s >= 3 && rest.first().is_none_or(|(_, s2)| s - s2 >= 2) => Parsed::Sure(job_of(*k, &text, platform, false)),
        [(k, _), ..] => Parsed::Unsure { guess: Some(*k), job: job_of(*k, &text, platform, false) },
        [] => Parsed::Unsure { guess: None, job: job_of(JobKind::Text, &text, platform, false) },
    }
}

/// The one short question for the brain, when the rules can't tell (its answer: one word).
pub fn classify_prompt(request: &str) -> (String, String) {
    let system = "You sort requests for a creator app. Answer with exactly one word from this list and nothing else: motion, image, video_clip, voiceover, edit, post, text.".to_string();
    let user = format!("Request: {}", request.chars().take(400).collect::<String>());
    (system, user)
}

/// The brain's one word back as a Job (None: not one of the words).
pub fn from_brain(request: &str, answer: &str, attached: &[String]) -> Option<Job> {
    let word = answer.trim().trim_matches(|c: char| !c.is_ascii_alphabetic() && c != '_').to_ascii_lowercase();
    let kind = JobKind::from_id(&word).or_else(|| KINDS.iter().copied().find(|k| word.starts_with(k.id())))?;
    let text = request.to_lowercase();
    let platform = PLATFORMS.iter().find(|(w, _)| has_word(&text, w)).map(|(_, p)| *p);
    let _ = attached;
    Some(job_of(kind, &text, platform, true))
}

// ── Resources ─────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Runs {
    Local,
    Cloud,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    Day,
    Month,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quota {
    /// Units free each period (seconds, pictures, 1k tokens, runs: as the job counts them).
    pub units: f64,
    pub per: Period,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Needs {
    /// A secret's id in Groovy's keystore (the user's own key).
    pub key: Option<String>,
    /// A GPU with at least this much dedicated memory.
    pub vram_gb: Option<f32>,
    /// A program or model Groovy finds on this PC ("ffmpeg", "comfyui", "kokoro").
    pub tool: Option<String>,
    /// A brain to write with (the Brain interface; any brain the user set up).
    pub brain: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Resource {
    pub id: String,
    pub name: String,
    pub jobs: Vec<JobKind>,
    pub runs: Runs,
    /// GBP per unit of the job (a picture, a second of video or audio, 1k tokens, a run).
    pub cost: f64,
    #[serde(default)]
    pub free_quota: Option<Quota>,
    /// 1–5 for each job it can do.
    pub quality: HashMap<JobKind, f32>,
    /// Seconds of work per unit.
    pub speed: f64,
    #[serde(default)]
    pub needs: Needs,
    /// True only if Groovy may use it in a paid product.
    pub licence_ok: bool,
    /// Longest result in seconds (timed jobs).
    #[serde(default)]
    pub max_length: Option<f64>,
    #[serde(default)]
    pub aspect_ratios: Vec<Aspect>,
    /// What makes it, for the plan's words ("Groovy's Rust renderer").
    #[serde(default)]
    pub made_by: Option<String>,
    /// Where the engine behind it is described (motion: the Rust renderer plan).
    #[serde(default)]
    pub engine: Option<String>,
    /// Where the price and the free quota come from, and when they were checked.
    #[serde(default)]
    pub note: Option<String>,
}

/// What this PC has right now (the glue reads it; tests make it up).
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub keys: HashSet<String>,
    pub vram_gb: f32,
    pub tools: HashSet<String>,
    pub online: bool,
    pub brain: bool,
    /// Units used this period, by resource id.
    pub used: HashMap<String, f64>,
    /// Ran into a limit in this session (limit-based switching): skipped until the next period.
    pub limited: HashSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Missing {
    Key(String),
    Vram(u32),
    Tool(String),
    Brain,
    Offline,
    Quota,
    Licence,
}

/// Whether `r` can run now, and if not, the first thing it lacks.
pub fn check(r: &Resource, env: &Env) -> Result<(), Missing> {
    if !r.licence_ok {
        return Err(Missing::Licence);
    }
    if r.runs == Runs::Cloud && !env.online {
        return Err(Missing::Offline);
    }
    if let Some(k) = &r.needs.key {
        if !env.keys.contains(k) {
            return Err(Missing::Key(k.clone()));
        }
    }
    if let Some(v) = r.needs.vram_gb {
        if env.vram_gb + 0.05 < v {
            return Err(Missing::Vram(v.ceil() as u32));
        }
    }
    if let Some(t) = &r.needs.tool {
        if !env.tools.contains(t) {
            return Err(Missing::Tool(t.clone()));
        }
    }
    if r.needs.brain && !env.brain {
        return Err(Missing::Brain);
    }
    if env.limited.contains(&r.id) {
        return Err(Missing::Quota);
    }
    // A free-only resource (cost 0 with a quota) whose quota is used up.
    if let Some(q) = &r.free_quota {
        if r.cost == 0.0 && env.used.get(&r.id).copied().unwrap_or(0.0) >= q.units {
            return Err(Missing::Quota);
        }
    }
    Ok(())
}

// ── Choosing ──────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// £0: local tools and free tiers only.
    Free,
    /// The cheapest option that meets the job's quality bar.
    #[default]
    Balanced,
    /// The highest quality within the budget cap.
    Best,
}

impl Mode {
    pub fn id(self) -> &'static str {
        match self {
            Mode::Free => "free",
            Mode::Balanced => "balanced",
            Mode::Best => "best",
        }
    }

    pub fn from_id(id: &str) -> Mode {
        match id {
            "free" => Mode::Free,
            "best" => Mode::Best,
            _ => Mode::Balanced,
        }
    }

    /// quality weight, cost weight (per £), speed weight (per second).
    pub fn weights(self) -> (f64, f64, f64) {
        match self {
            Mode::Free => (1.0, 1000.0, 0.004),
            Mode::Balanced => (1.0, 8.0, 0.002),
            Mode::Best => (3.0, 0.5, 0.0005),
        }
    }
}

/// The spending limits (Creator settings).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limits {
    /// Runs under this start straight away in Free and Balanced.
    pub auto_under: f64,
    /// Never spent past this in a month.
    pub monthly_cap: f64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { auto_under: 0.10, monthly_cap: 5.0 }
    }
}

/// One way to make the job, with what it would cost and take.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub runs: Runs,
    pub quality: f32,
    /// GBP, after the free quota left.
    pub cost: f64,
    pub seconds: f64,
    pub score: f64,
    pub made_by: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    /// Starts straight away (under the auto limit, or free).
    Auto,
    /// Asks first.
    Ask,
    /// Would pass the month's cap: never run.
    OverCap,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub job: Job,
    pub mode: Mode,
    /// Every option that can run now and fits the month's cap, best first for the mode.
    pub ranked: Vec<Choice>,
    /// The one on the card (an index into `ranked`).
    pub at: usize,
    /// Who writes the words first (the Brain interface), when the job needs it: the brain's name.
    pub writer: Option<String>,
    /// What writing adds to the cost (an estimate; subscriptions and local brains are £0).
    pub writer_cost: f64,
    /// What couldn't run and why (for the Resources card).
    pub skipped: Vec<(String, Missing)>,
}

impl Plan {
    pub fn pick(&self) -> Option<&Choice> {
        self.ranked.get(self.at)
    }

    pub fn total(&self) -> f64 {
        self.pick().map_or(0.0, |c| c.cost) + self.writer_cost
    }

    pub fn minutes(&self) -> f64 {
        self.pick().map_or(0.0, |c| c.seconds) / 60.0
    }

    /// Start at once, ask first, or not at all (spending limits). `spent`: this month so far.
    pub fn go(&self, limits: &Limits, spent: f64) -> Go {
        let t = self.total();
        if t > 0.0 && spent + t > limits.monthly_cap + 1e-9 {
            Go::OverCap
        } else if t <= 0.0 || (self.mode != Mode::Best && t < limits.auto_under) {
            Go::Auto
        } else {
            Go::Ask
        }
    }

    /// Cheaper: the best-scored option that costs less (or the same and is quicker).
    pub fn cheaper(&self) -> Option<usize> {
        let now = self.pick()?;
        self.ranked.iter().enumerate().filter(|(i, c)| *i != self.at && (c.cost < now.cost - 1e-9 || (c.cost <= now.cost + 1e-9 && c.seconds < now.seconds && c.quality < now.quality))).max_by(|a, b| a.1.score.total_cmp(&b.1.score)).map(|(i, _)| i)
    }

    /// Better: the cheapest option of higher quality.
    pub fn better(&self) -> Option<usize> {
        let now = self.pick()?;
        self.ranked.iter().enumerate().filter(|(_, c)| c.quality > now.quality + 1e-6).min_by(|a, b| a.1.cost.total_cmp(&b.1.cost).then(b.1.quality.total_cmp(&a.1.quality))).map(|(i, _)| i)
    }
}

/// What a resource's quality is for `kind` after the local learning (bounded to 1..5).
pub fn quality_of(r: &Resource, kind: JobKind, learned: &HashMap<String, f32>) -> Option<f32> {
    let base = *r.quality.get(&kind)?;
    let nudge = learned.get(&learn_key(&r.id, kind)).copied().unwrap_or(0.0);
    Some((base + nudge).clamp(1.0, 5.0))
}

pub fn learn_key(id: &str, kind: JobKind) -> String {
    format!("{id}:{}", kind.id())
}

/// GBP for `units` of `r`, after what is left of its free quota.
pub fn cost_of(r: &Resource, units: f64, env: &Env) -> f64 {
    let free_left = r.free_quota.as_ref().map_or(0.0, |q| (q.units - env.used.get(&r.id).copied().unwrap_or(0.0)).max(0.0));
    let paid = (units - free_left).max(0.0);
    (paid * r.cost * 10_000.0).round() / 10_000.0
}

/// Everything that goes into a plan besides the job.
pub struct Ask<'a> {
    pub mode: Mode,
    pub limits: Limits,
    /// Spent so far this month (the local spending log).
    pub spent: f64,
    pub env: &'a Env,
    pub learned: &'a HashMap<String, f32>,
    /// The brain that would write, by name (None: no brain set up), and its cost per 1k tokens.
    pub writer: Option<(String, f64)>,
}

/// The plan for `job` from `resources`. Deterministic; no I/O.
pub fn plan(job: Job, resources: &[Resource], ask: &Ask) -> Plan {
    let mode = job.mode.unwrap_or(ask.mode);
    let (qw, cw, sw) = mode.weights();
    let units = job.units();
    let writer = if job.kind.written() && job.kind != JobKind::Text { ask.writer.clone() } else { None };
    // About 2k tokens to write a scene or a post's words (an estimate; £0 for subscriptions and local brains).
    let writer_cost = writer.as_ref().map_or(0.0, |(_, per_k)| (2.0 * per_k * 10_000.0).round() / 10_000.0);
    let room = (ask.limits.monthly_cap - ask.spent - writer_cost).max(0.0);
    let mut ranked = Vec::new();
    let mut skipped = Vec::new();
    for r in resources.iter().filter(|r| r.jobs.contains(&job.kind)) {
        if let Err(m) = check(r, ask.env) {
            skipped.push((r.id.clone(), m));
            continue;
        }
        if job.kind.timed() && r.max_length.is_some_and(|m| units > m + 1e-9) {
            continue;
        }
        if !r.aspect_ratios.is_empty() && matches!(job.kind, JobKind::Motion | JobKind::Image | JobKind::VideoClip) && !r.aspect_ratios.contains(&job.aspect) {
            continue;
        }
        let Some(quality) = quality_of(r, job.kind, ask.learned) else { continue };
        // Writing itself: what the brain the Brain interface would ask costs.
        let cost = if r.id == "brain" { ask.writer.as_ref().map_or(0.0, |(_, per_k)| (units * per_k * 10_000.0).round() / 10_000.0) } else { cost_of(r, units, ask.env) };
        if mode == Mode::Free && cost > 0.0 {
            continue;
        }
        // The monthly cap is never passed.
        if cost > room + 1e-9 {
            continue;
        }
        let seconds = units * r.speed;
        let score = qw * quality as f64 - cw * cost - sw * seconds;
        ranked.push(Choice { id: r.id.clone(), name: r.name.clone(), runs: r.runs, quality, cost, seconds, score, made_by: r.made_by.clone() });
    }
    match mode {
        // Balanced: the cheapest that meets the bar first, then the rest by score.
        Mode::Balanced => {
            let bar = job.kind.bar();
            ranked.sort_by(|a, b| {
                let (ma, mb) = (a.quality >= bar, b.quality >= bar);
                // Of two that cost the same, this PC first (it keeps the free quotas for later).
                mb.cmp(&ma).then_with(|| if ma && mb { a.cost.total_cmp(&b.cost).then(local_first(a, b)).then(b.score.total_cmp(&a.score)) } else { b.score.total_cmp(&a.score) }).then(a.id.cmp(&b.id))
            });
        }
        // Best: the highest quality, then the cheaper of two equals.
        Mode::Best => ranked.sort_by(|a, b| b.quality.total_cmp(&a.quality).then(a.cost.total_cmp(&b.cost)).then(a.seconds.total_cmp(&b.seconds)).then(a.id.cmp(&b.id))),
        Mode::Free => ranked.sort_by(|a, b| local_first(a, b).then(b.score.total_cmp(&a.score)).then(a.id.cmp(&b.id))),
    }
    Plan { job, mode, ranked, at: 0, writer: writer.map(|(n, _)| n), writer_cost, skipped }
}

fn local_first(a: &Choice, b: &Choice) -> std::cmp::Ordering {
    (a.runs == Runs::Cloud).cmp(&(b.runs == Runs::Cloud))
}

/// Limit-based switching (the same rule as brain_ai.rs): `failed` hit its quota or limit
/// mid-job; it is skipped for the rest of the period and the next-ranked option takes over.
/// None: nothing else can do it.
pub fn switch_after(plan: &Plan, failed: &str, env: &mut Env) -> Option<usize> {
    env.limited.insert(failed.to_string());
    plan.ranked.iter().enumerate().find(|(i, c)| *i != plan.at && c.id != failed && !env.limited.contains(&c.id)).map(|(i, _)| i)
}

// ── Learning ──────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Keep,
    Redo,
    Delete,
}

/// One small step per result, bounded: a resource never drifts more than one point from its manifest.
pub const STEP: f32 = 0.1;
pub const MAX_NUDGE: f32 = 1.0;

pub fn learn(learned: &mut HashMap<String, f32>, id: &str, kind: JobKind, outcome: Outcome) -> f32 {
    let step = match outcome {
        Outcome::Keep => STEP,
        Outcome::Redo => -STEP,
        Outcome::Delete => -2.0 * STEP,
    };
    let v = learned.entry(learn_key(id, kind)).or_insert(0.0);
    *v = (*v + step).clamp(-MAX_NUDGE, MAX_NUDGE);
    (*v * 100.0).round() / 100.0
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn builtin() -> Vec<Resource> {
        super::super::resources().to_vec()
    }

    pub fn env_all() -> Env {
        Env {
            keys: ["google-api-key", "openai-api-key", "kling-api-key", "elevenlabs-api-key", "youtube-account"].iter().map(|s| s.to_string()).collect(),
            vram_gb: 16.0,
            tools: ["ffmpeg", "comfyui", "kokoro", "windows-voice", "groovy-motion", "filmcraft"].iter().map(|s| s.to_string()).collect(),
            online: true,
            brain: true,
            ..Default::default()
        }
    }

    pub fn env_laptop() -> Env {
        Env { vram_gb: 0.0, tools: ["ffmpeg", "windows-voice", "groovy-motion"].iter().map(|s| s.to_string()).collect(), online: true, brain: true, ..Default::default() }
    }

    fn ask<'a>(mode: Mode, env: &'a Env, learned: &'a HashMap<String, f32>) -> Ask<'a> {
        Ask { mode, limits: Limits::default(), spent: 0.0, env, learned, writer: Some(("Claude".into(), 0.004)) }
    }

    fn sure(text: &str) -> Job {
        match parse(text, &[]) {
            Parsed::Sure(j) => j,
            other => panic!("{text}: {other:?}"),
        }
    }

    #[test]
    fn clear_requests_are_understood_by_the_rules_alone() {
        let j = sure("make me a 20-second motion intro for my channel");
        assert_eq!((j.kind, j.seconds, j.what, j.via_brain), (JobKind::Motion, Some(20.0), "Motion intro", false));
        assert_eq!(sure("make a thumbnail for my YouTube video").kind, JobKind::Image);
        assert_eq!(sure("make a thumbnail for my motion intro").kind, JobKind::Image);
        assert_eq!(sure("post this to YouTube").kind, JobKind::Post);
        assert_eq!(sure("add a voiceover narration to it").kind, JobKind::Voiceover);
        assert_eq!(sure("write a script for a 60 second short about frogs").kind, JobKind::Text);
        let clip = sure("a cinematic shot of a rainy Tokyo street, b-roll");
        assert_eq!(clip.kind, JobKind::VideoClip);
        assert_eq!(clip.styles, vec!["cinematic"]);
        let edit = match parse("trim it to 30 seconds and add subtitles", &["holiday.MP4".into()]) {
            Parsed::Sure(j) => j,
            p => panic!("{p:?}"),
        };
        assert_eq!((edit.kind, edit.seconds, edit.what), (JobKind::Edit, Some(30.0), "Subtitles"));
    }

    #[test]
    fn details_come_out_of_the_words() {
        let j = sure("a 9:16 lyric video, neon and retro, 1.5 minutes");
        assert_eq!((j.aspect, j.seconds), (Aspect::Tall, Some(90.0)));
        assert_eq!(j.styles, vec!["neon", "retro"]);
        assert_eq!(sure("animated intro for tiktok").aspect, Aspect::Tall);
        assert_eq!(sure("square poster for instagram").aspect, Aspect::Square);
        assert_eq!(sure("make a 10s intro").seconds, Some(10.0));
        assert_eq!(sure("make three thumbnails").count, 3);
        assert_eq!(sure("make a motion intro, do this one properly").mode, Some(Mode::Best));
        assert_eq!(sure("make a thumbnail for free").mode, Some(Mode::Free));
        assert_eq!(seconds_in("version 2 of it"), None);
        assert_eq!(seconds_in("a 30sec reel"), Some(30.0));
        assert!(!has_word("execute the plan", "cut"));
        assert!(has_word("add captions", "caption"));
    }

    #[test]
    fn unclear_requests_go_to_the_brain_and_its_word_is_used() {
        for text in ["do something cool with my channel", "make it pop", "help"] {
            assert!(matches!(parse(text, &[]), Parsed::Unsure { .. }), "{text}");
        }
        // Two kinds at once, neither ahead: unsure, with a guess.
        assert!(matches!(parse("a picture with a voiceover", &[]), Parsed::Unsure { guess: Some(_), .. }));
        let (system, user) = classify_prompt("make it pop");
        assert!(system.contains("video_clip") && user.ends_with("make it pop"));
        let j = from_brain("make it pop", " Motion.\n", &[]).unwrap();
        assert!(j.via_brain && j.kind == JobKind::Motion);
        assert_eq!(from_brain("x", "video_clip", &[]).unwrap().kind, JobKind::VideoClip);
        assert!(from_brain("x", "I think you mean a picture", &[]).is_none());
    }

    #[test]
    fn every_builtin_manifest_is_whole() {
        let all = builtin();
        assert!(all.len() >= 12);
        let mut ids = HashSet::new();
        for r in &all {
            assert!(ids.insert(r.id.clone()), "{} twice", r.id);
            assert!(!r.jobs.is_empty() && r.speed > 0.0 && r.cost >= 0.0, "{}", r.id);
            for k in &r.jobs {
                let q = r.quality.get(k).copied().unwrap_or(0.0);
                assert!((1.0..=5.0).contains(&q), "{} {k:?}", r.id);
            }
            if r.runs == Runs::Cloud && r.cost > 0.0 {
                assert!(r.needs.key.is_some(), "{}: a paid service only with the user's own key", r.id);
            }
        }
        // Every job has a free way, and motion is Groovy's own Rust renderer.
        for k in KINDS {
            assert!(all.iter().any(|r| r.jobs.contains(&k) && r.cost == 0.0), "{k:?}");
        }
        let motion = all.iter().find(|r| r.id == "groovy-motion").unwrap();
        assert!(motion.engine.as_deref().unwrap().contains("Rust") && motion.runs == Runs::Local && motion.cost == 0.0);
    }

    #[test]
    fn mode_and_job_pick_the_expected_resource() {
        let (all, env, learned) = (builtin(), env_all(), HashMap::new());
        let pick = |text: &str, mode: Mode, env: &Env| plan(sure(text), &all, &ask(mode, env, &learned)).pick().map(|c| c.id.clone());
        // Motion: always Groovy's own renderer (free, local).
        for m in [Mode::Free, Mode::Balanced, Mode::Best] {
            assert_eq!(pick("make a 20 second motion intro", m, &env).as_deref(), Some("groovy-motion"), "{m:?}");
        }
        // A thumbnail: free local FLUX on a big GPU in Free and Balanced; the best model in Best.
        assert_eq!(pick("make a thumbnail", Mode::Free, &env).as_deref(), Some("comfyui-flux-schnell"));
        assert_eq!(pick("make a thumbnail", Mode::Balanced, &env).as_deref(), Some("comfyui-flux-schnell"));
        assert_eq!(pick("make a thumbnail", Mode::Best, &env).as_deref(), Some("openai-gpt-image"));
        // On a laptop with no GPU: Groovy's own thumbnail (text and shapes) in Free.
        let laptop = env_laptop();
        assert_eq!(pick("make a thumbnail", Mode::Free, &laptop).as_deref(), Some("groovy-thumbnail"));
        // A video clip: only local LTX is free; Balanced's bar (4) wants a paid clip with a key.
        assert_eq!(pick("b-roll of a forest, 5 seconds", Mode::Free, &env).as_deref(), Some("comfyui-ltx-video"));
        assert_eq!(pick("b-roll of a forest, 5 seconds", Mode::Balanced, &env).as_deref(), Some("kling"));
        assert_eq!(pick("b-roll of a forest, 5 seconds", Mode::Best, &env).as_deref(), Some("veo"));
        assert_eq!(pick("b-roll of a forest, 5 seconds", Mode::Free, &laptop), None, "no GPU and no key: nothing free can film");
        // Voiceover: Kokoro free; ElevenLabs' free quota in Best.
        assert_eq!(pick("a voiceover for this", Mode::Balanced, &env).as_deref(), Some("kokoro"));
        assert_eq!(pick("a voiceover for this", Mode::Best, &env).as_deref(), Some("elevenlabs"));
        // Edits on this PC; posts through YouTube's own API.
        assert_eq!(pick("trim it and add subtitles", Mode::Balanced, &env).as_deref(), Some("filmcraft"));
        assert_eq!(pick("trim it and add subtitles", Mode::Free, &laptop).as_deref(), Some("ffmpeg-local"));
        assert_eq!(pick("post this to YouTube", Mode::Balanced, &env).as_deref(), Some("youtube-api"));
    }

    #[test]
    fn what_is_missing_is_named() {
        let all = builtin();
        let r = |id: &str| all.iter().find(|r| r.id == id).unwrap().clone();
        let laptop = env_laptop();
        assert_eq!(check(&r("veo"), &laptop), Err(Missing::Key("google-api-key".into())));
        assert_eq!(check(&r("comfyui-flux-schnell"), &laptop), Err(Missing::Vram(8)));
        assert_eq!(check(&r("kokoro"), &laptop), Err(Missing::Tool("kokoro".into())));
        let offline = Env { online: false, ..env_all() };
        assert_eq!(check(&r("veo"), &offline), Err(Missing::Offline));
        assert_eq!(check(&r("groovy-motion"), &offline), Ok(()), "local tools work offline");
        let no_brain = Env { brain: false, ..env_all() };
        assert_eq!(check(&r("groovy-motion"), &no_brain), Err(Missing::Brain));
        let mut bad = r("veo");
        bad.licence_ok = false;
        assert_eq!(check(&bad, &env_all()), Err(Missing::Licence));
    }

    #[test]
    fn the_budget_cap_is_never_passed_and_limits_decide_when_to_ask() {
        let (all, env, learned) = (builtin(), env_all(), HashMap::new());
        let mut a = ask(Mode::Best, &env, &learned);
        let job = sure("b-roll of a forest, 8 seconds");
        let p = plan(job.clone(), &all, &a);
        assert!(p.total() > 0.10);
        assert_eq!(p.go(&a.limits, 0.0), Go::Ask, "over 10p always asks");
        assert_eq!(p.go(&a.limits, 4.5), Go::OverCap, "and never past the cap");
        // Nearly at the cap: nothing that would pass it is offered.
        a.spent = 4.90;
        let p = plan(job.clone(), &all, &a);
        assert!(p.ranked.iter().all(|c| c.cost + p.writer_cost <= 0.10 + 1e-9), "{:?}", p.ranked);
        for spent in [0.0, 1.0, 4.99, 5.0, 7.0] {
            a.spent = spent;
            for text in ["b-roll of a forest, 8 seconds", "make a thumbnail", "a voiceover for this, 120 seconds", "make a motion intro"] {
                let p = plan(sure(text), &all, &a);
                for c in &p.ranked {
                    assert!(spent + c.cost + p.writer_cost <= a.limits.monthly_cap.max(spent) + 1e-9 || c.cost == 0.0, "{text} {spent} {c:?}");
                }
            }
        }
        // Free and cheap runs start straight away in Balanced.
        a.spent = 0.0;
        a.mode = Mode::Balanced;
        let p = plan(sure("make a 20 second motion intro"), &all, &a);
        assert!(p.total() < 0.10 && p.go(&a.limits, 0.0) == Go::Auto, "{}", p.total());
        assert_eq!(Limits::default(), Limits { auto_under: 0.10, monthly_cap: 5.0 });
    }

    #[test]
    fn cheaper_and_better_walk_the_ranking() {
        let (all, env, learned) = (builtin(), env_all(), HashMap::new());
        let mut p = plan(sure("make a thumbnail"), &all, &ask(Mode::Balanced, &env, &learned));
        let first = p.pick().unwrap().clone();
        let b = p.better().expect("a better one");
        assert!(p.ranked[b].quality > first.quality);
        p.at = b;
        let c = p.cheaper().expect("back to a cheaper one");
        assert!(p.ranked[c].cost < p.ranked[b].cost);
        // At the top quality there is nothing better.
        let best = plan(sure("make a thumbnail"), &all, &ask(Mode::Best, &env, &learned));
        assert!(best.better().is_none());
    }

    #[test]
    fn a_quota_running_out_moves_to_the_next_resource() {
        let all = builtin();
        let mut env = env_all();
        let learned = HashMap::new();
        let p = plan(sure("a voiceover for this"), &all, &ask(Mode::Best, &env, &learned));
        assert_eq!(p.pick().unwrap().id, "elevenlabs");
        let next = switch_after(&p, "elevenlabs", &mut env).expect("someone else");
        assert_ne!(p.ranked[next].id, "elevenlabs");
        // And the next plan skips it too.
        let again = plan(sure("a voiceover for this"), &all, &ask(Mode::Best, &env, &learned));
        assert!(again.ranked.iter().all(|c| c.id != "elevenlabs"));
        assert!(again.skipped.contains(&("elevenlabs".to_string(), Missing::Quota)));
        // A free quota used up: it costs money now, and in Free mode it is gone.
        let mut used = env_all();
        used.used.insert("elevenlabs".into(), 10_000.0);
        let free = plan(sure("a voiceover for this"), &all, &ask(Mode::Free, &used, &learned));
        assert!(free.ranked.iter().all(|c| c.id != "elevenlabs"));
        // Nobody left: None.
        let one = Plan { ranked: vec![p.ranked[0].clone()], ..p.clone() };
        assert_eq!(switch_after(&one, &one.ranked[0].id.clone(), &mut env_all()), None);
    }

    #[test]
    fn learning_nudges_are_small_and_bounded() {
        let mut l = HashMap::new();
        assert_eq!(learn(&mut l, "kokoro", JobKind::Voiceover, Outcome::Keep), 0.1);
        assert_eq!(learn(&mut l, "kokoro", JobKind::Voiceover, Outcome::Delete), -0.1);
        for _ in 0..50 {
            learn(&mut l, "kokoro", JobKind::Voiceover, Outcome::Keep);
        }
        assert_eq!(l["kokoro:voiceover"], MAX_NUDGE);
        for _ in 0..50 {
            learn(&mut l, "kokoro", JobKind::Voiceover, Outcome::Redo);
        }
        assert_eq!(l["kokoro:voiceover"], -MAX_NUDGE);
        // It changes the choice over time, within 1..5.
        let all = builtin();
        let r = all.iter().find(|r| r.id == "kokoro").unwrap();
        assert_eq!(quality_of(r, JobKind::Voiceover, &l), Some((r.quality[&JobKind::Voiceover] - 1.0).max(1.0)));
        let env = env_all();
        let before = plan(sure("a voiceover for this"), &all, &ask(Mode::Balanced, &env, &HashMap::new()));
        let after = plan(sure("a voiceover for this"), &all, &ask(Mode::Balanced, &env, &l));
        assert_eq!(before.pick().unwrap().id, "kokoro");
        assert_ne!(after.pick().unwrap().id, "kokoro", "deleted results drop it below the bar");
    }

    #[test]
    fn text_jobs_name_the_brain_and_never_pick_a_provider_themselves() {
        let (all, env, learned) = (builtin(), env_all(), HashMap::new());
        let p = plan(sure("make a 20 second motion intro"), &all, &ask(Mode::Balanced, &env, &learned));
        assert_eq!(p.writer.as_deref(), Some("Claude"));
        let t = plan(sure("write a script for my intro"), &all, &ask(Mode::Balanced, &env, &learned));
        assert_eq!(t.pick().unwrap().id, "brain", "writing goes through the Brain interface");
        // In Free mode a keyed brain's few pence still ask first; a subscription or local brain is £0.
        let limits = Limits::default();
        let free = plan(sure("make a 20 second motion intro"), &all, &ask(Mode::Free, &env, &learned));
        assert!(free.writer_cost > 0.0 && free.go(&limits, 0.0) == Go::Auto, "under 10p starts in Free mode too");
        let mut a = ask(Mode::Free, &env, &learned);
        a.writer = Some(("Claude Code".into(), 0.0));
        let sub = plan(sure("make a 20 second motion intro"), &all, &a);
        assert_eq!((sub.writer_cost, sub.total()), (0.0, 0.0));
    }

    #[test]
    fn a_plan_takes_under_ten_milliseconds() {
        let (all, env, learned) = (builtin(), env_all(), HashMap::new());
        let requests = ["make me a 20-second motion intro for my channel", "make a thumbnail for my YouTube video", "b-roll of a forest, 5 seconds", "trim it and add subtitles", "post this to YouTube", "do something cool with my channel"];
        // Warm up, then time many (a debug build, so a release one is far faster).
        let _ = plan(sure(requests[0]), &all, &ask(Mode::Balanced, &env, &learned));
        let n = 600;
        let start = std::time::Instant::now();
        for i in 0..n {
            let text = requests[i % requests.len()];
            let job = match parse(text, &[]) {
                Parsed::Sure(j) => j,
                Parsed::Unsure { job, .. } => job,
            };
            let p = plan(job, &all, &ask(Mode::from_id(["free", "balanced", "best"][i % 3]), &env, &learned));
            std::hint::black_box(p);
        }
        let each = start.elapsed().as_secs_f64() * 1000.0 / n as f64;
        println!("planner: {each:.4} ms per plan (parse + check + score), {} resources", all.len());
        assert!(each < 10.0, "{each} ms per plan");
    }
}
