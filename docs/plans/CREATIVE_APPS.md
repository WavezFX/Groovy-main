# Creative apps on Groovy (round 8, `FIXES_ROUND8.md` items 3-4)

**Goal:** the lightest useful link to the owner's creative apps: know which are installed, show recent projects and exports (being written, or done), and answer "open FilmCraft", "open my last EffectCraft project", "where's my last export?", "is my render done?". Driving an app's own automation (editing, rendering for the owner) is the Studio edition's job (`editions/studio/`), not this round.

## What each app allows (checked 2 Dec 2026)

Sources: each app's README in github.com/storytold (FilmCraft, EffectCraft), the Homebrew `filmcraft-cli` formula, and the earlier notes in `editions/studio/STUDIO_RESEARCH.md`. **"Not stated" means the README doesn't say; Groovy doesn't guess there.**

| App | Install (Windows) | Command line / automation | Project files | Exports | URL scheme / file association |
|---|---|---|---|---|---|
| **FilmCraft** (Premiere alternative; MIT or Apache-2.0) | MSI (x64, arm64, x86) or portable zip; app `filmcraft.exe`; install folder not stated (logs in `%APPDATA%\FilmCraft\Logs`) | `filmcraft-cli commands` (lists engine commands), `filmcraft-cli mcp` (headless MCP server); the app takes `--control <port>` for a JSON-lines control server. No documented argument to open a project. | `.fcproj` (auto-save and crash recovery documented in the repo's `docs/project-files.md`; folder not stated) | not stated (the user picks where) | not stated |
| **EffectCraft** (After Effects alternative; MIT or Apache-2.0) | MSI, per user by default: `%LOCALAPPDATA%\Programs\ArtCraft\EffectCraft`; all users: `C:\Program Files\ArtCraft\EffectCraft`; exe name not stated (assumed `effectcraft.exe`) | `effectcraft-cli mcp` (stdio, headless; `--bridge <port>` to the running app), `render --comp Main --out main.mp4`, `set`, `exec`; the app takes `--control <port>` | `.ecproj` (folder not stated) | wherever `--out` / the user says | not stated |
| PhotoCraft, LightCraft, VectorCraft, DesignCraft, PdfCraft (and the newer FigCraft, WordCraft, SoundCraft, DeckCraft, CADCraft, GridCraft, TextureCraft) | assumed the same ArtCraft MSI layout | early; not checked app by app | not documented | — | — |
| **Blender** | `C:\Program Files\Blender Foundation\Blender <version>\blender.exe` | `blender.exe <file.blend>` opens a file; `-b` renders headless | `.blend`; its own recent list: `%APPDATA%\Blender Foundation\Blender\<version>\config\recent-files.txt` | render output default `/tmp/` (on Windows `C:\tmp\`) | `.blend` is associated by the installer |
| **DaVinci Resolve** | `C:\Program Files\Blackmagic Design\DaVinci Resolve\Resolve.exe` | a scripting API (Python/Lua) for Studio and recent free versions, from inside Resolve | projects live in Resolve's **database**, not as files (`.drp` only when exported) | wherever the Deliver page says | — |
| **CapCut** (desktop) | `%LOCALAPPDATA%\CapCut\Apps\CapCut.exe` | none | drafts are folders only CapCut opens | the user's choice (Videos assumed) | — |
| **OBS Studio** | `C:\Program Files\obs-studio\bin\64bit\obs64.exe` | `--startrecording`, `--scene`; obs-websocket (local API, built in since OBS 28) | scene collections, not projects | recordings: Videos by default (`.mkv` / `.mp4`) | — |

## What Groovy does with that (round 8)

- **One app-definition list** (`windows/src-tauri/src/creative_apps.json`), plus the owner's own `creative-apps.json` in Groovy's data folder (`%LOCALAPPDATA%\Groovy`; Settings → General → Creative apps → **Edit the app list** makes it with an example). Same fields; an entry with the same id replaces the built-in one:
  `id`, `name`, `exe` (file names), `dirs` (install folders; `%VAR%`, one `*` in a folder name), `projects` / `exports` (extensions), `projectDirs`, `exportDirs`, `recentList` (a text file with one path per line), `openWithArg` (the app opens a file given as its argument), `allows` (one line shown in Settings).
- **Detection:** a Start-menu shortcut with the app's name, else its executable in one of `dirs`.
- **Recent projects:** the app's own recent list (Blender), Windows' Recent folder (shortcuts named `*.fcproj.lnk` and so on: projects opened through Explorer or a file dialog), and the project folders (3 levels, at most 4000 entries each).
- **Exports:** the newest files with the export extensions in the export folders, from the last 14 days. One that changed in the last 15 s, or grew since the last look, is **being written** (a render or a recording in progress). A folder several installed apps share (Videos) isn't credited to one app.
- **Opening a project:** a Recent-folder shortcut or a file type Windows knows opens like a double-click; else the app with the file as its argument only where documented (Blender); else Groovy opens the app, shows the file in Explorer and **says that the app has no documented way to open a project from outside**.
- **Voice and chat, no AI** (`creative::parse`, before the PC commands): "open FilmCraft", "open my last EffectCraft project", "open my last project (in FilmCraft)", "where's my last (FilmCraft) export / render / recording", "is my render done?".
- **Island tile** "Creative apps" (Settings → My island): compact shows "Rendering intro.mp4…" or the last export; grown shows the apps (one click opens), recent projects (Open) and exports (Show in folder).
- **Memory and CPU:** nothing runs at idle and nothing watches folders in the background. The compact tile looks at most every 20 s while it is drawn; the grown tile every 3 s while open and the window visible; Settings once when the page opens. The island can only open or show paths the last look listed.

## What isn't reliable (said, not faked)

- **ArtCraft paths:** only EffectCraft's install folder and FilmCraft's `filmcraft.exe` are documented. Other apps' folders and exe names follow the same pattern and may be wrong: an owner who has them installed elsewhere adds the folder in the app list (or the Start-menu shortcut is found anyway).
- **ArtCraft project folders and file associations:** not documented. If the MSI doesn't associate `.fcproj` / `.ecproj`, "open my last project" opens the app and shows the file instead.
- **Which app wrote an export** can't be known from a shared folder; Groovy shows it without an app name.
- **Render progress** isn't a percentage: Groovy only knows a file is still growing. A render that writes to a temp file and renames at the end shows only when done.
- **DaVinci Resolve and CapCut projects** can't be listed or opened from outside.

## Later (Studio edition, not this round)

- FilmCraft / EffectCraft through their MCP servers (`filmcraft-cli mcp`, `effectcraft-cli mcp`): real edits and renders, with Groovy confining the folders (headless FilmCraft can read and write anywhere).
- OBS through obs-websocket: start/stop recording by voice and a real recording state.
- Blender headless renders (`blender -b file.blend -a`) with real frame progress.
