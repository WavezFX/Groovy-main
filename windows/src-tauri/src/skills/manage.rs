// The Skills Manager's Tauri commands. Every change goes through here:
// installs need a preview's token (the user saw the SKILL.md), removals copy the
// skill to `.groovy/skills-trash/` first, updates skip skills the user edited,
// and each change is written to the project's history so it can be undone.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use super::analyze::{self, ProjectProfile};
use super::cli::{self, Installed, Scope};
use super::native::{self, LockEntry, Repo};
use super::recommend::{self, Candidate, Recommendations};
use super::store::{self, HistoryEntry, SourceRecord};

/// Agents Groovy offers to install for; the CLI knows many more.
pub const AGENTS: &[(&str, &str)] = &[
    ("claude-code", "Claude Code"),
    ("codex", "Codex"),
    ("cursor", "Cursor"),
    ("opencode", "OpenCode"),
    ("gemini-cli", "Gemini CLI"),
    ("github-copilot", "GitHub Copilot"),
];

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

fn audit(what: &str, detail: serde_json::Value) {
    if let Ok(conn) = crate::db::conn() {
        crate::tools::audit(&conn, "skills", &detail, what);
    }
}

// ── Status ───────────────────────────────────────────────────────────────────

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub node_version: Option<String>,
    pub node_ok: bool,
    pub node_min: String,
    pub cli_version: String,
    pub agents: Vec<(String, String)>,
    pub platform: String,
    /// Windows Package Manager is there (one of the two ways to install Node.js).
    pub winget: bool,
}

#[tauri::command]
pub async fn skills_status() -> Status {
    let v = tauri::async_runtime::spawn_blocking(cli::node_version).await.ok().flatten();
    let ok = v.as_deref().and_then(cli::parse_node_version).is_some_and(cli::node_new_enough);
    Status {
        node_version: v,
        node_ok: ok,
        node_min: format!("{}.{}", cli::NODE_MIN.0, cli::NODE_MIN.1),
        cli_version: cli::CLI_VERSION.into(),
        agents: AGENTS.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
        platform: if cfg!(windows) { "windows" } else { "linux" }.into(),
        winget: super::node::winget_available(),
    }
}

/// The user chose how to install Node.js and clicked Install: "winget"
/// (Windows asks for approval) or "official" (nodejs.org's installer, checked,
/// then opened for them to click through). Elsewhere, or when neither is
/// possible, nodejs.org's download page opens. "installed" or "opened".
#[tauri::command]
pub async fn skills_install_node(method: Option<String>) -> Result<String, String> {
    #[cfg(windows)]
    {
        let r = match method.as_deref() {
            Some("winget") if super::node::winget_available() => super::node::with_winget().await,
            Some("winget") | Some("official") | None => super::node::with_official_installer().await,
            Some(_) => Err("Unknown way to install Node.js.".into()),
        };
        audit("node install", serde_json::json!({ "with": method, "ok": r.is_ok() }));
        return r.map(|_| "installed".into());
    }
    #[cfg(not(windows))]
    {
        let _ = method;
        crate::platform::open_url("https://nodejs.org/en/download");
        Ok("opened".into())
    }
}

// ── Projects ─────────────────────────────────────────────────────────────────

fn recent_file() -> PathBuf {
    crate::platform::local_dir().join("Skills").join("projects.json")
}

fn load_recent() -> Vec<String> {
    std::fs::read_to_string(recent_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn remember_project(p: &Path) {
    let s = p.to_string_lossy().into_owned();
    let mut v = load_recent();
    v.retain(|x| x != &s);
    v.insert(0, s);
    v.truncate(12);
    let f = recent_file();
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let _ = std::fs::write(f, serde_json::to_string(&v).unwrap_or_default());
}

/// Recent projects, then the Coding Studio's workspaces.
#[tauri::command]
pub fn skills_projects() -> Vec<String> {
    let mut v: Vec<String> = load_recent().into_iter().filter(|p| Path::new(p).is_dir()).collect();
    if let Ok(ws) = crate::studio::studio_workspaces() {
        for w in ws {
            if !v.contains(&w.path) && Path::new(&w.path).is_dir() {
                v.push(w.path);
            }
        }
    }
    v
}

#[tauri::command]
pub async fn skills_pick_project(app: AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title(crate::i18n::t("Pick a project")).pick_folder(move |p| {
        let _ = tx.send(p);
    });
    let Some(p) = rx.await.map_err(|e| e.to_string())? else { return Ok(None) };
    let p = super::project_dir(&p.into_path().map_err(|e| e.to_string())?.to_string_lossy())?;
    remember_project(&p);
    Ok(Some(p.to_string_lossy().into_owned()))
}

// ── Listing ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillView {
    #[serde(flatten)]
    pub installed: Installed,
    /// One or two lines: its frontmatter's description, else a line of its body.
    pub description: String,
    /// The description was made up from the body (the SKILL.md has none).
    pub description_guessed: bool,
    pub skill_md: Option<String>,
    /// The user changed it since Groovy (or the CLI) installed or updated it.
    pub edited: bool,
    pub allowed_tools: Vec<String>,
    /// Files in it that agents may run.
    pub scripts: Vec<String>,
    /// When it was added or last updated (ms): Groovy's record, else its files' dates.
    pub updated_at: Option<u64>,
}

fn home() -> PathBuf {
    crate::platform::home_dir()
}

/// Whether the user changed a skill since it was written: against Groovy's
/// hash, else the CLI's (in its lock); None when neither knows.
fn edited(i: &Installed, state: &store::ProjectState, lock: Option<&LockEntry>) -> Option<bool> {
    let dir = Path::new(&i.path);
    // Every copy Groovy wrote (one per agent folder): a change to any is an edit.
    let copies: Vec<(&String, &String)> = state
        .hashes
        .iter()
        .filter(|(k, _)| Path::new(k.as_str()).file_name() == dir.file_name() && Path::new(k.as_str()).is_dir())
        .collect();
    if !copies.is_empty() {
        return Some(copies.iter().any(|(k, h)| store::hash_dir(Path::new(k.as_str())).as_deref() != Some(h.as_str())));
    }
    let want = lock.and_then(|l| l.computed_hash.as_deref())?;
    Some(native::cli_hash(dir).as_deref() != Some(want))
}

fn describe(mut i: Installed, state: &store::ProjectState, lock: &std::collections::BTreeMap<String, LockEntry>) -> SkillView {
    let dir = PathBuf::from(&i.path);
    let md = dir.join("SKILL.md");
    let text = std::fs::read_to_string(&md).unwrap_or_default();
    let fm = super::frontmatter(&text).unwrap_or_default();
    let record = state.sources.get(&i.name);
    if i.source.is_none() {
        if let Some(r) = record {
            i.source = Some(r.source.clone());
            i.source_type = Some("github".into());
            i.source_url = Some(format!("https://github.com/{}", r.source));
        }
    }
    let (description, guessed) = match fm.description {
        Some(d) => (super::cut(&d, 300), false),
        None => (super::fallback_description(&text), true),
    };
    let mut scripts = Vec::new();
    let mut stack = vec![dir.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                if stack.len() < 50 {
                    stack.push(p);
                }
            } else if let Ok(rel) = p.strip_prefix(&dir) {
                let rel = rel.to_string_lossy().replace('\\', "/");
                if super::is_script(&rel) && scripts.len() < 20 {
                    scripts.push(rel);
                }
            }
        }
    }
    scripts.sort();
    let updated_at = record.map(|r| r.at).or_else(|| native::changed_at(&dir));
    SkillView {
        description,
        description_guessed: guessed,
        skill_md: md.is_file().then(|| md.to_string_lossy().into_owned()),
        edited: edited(&i, state, lock.get(&i.name)).unwrap_or(false),
        allowed_tools: fm.allowed_tools,
        scripts,
        updated_at,
        installed: i,
    }
}

/// The skills on disk (no Node.js needed).
fn list_blocking(project: &Path, scope: Scope) -> Result<Vec<Installed>, String> {
    Ok(native::list(project, scope, &home()))
}

fn scope_lock(project: &Path, scope: Scope) -> std::collections::BTreeMap<String, LockEntry> {
    match scope {
        Scope::Project => native::read_lock(&native::lock_path(project)),
        Scope::Global => native::read_lock(&native::global_lock_path(&home())),
    }
}

#[tauri::command]
pub async fn skills_list(project: String, scope: Option<Scope>) -> Result<Vec<SkillView>, String> {
    let project = super::project_dir(&project)?;
    let scope = scope.unwrap_or_default();
    blocking(move || {
        let list = list_blocking(&project, scope)?;
        let state = store::load(&project);
        let lock = scope_lock(&project, scope);
        Ok(list.into_iter().map(|i| describe(i, &state, &lock)).collect())
    })
    .await
}

// ── Search and preview ───────────────────────────────────────────────────────

#[tauri::command]
pub async fn skills_search(query: String) -> Result<Vec<Candidate>, String> {
    let q: String = query.trim().chars().take(100).collect();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    recommend::search(&q, 20).await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub source: String,
    pub skill: String,
    /// Where the SKILL.md was read, to show the user.
    pub url: String,
    pub content: String,
    pub frontmatter: super::Frontmatter,
    /// Other files of the skill, and which of them agents may run.
    pub files: Vec<String>,
    pub scripts: Vec<String>,
    pub installs: Option<u64>,
    /// Hand back to skills_install: proof the user was shown this.
    pub token: String,
}

/// Tokens of the previews shown, by token: (source, skill).
static PREVIEWS: Mutex<Option<HashMap<String, (String, String)>>> = Mutex::new(None);

fn remember_preview(source: &str, skill: &str, content: &str) -> String {
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    ctx.update(source.as_bytes());
    ctx.update(&[0]);
    ctx.update(skill.as_bytes());
    ctx.update(&[0]);
    ctx.update(content.as_bytes());
    ctx.update(&store::now_ms().to_le_bytes());
    let token = super::hex(ctx.finish().as_ref());
    let mut map = PREVIEWS.lock().unwrap();
    let map = map.get_or_insert_with(HashMap::new);
    if map.len() > 200 {
        map.clear();
    }
    map.insert(token.clone(), (source.to_string(), skill.to_string()));
    token
}

fn previewed(token: &str, source: &str, skill: &str) -> bool {
    PREVIEWS.lock().unwrap().as_ref().and_then(|m| m.get(token)).is_some_and(|(s, k)| s == source && k == skill)
}

/// In a repository's file list, the folder of `skill` (the one whose SKILL.md
/// sits in a folder named after it, or whose frontmatter we can't see yet: the
/// best path match), under `sub`.
pub fn find_skill_dir(paths: &[String], skill: &str, sub: &str) -> Option<String> {
    let sub = sub.trim_matches('/');
    let mut best: Option<&String> = None;
    for p in paths.iter().filter(|p| p.ends_with("SKILL.md")) {
        if !sub.is_empty() && !p.starts_with(sub) {
            continue;
        }
        let dir = p.trim_end_matches("SKILL.md").trim_end_matches('/');
        let name = dir.rsplit('/').next().unwrap_or("");
        if name == skill {
            if best.is_none_or(|b| p.len() < b.len()) {
                best = Some(p);
            }
        } else if dir == sub && best.is_none() {
            // A source that points at one skill's folder.
            best = Some(p);
        }
    }
    best.map(|p| p.trim_end_matches("SKILL.md").trim_end_matches('/').to_string())
}

async fn github_preview(repo: &Repo, skill: &str) -> Result<(String, String, Vec<String>), String> {
    let entries = native::tree(repo, false).await?;
    let paths: Vec<String> = entries.iter().filter(|e| e.blob).map(|e| e.path.clone()).collect();
    let dir = find_skill_dir(&paths, skill, &repo.sub).ok_or_else(|| format!("No skill named {skill} in {}.", repo.slug()))?;
    let md_path = if dir.is_empty() { "SKILL.md".to_string() } else { format!("{dir}/SKILL.md") };
    let content = String::from_utf8_lossy(&native::fetch_all(repo, vec![md_path.clone()]).await?.remove(0)).into_owned();
    if content.len() > 1_000_000 {
        return Err("This SKILL.md is too large to show.".into());
    }
    let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
    let files: Vec<String> = paths.iter().filter_map(|p| p.strip_prefix(&prefix).map(String::from)).filter(|p| p != "SKILL.md").take(200).collect();
    Ok((format!("https://github.com/{}/blob/{}/{md_path}", repo.slug(), repo.reference), content, files))
}

/// The folder of a local source holding `skill`.
fn local_skill_dir(source: &str, skill: &str) -> Result<PathBuf, String> {
    let root = PathBuf::from(source);
    if !root.is_absolute() || !root.is_dir() {
        return Err("Only GitHub sources and local folders can be previewed.".into());
    }
    let candidates = [root.join(skill), root.join("skills").join(skill), root.join(".claude/skills").join(skill), root.clone()];
    candidates.into_iter().find(|p| p.join("SKILL.md").is_file()).ok_or_else(|| format!("No skill named {skill} in {source}."))
}

fn local_preview(source: &str, skill: &str) -> Result<(String, String, Vec<String>), String> {
    let skill_dir = local_skill_dir(source, skill)?;
    let md = skill_dir.join("SKILL.md");
    let dir = skill_dir.as_path();
    let content = std::fs::read_to_string(&md).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(rel) = p.strip_prefix(dir) {
                let rel = rel.to_string_lossy().replace('\\', "/");
                if rel != "SKILL.md" && files.len() < 200 {
                    files.push(rel);
                }
            }
        }
    }
    files.sort();
    Ok((md.to_string_lossy().into_owned(), content, files))
}

#[tauri::command]
pub async fn skills_preview(source: String, skill: String, installs: Option<u64>) -> Result<Preview, String> {
    if !cli::valid_source(&source) || !cli::valid_skill(&skill) {
        return Err("Not a valid skill.".into());
    }
    let (url, content, files) = match native::parse_repo(&source) {
        Some(repo) => github_preview(&repo, &skill).await?,
        None => {
            let (s, k) = (source.clone(), skill.clone());
            blocking(move || local_preview(&s, &k)).await?
        }
    };
    let frontmatter = super::frontmatter(&content).unwrap_or_default();
    let scripts = files.iter().filter(|f| super::is_script(f)).cloned().collect();
    let token = remember_preview(&source, &skill, &content);
    Ok(Preview { source, skill, url, content, frontmatter, files, scripts, installs, token })
}

/// What « Add from GitHub » found in a repository.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoScan {
    /// "owner/repo"
    pub repo: String,
    pub reference: String,
    pub folder: String,
    pub skills: Vec<Preview>,
    /// How many skills the repository has in all (only the first 40 are shown).
    pub total: usize,
}

/// Looks for skills in a GitHub repository (or one of its folders), with each
/// one's SKILL.md, files and scripts, ready to install. No token needed.
#[tauri::command]
pub async fn skills_scan_repo(input: String) -> Result<RepoScan, String> {
    let repo = native::parse_repo(&input).ok_or("Type a GitHub repository as owner/repo, or paste its link.")?;
    let (found, total) = native::scan(&repo).await?;
    let skills = found
        .into_iter()
        .filter(|f| cli::valid_skill(&f.name))
        .map(|f| {
            let source = repo.source_for(&f.dir);
            let frontmatter = super::frontmatter(&f.content).unwrap_or_default();
            let scripts = f.files.iter().filter(|x| super::is_script(x)).cloned().collect();
            let md = if f.dir.is_empty() { "SKILL.md".to_string() } else { format!("{}/SKILL.md", f.dir) };
            let token = remember_preview(&source, &f.name, &f.content);
            Preview {
                url: format!("https://github.com/{}/blob/{}/{md}", repo.slug(), repo.reference),
                source, skill: f.name, content: f.content, frontmatter, files: f.files, scripts, installs: None, token,
            }
        })
        .collect();
    Ok(RepoScan { repo: repo.slug(), reference: repo.reference.clone(), folder: repo.sub.clone(), skills, total })
}

/// Whether a token for private repositories is saved: the Skills page's own,
/// or the GitHub integration's (used when there's no own one).
#[tauri::command]
pub fn skills_token_present() -> serde_json::Value {
    serde_json::json!({ "own": crate::secrets::present("skills-github-token"), "github": crate::secrets::present("github-token") })
}

// ── Install, remove, update ──────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallRequest {
    pub project: String,
    pub source: String,
    pub skills: Vec<String>,
    #[serde(default)]
    pub agents: Vec<String>,
    #[serde(default)]
    pub scope: Scope,
    /// One per skill, from skills_preview.
    pub tokens: Vec<String>,
}

fn record_hashes(project: &Path, state: &mut store::ProjectState, scope: Scope, names: &[String]) {
    if let Ok(list) = list_blocking(project, scope) {
        for i in list.into_iter().filter(|i| names.contains(&i.name)) {
            if let Some(h) = store::hash_dir(Path::new(&i.path)) {
                state.hashes.insert(i.path, h);
            }
        }
    }
}

/// The agents' folders (in the project) a skill is written to, once each.
fn target_dirs(project: &Path, agents: &[String]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    for a in agents {
        let d = project.join(native::agent_dir(a));
        if !v.contains(&d) {
            v.push(d);
        }
    }
    v
}

/// Writes a skill's files into each folder and records it: Groovy's hash and
/// source, and the CLI's lock entry (with the CLI's folder hash).
fn write_installed(project: &Path, name: &str, dirs: &[PathBuf], files: &[(String, Vec<u8>)], record: Option<SourceRecord>, mut lock: LockEntry, state: &mut store::ProjectState) -> Result<(), String> {
    for d in dirs {
        let target = d.join(name);
        native::write_skill(&target, files)?;
        if let Some(h) = store::hash_dir(&target) {
            state.hashes.insert(target.to_string_lossy().into_owned(), h);
        }
    }
    if let Some(first) = dirs.first() {
        lock.computed_hash = native::cli_hash(&first.join(name));
    }
    native::lock_set(project, name, Some(&lock))?;
    match record {
        Some(r) => {
            state.sources.insert(name.to_string(), r);
        }
        None => {
            state.sources.remove(name);
        }
    }
    Ok(())
}

/// Adds one previewed skill without Node.js: from GitHub (the folder the
/// preview showed) or from a folder on this PC.
async fn install_native(project: &Path, source: &str, skill: &str, agents: &[String]) -> Result<String, String> {
    let dirs = target_dirs(project, agents);
    let (files, record, lock) = match native::parse_repo(source) {
        Some(repo) => {
            let entries = native::tree(&repo, false).await?;
            let paths: Vec<String> = entries.iter().filter(|e| e.blob).map(|e| e.path.clone()).collect();
            let dir = find_skill_dir(&paths, skill, &repo.sub).ok_or_else(|| format!("No skill named {skill} in {}.", repo.slug()))?;
            let (files, sha) = native::download(&repo, &dir, false).await?;
            let md = if dir.is_empty() { "SKILL.md".to_string() } else { format!("{dir}/SKILL.md") };
            let record = SourceRecord { source: repo.slug(), reference: repo.reference.clone(), dir, tree_sha: sha, at: store::now_ms() };
            let lock = LockEntry {
                source: repo.slug(),
                reference: (repo.reference != "HEAD").then(|| repo.reference.clone()),
                source_type: "github".into(),
                skill_path: Some(md),
                ..Default::default()
            };
            (files, Some(record), lock)
        }
        None => {
            let (s, k) = (source.to_string(), skill.to_string());
            let files = blocking(move || native::read_folder(&local_skill_dir(&s, &k)?)).await?;
            (files, None, LockEntry { source: source.to_string(), source_type: "local".into(), ..Default::default() })
        }
    };
    let (p, name) = (project.to_path_buf(), skill.to_string());
    blocking(move || {
        let mut state = store::load(&p);
        write_installed(&p, &name, &dirs, &files, record, lock, &mut state)?;
        store::save(&p, &state)?;
        Ok(dirs.first().map(|d| d.join(&name).to_string_lossy().into_owned()).unwrap_or_default())
    })
    .await
}

#[tauri::command]
pub async fn skills_install(app: AppHandle, request: InstallRequest) -> Result<Vec<cli::AddResult>, String> {
    let project = super::project_dir(&request.project)?;
    if request.tokens.len() != request.skills.len()
        || !request.skills.iter().zip(&request.tokens).all(|(s, t)| previewed(t, &request.source, s))
    {
        return Err("Look at each skill before installing it.".into());
    }
    if !cli::valid_source(&request.source) || !request.skills.iter().all(|s| cli::valid_skill(s)) {
        return Err("Not a valid skill.".into());
    }
    if request.scope == Scope::Global {
        return Err("Skills are added to a project here.".into());
    }
    let agents: Vec<String> = if request.agents.is_empty() { vec!["claude-code".to_string()] } else { request.agents.clone() };
    if let Some(bad) = agents.iter().find(|a| !AGENTS.iter().any(|(id, _)| id == a)) {
        return Err(format!("Not an agent Groovy knows: {bad}"));
    }
    let mut results = Vec::new();
    let mut installed = Vec::new();
    for skill in &request.skills {
        match install_native(&project, &request.source, skill, &agents).await {
            Ok(path) => {
                installed.push(skill.clone());
                results.push(cli::AddResult { name: Some(skill.clone()), status: "installed".into(), path: Some(path), reason: None, error: None });
            }
            Err(e) => results.push(cli::AddResult { name: Some(skill.clone()), status: "failed".into(), path: None, reason: None, error: Some(e) }),
        }
    }
    if !installed.is_empty() {
        let (p, source, agents) = (project.clone(), request.source.clone(), agents.clone());
        blocking(move || {
            let mut state = store::load(&p);
            state.record(HistoryEntry {
                at: store::now_ms(), action: "install".into(), skills: installed, source: Some(source),
                agents, global: false, backups: vec![], previous: None, undone: false,
            });
            store::save(&p, &state)
        })
        .await?;
    }
    remember_project(&project);
    audit("skills installed", serde_json::json!({ "project": project, "source": request.source, "skills": request.skills }));
    let _ = app.emit("skills-changed", project.to_string_lossy());
    Ok(results)
}

/// Removes skills from every agent folder (copies kept in the project's
/// skills trash first) and from the CLI's lock. Returns (copy, original) pairs.
fn remove_blocking(project: &Path, skills: &[String], _agents: &[String], scope: Scope, record: bool) -> Result<Vec<(String, String)>, String> {
    if let Some(bad) = skills.iter().find(|s| !cli::valid_skill(s)) {
        return Err(format!("Not a valid skill name: {bad}"));
    }
    let home = home();
    let stamp = store::now_ms();
    let mut backups = Vec::new();
    let mut lock_before: Option<String> = None;
    for name in skills {
        let locs = native::locations(project, scope, &home, name);
        for (i, loc) in locs.iter().enumerate() {
            let to = store::trash(project).join(stamp.to_string()).join(i.to_string()).join(name);
            store::copy_dir(loc, &to)?;
            backups.push((to.to_string_lossy().into_owned(), loc.to_string_lossy().into_owned()));
        }
        for loc in &locs {
            native::remove_path(loc)?;
        }
        if scope == Scope::Project {
            let before = native::lock_set(project, name, None)?;
            if lock_before.is_none() {
                lock_before = before;
            }
        }
    }
    let mut state = store::load(project);
    for (_, original) in &backups {
        state.hashes.remove(original);
    }
    if record {
        state.record(HistoryEntry {
            at: stamp, action: "remove".into(), skills: skills.to_vec(), source: None, agents: vec![],
            global: scope == Scope::Global, backups: backups.clone(),
            previous: lock_before.map(|t| (native::lock_path(project).to_string_lossy().into_owned(), t)), undone: false,
        });
    }
    store::save(project, &state)?;
    Ok(backups)
}

#[tauri::command]
pub async fn skills_remove(app: AppHandle, project: String, skills: Vec<String>, agents: Option<Vec<String>>, scope: Option<Scope>) -> Result<(), String> {
    let project = super::project_dir(&project)?;
    let (p, s) = (project.clone(), skills.clone());
    blocking(move || remove_blocking(&p, &s, &agents.unwrap_or_default(), scope.unwrap_or_default(), true).map(|_| ())).await?;
    audit("skills removed", serde_json::json!({ "project": project, "skills": skills }));
    let _ = app.emit("skills-changed", project.to_string_lossy());
    Ok(())
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReport {
    pub updated: Vec<String>,
    /// Skipped: the user edited them (or nobody knows whether they did).
    pub kept: Vec<String>,
    /// Already the newest.
    pub current: Vec<String>,
    /// Added by the skills CLI from outside GitHub: they need Node.js to update.
    pub needs_node: Vec<String>,
    /// (skill, reason)
    pub failed: Vec<(String, String)>,
    pub output: String,
}

/// Where an installed skill can be updated from on GitHub: the repository,
/// its folder there, and the folder's sha when Groovy wrote it (None: written
/// by the CLI, so not known).
fn github_origin(name: &str, state: &store::ProjectState, lock: Option<&LockEntry>) -> Option<(Repo, String, Option<String>)> {
    if let Some(r) = state.sources.get(name) {
        let mut repo = native::parse_repo(&r.source)?;
        repo.reference = r.reference.clone();
        repo.sub = r.dir.clone();
        return Some((repo, r.dir.clone(), Some(r.tree_sha.clone()).filter(|s| !s.is_empty())));
    }
    let l = lock?;
    if l.source_type != "github" {
        return None;
    }
    let mut repo = native::parse_repo(&l.source)?;
    if let Some(r) = &l.reference {
        repo.reference = r.clone();
    }
    let dir = l.skill_path.as_deref()?.strip_suffix("SKILL.md")?.trim_end_matches('/').to_string();
    repo.sub = dir.clone();
    Some((repo, dir, None))
}

/// Whether updating may overwrite this skill: unchanged since it was written.
fn clean(i: &Installed, state: &store::ProjectState, lock: Option<&LockEntry>) -> bool {
    edited(i, state, lock) == Some(false)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub name: String,
    /// "current", "available", "unknown" (Update fetches the newest anyway),
    /// "gone" (no longer in its repository), "node" (needs the skills CLI),
    /// "local" (made here: nothing to update from), "error".
    pub state: String,
    pub edited: bool,
    pub detail: Option<String>,
}

/// Asks GitHub, once per repository, whether each skill has a newer version.
#[tauri::command]
pub async fn skills_check_updates(project: String) -> Result<Vec<UpdateInfo>, String> {
    let project = super::project_dir(&project)?;
    let p = project.clone();
    let (list, state, lock) = blocking(move || Ok((list_blocking(&p, Scope::Project)?, store::load(&p), scope_lock(&p, Scope::Project)))).await?;
    let mut trees: std::collections::HashMap<String, Result<Vec<native::Entry>, String>> = std::collections::HashMap::new();
    let mut out = Vec::new();
    for i in &list {
        let l = lock.get(&i.name);
        let edited = edited(i, &state, l).unwrap_or(false);
        let info = |s: &str, detail: Option<String>| UpdateInfo { name: i.name.clone(), state: s.into(), edited, detail };
        let Some((repo, dir, sha)) = github_origin(&i.name, &state, l) else {
            out.push(info(if l.is_some_and(|l| l.source_type != "local") { "node" } else { "local" }, None));
            continue;
        };
        let key = format!("{}@{}", repo.slug(), repo.reference);
        if !trees.contains_key(&key) {
            trees.insert(key.clone(), native::tree(&repo, true).await);
        }
        match &trees[&key] {
            Err(e) => out.push(info("error", Some(e.clone()))),
            Ok(entries) => match (native::dir_sha(entries, &dir), sha) {
                (None, _) => out.push(info("gone", None)),
                (Some(now), Some(was)) => out.push(info(if now == was { "current" } else { "available" }, None)),
                (Some(_), None) => out.push(info("unknown", None)),
            },
        }
    }
    Ok(out)
}

/// Updates the project's skills (all, or `skills`) from GitHub, except those
/// the user edited unless they're listed in `overwrite`. The old versions go
/// to the skills trash, so Undo brings them back.
#[tauri::command]
pub async fn skills_update(app: AppHandle, project: String, overwrite: Option<Vec<String>>, scope: Option<Scope>, skills: Option<Vec<String>>) -> Result<UpdateReport, String> {
    let project = super::project_dir(&project)?;
    if scope.unwrap_or_default() == Scope::Global {
        return Err("Skills are updated per project here.".into());
    }
    let overwrite = overwrite.unwrap_or_default();
    let p = project.clone();
    let (list, state, lock) = blocking(move || Ok((list_blocking(&p, Scope::Project)?, store::load(&p), scope_lock(&p, Scope::Project)))).await?;
    let mut report = UpdateReport::default();
    let mut via_cli = Vec::new();
    let mut jobs = Vec::new();
    for i in list.iter().filter(|i| skills.as_ref().is_none_or(|s| s.contains(&i.name))) {
        let l = lock.get(&i.name);
        let origin = github_origin(&i.name, &state, l);
        if origin.is_none() && !l.is_some_and(|l| l.source_type != "local") {
            continue; // made here: nothing to update from
        }
        if !clean(i, &state, l) && !overwrite.contains(&i.name) {
            report.kept.push(i.name.clone());
            continue;
        }
        match origin {
            Some(o) => jobs.push((i.clone(), o)),
            None => via_cli.push(i.name.clone()),
        }
    }
    let stamp = store::now_ms();
    let mut backups = Vec::new();
    for (i, (repo, dir, sha)) in jobs {
        let (files, now_sha) = match native::download(&repo, &dir, false).await {
            Ok(x) => x,
            Err(e) => {
                report.failed.push((i.name.clone(), e));
                continue;
            }
        };
        if sha.as_deref() == Some(now_sha.as_str()) {
            report.current.push(i.name.clone());
            continue;
        }
        let (p, name) = (project.clone(), i.name.clone());
        let record = SourceRecord { source: repo.slug(), reference: repo.reference.clone(), dir: dir.clone(), tree_sha: now_sha, at: store::now_ms() };
        let mut lock_entry = lock.get(&i.name).cloned().unwrap_or_else(|| LockEntry { source: repo.slug(), source_type: "github".into(), ..Default::default() });
        lock_entry.skill_path = Some(if dir.is_empty() { "SKILL.md".into() } else { format!("{dir}/SKILL.md") });
        let n = backups.len();
        let done = blocking(move || {
            let locs = native::locations(&p, Scope::Project, &home(), &name);
            let mut saved = Vec::new();
            for (k, loc) in locs.iter().enumerate() {
                let to = store::trash(&p).join(format!("{stamp}-update")).join((n + k).to_string()).join(&name);
                store::copy_dir(loc, &to)?;
                saved.push((to.to_string_lossy().into_owned(), loc.to_string_lossy().into_owned()));
            }
            let dirs: Vec<PathBuf> = locs.iter().filter_map(|l| l.parent().map(Path::to_path_buf)).collect();
            let mut state = store::load(&p);
            write_installed(&p, &name, &dirs, &files, Some(record), lock_entry, &mut state)?;
            store::save(&p, &state)?;
            Ok(saved)
        })
        .await;
        match done {
            Ok(saved) => {
                backups.extend(saved);
                report.updated.push(i.name.clone());
            }
            Err(e) => report.failed.push((i.name.clone(), e)),
        }
    }
    if !via_cli.is_empty() {
        let node_ok = cli::node_version().and_then(|v| cli::parse_node_version(&v)).is_some_and(cli::node_new_enough);
        if node_ok {
            let (p, names) = (project.clone(), via_cli.clone());
            match blocking(move || cli::run(&p, &cli::update_args(&names, Scope::Project)?)).await {
                Ok(out) => {
                    report.output = cli::strip_ansi(&out.stdout).chars().take(4000).collect();
                    let (p, names) = (project.clone(), via_cli.clone());
                    blocking(move || {
                        let mut state = store::load(&p);
                        record_hashes(&p, &mut state, Scope::Project, &names);
                        store::save(&p, &state)
                    })
                    .await?;
                    report.updated.extend(via_cli);
                }
                Err(e) => report.failed.extend(via_cli.into_iter().map(|n| (n, e.clone()))),
            }
        } else {
            report.needs_node = via_cli;
        }
    }
    if !report.updated.is_empty() {
        let (p, updated, b) = (project.clone(), report.updated.clone(), backups);
        blocking(move || {
            let mut state = store::load(&p);
            state.record(HistoryEntry {
                at: stamp, action: "update".into(), skills: updated, source: None, agents: vec![],
                global: false, backups: b, previous: None, undone: false,
            });
            store::save(&p, &state)
        })
        .await?;
    }
    audit("skills updated", serde_json::json!({ "project": project, "updated": report.updated, "kept": report.kept }));
    let _ = app.emit("skills-changed", project.to_string_lossy());
    Ok(report)
}

/// Undoes the last install, removal or save.
#[tauri::command]
pub async fn skills_undo(app: AppHandle, project: String) -> Result<String, String> {
    let project = super::project_dir(&project)?;
    let p = project.clone();
    let what = blocking(move || undo_blocking(&p)).await?;
    let _ = app.emit("skills-changed", project.to_string_lossy());
    Ok(what)
}

fn undo_blocking(p: &Path) -> Result<String, String> {
    let p = p.to_path_buf();
    {
        let mut state = store::load(&p);
        let Some(entry) = state.last_undoable().cloned() else { return Err("Nothing to undo.".to_string()) };
        let scope = if entry.global { Scope::Global } else { Scope::Project };
        match entry.action.as_str() {
            "install" => {
                remove_blocking(&p, &entry.skills, &entry.agents, scope, false)?;
            }
            "remove" => {
                for (backup, original) in &entry.backups {
                    store::copy_dir(Path::new(backup), Path::new(original))?;
                }
                // The CLI's lock as it was before.
                if let Some((file, text)) = &entry.previous {
                    if Path::new(file) == native::lock_path(&p) {
                        std::fs::write(file, text).map_err(|e| e.to_string())?;
                    }
                }
            }
            "update" => {
                for (backup, original) in &entry.backups {
                    let original = Path::new(original);
                    if std::fs::symlink_metadata(original).is_ok() {
                        native::remove_path(original)?;
                    }
                    store::copy_dir(Path::new(backup), original)?;
                }
                for name in &entry.skills {
                    state.sources.remove(name);
                }
                store::save(&p, &state)?;
            }
            "save" => {
                let (file, previous) = entry.previous.clone().ok_or("Nothing to undo.")?;
                let path = super::editable_path(&file, Some(&p.to_string_lossy()))?;
                std::fs::write(path, previous).map_err(|e| e.to_string())?;
            }
            _ => return Err("Nothing to undo.".into()),
        }
        let mut state2 = store::load(&p);
        if let Some(e) = state2.history.iter_mut().rev().find(|h| h.at == entry.at && h.action == entry.action) {
            e.undone = true;
        }
        state = state2;
        store::save(&p, &state)?;
        Ok(entry.action)
    }
}

/// A new skill in the project (`<project>/.claude/skills/<name>/SKILL.md`),
/// from Groovy's template (no Node.js needed).
#[tauri::command]
pub async fn skills_init(app: AppHandle, project: String, name: String) -> Result<String, String> {
    let project = super::project_dir(&project)?;
    if !cli::valid_skill(&name) || name != native::sanitize_name(&name) {
        return Err(format!("Not a valid skill name: {name} (lower case, digits and dashes)"));
    }
    let dir = project.join(native::CLAUDE_DIR).join(&name);
    let target = dir.join("SKILL.md");
    if dir.exists() {
        return Err(format!("{name} already exists."));
    }
    native::write_skill(&dir, &[("SKILL.md".into(), native::template(&name).into_bytes())])?;
    let mut state = store::load(&project);
    state.record(HistoryEntry {
        at: store::now_ms(), action: "create".into(), skills: vec![name], source: None, agents: vec![], global: false,
        backups: vec![], previous: None, undone: false,
    });
    store::save(&project, &state)?;
    let _ = app.emit("skills-changed", project.to_string_lossy());
    Ok(target.to_string_lossy().into_owned())
}

/// A customised copy of an installed skill, as the project's own
/// (`.claude/skills/<name>-groovy`): updates no longer touch it.
#[tauri::command]
pub async fn skills_fork(app: AppHandle, project: String, skill: String, scope: Option<Scope>) -> Result<String, String> {
    let project = super::project_dir(&project)?;
    if !cli::valid_skill(&skill) {
        return Err("Not a valid skill.".into());
    }
    let p = project.clone();
    let path = blocking(move || {
        let list = list_blocking(&p, scope.unwrap_or_default())?;
        let i = list.iter().find(|i| i.name == skill).ok_or("This skill is not installed.")?;
        let name = format!("{skill}-groovy");
        let to = p.join(".claude").join("skills").join(&name);
        store::copy_dir(Path::new(&i.path), &to)?;
        let md = to.join("SKILL.md");
        if let Ok(text) = std::fs::read_to_string(&md) {
            let renamed = text.replacen(&format!("name: {skill}"), &format!("name: {name}"), 1);
            std::fs::write(&md, renamed).map_err(|e| e.to_string())?;
        }
        let mut state = store::load(&p);
        state.record(HistoryEntry {
            at: store::now_ms(), action: "fork".into(), skills: vec![name], source: i.source.clone(), agents: vec![],
            global: false, backups: vec![], previous: None, undone: false,
        });
        store::save(&p, &state)?;
        Ok(md.to_string_lossy().into_owned())
    })
    .await?;
    let _ = app.emit("skills-changed", project.to_string_lossy());
    Ok(path)
}

// ── Editing ──────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn skills_read(path: String, project: Option<String>) -> Result<String, String> {
    let p = super::editable_path(&path, project.as_deref())?;
    std::fs::read_to_string(p).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn skills_save(app: AppHandle, path: String, content: String, project: Option<String>) -> Result<(), String> {
    let p = super::editable_path(&path, project.as_deref())?;
    if p.file_name().is_some_and(|n| n == "SKILL.md") {
        super::check_skill_md(&content)?;
    }
    if content.len() > 1_000_000 {
        return Err("This file is too large.".into());
    }
    let previous = std::fs::read_to_string(&p).unwrap_or_default();
    std::fs::write(&p, &content).map_err(|e| e.to_string())?;
    if let Some(project) = project.as_deref().map(super::project_dir).transpose()? {
        let mut state = store::load(&project);
        state.record(HistoryEntry {
            at: store::now_ms(), action: "save".into(), skills: vec![], source: None, agents: vec![], global: false,
            backups: vec![], previous: Some((p.to_string_lossy().into_owned(), previous)), undone: false,
        });
        store::save(&project, &state)?;
        let _ = app.emit("skills-changed", project.to_string_lossy());
    }
    Ok(())
}

// ── Analysis and recommendations ─────────────────────────────────────────────

#[tauri::command]
pub async fn skills_analyze(project: String) -> Result<ProjectProfile, String> {
    let project = super::project_dir(&project)?;
    remember_project(&project);
    blocking(move || Ok(analyze::analyze(&project))).await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecommendationsView {
    #[serde(flatten)]
    pub recs: Recommendations,
    pub dismissed: Vec<String>,
    pub can_undo: bool,
    pub ai: bool,
}

async fn compute(project: &Path) -> Result<Recommendations, String> {
    let p = project.to_path_buf();
    let (profile, installed) = blocking(move || {
        let profile = analyze::analyze(&p);
        let list = list_blocking(&p, Scope::Project).unwrap_or_default();
        let installed: Vec<(Installed, String)> = list
            .into_iter()
            .map(|i| {
                let text = std::fs::read_to_string(Path::new(&i.path).join("SKILL.md")).unwrap_or_default();
                let d = super::frontmatter(&text).and_then(|f| f.description).unwrap_or_default();
                (i, d)
            })
            .collect();
        Ok((profile, installed))
    })
    .await?;
    let recs = recommend::recommend(&profile, &installed).await;
    let mut state = store::load(project);
    state.profile_hash = profile.hash.clone();
    state.recommendations = Some(recs.clone());
    store::save(project, &state)?;
    Ok(recs)
}

/// The saved recommendations, or new ones when `refresh` or the project's
/// manifests changed.
#[tauri::command]
pub async fn skills_recommendations(project: String, refresh: Option<bool>) -> Result<RecommendationsView, String> {
    let project = super::project_dir(&project)?;
    let mut state = store::load(&project);
    let p = project.clone();
    let hash = blocking(move || Ok(analyze::manifest_hash(&p))).await?;
    let recs = match (&state.recommendations, refresh.unwrap_or(false) || state.profile_hash != hash) {
        (Some(r), false) => r.clone(),
        _ => {
            let r = compute(&project).await?;
            state = store::load(&project);
            r
        }
    };
    let can_undo = state.clone().last_undoable().is_some();
    Ok(RecommendationsView { recs, dismissed: state.dismissed, can_undo, ai: crate::brain_ai::available() })
}

#[tauri::command]
pub fn skills_dismiss(project: String, id: String) -> Result<(), String> {
    let project = super::project_dir(&project)?;
    let mut state = store::load(&project);
    if !state.dismissed.contains(&id) {
        state.dismissed.push(id);
    }
    store::save(&project, &state)
}

/// An agent session started in `cwd` (hooks): when Groovy already manages this
/// project and its manifests changed, analyse it again and, for new confident
/// recommendations, show a quiet bubble — never during a dictation or a call.
#[tauri::command]
pub async fn skills_session_started(app: AppHandle, cwd: String) -> Result<(), String> {
    let Ok(project) = super::project_dir(&cwd) else { return Ok(()) };
    if !store::exists(&project) {
        return Ok(());
    }
    let state = store::load(&project);
    let p = project.clone();
    let hash = blocking(move || Ok(analyze::manifest_hash(&p))).await?;
    if hash == state.profile_hash {
        return Ok(());
    }
    let recs = compute(&project).await?;
    let mut state = store::load(&project);
    let fresh: Vec<String> = recs
        .install
        .iter()
        .filter(|r| r.confidence >= 0.7)
        .map(|r| r.id())
        .filter(|id| !state.dismissed.contains(id) && !state.announced.contains(id))
        .collect();
    if fresh.is_empty() || crate::flow::live::dictating(&app) || crate::notes::is_recording(&app) {
        return Ok(());
    }
    let name = project.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let text = crate::i18n::tf("{0} skills could help {1}", &[("0", &fresh.len().to_string()), ("1", &name)]);
    crate::flow::live::announce(&app, "bolt", "#22D3EE", text, Some((crate::i18n::t("Review"), "openSkills")), 10);
    state.announced.extend(fresh);
    store::save(&project, &state)
}

// ── « Hey Groovy » ────────────────────────────────────────────────────────────

/// The `skills` voice tool. Searching, listing and recommending answer at once;
/// install and remove never act from the voice: the Control Centre opens on
/// the skill, with its SKILL.md, for the user to confirm with a click.
pub fn voice_tool(app: &AppHandle, input: &serde_json::Value) -> (String, bool) {
    let action = input["action"].as_str().unwrap_or("");
    let project = skills_projects().into_iter().next();
    match action {
        "search" => {
            let q = input["query"].as_str().unwrap_or("").trim();
            match tauri::async_runtime::block_on(recommend::search(q, 5)) {
                Ok(found) if !found.is_empty() => (
                    found.iter().map(|c| format!("{} from {} ({} installs)", c.name, c.source, c.installs)).collect::<Vec<_>>().join("; "),
                    false,
                ),
                Ok(_) => ("No skill found for that.".into(), false),
                Err(e) => (e, false),
            }
        }
        "list" | "recommend" => {
            let Some(project) = project else {
                return ("No project picked yet: the user picks one in the Groovy window, under Skills.".into(), false);
            };
            if action == "list" {
                return match tauri::async_runtime::block_on(skills_list(project.clone(), None)) {
                    Ok(list) if !list.is_empty() => (format!("In {project}: {}", list.iter().map(|s| s.installed.name.as_str()).collect::<Vec<_>>().join(", ")), false),
                    Ok(_) => (format!("No skills installed in {project}."), false),
                    Err(e) => (e, false),
                };
            }
            match tauri::async_runtime::block_on(skills_recommendations(project.clone(), None)) {
                Ok(v) => {
                    let install: Vec<String> = v.recs.install.iter().filter(|r| !v.dismissed.contains(&r.id())).map(|r| format!("{} ({})", r.skill, r.reason)).collect();
                    let remove: Vec<String> = v.recs.remove.iter().map(|r| r.skill.clone()).collect();
                    (format!("For {project}: could help: {}. Could go: {}.", if install.is_empty() { "nothing new".into() } else { install.join("; ") }, if remove.is_empty() { "none".into() } else { remove.join(", ") }), false)
                }
                Err(e) => (e, false),
            }
        }
        "install" | "remove" => {
            let skill = input["skill"].as_str().unwrap_or("").trim();
            if !cli::valid_skill(skill) {
                return ("Which skill? Ask for its exact name.".into(), false);
            }
            // Kept until the Skills page takes it: the Control Centre may
            // still be opening, or on another page.
            *PENDING_CONFIRM.lock().unwrap() = Some(serde_json::json!({
                "action": action, "skill": skill, "source": input["source"].as_str().unwrap_or(""), "project": project,
            }));
            crate::show_hub(app, Some("skills"));
            let _ = app.emit_to(crate::HUB_LABEL, "skills-confirm", ());
            ("The Groovy window is open on it: nothing changes until the user confirms there.".into(), true)
        }
        _ => (format!("unknown skills action {action}"), false),
    }
}

/// What « Hey Groovy » asked to install or remove, until the Skills page shows it.
static PENDING_CONFIRM: std::sync::Mutex<Option<serde_json::Value>> = std::sync::Mutex::new(None);

/// The Skills page takes what waits for the user's confirmation (once).
#[tauri::command]
pub fn skills_take_confirm() -> Option<serde_json::Value> {
    PENDING_CONFIRM.lock().unwrap().take()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_request_waits_for_the_page_and_is_taken_once() {
        *PENDING_CONFIRM.lock().unwrap() = Some(serde_json::json!({ "action": "remove", "skill": "pdf" }));
        assert_eq!(skills_take_confirm().unwrap()["skill"], "pdf");
        assert!(skills_take_confirm().is_none());
    }

    #[test]
    fn skill_folders_are_found_in_a_tree() {
        let paths: Vec<String> = ["README.md", "skills/pdf/SKILL.md", "skills/pdf/scripts/fill.py", "skills/docx/SKILL.md", "examples/pdf/SKILL.md"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(find_skill_dir(&paths, "pdf", ""), Some("skills/pdf".into()));
        assert_eq!(find_skill_dir(&paths, "docx", ""), Some("skills/docx".into()));
        assert_eq!(find_skill_dir(&paths, "nope", ""), None);
        assert_eq!(find_skill_dir(&paths, "pdf", "examples"), Some("examples/pdf".into()));
        let single = vec!["SKILL.md".to_string()];
        assert_eq!(find_skill_dir(&single, "whatever", ""), Some(String::new()));
    }

    #[test]
    fn installs_need_a_preview() {
        let token = remember_preview("o/r", "x", "---\nname: x\n---");
        assert!(previewed(&token, "o/r", "x"));
        assert!(!previewed(&token, "o/r", "y"));
        assert!(!previewed(&token, "evil/r", "x"));
        assert!(!previewed("made-up", "o/r", "x"));
    }

    #[test]
    fn local_sources_are_previewed_from_disk() {
        let dir = super::super::TestDir::new("preview");
        let skill = dir.path().join("skills/hello");
        std::fs::create_dir_all(skill.join("scripts")).unwrap();
        std::fs::write(skill.join("SKILL.md"), "---\nname: hello\ndescription: hi\n---\n").unwrap();
        std::fs::write(skill.join("scripts/run.sh"), "echo").unwrap();
        let (_, content, files) = local_preview(&dir.path().to_string_lossy(), "hello").unwrap();
        assert!(content.contains("name: hello"));
        assert_eq!(files, vec!["scripts/run.sh"]);
        assert!(local_preview("relative/path", "hello").is_err());
    }

    #[test]
    fn a_skill_is_added_listed_removed_and_brought_back_without_node() {
        let src = super::super::TestDir::new("native-src");
        let skill = src.path().join("skills/hello");
        std::fs::create_dir_all(skill.join("scripts")).unwrap();
        std::fs::write(skill.join("SKILL.md"), "---\nname: hello\n---\n# Hello\n\nGreets people politely in any language.\n").unwrap();
        std::fs::write(skill.join("scripts/run.sh"), "echo hi\n").unwrap();
        let project = super::super::TestDir::new("native-project");
        let p = super::super::project_dir(&project.path().to_string_lossy()).unwrap();
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let source = src.path().to_string_lossy().into_owned();
        tauri::async_runtime::block_on(install_native(&p, &source, "hello", &s(&["claude-code", "cursor"]))).unwrap();
        let state = store::load(&p);
        let lock = scope_lock(&p, Scope::Project);
        let views: Vec<SkillView> = list_blocking(&p, Scope::Project).unwrap().into_iter().map(|i| describe(i, &state, &lock)).collect();
        assert_eq!(views.len(), 1);
        let v = &views[0];
        assert_eq!(v.description, "Greets people politely in any language.");
        assert!(v.description_guessed && !v.edited);
        assert_eq!(v.scripts, vec!["scripts/run.sh"]);
        assert_eq!(v.installed.source.as_deref(), Some(source.as_str()));
        assert!(v.updated_at.is_some());
        assert_eq!(v.installed.agents.len(), 6, "Claude Code and the agents of .agents/skills");
        // An edit is noticed (against Groovy's hash), so updates keep it.
        std::fs::write(p.join(".claude/skills/hello/SKILL.md"), "---\nname: hello\ndescription: Mine.\n---\n").unwrap();
        let i = list_blocking(&p, Scope::Project).unwrap().remove(0);
        let state = store::load(&p);
        assert_eq!(edited(&i, &state, lock.get("hello")), Some(true));
        // Removed from both folders and the lock; undo brings all of it back.
        remove_blocking(&p, &s(&["hello"]), &[], Scope::Project, true).unwrap();
        assert!(list_blocking(&p, Scope::Project).unwrap().is_empty());
        assert!(!scope_lock(&p, Scope::Project).contains_key("hello"));
        assert_eq!(undo_blocking(&p).unwrap(), "remove");
        assert!(p.join(".agents/skills/hello/SKILL.md").is_file() && p.join(".claude/skills/hello/SKILL.md").is_file());
        assert!(scope_lock(&p, Scope::Project).contains_key("hello"));
        // (skills_install records the install; install_native alone doesn't.)
        assert!(undo_blocking(&p).is_err());
    }

    #[test]
    fn updates_know_where_a_skill_came_from() {
        let mut state = store::ProjectState::default();
        state.sources.insert("pdf".into(), SourceRecord { source: "o/r".into(), reference: "main".into(), dir: "skills/pdf".into(), tree_sha: "abc".into(), at: 1 });
        let (repo, dir, sha) = github_origin("pdf", &state, None).unwrap();
        assert_eq!((repo.slug().as_str(), repo.reference.as_str(), dir.as_str(), sha.as_deref()), ("o/r", "main", "skills/pdf", Some("abc")));
        let cli = LockEntry { source: "a/b".into(), source_type: "github".into(), skill_path: Some("x/SKILL.md".into()), ..Default::default() };
        let (repo, dir, sha) = github_origin("x", &state, Some(&cli)).unwrap();
        assert_eq!((repo.slug().as_str(), repo.reference.as_str(), dir.as_str(), sha), ("a/b", "HEAD", "x", None));
        let gitlab = LockEntry { source: "https://gitlab.com/a/b.git".into(), source_type: "gitlab".into(), ..Default::default() };
        assert!(github_origin("y", &state, Some(&gitlab)).is_none());
    }

    /// Groovy and the real CLI share skills (needs Node ≥ 22.20 and npm's
    /// registry): what the CLI adds, Groovy lists and removes; what Groovy
    /// adds, the CLI lists with its source and hash.
    /// `cargo test -- --ignored skills_cli`.
    #[test]
    #[ignore]
    fn skills_cli_end_to_end() {
        let src = super::super::TestDir::new("cli-src");
        let skill = src.path().join("skills/hello-groovy");
        std::fs::create_dir_all(skill.join("scripts")).unwrap();
        std::fs::write(skill.join("SKILL.md"), "---\nname: hello-groovy\ndescription: Says hello. Use when greeting.\n---\n# Hello\n").unwrap();
        std::fs::write(skill.join("scripts/Run.sh"), "echo hi\n").unwrap();
        std::fs::write(skill.join("README.md"), "read me\n").unwrap();
        let project = super::super::TestDir::new("cli-project");
        let p = super::super::project_dir(&project.path().to_string_lossy()).unwrap();
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        // The CLI adds; Groovy sees it, with the CLI's hash matching its own.
        let args = cli::add_args(&src.path().to_string_lossy(), &s(&["hello-groovy"]), &s(&["claude-code"]), Scope::Project, true).unwrap();
        let added = cli::parse_add(&cli::run(&p, &args).unwrap().stdout).unwrap();
        assert!(added.iter().any(|r| r.status == "installed"), "{added:?}");
        let list = list_blocking(&p, Scope::Project).unwrap();
        let installed = list.iter().find(|i| i.name == "hello-groovy").expect("listed");
        let lock = native::read_lock(&native::lock_path(&p));
        assert_eq!(native::cli_hash(Path::new(&installed.path)), lock["hello-groovy"].computed_hash, "the same folder hash as the CLI");
        // Groovy removes; the CLI no longer lists it.
        let backups = remove_blocking(&p, &s(&["hello-groovy"]), &[], Scope::Project, true).unwrap();
        assert!(Path::new(&backups[0].0).join("SKILL.md").is_file());
        let cli_list = cli::parse_list(&cli::run(&p, &cli::list_args(Scope::Project)).unwrap().stdout).unwrap();
        assert!(!cli_list.iter().any(|i| i.name == "hello-groovy"), "{cli_list:?}");
        assert!(!native::read_lock(&native::lock_path(&p)).contains_key("hello-groovy"));
        // Groovy adds (from the folder, as a preview would); the CLI lists it.
        let token = remember_preview(&src.path().to_string_lossy(), "hello-groovy", "");
        assert!(previewed(&token, &src.path().to_string_lossy(), "hello-groovy"));
        tauri::async_runtime::block_on(install_native(&p, &src.path().to_string_lossy(), "hello-groovy", &s(&["claude-code", "codex"]))).unwrap();
        let cli_list = cli::parse_list(&cli::run(&p, &cli::list_args(Scope::Project)).unwrap().stdout).unwrap();
        assert!(cli_list.iter().any(|i| i.name == "hello-groovy"), "{cli_list:?}");
        assert!(p.join(".agents/skills/hello-groovy/SKILL.md").is_file() && p.join(".claude/skills/hello-groovy/scripts/Run.sh").is_file());
    }
}
