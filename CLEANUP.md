# Repository clean-up (9 Dec 2026, branch groovy-ai-cleanup)

### Docs
- `FIXES_ROUND1.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND2.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND3.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND3B.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND3C.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND3E.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND3F.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND3G.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND3H.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND3I.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND3K.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND3L.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND3M.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND4.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND4C.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND5.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND6.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND7.md`: every item ticked in WORK_QUEUE.md (in git history)
- `FIXES_ROUND8.md`: every item ticked in WORK_QUEUE.md (in git history)
- `docs/prompts/NEXT_OPUS.md`, `docs/prompts/NEXT_SONNET_4.md`: session prompts for finished rounds
- `docs/plans/DISCORD.md`, `docs/plans/MESSAGING.md`: plans for rounds 6 and 7, both done
- `docs/design/island-round3/built/*.png` (7 files, 2.6 MB): 16 Oct renders, nothing current links them
- STATUS.md: finished sections condensed into a History table with commit refs (703 to 420 lines); WORK_QUEUE.md: done rounds one line each with commits (252 to 98 lines)
- TS (knip with the four HTML entries): 4 dead exports removed (`FROST_HAZE`, `easeOutCubic`, `accountPill` and its two strings, `lookPending` and its write-only flag); knip found no unused file or dependency
- CSS: 8 rules whose classes nothing builds (`.audit-row` x3, `.home-music-ctl`, `.hub-i-face`, `.hub-i-swatch` x2, `.hub-i-gap`, `.hub-w-rule*` x3), the unused `hub-unfold` keyframes and `--cyan/--indigo/--pink` colours
- i18n: 214 of the Mac catalog's 419 strings (`src/i18n/strings.json`) that no Windows code, test or script names, in all ten languages; `extra.json` was already exact (its test fails on an unused key)
- Rust/Tauri: 3 registered commands no window's capability allows (refused at run time): `quit_app`, `music_playlist_rename` (with `rename_playlist`), `studio_remove_workspace`; 19 Bridge wrappers nothing calls (`quit`, `musicPlaylistRename`, the 17 `studio*` ones the Studio window bypasses with its own `invoke`) and their 5 types. cargo machete: no unused crate; every other `allow(dead_code)` is per-platform or test-only and stays
