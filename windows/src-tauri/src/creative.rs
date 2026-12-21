// Round 8 (FIXES_ROUND8.md items 3-4): creative apps — the ArtCraft apps
// (FilmCraft, EffectCraft, …) and others the owner adds (Blender, DaVinci
// Resolve, CapCut, OBS…) from one small app-definition list
// (creative_apps.json, plus the owner's creative-apps.json in Groovy's data
// folder). Groovy finds which are installed, their recent projects and their
// exports (being written, or done), and opens them. What each app allows is
// in docs/plans/CREATIVE_APPS.md.
//
// Light (round 3D item 9): nothing runs at idle. A scan happens only when the
// island's Creative tile asks (while it is on screen) or a command runs; the
// last sizes seen are kept in memory to tell a growing file. Nothing here
// drives an app's automation (FilmCraft's MCP server, EffectCraft's CLI):
// that is the Studio edition's job. Groovy only opens apps, projects and
// folders, and never writes in the apps' folders.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::i18n::{t, tf};

static BUILT_IN: &str = include_str!("creative_apps.json");
const USER_LIST: &str = "creative-apps.json";
/// Exports older than this aren't shown.
const EXPORT_DAYS: u64 = 14;
/// A file changed this recently, or grown since the last look, is "being written".
const WRITING_WITHIN: Duration = Duration::from_secs(15);
/// At most this many folder entries are looked at per folder (a full Videos folder stays quick).
const ENTRIES_MAX: usize = 4000;
const LISTED: usize = 8;

/// One app, as the definition list describes it.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppDef {
    pub id: String,
    pub name: String,
    /// Executable file names, looked for in `dirs`.
    pub exe: Vec<String>,
    /// Install folders: %VAR% expanded, one `*` allowed in a folder name.
    pub dirs: Vec<String>,
    /// Project file extensions, without the dot.
    pub projects: Vec<String>,
    /// Export file extensions.
    pub exports: Vec<String>,
    pub project_dirs: Vec<String>,
    pub export_dirs: Vec<String>,
    /// A text file listing recent projects, one path per line (Blender's recent-files.txt).
    pub recent_list: Option<String>,
    /// The app opens a project given as its first argument (documented for Blender).
    pub open_with_arg: bool,
    /// One line for Settings: what Groovy can do with it.
    pub allows: String,
}

/// The definitions: the built-in list, with the owner's list replacing or adding by id.
pub fn definitions() -> Vec<AppDef> {
    let user = std::fs::read_to_string(user_list_path()).ok();
    merge(BUILT_IN, user.as_deref())
}

fn parse_list(json: &str) -> Vec<AppDef> {
    let Ok(v) = serde_json::from_str::<Value>(json) else { return Vec::new() };
    let list = if v.is_array() { v } else { v["apps"].clone() };
    serde_json::from_value::<Vec<Value>>(list)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| serde_json::from_value::<AppDef>(a).ok())
        .filter(|a| !a.id.trim().is_empty() && !a.name.trim().is_empty())
        .take(40)
        .collect()
}

pub fn merge(built_in: &str, user: Option<&str>) -> Vec<AppDef> {
    let mut out = parse_list(built_in);
    for a in user.map(parse_list).unwrap_or_default() {
        match out.iter_mut().find(|x| x.id.eq_ignore_ascii_case(&a.id)) {
            Some(x) => *x = a,
            None => out.push(a),
        }
    }
    for a in &mut out {
        for e in a.projects.iter_mut().chain(a.exports.iter_mut()) {
            *e = e.trim_start_matches('.').to_ascii_lowercase();
        }
    }
    out
}

pub fn user_list_path() -> PathBuf {
    crate::platform::local_dir().join(USER_LIST)
}

// ── Paths ─────────────────────────────────────────────────────────────────────

/// "%USERPROFILE%\Videos" with the variable filled in; None if a variable is unset.
pub fn expand_vars(s: &str, var: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let j = after.find('%')?;
        out.push_str(&var(&after[..j]).filter(|v| !v.is_empty())?);
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    Some(out)
}

fn env_var(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// Folders a pattern names: a `*` segment matches folder names (newest name first, so Blender 4.2 before 3.6).
pub fn glob_dirs(pattern: &str) -> Vec<PathBuf> {
    let Some(full) = expand_vars(pattern, &env_var) else { return Vec::new() };
    let mut found = vec![PathBuf::new()];
    for (i, part) in full.split(['\\', '/']).enumerate() {
        if i == 0 && part.is_empty() {
            found = vec![PathBuf::from("/")];
            continue;
        }
        if part.is_empty() {
            continue;
        }
        let mut next = Vec::new();
        for base in &found {
            if let Some((pre, post)) = part.split_once('*') {
                let Ok(rd) = std::fs::read_dir(if base.as_os_str().is_empty() { Path::new(".") } else { base }) else { continue };
                let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.len() >= pre.len() + post.len() && n.to_lowercase().starts_with(&pre.to_lowercase()) && n.to_lowercase().ends_with(&post.to_lowercase())).collect();
                names.sort_by(|a, b| b.cmp(a));
                next.extend(names.into_iter().take(4).map(|n| base.join(n)));
            } else {
                // "C:" stays "C:\" so joining works.
                next.push(if base.as_os_str().is_empty() && part.ends_with(':') { PathBuf::from(format!("{part}\\")) } else { base.join(part) });
            }
        }
        found = next;
    }
    found.into_iter().filter(|p| p.exists()).collect()
}

fn exe_of(def: &AppDef) -> Option<PathBuf> {
    def.dirs.iter().flat_map(|d| glob_dirs(d)).flat_map(|d| def.exe.iter().map(move |x| d.join(x))).find(|p| p.is_file())
}

fn shortcut_of(def: &AppDef, shortcuts: &[(String, PathBuf)]) -> Option<PathBuf> {
    let name = def.name.to_lowercase();
    shortcuts.iter().find(|(n, _)| n.to_lowercase() == name).or_else(|| shortcuts.iter().find(|(n, _)| n.to_lowercase().starts_with(&name) && !n.to_lowercase().contains("uninstall"))).map(|(_, p)| p.clone())
}

// ── What the tile shows ───────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct App {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub allows: String,
    /// Groovy can list its projects (it has a project extension).
    pub projects: bool,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// The app's id, or "" when the folder is shared by several apps.
    pub app: String,
    pub path: String,
    pub name: String,
    /// Last changed, Unix seconds.
    pub at: i64,
    pub size: u64,
    /// Being written now (a render or recording in progress).
    pub writing: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub apps: Vec<App>,
    pub projects: Vec<Item>,
    pub exports: Vec<Item>,
    /// The owner's own list (Settings → Edit the app list).
    pub list_path: String,
}

/// Sizes from the last look, to tell a growing file.
static SIZES: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);
/// What the last scan listed: the only paths the island may open or show.
static ALLOWED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn secs(t: SystemTime) -> i64 {
    t.duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Files under `dir` (to `depth` folders down) whose extension is one of `exts`.
fn files_in(dir: &Path, depth: usize, exts: &[String], out: &mut Vec<(PathBuf, std::fs::Metadata)>) {
    let mut stack = vec![(dir.to_path_buf(), 0)];
    let mut seen = 0;
    while let Some((d, level)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            seen += 1;
            if seen > ENTRIES_MAX {
                return;
            }
            let Ok(meta) = e.metadata() else { continue };
            let p = e.path();
            if meta.is_dir() {
                let hidden = e.file_name().to_string_lossy().starts_with(['.', '$']);
                if level < depth && !hidden {
                    stack.push((p, level + 1));
                }
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| exts.iter().any(|w| w.eq_ignore_ascii_case(x))) {
                out.push((p, meta));
            }
        }
    }
}

/// "report.fcproj.lnk" in Windows' Recent folder is a project opened lately.
fn recent_links(exts: &[String]) -> Vec<(PathBuf, SystemTime)> {
    let Some(appdata) = std::env::var_os("APPDATA") else { return Vec::new() };
    let Ok(rd) = std::fs::read_dir(PathBuf::from(appdata).join("Microsoft\\Windows\\Recent")) else { return Vec::new() };
    rd.flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            let stem = name.strip_suffix(".lnk")?;
            let ext = stem.rsplit_once('.')?.1;
            exts.iter().any(|x| x == ext).then(|| Some((e.path(), e.metadata().ok()?.modified().ok()?)))?
        })
        .collect()
}

fn item(app: &str, p: &Path, at: SystemTime, size: u64) -> Item {
    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    Item { app: app.into(), path: p.to_string_lossy().to_string(), name: name.strip_suffix(".lnk").unwrap_or(&name).to_string(), at: secs(at), size, writing: false }
}

/// The newest first, one per name, at most `n`.
pub fn newest(mut items: Vec<Item>, n: usize) -> Vec<Item> {
    items.sort_by_key(|i| std::cmp::Reverse(i.at));
    let mut names = HashSet::new();
    items.retain(|i| names.insert((i.app.clone(), i.name.to_lowercase())));
    items.truncate(n);
    items
}

/// Marks what is being written: changed within 15 s, or bigger than at the last look.
pub fn mark_writing(items: &mut [Item], before: &HashMap<String, u64>, now: i64) {
    for i in items {
        let grew = before.get(&i.path).is_some_and(|&b| i.size > b);
        i.writing = grew || now - i.at <= WRITING_WITHIN.as_secs() as i64;
    }
}

fn scan(defs: &[AppDef], installed: &HashSet<String>) -> (Vec<Item>, Vec<Item>) {
    let live: Vec<&AppDef> = defs.iter().filter(|d| installed.contains(&d.id)).collect();
    // Projects: the app's recent list, Windows' Recent folder, the project folders.
    let mut projects = Vec::new();
    for d in &live {
        if d.projects.is_empty() {
            continue;
        }
        if let Some(list) = d.recent_list.as_deref() {
            for f in glob_files(list) {
                for line in std::fs::read_to_string(f).unwrap_or_default().lines().take(20) {
                    let p = PathBuf::from(line.trim());
                    if let Ok(m) = p.metadata().and_then(|m| m.modified()) {
                        projects.push(item(&d.id, &p, m, 0));
                    }
                }
            }
        }
        for (p, at) in recent_links(&d.projects) {
            projects.push(item(&d.id, &p, at, 0));
        }
        let mut found = Vec::new();
        for dir in d.project_dirs.iter().flat_map(|x| glob_dirs(x)) {
            files_in(&dir, 3, &d.projects, &mut found);
        }
        projects.extend(found.into_iter().filter_map(|(p, m)| Some(item(&d.id, &p, m.modified().ok()?, m.len()))));
    }
    // Exports: one look per folder; a folder several apps share isn't credited to one.
    let mut by_dir: Vec<(PathBuf, Vec<String>, Vec<String>)> = Vec::new();
    for d in &live {
        for dir in d.export_dirs.iter().flat_map(|x| glob_dirs(x)) {
            match by_dir.iter_mut().find(|(p, _, _)| *p == dir) {
                Some((_, apps, exts)) => {
                    apps.push(d.id.clone());
                    exts.extend(d.exports.iter().cloned());
                }
                None => by_dir.push((dir, vec![d.id.clone()], d.exports.clone())),
            }
        }
    }
    let oldest = SystemTime::now() - Duration::from_secs(EXPORT_DAYS * 86_400);
    let mut exports = Vec::new();
    for (dir, apps, mut exts) in by_dir {
        exts.sort();
        exts.dedup();
        let mut found = Vec::new();
        files_in(&dir, 2, &exts, &mut found);
        for (p, m) in found {
            let Ok(at) = m.modified() else { continue };
            if at < oldest {
                continue;
            }
            let ext = p.extension().and_then(|x| x.to_str()).unwrap_or_default().to_ascii_lowercase();
            let owners: Vec<&String> = apps.iter().filter(|a| live.iter().any(|d| &d.id == *a && d.exports.contains(&ext))).collect();
            let app = if owners.len() == 1 { owners[0].as_str() } else { "" };
            exports.push(item(app, &p, at, m.len()));
        }
    }
    (newest(projects, LISTED), newest(exports, LISTED))
}

/// Files a pattern names (the last part is a file).
fn glob_files(pattern: &str) -> Vec<PathBuf> {
    let (dir, file) = pattern.rsplit_once(['\\', '/']).unwrap_or(("", pattern));
    glob_dirs(dir).into_iter().map(|d| d.join(file)).filter(|p| p.is_file()).collect()
}

fn installed_ids(defs: &[AppDef]) -> HashSet<String> {
    let shortcuts = crate::tools::app_shortcuts();
    defs.iter().filter(|d| exe_of(d).is_some() || shortcut_of(d, &shortcuts).is_some()).map(|d| d.id.clone()).collect()
}

/// One look at everything the tile shows.
pub fn snapshot() -> Snapshot {
    let defs = definitions();
    let installed = installed_ids(&defs);
    let (projects, mut exports) = scan(&defs, &installed);
    {
        let mut sizes = SIZES.lock().unwrap();
        let before = sizes.take().unwrap_or_default();
        mark_writing(&mut exports, &before, secs(SystemTime::now()));
        *sizes = Some(exports.iter().map(|i| (i.path.clone(), i.size)).collect());
    }
    *ALLOWED.lock().unwrap() = Some(projects.iter().chain(exports.iter()).map(|i| i.path.clone()).collect());
    Snapshot {
        apps: defs.iter().map(|d| App { id: d.id.clone(), name: d.name.clone(), installed: installed.contains(&d.id), allows: d.allows.clone(), projects: !d.projects.is_empty() }).collect(),
        projects,
        exports,
        list_path: user_list_path().to_string_lossy().to_string(),
    }
}

// ── Opening ───────────────────────────────────────────────────────────────────

fn open_app_def(def: &AppDef) -> Result<(), String> {
    if let Some(lnk) = shortcut_of(def, &crate::tools::app_shortcuts()) {
        return crate::tools::launch(&lnk);
    }
    let exe = exe_of(def).ok_or_else(|| tf("{app} isn't installed (or Groovy can't find it).", &[("app", &def.name)]))?;
    std::process::Command::new(exe).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Shows a file selected in Explorer (its folder on Linux).
pub fn reveal(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("explorer.exe");
        cmd.raw_arg(format!("/select,\"{}\"", path.display()));
        crate::platform::no_console(&mut cmd).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        crate::platform::reveal_folder(&path.parent().unwrap_or(path).to_string_lossy());
        Ok(())
    }
}

/// Windows knows an app for this extension (HKEY_CLASSES_ROOT\.ext).
fn has_association(ext: &str) -> bool {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("reg.exe");
        cmd.args(["query", &format!("HKCR\\.{ext}")]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        crate::platform::no_console(&mut cmd).status().is_ok_and(|s| s.success())
    }
    #[cfg(not(windows))]
    {
        let _ = ext;
        false
    }
}

/// Opens a project: the file's association, else the app with the file (only
/// where documented), else the app plus the file shown, said plainly.
fn open_project(def: Option<&AppDef>, path: &Path) -> Result<String, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().trim_end_matches(".lnk").to_string()).unwrap_or_default();
    let ext = Path::new(&name).extension().and_then(|x| x.to_str()).unwrap_or_default().to_ascii_lowercase();
    // A Recent-folder shortcut opens its target the way a double-click does.
    if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) || has_association(&ext) {
        crate::tools::launch(path)?;
        return Ok(tf("Opening {name}.", &[("name", &name)]));
    }
    if let Some(d) = def {
        if d.open_with_arg {
            if let Some(exe) = exe_of(d) {
                std::process::Command::new(exe).arg(path).spawn().map_err(|e| e.to_string())?;
                return Ok(tf("Opening {name} in {app}.", &[("name", &name), ("app", &d.name)]));
            }
        }
        open_app_def(d)?;
        reveal(path)?;
        return Ok(tf("{app} has no documented way to open a project from outside: I opened {app} and showed {name} in its folder. Open it from File → Open.", &[("app", &d.name), ("name", &name)]));
    }
    reveal(path)?;
    Ok(tf("Showing {name} in its folder.", &[("name", &name)]))
}

fn allowed(path: &str) -> bool {
    ALLOWED.lock().unwrap().as_ref().is_some_and(|a| a.contains(path))
}

// ── Voice and chat, no AI ─────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// "Open FilmCraft": an app's id.
    Open(String),
    /// "Open my last (EffectCraft) project".
    LastProject(Option<String>),
    /// "Where's my last (FilmCraft) export?"
    LastExport(Option<String>),
    /// "Is my render done?"
    Renders,
}

/// The app a name means: its name or id, spaces and case ignored.
fn app_named<'a>(defs: &'a [AppDef], said: &str) -> Option<&'a AppDef> {
    let w: String = said.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    if w.is_empty() {
        return None;
    }
    defs.iter().find(|d| {
        let n: String = d.name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
        n == w || d.id == w || (w == "davinci" && d.id == "resolve") || (w == "obs" && d.id == "obs")
    })
}

/// Lower-case text in, the request out (tools::parse, before the PC commands).
pub fn parse(t: &str, defs: &[AppDef]) -> Option<Ask> {
    let t = t.trim().trim_end_matches(['?', '.', '!']).trim();
    if ["is my render done", "is my export done", "is the render done", "is the export done", "is my render finished", "is my export finished", "how's my render going",
        "how is my render going", "how's my export going", "how is my export going", "is it done rendering", "is my video done", "is my recording still going"]
        .contains(&t)
    {
        return Some(Ask::Renders);
    }
    // "where's my last (FilmCraft) export / render"
    for lead in ["where's my last ", "where is my last ", "wheres my last ", "show my last ", "show me my last ", "find my last ", "where's my latest ", "where is my latest ", "show my latest ", "open the folder of my last "] {
        if let Some(rest) = t.strip_prefix(lead) {
            let rest = format!(" {rest}");
            for tail in [" export", " render", " video", " exported video", " recording"] {
                if let Some(app) = rest.strip_suffix(tail).map(str::trim) {
                    return if app.is_empty() { Some(Ask::LastExport(None)) } else { app_named(defs, app).map(|d| Ask::LastExport(Some(d.id.clone()))) };
                }
            }
        }
    }
    // "open my last (EffectCraft) project", "open my last project in FilmCraft"
    for lead in ["open my last ", "open my latest ", "open the last ", "open the latest ", "continue my last ", "resume my last ", "reopen my last "] {
        if let Some(rest) = t.strip_prefix(lead) {
            if rest == "project" {
                return Some(Ask::LastProject(None));
            }
            if let Some(app) = rest.strip_suffix(" project") {
                return app_named(defs, app).map(|d| Ask::LastProject(Some(d.id.clone())));
            }
            for mid in ["project in ", "project from ", "project on "] {
                if let Some(app) = rest.strip_prefix(mid) {
                    return app_named(defs, app).map(|d| Ask::LastProject(Some(d.id.clone())));
                }
            }
        }
    }
    let app = t.strip_prefix("open ").or_else(|| t.strip_prefix("launch ")).or_else(|| t.strip_prefix("start "))?;
    app_named(defs, app).map(|d| Ask::Open(d.id.clone()))
}

pub(crate) fn ago(at: i64) -> String {
    let m = ((secs(SystemTime::now()) - at).max(0) / 60) as u64;
    match m {
        0 => t("just now"),
        1..=59 => tf("{n} min ago", &[("n", &m.to_string())]),
        60..=2879 => tf("{n} h ago", &[("n", &(m / 60).to_string())]),
        _ => tf("{n} days ago", &[("n", &(m / 1440).to_string())]),
    }
}

/// Runs a request (tools::run): the sentence Groovy says.
pub fn run(ask: &Ask) -> Result<String, String> {
    let defs = definitions();
    let def = |id: &str| defs.iter().find(|d| d.id == id);
    match ask {
        Ask::Open(id) => {
            let d = def(id).ok_or_else(|| t("I don't know that app."))?;
            open_app_def(d)?;
            Ok(tf("Opening {app}.", &[("app", &d.name)]))
        }
        Ask::LastProject(id) => {
            let snap = snapshot();
            if let Some(d) = id.as_deref().and_then(def) {
                if d.projects.is_empty() {
                    return Err(tf("Groovy can't list {app}'s projects: {allows}", &[("app", &d.name), ("allows", &d.allows)]));
                }
            }
            let p = snap.projects.iter().find(|p| id.as_ref().is_none_or(|i| &p.app == i)).ok_or_else(|| t("I couldn't find a recent project. Open one in the app once, or add its folder to the app list (Settings → Creative apps)."))?;
            open_project(def(&p.app), Path::new(&p.path))
        }
        Ask::LastExport(id) => {
            let snap = snapshot();
            let e = snap.exports.iter().find(|e| id.as_ref().is_none_or(|i| &e.app == i || e.app.is_empty())).ok_or_else(|| t("I couldn't find an export from the last two weeks in the export folders (Settings → Creative apps)."))?;
            reveal(Path::new(&e.path))?;
            Ok(if e.writing {
                tf("{name} is still being written, in {folder}. I've shown it.", &[("name", &e.name), ("folder", &parent(&e.path))])
            } else {
                tf("Your last export is {name}, {when}, in {folder}. I've shown it.", &[("name", &e.name), ("when", &ago(e.at)), ("folder", &parent(&e.path))])
            })
        }
        Ask::Renders => {
            let snap = snapshot();
            let writing: Vec<&str> = snap.exports.iter().filter(|e| e.writing).map(|e| e.name.as_str()).collect();
            Ok(match (writing.is_empty(), snap.exports.first()) {
                (false, _) => tf("Still being written: {names}.", &[("names", &writing.join(", "))]),
                (true, Some(e)) => tf("Nothing is being written now. The last export is {name}, {when}.", &[("name", &e.name), ("when", &ago(e.at))]),
                (true, None) => t("Nothing is being written now, and there's no recent export."),
            })
        }
    }
}

fn parent(path: &str) -> String {
    Path::new(path).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
}

/// The voice/chat parser, with the definitions loaded.
pub fn parse_said(t: &str) -> Option<Ask> {
    parse(t, &definitions())
}

// ── Commands for the island and Settings ──────────────────────────────────────

/// One look (the tile asks while it is on screen; nothing runs otherwise).
#[tauri::command]
pub async fn creative_state() -> Snapshot {
    tauri::async_runtime::spawn_blocking(snapshot).await.unwrap_or_default()
}

#[tauri::command]
pub async fn creative_open(app: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || run(&Ask::Open(app))).await.map_err(|e| e.to_string())?
}

/// Opens a project or export the last look listed (and nothing else).
#[tauri::command]
pub async fn creative_open_file(path: String) -> Result<String, String> {
    if !allowed(&path) {
        return Err(t("That file isn't in the list any more."));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let defs = definitions();
        let snap_app = definitions_for(&path, &defs);
        open_project(snap_app, Path::new(&path))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The app a listed path belongs to, by its extension.
fn definitions_for<'a>(path: &str, defs: &'a [AppDef]) -> Option<&'a AppDef> {
    let p = path.trim_end_matches(".lnk");
    let ext = Path::new(p).extension().and_then(|x| x.to_str()).unwrap_or_default().to_ascii_lowercase();
    defs.iter().find(|d| d.projects.contains(&ext))
}

#[tauri::command]
pub fn creative_reveal(path: String) -> Result<(), String> {
    if !allowed(&path) {
        return Err(t("That file isn't in the list any more."));
    }
    reveal(Path::new(&path))
}

/// Settings → Edit the app list: makes the owner's list (an example entry) if missing, and shows it.
#[tauri::command]
pub fn creative_edit_list() -> Result<(), String> {
    let p = user_list_path();
    if !p.exists() {
        let example = serde_json::json!({
            "_about": "Your own creative apps for Groovy. Same fields as the built-in list (docs/plans/CREATIVE_APPS.md); an entry with a built-in id replaces it.",
            "apps": [{
                "id": "myapp", "name": "My App", "exe": ["myapp.exe"], "dirs": ["%ProgramFiles%\\My App"],
                "projects": ["myproj"], "exports": ["mp4"], "projectDirs": ["%USERPROFILE%\\Documents\\My App"], "exportDirs": ["%USERPROFILE%\\Videos"],
                "allows": "Projects and exports."
            }]
        });
        std::fs::create_dir_all(p.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
        std::fs::write(&p, serde_json::to_string_pretty(&example).unwrap_or_default()).map_err(|e| e.to_string())?;
    }
    reveal(&p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_list_reads_and_the_owner_adds_or_replaces() {
        let defs = merge(BUILT_IN, None);
        for id in ["filmcraft", "effectcraft", "blender", "resolve", "capcut", "obs"] {
            assert!(defs.iter().any(|d| d.id == id), "{id}");
        }
        let fc = defs.iter().find(|d| d.id == "filmcraft").unwrap();
        assert_eq!(fc.projects, vec!["fcproj"]);
        assert!(defs.iter().all(|d| !d.allows.is_empty()), "Settings says what each allows");
        let user = r#"{ "apps": [ { "id": "FilmCraft", "name": "FilmCraft", "projects": [".FCPROJ"], "exportDirs": ["D:\\Renders"] }, { "id": "krita", "name": "Krita", "projects": ["kra"] }, { "id": "", "name": "no id" } ] }"#;
        let m = merge(BUILT_IN, Some(user));
        assert_eq!(m.len(), defs.len() + 1, "one added, one replaced, a broken one dropped");
        let fc = m.iter().find(|d| d.name == "FilmCraft").unwrap();
        assert_eq!((fc.projects.clone(), fc.export_dirs.clone()), (vec!["fcproj".to_string()], vec!["D:\\Renders".to_string()]));
        assert_eq!(merge(BUILT_IN, Some("not json")).len(), defs.len());
        assert_eq!(merge("[]", Some(r#"[{ "id": "a", "name": "A" }]"#)).len(), 1, "a bare array works too");
    }

    #[test]
    fn variables_expand_or_the_folder_is_skipped() {
        let var = |n: &str| (n == "USERPROFILE").then(|| "C:\\Users\\sam".to_string());
        assert_eq!(expand_vars("%USERPROFILE%\\Videos", &var).as_deref(), Some("C:\\Users\\sam\\Videos"));
        assert_eq!(expand_vars("%NOPE%\\x", &var), None);
        assert_eq!(expand_vars("C:\\tmp", &var).as_deref(), Some("C:\\tmp"));
        assert_eq!(expand_vars("%broken", &var), None);
    }

    #[test]
    fn a_star_picks_the_newest_folder_name() {
        let root = std::env::temp_dir().join(format!("groovy-creative-{}", std::process::id()));
        for v in ["Blender 3.6", "Blender 4.2", "Other"] {
            std::fs::create_dir_all(root.join(v)).unwrap();
        }
        let found = glob_dirs(&format!("{}/Blender*", root.display()));
        assert_eq!(found.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect::<Vec<_>>(), vec!["Blender 4.2", "Blender 3.6"]);
        std::fs::write(root.join("Blender 4.2").join("a.fcproj"), b"x").unwrap();
        std::fs::write(root.join("Blender 4.2").join("b.txt"), b"x").unwrap();
        let mut files = Vec::new();
        files_in(&root, 2, &["fcproj".to_string()], &mut files);
        assert_eq!(files.len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn newest_first_and_growing_files_are_being_written() {
        let it = |name: &str, at: i64, size: u64| Item { app: "fc".into(), path: format!("/v/{name}"), name: name.into(), at, size, writing: false };
        let list = newest(vec![it("a.mp4", 10, 1), it("b.mp4", 30, 1), it("A.mp4", 5, 1), it("c.mp4", 20, 1)], 2);
        assert_eq!(list.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["b.mp4", "c.mp4"]);
        let mut items = vec![it("old.mp4", 1000, 50), it("grows.mp4", 1000, 80), it("fresh.mp4", 1095, 10)];
        let before: HashMap<String, u64> = [("/v/old.mp4".to_string(), 50), ("/v/grows.mp4".to_string(), 40)].into();
        mark_writing(&mut items, &before, 1100);
        assert_eq!(items.iter().map(|i| i.writing).collect::<Vec<_>>(), vec![false, true, true]);
    }

    #[test]
    fn what_the_owner_says() {
        let defs = merge(BUILT_IN, None);
        let p = |s: &str| parse(s, &defs);
        assert_eq!(p("open filmcraft"), Some(Ask::Open("filmcraft".into())));
        assert_eq!(p("launch davinci resolve"), Some(Ask::Open("resolve".into())));
        assert_eq!(p("open obs studio"), Some(Ask::Open("obs".into())));
        assert_eq!(p("open my last effectcraft project"), Some(Ask::LastProject(Some("effectcraft".into()))));
        assert_eq!(p("open my last project in filmcraft"), Some(Ask::LastProject(Some("filmcraft".into()))));
        assert_eq!(p("open my last project"), Some(Ask::LastProject(None)));
        assert_eq!(p("where's my last export?"), Some(Ask::LastExport(None)));
        assert_eq!(p("where is my last filmcraft render"), Some(Ask::LastExport(Some("filmcraft".into()))));
        assert_eq!(p("is my render done?"), Some(Ask::Renders));
        assert_eq!(p("open chrome"), None, "other apps go to the Start menu as before");
        assert_eq!(p("open my last file"), None, "the recent-files command keeps it");
        assert_eq!(p("open my last word project"), None);
    }

    #[test]
    fn only_listed_paths_open() {
        *ALLOWED.lock().unwrap() = Some(["/v/a.mp4".to_string()].into());
        assert!(allowed("/v/a.mp4"));
        assert!(!allowed("/etc/passwd"));
    }
}
