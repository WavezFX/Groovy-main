// Sign in to a subscription, end to end (owner, 2 Dec: "some have no sign in,
// or it's made to sign in, or sign in doesn't even work").
//
// Each plan is used only through its vendor's own command-line tool and that
// tool's own sign-in (their terms): Groovy has no OAuth of its own, shows no
// login page of its own, never asks for a password and never reads, copies,
// logs or sends a token. It only
//   - installs the official tool when the user says yes (the vendor's own
//     installer, winget package or npm package, nothing else),
//   - starts the tool's own login (`claude auth login`, `codex login`, the
//     Gemini tool's "Sign in with Google" on its first start), which opens the
//     browser itself,
//   - watches for the result: the tool's own status command
//     (`claude auth status`, `codex login status`) or, where there is none,
//     whether the tool's sign-in file exists (never its contents),
//   - signs out with the tool's own command (`claude auth logout`,
//     `codex logout`); the Gemini tool has none, so its cached sign-in file is
//     deleted unread.
// Commands as documented on 2 Dec 2026: code.claude.com/docs/en/cli-reference
// and /setup, the Codex CLI's `login` docs, geminicli.com/docs (see
// docs/ui/brains/NOTES.md).

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Serialize;

use super::cli::{signed_in as file_signed_in, SUBSCRIPTIONS};

/// A sign-in that isn't finished after this is stopped.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// A status command that takes longer than this counts as "don't know".
const STATUS_TIMEOUT: Duration = Duration::from_secs(15);
/// One install step may take this long (Node.js through winget is the slow one).
const STEP_TIMEOUT: Duration = Duration::from_secs(15 * 60);

pub fn known(id: &str) -> Option<&'static str> {
    SUBSCRIPTIONS.iter().copied().find(|t| *t == id)
}

/// The program each subscription runs.
pub fn program(tool: &str) -> Option<&'static str> {
    match tool {
        "claude-code" => Some("claude"),
        "codex" => Some("codex"),
        "gemini-cli" => Some("gemini"),
        _ => None,
    }
}

// ── Finding the tool ─────────────────────────────────────────────────────────

/// Where the official installers put the tools, for when Groovy's own PATH is
/// older than the install (it was started before, or the installer only told
/// new terminals): the native Claude installer, winget's links, npm's global
/// folder, Node.js itself.
pub fn extra_dirs() -> Vec<PathBuf> {
    let home = crate::platform::home_dir();
    let mut v = vec![home.join(".local").join("bin")];
    if cfg!(windows) {
        let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
        if let Some(l) = env("LOCALAPPDATA") {
            v.push(l.join("Microsoft").join("WinGet").join("Links"));
        }
        if let Some(a) = env("APPDATA") {
            v.push(a.join("npm"));
        }
        v.push(env("ProgramFiles").unwrap_or_else(|| PathBuf::from(r"C:\Program Files")).join("nodejs"));
    } else {
        v.push(home.join(".npm-global").join("bin"));
    }
    v
}

/// A program on PATH, else in one of `extra_dirs`.
pub fn find(name: &str) -> Option<PathBuf> {
    crate::skills::cli::which(name).or_else(|| find_in(name, &extra_dirs()))
}

pub fn find_in(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let exts: &[&str] = if cfg!(windows) { &[".exe", ".cmd"] } else { &[""] };
    dirs.iter().flat_map(|d| exts.iter().map(move |e| d.join(format!("{name}{e}")))).find(|p| p.is_file())
}

/// PATH for a tool Groovy starts: its own, then `extra_dirs`, so an npm
/// tool's `.cmd` finds `node` even right after Node.js was installed.
pub fn child_path() -> std::ffi::OsString {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for d in extra_dirs() {
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

// ── Signed in? ───────────────────────────────────────────────────────────────

/// What the tool says about the user's sign-in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub signed_in: bool,
    /// "you@example.com", when the tool says.
    pub account: Option<String>,
    /// The plan, when the tool says ("Max", "Pro", "ChatGPT").
    pub plan: Option<String>,
    /// Signed in with an API key rather than the plan (then the key pays).
    pub with_key: bool,
}

/// The tool's own status command, when it has one.
pub fn status_args(tool: &str) -> Option<&'static [&'static str]> {
    match tool {
        // JSON; exit 0 when logged in, 1 when not (cli-reference).
        "claude-code" => Some(&["auth", "status"]),
        // "Logged in using ChatGPT" and exit 0, "Not logged in" and exit 1.
        "codex" => Some(&["login", "status"]),
        // The Gemini tool has no status command: its cached sign-in file says.
        _ => None,
    }
}

/// Reads a status command's answer. `ok`: it exited 0.
pub fn read_status(tool: &str, ok: bool, out: &str) -> Status {
    match tool {
        "claude-code" => {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(out.trim()) else {
                return Status { signed_in: ok, ..Status::default() };
            };
            let s = |path: &[&str]| {
                let mut at = &v;
                for k in path {
                    at = at.get(*k)?;
                }
                at.as_str().map(str::to_string).filter(|s| !s.trim().is_empty())
            };
            let method = s(&["authMethod"]).unwrap_or_default();
            let signed_in = v.get("loggedIn").and_then(|b| b.as_bool()).unwrap_or(ok) && method != "none";
            let account = s(&["email"]).or_else(|| s(&["account", "email"])).or_else(|| s(&["oauthAccount", "emailAddress"]));
            let plan = s(&["subscriptionType"]).map(|p| capitalise(&p));
            Status { signed_in, account, plan, with_key: method.starts_with("api_key") }
        }
        "codex" => {
            let lower = out.to_ascii_lowercase();
            let signed_in = ok && !lower.contains("not logged in");
            let account = out.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '@' && c != '.' && c != '_' && c != '-' && c != '+')).find(|w| w.contains('@') && w.contains('.')).map(str::to_string);
            let with_key = lower.contains("api key");
            let plan = (signed_in && lower.contains("chatgpt")).then(|| "ChatGPT".to_string());
            Status { signed_in, account, plan, with_key }
        }
        _ => Status { signed_in: ok, ..Status::default() },
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// The Gemini tool's own folder (GEMINI_CLI_HOME moves it).
pub fn gemini_dir(home: &Path) -> PathBuf {
    std::env::var_os("GEMINI_CLI_HOME").map(PathBuf::from).unwrap_or_else(|| home.to_path_buf()).join(".gemini")
}

/// The account the Gemini tool signed in with: `google_accounts.json` holds
/// only the address ("active"), no token. The token file is never opened.
pub fn gemini_account(home: &Path) -> Option<String> {
    let text = std::fs::read_to_string(gemini_dir(home).join("google_accounts.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.get("active")?.as_str().filter(|s| s.contains('@')).map(str::to_string)
}

/// Signed in, by file only (cheap, no process): the tool's sign-in file exists.
pub fn by_file(tool: &str, home: &Path) -> bool {
    match tool {
        "gemini-cli" => gemini_dir(home).join("oauth_creds.json").is_file() || file_signed_in(tool, home),
        "claude-code" => {
            std::env::var_os("CLAUDE_CONFIG_DIR").is_some_and(|d| Path::new(&d).join(".credentials.json").is_file()) || file_signed_in(tool, home)
        }
        _ => file_signed_in(tool, home),
    }
}

/// Asks the tool (`exe`) itself; falls back to the sign-in file when it has no
/// status command or the command didn't answer.
pub fn check(tool: &str, exe: &Path, home: &Path) -> Status {
    let Some(args) = status_args(tool) else {
        let signed_in = by_file(tool, home);
        return Status { signed_in, account: signed_in.then(|| gemini_account(home)).flatten(), plan: None, with_key: false };
    };
    match run_quiet(exe, args, STATUS_TIMEOUT) {
        Some((ok, out)) => read_status(tool, ok, &out),
        None => Status { signed_in: by_file(tool, home), ..Status::default() },
    }
}

/// Runs a short command with no window and no input; None when it couldn't
/// start or took longer than `timeout` (then it is killed).
fn run_quiet(exe: &Path, args: &[&str], timeout: Duration) -> Option<(bool, String)> {
    use std::io::Read;
    let mut cmd = Command::new(exe);
    cmd.args(args).env("PATH", child_path()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = crate::platform::no_console(&mut cmd).spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let started = Instant::now();
    let status = loop {
        if let Ok(Some(s)) = child.try_wait() {
            break s;
        }
        if started.elapsed() > timeout {
            kill_tree(&mut child);
            return None;
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    Some((status.success(), reader.join().unwrap_or_default()))
}

/// What Groovy last learned from a tool's status, so the brain's `auth()`
/// doesn't need to start a process: set by the Brains page, a sign-in, a
/// sign-out and a turn that failed for want of a sign-in.
static KNOWN: Mutex<Vec<(&'static str, bool)>> = Mutex::new(Vec::new());

pub fn remember(tool: &'static str, signed_in: bool) {
    let mut k = KNOWN.lock().unwrap();
    k.retain(|(t, _)| *t != tool);
    k.push((tool, signed_in));
}

/// Signed in, as far as Groovy knows without asking: the last status it
/// learned, else whether the sign-in file exists.
pub fn signed_in_now(tool: &'static str, home: &Path) -> bool {
    let known = KNOWN.lock().unwrap().iter().find(|(t, _)| *t == tool).map(|(_, s)| *s);
    known.unwrap_or_else(|| by_file(tool, home))
}

// ── Problems from using the plan ─────────────────────────────────────────────

/// Why the plan didn't answer last time, shown on its card with the next step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    /// The plan's usage ran out for now.
    Limit,
    /// The account's plan doesn't include this tool.
    NoAccess,
    /// The tool says it isn't signed in (any more).
    SignedOut,
}

/// Reads a tool's error. None: nothing the user can act on.
pub fn problem_of(err: &str) -> Option<Problem> {
    let e = err.to_ascii_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| e.contains(x));
    if has(&["usage limit", "rate limit", "rate_limit", "429", "quota", "limit reached", "hit your limit", "resource_exhausted", "too many requests"]) {
        Some(Problem::Limit)
    } else if has(&["does not have access", "doesn't have access", "not available on your plan", "not included in your plan", "upgrade your plan", "requires a paid", "free plan", "not entitled", "no active subscription", "subscription required", "403"]) {
        Some(Problem::NoAccess)
    } else if has(&["not logged in", "not signed in", "please log in", "please login", "run /login", "login expired", "log in again", "unauthorized", "401", "invalid api key", "authentication", "auth method"]) {
        Some(Problem::SignedOut)
    } else {
        None
    }
}

static PROBLEMS: Mutex<Vec<(&'static str, Problem, String)>> = Mutex::new(Vec::new());

/// After each turn of a subscription's tool: an error worth showing is kept
/// (with the tool's own last line), a good answer clears it.
pub fn note_turn(tool: &'static str, result: &Result<String, String>) {
    let mut p = PROBLEMS.lock().unwrap();
    p.retain(|(t, _, _)| *t != tool);
    if let Err(e) = result {
        if let Some(problem) = problem_of(e) {
            p.push((tool, problem, e.chars().take(300).collect()));
            drop(p);
            if problem == Problem::SignedOut {
                remember(tool, false);
            }
        }
    }
}

pub fn problem(tool: &str) -> Option<(Problem, String)> {
    PROBLEMS.lock().unwrap().iter().find(|(t, _, _)| *t == tool).map(|(_, p, d)| (*p, d.clone()))
}

fn clear_problem(tool: &str) {
    PROBLEMS.lock().unwrap().retain(|(t, _, _)| *t != tool);
}

// ── Sign in ──────────────────────────────────────────────────────────────────

/// The tool's own login.
pub fn login_args(tool: &str) -> &'static [&'static str] {
    match tool {
        // Opens the browser; "Login successful", then exits.
        "claude-code" => &["auth", "login"],
        // Opens the browser (a local callback); exits when done.
        "codex" => &["login"],
        // No login command: on its first start the tool asks how to sign in;
        // "Sign in with Google" opens the browser. Groovy closes it once
        // the sign-in file exists.
        _ => &[],
    }
}

/// The tool's own logout, when it has one.
pub fn logout_args(tool: &str) -> Option<&'static [&'static str]> {
    match tool {
        "claude-code" => Some(&["auth", "logout"]),
        "codex" => Some(&["logout"]),
        _ => None,
    }
}

struct Pending {
    child: Child,
    started: Instant,
}

static PENDING: Mutex<Vec<(&'static str, Pending)>> = Mutex::new(Vec::new());

/// Starts the tool's own login, in a console window of its own on Windows
/// (it may print a code or a link to paste).
pub fn start_login(tool: &'static str, exe: &Path) -> Result<(), String> {
    cancel_login(tool);
    clear_problem(tool);
    let mut cmd = Command::new(exe);
    cmd.args(login_args(tool)).env("PATH", child_path()).current_dir(crate::platform::home_dir());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        cmd.creation_flags(CREATE_NEW_CONSOLE);
    }
    #[cfg(not(windows))]
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let child = cmd.spawn().map_err(|e| format!("{tool} didn't start: {e}"))?;
    crate::platform::contain(&child);
    PENDING.lock().unwrap().push((tool, Pending { child, started: Instant::now() }));
    Ok(())
}

pub fn cancel_login(tool: &str) {
    let mut p = PENDING.lock().unwrap();
    if let Some(i) = p.iter().position(|(t, _)| *t == tool) {
        let (_, mut pending) = p.remove(i);
        kill_tree(&mut pending.child);
    }
}

pub fn signing_in(tool: &str) -> bool {
    PENDING.lock().unwrap().iter().any(|(t, _)| *t == tool)
}

/// Where a sign-in Groovy started stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum SignIn {
    /// No sign-in running.
    Idle,
    /// The browser is open; the user is signing in.
    Waiting,
    SignedIn { account: Option<String>, plan: Option<String> },
    /// The login window was closed before the sign-in finished.
    Cancelled,
    /// The tool's login ended with an error, or took too long.
    Failed { detail: String },
}

/// Called every second or so by the Brains page while a sign-in runs.
pub fn poll(tool: &'static str, exe: &Path, home: &Path) -> SignIn {
    poll_with(tool, exe, home, LOGIN_TIMEOUT)
}

pub fn poll_with(tool: &'static str, exe: &Path, home: &Path, timeout: Duration) -> SignIn {
    let mut p = PENDING.lock().unwrap();
    let Some(i) = p.iter().position(|(t, _)| *t == tool) else { return SignIn::Idle };
    let exited = p[i].1.child.try_wait().ok().flatten();
    let file = by_file(tool, home);
    let finish = |p: &mut Vec<(&'static str, Pending)>, kill: bool| {
        let (_, mut pending) = p.remove(i);
        if kill {
            kill_tree(&mut pending.child);
        }
    };
    match exited {
        Some(code) => {
            finish(&mut p, false);
            drop(p);
            let s = check(tool, exe, home);
            remember(tool, s.signed_in);
            if s.signed_in {
                SignIn::SignedIn { account: s.account, plan: s.plan }
            } else if code.success() || code.code().is_none() {
                SignIn::Cancelled
            } else {
                SignIn::Failed { detail: format!("exit code {}", code.code().unwrap_or(-1)) }
            }
        }
        // The Gemini tool stays open after signing in: its file says, and the
        // window Groovy opened is closed.
        None if file && status_args(tool).is_none() => {
            finish(&mut p, true);
            remember(tool, true);
            SignIn::SignedIn { account: gemini_account(home), plan: None }
        }
        None if p[i].1.started.elapsed() > timeout => {
            finish(&mut p, true);
            SignIn::Failed { detail: "timed out".into() }
        }
        None => SignIn::Waiting,
    }
}

/// Signs out with the tool's own command; the Gemini tool has none, so its
/// cached sign-in file is deleted (unread).
pub fn sign_out(tool: &'static str, exe: Option<&Path>, home: &Path) -> Result<(), String> {
    cancel_login(tool);
    clear_problem(tool);
    match (logout_args(tool), exe) {
        (Some(args), Some(exe)) => {
            run_quiet(exe, args, STATUS_TIMEOUT).ok_or_else(|| format!("{tool} didn't answer."))?;
        }
        (Some(_), None) => return Err(format!("{tool} is not installed.")),
        (None, _) => {
            let f = gemini_dir(home).join("oauth_creds.json");
            if f.is_file() {
                std::fs::remove_file(&f).map_err(|e| e.to_string())?;
            }
        }
    }
    remember(tool, false);
    Ok(())
}

fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        // An npm tool runs as cmd.exe → node: the whole tree goes.
        let mut c = Command::new("taskkill");
        c.args(["/PID", &child.id().to_string(), "/T", "/F"]);
        let _ = crate::platform::no_console(&mut c).output();
    }
    let _ = child.kill();
    let _ = child.wait();
}

// ── Install ──────────────────────────────────────────────────────────────────

/// One step of an install: a program and its arguments, never a shell line
/// built from anything but these constants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// "node" (Node.js, which the npm tools need) or "tool".
    pub kind: &'static str,
    pub program: &'static str,
    pub args: Vec<&'static str>,
}

impl Step {
    /// As shown to the user before they agree.
    pub fn shown(&self) -> String {
        let mut s = self.program.to_string();
        for a in &self.args {
            s.push(' ');
            if a.contains(' ') {
                s.push('"');
                s.push_str(a);
                s.push('"');
            } else {
                s.push_str(a);
            }
        }
        s
    }
}

/// What this PC has, for the install plan.
#[derive(Debug, Clone, Copy)]
pub struct Have {
    pub windows: bool,
    pub winget: bool,
    pub npm: bool,
    /// Node.js new enough for the npm tools (20 or later).
    pub node_ok: bool,
}

impl Have {
    pub fn here() -> Have {
        let node_ok = crate::skills::cli::node_version().as_deref().and_then(crate::skills::cli::parse_node_version).is_some_and(|v| v >= (20, 0));
        Have { windows: cfg!(windows), winget: cfg!(windows) && find("winget").is_some(), npm: find("npm").is_some(), node_ok }
    }
}

const WINGET: [&str; 4] = ["-e", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"];

/// The official install, per vendor's docs: Claude Code's winget package
/// (Anthropic.ClaudeCode) or its native installer; Codex and the Gemini tool
/// from npm (@openai/codex, @google/gemini-cli), with Node.js LTS from winget
/// first when it is missing or too old.
pub fn install_plan(tool: &str, have: Have) -> Result<Vec<Step>, String> {
    let winget = |id: &'static str, kind: &'static str| {
        let mut args = vec!["install", "--id", id];
        args.extend(WINGET);
        Step { kind, program: "winget", args }
    };
    match tool {
        "claude-code" if have.windows && have.winget => Ok(vec![winget("Anthropic.ClaudeCode", "tool")]),
        "claude-code" if have.windows => Ok(vec![Step { kind: "tool", program: "powershell", args: vec!["-NoProfile", "-Command", "irm https://claude.ai/install.ps1 | iex"] }]),
        "claude-code" => Ok(vec![Step { kind: "tool", program: "sh", args: vec!["-c", "curl -fsSL https://claude.ai/install.sh | bash"] }]),
        "codex" | "gemini-cli" => {
            let package = if tool == "codex" { "@openai/codex" } else { "@google/gemini-cli" };
            let mut steps = Vec::new();
            if !(have.npm && have.node_ok) {
                if !(have.windows && have.winget) {
                    return Err("node".into());
                }
                steps.push(winget("OpenJS.NodeJS.LTS", "node"));
            }
            steps.push(Step { kind: "tool", program: "npm", args: vec!["install", "-g", package] });
            Ok(steps)
        }
        _ => Err("Unknown brain".into()),
    }
}

/// Where an install stands, for the progress line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Install {
    pub running: bool,
    /// 1-based step now running (or the last one run), of `steps`.
    pub step: usize,
    pub steps: usize,
    /// "node" or "tool".
    pub kind: String,
    /// The installer's last line of output.
    pub line: String,
    pub done: bool,
    pub error: Option<String>,
}

static INSTALLS: Mutex<Vec<(&'static str, Install)>> = Mutex::new(Vec::new());

fn set_install(tool: &'static str, f: impl FnOnce(&mut Install)) {
    let mut v = INSTALLS.lock().unwrap();
    if let Some((_, i)) = v.iter_mut().find(|(t, _)| *t == tool) {
        f(i);
    } else {
        let mut i = Install::default();
        f(&mut i);
        v.push((tool, i));
    }
}

pub fn install_state(tool: &str) -> Install {
    INSTALLS.lock().unwrap().iter().find(|(t, _)| *t == tool).map(|(_, i)| i.clone()).unwrap_or_default()
}

/// Runs the plan on a thread of its own; `install_state` follows it.
/// `resolve` finds each step's program (tests pass fakes).
pub fn start_install(tool: &'static str, steps: Vec<Step>, resolve: fn(&str) -> Option<PathBuf>, verify: fn(&str) -> bool) -> Result<(), String> {
    if install_state(tool).running {
        return Ok(());
    }
    let n = steps.len();
    set_install(tool, |i| *i = Install { running: true, step: 0, steps: n, ..Install::default() });
    std::thread::spawn(move || {
        for (k, step) in steps.iter().enumerate() {
            set_install(tool, |i| {
                i.step = k + 1;
                i.kind = step.kind.into();
                i.line.clear();
            });
            if let Err(e) = run_step(tool, step, resolve) {
                set_install(tool, |i| {
                    i.running = false;
                    i.error = Some(e);
                });
                return;
            }
        }
        let found = verify(tool);
        set_install(tool, |i| {
            i.running = false;
            i.done = found;
            if !found {
                i.error = Some("installed, but not found yet: restart Groovy".into());
            }
        });
    });
    Ok(())
}

fn run_step(tool: &'static str, step: &Step, resolve: fn(&str) -> Option<PathBuf>) -> Result<(), String> {
    use std::io::Read;
    let exe = resolve(step.program).ok_or_else(|| format!("{} not found", step.program))?;
    let mut cmd = Command::new(exe);
    cmd.args(&step.args).env("PATH", child_path()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = crate::platform::no_console(&mut cmd).spawn().map_err(|e| format!("{} didn't start: {e}", step.program))?;
    crate::platform::contain(&child);
    let pipe = |mut r: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            let mut last = String::new();
            while let Ok(n) = r.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let text = String::from_utf8_lossy(&buf[..n]);
                if let Some(line) = last_line(&text) {
                    last = line.clone();
                    set_install(tool, |i| i.line = line);
                }
            }
            last
        })
    };
    let out = pipe(Box::new(child.stdout.take().ok_or("no output")?));
    let err = pipe(Box::new(child.stderr.take().ok_or("no output")?));
    let started = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if started.elapsed() > STEP_TIMEOUT {
            kill_tree(&mut child);
            return Err(format!("{} took too long", step.program));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let (o, e) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if status.success() {
        Ok(())
    } else {
        let why = if e.is_empty() { o } else { e };
        Err(if why.is_empty() { format!("{} failed (exit code {})", step.program, status.code().unwrap_or(-1)) } else { why })
    }
}

/// The last readable line of an installer's output: no colour codes, no
/// spinner, no progress bar of block characters.
pub fn last_line(text: &str) -> Option<String> {
    let mut clean = String::with_capacity(text.len());
    let mut esc = false;
    for c in text.chars() {
        if esc {
            if c.is_ascii_alphabetic() {
                esc = false;
            }
            continue;
        }
        if c == '\u{1b}' {
            esc = true;
            continue;
        }
        clean.push(c);
    }
    clean
        .split(['\n', '\r'])
        .map(|l| l.trim_matches(|c: char| c.is_whitespace() || "-\\|/█▒░▓".contains(c)).to_string())
        .filter(|l| l.chars().filter(|c| c.is_alphabetic()).count() >= 3)
        .last()
        .map(|l| l.chars().take(160).collect())
}

// ── Commands for the Brains page ─────────────────────────────────────────────

/// One subscription's card on the Brains page.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    id: &'static str,
    installed: bool,
    signed_in: bool,
    account: Option<String>,
    plan: Option<String>,
    with_key: bool,
    /// The official install command, to show and copy.
    install: Option<String>,
    problem: Option<Problem>,
    problem_detail: Option<String>,
    signing_in: bool,
    installing: bool,
}

fn account(tool: &'static str, home: &Path) -> Account {
    let exe = super::cli::path(tool);
    let status = exe.as_deref().map(|e| check(tool, e, home)).unwrap_or_default();
    if exe.is_some() {
        remember(tool, status.signed_in);
    }
    let plan = install_plan(tool, Have { windows: cfg!(windows), winget: cfg!(windows), npm: true, node_ok: true }).ok();
    let (problem, problem_detail) = problem(tool).map(|(p, d)| (Some(p), Some(d))).unwrap_or((None, None));
    Account {
        id: tool,
        installed: exe.is_some(),
        signed_in: exe.is_some() && status.signed_in,
        account: status.account,
        plan: status.plan,
        with_key: status.with_key,
        install: plan.and_then(|s| s.last().map(Step::shown)),
        problem,
        problem_detail,
        signing_in: signing_in(tool),
        installing: install_state(tool).running,
    }
}

/// The three subscriptions: installed, signed in (asked of each tool, one
/// after the other so only one tool process runs at a time), as whom.
#[tauri::command]
pub async fn brain_accounts() -> Vec<Account> {
    tauri::async_runtime::spawn_blocking(|| {
        let home = crate::platform::home_dir();
        SUBSCRIPTIONS.iter().map(|t| account(t, &home)).collect()
    })
    .await
    .unwrap_or_default()
}

fn tool_of(id: &str) -> Result<&'static str, String> {
    known(id).ok_or_else(|| "Unknown brain".to_string())
}

/// The steps an install would run, shown before the user agrees.
#[tauri::command]
pub async fn brain_install_plan(id: String) -> Result<Vec<String>, String> {
    let tool = tool_of(&id)?;
    tauri::async_runtime::spawn_blocking(move || install_plan(tool, Have::here()).map(|s| s.iter().map(Step::shown).collect()))
        .await
        .map_err(|e| e.to_string())?
}

/// The user agreed: runs the official install. Windows may ask for approval
/// (Node.js installs for every user).
#[tauri::command]
pub async fn brain_install(id: String) -> Result<(), String> {
    let tool = tool_of(&id)?;
    let steps = tauri::async_runtime::spawn_blocking(move || install_plan(tool, Have::here())).await.map_err(|e| e.to_string())??;
    crate::log::line(format!("installing {tool}: {}", steps.iter().map(Step::shown).collect::<Vec<_>>().join(" ; ")));
    start_install(tool, steps, find, |t| super::cli::path(t).is_some())
}

#[tauri::command]
pub fn brain_install_state(id: String) -> Result<Install, String> {
    Ok(install_state(tool_of(&id)?))
}

/// Opens the tool's own sign-in (it opens the browser itself).
#[tauri::command]
pub async fn brain_sign_in(id: String) -> Result<(), String> {
    let tool = tool_of(&id)?;
    let exe = super::cli::path(tool).ok_or_else(|| format!("{tool} is not installed."))?;
    start_login(tool, &exe)
}

/// Where the sign-in stands; the page asks about once a second while it runs.
#[tauri::command]
pub async fn brain_sign_in_state(id: String) -> Result<SignIn, String> {
    let tool = tool_of(&id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let home = crate::platform::home_dir();
        match super::cli::path(tool) {
            Some(exe) => poll(tool, &exe, &home),
            None => SignIn::Failed { detail: format!("{tool} is not installed.") },
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn brain_sign_in_cancel(id: String) -> Result<(), String> {
    cancel_login(tool_of(&id)?);
    Ok(())
}

#[tauri::command]
pub async fn brain_sign_out(id: String) -> Result<(), String> {
    let tool = tool_of(&id)?;
    tauri::async_runtime::spawn_blocking(move || sign_out(tool, super::cli::path(tool).as_deref(), &crate::platform::home_dir()))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// The sign-ins, installs and problems are kept per tool for the whole
    /// app: these tests take turns.
    static SERIAL: Mutex<()> = Mutex::new(());
    fn serial() -> std::sync::MutexGuard<'static, ()> {
        SERIAL.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A fake tool: a shell script in a folder of its own.
    fn fake(dir: &Path, name: &str, body: &str) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("groovy-signin-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn wait_for(tool: &'static str, exe: &Path, home: &Path) -> SignIn {
        for _ in 0..200 {
            match poll_with(tool, exe, home, Duration::from_secs(5)) {
                SignIn::Waiting => std::thread::sleep(Duration::from_millis(25)),
                other => return other,
            }
        }
        panic!("sign-in never finished");
    }

    #[test]
    fn claude_codes_status_says_who_and_which_plan() {
        let s = read_status("claude-code", true, r#"{"loggedIn":true,"authMethod":"claude.ai","email":"me@example.com","subscriptionType":"max"}"#);
        assert_eq!(s, Status { signed_in: true, account: Some("me@example.com".into()), plan: Some("Max".into()), with_key: false });
        let out = read_status("claude-code", false, r#"{"loggedIn":false,"authMethod":"none"}"#);
        assert!(!out.signed_in);
        assert!(read_status("claude-code", true, r#"{"loggedIn":true,"authMethod":"api_key"}"#).with_key, "a key is not the plan");
        // An older tool that prints no JSON: its exit code says.
        assert!(read_status("claude-code", true, "Logged in").signed_in);
    }

    #[test]
    fn codexs_status_is_its_exit_code_and_its_words() {
        let s = read_status("codex", true, "Logged in using ChatGPT\n");
        assert!(s.signed_in && s.plan.as_deref() == Some("ChatGPT") && !s.with_key);
        assert!(!read_status("codex", false, "Not logged in\n").signed_in);
        assert!(read_status("codex", true, "Logged in using an API key - sk-***abc").with_key);
        assert_eq!(read_status("codex", true, "Authenticated: Yes\nMethod: ChatGPT OAuth\nAccount: me@example.com").account.as_deref(), Some("me@example.com"));
    }

    #[test]
    fn the_status_command_is_asked_and_a_missing_one_falls_back_to_the_file() {
        let _turn = serial();
        let d = temp("status");
        let home = d.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let yes = fake(&d, "codex-in", "echo 'Logged in using ChatGPT'; exit 0");
        let no = fake(&d, "codex-out", "echo 'Not logged in'; exit 1");
        assert!(check("codex", &yes, &home).signed_in);
        assert!(!check("codex", &no, &home).signed_in);
        // A tool that can't start: the sign-in file decides.
        assert!(!check("codex", &d.join("missing"), &home).signed_in);
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        std::fs::write(home.join(".codex/auth.json"), "{}").unwrap();
        assert!(check("codex", &d.join("missing"), &home).signed_in);
        // Gemini: no status command, its file; the address from google_accounts.json.
        let g = fake(&d, "gemini", "exit 0");
        assert!(!check("gemini-cli", &g, &home).signed_in);
        std::fs::create_dir_all(home.join(".gemini")).unwrap();
        std::fs::write(home.join(".gemini/oauth_creds.json"), "secret").unwrap();
        std::fs::write(home.join(".gemini/google_accounts.json"), r#"{"active":"me@gmail.com","old":[]}"#).unwrap();
        let s = check("gemini-cli", &g, &home);
        assert!(s.signed_in && s.account.as_deref() == Some("me@gmail.com"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_login_that_succeeds_is_seen_live() {
        let _turn = serial();
        let d = temp("login-ok");
        let home = d.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let flag = d.join("signed");
        // The fake codex: `login` signs in after a moment; `login status` reports it.
        let body = format!(
            "if [ \"$1 $2\" = 'login status' ]; then if [ -f '{f}' ]; then echo 'Logged in using ChatGPT'; exit 0; else echo 'Not logged in'; exit 1; fi; fi\nif [ \"$1\" = login ]; then sleep 0.2; touch '{f}'; exit 0; fi",
            f = flag.display()
        );
        let exe = fake(&d, "codex", &body);
        start_login("codex", &exe).unwrap();
        assert!(signing_in("codex"));
        assert_eq!(poll_with("codex", &exe, &home, Duration::from_secs(5)), SignIn::Waiting);
        assert_eq!(wait_for("codex", &exe, &home), SignIn::SignedIn { account: None, plan: Some("ChatGPT".into()) });
        assert!(!signing_in("codex"));
        assert!(signed_in_now("codex", &home), "the brain is ready right after");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_closed_login_window_is_cancelled_and_a_failing_one_says_so() {
        let _turn = serial();
        let d = temp("login-fail");
        let home = d.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let cancelled = fake(&d, "claude", "if [ \"$1 $2\" = 'auth status' ]; then echo '{\"loggedIn\":false,\"authMethod\":\"none\"}'; exit 1; fi\nexit 0");
        start_login("claude-code", &cancelled).unwrap();
        assert_eq!(wait_for("claude-code", &cancelled, &home), SignIn::Cancelled);
        assert!(!signed_in_now("claude-code", &home));
        let failing = fake(&d, "claude2", "if [ \"$1 $2\" = 'auth status' ]; then exit 1; fi\nexit 3");
        start_login("claude-code", &failing).unwrap();
        assert_eq!(wait_for("claude-code", &failing, &home), SignIn::Failed { detail: "exit code 3".into() });
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_gemini_tool_is_closed_once_its_sign_in_file_appears() {
        let _turn = serial();
        let d = temp("login-gemini");
        let home = d.join("home");
        let creds = home.join(".gemini");
        std::fs::create_dir_all(&creds).unwrap();
        // Stays open like the real one, writing its file after "Sign in with Google".
        let exe = fake(&d, "gemini", &format!("sleep 0.2; echo x > '{}/oauth_creds.json'; sleep 30", creds.display()));
        start_login("gemini-cli", &exe).unwrap();
        let t = Instant::now();
        assert_eq!(wait_for("gemini-cli", &exe, &home), SignIn::SignedIn { account: None, plan: None });
        assert!(t.elapsed() < Duration::from_secs(5), "closed without waiting for the tool to leave");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_login_nobody_finishes_stops() {
        let _turn = serial();
        let d = temp("login-slow");
        let home = d.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let exe = fake(&d, "codex", "sleep 30");
        start_login("codex", &exe).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(poll_with("codex", &exe, &home, Duration::from_millis(10)), SignIn::Failed { detail: "timed out".into() });
        assert!(!signing_in("codex"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sign_out_uses_the_tools_own_command_or_deletes_geminis_file_unread() {
        let _turn = serial();
        let d = temp("logout");
        let home = d.join("home");
        let log = d.join("ran");
        let exe = fake(&d, "claude", &format!("echo \"$@\" > '{}'", log.display()));
        sign_out("claude-code", Some(&exe), &home).unwrap();
        assert_eq!(std::fs::read_to_string(&log).unwrap().trim(), "auth logout");
        assert!(!signed_in_now("claude-code", &home));
        std::fs::create_dir_all(home.join(".gemini")).unwrap();
        std::fs::write(home.join(".gemini/oauth_creds.json"), "secret").unwrap();
        sign_out("gemini-cli", None, &home).unwrap();
        assert!(!home.join(".gemini/oauth_creds.json").exists());
        assert!(sign_out("codex", None, &home).is_err(), "not installed");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn errors_from_using_a_plan_become_the_next_step() {
        let _turn = serial();
        assert_eq!(problem_of("codex: You've hit your usage limit. Try again in 3 hours."), Some(Problem::Limit));
        assert_eq!(problem_of("claude-code: Claude usage limit reached|1733000000"), Some(Problem::Limit));
        assert_eq!(problem_of("claude-code: Your organization does not have access to Claude Code"), Some(Problem::NoAccess));
        assert_eq!(problem_of("codex: Not logged in"), Some(Problem::SignedOut));
        assert_eq!(problem_of("claude-code: Invalid API key · Please run /login"), Some(Problem::SignedOut));
        assert_eq!(problem_of("gemini-cli took too long."), None);
        note_turn("gemini-cli", &Err("gemini-cli: Quota exceeded for quota metric".into()));
        assert_eq!(problem("gemini-cli").map(|p| p.0), Some(Problem::Limit));
        note_turn("gemini-cli", &Ok("hi".into()));
        assert_eq!(problem("gemini-cli"), None);
    }

    #[test]
    fn the_install_is_the_vendors_own() {
        let win = Have { windows: true, winget: true, npm: true, node_ok: true };
        let shown = |t: &str, h: Have| install_plan(t, h).map(|s| s.iter().map(Step::shown).collect::<Vec<_>>());
        assert_eq!(shown("claude-code", win).unwrap(), vec!["winget install --id Anthropic.ClaudeCode -e --accept-package-agreements --accept-source-agreements --disable-interactivity"]);
        assert_eq!(shown("claude-code", Have { winget: false, ..win }).unwrap(), vec!["powershell -NoProfile -Command \"irm https://claude.ai/install.ps1 | iex\""]);
        assert_eq!(shown("codex", win).unwrap(), vec!["npm install -g @openai/codex"]);
        // No Node.js (or too old): Node.js LTS from winget first.
        let no_node = Have { npm: false, node_ok: false, ..win };
        let steps = install_plan("gemini-cli", no_node).unwrap();
        assert_eq!(steps.iter().map(|s| s.kind).collect::<Vec<_>>(), vec!["node", "tool"]);
        assert_eq!(steps[1].shown(), "npm install -g @google/gemini-cli");
        assert!(steps[0].args.contains(&"OpenJS.NodeJS.LTS"));
        assert_eq!(install_plan("codex", Have { winget: false, ..no_node }), Err("node".into()), "no winget: the page sends the user to nodejs.org");
        assert_eq!(shown("claude-code", Have { windows: false, winget: false, npm: false, node_ok: false }).unwrap(), vec!["sh -c \"curl -fsSL https://claude.ai/install.sh | bash\""]);
    }

    fn fake_npm(name: &str) -> Option<PathBuf> {
        let d = std::env::temp_dir().join(format!("groovy-signin-bin-{}", std::process::id()));
        Some(match name {
            "npm" => fake(&d, "npm", "printf 'added 1 package in 2s\\033[0m\\n'; exit 0"),
            "winget" => fake(&d, "winget", "echo 'Installer failed: 0x80070005' >&2; exit 5"),
            _ => return None,
        })
    }

    fn wait_install(tool: &str) -> Install {
        for _ in 0..200 {
            let s = install_state(tool);
            if !s.running {
                return s;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        panic!("install never finished");
    }

    #[test]
    fn an_install_reports_progress_and_its_end() {
        let _turn = serial();
        let steps = install_plan("codex", Have { windows: true, winget: true, npm: true, node_ok: true }).unwrap();
        start_install("codex", steps, fake_npm, |_| true).unwrap();
        let s = wait_install("codex");
        assert!(s.done && s.error.is_none(), "{s:?}");
        assert_eq!((s.step, s.steps, s.line.as_str()), (1, 1, "added 1 package in 2s"));
        // A failing step stops there and says why, in the installer's words.
        let steps = install_plan("gemini-cli", Have { windows: true, winget: true, npm: false, node_ok: false }).unwrap();
        start_install("gemini-cli", steps, fake_npm, |_| true).unwrap();
        let s = wait_install("gemini-cli");
        assert!(!s.done);
        assert_eq!((s.step, s.kind.as_str()), (1, "node"));
        assert_eq!(s.error.as_deref(), Some("Installer failed: 0x80070005"));
        // Installed but not findable: says to restart.
        start_install("claude-code", vec![Step { kind: "tool", program: "npm", args: vec![] }], fake_npm, |_| false).unwrap();
        assert!(wait_install("claude-code").error.unwrap().contains("restart"));
    }

    #[test]
    fn the_installers_last_line_is_readable() {
        assert_eq!(last_line("\u{1b}[32m  ██████▒▒  45%\r\nSuccessfully installed\r\n").as_deref(), Some("Successfully installed"));
        assert_eq!(last_line("  -\\|/  "), None);
    }

    #[test]
    fn a_tool_installed_after_groovy_started_is_still_found() {
        let d = temp("extra");
        fake(&d, "codex", "exit 0");
        assert_eq!(find_in("codex", &[d.join("nope"), d.clone()]), Some(d.join("codex")));
        assert!(std::env::split_paths(&child_path()).any(|p| p == crate::platform::home_dir().join(".local").join("bin")));
        let _ = std::fs::remove_dir_all(&d);
    }
}
