// Skills without Node.js (owner, 2 Dec): Groovy lists, adds, updates and
// removes skills itself, in the same folders and the same `skills-lock.json`
// as Vercel's skills CLI, so the two stay interchangeable. Skills come from
// GitHub's public API (one request for a repository's file list, then the
// files from raw.githubusercontent.com), with no token needed; an optional
// token in the Credential Manager opens private repositories.
//
// The CLI (cli.rs) is still used, when Node.js is there, only to update skills
// that the CLI itself added from somewhere other than GitHub (GitLab, any git
// server).

use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::cli::{Installed, Scope};

// ── Where skills live ─────────────────────────────────────────────────────────

/// Claude Code's project folder; the shared one below is read by the others
/// Groovy offers (the CLI's agents.ts: Codex, Cursor, OpenCode, Gemini CLI and
/// GitHub Copilot all use `.agents/skills` in a project).
pub const CLAUDE_DIR: &str = ".claude/skills";
pub const SHARED_DIR: &str = ".agents/skills";
const SHARED_AGENTS: &[&str] = &["Codex", "Cursor", "OpenCode", "Gemini CLI", "GitHub Copilot"];

/// The project folder an agent (CLI id) reads its skills from.
pub fn agent_dir(agent: &str) -> &'static str {
    if agent == "claude-code" {
        CLAUDE_DIR
    } else {
        SHARED_DIR
    }
}

/// The folders of a scope and the agents that read each. The shared folder
/// comes first: it is the CLI's canonical copy.
pub fn skill_roots(project: &Path, scope: Scope, home: &Path) -> Vec<(PathBuf, Vec<&'static str>)> {
    match scope {
        Scope::Project => vec![(project.join(SHARED_DIR), SHARED_AGENTS.to_vec()), (project.join(CLAUDE_DIR), vec!["Claude Code"])],
        Scope::Global => vec![
            (home.join(".agents").join("skills"), vec!["Codex", "Gemini CLI", "GitHub Copilot"]),
            (home.join(".claude").join("skills"), vec!["Claude Code"]),
            (home.join(".cursor").join("skills"), vec!["Cursor"]),
        ],
    }
}

/// The CLI's sanitizeName: the folder name a skill is installed under.
pub fn sanitize_name(name: &str) -> String {
    let lower = name.to_lowercase();
    let mut out = String::new();
    let mut dash = false;
    for c in lower.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_' {
            out.push(c);
            dash = false;
        } else if !dash {
            out.push('-');
            dash = true;
        }
    }
    let out: String = out.trim_matches(['.', '-']).chars().take(255).collect();
    if out.is_empty() {
        "unnamed-skill".into()
    } else {
        out
    }
}

// ── The CLI's lock file ───────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockEntry {
    #[serde(default)]
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default)]
    pub source_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub computed_hash: Option<String>,
    /// The global lock only (ISO time).
    #[serde(default, skip_serializing)]
    pub updated_at: Option<String>,
}

pub fn lock_path(project: &Path) -> PathBuf {
    project.join("skills-lock.json")
}

/// The CLI's lock for personal (global) skills.
pub fn global_lock_path(home: &Path) -> PathBuf {
    match std::env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        Some(x) => PathBuf::from(x).join("skills").join(".skill-lock.json"),
        None => home.join(".agents").join(".skill-lock.json"),
    }
}

pub fn read_lock(path: &Path) -> std::collections::BTreeMap<String, LockEntry> {
    let Ok(text) = std::fs::read_to_string(path) else { return Default::default() };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { return Default::default() };
    v.get("skills")
        .and_then(|s| s.as_object())
        .map(|m| m.iter().filter_map(|(k, e)| serde_json::from_value(e.clone()).ok().map(|e| (k.clone(), e))).collect())
        .unwrap_or_default()
}

/// Sets (or, with None, removes) one skill's entry in the project's lock, as
/// the CLI writes it (version 1, names sorted, two-space JSON). Returns the
/// file's previous text, for undo. Removing from a missing lock does nothing.
pub fn lock_set(project: &Path, name: &str, entry: Option<&LockEntry>) -> Result<Option<String>, String> {
    let path = lock_path(project);
    let previous = std::fs::read_to_string(&path).ok();
    if previous.is_none() && entry.is_none() {
        return Ok(None);
    }
    let mut v: serde_json::Value = previous.as_deref().and_then(|t| serde_json::from_str(t).ok()).unwrap_or(serde_json::json!({}));
    if !v.is_object() || !v["version"].is_number() || !v["skills"].is_object() {
        v = serde_json::json!({ "version": 1, "skills": {} });
    }
    let skills = v["skills"].as_object_mut().unwrap();
    match entry {
        Some(e) => {
            skills.insert(name.to_string(), serde_json::to_value(e).map_err(|e| e.to_string())?);
        }
        None => {
            if skills.remove(name).is_none() {
                return Ok(previous);
            }
        }
    }
    let mut sorted: Vec<(String, serde_json::Value)> = std::mem::take(skills).into_iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    v["skills"] = serde_json::Value::Object(sorted.into_iter().collect());
    let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n";
    std::fs::write(&path, text).map_err(|e| format!("skills-lock.json could not be written: {e}"))?;
    Ok(previous)
}

// ── Listing ───────────────────────────────────────────────────────────────────

/// The skills of a scope, read from disk: every folder with a SKILL.md in the
/// agents' folders, once per name, with the agents that read it and its
/// source from the CLI's lock.
pub fn list(project: &Path, scope: Scope, home: &Path) -> Vec<Installed> {
    let lock = match scope {
        Scope::Project => read_lock(&lock_path(project)),
        Scope::Global => read_lock(&global_lock_path(home)),
    };
    let mut out: Vec<Installed> = Vec::new();
    for (root, agents) in skill_roots(project, scope, home) {
        let Ok(rd) = std::fs::read_dir(&root) else { continue };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path();
            if name.starts_with('.') || !path.join("SKILL.md").is_file() {
                continue;
            }
            if let Some(i) = out.iter_mut().find(|i| i.name == name) {
                for a in &agents {
                    if !i.agents.iter().any(|x| x == a) {
                        i.agents.push(a.to_string());
                    }
                }
                continue;
            }
            let l = lock.get(&name);
            let source_url = l.and_then(|l| {
                l.source_url.clone().or_else(|| (l.source_type == "github").then(|| format!("https://github.com/{}", l.source)))
            });
            out.push(Installed {
                name,
                path: path.to_string_lossy().into_owned(),
                scope,
                agents: agents.iter().map(|a| a.to_string()).collect(),
                source: l.map(|l| l.source.clone()).filter(|s| !s.is_empty()),
                source_url,
                source_type: l.map(|l| l.source_type.clone()).filter(|s| !s.is_empty()),
            });
        }
    }
    out
}

/// Every folder a skill of this name sits in, in a scope.
pub fn locations(project: &Path, scope: Scope, home: &Path, name: &str) -> Vec<PathBuf> {
    skill_roots(project, scope, home).into_iter().map(|(root, _)| root.join(name)).filter(|p| p.join("SKILL.md").is_file()).collect()
}

/// When a skill's files last changed on disk (ms since 1970).
pub fn changed_at(dir: &Path) -> Option<u64> {
    let mut newest: Option<u64> = None;
    let mut stack = vec![dir.to_path_buf()];
    let mut seen = 0;
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            seen += 1;
            if seen > 500 {
                return newest;
            }
            let Ok(md) = e.metadata() else { continue };
            if md.is_dir() {
                stack.push(e.path());
            } else if let Some(ms) = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) {
                newest = Some(newest.unwrap_or(0).max(ms.as_millis() as u64));
            }
        }
    }
    newest
}

// ── The CLI's folder hash ─────────────────────────────────────────────────────

/// How JavaScript's `localeCompare` orders file paths (ICU's root collation)
/// for the characters file names use: punctuation first in ICU's order, then
/// digits, then letters ignoring case; lower case first on a tie.
fn collation_key(s: &str) -> (Vec<(u8, u32)>, Vec<u8>) {
    const PUNCT: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    let mut primary = Vec::new();
    let mut tertiary = Vec::new();
    for c in s.chars() {
        if let Some(i) = PUNCT.find(c) {
            primary.push((0, i as u32));
            tertiary.push(0);
        } else if c.is_ascii_digit() {
            primary.push((1, c as u32));
            tertiary.push(0);
        } else if c.is_alphabetic() {
            let lower = c.to_lowercase().next().unwrap_or(c);
            primary.push((2, lower as u32));
            tertiary.push(u8::from(c != lower));
        } else {
            primary.push((3, c as u32));
            tertiary.push(0);
        }
    }
    (primary, tertiary)
}

/// The CLI's `computeSkillFolderHash`: SHA-256 over each file's relative path
/// then its bytes, in `localeCompare` order, skipping `.git` and node_modules.
pub fn cli_hash(dir: &Path) -> Option<String> {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            let ft = e.file_type().ok()?;
            let p = e.path();
            if ft.is_dir() {
                if e.file_name() != ".git" && e.file_name() != "node_modules" {
                    stack.push(p);
                }
            } else if ft.is_file() {
                let rel = p.strip_prefix(dir).ok()?.to_string_lossy().replace('\\', "/");
                files.push((rel, p));
            }
        }
    }
    files.sort_by_cached_key(|(rel, _)| collation_key(rel));
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    for (rel, p) in files {
        ctx.update(rel.as_bytes());
        ctx.update(&std::fs::read(p).ok()?);
    }
    Some(super::hex(ctx.finish().as_ref()))
}

// ── GitHub ────────────────────────────────────────────────────────────────────

/// A GitHub repository, the branch or tag to read (HEAD: its default branch),
/// and a folder in it (empty: all of it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    pub owner: String,
    pub repo: String,
    pub reference: String,
    pub sub: String,
}

impl Repo {
    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }

    /// The source string for one skill folder of this repository, as the page
    /// hands it back (and the CLI would accept it).
    pub fn source_for(&self, dir: &str) -> String {
        if dir.is_empty() && self.reference == "HEAD" {
            self.slug()
        } else {
            format!("https://github.com/{}/{}/tree/{}/{}", self.owner, self.repo, self.reference, dir).trim_end_matches('/').to_string()
        }
    }

    fn key(&self) -> String {
        format!("{}/{}@{}", self.owner.to_lowercase(), self.repo.to_lowercase(), self.reference)
    }
}

fn ok_segment(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && !s.chars().any(|c| c.is_control() || matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

/// What the user typed or pasted: `owner/repo`, `owner/repo/some/folder`,
/// a github.com link (`…/tree/<branch>/<folder>`, `…/blob/<branch>/…/SKILL.md`),
/// or `git@github.com:owner/repo.git`. Anything else is None.
pub fn parse_repo(input: &str) -> Option<Repo> {
    let s = input.trim();
    let s = s.split(['?', '#']).next().unwrap_or("").trim_end_matches('/');
    let rest = if let Some(r) = s.strip_prefix("git@github.com:") {
        r
    } else {
        let no_scheme = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://"));
        let bare = no_scheme.unwrap_or(s);
        let bare = bare.strip_prefix("www.").unwrap_or(bare);
        match bare.strip_prefix("github.com/") {
            Some(r) => r,
            None if no_scheme.is_none() && !bare.contains("://") => bare,
            None => return None,
        }
    };
    if rest.starts_with(['.', '/']) || rest.contains('\\') {
        return None;
    }
    let parts: Vec<&str> = rest.split('/').collect();
    if parts.len() < 2 || parts.iter().any(|p| !ok_segment(p)) {
        return None;
    }
    let owner = parts[0];
    let repo = parts[1].strip_suffix(".git").unwrap_or(parts[1]);
    let owner_ok = owner.len() <= 39 && !owner.starts_with('-') && !owner.ends_with('-') && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let repo_ok = !repo.is_empty() && repo.len() <= 100 && repo.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !owner_ok || !repo_ok {
        return None;
    }
    let (reference, sub) = match parts.get(2).copied() {
        None => ("HEAD".to_string(), String::new()),
        Some(kind @ ("tree" | "blob")) => {
            let r = parts.get(3)?;
            if !r.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
                return None;
            }
            let mut path: Vec<&str> = parts[4..].to_vec();
            if kind == "blob" {
                path.pop(); // the file: its folder is the skill
            }
            (r.to_string(), path.join("/"))
        }
        Some(_) => ("HEAD".to_string(), parts[2..].join("/")),
    };
    Some(Repo { owner: owner.into(), repo: repo.into(), reference, sub })
}

/// One file or folder of a repository's tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: String,
    pub blob: bool,
    pub sha: String,
    pub size: u64,
    /// 120000: a symbolic link (never written).
    pub mode: String,
}

/// GitHub's recursive tree: the entries, and the root folder's own sha (as
/// the entry with an empty path).
pub fn parse_tree(v: &serde_json::Value) -> (Vec<Entry>, bool) {
    let mut out = vec![Entry { path: String::new(), blob: false, sha: v["sha"].as_str().unwrap_or("").into(), size: 0, mode: "040000".into() }];
    for e in v["tree"].as_array().into_iter().flatten() {
        let kind = e["type"].as_str().unwrap_or("");
        if kind != "blob" && kind != "tree" {
            continue;
        }
        out.push(Entry {
            path: e["path"].as_str().unwrap_or("").into(),
            blob: kind == "blob",
            sha: e["sha"].as_str().unwrap_or("").into(),
            size: e["size"].as_u64().unwrap_or(0),
            mode: e["mode"].as_str().unwrap_or("").into(),
        });
    }
    (out, v["truncated"].as_bool().unwrap_or(false))
}

fn skipped_dir(path: &str) -> bool {
    path.split('/').any(|p| p == "node_modules" || p == ".git")
}

fn under(path: &str, dir: &str) -> bool {
    dir.is_empty() || path == dir || path.starts_with(&format!("{dir}/"))
}

/// The folders holding a SKILL.md, under `sub`, shallowest first.
pub fn skill_dirs(entries: &[Entry], sub: &str) -> Vec<String> {
    let sub = sub.trim_matches('/');
    let mut dirs: Vec<String> = entries
        .iter()
        .filter(|e| e.blob && (e.path == "SKILL.md" || e.path.ends_with("/SKILL.md")) && !skipped_dir(&e.path))
        .map(|e| e.path.strip_suffix("SKILL.md").unwrap_or("").trim_end_matches('/').to_string())
        .filter(|d| under(d, sub))
        .collect();
    dirs.sort_by(|a, b| a.matches('/').count().cmp(&b.matches('/').count()).then_with(|| a.cmp(b)));
    dirs.dedup();
    dirs
}

/// The folder's own sha in the tree (it changes whenever a file in it does).
pub fn dir_sha(entries: &[Entry], dir: &str) -> Option<String> {
    entries.iter().find(|e| !e.blob && e.path == dir).map(|e| e.sha.clone())
}

pub const MAX_FILES: usize = 300;
pub const MAX_BYTES: u64 = 10 * 1024 * 1024;

/// A relative path that stays inside the skill's folder on every system.
pub fn safe_rel(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.starts_with('/')
        && rel.split('/').all(ok_segment)
        && Path::new(rel).components().all(|c| matches!(c, Component::Normal(_)))
}

/// The files of the skill in `dir` (paths relative to it), checked: no links,
/// nothing outside it, at most 300 files and 10 MB.
pub fn skill_files(entries: &[Entry], dir: &str) -> Result<Vec<(String, u64)>, String> {
    let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
    let mut files = Vec::new();
    let mut total = 0;
    for e in entries.iter().filter(|e| e.blob && e.path.starts_with(&prefix) && !skipped_dir(&e.path)) {
        if e.mode == "120000" {
            continue;
        }
        let rel = &e.path[prefix.len()..];
        if !safe_rel(rel) {
            return Err(format!("This skill has a file Groovy won't write: {rel}"));
        }
        total += e.size;
        files.push((rel.to_string(), e.size));
    }
    if files.len() > MAX_FILES || total > MAX_BYTES {
        return Err("This skill is too large to add (over 300 files or 10 MB).".into());
    }
    if !files.iter().any(|(r, _)| r == "SKILL.md") {
        return Err("This folder has no SKILL.md.".into());
    }
    Ok(files)
}

fn encode_path(path: &str) -> String {
    path.split('/')
        .map(|seg| {
            seg.bytes()
                .map(|b| if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') { (b as char).to_string() } else { format!("%{b:02X}") })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("/")
}

pub fn raw_url(repo: &Repo, path: &str) -> String {
    format!("https://raw.githubusercontent.com/{}/{}/{}/{}", repo.owner, repo.repo, encode_path(&repo.reference), encode_path(path))
}

pub fn tree_url(repo: &Repo) -> String {
    format!("https://api.github.com/repos/{}/{}/git/trees/{}?recursive=1", repo.owner, repo.repo, encode_path(&repo.reference))
}

/// The token for private repositories: the Skills page's own, else the GitHub
/// integration's. Never needed for public ones.
pub fn token() -> Option<String> {
    crate::secrets::get("skills-github-token").or_else(|| crate::secrets::get("github-token")).filter(|t| !t.trim().is_empty())
}

/// GitHub's answer, in plain words.
pub fn github_error(status: u16, limit_left: Option<&str>, what: &str, with_token: bool) -> String {
    match status {
        404 if with_token => format!("{what} was not found on GitHub. Check the name, and that your token can see it."),
        404 => format!("{what} was not found on GitHub. Check the name. If it's private, add a GitHub token under Private repositories."),
        401 => "GitHub didn't accept your token. Check it, or remove it: public repositories don't need one.".into(),
        403 | 429 if limit_left == Some("0") || status == 429 => {
            "GitHub's limit for use without a token is reached (60 requests an hour). Try again later, or add a token under Private repositories.".into()
        }
        409 => format!("{what} is empty."),
        _ => format!("GitHub answered {status} for {what}."),
    }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().timeout(Duration::from_secs(30)).user_agent("Groovy").build().map_err(|e| e.to_string())
}

/// Trees read in the last 10 minutes, so looking then installing asks GitHub once.
static TREES: Mutex<Vec<(String, u64, Vec<Entry>)>> = Mutex::new(Vec::new());
const TREE_TTL_MS: u64 = 10 * 60 * 1000;

/// A repository's files. `fresh` skips the 10-minute memory (update checks).
pub async fn tree(repo: &Repo, fresh: bool) -> Result<Vec<Entry>, String> {
    let now = super::store::now_ms();
    if !fresh {
        if let Some((_, _, e)) = TREES.lock().unwrap().iter().find(|(k, at, _)| *k == repo.key() && now.saturating_sub(*at) < TREE_TTL_MS) {
            return Ok(e.clone());
        }
    }
    let token = token();
    let mut req = client()?.get(tree_url(repo)).header("Accept", "application/vnd.github+json");
    if let Some(t) = &token {
        req = req.bearer_auth(t);
    }
    let resp = req.send().await.map_err(|e| format!("GitHub could not be reached: {e}"))?;
    let status = resp.status().as_u16();
    if status != 200 {
        let left = resp.headers().get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()).map(String::from);
        return Err(github_error(status, left.as_deref(), &repo.slug(), token.is_some()));
    }
    let v: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let (entries, truncated) = parse_tree(&v);
    if truncated {
        crate::log::line(format!("skills: {} has more files than GitHub lists at once", repo.slug()));
    }
    let mut cache = TREES.lock().unwrap();
    cache.retain(|(k, at, _)| *k != repo.key() && now.saturating_sub(*at) < TREE_TTL_MS);
    if cache.len() >= 4 {
        cache.remove(0);
    }
    cache.push((repo.key(), now, entries.clone()));
    Ok(entries)
}

async fn raw(client: &reqwest::Client, url: String, token: Option<String>) -> Result<Vec<u8>, String> {
    let mut req = client.get(&url);
    if let Some(t) = token {
        req = req.bearer_auth(t);
    }
    let resp = req.send().await.map_err(|e| format!("GitHub could not be reached: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub answered {} for {url}.", resp.status().as_u16()));
    }
    Ok(resp.bytes().await.map_err(|e| e.to_string())?.to_vec())
}

/// Downloads `paths` of the repository, six at a time, in their order.
pub async fn fetch_all(repo: &Repo, paths: Vec<String>) -> Result<Vec<Vec<u8>>, String> {
    let client = client()?;
    let token = token();
    let mut out: Vec<Option<Vec<u8>>> = vec![None; paths.len()];
    for chunk in paths.iter().enumerate().collect::<Vec<_>>().chunks(6) {
        let mut set = tokio::task::JoinSet::new();
        for (i, p) in chunk {
            let (c, url, t, i) = (client.clone(), raw_url(repo, p), token.clone(), *i);
            set.spawn(async move { (i, raw(&c, url, t).await) });
        }
        while let Some(r) = set.join_next().await {
            let (i, bytes) = r.map_err(|e| e.to_string())?;
            out[i] = Some(bytes?);
        }
    }
    Ok(out.into_iter().map(Option::unwrap_or_default).collect())
}

/// One skill found in a repository.
#[derive(Debug, Clone)]
pub struct Found {
    pub dir: String,
    pub name: String,
    pub content: String,
    pub files: Vec<String>,
}

pub const MAX_SCAN: usize = 40;

/// The skills in a repository (under its folder): each one's SKILL.md and
/// files, and how many there are in all (only the first 40 are read).
pub async fn scan(repo: &Repo) -> Result<(Vec<Found>, usize), String> {
    let entries = tree(repo, false).await?;
    let dirs = skill_dirs(&entries, &repo.sub);
    if dirs.is_empty() {
        let place = if repo.sub.is_empty() { repo.slug() } else { format!("{}/{}", repo.slug(), repo.sub) };
        return Err(format!("No skills found in {place}. A skill is a folder with a SKILL.md file in it."));
    }
    let total = dirs.len();
    let dirs: Vec<String> = dirs.into_iter().take(MAX_SCAN).collect();
    let mds: Vec<String> = dirs.iter().map(|d| if d.is_empty() { "SKILL.md".into() } else { format!("{d}/SKILL.md") }).collect();
    let texts = fetch_all(repo, mds).await?;
    let mut found = Vec::new();
    for (dir, bytes) in dirs.into_iter().zip(texts) {
        let content = String::from_utf8_lossy(&bytes).into_owned();
        let fm = super::frontmatter(&content).unwrap_or_default();
        let folder = dir.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or(&repo.repo);
        let name = sanitize_name(fm.name.as_deref().unwrap_or(folder));
        let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
        let files = entries
            .iter()
            .filter(|e| e.blob && e.path.starts_with(&prefix) && e.path.len() > prefix.len())
            .map(|e| e.path[prefix.len()..].to_string())
            .filter(|p| p != "SKILL.md")
            .take(200)
            .collect();
        found.push(Found { dir, name, content, files });
    }
    Ok((found, total))
}

/// A skill's files, downloaded, and its folder's sha in the tree.
pub async fn download(repo: &Repo, dir: &str, fresh: bool) -> Result<(Vec<(String, Vec<u8>)>, String), String> {
    let entries = tree(repo, fresh).await?;
    let files = skill_files(&entries, dir)?;
    let sha = dir_sha(&entries, dir).unwrap_or_default();
    let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
    let paths: Vec<String> = files.iter().map(|(rel, _)| format!("{prefix}{rel}")).collect();
    let bytes = fetch_all(repo, paths).await?;
    Ok((files.into_iter().map(|(rel, _)| rel).zip(bytes).collect(), sha))
}

// ── Writing ───────────────────────────────────────────────────────────────────

/// Removes a skill folder, or the link to one, without following the link.
pub fn remove_path(p: &Path) -> Result<(), String> {
    let md = std::fs::symlink_metadata(p).map_err(|e| e.to_string())?;
    let r = if md.file_type().is_symlink() {
        std::fs::remove_file(p).or_else(|_| std::fs::remove_dir(p))
    } else if md.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    };
    r.map_err(|e| format!("{} could not be removed: {e}", p.display()))
}

/// Writes a skill's files as `target`, replacing what was there: first into a
/// hidden folder next to it, then swapped in, so a failure leaves the old one.
pub fn write_skill(target: &Path, files: &[(String, Vec<u8>)]) -> Result<(), String> {
    let parent = target.parent().ok_or("No folder for the skill.")?;
    let name = target.file_name().ok_or("No name for the skill.")?.to_string_lossy();
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let tmp = parent.join(format!(".{name}.groovy-new"));
    if std::fs::symlink_metadata(&tmp).is_ok() {
        remove_path(&tmp)?;
    }
    let result = (|| {
        for (rel, bytes) in files {
            if !safe_rel(rel) {
                return Err(format!("This skill has a file Groovy won't write: {rel}"));
            }
            let p = tmp.join(rel);
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            std::fs::write(&p, bytes).map_err(|e| e.to_string())?;
        }
        if std::fs::symlink_metadata(target).is_ok() {
            remove_path(target)?;
        }
        std::fs::rename(&tmp, target).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    result
}

/// A skill folder's files, read back (for copying a local skill).
pub fn read_folder(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = Vec::new();
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
            let ft = e.file_type().map_err(|e| e.to_string())?;
            let p = e.path();
            if ft.is_dir() {
                if e.file_name() != ".git" && e.file_name() != "node_modules" {
                    stack.push(p);
                }
            } else if ft.is_file() {
                let rel = p.strip_prefix(dir).map_err(|e| e.to_string())?.to_string_lossy().replace('\\', "/");
                let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
                total += bytes.len() as u64;
                out.push((rel, bytes));
                if out.len() > MAX_FILES || total > MAX_BYTES {
                    return Err("This skill is too large to add (over 300 files or 10 MB).".into());
                }
            }
        }
    }
    Ok(out)
}

/// The SKILL.md a new skill starts with.
pub fn template(name: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: Say in one or two sentences what this skill does and when an agent should use it.\n---\n\n# {name}\n\nWrite the steps the agent should follow here.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sanitized_like_the_cli() {
        assert_eq!(sanitize_name("Frontend Design"), "frontend-design");
        assert_eq!(sanitize_name("--pdf.."), "pdf");
        assert_eq!(sanitize_name("a//b__c"), "a-b__c");
        assert_eq!(sanitize_name("!!!"), "unnamed-skill");
    }

    #[test]
    fn what_people_paste_is_understood() {
        let r = |o: &str, n: &str, rf: &str, s: &str| Some(Repo { owner: o.into(), repo: n.into(), reference: rf.into(), sub: s.into() });
        assert_eq!(parse_repo("anthropics/skills"), r("anthropics", "skills", "HEAD", ""));
        assert_eq!(parse_repo("  anthropics/skills/skills/pdf/ "), r("anthropics", "skills", "HEAD", "skills/pdf"));
        assert_eq!(parse_repo("https://github.com/anthropics/skills"), r("anthropics", "skills", "HEAD", ""));
        assert_eq!(parse_repo("github.com/anthropics/skills.git"), r("anthropics", "skills", "HEAD", ""));
        assert_eq!(parse_repo("https://www.github.com/o/r/tree/main/skills/x"), r("o", "r", "main", "skills/x"));
        assert_eq!(parse_repo("https://github.com/o/r/blob/v1.2/skills/x/SKILL.md"), r("o", "r", "v1.2", "skills/x"));
        assert_eq!(parse_repo("git@github.com:o/r.git"), r("o", "r", "HEAD", ""));
        assert_eq!(parse_repo("https://github.com/o/r?tab=readme#top"), r("o", "r", "HEAD", ""));
        for bad in ["", "o", "https://gitlab.com/o/r", "gitlab.com/o/r", "/home/me/skills", r"C:\skills", "o/r/../../x", "o/r/tree", "-o/r", "o/r;rm"] {
            assert_eq!(parse_repo(bad), None, "{bad}");
        }
    }

    fn entries() -> Vec<Entry> {
        let v = serde_json::json!({
            "sha": "root", "truncated": false,
            "tree": [
                { "path": "README.md", "type": "blob", "sha": "1", "size": 10, "mode": "100644" },
                { "path": "skills", "type": "tree", "sha": "t-skills", "mode": "040000" },
                { "path": "skills/pdf", "type": "tree", "sha": "t-pdf", "mode": "040000" },
                { "path": "skills/pdf/SKILL.md", "type": "blob", "sha": "2", "size": 100, "mode": "100644" },
                { "path": "skills/pdf/scripts/fill.py", "type": "blob", "sha": "3", "size": 50, "mode": "100755" },
                { "path": "skills/pdf/link", "type": "blob", "sha": "4", "size": 5, "mode": "120000" },
                { "path": "skills/docx/SKILL.md", "type": "blob", "sha": "5", "size": 80, "mode": "100644" },
                { "path": "node_modules/x/SKILL.md", "type": "blob", "sha": "6", "size": 1, "mode": "100644" },
                { "path": "vendor", "type": "commit", "sha": "7", "mode": "160000" }
            ]
        });
        parse_tree(&v).0
    }

    #[test]
    fn skills_are_found_in_a_repository() {
        let e = entries();
        assert_eq!(skill_dirs(&e, ""), vec!["skills/docx", "skills/pdf"]);
        assert_eq!(skill_dirs(&e, "skills/pdf"), vec!["skills/pdf"]);
        assert_eq!(skill_dirs(&e, "skills/pd"), Vec::<String>::new());
        assert_eq!(dir_sha(&e, "skills/pdf").as_deref(), Some("t-pdf"));
        assert_eq!(dir_sha(&e, "").as_deref(), Some("root"));
        let files = skill_files(&e, "skills/pdf").unwrap();
        assert_eq!(files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), vec!["SKILL.md", "scripts/fill.py"], "links are never written");
        assert!(skill_files(&e, "skills").is_err(), "no SKILL.md of its own");
    }

    #[test]
    fn nothing_is_written_outside_the_skill() {
        assert!(safe_rel("scripts/run.sh"));
        for bad in ["", "/etc/passwd", "../x", "a/../../x", r"a\..\x", "C:/x", "a:stream", "a//b"] {
            assert!(!safe_rel(bad), "{bad}");
        }
        let big = vec![Entry { path: "s/SKILL.md".into(), blob: true, sha: "".into(), size: MAX_BYTES + 1, mode: "100644".into() }];
        assert!(skill_files(&big, "s").is_err());
    }

    #[test]
    fn urls_are_encoded() {
        let repo = parse_repo("o/r/tree/main/x").unwrap();
        assert_eq!(raw_url(&repo, "my skill/SKILL.md"), "https://raw.githubusercontent.com/o/r/main/my%20skill/SKILL.md");
        assert_eq!(tree_url(&repo), "https://api.github.com/repos/o/r/git/trees/main?recursive=1");
        assert_eq!(repo.source_for("skills/pdf"), "https://github.com/o/r/tree/main/skills/pdf");
        assert_eq!(parse_repo("o/r").unwrap().source_for(""), "o/r");
        assert_eq!(parse_repo(&repo.source_for("skills/pdf")).unwrap().sub, "skills/pdf");
    }

    #[test]
    fn github_errors_are_plain() {
        assert!(github_error(403, Some("0"), "o/r", false).contains("60 requests an hour"));
        assert!(github_error(404, None, "o/r", false).contains("Private repositories"));
        assert!(github_error(401, None, "o/r", true).contains("token"));
        assert_eq!(github_error(500, None, "o/r", false), "GitHub answered 500 for o/r.");
    }

    #[test]
    fn paths_sort_like_javascripts_locale_compare() {
        // Node 22's ["…"].sort((a, b) => a.localeCompare(b)) of the same names.
        let want = [
            "_x.md", "-x.md", "9.md", "a_b.md", "a-b.md", "a,b.md", "a;b.md", "a!b.md", "a.b.md", "a(b).md", "a@b.md", "a/b.md", "a+b.md", "a~b.md", "a$b.md", "a1.md",
            "ab.md", "aB.md", "assets/logo.png", "assets/Logo.png", "LICENSE.txt", "readme.md", "README.md", "reference/api.md", "Scripts/a.md", "scripts/run.sh",
            "SKILL.md", "templates/x.html", "x y.md",
        ];
        let mut got: Vec<&str> = want.iter().rev().copied().collect();
        got.sort_by_cached_key(|s| collation_key(s));
        assert_eq!(got, want);
    }

    #[test]
    fn the_folder_hash_matches_the_cli() {
        // computeSkillFolderHash of skills 1.7.2 on this folder (run with Node).
        let dir = super::super::TestDir::new("clihash");
        std::fs::create_dir_all(dir.path().join("scripts")).unwrap();
        std::fs::write(dir.path().join("SKILL.md"), "---\nname: x\ndescription: y\n---\nhi\n").unwrap();
        std::fs::write(dir.path().join("scripts/run.sh"), "echo hi\n").unwrap();
        std::fs::write(dir.path().join("README.md"), "read me\n").unwrap();
        assert_eq!(cli_hash(dir.path()).unwrap(), CLI_HASH_SAMPLE);
    }

    const CLI_HASH_SAMPLE: &str = "34f8c45505ad74726095a8190b6cc8f30d2cb2f854e6625b55b9ac0bbeeea3ec";

    #[test]
    fn skills_on_disk_are_listed_once_with_their_agents_and_source() {
        let dir = super::super::TestDir::new("list");
        let p = dir.path();
        for (root, name) in [(SHARED_DIR, "pdf"), (CLAUDE_DIR, "pdf"), (CLAUDE_DIR, "mine"), (CLAUDE_DIR, ".pdf.groovy-new"), (CLAUDE_DIR, "empty")] {
            std::fs::create_dir_all(p.join(root).join(name)).unwrap();
            if name != "empty" {
                std::fs::write(p.join(root).join(name).join("SKILL.md"), "---\nname: x\n---\n").unwrap();
            }
        }
        let entry = LockEntry { source: "anthropics/skills".into(), source_type: "github".into(), skill_path: Some("skills/pdf/SKILL.md".into()), ..Default::default() };
        assert_eq!(lock_set(p, "pdf", Some(&entry)).unwrap(), None);
        let list = list(p, Scope::Project, Path::new("/nowhere"));
        assert_eq!(list.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["pdf", "mine"]);
        assert!(list[0].agents.contains(&"Claude Code".to_string()) && list[0].agents.contains(&"Codex".to_string()));
        assert_eq!(list[0].source.as_deref(), Some("anthropics/skills"));
        assert_eq!(list[0].source_url.as_deref(), Some("https://github.com/anthropics/skills"));
        assert_eq!(list[1].source, None);
        assert_eq!(locations(p, Scope::Project, Path::new("/nowhere"), "pdf").len(), 2);
        assert!(changed_at(Path::new(&list[1].path)).is_some());
    }

    #[test]
    fn the_lock_is_written_as_the_cli_writes_it() {
        let dir = super::super::TestDir::new("lock");
        let p = dir.path();
        let e = |s: &str| LockEntry { source: s.into(), source_type: "github".into(), computed_hash: Some("h".into()), ..Default::default() };
        lock_set(p, "zeta", Some(&e("o/z"))).unwrap();
        let before = lock_set(p, "alpha", Some(&e("o/a"))).unwrap().unwrap();
        let text = std::fs::read_to_string(lock_path(p)).unwrap();
        assert!(text.starts_with("{\n  \"version\": 1,\n  \"skills\": {\n    \"alpha\""), "{text}");
        assert!(text.ends_with("}\n") && !text.contains("updatedAt") && !text.contains("\"ref\""));
        assert_eq!(read_lock(&lock_path(p))["zeta"].source, "o/z");
        lock_set(p, "zeta", None).unwrap();
        assert!(!read_lock(&lock_path(p)).contains_key("zeta"));
        assert!(before.contains("zeta"));
        let empty = super::super::TestDir::new("lock-none");
        assert_eq!(lock_set(empty.path(), "x", None).unwrap(), None);
        assert!(!lock_path(empty.path()).exists());
    }

    #[test]
    fn a_skill_is_swapped_in_whole() {
        let dir = super::super::TestDir::new("write");
        let target = dir.path().join(".claude/skills/pdf");
        write_skill(&target, &[("SKILL.md".into(), b"one".to_vec()), ("scripts/a.py".into(), b"print()".to_vec())]).unwrap();
        assert_eq!(std::fs::read_to_string(target.join("SKILL.md")).unwrap(), "one");
        write_skill(&target, &[("SKILL.md".into(), b"two".to_vec())]).unwrap();
        assert_eq!(std::fs::read_to_string(target.join("SKILL.md")).unwrap(), "two");
        assert!(!target.join("scripts").exists(), "the old files are gone");
        assert!(write_skill(&target, &[("../evil".into(), vec![])]).is_err());
        assert_eq!(std::fs::read_to_string(target.join("SKILL.md")).unwrap(), "two", "a failed write keeps the old one");
        assert!(!dir.path().join(".claude/evil").exists());
        assert_eq!(read_folder(&target).unwrap(), vec![("SKILL.md".to_string(), b"two".to_vec())]);
        remove_path(&target).unwrap();
        assert!(!target.exists());
    }

    #[test]
    fn a_new_skill_passes_the_editors_check() {
        assert!(super::super::check_skill_md(&template("my-skill")).is_ok());
    }
}
