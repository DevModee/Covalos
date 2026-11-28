<p align="center">
  <img src="assets/brand/covalos-app-256.png" alt="COVALOS" width="96" height="96" />
</p>

<h1 align="center">COVALOS</h1>

<p align="center">
  A native Rust editor for working with coding agents through your own CLI accounts.
</p>

<p align="center">
  <img alt="Rust Edition 2024" src="https://img.shields.io/badge/Rust-Edition_2024-8B5CF6?style=flat-square&logo=rust&logoColor=white" />
  <img alt="eframe/egui + OpenGL" src="https://img.shields.io/badge/UI-eframe_%2F_egui_+_OpenGL-6366F1?style=flat-square" />
  <img alt="Beta 0.8.13" src="https://img.shields.io/badge/Release-Beta_0.8.13-110F17?style=flat-square&labelColor=231F2E" />
</p>

## Overview

COVALOS is a single Rust binary drawn with `eframe`/`egui` on OpenGL. There is no bundled
browser runtime, and background shaders stop when the window loses focus.

COVALOS includes file editing, search, terminal, Git and LSP. **Luma** takes an order,
rates its difficulty and staffs it with one agent or a team using your installed CLIs.
Writes, commands and installs stop for your approval.

The project is in beta. Windows is the primary platform. macOS and Linux builds are produced
by the release workflow since 0.8.8 and get less testing; see the platform table in
[`docs/RELEASE.md`](docs/RELEASE.md).

## What Covalos is for

Covalos brings the editor, terminal, Git and agent sessions into the same workspace.
Developers who already use tools such as Claude Code or Codex can switch between
provider accounts, open a Git worktree for an agent session, and review its changes
alongside their own work. The editor keeps its project documentation and conversation
history local.

You can evaluate the beta using the [public release history](https://github.com/DevModee/Covalos/releases),
the [changelog](CHANGELOG.md), and the [build and test instructions](CONTRIBUTING.md).

## Screenshots

![Covalos 0.8.8 in the Nocturne theme with a Rust file, the Explorer, the minimap and the agent panel](assets/screenshots/editor-nocturne.png)

![Luma with an approval request and a team working on an order](assets/screenshots/luma-notch.png)

![Ctrl+P matching a project file, a Settings section and a command](assets/screenshots/command-search.png)

| Floating editors | Library Studio |
| :---: | :---: |
| ![Editor tabs detached into floating windows](assets/screenshots/clean-code-floating.png) | ![Library Studio catalog](assets/screenshots/library-studio.png) |

The editor, Luma and command search captures come from `capture_site_screens` in `src/editor/visual_tests.rs`, which renders the real application over a fixture project (agent sessions are fixtures; no CLI is called). To regenerate them on Windows:

```powershell
$env:COVALOS_SITE_DIR = "$PWD\artifacts\site-captures"
$env:COVALOS_SITE_ROOT = "E:\Projects\orbit-ledger"   # any folder that does not exist yet; it shows in agent cards
cargo test --bin covalos -- --ignored --exact editor::visual_tests::capture_site_screens
```

## Install

Download the build for your system from the
[latest release](https://github.com/DevModee/Covalos/releases/latest):

| System | File |
| --- | --- |
| Windows 10/11 x64 | `Covalos-Windows-x64-Setup.exe` (per-user install, no admin rights) |
| macOS, Apple silicon | `Covalos-macOS-arm64.dmg` |
| macOS, Intel | `Covalos-macOS-x64.dmg` |
| Linux x86_64 | `Covalos-Linux-x86_64.AppImage` or `Covalos-Linux-amd64.deb` |

Every file has a `.sha256` checksum next to it. Builds are not code-signed yet, so Windows
SmartScreen and macOS Gatekeeper ask for confirmation on first launch (on macOS, right-click
the app and choose Open).

To build from source, see [`CONTRIBUTING.md`](CONTRIBUTING.md).

## Features

### Interface

- Continuous workbench chrome with a thin border around the editor. Themes include
  charcoal Obsidian, plum Nocturne and warm Daylight for bright rooms.
- Optional animated GLSL backgrounds (Dither Field, Dither Bloom, ASCII Flow). They pause when
  the window is unfocused or Reduce Motion is on.
- English and Spanish interface. Font size, density and UI scale are configurable.

### Luma

Luma lives in the Notch at the top of the window.

- **Home** tab: Luma, recent workspace actions and shortcuts to search and Agents.
- **Chat** tab: the order box, Luma's log of what it launched, the team checklist with live
  status, and approval requests (Allow / Deny).
- **Effort ceiling** (Low, Medium, High): Luma rates each order from its wording and never
  staffs it above the ceiling you set. The ceiling decides the model, the reasoning effort
  and whether one agent or a planned team does the work.
- Agents run through the official CLIs: Claude Code, Codex, Gemini CLI, plus Antigravity and
  OpenCode. COVALOS does not proxy your account; it starts the CLI you installed and signed
  in to.
- When a task fails, Luma shows the CLI's actual error instead of a generic message.

### Agents and Agent Hub

- Agent panel with model and effort selection (`/model`, `/effort`), conversations grouped
  by project, pin, archive and delete.
- Optional git worktree per session. Unchanged worktrees are removed when the session closes.
- Scoped approvals through the `--agent-hook` bridge: allow once, for the session, or deny.
- Local agent rules (`agent-rules.md`) and workspace notes.
- Agent Hub: provider accounts, live sessions with their approvals, and the autonomous
  engine.

### Connectors and project documentation

- Import MCP configurations from JSON and enable servers for agent sessions with editing
  permissions. A Roblox Studio preset is available on Windows and macOS.
- Find and preview skills, import `SKILL.md` from public GitHub repositories, and load
  local Claude Code plugins.
- Open Agent Hub, connectors, and documentation in a separate desktop window. Save
  agent responses as project references, export them to Markdown, or include a reference
  in subsequent agent prompts.

### Editor

- Explorer with live filter, project switcher, tabs, breadcrumbs, resizable panels and session
  restore (workspace, tabs, active file, agent session).
- UTF-8 files up to 1 MiB with BOM and line-ending preservation, and external change
  detection before overwrite.
- `Ctrl+P` searches files, commands and Settings options (English and Spanish labels) from one
  box.
- Find in file (`Ctrl+F`, `F3`/`Shift+F3`) and `.gitignore`-aware workspace search
  (`Ctrl+Shift+F`).
- LSP client (diagnostics, completion) on top of `syntect` highlighting.
- Code minimap on the right edge with click and drag scrubbing. When it is off, hold `Alt` to
  peek.
- Integrated terminal: ConPTY on Windows, a Unix PTY with `$SHELL` elsewhere. Dev server URLs
  in the output are detected.
- Git: status, stage, commit, history, inline diffs, and a GitHub PR/issue tab using `gh`.
- Floating editors: any tab can be detached into a floating window that shares the same
  buffer, dirty state and save path.

### Library Studio

- Local component catalog synced with ETags from 10 registries, plus link-only sources.
- Respects source licenses: permissive sources are cached, non-redistributable ones keep only
  metadata, commercial ones are link-only.
- Shows the exact commands and affected files before installing, backs up touched files and
  supports rollback. Also available as a JSON CLI (`--library`) for scripts and agents.

### Account and sync (optional)

Signing in to a COVALOS account enables Cloud Config Sync: theme, fonts, density, pinned
chats, `agent-rules.md` and skills follow you between computers. Workspace paths, recent
folders, notes, open tabs, provider accounts and API keys never leave the machine, and text
that looks like a secret is dropped before upload. The editor works fully without an account.

## Privacy

- Files, prompts and agent output stay on your machine. Agents talk to their providers
  through the CLIs you installed, under your own accounts.
- API keys go to the Windows Credential Manager. On macOS and Linux they are kept in memory
  only until Keychain / Secret Service support lands.
- Discord Rich Presence is off by default; when on, it never sends paths, file names or
  prompts.

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+P` | Search files, commands and settings |
| `Ctrl+O` / `Ctrl+Shift+O` | Open folder / open file |
| `Ctrl+N` / `Ctrl+S` / `Ctrl+W` | New file / save / close tab |
| `Ctrl+F` / `Ctrl+Shift+F` | Find in file / search workspace |
| `Ctrl+B` | Toggle Explorer |
| `` Ctrl+` `` | Toggle terminal |
| `Ctrl+Shift+A` | Toggle agent panel |
| `Ctrl+Shift+L` | Library Studio (configurable) |
| `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| `Alt` (hold) | Peek the minimap |
| `Alt+Left` / `Alt+Right` | Back / forward |
| `Esc` | Close the topmost overlay |

On macOS use `Cmd` instead of `Ctrl`.

## Configuration

| Path / variable | Purpose |
| --- | --- |
| `%LOCALAPPDATA%\Covalos` | Profile directory on Windows (`~/Library/Application Support/Covalos` on macOS, `~/.config/covalos` on Linux) |
| `COVALOS_CONFIG_DIR` | Overrides the profile directory (`AEROS_CONFIG_DIR` is still read) |
| `COVALOS_CODEX_BIN`, `COVALOS_CLAUDE_BIN`, `COVALOS_GEMINI_BIN`, `COVALOS_AGY_BIN` | Absolute paths to the agent CLIs |

## Roadmap

- Code signing and notarization for Windows and macOS.
- Ports manager, credential store and web preview on macOS and Linux.
- DAP debugging, formatting and go-to-definition through LSP.
- Final brand mark.

## Documentation

- [`CONTRIBUTING.md`](CONTRIBUTING.md): building, testing, branches, commits and pull requests.
- [`CHANGELOG.md`](CHANGELOG.md): changes per release.
- [`docs/RELEASE.md`](docs/RELEASE.md): versioning, the release workflow and platform status.
- [`docs/WINDOWS_INSTALLER.md`](docs/WINDOWS_INSTALLER.md): installer build, verification and signing.
- [`docs/DESIGN_SYSTEM.md`](docs/DESIGN_SYSTEM.md): design tokens and shaders.
- [`docs/CLOUD_ACCOUNT.md`](docs/CLOUD_ACCOUNT.md): account server setup.

## Third-party assets

- Fonts: Geist, Source Sans 3 and IBM Plex Mono (SIL OFL), in `assets/fonts/`.
- UI icons: Lucide 0.460.0 (ISC), in `assets/icons/ui/`.
- File icons: Material Icon Theme 5.40.0 (MIT), in `assets/icons/material/`.
- Provider marks: see [`assets/brands/PROVENANCE.md`](assets/brands/PROVENANCE.md).
- COVALOS mark: see [`assets/brand/PROVENANCE.md`](assets/brand/PROVENANCE.md), generated by
  [`tools/generate_brand_assets.py`](tools/generate_brand_assets.py).

Release builds bundle the license notices of every Rust dependency (`THIRD_PARTY_NOTICES.txt`).

## Related open-source projects

DevModee also maintains these independently licensed MIT projects.

- [egui-dither-bg](https://github.com/DevModee/egui-dither-bg) provides a GPU-rendered
  ordered-dither background for egui applications.
- [mercadopago-mcp](https://github.com/DevModee/mercadopago-mcp) provides MCP tools
  for working with Mercado Pago and defaults to read-only access.
- [Aeros-Panel](https://github.com/DevModee/Aeros-Panel) is a lightweight control
  panel for self-hosting services on Linux.

## License

The Covalos source code is publicly viewable. It is currently published without a
project-wide open-source license. See [`CONTRIBUTING.md`](CONTRIBUTING.md) for how to
contribute and the notices above for third-party assets and dependencies.
