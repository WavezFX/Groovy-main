// The Skills Manager: agent skills (SKILL.md packages) for each project,
// through Vercel's `skills` CLI (cli.rs). Groovy analyses a project
// (analyze.rs), recommends skills and flags ones it may not need
// (recommend.rs), and installs, removes, updates and edits them (manage.rs),
// keeping its own state per project (store.rs).
//
// Nothing installs without the user's approval: an install needs the token of
// a preview the user was shown (the full SKILL.md, its source, its scripts and
// allowed tools). Removed skills go to `.groovy/skills-trash/` first.

pub mod analyze;
pub mod cli;
pub mod manage;
pub mod native;
pub mod node;
pub mod recommend;
pub mod store;

use std::path::{Component, Path, PathBuf};

use serde::Serialize;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// ── SKILL.md ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frontmatter {
    pub name: Option<String>,
    pub description: Option<String>,
    /// `allowed-tools`: what the skill lets an agent run without asking.
    pub allowed_tools: Vec<String>,
}

/// The YAML frontmatter's few keys Groovy cares about (a tolerant reader:
/// `key: value`, quoted values, and `- item` lists).
pub fn frontmatter(text: &str) -> Option<Frontmatter> {
    let text = text.trim_start_matches('\u{feff}');
    let rest = text.strip_prefix("---")?;
    let rest = rest.strip_prefix("\r\n").or_else(|| rest.strip_prefix('\n'))?;
    let end = rest.find("\n---")?;
    let block = &rest[..end];
    let mut fm = Frontmatter::default();
    let mut in_tools = false;
    // A description over several lines (`description: >`, `|`, or a plain
    // value continued on indented lines): its lines joined by spaces.
    let mut in_description = false;
    let unquote = |v: &str| v.trim().trim_matches(['"', '\'']).trim().to_string();
    for line in block.lines() {
        if in_description {
            if line.starts_with([' ', '\t']) || line.trim().is_empty() {
                let more = line.trim();
                if !more.is_empty() {
                    let d = fm.description.get_or_insert_with(String::new);
                    if !d.is_empty() {
                        d.push(' ');
                    }
                    d.push_str(more);
                }
                continue;
            }
            in_description = false;
            fm.description = fm.description.take().map(|d| unquote(&d)).filter(|d| !d.is_empty());
        }
        if in_tools {
            if let Some(item) = line.trim().strip_prefix("- ") {
                fm.allowed_tools.push(unquote(item));
                continue;
            }
            in_tools = false;
        }
        if line.starts_with([' ', '\t']) {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match key.trim() {
            "name" => fm.name = Some(unquote(value)).filter(|v| !v.is_empty()),
            "description" => {
                let block = matches!(value, ">" | "|" | ">-" | "|-" | ">+" | "|+");
                fm.description = if block { None } else { Some(unquote(value)).filter(|v| !v.is_empty()) };
                in_description = true;
            }
            "allowed-tools" | "allowed_tools" => {
                if value.is_empty() {
                    in_tools = true;
                } else {
                    let v = value.trim_matches(['[', ']']);
                    fm.allowed_tools.extend(v.split(',').map(unquote).filter(|s| !s.is_empty()));
                }
            }
            _ => {}
        }
    }
    if in_description {
        fm.description = fm.description.take().map(|d| unquote(&d)).filter(|d| !d.is_empty());
    }
    Some(fm)
}

/// What a skill does when its frontmatter doesn't say: the first sentence-like
/// line of its body (no heading, code or table), plain, cut near 200 characters.
pub fn fallback_description(text: &str) -> String {
    let body = match text.trim_start_matches('\u{feff}').strip_prefix("---") {
        Some(rest) => rest.find("\n---").map(|i| &rest[i + 4..]).unwrap_or(""),
        None => text,
    };
    let mut in_code = false;
    for line in body.lines() {
        let l = line.trim();
        if l.starts_with("```") || l.starts_with("~~~") {
            in_code = !in_code;
            continue;
        }
        if in_code || l.is_empty() || l.starts_with(['#', '|', '<', '>', '!', '-', '*', '=']) && !l.starts_with("**") {
            continue;
        }
        let plain: String = l.replace("**", "").replace('`', "").replace(['[', ']'], "");
        // "(https://…)" of a Markdown link: dropped.
        let mut out = String::new();
        let mut rest = plain.as_str();
        while let Some(i) = rest.find("(http") {
            out.push_str(&rest[..i]);
            rest = rest[i..].find(')').map(|j| &rest[i + j + 1..]).unwrap_or("");
        }
        out.push_str(rest);
        let out = out.trim().to_string();
        if out.chars().count() < 12 {
            continue;
        }
        return cut(&out, 200);
    }
    String::new()
}

/// `s` cut at a word near `max` characters, with "…".
pub fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max).collect();
    let at = head.rfind(' ').filter(|&i| i > max / 2).unwrap_or(head.len());
    format!("{}…", head[..at].trim_end_matches([',', ';', ':', ' ']))
}

/// What the editor refuses to save.
pub fn check_skill_md(text: &str) -> Result<Frontmatter, String> {
    let fm = frontmatter(text).ok_or("SKILL.md must start with a frontmatter block between --- lines.")?;
    if fm.name.is_none() {
        return Err("The frontmatter needs a name.".into());
    }
    if fm.description.is_none() {
        return Err("The frontmatter needs a description: agents use it to decide when to load the skill.".into());
    }
    Ok(fm)
}

/// Files in a skill that agents may run.
pub fn is_script(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.starts_with("scripts/")
        || [".sh", ".bash", ".ps1", ".bat", ".cmd", ".py", ".js", ".mjs", ".cjs", ".ts", ".rb", ".pl", ".exe"].iter().any(|e| lower.ends_with(e))
}

// ── Paths ─────────────────────────────────────────────────────────────────────

/// A project folder from the page: absolute, existing, a directory.
pub fn project_dir(path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path.trim());
    if !p.is_absolute() {
        return Err("Pick a project folder.".into());
    }
    let p = p.canonicalize().map_err(|_| format!("{path} was not found."))?;
    if !p.is_dir() {
        return Err(format!("{path} is not a folder."));
    }
    Ok(strip_verbatim(p))
}

/// `\\?\C:\x` → `C:\x`: what canonicalize gives on Windows confuses child processes.
fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p,
    }
}

/// Whether `file` is a Markdown file inside a `skills` folder, in `project`
/// or in the user's home: the only files the editor may read or write.
pub fn editable(file: &Path, project: Option<&Path>, home: &Path) -> bool {
    if file.components().any(|c| matches!(c, Component::ParentDir)) {
        return false;
    }
    if !file.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")) {
        return false;
    }
    let in_skills = file.components().any(|c| c.as_os_str() == "skills");
    let under = |root: &Path| file.starts_with(root);
    in_skills && (project.is_some_and(under) || under(home))
}

/// The real path of a file the editor works on, checked.
pub fn editable_path(path: &str, project: Option<&str>) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    let real = if p.exists() { strip_verbatim(p.canonicalize().map_err(|e| e.to_string())?) } else { p };
    let project = project.map(project_dir).transpose()?;
    let home = strip_verbatim(crate::platform::home_dir().canonicalize().unwrap_or_else(|_| crate::platform::home_dir()));
    if !editable(&real, project.as_deref(), &home) {
        return Err("Only the Markdown files of a skill can be opened here.".into());
    }
    Ok(real)
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
pub struct TestDir(PathBuf);

#[cfg(test)]
impl TestDir {
    pub fn new(name: &str) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!("groovy-skills-{name}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
}

#[cfg(test)]
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontmatter_is_read() {
        let md = "---\nname: frontend-design\ndescription: \"Build UIs: pretty ones\"\nallowed-tools:\n  - Bash(npm run *)\n  - Read\nlicense: MIT\n---\n# Body\n";
        let fm = frontmatter(md).unwrap();
        assert_eq!(fm.name.as_deref(), Some("frontend-design"));
        assert_eq!(fm.description.as_deref(), Some("Build UIs: pretty ones"));
        assert_eq!(fm.allowed_tools, vec!["Bash(npm run *)", "Read"]);
        let inline = frontmatter("---\nname: x\nallowed-tools: [Bash, Write]\n---\n").unwrap();
        assert_eq!(inline.allowed_tools, vec!["Bash", "Write"]);
        assert!(frontmatter("# no frontmatter").is_none());
    }

    #[test]
    fn long_descriptions_over_several_lines_are_read() {
        let folded = frontmatter("---\nname: x\ndescription: >\n  Fills PDF forms.\n  Use when a form arrives.\nlicense: MIT\n---\n").unwrap();
        assert_eq!(folded.description.as_deref(), Some("Fills PDF forms. Use when a form arrives."));
        let plain = frontmatter("---\nname: x\ndescription: Fills PDF forms,\n  and more.\n---\n").unwrap();
        assert_eq!(plain.description.as_deref(), Some("Fills PDF forms, and more."));
        let last = frontmatter("---\nname: x\ndescription: |\n  Line one.\n---\n").unwrap();
        assert_eq!(last.description.as_deref(), Some("Line one."));
        assert_eq!(frontmatter("---\nname: x\ndescription: >\n---\n").unwrap().description, None);
    }

    #[test]
    fn a_skill_without_a_description_gets_one_from_its_body() {
        let md = "---\nname: x\n---\n# Title\n\n```sh\nnpm i\n```\n\nHelps you write **release notes** from [git log](https://git-scm.com).\n";
        assert_eq!(fallback_description(md), "Helps you write release notes from git log.");
        assert_eq!(fallback_description("---\nname: x\n---\n# Only a title\n"), "");
        let long = format!("---\n---\n{}", "word ".repeat(80));
        let d = fallback_description(&long);
        assert!(d.ends_with('…') && d.chars().count() <= 201, "{d}");
    }

    #[test]
    fn the_editor_checks_what_it_saves() {
        assert!(check_skill_md("---\nname: x\ndescription: does y\n---\nbody").is_ok());
        assert!(check_skill_md("---\nname: x\n---\nbody").is_err());
        assert!(check_skill_md("body").is_err());
    }

    #[test]
    fn scripts_are_flagged() {
        assert!(is_script("scripts/setup.md"));
        assert!(is_script("tools/run.PS1"));
        assert!(!is_script("SKILL.md"));
        assert!(!is_script("reference/api.md"));
    }

    #[test]
    fn only_skill_markdown_is_editable() {
        let home = Path::new("/home/me");
        let project = Path::new("/work/app");
        assert!(editable(Path::new("/work/app/.claude/skills/x/SKILL.md"), Some(project), home));
        assert!(editable(Path::new("/home/me/.claude/skills/x/SKILL.md"), None, home));
        assert!(!editable(Path::new("/work/app/.claude/skills/x/run.sh"), Some(project), home));
        assert!(!editable(Path::new("/work/app/README.md"), Some(project), home));
        assert!(!editable(Path::new("/etc/skills/x.md"), Some(project), home));
        assert!(!editable(Path::new("/work/app/.claude/skills/../../../etc/x.md"), Some(project), home));
    }
}
