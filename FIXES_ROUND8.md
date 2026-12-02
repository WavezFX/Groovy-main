# Fixes round 8: Discord v2 and creative apps

Branch `groovy-ai-apps-discord` (from `groovy-ai-phase2`). `docs/GROOVY_SPEC.md` still wins. Commit each item separately with "Round 8, item N: …" as the subject, and tick it in `WORK_QUEUE.md` in the same commit.

Rules that carry over: RAM first (nothing new runs at idle; watching only while a tile is on screen), no innerHTML, every new string in all ten languages, no user-token automation for Discord, nothing faked: what an app can't do is said plainly.

## Item 1: Discord v2, the connection and the voice commands (Rust)
- **Clearer failures** (`discord.rs` `fail_of`, `close_fail`): a wrong client ID (close 4000, error 4007) says so and points at the Developer Portal; a revoked token (close 4003) asks to Connect again; "you said no" in Discord's approval window; a channel that's gone (4005); a join that timed out (5001); rate limited (close 4002). New status `bad-client-id`.
- **"Switch to <voice channel>"** over RPC: `GET_CHANNELS` of the current server first (an exact name wins at once), then `GET_GUILDS` (at most 30 servers); the name matched exact → starts with → contains, emoji and dashes ignored; then `SELECT_VOICE_CHANNEL` with `force: true`. Phrases need "Discord", "voice channel" or "channel" so "switch to Outlook" stays a window switch.
- **"Who's speaking?"** answers only who is talking now (a fresh connection listens 1.5 s first); "who's in the call?" still lists everyone.
- **"Read my Discord messages"** reads the kept notifications (who, channel, server) and marks them read.
- **"Reply to <name>"** (with "on Discord", or when a kept notification is from that name) opens that conversation through the quick switcher, as before; the user presses Enter.
- Notifications: 20 kept in memory (was 5), each read into who / server or group / channel, with an unread count.
- The tile's quick hop: while the connection is open, the server's other voice channels (`nearby`, one `GET_CHANNELS` per channel change).
- New commands: `discord_seen`, `discord_join`, `discord_check`. Brain tool names `discord_speaking`, `discord_join`, `discord_read`.
- Tests: failure codes, notification titles, channel matching, the speaking sentence, the fake pipe now answers `GET_CHANNELS`, the phrase table in `pc.rs`.

## Item 2: Discord v2, the tile and a guided setup
- **Tile:** the unread count on the compact face; grown: current channel, people with the speaking ring, Mute / Deafen / Leave / Open Discord, the quick hop chips, and messages grouped by server, group and direct messages, each with Reply. Opening it marks them read.
- **Settings → Accounts → Discord:** four numbered steps with a live tick each (Discord app open, your app's client ID, approved, voice control answers), the next thing to do in one sentence, and "Check again". The check runs every 3 s only while the page is visible and stops when everything works (or after 2 minutes).

## Item 3: Creative apps, detection, projects and exports (Rust)
- `creative.rs`: one app-definition list (built in: FilmCraft, EffectCraft, PhotoCraft, LightCraft, VectorCraft, DesignCraft, PdfCraft, Blender, DaVinci Resolve, CapCut, OBS Studio), plus the owner's own `creative-apps.json` in Groovy's data folder, same fields.
- Detection: Start-menu shortcuts, then known install folders (one `*` allowed in a folder name), then PATH.
- Recent projects: Windows' Recent list (by project extension), an app's own recent-files list where documented (Blender), and the project folders (depth 3, capped).
- Exports: the newest files with the export extensions in the export folders (14 days); one that grew since the last look, or changed in the last 15 s, is "being written".
- Nothing runs at idle: a scan happens only when the tile asks (on screen) or a command runs; the last sizes are kept in memory.
- Voice/chat with no AI: "open FilmCraft", "open my last EffectCraft project", "open my last project", "where's my last export", "is my render done?".
- Opening a project: the file's own association first; else the app with the file as an argument only where the app documents it (Blender); else the app is opened and the file shown in Explorer, and Groovy says so.

## Item 4: Creative apps, the tile, Settings, the plan doc
- Tile `creative` (one of a kind): compact "Rendering intro.mp4…" or the last export; grown: the apps (open), recent projects (open), exports (being written / done, Show in folder).
- Settings → My island offers it; Settings → General → Creative apps lists what was found and what each app allows, with "Edit the app list".
- `docs/plans/CREATIVE_APPS.md`: what each app allows (CLI, args, associations, project folders, URL schemes, plugins, local APIs), what Groovy uses, what isn't reliable.

## Item 5: Translations and checks
- Every new string in all ten languages; `groovy-test all` green; Windows build with `[build]`; idle unchanged (nothing runs until a tile is shown).

## Not verified here (needs the owner's PC)
- Discord's `GET_GUILDS` / `GET_CHANNELS` under the owner's own (unapproved) app: they need the `rpc` scope Groovy already asks for; if Discord refuses them, "switch to" says Discord refused, and the rest works.
- ArtCraft's install folders and executable names beyond what their READMEs state (EffectCraft: `%LOCALAPPDATA%\Programs\ArtCraft\EffectCraft`; FilmCraft: `filmcraft.exe`), and whether the MSI registers `.fcproj` / `.ecproj` file associations.
