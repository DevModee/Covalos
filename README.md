<p align="center">
  <img src="assets/brand/covalos-desktop.png" alt="" width="76" height="76" />
</p>

<h1 align="center">Covalos Desktop</h1>

<p align="center">A code editor with a built-in terminal, project search and optional coding agents.</p>
<p align="center">
  <a href="https://www.covalos.com/">Website</a> ·
  <a href="https://github.com/DevModee/Covalos/releases/latest">Latest public release</a> ·
  <a href="CHANGELOG.md">Changes</a> ·
  <a href="CONTRIBUTING.md">Build and test</a>
</p>

**Desktop 1.3.1 is a preview.** This page shows the new editor in [`desktop/`](desktop/). The [published beta](https://github.com/DevModee/Covalos/releases/latest) is the earlier IDE. Check the version on the release page before downloading.

![Code view with refund.ts open, a project tree and a collapsible conversation alongside the editor](assets/screenshots/desktop/code.png)

## Start with the code

Open a folder, jump to a file with `Ctrl+P` and run your tests in the terminal. Press `Ctrl+Shift+Enter` to focus on the file. Editing, search, project maps and manual checks work without Luma or a provider account.

When you want help, select a line and press `Ctrl+L` to quote it. Switch between **Code** and **Chat** with `Ctrl+E`. Your file, conversation and terminal stay open.

## Follow one change

In the sample project below, a refund ignores the quantity on each order line. The screenshots use a simulated agent and sample data. Desktop follows your system language: English or Spanish. `covalos://` links from the [Marketplace](https://www.covalos.com/marketplace) open the matching item, and nothing installs until you click.

1. **Ask about the calculation.** Keep the file next to the conversation. The sidebar separates running tasks from requests that need an answer.

   ![Chat shows the refund question, the proposed calculation and the corresponding TypeScript file](assets/screenshots/desktop/chat.png)

2. **Review an action.** Choose `Approve` in the permissions menu. Check the project, task and command before you allow it once. You can reject it without switching away from your draft.

   ![A command for another task waits for one-time approval over an open draft](assets/screenshots/desktop/approval.png)

3. **Replay the edit.** Step through the recorded changes to see exactly where `price` became `price * quantity`. Restore an earlier step if the file still matches. A command can have effects outside file history.

   ![Replay highlights the change in refund.ts with its previous line and the corrected total](assets/screenshots/desktop/replay.png)

## Choose what an agent can do

| Connector | What happens in approval mode |
| --- | --- |
| Claude Code and Codex | Review requested edits and commands. Answer interactive questions in the same turn when the CLI supports them. |
| OpenCode and a terminal CLI | Review proposed text one file at a time. Covalos validates the original fragment before applying it. Direct edits are disabled. |

You can also choose read-only mode. The separate editing mode is available for Claude Code and Codex. Unsaved changes block approval for the affected file. Switching projects or stopping the turn cancels outstanding permissions.

Covalos stores project history locally. Your chosen CLI can send prompts, file excerpts and attachments to its provider under your account. Use trusted executables and review commands before running them.

## Explore the project

![Local project graph showing groups of related files, a search field and a guided tour](assets/screenshots/desktop/map.png)

- **Project map** builds a graph from imports and symbols on your machine. Search for a file or narrow the map to one task.
- **Checks and preview** group diagnostics, project commands and links to source lines. Inspect a locally running page alongside the code.
- **Context and usage** show estimates separately from reported usage. Branch a conversation, summarize it or start another task. Available quotas and budgets depend on the CLI.
- **Workspace tools** start with verification in Core. Other local profiles enable worktrees and Arena, which compares two proposals with progress and cancellation.
- **Marketplace** includes plugins, skills and themes. Import local themes and guides after reviewing their contents. The optional Spotify control works with Spotify for Windows.

## Useful shortcuts

| Keys | Action |
| --- | --- |
| `Ctrl+Shift+F` | Search the project |
| `Ctrl+Shift+O` / `F12` | Find a symbol / go to definition |
| `Ctrl+J` | Show or hide Luma in Code |
| `Ctrl+Shift+D` | Branch the conversation |
| `Ctrl+Shift+G` | Open the project map |
| `Ctrl+Shift+M` | Open Problems |
| `Ctrl+Shift+B` | Preview a local page |

See [Desktop setup](desktop/README.md), the [permissions guide](desktop/integration/1.3.1.md), [extension examples](desktop/integration/marketplace/README.md) and [release notes by platform](docs/RELEASE.md).

## Source and credits

Desktop uses Tauri 2, Rust, React, CodeMirror and SQLite. The earlier native IDE remains at the repository root. Its build instructions and release workflow are separate from Desktop.

The interface uses Geist, JetBrains Mono, Lucide and [Material file icons](desktop/public/files/LICENSE). Provider marks belong to their owners. See [brand credits](assets/brands/PROVENANCE.md) and the notices included with each build.

The source is publicly viewable without a project-wide open-source license. See [Contributing](CONTRIBUTING.md) before submitting changes.
