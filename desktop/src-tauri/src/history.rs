//! Local, per-turn undo. The preflight copy is private to the running process.
//! Only writes attributed by the provider become durable. An unrelated disk
//! change is never evidence that the agent made it.
use crate::{
    files,
    store::{self, Response},
};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

const FILE_LIMIT: usize = 1024 * 1024;
const BASE_LIMIT: usize = 64 * FILE_LIMIT;
const TURN_LIMIT: usize = 12 * FILE_LIMIT;
const ENTRY_LIMIT: usize = 20_000;
const MAX_WRITES: usize = 256;
const CONFLICT: &str = "El archivo cambió después de la edición. Conservé tu versión.";
const NOT_FOUND: &str = "No encontré ese punto de restauración.";
const UNSUPPORTED: &str = "No se guardó una copia segura de este archivo.";
const STORAGE: &str = "No se pudo guardar el punto de restauración. Revisá el espacio disponible.";
const IO: &str = "No se pudo restaurar el archivo. Verificá sus permisos.";
const LIMIT: &str = "El turno superó el límite de restauración.";
static APPLY: Mutex<()> = Mutex::new(());

mod proposal;
pub(crate) use proposal::revision_of;

#[derive(Serialize)]
pub struct Turn {
    pub id: String,
    pub at: i64,
    pub incomplete: bool,
    pub files: Vec<Change>,
    /// Writes that can be watched again, one by one.
    pub steps: usize,
}

#[derive(Serialize)]
pub struct Replay {
    pub steps: Vec<Mark>,
    /// The turn wrote more than what is kept.
    pub cut: bool,
}
/// One write, tied to the message of the conversation that shows it.
#[derive(Serialize)]
pub struct Mark {
    pub seq: i64,
    pub path: String,
}
#[derive(Serialize)]
pub struct Frame {
    pub before: Option<String>,
    pub after: Option<String>,
}

#[derive(Serialize)]
pub struct Change {
    pub path: String,
    pub kind: &'static str,
    pub status: &'static str,
    pub reason: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub before: Option<String>,
    pub after: Option<String>,
    pub original_after: Option<String>,
    pub revision: String,
    pub lines: Vec<Line>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub id: usize,
    pub before_line: Option<usize>,
    pub after_line: Option<usize>,
}

// Keep raw text. Undo must also restore CRLF, BOM, no final LF and Unix modes.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Snapshot {
    text: String,
    mode: u32,
}

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    path: String,
    before: Option<Snapshot>,
    original_after: Option<Snapshot>,
    partial: Option<Snapshot>,
    restored: bool,
    pending: bool,
    reason: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Journal {
    id: String,
    at: i64,
    project: String,
    incomplete: bool,
    entries: Vec<Entry>,
    #[serde(default)]
    steps: Vec<Stage>,
    #[serde(default)]
    cut: bool,
}

/// A file right after one write of the turn.
#[derive(Clone, Serialize, Deserialize)]
struct Stage {
    seq: i64,
    path: String,
    after: Option<Snapshot>,
}

fn key(path: &str) -> String {
    if cfg!(windows) { path.to_lowercase() } else { path.to_owned() }
}

fn digest(s: impl AsRef<[u8]>) -> String {
    Sha256::digest(s.as_ref()).iter().map(|b| format!("{b:02x}")).collect()
}

fn project(root: &Path) -> Response<String> {
    Ok(digest(key(&files::root(root)?.to_string_lossy())))
}

fn is_link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Includes junctions, not just symbolic links.
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.file_type().is_symlink()
    }
}

fn valid(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 4096
        && !path.contains(['\\', ':', '\0'])
        && path.split('/').all(|name| {
            if name.is_empty() || name.ends_with(['.', ' ']) || name.eq_ignore_ascii_case(".git") {
                return false;
            }
            let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
            !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
                && !(stem.len() == 4
                    && (stem.starts_with("COM") || stem.starts_with("LPT"))
                    && stem.as_bytes()[3].is_ascii_digit())
        })
}

pub(crate) fn private(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    files::noisy(&lower)
        || lower.split('/').any(|name| {
            matches!(
                name,
                ".ssh"
                    | ".gnupg"
                    | ".aws"
                    | ".npmrc"
                    | ".pypirc"
                    | ".netrc"
                    | ".git-credentials"
                    | ".docker"
                    | ".azure"
                    | ".config"
                    | ".secrets"
                    | "credentials"
                    | "secrets"
                    | "id_rsa"
                    | "id_dsa"
                    | "id_ed25519"
                    | "id_ecdsa"
                    | "vendor"
                    | "build"
                    | ".venv"
                    | "__pycache__"
            ) || name.starts_with(".env")
                || name.ends_with(".env")
                || name.starts_with("credentials.")
                || name.starts_with("secrets.")
                || matches!(
                    name.rsplit('.').next(),
                    Some("pem" | "key" | "p12" | "pfx" | "keystore" | "jks" | "kdbx")
                )
        })
}

// This is a last line of defence for text in otherwise innocent file names.
// No rejected bytes, credentials or system error details go into the journal.
fn has_secret(text: &str) -> bool {
    text.lines().any(|line| {
        if line.contains("PRIVATE KEY-----") || line.contains("Authorization: Bearer ") {
            return true;
        }
        if ["ghp_", "gho_", "github_pat_", "sk-ant-", "sk-proj-", "xoxb-", "AKIA", "AIzaSy", "sk_live_"]
            .iter()
            .any(|p| line.split_once(p).is_some_and(|(_, value)| value.len() >= 12))
        {
            return true;
        }
        let Some((name, value)) = line.split_once([':', '=']) else {
            return false;
        };
        let name = name.trim_end_matches([' ', '\'', '"']).to_ascii_lowercase();
        [
            "password",
            "passwd",
            "secret",
            "secret_key",
            "token",
            "api_key",
            "apikey",
            "api-key",
            "private_key",
            "authorization",
        ]
        .iter()
        .any(|k| name.ends_with(k))
            && !value.trim_matches([' ', '\t', '\'', '"', ',', ';']).is_empty()
    })
}

fn checked(root: &Path, path: &str) -> Response<PathBuf> {
    if !valid(path) || private(path) {
        return Err(UNSUPPORTED.into());
    }
    let full = files::resolve(root, path)?;
    let mut p = root.to_path_buf();
    for part in path.split('/') {
        p.push(part);
        match fs::symlink_metadata(&p) {
            Ok(meta) if is_link(&meta) => return Err(UNSUPPORTED.into()),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => break,
            Err(_) => return Err(IO.into()),
        }
    }
    Ok(full)
}

fn read_file(path: &Path) -> Response<Option<Snapshot>> {
    let meta = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(IO.into()),
        Ok(m) => m,
    };
    if is_link(&meta) || !meta.is_file() || meta.len() > FILE_LIMIT as u64 || meta.permissions().readonly() {
        return Err(UNSUPPORTED.into());
    }
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() > 1 {
            return Err(UNSUPPORTED.into());
        }
        meta.mode() & 0o777
    };
    #[cfg(not(unix))]
    let mode = 0;
    let mut text = String::new();
    fs::File::open(path)
        .map_err(|_| IO)?
        .take(FILE_LIMIT as u64 + 1)
        .read_to_string(&mut text)
        .map_err(|_| UNSUPPORTED)?;
    if text.len() > FILE_LIMIT || text.contains('\0') || has_secret(&text) {
        return Err(UNSUPPORTED.into());
    }
    Ok(Some(Snapshot { text, mode }))
}

fn current(root: &Path, path: &str) -> Response<Option<Snapshot>> {
    read_file(&checked(root, path)?)
}

#[derive(Default)]
struct Base {
    files: HashMap<String, Snapshot>,
    skipped: HashSet<String>,
    size: usize,
    count: usize,
    truncated: bool,
}

impl Base {
    // Record explicit exclusions. Absence in a truncated index or an ignored
    // directory must never be interpreted as "safe to delete a new file".
    fn scan(&mut self, root: &Path, dir: &Path, data: &Path, ignores: &mut Vec<Gitignore>) {
        let skip = |base: &mut Self| {
            if let Some(path) = files::relative(root, dir) {
                base.skipped.insert(key(&path));
            } else {
                base.truncated = true;
            }
        };
        let Ok(entries) = fs::read_dir(dir) else {
            skip(self);
            return;
        };
        let mut rules = GitignoreBuilder::new(dir);
        for file in [".gitignore", ".ignore"] {
            let path = dir.join(file);
            if let Ok(m) = fs::symlink_metadata(&path)
                && (is_link(&m) || m.len() > FILE_LIMIT as u64 || rules.add(&path).is_some())
            {
                skip(self);
                return;
            }
        }
        let Ok(rules) = rules.build() else {
            skip(self);
            return;
        };
        ignores.push(rules);
        for item in entries {
            self.count += 1;
            if self.count > ENTRY_LIMIT {
                self.truncated = true;
                break;
            }
            let Ok(item) = item else {
                self.truncated = true;
                continue;
            };
            let full = item.path();
            let Some(path) = files::relative(root, &full) else {
                continue;
            };
            let id = key(&path);
            let ignore = || -> Option<bool> {
                let meta = fs::symlink_metadata(&full).ok()?;
                if full == data
                    || is_link(&meta)
                    || !valid(&path)
                    || private(&path)
                    || ignores
                        .iter()
                        .rev()
                        .map(|rule| rule.matched(&full, meta.is_dir()))
                        .find(|m| !m.is_none())
                        .is_some_and(|m| m.is_ignore())
                {
                    return None;
                }
                Some(meta.is_dir())
            };
            match ignore() {
                Some(true) if ignores.len() < 80 => self.scan(root, &full, data, ignores),
                Some(false) if self.size < BASE_LIMIT => {
                    if let Ok(Some(snap)) = read_file(&full)
                        && self.size + snap.text.len() <= BASE_LIMIT
                    {
                        self.size += snap.text.len();
                        self.files.insert(id, snap);
                    } else {
                        self.skipped.insert(id);
                    }
                }
                _ => {
                    self.skipped.insert(id);
                }
            }
        }
        ignores.pop();
    }

    fn before(&self, path: &str) -> Response<Option<Snapshot>> {
        let id = key(path);
        if let Some(snap) = self.files.get(&id) {
            return Ok(Some(snap.clone()));
        }
        if self.truncated
            || self.skipped.contains(&id)
            || id.match_indices('/').any(|(i, _)| self.skipped.contains(&id[..i]))
        {
            return Err(UNSUPPORTED.into());
        }
        Ok(None)
    }
}

fn directory(data: &Path, workspace: &str, thread: &str) -> Response<PathBuf> {
    let mut dir = data.to_owned();
    for part in ["history-v1", "local", &digest(workspace), &digest(thread)] {
        dir.push(part);
        match fs::symlink_metadata(&dir) {
            Ok(m) if !m.is_dir() || is_link(&m) => return Err(STORAGE.into()),
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(STORAGE.into()),
            _ => {}
        }
    }
    Ok(dir)
}

fn valid_id(id: &str) -> bool {
    id.len() == 24 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Journal {
    fn save(&self, dir: &Path) -> Response<()> {
        let target = dir.join(format!("{}.json", self.id));
        if self.entries.is_empty() && !self.incomplete {
            if target.exists() {
                fs::remove_file(target).map_err(|_| STORAGE)?;
            }
            return Ok(());
        }
        fs::create_dir_all(dir).map_err(|_| STORAGE)?;
        let mut file = tempfile::NamedTempFile::new_in(dir).map_err(|_| STORAGE)?;
        {
            let mut out = BufWriter::new(file.as_file_mut());
            serde_json::to_writer(&mut out, self).map_err(|_| STORAGE)?;
            out.flush().map_err(|_| STORAGE)?;
        }
        file.as_file().sync_all().map_err(|_| STORAGE)?;
        file.persist(target).map_err(|_| STORAGE)?;
        Ok(())
    }

    fn read(dir: &Path, root: &Path, id: &str) -> Response<Self> {
        if !valid_id(id) {
            return Err(NOT_FOUND.into());
        }
        let path = dir.join(format!("{id}.json"));
        let m = fs::symlink_metadata(&path).map_err(|_| NOT_FOUND)?;
        if !m.is_file() || is_link(&m) || m.len() > (TURN_LIMIT * 8) as u64 {
            return Err(NOT_FOUND.into());
        }
        let bytes = fs::read(&path).map_err(|_| NOT_FOUND)?;
        let turn: Self = serde_json::from_slice(&bytes).map_err(|_| NOT_FOUND)?;
        let unsafe_copy = |s: &Snapshot| {
            s.text.len() > FILE_LIMIT || s.text.contains('\0') || has_secret(&s.text) || s.mode > 0o777
        };
        if turn.id != id
            || turn.project != project(root)?
            || turn.entries.len() > MAX_WRITES
            || turn.steps.len() > MAX_WRITES
            || turn.steps.iter().any(|s| !valid(&s.path) || s.after.as_ref().is_some_and(unsafe_copy))
            || turn.entries.iter().any(|e| {
                !valid(&e.path)
                    || [&e.before, &e.original_after, &e.partial].into_iter().flatten().any(unsafe_copy)
            })
        {
            return Err(NOT_FOUND.into());
        }
        Ok(turn)
    }

    fn index(&self, path: &str) -> Option<usize> {
        let id = key(path);
        self.entries.iter().position(|entry| key(&entry.path) == id)
    }
    fn entry(&self, path: &str) -> Response<&Entry> {
        self.index(path).map(|i| &self.entries[i]).ok_or_else(|| NOT_FOUND.into())
    }
}

fn normalized(text: &str) -> String {
    text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n")
}

impl Entry {
    fn expected(&self) -> Option<&Snapshot> {
        self.partial.as_ref().or(self.original_after.as_ref())
    }

    fn unavailable(path: String, why: &str) -> Self {
        Self {
            path,
            before: None,
            original_after: None,
            partial: None,
            restored: false,
            pending: false,
            reason: Some(why.to_owned()),
        }
    }
    fn matches(&self, disk: Option<&Snapshot>) -> bool {
        if self.pending
            && let (Some(proposal), Some(actual)) = (self.expected(), disk)
        {
            // While streaming, the provider may adapt EOLs and the BOM. Once
            // confirmed we store exact bytes and further checks are strict.
            return normalized(&proposal.text) == normalized(&actual.text);
        }
        self.expected() == disk
    }
    fn change(&self, root: &Path) -> Change {
        let kind = if self.reason.is_some() {
            "modified"
        } else if self.before.is_none() {
            "created"
        } else if self.original_after.is_none() {
            "deleted"
        } else {
            "modified"
        };
        let status = if self.reason.is_some() {
            "unavailable"
        } else if self.restored {
            "restored"
        } else {
            match current(root, &self.path) {
                Ok(actual) if self.matches(actual.as_ref()) => "ready",
                Ok(actual) if actual == self.before => "restored",
                _ => "conflict",
            }
        };
        Change { path: self.path.clone(), kind, status, reason: self.reason.clone() }
    }
}

struct Writing {
    path: String,
    old: Option<String>,
    text: String,
    too_large: bool,
    at_start: Option<Option<Snapshot>>,
}

#[derive(Default, Copy, Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Tidy {
    trim: bool,
    final_line: bool,
}
impl Tidy {
    fn apply(self, path: &str, text: &str) -> Option<String> {
        if !self.trim && !self.final_line || text.is_empty() {
            return None;
        }
        let normalized = text.replace("\r\n", "\n");
        if normalized.contains('\r') || text.contains("\r\n") && text.replace("\r\n", "").contains('\n') {
            return None;
        }
        let lower = path.to_lowercase();
        let mut clean = if self.trim && !lower.ends_with(".md") && !lower.ends_with(".mdx") {
            normalized.split('\n').map(str::trim_end).collect::<Vec<_>>().join("\n")
        } else {
            normalized
        };
        if self.final_line && !clean.rsplit('\n').next().unwrap_or_default().trim().is_empty() {
            clean.push('\n');
        }
        if text.contains("\r\n") {
            clean = clean.replace('\n', "\r\n");
        }
        (clean != text && clean.len() <= 1024 * 1024).then_some(clean)
    }
}

pub struct Checkpoint {
    pub tidy: Tidy,
    root: PathBuf,
    data: PathBuf,
    workspace: String,
    thread: Option<String>,
    base: Base,
    journal: Journal,
    writing: Option<Writing>,
    // Only the current tool can be denied. Preserve a prior successful
    // edit on the same path when the next one is declined.
    previous: Option<(String, Option<Entry>)>,
}

impl Checkpoint {
    pub fn begin(data: &Path, root: &Path, workspace: &str) -> Response<Self> {
        let root = files::root(root)?;
        if fs::symlink_metadata(&root).is_ok_and(|m| is_link(&m)) {
            return Err(UNSUPPORTED.into());
        }
        let project = project(&root)?;
        let dir = directory(data, workspace, "probe")?;
        fs::create_dir_all(dir.parent().ok_or(STORAGE)?).map_err(|_| STORAGE)?;
        let mut base = Base::default();
        base.scan(&root, &root, &files::root(data)?, &mut Vec::new());
        let journal = Journal {
            id: store::new_id()?,
            at: store::now(),
            project,
            entries: Vec::new(),
            incomplete: false,
            steps: Vec::new(),
            cut: false,
        };
        Ok(Self {
            root,
            data: data.into(),
            workspace: workspace.into(),
            thread: None,
            base,
            journal,
            writing: None,
            tidy: Tidy::default(),
            previous: None,
        })
    }

    pub fn attach(&mut self, thread: &str) {
        self.thread = Some(thread.into());
    }

    fn persist(&self, thread: &str) -> Response<()> {
        self.journal.save(&directory(&self.data, &self.workspace, thread)?)
    }
    fn checkpoint(&mut self) {
        if let Some(thread) = &self.thread
            && self.persist(thread).is_err()
        {
            self.journal.incomplete = true;
        }
    }

    fn remember(&mut self, mut entry: Entry) {
        if !valid(&entry.path) {
            self.journal.incomplete = true;
            return;
        }
        let index = self.journal.index(&entry.path);
        if index.is_none() && self.journal.entries.len() >= MAX_WRITES {
            self.journal.incomplete = true;
            return;
        }
        let size = |e: &Entry| {
            [&e.before, &e.original_after].into_iter().flatten().map(|s| s.text.len()).sum::<usize>()
        };
        let total = self.journal.entries.iter().map(size).sum::<usize>() + size(&entry)
            - index.map(|i| size(&self.journal.entries[i])).unwrap_or_default();
        if total > TURN_LIMIT {
            entry = Entry::unavailable(entry.path, LIMIT);
        }
        if entry.reason.is_none() {
            self.watch(&entry);
        }
        let path = entry.path.clone();
        let old = if let Some(i) = index {
            Some(std::mem::replace(&mut self.journal.entries[i], entry))
        } else {
            self.journal.entries.push(entry);
            None
        };
        self.previous = Some((path, old));
        self.checkpoint();
    }

    /// Keeps the file as this write leaves it. A block that is sent again replaces the previous one.
    fn watch(&mut self, entry: &Entry) {
        let id = key(&entry.path);
        let steps = &mut self.journal.steps;
        if steps.last().is_some_and(|s| s.seq == 0 && key(&s.path) == id) {
            steps.pop();
        }
        let size = |s: &Option<Snapshot>| s.as_ref().map_or(0, |s| s.text.len());
        let total: usize = steps.iter().map(|s| size(&s.after)).sum();
        if self.journal.cut || steps.len() >= MAX_WRITES || total + size(&entry.original_after) > TURN_LIMIT {
            self.journal.cut = true;
            return;
        }
        steps.push(Stage { seq: 0, path: entry.path.clone(), after: entry.original_after.clone() });
    }
    /// The message that shows the last write of this file.
    pub fn place(&mut self, path: &str, seq: i64) {
        let id = key(path);
        if let Some(step) = self.journal.steps.iter_mut().rev().find(|s| key(&s.path) == id)
            && step.seq == 0
        {
            step.seq = seq;
            self.checkpoint();
        }
    }

    pub fn write(&mut self, path: &str, old: Option<&str>) {
        self.end_write();
        let large = old.is_some_and(|t| t.len() > FILE_LIMIT);
        self.writing = Some(Writing {
            path: path.into(),
            old: old.filter(|_| !large).map(normalized),
            text: String::new(),
            too_large: large,
            at_start: current(&self.root, path).ok(),
        });
    }
    pub fn text(&mut self, chunk: &str) {
        if let Some(w) = &mut self.writing {
            w.too_large |= w.text.len().saturating_add(chunk.len()) > FILE_LIMIT;
            if !w.too_large {
                w.text.push_str(chunk);
            }
        }
    }

    fn proposal(&self, w: &Writing) -> Response<Entry> {
        if w.too_large || private(&w.path) || has_secret(&w.text) || w.text.contains('\0') {
            return Err(UNSUPPORTED.into());
        }
        let before = self.base.before(&w.path)?;
        let start = w.at_start.as_ref().ok_or(UNSUPPORTED)?.as_ref();
        let prior = self.journal.entry(&w.path).ok();
        if prior.is_some_and(|e| e.reason.is_some()) {
            return Err(UNSUPPORTED.into());
        }
        // A provider can replay or revise a streamed block before asking for
        // permission. A proposal that never landed isn't the next edit's base.
        // Only fall back when the actual bytes still match the turn's baseline.
        let prior = prior.filter(|e| !e.pending || start != before.as_ref());
        let base = match prior {
            Some(e) => e.expected(),
            None => before.as_ref(),
        };
        let changed = normalized(&w.text);
        let text = match w.old.as_deref() {
            None => changed,
            Some("") if base.is_none() => changed,
            Some(old) => {
                let original = normalized(&base.ok_or(UNSUPPORTED)?.text);
                if old.is_empty() || original.matches(old).take(2).count() != 1 {
                    return Err(UNSUPPORTED.into());
                }
                original.replacen(old, &changed, 1)
            }
        };
        if text.len() > FILE_LIMIT || has_secret(&text) {
            return Err(UNSUPPORTED.into());
        }
        if !match prior {
            Some(e) => e.matches(start),
            None => base == start,
        } && !start.is_some_and(|s| normalized(&s.text) == text)
        {
            // A human or another process changed this path before the tool started.
            return Err(CONFLICT.into());
        }
        let mode = base.map_or(0, |s| s.mode);
        Ok(Entry {
            path: w.path.clone(),
            before,
            original_after: Some(Snapshot { text, mode }),
            partial: None,
            restored: false,
            pending: true,
            reason: None,
        })
    }

    pub fn end_write(&mut self) {
        let Some(w) = self.writing.take() else {
            return;
        };
        let entry = self.proposal(&w).unwrap_or_else(|reason| Entry::unavailable(w.path, &reason));
        self.remember(entry);
    }

    pub fn tool(&mut self, name: &str, path: &str) {
        if path.is_empty() {
            if matches!(
                name.to_ascii_lowercase().as_str(),
                "shell" | "bash" | "powershell" | "write" | "edit" | "multiedit" | "notebookedit"
            ) {
                self.journal.incomplete = true;
                self.checkpoint();
            }
            return;
        }
        // The CLI sends the complete assistant message before content_block_stop.
        // Close this file's proposal first, or it would be marked unavailable.
        if matches!(name, "Write" | "Edit")
            && self.writing.as_ref().is_some_and(|w| key(&w.path) == key(path))
        {
            self.end_write();
        }
        if name == "edit" {
            // Codex reports its own file_change on completion, with no text
            // stream. Capture now, never by diffing the folder at turn end.
            let make = || -> Response<Entry> {
                Ok(Entry {
                    path: path.into(),
                    before: self.base.before(path)?,
                    original_after: current(&self.root, path)?,
                    partial: None,
                    pending: false,
                    reason: None,
                    restored: false,
                })
            };
            self.remember(make().unwrap_or_else(|reason| Entry::unavailable(path.into(), &reason)));
        } else if matches!(name, "Write" | "Edit" | "MultiEdit" | "NotebookEdit")
            && self.journal.index(path).is_none()
        {
            // Claude announced a tool but no complete proposal was available.
            self.remember(Entry::unavailable(path.into(), UNSUPPORTED));
        }
    }
    pub fn reject(&mut self, name: &str, path: &str) {
        if !matches!(name.to_ascii_lowercase().as_str(), "write" | "edit" | "multiedit" | "notebookedit") {
            return;
        }
        if self.writing.as_ref().is_some_and(|w| key(&w.path) == key(path)) {
            self.writing = None;
            return;
        }
        if let Some((last, _)) = &self.previous
            && key(last) == key(path)
            && let Some(i) = self.journal.index(path)
            && let Some((_, old)) = self.previous.take()
        {
            if let Some(at) = self.journal.steps.iter().rposition(|s| key(&s.path) == key(path)) {
                self.journal.steps.remove(at);
            }
            if let Some(old) = old {
                self.journal.entries[i] = old;
            } else {
                self.journal.entries.remove(i);
            }
            self.checkpoint();
        }
    }

    pub fn finish(mut self, thread: &str) -> Response<Vec<String>> {
        if self.thread.as_deref().is_some_and(|t| t != thread) {
            return Err(NOT_FOUND.into());
        }
        self.end_write();
        let mut confirmed = Vec::new();
        self.journal.entries.retain_mut(|e| {
            if e.reason.is_some() {
                return true;
            }
            if let Ok(actual) = current(&self.root, &e.path) {
                if actual == e.before {
                    return false;
                }
                if e.matches(actual.as_ref()) {
                    if e.pending {
                        e.original_after = actual;
                        e.pending = false;
                    }
                    confirmed.push(e.path.clone());
                }
            }
            true
        });
        // Without a file that changed there is nothing to watch or to go back to.
        let kept: HashSet<_> =
            self.journal.entries.iter().filter(|e| e.reason.is_none()).map(|e| key(&e.path)).collect();
        self.journal.steps.retain(|s| kept.contains(&key(&s.path)));
        self.persist(thread)?;
        // Format only verified agent output, with the same race checks as undo. Persist the final
        // snapshot in the same turn so replay and undo refer to exactly what is on disk.
        if self.tidy.trim || self.tidy.final_line {
            for path in &confirmed {
                let Some(i) = self.journal.index(path) else { continue };
                let Some(before) = self.journal.entries[i].original_after.as_ref() else { continue };
                let Some(text) = self.tidy.apply(path, &before.text) else {
                    continue;
                };
                let after = Snapshot { text, mode: before.mode };
                install(&self.root, path, Some(before), Some(&after))?;
                self.journal.entries[i].original_after = Some(after.clone());
                if let Some(step) = self.journal.steps.iter_mut().rev().find(|s| s.path == *path) {
                    step.after = Some(after);
                }
                self.persist(thread)?;
            }
        }
        Ok(confirmed)
    }
}

fn ids(dir: &Path) -> Response<Vec<String>> {
    let items = match fs::read_dir(dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        v => v.map_err(|_| NOT_FOUND)?,
    };
    let mut ids = Vec::new();
    for item in items {
        let p = item.map_err(|_| NOT_FOUND)?.path();
        if p.extension().is_some_and(|e| e == "json")
            && let Some(id) = p.file_stem().and_then(|s| s.to_str()).filter(|s| valid_id(s))
        {
            ids.push(id.to_owned());
        }
    }
    Ok(ids)
}

pub fn list(data: &Path, root: &Path, workspace: &str, thread: &str) -> Response<Vec<Turn>> {
    let dir = directory(data, workspace, thread)?;
    let mut turns = Vec::new();
    for id in ids(&dir)? {
        let journal = Journal::read(&dir, root, &id)?;
        let files: Vec<_> = journal.entries.iter().map(|e| e.change(root)).collect();
        let incomplete = journal.incomplete || files.iter().any(|f| f.status == "unavailable");
        turns.push(Turn { id, at: journal.at, incomplete, files, steps: journal.steps.len() });
    }
    turns.sort_by_key(|t| std::cmp::Reverse(t.at));
    Ok(turns)
}

pub fn replay(data: &Path, root: &Path, workspace: &str, thread: &str, turn: &str) -> Response<Replay> {
    let journal = Journal::read(&directory(data, workspace, thread)?, root, turn)?;
    let steps = journal.steps.iter().map(|s| Mark { seq: s.seq, path: s.path.clone() }).collect();
    Ok(Replay { steps, cut: journal.cut })
}

impl Journal {
    /// The file after the first `count` writes of the turn, with the line endings it has on disk.
    fn after(&self, entry: &Entry, count: usize) -> Option<Snapshot> {
        let id = key(&entry.path);
        let Some(step) = self.steps[..count].iter().rev().find(|s| key(&s.path) == id) else {
            return entry.before.clone();
        };
        let like = entry.before.as_ref().or(entry.original_after.as_ref());
        step.after.clone().map(|mut s| {
            if let Some(like) = like {
                if like.text.contains("\r\n") && !s.text.contains("\r\n") {
                    s.text = s.text.replace('\n', "\r\n");
                }
                if like.text.starts_with('\u{feff}') && !s.text.starts_with('\u{feff}') {
                    s.text.insert(0, '\u{feff}');
                }
                s.mode = like.mode;
            }
            // The last write is the file itself, byte by byte.
            match &entry.original_after {
                Some(last) if normalized(&last.text) == normalized(&s.text) => last.clone(),
                _ => s,
            }
        })
    }
}

/// What one write of the turn changed.
pub fn frame(
    data: &Path,
    root: &Path,
    workspace: &str,
    thread: &str,
    turn: &str,
    step: usize,
) -> Response<Frame> {
    let journal = Journal::read(&directory(data, workspace, thread)?, root, turn)?;
    let entry = journal.entry(&journal.steps.get(step).ok_or(NOT_FOUND)?.path)?;
    if entry.reason.is_some() || private(&entry.path) {
        return Err(UNSUPPORTED.into());
    }
    let text = |count| journal.after(entry, count).map(|s| normalized(&s.text));
    Ok(Frame { before: text(step), after: text(step + 1) })
}

/// Leaves the files of the turn as they were after its first `count` writes. Every file is
/// checked before the first one is touched, and one changed since stops everything.
pub fn rewind(
    data: &Path,
    root: &Path,
    workspace: &str,
    thread: &str,
    turn: &str,
    count: usize,
) -> Response<Vec<String>> {
    let _guard = APPLY.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = directory(data, workspace, thread)?;
    let mut journal = Journal::read(&dir, root, turn)?;
    if count > journal.steps.len() {
        return Err(NOT_FOUND.into());
    }
    let mut plan = Vec::new();
    for (i, entry) in journal.entries.iter().enumerate().filter(|(_, e)| e.reason.is_none()) {
        let disk = current(root, &entry.path)?;
        let held = if entry.restored { disk == entry.before } else { entry.matches(disk.as_ref()) };
        if !held {
            return Err(format!("{} cambió después de este turno. No toqué ningún archivo.", entry.path));
        }
        let target = journal.after(entry, count);
        if target.is_none() && entry.before.is_some() && entry.original_after.is_some() {
            return Err(UNSUPPORTED.into());
        }
        if disk != target {
            plan.push((i, disk, target));
        }
    }
    let mut paths = Vec::new();
    for (i, disk, target) in plan {
        let entry = &mut journal.entries[i];
        install(root, &entry.path, disk.as_ref(), target.as_ref())?;
        if entry.pending {
            entry.original_after = disk;
            entry.pending = false;
        }
        entry.restored = target == entry.before;
        entry.partial = target.filter(|t| !entry.restored && Some(t) != entry.original_after.as_ref());
        paths.push(entry.path.clone());
        journal.save(&dir)?;
    }
    Ok(paths)
}

pub fn forget(data: &Path, workspace: &str, thread: &str) -> Response<()> {
    let _guard = APPLY.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = directory(data, workspace, thread)?;
    for id in ids(&dir)? {
        fs::remove_file(dir.join(format!("{id}.json"))).map_err(|_| IO)?;
    }
    let _ = fs::remove_dir(dir);
    Ok(())
}

// Build aligned lines with their original terminators. A line id always
// belongs to a specific revision. Trim common ends before bounded LCS work.
type Pair = (Option<usize>, Option<usize>);
fn aligned(before: &[&str], after: &[&str]) -> Option<Vec<Pair>> {
    if before.len().max(after.len()) > 30_000 {
        return None;
    }
    let start = before.iter().zip(after).take_while(|(a, b)| a == b).count();
    let tail =
        before[start..].iter().rev().zip(after[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    let a = &before[start..before.len() - tail];
    let b = &after[start..after.len() - tail];
    let width = b.len() + 1;
    let size = (a.len() + 1).checked_mul(width)?;
    if size > 3_000_000 {
        return None;
    }
    let mut lengths = vec![0u16; size];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            let pos = i * width + j;
            lengths[pos] = if a[i] == b[j] {
                lengths[pos + width + 1] + 1
            } else {
                lengths[pos + width].max(lengths[pos + 1])
            };
        }
    }
    let mut out: Vec<_> = (0..start).map(|i| (Some(i), Some(i))).collect();
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        let (ai, bj) = (i, j);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                break;
            }
            let pos = i * width + j;
            if j == b.len() || (i < a.len() && lengths[pos + width] >= lengths[pos + 1]) {
                i += 1;
            } else {
                j += 1;
            }
        }
        for k in 0..(i - ai).max(j - bj) {
            out.push(((ai + k < i).then_some(start + ai + k), (bj + k < j).then_some(start + bj + k)));
        }
        if i < a.len() && j < b.len() {
            out.push((Some(start + i), Some(start + j)));
            i += 1;
            j += 1;
        }
    }
    out.extend((0..tail).map(|k| (Some(before.len() - tail + k), Some(after.len() - tail + k))));
    Some(out)
}

fn lines(s: Option<&Snapshot>) -> Vec<&str> {
    s.map_or("", |s| s.text.as_str()).split_inclusive('\n').collect()
}
fn changed(pair: Pair, before: &[&str], after: &[&str]) -> bool {
    pair.0.map(|i| before[i]) != pair.1.map(|i| after[i])
}

fn revision(turn: &str, file: &Entry, after: Option<&Snapshot>) -> String {
    let mut hash = Sha256::new();
    hash.update(turn.as_bytes());
    hash.update(file.path.as_bytes());
    hash.update([0, file.restored as u8]);
    for snapshot in [file.before.as_ref(), after] {
        match snapshot {
            Some(s) => {
                hash.update([1]);
                hash.update(s.text.len().to_le_bytes());
                hash.update(s.text.as_bytes());
                hash.update(s.mode.to_le_bytes());
            }
            None => hash.update([0]),
        }
    }
    digest(hash.finalize())
}

pub fn preview(
    data: &Path,
    root: &Path,
    workspace: &str,
    thread: &str,
    turn: &str,
    path: &str,
) -> Response<Preview> {
    let journal = Journal::read(&directory(data, workspace, thread)?, root, turn)?;
    let entry = journal.entry(path)?;
    if entry.reason.is_some() || private(&entry.path) {
        return Err(UNSUPPORTED.into());
    }
    let confirmed = entry.pending.then(|| verify(root, entry).ok().flatten()).flatten();
    let expected = confirmed.as_ref().or(entry.expected());
    let before = lines(entry.before.as_ref());
    let after = lines(expected);
    let visible = aligned(&before, &after)
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .filter(|(_, pair)| changed(*pair, &before, &after))
        .map(|(id, (a, b))| Line { id, before_line: a.map(|x| x + 1), after_line: b.map(|x| x + 1) })
        .collect();
    Ok(Preview {
        before: entry.before.as_ref().map(|s| s.text.clone()),
        after: expected.map(|s| s.text.clone()),
        original_after: entry.original_after.as_ref().map(|s| s.text.clone()),
        revision: revision(turn, entry, expected),
        lines: visible,
    })
}

// Stage in the target directory. Never use an overwriting rename. When a
// writer won a race after validation, keep both their file and our backup.
fn install(root: &Path, path: &str, expected: Option<&Snapshot>, target: Option<&Snapshot>) -> Response<()> {
    let full = checked(root, path)?;
    let parent = full.parent().ok_or(IO)?;
    if !parent.is_dir() {
        if expected.is_some() || target.is_none() {
            return Err(CONFLICT.into());
        }
        // A provider may delete the last file in a folder and the folder itself.
        fs::create_dir_all(parent).map_err(|_| IO)?;
        checked(root, path)?;
    }
    let staged = if let Some(next) = target {
        let mut temp = tempfile::Builder::new().prefix(".covalos-").tempfile_in(parent).map_err(|_| IO)?;
        temp.write_all(next.text.as_bytes()).map_err(|_| IO)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            temp.as_file().set_permissions(fs::Permissions::from_mode(next.mode)).map_err(|_| IO)?;
        }
        temp.as_file().sync_all().map_err(|_| IO)?;
        Some(temp)
    } else {
        None
    };
    if current(root, path)?.as_ref() != expected {
        return Err(CONFLICT.into());
    }
    let parked = if expected.is_some() {
        let room = tempfile::Builder::new().prefix(".covalos-undo-").tempdir_in(parent).map_err(|_| IO)?;
        let parked = room.path().join("original");
        fs::rename(&full, &parked).map_err(|_| CONFLICT)?;
        // Disarm recursive cleanup immediately. If another program writes
        // the original handle we must never remove that unexpected content.
        let _ = room.keep();
        Some(parked)
    } else {
        None
    };
    let rescue = |backup: &Path| -> String {
        if fs::hard_link(backup, &full).is_ok() {
            let _ = fs::remove_file(backup);
            if let Some(d) = backup.parent() {
                let _ = fs::remove_dir(d);
            }
            CONFLICT.to_owned()
        } else {
            format!(
                "El archivo cambió durante la restauración. Conservé el original en {}.",
                backup.display()
            )
        }
    };
    if let Some(backup) = &parked
        && read_file(backup).ok().flatten().as_ref() != expected
    {
        return Err(rescue(backup));
    }
    if let Some(temp) = staged
        && temp.persist_noclobber(&full).is_err()
    {
        return Err(parked.as_deref().map_or_else(|| CONFLICT.to_owned(), rescue));
    }
    if let Some(backup) = parked {
        if read_file(&backup).ok().flatten().as_ref() != expected {
            return Err(rescue(&backup));
        }
        fs::remove_file(&backup).map_err(|_| IO)?;
        if let Some(d) = backup.parent() {
            let _ = fs::remove_dir(d);
        }
    }
    Ok(())
}

fn verify(root: &Path, file: &Entry) -> Response<Option<Snapshot>> {
    if file.restored || file.reason.is_some() {
        return Err(UNSUPPORTED.into());
    }
    let disk = current(root, &file.path)?;
    if !file.matches(disk.as_ref()) || disk == file.before {
        return Err(CONFLICT.into());
    }
    Ok(disk)
}

pub fn restore(
    data: &Path,
    root: &Path,
    workspace: &str,
    thread: &str,
    turn: &str,
    paths: &[String],
) -> Response<()> {
    let _guard = APPLY.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = directory(data, workspace, thread)?;
    let mut journal = Journal::read(&dir, root, turn)?;
    if paths.is_empty() || paths.len() > journal.entries.len() {
        return Err(NOT_FOUND.into());
    }
    // Validate the entire selection before changing the first file.
    let mut seen = HashSet::new();
    let mut selection = Vec::new();
    for path in paths {
        let i = journal.index(path).ok_or(NOT_FOUND)?;
        if !seen.insert(i) {
            return Err(NOT_FOUND.into());
        }
        selection.push((i, verify(root, &journal.entries[i])?));
    }
    for (i, actual) in selection {
        let file = &mut journal.entries[i];
        install(root, &file.path, actual.as_ref(), file.before.as_ref())?;
        file.restored = true;
        journal.save(&dir)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn restore_lines(
    data: &Path,
    root: &Path,
    workspace: &str,
    thread: &str,
    turn: &str,
    path: &str,
    version: &str,
    selected: &[usize],
) -> Response<()> {
    let _guard = APPLY.lock().unwrap_or_else(PoisonError::into_inner);
    let dir = directory(data, workspace, thread)?;
    let mut journal = Journal::read(&dir, root, turn)?;
    let i = journal.index(path).ok_or(NOT_FOUND)?;
    let entry = &mut journal.entries[i];
    let disk = verify(root, entry)?;
    if revision(turn, entry, disk.as_ref()) != version {
        return Err(CONFLICT.into());
    }
    let before = lines(entry.before.as_ref());
    let after = lines(disk.as_ref());
    let pairs = aligned(&before, &after).ok_or(LIMIT)?;
    if selected.is_empty() || selected.len() > pairs.len() {
        return Err(NOT_FOUND.into());
    }
    let mut chosen: HashSet<_> = selected.iter().copied().collect();
    if chosen.len() != selected.len() {
        return Err(NOT_FOUND.into());
    }
    let mut text = String::new();
    let mut complete = true;
    for (id, pair) in pairs.into_iter().enumerate() {
        let take = chosen.remove(&id);
        if take && !changed(pair, &before, &after) {
            return Err(NOT_FOUND.into());
        }
        if !take && changed(pair, &before, &after) {
            complete = false;
        }
        let row = if take { pair.0.map(|n| before[n]) } else { pair.1.map(|n| after[n]) };
        if let Some(row) = row {
            if !text.is_empty() && !text.ends_with('\n') {
                return Err("Seleccioná también la línea contigua para conservar el salto de línea.".into());
            }
            text.push_str(row);
        }
    }
    if !chosen.is_empty() {
        return Err(NOT_FOUND.into());
    }
    if text.len() > FILE_LIMIT || has_secret(&text) {
        return Err(UNSUPPORTED.into());
    }
    let replacement = if complete {
        entry.before.clone()
    } else {
        Some(Snapshot { text, mode: disk.as_ref().or(entry.before.as_ref()).map_or(0, |s| s.mode) })
    };
    install(root, &entry.path, disk.as_ref(), replacement.as_ref())?;
    if entry.pending {
        entry.original_after = disk;
        entry.pending = false;
    }
    if complete {
        entry.restored = true;
    } else {
        entry.partial = replacement;
    }
    journal.save(&dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        _temp: tempfile::TempDir,
        data: PathBuf,
        root: PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().join("project");
            fs::create_dir(&root).unwrap();
            let root = files::root(&root).unwrap();
            Self { data: temp.path().join("data"), root, _temp: temp }
        }
        fn start(&self) -> Checkpoint {
            let mut cp = Checkpoint::begin(&self.data, &self.root, "w").unwrap();
            cp.attach("t");
            cp
        }
        fn put(&self, path: &str, text: &str) {
            fs::write(self.root.join(path), text).unwrap();
        }
        fn get(&self, path: &str) -> String {
            fs::read_to_string(self.root.join(path)).unwrap()
        }
        fn turn(&self) -> Turn {
            list(&self.data, &self.root, "w", "t").unwrap().remove(0)
        }
        fn restore(&self, turn: &Turn, paths: &[&str]) -> Response<()> {
            restore(
                &self.data,
                &self.root,
                "w",
                "t",
                &turn.id,
                &paths.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            )
        }
        fn preview(&self, turn: &Turn, path: &str) -> Preview {
            preview(&self.data, &self.root, "w", "t", &turn.id, path).unwrap()
        }
        fn undo_lines(&self, turn: &Turn, path: &str, p: &Preview, selected: &[usize]) -> Response<()> {
            restore_lines(&self.data, &self.root, "w", "t", &turn.id, path, &p.revision, selected)
        }
    }
    fn write(cp: &mut Checkpoint, path: &str, old: Option<&str>, new: &str) {
        cp.write(path, old);
        for text in new.split_inclusive('\n') {
            cp.text(text);
        }
        cp.end_write();
        cp.tool(if old.is_some() { "Edit" } else { "Write" }, path);
    }

    #[test]
    fn tidy_only_formats_confirmed_output_and_keeps_undo_and_markdown() {
        let f = Fixture::new();
        let old = "\u{feff}let a = 1;\r\n";
        f.put("a.ts", old);
        f.put("b.ts", "uno\n");
        let mut cp = f.start();
        cp.tidy = Tidy { trim: true, final_line: true };
        f.put("a.ts", "\u{feff}let a = 2;   \r\n// ok  ");
        cp.tool("edit", "a.ts");
        f.put("b.ts", "dos   ");
        cp.tool("edit", "b.ts");
        f.put("b.ts", "edición manual  ");
        f.put("readme.MD", "línea  \nsiguiente");
        cp.tool("edit", "readme.MD");
        let confirmed = cp.finish("t").unwrap();
        assert_eq!(confirmed, ["a.ts", "readme.MD"]);
        assert_eq!(f.get("a.ts"), "\u{feff}let a = 2;\r\n// ok\r\n");
        assert_eq!(f.get("readme.MD"), "línea  \nsiguiente\n");
        assert_eq!(f.get("b.ts"), "edición manual  ");
        f.restore(&f.turn(), &["a.ts", "readme.MD"]).unwrap();
        assert_eq!(f.get("a.ts"), old);
        assert!(!f.root.join("readme.MD").exists());
        assert_eq!(f.get("b.ts"), "edición manual  ");
    }

    #[test]
    fn entire_turn_preserves_preexisting_work_and_exact_bytes() {
        let f = Fixture::new();
        let original = "\u{feff}let n = 1;\r\n// edición local\r\n";
        f.put("a.ts", original);
        f.put("keep.ts", "no tocar");
        f.put("old.md", "sin salto final");
        let mut cp = f.start();
        write(&mut cp, "a.ts", Some("n = 1"), "n = 2");
        f.put("a.ts", "\u{feff}let n = 2;\r\n// edición local\r\n");
        write(&mut cp, "new.rs", None, "fn f() {}\n");
        f.put("new.rs", "fn f() {}\r\n");
        fs::remove_file(f.root.join("old.md")).unwrap();
        cp.tool("edit", "old.md");
        f.put("keep.ts", "edición manual paralela");
        cp.tool("Read", "keep.ts");
        cp.finish("t").unwrap();
        let t = f.turn();
        assert_eq!(t.files.len(), 3);
        assert!(t.files.iter().all(|c| c.status == "ready"));
        assert!(!t.incomplete);
        f.restore(&t, &["a.ts", "new.rs", "old.md"]).unwrap();
        assert_eq!(f.get("a.ts"), original);
        assert_eq!(f.get("old.md"), "sin salto final");
        assert!(!f.root.join("new.rs").exists());
        assert_eq!(f.get("keep.ts"), "edición manual paralela");
        assert!(f.turn().files.iter().all(|c| c.status == "restored"));
        f.put("new.rs", "fn f() {}\r\n");
        assert!(f.restore(&t, &["new.rs"]).is_err(), "no stale undo after manual recreation");
    }

    #[test]
    fn every_write_can_be_watched_and_gone_back_to() {
        let f = Fixture::new();
        f.put("a.txt", "uno\r\ndos\r\n");
        let mut cp = f.start();
        cp.write("a.txt", Some("dos"));
        cp.text("DOS");
        cp.end_write();
        f.put("a.txt", "uno\r\nDOS\r\n");
        cp.place("a.txt", 3);
        write(&mut cp, "b.txt", None, "b\n");
        f.put("b.txt", "b\n");
        cp.place("b.txt", 4);
        cp.write("a.txt", Some("uno"));
        cp.text("UNO");
        cp.end_write();
        f.put("a.txt", "UNO\r\nDOS\r\n");
        cp.place("a.txt", 5);
        // A write the person refused never happened.
        cp.write("a.txt", Some("DOS"));
        cp.text("NO");
        cp.end_write();
        cp.reject("Edit", "a.txt");
        cp.finish("t").unwrap();
        let turn = f.turn();
        assert_eq!(turn.steps, 3);
        let marks = replay(&f.data, &f.root, "w", "t", &turn.id).unwrap();
        assert_eq!(marks.steps.iter().map(|m| (m.seq, m.path.as_str())).collect::<Vec<_>>(), [
            (3, "a.txt"),
            (4, "b.txt"),
            (5, "a.txt")
        ]);
        let last = frame(&f.data, &f.root, "w", "t", &turn.id, 2).unwrap();
        assert_eq!((last.before.as_deref(), last.after.as_deref()), (Some("uno\nDOS\n"), Some("UNO\nDOS\n")));
        let go = |n| rewind(&f.data, &f.root, "w", "t", &turn.id, n);
        // Back, to the start and forward again, with the line endings of the file.
        assert_eq!(go(1).unwrap().len(), 2);
        assert_eq!(f.get("a.txt"), "uno\r\nDOS\r\n");
        assert!(!f.root.join("b.txt").exists());
        go(0).unwrap();
        assert_eq!(f.get("a.txt"), "uno\r\ndos\r\n");
        go(3).unwrap();
        assert_eq!((f.get("a.txt"), f.get("b.txt")), ("UNO\r\nDOS\r\n".into(), "b\n".into()));
        assert!(go(3).unwrap().is_empty());
        go(1).unwrap();
        // The rest of the undo still works from an intermediate state.
        f.restore(&f.turn(), &["a.txt"]).unwrap();
        assert_eq!(f.get("a.txt"), "uno\r\ndos\r\n");
        // One later edit stops everything, even the files that did not change.
        go(3).unwrap();
        f.put("b.txt", "mío\n");
        assert!(go(0).unwrap_err().contains("b.txt"));
        assert_eq!(f.get("a.txt"), "UNO\r\nDOS\r\n");
    }

    #[test]
    fn conflicts_block_the_whole_selection_and_later_changes_survive() {
        let f = Fixture::new();
        f.put("b", "antes");
        let mut cp = f.start();
        f.put("a", "creado");
        cp.tool("edit", "a");
        f.put("b", "editado");
        cp.tool("edit", "b");
        f.put("b", "la persona siguió escribiendo");
        cp.finish("t").unwrap();
        let t = f.turn();
        assert_eq!(t.files[1].status, "conflict");
        for paths in [&["a", "b"][..], &["a", "a"], &["a", "../file"], &[]] {
            assert!(f.restore(&t, paths).is_err());
            assert_eq!(f.get("a"), "creado");
        }
        assert_eq!(f.get("b"), "la persona siguió escribiendo");
        f.restore(&t, &["a"]).unwrap();
        assert!(!f.root.join("a").exists());
        assert!(f.restore(&t, &["b"]).is_err());
    }

    #[test]
    fn recovery_only_offers_confirmed_proposals_even_without_finish() {
        let f = Fixture::new();
        let mut cp = f.start();
        write(&mut cp, "a", None, "luma");
        write(&mut cp, "b", None, "luma");
        write(&mut cp, "other", None, "denegado");
        cp.reject("Write", "other");
        f.put("a", "luma");
        f.put("b", "otra persona");
        drop(cp);
        let t = f.turn();
        assert_eq!(t.files.len(), 2);
        assert_eq!(t.files[1].status, "conflict");
        f.restore(&t, &["a"]).unwrap();
        assert_eq!(f.get("b"), "otra persona");
        assert!(f.restore(&t, &["b"]).is_err());
    }

    #[test]
    fn replay_before_permission_uses_the_unchanged_disk_and_never_a_third_version() {
        let f = Fixture::new();
        f.put("b", "old\r\n");
        let mut cp = f.start();
        for text in ["draft", "approved"] {
            write(&mut cp, "a", None, text);
            write(&mut cp, "b", Some("old"), text);
        }
        f.put("a", "approved");
        f.put("b", "approved\r\n");
        write(&mut cp, "c", None, "draft");
        f.put("c", "other");
        write(&mut cp, "c", None, "proposed");
        cp.finish("t").unwrap();
        let t = f.turn();
        assert_eq!(t.files[0].status, "ready");
        assert_eq!(t.files[1].status, "ready");
        assert!(f.restore(&t, &["c"]).is_err());
        f.restore(&t, &["a", "b"]).unwrap();
        assert!(!f.root.join("a").exists());
        assert_eq!(f.get("b"), "old\r\n");
        assert_eq!(f.get("c"), "other");
    }

    #[test]
    fn repeated_edits_and_rejected_retry_preserve_the_first_baseline() {
        let f = Fixture::new();
        f.put("a", "A");
        let mut cp = f.start();
        write(&mut cp, "a", Some("A"), "B");
        f.put("a", "B");
        write(&mut cp, "a", Some("B"), "C");
        cp.reject("Edit", "a");
        write(&mut cp, "a", Some("B"), "D");
        f.put("a", "D");
        cp.finish("t").unwrap();
        let t = f.turn();
        assert_eq!(t.files.len(), 1);
        f.restore(&t, &["a"]).unwrap();
        assert_eq!(f.get("a"), "A");
    }

    #[test]
    fn partial_undo_is_revision_bound_and_replay_keeps_the_original_result() {
        let f = Fixture::new();
        f.put("a", "one\ntwo\nthree\nfour\n");
        let mut cp = f.start();
        let written = "ONE\ntwo\n3\n3.5\nfour\n";
        f.put("a", written);
        cp.tool("edit", "a");
        cp.finish("t").unwrap();
        let t = f.turn();
        let p = f.preview(&t, "a");
        assert_eq!(p.lines.len(), 3);
        assert_eq!(p.lines[2].before_line, None);
        assert_eq!(p.lines[2].after_line, Some(4));
        assert!(f.undo_lines(&t, "a", &p, &[1]).is_err(), "unchanged line");
        assert!(f.undo_lines(&t, "a", &p, &[0, 0]).is_err());
        f.undo_lines(&t, "a", &p, &[p.lines[2].id, p.lines[1].id]).unwrap();
        assert_eq!(f.get("a"), "ONE\ntwo\nthree\nfour\n");
        assert!(f.undo_lines(&t, "a", &p, &[0]).is_err(), "stale revision");
        let next = f.preview(&t, "a");
        assert_eq!(next.original_after.as_deref(), Some(written));
        assert_eq!(next.lines.len(), 1);
        f.restore(&t, &["a"]).unwrap();
        assert_eq!(f.get("a"), "one\ntwo\nthree\nfour\n");
    }

    #[test]
    fn partial_undo_of_pending_write_preserves_unselected_line_endings() {
        let f = Fixture::new();
        f.put("a", "one\r\ntwo\r\n");
        let mut cp = f.start();
        write(&mut cp, "a", None, "ONE\nTWO\n");
        f.put("a", "ONE\r\nTWO\r\n");
        drop(cp);

        let t = f.turn();
        let p = f.preview(&t, "a");
        assert_eq!(p.after.as_deref(), Some("ONE\r\nTWO\r\n"));
        f.put("a", "ONE\nTWO\n");
        assert!(f.undo_lines(&t, "a", &p, &[p.lines[0].id]).is_err());
        f.put("a", "ONE\r\nTWO\r\n");
        f.undo_lines(&t, "a", &p, &[p.lines[0].id]).unwrap();
        assert_eq!(f.get("a"), "one\r\nTWO\r\n");
    }

    #[test]
    fn partial_create_delete_and_recreate_preserve_the_remaining_lines() {
        let f = Fixture::new();
        f.put("old", "first\nlast");
        let mut cp = f.start();
        fs::remove_file(f.root.join("old")).unwrap();
        cp.tool("edit", "old");
        f.put("new", "alpha\nbeta");
        cp.tool("edit", "new");
        cp.finish("t").unwrap();
        let t = f.turn();
        let first = f.preview(&t, "old");
        f.undo_lines(&t, "old", &first, &[0]).unwrap();
        assert_eq!(f.get("old"), "first\n");
        let created = f.preview(&t, "new");
        f.undo_lines(&t, "new", &created, &[1]).unwrap();
        assert_eq!(f.get("new"), "alpha\n");
        f.restore(&t, &["new", "old"]).unwrap();
        assert_eq!(f.get("old"), "first\nlast");
        assert!(!f.root.join("new").exists());
    }

    #[test]
    fn sensitive_ignored_oversized_and_unattributed_content_is_never_saved() {
        let f = Fixture::new();
        f.put(".gitignore", "ignored/\n");
        fs::create_dir(f.root.join("ignored")).unwrap();
        f.put("ignored/hidden", "private-before");
        f.put(".env", "private-before");
        f.put("large", &"x".repeat(FILE_LIMIT + 1));
        let mut cp = f.start();
        for path in [".env", "ignored/hidden", "large", "config"] {
            f.put(path, if path == "config" { "api_key = \"private-after\"" } else { "private-after" });
            cp.tool("edit", path);
        }
        cp.tool("Bash", "");
        cp.finish("t").unwrap();
        let t = f.turn();
        assert!(t.incomplete);
        assert_eq!(t.files.len(), 4);
        assert!(t.files.iter().all(|e| e.status == "unavailable"));
        let saved =
            fs::read_to_string(directory(&f.data, "w", "t").unwrap().join(format!("{}.json", t.id))).unwrap();
        assert!(!saved.contains("private-"));
        for change in t.files.iter() {
            assert!(preview(&f.data, &f.root, "w", "t", &t.id, &change.path).is_err());
            assert!(f.restore(&t, &[&change.path]).is_err());
        }
    }

    #[test]
    fn history_is_scoped_and_rejects_invalid_targets() {
        let f = Fixture::new();
        let other = Fixture::new();
        let mut cp = f.start();
        f.put("a", "new");
        cp.tool("edit", "a");
        cp.finish("t").unwrap();
        let t = f.turn();
        assert!(list(&f.data, &f.root, "other", "t").unwrap().is_empty());
        assert!(list(&f.data, &f.root, "w", "other").unwrap().is_empty());
        assert!(list(&f.data, &other.root, "w", "t").is_err());
        assert!(preview(&f.data, &f.root, "w", "t", "../../bad", "a").is_err());
        for invalid in [
            "../x",
            "a/../x",
            "a/./x",
            ".git/logs",
            "./x",
            "dir//x",
            "a:b",
            "a\\b",
            "aux.txt",
            "CON",
            "file.",
        ] {
            assert!(!valid(invalid), "{invalid}");
        }
        forget(&f.data, "w", "other").unwrap();
        assert_eq!(t.id, f.turn().id);
        forget(&f.data, "w", "t").unwrap();
        assert!(list(&f.data, &f.root, "w", "t").unwrap().is_empty());
        assert_eq!(f.get("a"), "new");
    }
}
