//! New projects from a folder or a GitHub repository, and newer versions of the
//! installed CLIs. The page never sends a path or a command: folders come from
//! the system dialog and programs from a fixed list.

use crate::{App, View, files, store::Response};
use covalos_agents::{launch, provider::ProviderSpec};
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tauri::State;

#[derive(Default)]
pub struct Projects {
    picked: Mutex<Option<PathBuf>>,
    cancel: AtomicBool,
    busy: AtomicBool,
}

impl Projects {
    fn picked(&self) -> Response<PathBuf> {
        self.picked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or_else(|| "Elegí una carpeta.".into())
    }
}

/// Only one long operation at a time, released however it ends.
struct Busy<'a>(&'a AtomicBool);
impl<'a> Busy<'a> {
    fn take(flag: &'a AtomicBool) -> Response<Self> {
        if flag.swap(true, Ordering::AcqRel) {
            return Err("Hay otra operación en curso.".into());
        }
        Ok(Self(flag))
    }
}
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Absolute `PATH` entries only, so a file in the open project is never picked up.
fn on_path(name: &str) -> Option<PathBuf> {
    let names =
        if cfg!(windows) { vec![format!("{name}.exe"), format!("{name}.cmd")] } else { vec![name.into()] };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| names.iter().map(move |n| dir.join(n)))
        .find(|path| path.is_file())
}

fn drain(from: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut out = Vec::new();
        if let Some(mut from) = from {
            let mut chunk = [0; 8192];
            while let Ok(n @ 1..) = from.read(&mut chunk) {
                // Keep reading past the limit so the program never blocks.
                if out.len() < 1_000_000 {
                    out.extend_from_slice(&chunk[..n]);
                }
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    })
}

/// `gh` and the updaters start other programs, which must stop with them.
fn stop_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        use std::os::windows::process::CommandExt;
        let _ = Command::new(Path::new(&root).join(r"System32\taskkill.exe"))
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .status();
    }
    let _ = child.kill();
}

/// Runs an installed program without a console window and returns its output.
fn run(program: &Path, args: &[&str], limit: Duration, cancel: Option<&AtomicBool>) -> Response<String> {
    run_in(&std::env::temp_dir(), program, args, limit, cancel)
}
fn run_in(
    folder: &Path,
    program: &Path,
    args: &[&str],
    limit: Duration,
    cancel: Option<&AtomicBool>,
) -> Response<String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GH_PROMPT_DISABLED", "1")
        .env("GIT_TERMINAL_PROMPT", "0");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command.spawn().map_err(|e| format!("No pude iniciar el programa: {e}"))?;
    let out = drain(child.stdout.take());
    let err = drain(child.stderr.take());
    let from = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        let cancelled = cancel.is_some_and(|c| c.load(Ordering::Acquire));
        if cancelled || from.elapsed() > limit {
            stop_tree(&mut child);
            let _ = child.wait();
            return Err(if cancelled { "Cancelado." } else { "Tardó demasiado y lo detuve." }.into());
        }
        thread::sleep(Duration::from_millis(60));
    };
    let out = out.join().unwrap_or_default();
    let err = err.join().unwrap_or_default();
    if status.success() {
        return Ok(out);
    }
    let last = err.lines().rev().chain(out.lines().rev()).find(|l| !l.trim().is_empty());
    Err(last.unwrap_or("El programa terminó con un error.").trim().chars().take(300).collect())
}

fn gh(args: &[&str], limit: Duration, cancel: Option<&AtomicBool>) -> Response<String> {
    let program =
        on_path("gh").ok_or("Para usar GitHub instalá GitHub CLI (gh) y ejecutá «gh auth login».")?;
    run(&program, args, limit, cancel)
}

fn owner_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 39
        && !name.starts_with('-')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn repo_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && name.len() <= 100
        && !name.starts_with('-')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// A single new folder name that Windows also accepts.
fn folder_name(name: &str) -> bool {
    let reserved = ["con", "prn", "aux", "nul", "com1", "com2", "com3", "lpt1", "lpt2", "lpt3"];
    let stem = name.split('.').next().unwrap_or_default().to_ascii_lowercase();
    !matches!(name.trim(), "" | "." | "..")
        && name.len() <= 100
        && !name.ends_with(['.', ' '])
        && !name.starts_with('-')
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.chars().any(char::is_control)
        && !reserved.contains(&stem.as_str())
}

#[tauri::command]
pub async fn project_pick(
    state: State<'_, Projects>,
    window: tauri::WebviewWindow,
) -> Response<Option<String>> {
    let picked =
        rfd::AsyncFileDialog::new().set_title("Elegir carpeta").set_parent(&window).pick_folder().await;
    let Some(folder) = picked else { return Ok(None) };
    let root = files::root(folder.path())?;
    let shown = root.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    *state.picked.lock().unwrap_or_else(PoisonError::into_inner) = Some(root);
    Ok(Some(shown))
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Source {
    /// The folder chosen in the dialog, as it is.
    Folder,
    /// A clone inside the chosen folder.
    Github { owner: String, repo: String, folder: String },
}

fn clone_into(
    parent: &Path,
    owner: &str,
    repo: &str,
    folder: &str,
    cancel: &AtomicBool,
) -> Response<PathBuf> {
    if !owner_name(owner) || !repo_name(repo) {
        return Err("Ese repositorio no es válido.".into());
    }
    if !folder_name(folder) {
        return Err("Ese nombre de carpeta no es válido.".into());
    }
    let target = parent.join(folder);
    if target.symlink_metadata().is_ok() {
        return Err("Ya existe una carpeta con ese nombre.".into());
    }
    let destination = target.to_string_lossy().trim_start_matches(r"\\?\").to_string();
    gh(&["repo", "clone", &format!("{owner}/{repo}"), &destination], Duration::from_secs(900), Some(cancel))?;
    Ok(target)
}

#[tauri::command(async)]
pub fn project_create(
    app: State<'_, App>,
    state: State<'_, Projects>,
    source: Source,
    name: String,
) -> Response<View> {
    let _busy = Busy::take(&state.busy)?;
    state.cancel.store(false, Ordering::Release);
    let picked = state.picked()?;
    let root = match source {
        Source::Folder => picked,
        Source::Github { owner, repo, folder } => clone_into(&picked, &owner, &repo, &folder, &state.cancel)?,
    };
    let root = files::root(&root)?;
    let name = match name.trim() {
        "" => {
            root.file_name().map_or_else(|| root.display().to_string(), |n| n.to_string_lossy().into_owned())
        }
        typed => typed.chars().take(80).collect(),
    };
    let ws = app.store()?.open_workspace(&root.to_string_lossy(), &name)?;
    app.enter(ws)
}

#[tauri::command]
pub fn project_cancel(state: State<'_, Projects>) {
    state.cancel.store(true, Ordering::Release);
}

#[derive(Serialize)]
pub struct Accounts {
    login: String,
    orgs: Vec<String>,
}

#[tauri::command(async)]
pub fn github_accounts() -> Response<Accounts> {
    let limit = Duration::from_secs(30);
    let login = gh(&["api", "user", "--jq", ".login"], limit, None)?.trim().to_string();
    if !owner_name(&login) {
        return Err("GitHub no devolvió una cuenta. Ejecutá «gh auth login».".into());
    }
    // Without the organization scope the account itself still works.
    let orgs = gh(&["api", "user/orgs", "--jq", ".[].login"], limit, None).unwrap_or_default();
    Ok(Accounts {
        login,
        orgs: orgs.lines().map(str::trim).filter(|o| owner_name(o)).map(Into::into).collect(),
    })
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    updated_at: String,
}

#[tauri::command(async)]
pub fn github_repos(owner: String) -> Response<Vec<Repository>> {
    if !owner_name(&owner) {
        return Err("Esa cuenta no es válida.".into());
    }
    let json = gh(
        &["repo", "list", &owner, "--limit", "200", "--json", "name,description,updatedAt"],
        Duration::from_secs(45),
        None,
    )?;
    let mut list: Vec<Repository> =
        serde_json::from_str(&json).map_err(|_| "GitHub respondió algo que no entiendo.")?;
    list.retain(|r| repo_name(&r.name));
    list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(list)
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Pr,
    Issue,
}
impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::Pr => "pr",
            Self::Issue => "issue",
        }
    }
}
#[derive(Deserialize, Serialize)]
struct Author {
    #[serde(default)]
    login: String,
}
/// An open pull request or issue of the project.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    number: u64,
    title: String,
    url: String,
    updated_at: String,
    author: Option<Author>,
    #[serde(default)]
    is_draft: bool,
}
fn here(app: &App, epoch: u32, args: &[&str]) -> Response<String> {
    let (_, root) = app.at(epoch)?;
    let program =
        on_path("gh").ok_or("Para usar GitHub instalá GitHub CLI (gh) y ejecutá «gh auth login».")?;
    run_in(&root, &program, args, Duration::from_secs(30), None)
}
#[tauri::command(async)]
pub fn github_items(app: State<'_, App>, epoch: u32, kind: Kind) -> Response<Vec<Item>> {
    let fields = match kind {
        Kind::Pr => "number,title,url,updatedAt,author,isDraft",
        Kind::Issue => "number,title,url,updatedAt,author",
    };
    let json = here(&app, epoch, &[kind.key(), "list", "--limit", "50", "--json", fields])?;
    app.at(epoch)?;
    serde_json::from_str(&json).map_err(|_| "GitHub respondió algo que no entiendo.".into())
}
/// Shows it in the person's browser.
#[tauri::command(async)]
pub fn github_open(app: State<'_, App>, epoch: u32, kind: Kind, number: u64) -> Response<()> {
    here(&app, epoch, &[kind.key(), "view", &number.to_string(), "--web"]).map(|_| ())
}

/// Where projects keep their own mark, the most deliberate first.
const MARKS: &[&str] = &[
    "public/favicon.svg",
    "public/logo.svg",
    "public/icon.svg",
    "public/logo.png",
    "public/icon.png",
    "public/apple-touch-icon.png",
    "public/favicon.png",
    "public/favicon.ico",
    "src/app/icon.svg",
    "src/app/icon.png",
    "src/app/favicon.ico",
    "app/icon.svg",
    "app/icon.png",
    "app/favicon.ico",
    "static/favicon.svg",
    "static/favicon.png",
    "assets/images/icon.png",
    "assets/icon.png",
    "assets/logo.png",
    "src/assets/logo.svg",
    "src/assets/logo.png",
    "src-tauri/icons/128x128.png",
    "src-tauri/icons/32x32.png",
    "favicon.svg",
    "favicon.png",
    "favicon.ico",
    "logo.svg",
    "logo.png",
    "icon.png",
    "icon.svg",
];
fn mark(root: &Path) -> Option<String> {
    use base64::Engine;
    MARKS.iter().find_map(|name| {
        // The same guard as reading a file: a link never leads out of the project.
        let path = crate::files::resolve(root, name).ok()?;
        let size = path.metadata().ok().filter(std::fs::Metadata::is_file)?.len();
        if size == 0 || size > 300 * 1024 {
            return None;
        }
        let media = match path.extension()?.to_str()? {
            "svg" => "svg+xml",
            "ico" => "x-icon",
            _ => "png",
        };
        let data = base64::engine::general_purpose::STANDARD.encode(std::fs::read(&path).ok()?);
        Some(format!("data:image/{media};base64,{data}"))
    })
}
/// The image each known project uses for itself, by workspace.
#[tauri::command(async)]
pub fn project_marks(
    app: State<'_, App>,
    ids: Vec<String>,
) -> Response<std::collections::HashMap<String, String>> {
    let folders: Vec<_> = {
        let store = app.store()?;
        ids.into_iter().take(40).filter_map(|id| Some((store.workspace(&id).ok()?.path, id))).collect()
    };
    Ok(folders.into_iter().filter_map(|(path, id)| Some((id, mark(Path::new(&path))?))).collect())
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tool {
    ClaudeCode,
    Codex,
    Opencode,
}

impl Tool {
    const ALL: [Self; 3] = [Self::ClaudeCode, Self::Codex, Self::Opencode];
    fn spec(self) -> ProviderSpec {
        match self {
            Self::ClaudeCode => ProviderSpec::claude_code(),
            Self::Codex => ProviderSpec::codex(),
            Self::Opencode => ProviderSpec::opencode(),
        }
    }
    fn package(self) -> &'static str {
        match self {
            Self::ClaudeCode => "@anthropic-ai/claude-code",
            Self::Codex => "@openai/codex",
            Self::Opencode => "opencode-ai",
        }
    }
    /// Each CLI knows how it was installed.
    fn update(self) -> &'static str {
        match self {
            Self::ClaudeCode | Self::Codex => "update",
            Self::Opencode => "upgrade",
        }
    }
    fn version(self, program: &Path) -> Option<[u64; 3]> {
        version(&run(program, &["--version"], Duration::from_secs(20), None).ok()?)
    }
}

fn version(text: &str) -> Option<[u64; 3]> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.')).find_map(|word| {
        let mut parts = word.split('.').map(str::parse::<u64>);
        match (parts.next(), parts.next(), parts.next()) {
            (Some(Ok(a)), Some(Ok(b)), Some(Ok(c))) => Some([a, b, c]),
            _ => None,
        }
    })
}

fn dotted([a, b, c]: [u64; 3]) -> String {
    format!("{a}.{b}.{c}")
}

#[derive(Serialize)]
pub struct Update {
    tool: Tool,
    current: String,
    latest: String,
}

/// Asks the npm registry for published versions. It sends package names only.
#[tauri::command(async)]
pub fn cli_updates() -> Vec<Update> {
    let Some(npm) = on_path("npm") else { return Vec::new() };
    let found: Vec<_> = Tool::ALL
        .into_iter()
        .map(|tool| {
            let npm = npm.clone();
            thread::spawn(move || {
                let program = launch::discover(&tool.spec())?;
                let current = tool.version(&program)?;
                let latest =
                    run(&npm, &["view", tool.package(), "version"], Duration::from_secs(30), None).ok()?;
                let latest = version(&latest)?;
                (latest > current).then(|| Update { tool, current: dotted(current), latest: dotted(latest) })
            })
        })
        .collect();
    found.into_iter().filter_map(|t| t.join().ok().flatten()).collect()
}

/// Runs the CLI's own updater, only when nothing is using it.
#[tauri::command(async)]
pub fn cli_update(app: State<'_, App>, state: State<'_, Projects>, tool: Tool) -> Response<String> {
    let _busy = Busy::take(&state.busy)?;
    if !app.runs.lock().unwrap_or_else(PoisonError::into_inner).is_empty() {
        return Err("Esperá a que Luma termine antes de actualizar.".into());
    }
    let program = launch::discover(&tool.spec()).ok_or("Ese CLI ya no está instalado.")?;
    let before = tool.version(&program);
    state.cancel.store(false, Ordering::Release);
    run(&program, &[tool.update()], Duration::from_secs(600), Some(&state.cancel))?;
    let after = launch::discover(&tool.spec()).and_then(|p| tool.version(&p));
    match after {
        Some(now) if Some(now) != before => Ok(dotted(now)),
        _ => Err("El actualizador terminó sin cambiar la versión. Actualizalo desde su instalador.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_the_page_cannot_leave_the_chosen_folder() {
        for bad in ["", ".", "..", "a/b", r"a\b", "c:", "-x", "nul", "COM1.txt", "fin.", "fin "] {
            assert!(!folder_name(bad), "{bad:?}");
        }
        assert!(folder_name("mi proyecto") && folder_name(".github"));
        assert!(!repo_name("a b") && !repo_name("..") && !repo_name("--upload-pack=x"));
        assert!(repo_name("Aeros-Panel") && repo_name("h3.js"));
        assert!(!owner_name("-a") && !owner_name("a/b") && owner_name("EmberOS-Labs"));
    }

    #[test]
    fn a_project_shows_its_own_mark_from_its_folder() {
        let d = tempfile::tempdir().unwrap();
        let root = crate::files::root(d.path()).unwrap();
        assert!(mark(&root).is_none());
        std::fs::create_dir(root.join("public")).unwrap();
        std::fs::write(root.join("favicon.ico"), "x").unwrap();
        assert!(mark(&root).unwrap().starts_with("data:image/x-icon;base64,"));
        std::fs::write(root.join("public/favicon.svg"), "<svg/>").unwrap();
        assert!(mark(&root).unwrap().starts_with("data:image/svg+xml;base64,"));
    }

    #[test]
    fn versions_are_read_from_what_each_cli_prints() {
        assert_eq!(version("codex-cli 0.179.0"), Some([0, 179, 0]));
        assert_eq!(version("2.1.354 (Claude Code)"), Some([2, 1, 354]));
        assert_eq!(version("1.19.6\n"), Some([1, 19, 6]));
        assert_eq!(version("sin versión 2"), None);
        assert!(version("0.180.0") > version("0.179.9"));
    }

    #[cfg(windows)]
    #[test]
    fn a_cancelled_program_stops_with_what_it_started() {
        let cmd = Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\cmd.exe");
        let cancel = AtomicBool::new(true);
        let from = Instant::now();
        let error = run(&cmd, &["/c", "ping -n 30 127.0.0.1"], Duration::from_secs(60), Some(&cancel));
        assert_eq!(error.unwrap_err(), "Cancelado.");
        assert!(from.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn an_existing_folder_is_never_cloned_into() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("ya")).unwrap();
        let error = clone_into(dir.path(), "a", "b", "ya", &AtomicBool::new(false)).unwrap_err();
        assert!(error.contains("Ya existe"));
    }
}
