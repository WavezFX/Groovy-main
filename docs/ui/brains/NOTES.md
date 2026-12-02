# Brains → Subscriptions: sign in with your own plan (2 Dec 2026)

`before.png`: a tool that isn't installed (Claude Code) after pressing **Sign in**: the official install command, shown before anything runs, with **Install and sign in**. `after.png`: signed in as an account (Claude, with the plan), a plan at its usage limit (Codex), a sign-in in progress (Gemini). Rendered headless with fake answers from Rust.

## How it works (`windows/src-tauri/src/brains/signin.rs`, `windows/src/settings/signin.ts`)
- **Every card has Sign in.** The Claude, Gemini and OpenAI key cards (Cloud tab) also have Sign in, which opens the Subscriptions tab.
- **Missing tool:** Sign in first shows the vendor's own install command; it runs only after **Install and sign in**, hidden, with a progress line (step n of m, the installer's last line), then the sign-in starts by itself. Windows may show its own approval prompt (Node.js installs for every user).
- **Sign in** starts the tool's own login, which opens the browser itself. Groovy asks about once a second, only while the card is on screen, and shows "Signed in as …" when the tool says who. Closing the login window shows "cancelled"; an error shows the exit code; after 10 minutes the attempt stops.
- **Signed in:** "Uses your Claude plan's usage" (or the ChatGPT or Google one), a **Use for Groovy** switch (`assistant.plansOff`), and **Sign out** (asks "Sign out?" first).
- **Signing in is the consent.** The old rule, where a plan was used only if "subscription" was picked in the first-run setup, is gone. A signed-in plan joins the Auto order, just before a key for the same brain, unless its switch is off.
- **Problems from using a plan** show on its card with the next step: usage limit reached (Groovy moves to the next brain), plan without access (check the plan or use a key), signed out by the tool (press Sign in).
- **Old PATH:** a tool installed after Groovy started is still found (`%USERPROFILE%\.local\bin`, `%LOCALAPPDATA%\Microsoft\WinGet\Links`, `%APPDATA%\npm`, `%ProgramFiles%\nodejs`), and those folders go on the tool's PATH, so an npm tool finds `node`.
- **Memory:** nothing at idle. One short status process per installed tool runs when the Subscriptions tab opens, one after another. While a sign-in runs, the page polls a file check; the tool's status command runs only after the login window closes.

## Commands (checked against the vendors' docs, 2 Dec 2026)
| | Claude Code | Codex | Gemini CLI |
|---|---|---|---|
| Install (Windows) | `winget install --id Anthropic.ClaudeCode` (no winget: `irm https://claude.ai/install.ps1 \| iex`) | `npm install -g @openai/codex` | `npm install -g @google/gemini-cli` |
| Node.js | not needed (native binary) | winget `OpenJS.NodeJS.LTS` first if missing | same (needs 20+) |
| Sign in | `claude auth login` | `codex login` (`--device-auth` exists, not used) | none: run `gemini`, choose "Sign in with Google"; Groovy closes it when the sign-in file appears |
| Status | `claude auth status` (JSON: loggedIn, authMethod, email, subscriptionType; exit 0/1) | `codex login status` (exit 0 "Logged in using ChatGPT" / 1 "Not logged in") | no command: `~/.gemini/oauth_creds.json` exists (never read); address from `~/.gemini/google_accounts.json` "active" |
| Sign out | `claude auth logout` | `codex logout` | no command: the sign-in file is deleted, unread |
| One answer | `claude -p --output-format text --max-turns 1` (stdin) | `codex exec --skip-git-repo-check -s read-only -` | `gemini` with the prompt on stdin (not a TTY: headless) |
Sources: code.claude.com/docs/en/cli-reference, /authentication, /setup; the Codex CLI login docs (mintlify mirror of openai/codex) and simplified.guide's `codex login status` page; geminicli.com/docs (authentication, headless, cli-reference). Two official pages could not be opened in this session (learn.chatgpt.com/docs/auth, github.com/openai/codex README), so the Codex rows are from mirrors.
- Codex can keep its sign-in in Windows Credential Manager instead of `auth.json` (`cli_auth_credentials_store`). That is why Groovy now asks `codex login status` and no longer looks only for the file, which was one reason Codex showed "not signed in".
- Claude Code on Windows keeps `%USERPROFILE%\.claude\.credentials.json` (`CLAUDE_CONFIG_DIR` moves it). Both are checked.
- The Gemini tool has `--approval-mode plan` (read-only) and `-o text|json|stream-json`. Groovy's one-answer call is unchanged (stdin, headless), because older versions don't have `plan`. Possible follow-up: pass `--approval-mode plan` once the owner's version supports it.

## What Groovy never does (vendor terms)
No web login of its own, no scraping, no password, and no reuse of the tools' OAuth tokens: tokens are never opened, copied, logged or sent. Only each vendor's own tool and its own flow are used.
- **Official third-party OAuth:** Anthropic's long-lived `claude setup-token` exists, but it is for CI and scripts and is used through Claude Code, so it isn't used here. Google has a documented OAuth flow for the Gemini API (ai.google.dev/gemini-api/docs/oauth); it needs a Google Cloud project and consent screen of Groovy's own, and its usage comes from the API, not the user's Gemini plan, so it isn't built. No OpenAI flow for using a ChatGPT plan in third-party apps was found.
