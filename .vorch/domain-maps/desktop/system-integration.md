# Desktop system integration

Use this when changing `src/system.rs`, GUI startup or OS integration. Packaging and installation procedures belong to `development.md`.

## Paths and embedded resources

`app_dir` resolves the executable's folder. Both executables live there with `data/` and `skill/vwatch/`. `VWATCH_HOME` overrides the data folder, not the executable or exported Skill folder. `data_path` resolves without creating directories so help/usage can remain read-only; `data_dir` creates the folder. The database is `vwatch.db` inside that selected data folder.

`SKILL_FILES` embeds the operating Skill and its CLI, card and portfolio guides with `include_str!`. `export_skill` writes only content that differs. GUI startup and the console `status` command export the matching embedded version next to the executable. Changes to embedded wording belong to `agent-interface.md`; update source files rather than treating an exported copy as canonical.

The system unit contract exports to an explicit scratch path through the same private writer: every embedded file must match exactly, unchanged files retain their modification time, stale content is repaired and unrelated installation notes are retained. Its data-folder override probe does not export beside the real executable or call Windows settings.

The settings response supplies the exported Skill path and a vBot install command with `--scope own`. Preserve the actual scope when updating an installed operating Skill: an agent-private installation must not become global/shared without the owner's explicit request. An external vBot caller needs the intended agent's scope as documented in `README.md`.

`system::io_message` formats platform failures from English Rust error kinds and retains numeric OS codes; console and collector callers do not expose localized Windows Display messages.

## Window lifecycle

A database-open failure shows a native error dialog with the selected database path and service recovery message before exiting, independently of page readiness.

`src/bin/vwatch-ui.rs` selects the Windows GUI subsystem and calls `app::run`. The native window is visible as soon as it is created, with a background matching the Windows app theme and the page. The service opens on a blocking worker alongside WebView startup; commands await that shared result off the UI thread. Skill export follows service initialization without gating page reads. The WebView uses the selected data folder's `webview/` cache. The page shows its loading state with controls inert until the first successful render; failed reads remain visible and retry automatically. Window visibility never depends on a page callback or timer. The single-instance plugin focuses the existing window before opening another database or exporting the Skill.

## Windows integration

The app uses the owner's `11-thought` artwork from the v-family icon set, cut out of its tile and placed on vBot's tile at vBot's mark size so the family's taskbar icons match. `icons/icon.ico` contains the Windows sizes (16 through 256 pixels); Tauri embeds it in the executable resources and uses it for the default window/taskbar icon. `build.rs` explicitly tracks that file so icon-only edits rebuild cached Windows resources. `icons/icon.png` is the 256-pixel PNG used by the README and social-preview source. The embedded frontend keeps its multi-size favicon and the transparent 128-pixel header mark `mark.png` in `ui/icons/`; beside it the header shows vBot's wordmark (spaced Geist capitals in `--brand-copper`, led by a `--brand-steel` initial). Geist Sans ships as a variable font in `ui/fonts/` with its license. The installer explicitly points the Start menu shortcut at the GUI executable's icon. Replace these assets together when changing app identity.

`set_autostart` updates the current user's vWatch Run entry and targets `vWatch-UI.exe`. `set_agent_access` changes only the app-folder entry in the user's PATH. Its normalization avoids duplicate entries and its `REG_EXPAND_SZ` write preserves environment placeholders; an environment-change broadcast lets other applications notice the update. These capabilities are owner choices in the settings, excluded from routine agent operations.

`open_external` handles HTTP(S) URLs or filesystem targets. It expands `%VARIABLE%` and normalizes slashes on Windows. Existing files are selected in Explorer; it does not run a file or a handbook command. Keep opening a location separate from executing a suggested task.

## References

- Editing exported Skill instructions or install-command guidance -> `agent-interface/agent-facing-text.md`
- Building/installing the executables and preserving owner settings -> `development.md`
