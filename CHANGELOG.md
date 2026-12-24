# Changelog

The [latest public release](https://github.com/DevModee/Covalos/releases/latest) lists the downloadable version. Desktop and the earlier IDE have separate builds. See [release tracks](docs/RELEASE.md).

## Desktop 1.3.1 (preview)

### Code and Chat

- Switch between the editor and a conversation while keeping the same files and terminal open. Focus mode hides the surrounding panels.
- Search files, imports and symbols locally. Explore the project graph or follow links from checks and a local web preview.
- Branch a conversation, quote selected code, attach files and choose how much context to keep. Review per-project usage and provider limits where available.

### Reviews and workspace tools

- See which chats are working, waiting for approval or asking a question. A pending action keeps the original project and task attached.
- Approve one action or decline it. Claude Code and Codex support interactive requests. OpenCode and terminal CLIs propose text for review by file.
- Replay recorded edits and restore a previous step when the file still matches. Unsaved changes block approvals for the affected file.
- Run project checks in a copy. Additional local profiles enable isolated worktrees and Arena, with separate progress, cancellation and results for two agents.
- Manage bundled extensions, import local themes and guides, and optionally control Spotify for Windows from the sidebar.

## Earlier IDE

The following entries track the original application at the repository root. Builds before 0.8.4 are described in Git history.

## [0.9.0] - 2026-12-22 (local build)

### Added

- Task details show token usage and cost when reported by the provider.
- Agent Hub now keeps the task list, conversation, approvals and a live Git working tree together. Open a changed file or follow saved edits in the native editor with the same conversation docked. Shared folders include changes from other tools and people.
- Drag files through nested Explorer folders and undo a move without overwriting an existing file.

### Changed

- Pick a provider and a sign-in method directly from an empty conversation. Luma uses the mobile app's six expressions in a minimal 3D style. Close the dock to make room for code and reopen it from Agents.
- Rebalanced the file strip with symmetric spacing, aligned controls, clearer active labels and ellipses for long file names.

## [0.8.16] - 2026-12-22

### Changed

- A stepped C with Luma's eyes, updated icons and eight refreshed themes. ASCII Flow, animated Luma and High Contrast remain available.
- Distinct dock and code surfaces, translucent overlays and focus borders separate overlapping windows. The title bar puts the project first. Find the build number under About.
- Work Hub prepares worktrees only for the matching project. Review now shows the change summary, patch and conflicts separately from test status.
- VDE chat actions address the selected conversation. Unsupported model and terminal automation now report errors.

### Fixed

- The phone receives a failure when Luma cannot dispatch an order.
- Formatting skips stale edits. Typing no longer copies the full prefix into character arrays for word detection.

## [0.8.15] - 2026-12-15

### Added

- Morning Work Hub inside Agent Hub (`Ctrl+Shift+M`, top bar button and command palette) with daily briefing metrics, tool status tiles, ecosystem app detection, Aeros skill previews and quick lateral dispatch.
- VDE control plane (`covalos ctl`, `covalos mcp` and `--automation` IPC), isolated lateral Git worktrees with conflict-free merge previews and 48 KB ACP conversation handoff.
- Expanded syntax highlighting powered by `two-face` alongside Luau grammar support.
- Animated Discord Rich Presence with ASCII Luma, Dither Signal and Minimal styles plus a live preview card in Settings -> Integrations.

### Changed

- Improved provider discovery, runtime connection handling and OpenRouter preset configuration.
- Refined Clean Mode floating windows, shell chrome and Spanish localization coverage.

### Removed

- Library Studio and the `--library` component catalog CLI.

### Fixed

- Suppressed Windows console window flashes when running lateral worktree Git commands, ACP adapters and detached ecosystem apps.
- Fixed the `--automation` shutdown deadlock, WebView2 origin approval timing, MCP `null` params handling, ACP handoff turn ordering and OpenRouter probe/fork validation.
- Moved Work Hub filesystem and tool scans off the UI render thread, fixed `_brain` newest-first note ordering and kept dispatch slugs within the 64-byte identifier limit.

## [0.8.14] - 2026-11-28

### Added

- Terminal settings let you choose the current folder, full path, or shell default for new PowerShell sessions on Windows.
- An optional ASCII Luma watches terminal activity, animates while work is running and rests when idle.

### Changed

- The terminal panel opens and closes smoothly while the shell starts in the background.
- Connectors opens inside Agent Hub and keeps its sidebar in place.
- Provider names, sign-in states and actions are easier to distinguish. Account paths and runtime details are available under Technical details.
- The project picker shows project icons when available, and the title bar uses a compact version number.

## [0.8.13] - 2026-11-28

### Added

- Connectors brings MCP servers, skills and local Claude Code plugins into one panel shared with Agent Hub. A Roblox Studio preset is available on Windows and macOS.
- Connector cards show artwork from their source when available, including GitHub repository previews. Transparent logos keep their contrast in light and dark themes.
- A separate desktop window can show Agent Hub or project documentation alongside the editor. Save an agent response, edit or export it as Markdown and choose when agents see it as project context.

### Fixed

- The Windows installer detects a running editor, including older copies outside the installation folder, and lets you close it before replacing files.
- The Windows updater waits for the editor to exit and opens the installed copy after a successful update.
- The Windows editor and its installed shortcuts share a taskbar identity.

## [0.8.11] - 2026-11-28

### Added

- An update button in the title bar shows when a newer release is available and when it is ready to install.
- Smooth movement for the text cursor, including mouse navigation, and optional gradual blinking.
- Configurable shortcuts to open, move and switch between floating editors and terminals.

### Changed

- Provider profiles reopen with their last verified models while a fresh sign-in check runs in the background.
- The main work area uses continuous chrome and a thin editor frame, with Source Sans 3 for reading and headings in the updated themes.
- Prose and forms in Agent Hub use clearer headings, shorter fields and muted placeholders. The chat composer uses less space, and its permission controls have animated icon buttons with tooltips.
- The terminal has a dedicated panel with a vertical toolbar for shells, ports, problems and logs.
- The top project picker can show the project's icon, and the Explorer header shows its own controls.

### Removed

- Guided Mode and Student Mode.

### Fixed

- Editor text stays inside the editor above the terminal.
- Luma opens without a flickering outer highlight, and panel resize handles are less visually prominent.

## [0.8.10] - 2026-11-26

### Added

- "Close project" action in the workspace menu to return to the home screen cleanly.

### Changed

- Retired Gemini CLI in favor of Antigravity as the Google provider.
- Redesigned the Terminal panel with softer padding and borderless pill tabs.
- Gave Guided Mode more room for code and notes by removing its title bar.
- Added padded text field styling across Settings and Student Mode, and turned the version label into a quiet badge.

### Fixed

- Student Mode now waits for and picks up already authenticated AI accounts (Claude Code, Codex, Antigravity).

## [0.8.9] - 2026-11-26

### Added

- Student Mode: lessons for Python (seven days), TypeScript and SQL with a tutor that never
  writes the solution, a three-step hint ladder, a smaller bridge exercise after two scores
  under 70, and a short review of earlier topics when a session starts.
- Run & Grade runs real tests on the student's code and scores it from 0 to 100
  (correctness, autonomy, clarity). Branch names, commit messages, project layout and
  English names are checked too, and those checks can be turned off.
- Student progress (streak, lessons, review queue) is saved locally first and synced to the
  COVALOS account when signed in. Exercise code and chat are never uploaded.
- Guided, Agents and Student share one switcher in the top bar (Ctrl+Shift+G, H, L).
- Automatic updates: COVALOS checks GitHub Releases at startup, downloads the installer for
  this system, verifies its SHA-256 and restarts into the new version on Windows.
- Optional "Keep running in the tray" setting, so closing the window keeps the phone bridge
  connected.

### Changed

- Busy indicators use a dot-matrix loader instead of the generic spinner.
- OLED Dark is true black with a cobalt dither at the top.
- COVALOS account settings were redesigned and use the hosted endpoint by default.
- The Guided Mode header, line notes and typo feedback were redesigned.
- Completions show kinds and signatures; ghost text appears before closing brackets.

### Fixed

- Agent chat labels showed double-encoded separators.
- Ctrl+X reached the editor instead of the terminal.
- Closing a terminal tab switched away from the active terminal.
- Realtime join replies without `join_ref` were rejected.

## [0.8.8] - 2026-11-25

### Added

- Release builds for macOS (Apple silicon and Intel, `.dmg`) and Linux x86_64 (`.AppImage`
  and `.deb`) next to the Windows installer, produced by `.github/workflows/release.yml`.
  These builds are new and less tested than Windows.
- CI workflow running `cargo fmt`, Clippy and the test suite on Windows, macOS and Linux.

### Changed

- The Luma Notch shares the top bar fill and joins it with concave corners, so it reads as
  part of the window chrome instead of a floating card.
- The Luma mascot faces the cursor and changes expression with the agent state.
- The bottom gap that appeared on maximized windows next to the Windows taskbar is gone.
- Guided Mode launcher copy describes what Learn and Code only do.

### Fixed

- Learn hover labelled every call as an "imported function" in any file that contained the
  word `import`. It now checks import, `use`, `from` and `require` lines for the identifier.
- The Spanish translation table had duplicated entries; a test now rejects repeated keys.

## [0.8.7]

### Added

- Guided Learning Studio: a launcher that takes a prompt, a repository or a course link and
  builds a step-by-step plan.
- Two Guided styles: **Learn** (short explanation per line, call flow on hover,
  "Explain another way", XP and streak) and **Code only** (the lines to type, without
  explanation cards).
- Learn hover: hovering a code block in the editor highlights it and lists what it calls.

### Changed

- Luma takes its colours from the active theme.

## [0.8.5]

### Added

- `Ctrl+P` also searches Settings (English and Spanish labels and keywords).
- Guided Mode reconciles its steps with the files on disk, so work written by an agent or by
  hand marks steps as done.
- Save prompt when closing files with unsaved changes.

### Changed

- Luma Notch layout and terminal panel polish.

## [0.8.4]

### Added

- Nocturne colour theme and syntax palette.
- Luma Notch at the top of the window, with Home and Chat tabs.
- Guided Mode can open in its own window, for a second monitor.
- Code minimap with an `Alt` peek.
- Short splash on launch.
