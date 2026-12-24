# Covalos builds and releases

## Choose the right source

| Track | Source | Distribution |
| --- | --- | --- |
| Desktop 1.3.1 | `desktop/package.json`, `desktop/src-tauri/Cargo.toml` and `desktop/src-tauri/tauri.conf.json` | Preview packages built locally |
| Earlier IDE 0.9.0 | Root `Cargo.toml` and `src/brand.rs` | Local build of the earlier IDE |
| Public beta | [Latest GitHub release](https://github.com/DevModee/Covalos/releases/latest) | Use the version and assets on that page |

The existing tag workflow builds the root IDE. A Desktop version bump alone cannot publish a Desktop release. Check the source directory, executable identity and contents of each package before changing any public download links.

## Desktop 1.3.1

Follow the [Desktop guide](../desktop/README.md) to build the frontend before Cargo. Production uses `--release --locked --features hosted-production`. QA uses a separate data directory and test hooks. Keep QA binaries out of distribution packages.

| Target | Package | Requirements |
| --- | --- | --- |
| Windows x64 | NSIS installer, per user | Windows 10 or later, WebView2 Runtime. Installs alongside the earlier IDE. |
| macOS Apple silicon | arm64 disk image | macOS 11 or later. Check signing and notarization separately. |
| macOS Intel | x64 disk image | macOS 11 or later. Check signing and notarization separately. |
| Linux x86_64 | AppImage | Built on Ubuntu 22.04 with GTK 3 and WebKitGTK 4.1. The file needs execute permission. |
| Debian / Ubuntu amd64 | `.deb` | Install through the system package manager to resolve the dependencies listed in the package. |

Each local artifact has its version in the filename and a sibling `.sha256` file. Compare its SHA-256 digest before installation. A matching digest verifies file integrity. Publisher identity requires a trusted signature.

Before making a release public, confirm the package opens on the target system, including WebView initialization, keyboard input, project selection and the terminal. Check the application identity, signing status, third-party notices and uninstall behavior. Verify the published asset names and their checksums before advertising a new version.

## Earlier IDE 0.9.0

The remainder of this page documents the root application and its existing release automation.

### Follow a task in the editor

Open **Agent Hub** with Ctrl+Shift+H, select a task and choose **Follow in editor**. Covalos checks the selected session’s Git working tree in the background and opens recently saved text files beside its conversation. Use **Pause** or edit a document to take over. Unsaved edits are preserved if a tool writes to the same file.

A shared folder includes writes from every tool. Use a separate worktree to isolate a task. The inspector lists up to 50 changed paths from a scan of up to 500 entries. It shows saved changes, not private model activity or individual keystrokes.

### Versioning

The root application uses two version fields.

| Name | Where | Current | Rule |
| --- | --- | --- | --- |
| **Display version** | `brand::RELEASE`, About window, git tag, release notes | **Beta 0.9.0** | What people see. `Alpha 0.x.y` while the product is in alpha; bump `y` for fixes, `x` for new capabilities. Then `Beta`, then `1.0.0`. |
| **Internal build** | `Cargo.toml` `version`, Windows file version (`build.rs`), installer, About dialog | **0.9.0** | Only ever increases. Installers and update checks compare this number, so it is never reset to match the public name. Bump it with every published build. |

About shows both numbers as `Beta 0.9.0 · build 0.9.0`. A test in `src/brand.rs` fails when `brand::RELEASE` does not end with the Cargo version, so bump both together.

Tags are `v<Cargo version>`, for example `v0.8.8`. Pushing a tag runs `.github/workflows/release.yml`, which:

1. checks that the tag matches `Cargo.toml`;
2. builds the Windows installer (`tools/build-windows-installer.ps1`, GNU toolchain, Inno Setup), the macOS disk images (Apple silicon and Intel) and the Linux AppImage and `.deb`;
3. publishes them, each with a `.sha256`, to the GitHub release for the tag, with notes taken from the matching section of `CHANGELOG.md`.

Asset names do not contain the version (`Covalos-Windows-x64-Setup.exe`, `Covalos-macOS-arm64.dmg`, `Covalos-macOS-x64.dmg`, `Covalos-Linux-x86_64.AppImage`, `Covalos-Linux-amd64.deb`), so `releases/latest/download/<name>` always points at the newest build. The release is marked as latest; a prerelease would not be. The workflow can be re-run for an existing tag from the Actions tab (`workflow_dispatch`, input `tag`), which replaces the assets.

Release checklist: bump `Cargo.toml` and `brand::RELEASE`, add a `CHANGELOG.md` section, run `cargo test`, commit, then `git tag v<version>` and `git push origin v<version>`.

### Building

Release builds go to a target directory outside the repository (a running `covalos.exe` locks its own folder):

```powershell
cargo build --release --target-dir E:\workspace\covalos-integration-build
```

Executables and installers are never committed. `target/` and build folders stay outside git.

### Platforms

| Area | Windows | Linux / macOS (built by the release workflow since 0.8.8, less tested) |
| --- | --- | --- |
| Window, editor, agents | eframe/glow | same code |
| Terminal | ConPTY through `portable-pty` | Unix PTY through `portable-pty`, `$SHELL` |
| Web preview | WebView2 (`wry`, Windows-only dependency) | "Open in the browser" only, until a WebKitGTK/WKWebView build is set up |
| Ports manager | `GetExtendedTcpTable` + Toolhelp | returns no ports yet (`#[cfg(not(windows))]` stubs) |
| Credential store | Windows Credential Manager | memory only (API keys are not kept between runs) until Keychain / Secret Service support exists |
| Process cleanup | Job objects + `taskkill /T` | process groups + `kill -KILL -pgid` |
| App icon and file version | `build.rs` resource | not embedded |

The earlier IDE still needs native testing of the PTY and preview on both systems.

### Third-party licenses

Dependencies keep their own licenses. A published build must ship their notices (for example generated with `cargo about` or `cargo-license`) next to the executable or in the installer. The installer build collects license files and generates third-party notices.
