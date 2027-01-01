// The Creator Studio's two native pages, in the native Settings' sidebar
// under "Studio Beta" (no web UI for Studio): Creator (ask for something, the
// plan with Go / Cheaper / Better, the mode and the spending limits, every
// resource and what it needs, the spending log) and Skills library (browse by
// category, a skill's licence and details, Download / Remove, Download all
// recommended). Pure: the page's facts come in as JSON (ui.rs reads them), the
// rows go out in the native Settings' own model, so they are drawn, mirrored
// for Arabic and named for screen readers like every other native page.

use serde_json::{json, Value};

use super::catalogue::{self, Catalogue};
use super::i18n::{ct, ctf};
use super::planner::{Go, Missing, Mode, Plan, Resource, Runs};
use crate::native_island::settings::model::{Card, Ctl, Row};

pub const SECTION: &str = "Studio Beta";
pub const CREATOR: (&str, &str) = ("Creator", "Tell Groovy what to make. He plans how: free and local first, paid services only with your own key and under your cap.");
pub const LIBRARY: (&str, &str) = ("Skills library", "Agent skills for creator work, checked on GitHub. Pick the ones you like and download them.");

/// Words the pages show that come from data (the planner's job names, the manifests'
/// names and « made by », the categories): keys of ct() too, checked by the tests.
pub const DATA_WORDS: &[&str] = &[
    "Motion intro", "Motion outro", "Lyric video", "Explainer", "Lower third", "Countdown", "Quote card", "Logo reveal", "Motion design",
    "Thumbnail", "Poster", "Banner", "Logo", "Cover", "Picture", "Video clip", "Voiceover", "Subtitles", "Captions", "Resize", "Trim",
    "Video edit", "Post", "Script", "Titles", "Description", "Hashtags", "Writing",
    "made on your PC", "spoken on your PC", "edited on your PC", "edited in FilmCraft", "written by your brain",
    "Groovy motion", "Groovy thumbnail (text and shapes)", "FLUX.1 [schnell] in ComfyUI", "LTX-Video in ComfyUI", "Gemini image (your key)",
    "GPT Image (your key)", "Veo (your key)", "Kling (your key)", "Kokoro voice", "Windows voice", "ElevenLabs (your key)",
    "Quick edit (ffmpeg)", "FilmCraft (ArtCraft)", "YouTube (your account)", "Groovy's brain",
    "Motion design", "Video editing", "ffmpeg", "Images & thumbnails", "Scriptwriting", "Captions & subtitles", "YouTube & social",
    "SEO & titles", "Audio & voiceover", "Design systems", "Brand", "Obsidian & notes", "Research", "Recommended", "Installed", "All",
    "Google AI key", "OpenAI key", "Kling key", "ElevenLabs key", "YouTube account (coming in item 4)",
    "ComfyUI", "Kokoro (download it in Settings → Speaking)", "FilmCraft", "Groovy's motion renderer",
    "Free only", "Balanced", "Best",
];

fn row(name: String, detail: Option<String>, ctl: Ctl) -> Row {
    Row { name, detail, ctl }
}

fn text(name: String) -> Row {
    row(name, None, Ctl::None)
}

fn button(id: &str, label: String, primary: bool) -> Ctl {
    Ctl::Button { id: id.to_string(), label, primary }
}

/// £0.04, "free".
pub fn money(gbp: f64) -> String {
    if gbp <= 0.0 {
        ct("free")
    } else if gbp < 0.01 {
        ct("under 1p")
    } else {
        format!("£{gbp:.2}")
    }
}

fn minutes(m: f64) -> String {
    if m < 1.0 {
        ct("under a minute")
    } else {
        ctf("{n} min", &[("n", &format!("{}", m.round().max(1.0)))])
    }
}

/// The plan card's words: who (what it is) and the line (who writes it, where it's made, cost, time).
/// "Motion intro" · "Claude writes it, made on your PC · about £0.04 · 1 min".
pub fn plan_words(p: &Plan) -> (String, String) {
    let who = ct(p.job.what);
    let Some(c) = p.pick() else { return (who, ct("Nothing here can make this right now.")) };
    let made = c.made_by.as_deref().map(ct).unwrap_or_else(|| ct(&c.name));
    let first = match &p.writer {
        Some(brain) => ctf("{brain} writes it, {made}", &[("brain", brain), ("made", &made)]),
        None => made,
    };
    let t = p.total();
    let cost = if t <= 0.0 || t < 0.01 { money(t) } else { ctf("about {cost}", &[("cost", &money(t))]) };
    (who, format!("{first} · {cost} · {}", minutes(p.minutes())))
}

/// What the chips under the line say: the mode, the size and length, and how the job was read.
pub fn plan_chips(p: &Plan) -> Vec<String> {
    let mut v = vec![mode_name(p.mode)];
    v.push(p.job.aspect.label().to_string());
    if let Some(s) = p.job.seconds {
        v.push(ctf("{n} s", &[("n", &format!("{s}"))]));
    }
    if p.job.via_brain {
        v.push(ct("Groovy's brain said what this is"));
    }
    v
}

pub fn mode_name(m: Mode) -> String {
    ct(match m {
        Mode::Free => "Free only",
        Mode::Balanced => "Balanced",
        Mode::Best => "Best",
    })
}

fn key_name(k: &str) -> &'static str {
    match k {
        "google-api-key" => "Google AI key",
        "openai-api-key" => "OpenAI key",
        "kling-api-key" => "Kling key",
        "elevenlabs-api-key" => "ElevenLabs key",
        "youtube-account" => "YouTube account (coming in item 4)",
        _ => "Kling key",
    }
}

fn tool_name(t: &str) -> String {
    match t {
        "comfyui" => ct("ComfyUI"),
        "kokoro" => ct("Kokoro (download it in Settings → Speaking)"),
        "filmcraft" => ct("FilmCraft"),
        "groovy-motion" => ct("Groovy's motion renderer"),
        other => other.to_string(),
    }
}

/// What a resource lacks, in words.
pub fn missing_words(m: &Missing) -> String {
    match m {
        Missing::Key(k) => ctf("Needs your {key}", &[("key", &ct(key_name(k)))]),
        Missing::Vram(gb) => ctf("Needs a graphics card with {gb} GB", &[("gb", &gb.to_string())]),
        Missing::Tool(t) => ctf("Needs {tool}", &[("tool", &tool_name(t))]),
        Missing::Brain => ct("Needs a brain (Settings → Brains)"),
        Missing::Offline => ct("Offline"),
        Missing::Quota => ct("Its free quota is used up"),
        Missing::Licence => ct("Not cleared for a paid product"),
    }
}

/// A resource's price in words: "free", "about £0.03 a picture", "£0.12 a second", with its free quota.
pub fn price_words(r: &Resource) -> String {
    let unit = match r.jobs.first() {
        Some(super::planner::JobKind::Image) => "a picture",
        Some(super::planner::JobKind::Text) => "per 1k words",
        Some(super::planner::JobKind::Post) => "a post",
        _ => "a second",
    };
    let mut s = if r.cost <= 0.0 { ct("free") } else { ctf("about {cost} {unit}", &[("cost", &format!("£{:.3}", r.cost).trim_end_matches('0').to_string()), ("unit", &ct(unit))]) };
    if let Some(q) = &r.free_quota {
        let per = match q.per {
            super::planner::Period::Day => "a day",
            super::planner::Period::Month => "a month",
        };
        s = format!("{s} · {}", ctf("{n} free {per}", &[("n", &format!("{}", q.units)), ("per", &ct(per))]));
    }
    s
}

// ── Creator ──────────────────────────────────────────────────────────────────

/// `x`: {"settings": CreatorSettings, "spent": £, "resources": [{id, status, missing?}], "ask", "plan": {…}, "result", "message", "log": […], "keys": {"kling-api-key": bool}}.
pub fn creator(x: &Value, plan: Option<&Plan>, resources: &[Resource]) -> Vec<Card> {
    let s = &x["settings"];
    let mode = Mode::from_id(s["mode"].as_str().unwrap_or("balanced"));
    let auto = s["limits"]["auto_under"].as_f64().unwrap_or(0.10);
    let cap = s["limits"]["monthly_cap"].as_f64().unwrap_or(5.0);
    let spent = x["spent"].as_f64().unwrap_or(0.0);

    let mut ask = vec![Row {
        name: ct("What should Groovy make?"),
        detail: None,
        ctl: Ctl::Field { key: "creator:ask".into(), value: x["ask"].as_str().unwrap_or("").to_string(), hint: ct("A 20-second motion intro for my channel"), secret: false, stored: false },
    }];
    if let Some(m) = x["message"].as_str().filter(|m| !m.is_empty()) {
        ask.push(text(m.to_string()));
    }
    let mut cards = vec![Card { title: None, rows: ask }];

    if let Some(p) = plan {
        let (who, line) = plan_words(p);
        let mut rows = vec![row(format!("{who} · {line}"), Some(plan_chips(p).join(" · ")), button("creator:go", ct("Go"), true))];
        let words = |i: usize| {
            let mut q = p.clone();
            q.at = i;
            plan_words(&q).1
        };
        if let Some(i) = p.cheaper() {
            rows.push(row(ct("A cheaper way"), Some(words(i)), button("creator:cheaper", ct("Cheaper"), false)));
        }
        if let Some(i) = p.better() {
            rows.push(row(ct("A better way"), Some(words(i)), button("creator:better", ct("Better"), false)));
        }
        match p.go(&super::planner::Limits { auto_under: auto, monthly_cap: cap }, spent) {
            Go::Auto => rows.push(text(ct("This one starts as soon as you press Go."))),
            Go::Ask => rows.push(text(ctf("This costs about {cost}, so Groovy asks before it starts.", &[("cost", &money(p.total()))]))),
            Go::OverCap => rows.push(text(ctf("This would pass your monthly cap of {cap}.", &[("cap", &money(cap))]))),
        }
        if p.pick().and_then(|c| resources.iter().find(|r| r.id == c.id)).is_some_and(|r| r.engine.is_some()) {
            rows.push(text(ct("Made by Groovy's own Rust renderer: no web view.")));
        }
        cards.push(Card { title: Some(ct("Plan")), rows });
    }

    if let Some(r) = x["result"].as_object() {
        let mut rows = vec![text(r.get("text").and_then(Value::as_str).unwrap_or("").chars().take(1200).collect())];
        rows.push(row(ct("Keep it"), Some(ct("Groovy picks this way more often.")), button("creator:keep", ct("Keep"), true)));
        rows.push(row(ct("Make it again"), None, button("creator:redo", ct("Redo"), false)));
        rows.push(row(ct("Throw it away"), Some(ct("Groovy picks this way less often.")), button("creator:delete", ct("Delete"), false)));
        cards.push(Card { title: Some(ct("Result")), rows });
    }

    let used = if cap > 0.0 { (spent / cap).clamp(0.0, 1.0) as f32 } else { 1.0 };
    cards.push(Card {
        title: Some(ct("How Groovy chooses")),
        rows: vec![
            Row {
                name: ct("Mode"),
                detail: Some(ct("Free: £0, this PC and free tiers. Balanced: the cheapest that is good enough. Best: the highest quality within your cap.")),
                ctl: Ctl::Choice { key: "creator:mode".into(), options: [Mode::Free, Mode::Balanced, Mode::Best].iter().map(|m| (json!(m.id()), mode_name(*m))).collect(), at: [Mode::Free, Mode::Balanced, Mode::Best].iter().position(|m| *m == mode).unwrap_or(1) },
            },
            Row {
                name: ct("Start by itself under"),
                detail: Some(ct("Runs that cost less start straight away in Free and Balanced. Anything more asks first.")),
                ctl: Ctl::Field { key: "creator:auto".into(), value: format!("£{auto:.2}"), hint: "£0.10".into(), secret: false, stored: false },
            },
            Row {
                name: ct("Monthly cap"),
                detail: Some(ct("Groovy never spends past this in a month.")),
                ctl: Ctl::Field { key: "creator:cap".into(), value: format!("£{cap:.2}"), hint: "£5.00".into(), secret: false, stored: false },
            },
            Row { name: ct("This month"), detail: None, ctl: Ctl::Meter { value: used, label: ctf("{spent} of {cap}", &[("spent", &format!("£{spent:.2}")), ("cap", &format!("£{cap:.2}"))]) } },
        ],
    });

    let status = |id: &str| x["resources"].as_array().and_then(|l| l.iter().find(|r| r["id"] == id)).cloned().unwrap_or(Value::Null);
    let mut res = vec![text(ct("Everything Groovy can make things with. Free ones on this PC come first; paid ones only with your own key."))];
    for r in resources {
        let st = status(&r.id);
        let place = if r.runs == Runs::Local { ct("On this PC") } else { ct("Online") };
        let state = match st["missing"].as_str() {
            Some(m) if !m.is_empty() => m.to_string(),
            _ => ct("Ready"),
        };
        res.push(row(ct(&r.name), Some(format!("{place} · {} · {state}", price_words(r))), Ctl::None));
    }
    let kling = x["keys"]["kling-api-key"].as_bool().unwrap_or(false);
    res.push(Row {
        name: ct("Kling key"),
        detail: Some(ct("Your own key: Groovy never resells generation. Google, OpenAI and ElevenLabs keys are in Settings → Brains and Speaking.")),
        ctl: Ctl::Field { key: "secret:kling-api-key".into(), value: String::new(), hint: if kling { ct("Saved — type to replace") } else { ct("Paste your key") }, secret: true, stored: kling },
    });
    res.push(Row {
        name: ct("Your ComfyUI"),
        detail: Some(ct("Its address, if you run ComfyUI: FLUX and LTX-Video are offered only when your graphics card fits.")),
        ctl: Ctl::Field { key: "creator:comfyui".into(), value: s["comfyuiUrl"].as_str().unwrap_or("").to_string(), hint: "http://127.0.0.1:8188".into(), secret: false, stored: false },
    });
    cards.push(Card { title: Some(ct("Resources")), rows: res });

    cards.push(Card {
        title: Some(ct("Motion designs")),
        rows: vec![text(ct("Made by Groovy's own Rust renderer: Direct2D and DirectWrite draw each frame on this PC, ffmpeg encodes it. No web view. It arrives in the next beta item."))],
    });

    let mut log: Vec<Row> = x["log"]
        .as_array()
        .into_iter()
        .flatten()
        .take(8)
        .map(|e| {
            let (y, m, d) = super::store::civil(e["at"].as_i64().unwrap_or(0));
            let how = if e["reported"] == true { ct("reported by the provider") } else { ct("Groovy's estimate") };
            row(format!("{} · {y}-{m:02}-{d:02}", e["resource"].as_str().unwrap_or("")), Some(format!("{} · {how}", money(e["gbp"].as_f64().unwrap_or(0.0)))), Ctl::None)
        })
        .collect();
    if log.is_empty() {
        log.push(text(ct("Nothing spent yet.")));
    }
    cards.push(Card { title: Some(ct("Spending log")), rows: log });
    cards
}

// ── Skills library ───────────────────────────────────────────────────────────

pub const FILTERS: &[&str] = &["recommended", "installed", "all", "motion", "video", "ffmpeg", "image", "script", "captions", "social", "seo", "audio", "design", "brand", "notes", "research"];

/// `x`: {"project", "installed": [names] | null while read, "filter", "message", "open": id,
/// "preview": {id, content, files, scripts, allowedTools, token}, "remove": name pressed once,
/// "all": {"ready": n} (the recommended previews fetched, waiting for the second press), "busy": bool}.
pub fn library(x: &Value, c: &Catalogue) -> Vec<Card> {
    let installed: Vec<String> = x["installed"].as_array().map(|l| l.iter().filter_map(|n| n.as_str().map(str::to_string)).collect()).unwrap_or_default();
    let reading = x["installed"].is_null();
    let filter = x["filter"].as_str().filter(|f| FILTERS.contains(f)).unwrap_or("recommended");
    let mut head = vec![text(ct("Skills teach your coding agents (Claude Code, Codex…) how to do a job. These were found on GitHub and checked: each one's licence allows use, and its files were skimmed for anything unsafe. Nothing is downloaded until you press Download."))];
    head.push(row(ct("Installs into"), Some(x["project"].as_str().unwrap_or("").to_string()), button("sl:pick", ct("Pick a folder…"), false)));
    let todo = c.skills.iter().filter(|s| s.recommended && !installed.contains(&s.name)).count();
    let ready = x["all"]["ready"].as_u64();
    let all_label = match ready {
        Some(n) => ctf("Install {n} skills", &[("n", &n.to_string())]),
        None => ctf("Download all recommended ({n})", &[("n", &todo.to_string())]),
    };
    let all_detail = if ready.is_some() { ct("Their SKILL.md files were fetched and are listed below: press again to install them.") } else { ct("Fetches each one's SKILL.md first, so you can see what it does.") };
    if todo > 0 || ready.is_some() {
        head.push(row(ct("Recommended for creators"), Some(all_detail), button("sl:all", all_label, ready.is_some())));
    }
    if let Some(m) = x["message"].as_str().filter(|m| !m.is_empty()) {
        head.push(text(m.to_string()));
    }
    let options: Vec<(Value, String)> = FILTERS.iter().map(|f| (json!(f), ct(catalogue::category_name(f)))).collect();
    let at = FILTERS.iter().position(|f| *f == filter).unwrap_or(0);
    head.push(Row { name: ct("Show"), detail: None, ctl: Ctl::Choice { key: "sl:filter".into(), options, at } });

    let mut rows = Vec::new();
    if reading {
        rows.push(text(ct("Reading what is installed…")));
    }
    let shown = catalogue::filter(c, filter, &installed);
    if shown.is_empty() {
        rows.push(text(ct("Nothing here yet.")));
    }
    for s in shown {
        let have = installed.contains(&s.name);
        let mut facts = vec![ctf("Licence {licence}", &[("licence", &s.licence)]), ctf("updated {date}", &[("date", &s.updated)]), catalogue::slug(&s.repo).to_string()];
        if !s.needs.is_empty() {
            facts.push(ctf("needs {what}", &[("what", &s.needs)]));
        }
        if have {
            facts.push(ct("✓ Installed"));
        } else if s.recommended {
            facts.push(ct("Recommended"));
        }
        let open = x["open"] == s.id.as_str();
        let sure = x["remove"] == s.name.as_str();
        let ctl = if have {
            button(&format!("sl:remove:{}", s.id), if sure { ctf("Remove {name}?", &[("name", &s.name)]) } else { ct("Remove") }, sure)
        } else if open && x["preview"]["id"] == s.id.as_str() {
            button(&format!("sl:install:{}", s.id), ct("Install"), true)
        } else {
            button(&format!("sl:get:{}", s.id), ct("Download"), false)
        };
        rows.push(row(s.name.clone(), Some(format!("{}\n{}", s.description, facts.join(" · "))), ctl));
        if open {
            rows.extend(details(s, &x["preview"]));
        }
    }
    let left: u32 = c.excluded.iter().map(|e| e.count).sum();
    let mut out_rows = vec![text(ctf("{n} skills were left out: no licence, a licence that forbids paid use, Remotion (it needs a company licence), a paid service, or something unsafe in their files.", &[("n", &left.to_string())]))];
    out_rows.extend(c.excluded.iter().map(|e| row(format!("{} · {}", catalogue::slug(&e.repo), e.skills), Some(e.reason.clone()), Ctl::None)));
    vec![
        Card { title: None, rows: head },
        Card { title: Some(ct(catalogue::category_name(filter))), rows },
        Card { title: Some(ct("Left out")), rows: out_rows },
        Card { title: None, rows: vec![text(ctf("Checked on {date}. Each skill installs from the commit it was checked at.", &[("date", &c.checked)]))] },
    ]
}

/// A skill's details under its row: its SKILL.md (as the Skills manager shows it before an install), files, scripts and tools.
fn details(s: &catalogue::Skill, p: &Value) -> Vec<Row> {
    let mut rows = vec![row(ct("Pinned to"), Some(format!("{} @ {}", catalogue::slug(&s.repo), &s.commit[..7])), button(&format!("sl:web:{}", s.id), ct("Open on GitHub"), false))];
    if let Some(r) = &s.review {
        rows.push(row(ct("Checked by hand"), Some(r.clone()), Ctl::None));
    }
    if p["id"] != s.id.as_str() {
        rows.push(text(ct("Fetching its SKILL.md…")));
        return rows;
    }
    let md = p["content"].as_str().unwrap_or("");
    let body: String = md.lines().filter(|l| !l.trim().is_empty()).take(14).collect::<Vec<_>>().join("\n");
    rows.push(row(ct("Its SKILL.md"), Some(body), Ctl::None));
    let files = p["files"].as_array().map_or(0, Vec::len) + 1;
    let scripts: Vec<&str> = p["scripts"].as_array().into_iter().flatten().filter_map(Value::as_str).take(8).collect();
    let mut f = ctf("{n} files", &[("n", &files.to_string())]);
    if !scripts.is_empty() {
        f = format!("{f} · {}", ctf("scripts: {list}", &[("list", &scripts.join(", "))]));
    }
    rows.push(text(f));
    let tools: Vec<&str> = p["allowedTools"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if !tools.is_empty() {
        rows.push(row(ct("Lets an agent run without asking"), Some(tools.join(", ")), Ctl::None));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::super::planner::tests::{builtin, env_all};
    use super::super::planner::{parse, plan, Ask, Limits, Parsed};
    use super::*;

    fn a_plan(text: &str) -> Plan {
        let Parsed::Sure(job) = parse(text, &[]) else { panic!() };
        let (env, learned) = (env_all(), Default::default());
        plan(job, &builtin(), &Ask { mode: Mode::Balanced, limits: Limits::default(), spent: 0.0, env: &env, learned: &learned, writer: Some(("Claude".into(), 0.004)) })
    }

    #[test]
    fn the_plan_card_says_who_where_what_and_how_long() {
        let p = a_plan("make me a 20-second motion intro for my channel");
        let (who, line) = plan_words(&p);
        assert_eq!(who, "Motion intro");
        assert_eq!(line, "Claude writes it, made on your PC · under 1p · 1 min");
        assert!(plan_chips(&p).contains(&"20 s".to_string()));
        let cards = creator(&json!({ "settings": {}, "spent": 0.0 }), Some(&p), &builtin());
        let plan_card = cards.iter().find(|c| c.title.as_deref() == Some("Plan")).unwrap();
        assert!(matches!(&plan_card.rows[0].ctl, Ctl::Button { id, primary: true, .. } if id == "creator:go"));
        assert!(cards.iter().any(|c| c.title.as_deref() == Some("Motion designs")));
    }

    #[test]
    fn the_creator_page_lists_every_resource_and_the_limits() {
        let x = json!({ "settings": { "mode": "best", "limits": { "auto_under": 0.2, "monthly_cap": 3.0 } }, "spent": 1.5, "resources": [{ "id": "veo", "missing": "Needs your Google AI key" }], "log": [{ "at": 1798761600, "resource": "veo", "gbp": 0.6, "reported": true }] });
        let cards = creator(&x, None, &builtin());
        let res = cards.iter().find(|c| c.title.as_deref() == Some("Resources")).unwrap();
        assert!(res.rows.iter().any(|r| r.name == "Veo (your key)" && r.detail.as_deref().unwrap().ends_with("Needs your Google AI key")));
        let how = cards.iter().find(|c| c.title.as_deref() == Some("How Groovy chooses")).unwrap();
        assert!(matches!(&how.rows[0].ctl, Ctl::Choice { at: 2, .. }));
        assert!(matches!(&how.rows[3].ctl, Ctl::Meter { value, .. } if (*value - 0.5).abs() < 1e-6));
        let log = cards.iter().find(|c| c.title.as_deref() == Some("Spending log")).unwrap();
        assert_eq!(log.rows[0].name, "veo · 2027-01-01");
    }

    #[test]
    fn the_library_shows_a_category_with_licences_and_download_buttons() {
        let c = catalogue::get();
        let cards = library(&json!({ "installed": ["ffmpeg"], "filter": "ffmpeg", "project": "C:\\Users\\me\\Documents\\Groovy Studio" }), c);
        let list = &cards[1];
        assert_eq!(list.title.as_deref(), Some("ffmpeg"));
        let ff = list.rows.iter().find(|r| r.name == "ffmpeg").unwrap();
        assert!(ff.detail.as_deref().unwrap().contains("Licence MIT") && ff.detail.as_deref().unwrap().contains("✓ Installed"));
        assert!(matches!(&ff.ctl, Ctl::Button { label, .. } if label == "Remove"));
        let other = list.rows.iter().find(|r| r.name == "reel-export").unwrap();
        assert!(matches!(&other.ctl, Ctl::Button { id, .. } if id.starts_with("sl:get:")));
        // Opened: its details, then Install once its SKILL.md came.
        let id = c.skills.iter().find(|s| s.name == "reel-export").unwrap().id.clone();
        let cards = library(&json!({ "installed": [], "filter": "ffmpeg", "open": id, "preview": { "id": id, "content": "---\nname: reel-export\n---\nDo it.", "files": ["a.py"], "scripts": ["a.py"], "allowedTools": ["Bash(ffmpeg:*)"] } }), c);
        let rows = &cards[1].rows;
        assert!(rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, primary: true, .. } if id.starts_with("sl:install:"))));
        assert!(rows.iter().any(|r| r.name == "Lets an agent run without asking"));
        // Download all recommended, then its second press.
        let first = library(&json!({ "installed": [] }), c);
        assert!(first[0].rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { id, label, .. } if id == "sl:all" && label.starts_with("Download all recommended"))));
        let second = library(&json!({ "installed": [], "all": { "ready": 27 } }), c);
        assert!(second[0].rows.iter().any(|r| matches!(&r.ctl, Ctl::Button { label, primary: true, .. } if label == "Install 27 skills")));
    }
}
