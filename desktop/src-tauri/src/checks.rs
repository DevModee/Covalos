//! What is wrong with the project: missing dependencies and conflicts without running anything, and
//! types, lint, tests and build by running the project's own tools when the person asks for it.
use crate::{App, changes, files, store::Response, terminal::Group, web};
use covalos_engine::process::own_group;
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::HashSet,
    ffi::OsString,
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, LazyLock, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const WALL: Duration = Duration::from_secs(15 * 60);
const MAX_OUTPUT: usize = 4 * 1024 * 1024;
const MAX_TAIL: usize = 12_000;
const MAX_ISSUES: usize = 300;
const MAX_MESSAGE: usize = 400;
const MAX_FOLDERS: usize = 12;

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Issue {
    pub kind: &'static str,
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub warning: bool,
    pub message: String,
}

/// The page only knows the id. The command is found again here, never received.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Check {
    pub id: String,
    pub kind: &'static str,
    pub folder: String,
    pub command: String,
    #[serde(skip)]
    argv: Vec<String>,
}

#[derive(Serialize, Debug)]
pub struct Overview {
    pub checks: Vec<Check>,
    pub issues: Vec<Issue>,
}

#[derive(Serialize, Debug)]
pub struct Report {
    pub ok: bool,
    pub stopped: bool,
    pub millis: u64,
    pub issues: Vec<Issue>,
    pub truncated: bool,
    /// The end of what the tool printed, for what has no location.
    pub output: String,
}

/// One at a time: two builds at once only make both slower.
#[derive(Default)]
pub struct Checks(Mutex<Option<Arc<AtomicBool>>>);
impl Checks {
    fn start(&self) -> Response<Arc<AtomicBool>> {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if slot.is_some() {
            return Err("Ya hay una comprobación en curso.".into());
        }
        Ok(slot.insert(Arc::default()).clone())
    }
    pub fn stop(&self) {
        if let Some(flag) = &*self.0.lock().unwrap_or_else(PoisonError::into_inner) {
            flag.store(true, Ordering::Relaxed);
        }
    }
    fn finish(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// The project folder and the ones right below it, where a manifest may live.
fn folders(root: &Path) -> Vec<String> {
    let mut found = vec![String::new()];
    let mut below: Vec<String> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.') && !files::noisy(name))
        .filter(|name| {
            ["package.json", "Cargo.toml", "pyproject.toml", "go.mod"]
                .iter()
                .any(|m| root.join(name).join(m).is_file())
        })
        .collect();
    below.sort();
    found.extend(below.into_iter().take(MAX_FOLDERS));
    found
}

fn text(path: &Path) -> Option<String> {
    let small = fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() < 1024 * 1024);
    small.then(|| fs::read_to_string(path).ok()).flatten()
}

fn package(at: &Path) -> Option<(String, Value)> {
    let source = text(&at.join("package.json"))?;
    let json = serde_json::from_str(source.trim_start_matches('\u{feff}')).ok()?;
    Some((source, json))
}

/// The package manager of the nearest lock file. A folder may use the one of the project.
fn manager(root: &Path, at: &Path) -> &'static str {
    for dir in [at, root] {
        for (lock, name) in [
            ("bun.lock", "bun"),
            ("bun.lockb", "bun"),
            ("pnpm-lock.yaml", "pnpm"),
            ("yarn.lock", "yarn"),
            ("package-lock.json", "npm"),
        ] {
            if dir.join(lock).is_file() {
                return name;
            }
        }
    }
    "npm"
}

fn installed(root: &Path, at: &Path, name: &str) -> Option<PathBuf> {
    [at, root]
        .into_iter()
        .map(|dir| dir.join("node_modules").join(name))
        .find(|p| p.join("package.json").is_file())
}

fn detect(root: &Path) -> Vec<Check> {
    let mut found = Vec::new();
    for folder in folders(root) {
        let at = root.join(&folder);
        let mut add = |kind: &'static str, argv: &[&str], shown: Option<&str>| {
            found.push(Check {
                id: format!("{kind}:{folder}:{}", argv[0]),
                kind,
                folder: folder.clone(),
                command: shown.map_or_else(|| argv.join(" "), Into::into),
                argv: argv.iter().map(|a| (*a).to_owned()).collect(),
            });
        };
        if let Some((_, json)) = package(&at) {
            let manager = manager(root, &at);
            let script = |name: &str| json["scripts"][name].as_str().filter(|s| !s.trim().is_empty());
            let types = ["typecheck", "type-check", "check-types"].into_iter().find(|n| script(n).is_some());
            if let Some(name) = types {
                add("types", &[manager, "run", name], None);
            } else if let (Some(config), Some(tsc)) =
                (text(&at.join("tsconfig.json")), installed(root, &at, "typescript"))
            {
                let tsc = tsc.join("bin").join("tsc").to_string_lossy().into_owned();
                if config.contains("\"references\"") {
                    add(
                        "types",
                        &["node", &tsc, "-b", "--noEmit", "--pretty", "false"],
                        Some("tsc -b --noEmit"),
                    );
                } else {
                    add("types", &["node", &tsc, "--noEmit", "--pretty", "false"], Some("tsc --noEmit"));
                }
            }
            if script("lint").is_some() {
                add("lint", &[manager, "run", "lint"], None);
            }
            // What `npm init` leaves is not a test.
            if script("test").is_some_and(|s| !s.contains("no test specified")) {
                add("tests", &[manager, "run", "test"], None);
            }
            if script("build").is_some() {
                add("build", &[manager, "run", "build"], None);
            }
        }
        if at.join("Cargo.toml").is_file() {
            add(
                "types",
                &["cargo", "check", "--all-targets", "--message-format", "short"],
                Some("cargo check"),
            );
            add(
                "tests",
                &["cargo", "test", "--no-fail-fast", "--message-format", "short"],
                Some("cargo test"),
            );
        }
        if at.join("go.mod").is_file() {
            add("types", &["go", "vet", "./..."], None);
            add("tests", &["go", "test", "./..."], None);
        }
        if let Some(config) = text(&at.join("pyproject.toml")) {
            if config.contains("[tool.mypy") {
                add("types", &["python", "-m", "mypy", "."], Some("mypy ."));
            }
            if config.contains("pytest") {
                add("tests", &["python", "-m", "pytest", "-q", "--tb=short"], Some("pytest"));
            }
        }
    }
    found
}

/// The scripts that leave a development server running.
pub fn servers(root: &Path) -> Vec<web::Start> {
    folders(root)
        .into_iter()
        .filter_map(|folder| {
            let at = root.join(&folder);
            let (_, json) = package(&at)?;
            let name = ["dev", "start", "serve", "preview"]
                .into_iter()
                .find(|n| json["scripts"][*n].as_str().is_some_and(|s| !s.trim().is_empty()))?;
            Some(web::Start { command: format!("{} run {name}", manager(root, &at)), folder })
        })
        .collect()
}

fn joined(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.into() } else { format!("{folder}/{name}") }
}

/// Packages the manifest asks for that are not in `node_modules`.
fn missing(root: &Path) -> Vec<Issue> {
    let mut out = Vec::new();
    for folder in folders(root) {
        let at = root.join(&folder);
        let Some((source, json)) = package(&at) else { continue };
        if at.join(".pnp.cjs").is_file() || root.join(".pnp.cjs").is_file() {
            continue;
        }
        let wanted: Vec<&String> = ["dependencies", "devDependencies"]
            .iter()
            .filter_map(|group| json[*group].as_object())
            .flat_map(|group| group.keys())
            .collect();
        let gone: Vec<_> = wanted.iter().filter(|name| installed(root, &at, name).is_none()).collect();
        let mut push = |line: usize, message: String| {
            out.push(Issue {
                kind: "deps",
                path: joined(&folder, "package.json"),
                line: line as u32 + 1,
                column: 1,
                warning: false,
                message,
            });
        };
        let install = format!("{} install", manager(root, &at));
        if gone.len() > 1 && gone.len() == wanted.len() {
            push(0, format!("Las dependencias no están instaladas. Corré {install} en la terminal."));
            continue;
        }
        for name in gone {
            let key = format!("\"{name}\"");
            let line = source.lines().position(|l| l.trim_start().starts_with(&key)).unwrap_or(0);
            push(line, format!("{name} no está instalado. Corré {install} en la terminal."));
        }
    }
    out
}

fn conflicts(root: &Path) -> Vec<Issue> {
    let Ok(changes) = changes::list(root) else { return Vec::new() };
    changes
        .items
        .into_iter()
        .filter(|c| c.kind == "conflict")
        .map(|c| {
            let line = files::resolve(root, &c.path)
                .ok()
                .and_then(|p| text(&p))
                .and_then(|t| t.lines().position(|l| l.starts_with("<<<<<<< ")));
            Issue {
                kind: "conflict",
                path: c.path,
                line: line.unwrap_or(0) as u32 + 1,
                column: 1,
                warning: false,
                message: match line {
                    Some(_) => "Dos versiones de este fragmento esperan que elijas una.".into(),
                    None => "Git espera que resuelvas este archivo.".into(),
                },
            }
        })
        .collect()
}

/// Reads locations out of what a tool printed. Only files of the project count.
struct Reader<'a> {
    root: &'a Path,
    folder: &'a str,
    kind: &'static str,
    seen: HashSet<(String, u32, String)>,
    out: Vec<Issue>,
    more: bool,
}

macro_rules! pattern {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).unwrap());
    };
}
pattern!(ANSI, r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)");
pattern!(TSC, r"^\s*(.+?)\((\d+),(\d+)\): (error|warning) (.+)$");
pattern!(PLACE, r"^\s*(?:[A-Za-z_]+ +)?((?:[A-Za-z]:)?[^:\s][^:]*):(\d+):(\d+)(?:\s*[:-]\s*|\s+)(.+)$");
pattern!(SHORT, r"^\s*((?:[A-Za-z]:)?[^:\s][^:]*\.\w+):(\d+): (.+)$");
pattern!(ROW, r"^\s+(\d+):(\d+)\s+(error|warning)\s+(.+?)(?:\s{2,}\S+)?$");
pattern!(ARROW, r"^\s*(?:-->|❯|╭─\[|┌─)\s*(?:.* )?((?:[A-Za-z]:)?[^:\[\]]+):(\d+):(\d+)\]?");
pattern!(PANIC, r"panicked at ((?:[A-Za-z]:)?[^:]+):(\d+):(\d+):?$");
pattern!(FRAME, r"^\s*at (?:.*\()?(?:file:///?)?((?:[A-Za-z]:)?[^:()]+):(\d+):(\d+)\)?$");
pattern!(PYTHON, r#"^\s*File "([^"]+)", line (\d+)"#);
pattern!(
    REASON,
    r"^\s*(?:Uncaught |\[\w+\] )?(?:error|warning|[A-Za-z_.]*(?:Error|Exception|Warning))(?:\[\w+\])?(?: \[\w+\])?: ?(.*)$"
);

impl<'a> Reader<'a> {
    fn new(root: &'a Path, folder: &'a str, kind: &'static str) -> Self {
        Self { root, folder, kind, seen: HashSet::new(), out: Vec::new(), more: false }
    }
    /// The path as the project names it, or nothing when it is not one of its files.
    fn own(&self, raw: &str) -> Option<String> {
        let raw = raw.trim().trim_start_matches("./").trim_start_matches(".\\");
        if raw.len() > 400 {
            return None;
        }
        let path = Path::new(raw);
        let candidates =
            if path.is_absolute() {
                vec![files::relative(self.root, path).or_else(|| {
                    files::relative(&self.root.canonicalize().ok()?, &path.canonicalize().ok()?)
                })?]
            } else {
                let raw = raw.replace('\\', "/");
                vec![joined(self.folder, &raw), raw]
            };
        candidates
            .into_iter()
            .find(|rel| !files::noisy(rel) && files::resolve(self.root, rel).is_ok_and(|p| p.is_file()))
    }
    fn push(&mut self, path: String, line: &str, column: &str, warning: bool, message: &str) {
        let message: String = message.trim().chars().take(MAX_MESSAGE).collect();
        let line = line.parse().unwrap_or(1).max(1);
        if message.is_empty() || !self.seen.insert((path.clone(), line, message.clone())) {
            return;
        }
        if self.out.len() == MAX_ISSUES {
            self.more = true;
            return;
        }
        let column = column.parse().unwrap_or(1).max(1);
        self.out.push(Issue { kind: self.kind, path, line, column, warning, message });
    }
    fn read(mut self, output: &str) -> (Vec<Issue>, bool) {
        let clean = ANSI.replace_all(output, "");
        let lines: Vec<&str> = clean.lines().map(str::trim_end).collect();
        // The file ESLint prints above its rows, and the last reason seen above a location.
        let mut file: Option<String> = None;
        let mut reason: Option<(String, bool)> = None;
        // Python names the reason after the frames, from the outermost to the innermost.
        let mut frame: Option<(String, String)> = None;
        let next = |i: usize| {
            lines[i + 1..]
                .iter()
                .take(6)
                .map(|l| l.trim().trim_start_matches(['×', '✖', '!', '│', 'E']).trim())
                .find(|l| !l.is_empty())
                .unwrap_or_default()
                .to_owned()
        };
        for (i, line) in lines.iter().enumerate() {
            if line.is_empty() || line.len() > 4000 {
                continue;
            }
            if let Some(c) = TSC.captures(line) {
                if let Some(path) = self.own(&c[1]) {
                    self.push(path, &c[2], &c[3], &c[4] == "warning", &c[5]);
                }
                continue;
            }
            if let (Some(path), Some(c)) = (&file, ROW.captures(line)) {
                self.push(path.clone(), &c[1], &c[2], &c[3] == "warning", &c[4]);
                continue;
            }
            if let Some(c) = PANIC.captures(line) {
                if let Some(path) = self.own(&c[1]) {
                    self.push(path, &c[2], &c[3], false, &next(i));
                }
                continue;
            }
            if let Some(c) = PYTHON.captures(line) {
                if let Some(path) = self.own(&c[1]) {
                    frame = Some((path, c[2].to_owned()));
                }
                continue;
            }
            if let Some(c) = FRAME.captures(line).or_else(|| ARROW.captures(line)) {
                // The first frame inside the project is where the person can act.
                if let Some((message, warning)) = reason.clone()
                    && let Some(path) = self.own(&c[1])
                {
                    self.push(path, &c[2], &c[3], warning, &message);
                    reason = None;
                }
                continue;
            }
            if let Some(c) = PLACE.captures(line)
                && let Some(path) = self.own(&c[1])
            {
                let rest = &c[4];
                let lower = rest.to_lowercase();
                // Biome names the rule here and explains it below.
                let message = if rest.contains('━') { next(i) } else { plain(rest).to_owned() };
                self.push(path, &c[2], &c[3], lower.starts_with("warn"), &message);
                continue;
            }
            if let Some(c) = SHORT.captures(line)
                && let Some(path) = self.own(&c[1])
            {
                let lower = c[3].to_lowercase();
                if !lower.starts_with("note") {
                    self.push(path, &c[2], "1", lower.starts_with("warn"), plain(&c[3]));
                }
                continue;
            }
            if let Some(c) = REASON.captures(line) {
                let warning = line.trim_start().to_lowercase().starts_with("warning");
                let whole = if c[1].is_empty() { next(i) } else { line.trim().to_owned() };
                if let Some((path, at)) = frame.take() {
                    self.push(path, &at, "1", false, &whole);
                } else {
                    reason = Some((whole, warning));
                }
                continue;
            }
            if !line.starts_with(' ') {
                file = self.own(line).or(file.filter(|_| ROW.is_match(line)));
            }
        }
        (self.out, self.more)
    }
}

fn plain(message: &str) -> &str {
    static LEVEL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?i:error|warning)(?:\[(\w+)\])?:?\s+").unwrap());
    LEVEL.find(message).map_or(message, |m| &message[m.end()..])
}

/// The program as Windows would find it, including `.cmd` launchers.
fn program(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let endings: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat"] } else { &[""] };
    std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| {
            endings.iter().map(move |e| {
                let mut file = OsString::from(name);
                file.push(e);
                dir.join(file)
            })
        })
        .find(|p| p.is_file())
}

fn collect(source: impl Read + Send + 'static, into: Arc<Mutex<Vec<u8>>>) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut source = BufReader::new(source);
        let mut line = Vec::new();
        // Whole lines, so the two outputs never cut each other.
        while matches!(source.by_ref().take(64 * 1024).read_until(b'\n', &mut line), Ok(n) if n > 0) {
            let mut kept = into.lock().unwrap_or_else(PoisonError::into_inner);
            // The end matters most: that is where tests explain what failed.
            if kept.len() + line.len() > MAX_OUTPUT {
                kept.drain(..MAX_OUTPUT / 2);
            }
            kept.append(&mut line);
        }
    })
}

fn execute(root: &Path, check: &Check, stop: &AtomicBool) -> Response<Report> {
    let began = Instant::now();
    let found = program(&check.argv[0]).ok_or_else(|| format!("No se encontró {}.", check.argv[0]))?;
    let mut command = Command::new(found);
    command
        .args(&check.argv[1..])
        .current_dir(if check.folder.is_empty() { root.to_owned() } else { root.join(&check.folder) })
        // Tools that watch files or draw progress behave when they believe nobody is looking.
        .env("CI", "1")
        .env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .env("CARGO_TERM_COLOR", "never")
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    own_group(&mut command);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window, and below what the person is doing.
        command.creation_flags(0x0800_0000 | 0x0000_4000);
    }
    let group = Group::new().map_err(|e| e.to_string())?;
    let mut child = command.spawn().map_err(|e| format!("No se pudo iniciar {}: {e}", check.argv[0]))?;
    if let Err(e) = group.add(&child) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(e.to_string());
    }
    let kept = Arc::new(Mutex::new(Vec::new()));
    let readers = [
        child.stdout.take().map(|s| collect(s, kept.clone())),
        child.stderr.take().map(|s| collect(s, kept.clone())),
    ];
    let (mut ok, mut stopped, mut late) = (false, false, false);
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            ok = status.success();
            break;
        }
        stopped = stop.load(Ordering::Relaxed);
        late = began.elapsed() > WALL;
        if stopped || late {
            break;
        }
        thread::sleep(Duration::from_millis(40));
    }
    // Also ends what it left behind, which would keep the pipes open.
    group.kill();
    let _ = child.wait();
    for reader in readers.into_iter().flatten() {
        let _ = reader.join();
    }
    let kept = std::mem::take(&mut *kept.lock().unwrap_or_else(PoisonError::into_inner));
    let output = String::from_utf8_lossy(&kept);
    let (issues, truncated) = if stopped {
        (Vec::new(), false)
    } else {
        Reader::new(root, &check.folder, check.kind).read(&output)
    };
    let clean = ANSI.replace_all(&output, "");
    let clean = clean.trim();
    let mut from = clean.len().saturating_sub(MAX_TAIL);
    while !clean.is_char_boundary(from) {
        from += 1;
    }
    let mut output = clean[from..].to_owned();
    if late {
        output.push_str("\n\nSe detuvo a los 15 minutos.");
    }
    Ok(Report { ok, stopped, millis: began.elapsed().as_millis() as u64, issues, truncated, output })
}

#[tauri::command(async)]
pub fn checks_list(app: tauri::State<'_, App>, epoch: u32) -> Response<Overview> {
    let root = app.at(epoch)?.1;
    let mut issues = conflicts(&root);
    issues.extend(missing(&root));
    Ok(Overview { checks: detect(&root), issues })
}

#[tauri::command(async)]
pub fn check_run(app: tauri::State<'_, App>, epoch: u32, id: String) -> Response<Report> {
    let root = app.at(epoch)?.1;
    let check = detect(&root)
        .into_iter()
        .find(|c| c.id == id)
        .ok_or("Esa comprobación ya no existe en el proyecto.")?;
    let stop = app.checks.start()?;
    let done = execute(&root, &check, &stop);
    app.checks.finish();
    done
}

#[tauri::command(async)]
pub fn check_stop(app: tauri::State<'_, App>, epoch: u32) -> Response<()> {
    app.at(epoch)?;
    app.checks.stop();
    Ok(())
}

/// Errors with a location in what the terminal shows.
#[tauri::command(async)]
pub fn run_issues(app: tauri::State<'_, App>, epoch: u32, text: String) -> Response<Vec<Issue>> {
    let root = app.at(epoch)?.1;
    if text.len() > MAX_OUTPUT {
        return Err("La salida es demasiado larga.".into());
    }
    Ok(Reader::new(&root, "", "run").read(&text).0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(list: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let root = files::root(d.path()).unwrap();
        for (path, body) in list {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, body).unwrap();
        }
        (d, root)
    }
    fn read(root: &Path, folder: &str, text: &str) -> Vec<(String, u32, u32, bool, String)> {
        let (issues, _) = Reader::new(root, folder, "types").read(text);
        issues.into_iter().map(|i| (i.path, i.line, i.column, i.warning, i.message)).collect()
    }
    fn hit(
        path: &str,
        line: u32,
        column: u32,
        warning: bool,
        message: &str,
    ) -> (String, u32, u32, bool, String) {
        (path.into(), line, column, warning, message.into())
    }

    #[test]
    fn every_tool_names_its_place_in_its_own_way() {
        let (_d, root) =
            project(&[("src/a.ts", ""), ("web/src/a.ts", ""), ("src/lib.rs", ""), ("t/test_a.py", "")]);
        let inside = root.join("src").join("a.ts");
        let inside = inside.to_string_lossy();
        for (tool, text, expected) in [
            (
                "tsc",
                "src/a.ts(3,5): error TS2322: Type 'x'.\n",
                hit("src/a.ts", 3, 5, false, "TS2322: Type 'x'."),
            ),
            (
                "cargo",
                "src\\lib.rs:3:5: warning: unused variable: `x`",
                hit("src/lib.rs", 3, 5, true, "unused variable: `x`"),
            ),
            (
                "cargo",
                "src/lib.rs:9:1: error[E0308]: mismatched types",
                hit("src/lib.rs", 9, 1, false, "mismatched types"),
            ),
            (
                "rustc",
                "error[E0308]: mismatched types\n  --> src/lib.rs:9:1\n",
                hit("src/lib.rs", 9, 1, false, "error[E0308]: mismatched types"),
            ),
            (
                "panic",
                "thread 'x' (12) panicked at src/lib.rs:10:9:\nassertion failed: a == b",
                hit("src/lib.rs", 10, 9, false, "assertion failed: a == b"),
            ),
            (
                "esbuild",
                "\u{1b}[31msrc/a.ts:3:5: ERROR: Expected \";\"\u{1b}[0m",
                hit("src/a.ts", 3, 5, false, "Expected \";\""),
            ),
            (
                "biome",
                "src/a.ts:3:5 lint/style/noVar FIXABLE ━━━━━\n\n  × Use let instead.\n",
                hit("src/a.ts", 3, 5, false, "Use let instead."),
            ),
            (
                "vitest",
                "AssertionError: expected 1 to be 2\n ❯ src/a.ts:5:19\n",
                hit("src/a.ts", 5, 19, false, "AssertionError: expected 1 to be 2"),
            ),
            ("pytest", "t/test_a.py:7: AssertionError", hit("t/test_a.py", 7, 1, false, "AssertionError")),
            (
                "python",
                "Traceback (most recent call last):\n  File \"t/test_a.py\", line 4, in <module>\nValueError: mal",
                hit("t/test_a.py", 4, 1, false, "ValueError: mal"),
            ),
        ] {
            assert_eq!(read(&root, "", text), [expected], "{tool}");
        }
        let eslint = format!(
            "{inside}\n  3:5  error  'x' is not defined  no-undef\n  4:1  warning  Raro  other\n\n✖ 2 problems"
        );
        assert_eq!(
            read(&root, "", &eslint),
            [hit("src/a.ts", 3, 5, false, "'x' is not defined"), hit("src/a.ts", 4, 1, true, "Raro")]
        );
        let node = format!(
            "TypeError: no va\n    at x (node:internal/a:1:2)\n    at f (E:\\otro\\b.js:1:2)\n    at g ({inside}:8:3)\n    at h ({inside}:9:3)"
        );
        assert_eq!(read(&root, "", &node), [hit("src/a.ts", 8, 3, false, "TypeError: no va")]);
        // A folder with its own manifest reports from there.
        assert_eq!(
            read(&root, "web", "src/a.ts(1,1): error TS1: x"),
            [hit("web/src/a.ts", 1, 1, false, "TS1: x")]
        );
    }

    #[test]
    fn only_files_of_the_project_are_places() {
        let (_d, root) = project(&[("src/a.ts", ""), ("node_modules/x/i.js", "")]);
        for text in [
            "../fuera.ts(1,1): error TS1: x",
            "C:\\Windows\\win.ini:1:1: error: x",
            "node_modules/x/i.js:1:1: error: x",
            "http://localhost:5173:1 listo",
            "12:30:05 [vite] src/a.ts recargado",
        ] {
            assert!(read(&root, "", text).is_empty(), "{text}");
        }
        let many: String = (1..=400).map(|n| format!("src/a.ts({n},1): error TS1: x\n")).collect();
        let (issues, more) = Reader::new(&root, "", "types").read(&many.repeat(2));
        assert_eq!((issues.len(), more), (MAX_ISSUES, true));
    }

    #[test]
    fn checks_come_from_the_manifests() {
        let (_d, root) = project(&[
            (
                "package.json",
                r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1","build":"x"}}"#,
            ),
            ("bun.lock", ""),
            ("tsconfig.json", "{}"),
            ("node_modules/typescript/package.json", "{}"),
            ("core/Cargo.toml", ""),
            ("target/Cargo.toml", ""),
        ]);
        let list: Vec<_> = detect(&root).into_iter().map(|c| (c.kind, c.folder, c.command)).collect();
        let row = |kind, folder: &str, command: &str| (kind, folder.to_owned(), command.to_owned());
        assert_eq!(
            list,
            [
                row("types", "", "tsc --noEmit"),
                row("build", "", "bun run build"),
                row("types", "core", "cargo check"),
                row("tests", "core", "cargo test"),
            ]
        );
    }

    #[test]
    fn servers_come_from_the_scripts() {
        let (_d, root) = project(&[
            ("package.json", r#"{"scripts":{"test":"x"}}"#),
            ("pnpm-lock.yaml", ""),
            ("web/package.json", r#"{"scripts":{"start":"x","dev":"vite"}}"#),
        ]);
        assert_eq!(servers(&root), [web::Start { folder: "web".into(), command: "pnpm run dev".into() }]);
    }

    #[test]
    fn missing_packages_point_to_their_line() {
        let (_d, root) = project(&[
            ("package.json", "{\n \"dependencies\": {\n  \"a\": \"1\",\n  \"b\": \"1\"\n }\n}"),
            ("node_modules/a/package.json", "{}"),
        ]);
        let found = missing(&root);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].line, found[0].message.starts_with("b no está instalado")), (4, true));
        fs::remove_dir_all(root.join("node_modules")).unwrap();
        assert!(missing(&root)[0].message.starts_with("Las dependencias no están instaladas"));
    }

    fn shell(line: &str) -> Check {
        let argv = if cfg!(windows) { vec!["cmd", "/d", "/c", line] } else { vec!["sh", "-c", line] };
        Check {
            id: "x".into(),
            kind: "tests",
            folder: String::new(),
            command: String::new(),
            argv: argv.into_iter().map(Into::into).collect(),
        }
    }

    #[test]
    fn a_run_reports_its_failure_and_can_be_stopped_with_its_children() {
        let (_d, root) = project(&[("src/a.ts", "")]);
        let stop = AtomicBool::new(false);
        let bad = execute(&root, &shell("echo src/a.ts:2:1: error: mal&& exit 3"), &stop).unwrap();
        assert!(!bad.ok && !bad.stopped);
        assert_eq!((bad.issues.len(), bad.issues[0].line), (1, 2));
        assert!(execute(&root, &shell("echo listo"), &stop).unwrap().ok);
        // The child of the child holds the pipe: without the group this would wait for it.
        let slow = if cfg!(windows) { "ping -n 30 127.0.0.1" } else { "sleep 30 & sleep 30" };
        let began = Instant::now();
        let flag = Arc::new(AtomicBool::new(false));
        let later = flag.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            later.store(true, Ordering::Relaxed);
        });
        assert!(execute(&root, &shell(slow), &flag).unwrap().stopped);
        assert!(began.elapsed() < Duration::from_secs(8));
    }

    /// Reads a real project of this machine: `COVALOS_CHECK_ROOT=… cargo test -- --ignored real_project`.
    #[test]
    #[ignore = "runs the tools of a real project"]
    fn real_project_checks() {
        let root = files::root(Path::new(&std::env::var("COVALOS_CHECK_ROOT").unwrap())).unwrap();
        println!("sin instalar: {:?}", missing(&root));
        for check in detect(&root) {
            println!("{} · {} · {}", check.kind, check.folder, check.command);
            if check.kind == "types" {
                let r = execute(&root, &check, &AtomicBool::new(false)).unwrap();
                println!(
                    "  ok {} en {} ms, {} problemas {:?}",
                    r.ok,
                    r.millis,
                    r.issues.len(),
                    r.issues.first()
                );
                if !r.ok && r.issues.is_empty() {
                    println!("  {}", r.output.chars().take(400).collect::<String>());
                }
            }
        }
    }
}
