// The Coding Studio's pure parts for its native page (Rust UI stage 6, item 3):
// src/studio/ai.ts's proposals (files proposed in full under "### path"
// headings, commands in ```shell blocks), src/core/diff.ts's line diff
// (fromEdit / fromNew, the same guards), and the editor's own rules (line
// endings, indenting, the size it edits). Nothing here writes or runs
// anything: the page shows proposals as diffs with Apply / Reject, and
// commands with Run, which go through studio.rs's checks and questions.

// ── Proposals (src/studio/ai.ts) ─────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileProposal {
    pub path: String,
    pub content: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Proposals {
    pub files: Vec<FileProposal>,
    pub commands: Vec<String>,
}

const SHELL_LANGS: [&str; 10] = ["shell", "sh", "bash", "powershell", "ps", "ps1", "cmd", "bat", "console", "terminal"];
const BARE: [&str; 8] = ["Makefile", "Dockerfile", "LICENSE", "Procfile", "Gemfile", "Rakefile", "Justfile", "CODEOWNERS"];

/// A proposed path is only taken when it is relative and stays inside the project.
pub fn safe_path(raw: &str) -> Option<String> {
    let p = raw.trim().trim_matches('`').replace('\\', "/");
    let p = p.strip_prefix("./").unwrap_or(&p).to_string();
    if p.is_empty() || p.encode_utf16().count() > 260 {
        return None;
    }
    let b = p.as_bytes();
    if p.starts_with('/') || (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':') || p.contains('\0') {
        return None;
    }
    let parts: Vec<&str> = p.split('/').collect();
    if parts.iter().any(|s| *s == ".." || s.is_empty()) {
        return None;
    }
    if !p.chars().all(|c| c.is_ascii_alphanumeric() || "_.- /@+()[]".contains(c)) {
        return None;
    }
    // A file name: with an extension, or one of the usual bare names ("### Explanation" is a heading).
    let base = parts[parts.len() - 1];
    if !base.contains('.') && !BARE.contains(&base) {
        return None;
    }
    Some(p)
}

/// `^#{2,4}\s+(?:File:\s*)?`?([^`]+?)`?\s*$`: the heading's path, as written.
fn heading(line: &str) -> Option<&str> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if !(2..=4).contains(&hashes) {
        return None;
    }
    let rest = &line[hashes..];
    if !rest.starts_with(|c: char| c.is_whitespace()) {
        return None;
    }
    let mut rest = rest.trim_start();
    if let Some(r) = rest.strip_prefix("File:") {
        rest = r.trim_start();
    }
    let rest = rest.strip_prefix('`').unwrap_or(rest).trim_end();
    let rest = rest.strip_suffix('`').unwrap_or(rest);
    (!rest.is_empty() && !rest.contains('`')).then_some(rest)
}

/// `^(`{3,}|~{3,})\s*([\w+#.-]*)\s*$`: the fence and its language.
fn fence(line: &str) -> Option<(char, usize, String)> {
    let c = line.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = line.chars().take_while(|x| *x == c).count();
    if n < 3 {
        return None;
    }
    let lang = line[n..].trim();
    lang.chars().all(|x| x.is_ascii_alphanumeric() || "_+#.-".contains(x)).then(|| (c, n, lang.to_lowercase()))
}

/// Files and commands found in an answer, in order. A later block for the same path wins.
pub fn parse_proposals(answer: &str) -> Proposals {
    let mut files: Vec<FileProposal> = Vec::new();
    let mut commands = Vec::new();
    let lines: Vec<&str> = answer.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    let mut pending: Option<String> = None;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(h) = heading(line) {
            pending = safe_path(h);
            i += 1;
            continue;
        }
        let Some((c, n, lang)) = fence(line) else {
            // A heading only names the file when its code block comes right after it.
            if !line.trim().is_empty() {
                pending = None;
            }
            i += 1;
            continue;
        };
        let mut body = Vec::new();
        let mut j = i + 1;
        while j < lines.len() {
            let l = lines[j];
            let run = l.chars().take_while(|x| *x == c).count();
            if run >= n && l[run * c.len_utf8()..].trim().is_empty() {
                break;
            }
            body.push(l);
            j += 1;
        }
        i = j + 1;
        let text = body.join("\n");
        if SHELL_LANGS.contains(&lang.as_str()) && pending.is_none() {
            for l in text.split('\n') {
                let t = l.trim_start();
                let t = match t.strip_prefix(['$', '>']) {
                    Some(r) if r.starts_with(char::is_whitespace) => r,
                    _ => t,
                };
                let t = t.trim();
                if !t.is_empty() && !t.starts_with('#') && t.encode_utf16().count() <= 1000 {
                    commands.push(t.to_string());
                }
            }
        } else if let Some(path) = pending.take() {
            let content = if text.ends_with('\n') || text.is_empty() { text } else { format!("{text}\n") };
            match files.iter_mut().find(|f| f.path == path) {
                Some(f) => f.content = content,
                None => files.push(FileProposal { path, content }),
            }
        }
        pending = None;
    }
    Proposals { files, commands }
}

// ── Line diff (src/core/diff.ts) ─────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Context,
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    pub text: String,
    /// 1-based; -1 for pure adds.
    pub orig: i64,
    /// 1-based; -1 for pure removes.
    pub new: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    pub orig_start: i64,
    pub new_start: i64,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDiff {
    pub added: usize,
    pub removed: usize,
    pub hunks: Vec<Hunk>,
    pub too_large: bool,
    pub new_file: bool,
}

pub const DIFF_MAX_BYTES: usize = 200 * 1024;
pub const DIFF_MAX_LINES: usize = 4000;
const DIFF_MAX_CELLS: usize = 1_000_000;
const CONTEXT: usize = 3;

fn split_lines(text: &str) -> Vec<String> {
    let mut parts: Vec<String> = text.replace("\r\n", "\n").split('\n').map(String::from).collect();
    if parts.last().is_some_and(|l| l.is_empty()) {
        parts.pop();
    }
    parts
}

pub fn from_edit(old: &str, new: &str) -> FileDiff {
    if old.len() + new.len() > DIFF_MAX_BYTES {
        return count_fallback(old, new);
    }
    let (a, b) = (split_lines(old), split_lines(new));
    if a.len() + b.len() > DIFF_MAX_LINES || a.len() * b.len() > DIFF_MAX_CELLS {
        return count_fallback(old, new);
    }
    let flat = diff_lines(&a, &b);
    let added = flat.iter().filter(|l| l.kind == Kind::Added).count();
    let removed = flat.iter().filter(|l| l.kind == Kind::Removed).count();
    FileDiff { added, removed, hunks: hunks(&flat), too_large: false, new_file: false }
}

pub fn from_new(content: &str) -> FileDiff {
    if content.len() > DIFF_MAX_BYTES {
        return FileDiff { added: content.split('\n').count(), removed: 0, hunks: vec![], too_large: true, new_file: true };
    }
    let lines = split_lines(content);
    if lines.len() > DIFF_MAX_LINES {
        return FileDiff { added: lines.len(), removed: 0, hunks: vec![], too_large: true, new_file: true };
    }
    let all: Vec<Line> = lines.into_iter().enumerate().map(|(i, text)| Line { kind: Kind::Added, text, orig: -1, new: i as i64 + 1 }).collect();
    let added = all.len();
    let hunks = if all.is_empty() { vec![] } else { vec![Hunk { orig_start: 0, new_start: 1, lines: all }] };
    FileDiff { added, removed: 0, hunks, too_large: false, new_file: true }
}

fn diff_lines(a: &[String], b: &[String]) -> Vec<Line> {
    let (m, n) = (a.len(), b.len());
    let w = n + 1;
    let mut dp = vec![0u16; (m + 1) * w];
    for i in 1..=m {
        for j in 1..=n {
            dp[i * w + j] = if a[i - 1] == b[j - 1] { dp[(i - 1) * w + j - 1] + 1 } else { dp[(i - 1) * w + j].max(dp[i * w + j - 1]) };
        }
    }
    let mut matches = Vec::new();
    let (mut i, mut j) = (m, n);
    while i > 0 && j > 0 {
        if a[i - 1] == b[j - 1] {
            matches.push((i - 1, j - 1));
            i -= 1;
            j -= 1;
        } else if dp[(i - 1) * w + j] >= dp[i * w + j - 1] {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    matches.reverse();
    let mut out = Vec::new();
    let (mut po, mut pn) = (0usize, 0usize);
    let removed = |k: usize| Line { kind: Kind::Removed, text: a[k].clone(), orig: k as i64 + 1, new: -1 };
    let added = |k: usize| Line { kind: Kind::Added, text: b[k].clone(), orig: -1, new: k as i64 + 1 };
    for (oi, ni) in matches {
        out.extend((po..oi).map(removed));
        out.extend((pn..ni).map(added));
        out.push(Line { kind: Kind::Context, text: a[oi].clone(), orig: oi as i64 + 1, new: ni as i64 + 1 });
        (po, pn) = (oi + 1, ni + 1);
    }
    out.extend((po..m).map(removed));
    out.extend((pn..n).map(added));
    out
}

fn hunks(lines: &[Line]) -> Vec<Hunk> {
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        if l.kind == Kind::Context {
            continue;
        }
        let (start, end) = (i.saturating_sub(CONTEXT), (i + CONTEXT).min(lines.len() - 1));
        match merged.last_mut() {
            Some(last) if start <= last.1 + 1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
        .into_iter()
        .map(|(s, e)| {
            let ls = lines[s..=e].to_vec();
            Hunk { orig_start: ls.iter().find(|l| l.orig > 0).map_or(1, |l| l.orig), new_start: ls.iter().find(|l| l.new > 0).map_or(1, |l| l.new), lines: ls }
        })
        .collect()
}

fn count_fallback(old: &str, new: &str) -> FileDiff {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.split('\n').collect(), new.split('\n').collect());
    let (sa, sb): (std::collections::HashSet<&str>, std::collections::HashSet<&str>) = (a.iter().copied().collect(), b.iter().copied().collect());
    let added = b.iter().filter(|l| !l.is_empty() && !sa.contains(*l)).count();
    let removed = a.iter().filter(|l| !l.is_empty() && !sb.contains(*l)).count();
    FileDiff { added, removed, hunks: vec![], too_large: true, new_file: false }
}

/// The diff as the page's lines: (−1 removed, 0 context or a hunk's header, 1 added, 2 header), at most `max`.
pub fn shown(d: &FileDiff, max: usize) -> Vec<(i8, String)> {
    let mut out = Vec::new();
    for h in &d.hunks {
        out.push((2, format!("@@ −{} +{} @@", h.orig_start, h.new_start)));
        for l in &h.lines {
            let (k, s) = match l.kind {
                Kind::Added => (1, '+'),
                Kind::Removed => (-1, '−'),
                Kind::Context => (0, ' '),
            };
            out.push((k, format!("{s} {}", l.text.replace('\t', "    "))));
        }
    }
    out.truncate(max);
    out
}

// ── The editor's own rules ───────────────────────────────────────────────────

/// What the native editor edits: larger files (up to studio.rs's 2 MB read) are shown read-only.
pub const EDIT_MAX_BYTES: u64 = 1024 * 1024;
pub const EDIT_MAX_LINES: usize = 50_000;
/// studio_write's limit, the web editor's and the native one's.
pub const SAVE_MAX_BYTES: usize = 8 * 1024 * 1024;
/// A Tab's indent (the web editor's two spaces).
pub const INDENT: &str = "  ";

pub fn editable(size: u64, text: &str) -> bool {
    size <= EDIT_MAX_BYTES && text.lines().count() <= EDIT_MAX_LINES
}

/// The file's line ending, kept when it is saved: CRLF if it has one, else LF.
pub fn crlf(text: &str) -> bool {
    text.contains("\r\n")
}

/// RichEdit's text (paragraphs end in CR) as written to disk.
pub fn to_disk(rich: &str, crlf: bool) -> String {
    let lf = rich.replace("\r\n", "\n").replace('\r', "\n");
    if crlf {
        lf.replace('\n', "\r\n")
    } else {
        lf
    }
}

/// The indent a new line takes after `before` (the line up to the caret): its own, one more
/// after an opening bracket or a colon.
pub fn auto_indent(before: &str) -> String {
    let own: String = before.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    match before.trim_end().chars().last() {
        Some('{' | '[' | '(' | ':') => format!("{own}{INDENT}"),
        _ => own,
    }
}

/// How many characters Shift+Tab takes off the start of `line` (one indent, or a tab).
pub fn outdent(line: &str) -> usize {
    if line.starts_with('\t') {
        return 1;
    }
    line.chars().take(INDENT.len()).take_while(|c| *c == ' ').count()
}

/// A gutter's width in digits for `lines` lines (at least 3).
pub fn gutter_digits(lines: usize) -> usize {
    lines.max(1).to_string().len().max(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    // tests/studio.test.mjs, ported.
    #[test]
    fn files_proposed_under_headings_commands_in_shell_blocks() {
        let answer = [
            "Here is the calculator.",
            "",
            "### src/main.py",
            "```python",
            "print(1 + 1)",
            "```",
            "",
            "#### `README.md`",
            "```markdown",
            "# Calc",
            "```",
            "",
            "Run it with:",
            "```shell",
            "$ python src/main.py",
            "# a comment",
            "pip install -r requirements.txt",
            "```",
            "",
            "```python",
            "not a file: no heading",
            "```",
        ]
        .join("\n");
        let p = parse_proposals(&answer);
        assert_eq!(
            p.files,
            vec![FileProposal { path: "src/main.py".into(), content: "print(1 + 1)\n".into() }, FileProposal { path: "README.md".into(), content: "# Calc\n".into() }]
        );
        assert_eq!(p.commands, vec!["python src/main.py", "pip install -r requirements.txt"]);
    }

    #[test]
    fn the_last_block_for_a_path_wins_and_longer_fences_hold_inner_ones() {
        let p = parse_proposals("### a.md\n````md\n```js\nx\n```\n````\n### a.md\n```\nv2\n```");
        assert_eq!(p.files, vec![FileProposal { path: "a.md".into(), content: "v2\n".into() }]);
        let q = parse_proposals("### doc.md\n````md\n```js\nx\n```\n````");
        assert_eq!(q.files[0].content, "```js\nx\n```\n");
        // CRLF answers too.
        let r = parse_proposals("### a.rs\r\n```rust\r\nfn x() {}\r\n```\r\n");
        assert_eq!(r.files[0].content, "fn x() {}\n");
    }

    #[test]
    fn paths_that_leave_the_project_are_refused() {
        assert_eq!(safe_path("src/app.ts").as_deref(), Some("src/app.ts"));
        assert_eq!(safe_path("./src/app.ts").as_deref(), Some("src/app.ts"));
        assert_eq!(safe_path("src\\win.rs").as_deref(), Some("src/win.rs"));
        for bad in ["../x", "/etc/passwd", "C:\\Windows\\x", "a//b", "a/../b", "", "x\u{0}y", "a;rm -rf.sh"] {
            assert_eq!(safe_path(bad), None, "{bad}");
        }
        assert!(parse_proposals("### ../../evil.sh\n```\nboom\n```").files.is_empty());
        assert!(parse_proposals("### Explanation\n```python\nx\n```").files.is_empty());
        assert!(parse_proposals("### main.py\nSome words first.\n```python\nx\n```").files.is_empty());
        assert_eq!(parse_proposals("### Makefile\n```make\nall:\n```").files, vec![FileProposal { path: "Makefile".into(), content: "all:\n".into() }]);
        assert_eq!(parse_proposals("##### deep.rs\n```\nx\n```").files, vec![], "five hashes are not a file heading");
    }

    // tests/diff.test.mjs, ported.
    #[test]
    fn diffs_as_the_web_draws_them() {
        let d = from_edit("", "hello\nworld\n");
        assert_eq!((d.added, d.removed, d.too_large, d.hunks.len()), (2, 0, false, 1));
        let d = from_edit("hello\nworld\n", "");
        assert_eq!((d.added, d.removed, d.hunks.len()), (0, 2, 1));
        let d = from_edit("foo\nbar\nbaz\n", "foo\nqux\nbaz\n");
        let got: Vec<(Kind, &str, i64, i64)> = d.hunks[0].lines.iter().map(|l| (l.kind, l.text.as_str(), l.orig, l.new)).collect();
        assert_eq!(got, vec![(Kind::Context, "foo", 1, 1), (Kind::Removed, "bar", 2, -1), (Kind::Added, "qux", -1, 2), (Kind::Context, "baz", 3, 3)]);
        let d = from_new("line1\nline2\nline3\n");
        assert!(d.new_file && d.added == 3 && d.hunks[0].lines.iter().all(|l| l.kind == Kind::Added));
        let d = from_edit("a\r\nb\r\n", "a\r\nc\r\n");
        assert_eq!((d.added, d.removed), (1, 1));
        let d = from_edit("hello", "hello\nworld");
        assert_eq!((d.added, d.removed), (1, 0));
    }

    #[test]
    fn three_lines_of_context_and_separate_hunks() {
        let lines: Vec<String> = (1..=10).map(|i| format!("line{i}")).collect();
        let mut changed = lines.clone();
        changed[4] = "changed".into();
        let d = from_edit(&format!("{}\n", lines.join("\n")), &format!("{}\n", changed.join("\n")));
        assert_eq!((d.added, d.removed, d.hunks.len()), (1, 1, 1));
        assert_eq!(d.hunks[0].lines.iter().filter(|l| l.kind == Kind::Context).count(), 6);
        assert_eq!((d.hunks[0].orig_start, d.hunks[0].new_start), (2, 2));
        let lines: Vec<String> = (0..30).map(|i| format!("l{i}")).collect();
        let changed: Vec<String> = lines.iter().enumerate().map(|(i, l)| if i == 2 || i == 25 { format!("{l}!") } else { l.clone() }).collect();
        let d = from_edit(&lines.join("\n"), &changed.join("\n"));
        assert_eq!((d.hunks.len(), d.added, d.removed), (2, 2, 2));
        let shown = shown(&d, 1000);
        assert_eq!(shown[0], (2, "@@ −1 +1 @@".to_string()));
        assert!(shown.iter().any(|(k, s)| *k == 1 && s == "+ l2!") && shown.iter().any(|(k, s)| *k == -1 && s == "− l2"));
    }

    #[test]
    fn the_size_guards() {
        let d = from_edit(&"x".repeat(150 * 1024), &"y".repeat(60 * 1024));
        assert!(d.too_large && d.hunks.is_empty() && d.added == 1 && d.removed == 1);
        assert!(from_edit(&"é".repeat(60 * 1024), &"è".repeat(60 * 1024)).too_large, "UTF-8 bytes, not characters");
        let many: String = (0..1001).map(|i| format!("line{i}")).collect::<Vec<_>>().join("\n");
        let d = from_edit(&many, &format!("{many}\nextra"));
        assert!(d.too_large && d.hunks.is_empty());
        let d = from_new(&"x\n".repeat(DIFF_MAX_LINES + 1));
        assert!(d.too_large && d.new_file && d.hunks.is_empty() && d.added > 0);
    }

    #[test]
    fn the_editor_keeps_line_endings_and_indents() {
        assert!(crlf("a\r\nb") && !crlf("a\nb"));
        assert_eq!(to_disk("a\rb\r", false), "a\nb\n");
        assert_eq!(to_disk("a\rb\r", true), "a\r\nb\r\n");
        assert_eq!(to_disk("a\r\nb", true), "a\r\nb");
        assert_eq!(auto_indent("    let x = 1;"), "    ");
        assert_eq!(auto_indent("fn main() {"), "  ");
        assert_eq!(auto_indent("\tif x:"), "\t  ");
        assert_eq!(auto_indent("plain"), "");
        assert_eq!((outdent("    x"), outdent(" x"), outdent("\tx"), outdent("x")), (2, 1, 1, 0));
        assert_eq!((gutter_digits(5), gutter_digits(12_345)), (3, 5));
        assert!(editable(10, "a\nb") && !editable(EDIT_MAX_BYTES + 1, "") && !editable(10, &"\n".repeat(EDIT_MAX_LINES + 1)));
    }
}
