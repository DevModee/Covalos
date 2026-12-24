//! Blast-radius leases. Only native code can mint a lease. Its paths, deadlines
//! and remaining budgets never come back from the webview or the CLI.
use super::{
    Result, paths,
    plans::{Feature, Plan},
};
use cap_std::fs::Dir;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const DENY: &str = "El contrato de la tarea no autoriza esta acción.";
const EXPIRED: &str = "El contrato venció o se revocó.";
const LIMIT: &str = "La acción excede el límite acordado.";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Check {
    Typecheck,
    Lint,
    Test,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cli {
    ClaudeCode,
    Codex,
    #[serde(rename = "opencode")]
    OpenCode,
    Terminal,
}

/// Fixed execution verbs. No untrusted shell string, executable, flags or cwd.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Execution {
    Verify(Check),
    Propose(Cli),
}

pub struct Rules {
    pub files: Vec<String>,
    pub executions: Vec<Execution>,
    pub max_files: usize,
    pub max_bytes: usize,
    pub max_runs: u16,
    pub lifetime: Duration,
}

pub struct Lease {
    root: PathBuf,
    directory: Dir,
    expires: Instant,
    revoked: AtomicBool,
    rules: Rules,
    // Captured on issue. None grants creation of a missing file only.
    revisions: BTreeMap<String, Option<String>>,
    changed: BTreeSet<String>,
    bytes: usize,
    runs: u16,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub changed: Vec<String>,
    pub bytes: usize,
    pub runs: u16,
}

impl Lease {
    pub fn issue(plan: Plan, root: &Path, rules: Rules) -> Result<Self> {
        plan.require(Feature::BlastRadius)?;
        if rules.lifetime.is_zero()
            || rules.lifetime > Duration::from_secs(3600)
            || rules.max_files > 64
            || rules.files.len() > 64
            || rules.max_bytes > 8 * paths::MAX_FILE
            || rules.max_runs > 100
            || rules.executions.len() > 8
        {
            return Err(LIMIT.into());
        }
        let root = paths::canonical(root)?;
        let directory = paths::open_dir(&root)?;
        let mut revisions = BTreeMap::new();
        let mut names = BTreeSet::new();
        for path in &rules.files {
            paths::check_source(path)?;
            if !names.insert(path.to_lowercase()) {
                return Err(DENY.into());
            }
            let (parent, name) = paths::parent(&directory, path)?;
            let bytes = paths::read(&parent, name, paths::MAX_FILE)?;
            if bytes.as_ref().is_some_and(|b| b.contains(&0) || std::str::from_utf8(b).is_err()) {
                return Err("El contrato admite solo archivos de texto UTF-8.".into());
            }
            revisions.insert(path.clone(), bytes.as_deref().map(paths::hash));
        }
        Ok(Self {
            root,
            directory,
            expires: Instant::now() + rules.lifetime,
            revoked: AtomicBool::new(false),
            rules,
            revisions,
            changed: BTreeSet::new(),
            bytes: 0,
            runs: 0,
        })
    }

    pub fn revoke(&self) {
        self.revoked.store(true, Ordering::Release);
    }

    pub fn usage(&self) -> Usage {
        Usage { changed: self.changed.iter().cloned().collect(), bytes: self.bytes, runs: self.runs }
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn remaining(&self) -> Result<Duration> {
        if self.revoked.load(Ordering::Acquire) {
            return Err(EXPIRED.into());
        }
        self.expires
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or_else(|| EXPIRED.into())
    }

    pub(crate) fn allowed(&self, action: Execution) -> Result<()> {
        self.remaining()?;
        if !self.rules.executions.contains(&action) {
            return Err(DENY.into());
        }
        if self.runs >= self.rules.max_runs {
            return Err(LIMIT.into());
        }
        Ok(())
    }

    /// Reserve immediately before spawn. A failed process still costs one run.
    pub(crate) fn reserve(&mut self, action: Execution) -> Result<Duration> {
        self.allowed(action)?;
        self.runs += 1;
        self.remaining()
    }

    pub fn original(&self, path: &str) -> Result<Option<String>> {
        self.remaining()?;
        let expected = self.revisions.get(path).ok_or(DENY)?;
        let (parent, name) = paths::parent(&self.directory, path)?;
        let bytes = paths::read(&parent, name, paths::MAX_FILE)?;
        if &bytes.as_deref().map(paths::hash) != expected {
            return Err("conflict".into());
        }
        bytes.map(|b| String::from_utf8(b).map_err(|_| DENY.into())).transpose()
    }

    /// Charge the full replacement, including repeated writes to the same file.
    /// The &mut receiver serializes the budget check, write and receipt.
    pub fn write(&mut self, path: &str, text: &str) -> Result<String> {
        self.write_while(path, text, &|| true)
    }

    pub(super) fn write_while(
        &mut self,
        path: &str,
        text: &str,
        active: &dyn Fn() -> bool,
    ) -> Result<String> {
        if !active() {
            return Err("stale".into());
        }
        self.remaining()?;
        let expected = self.revisions.get(path).ok_or(DENY)?;
        if text.contains('\0')
            || text.len() > paths::MAX_FILE
            || (!self.changed.contains(path) && self.changed.len() >= self.rules.max_files)
            || self.bytes.saturating_add(text.len()) > self.rules.max_bytes
        {
            return Err(LIMIT.into());
        }
        let (dir, name) = paths::parent(&self.directory, path)?;
        self.remaining()?;
        let revision = paths::publish(&dir, name, expected.as_deref(), text.as_bytes(), || {
            self.remaining()?;
            if active() { Ok(()) } else { Err("stale".into()) }
        })?;
        self.revisions.insert(path.into(), Some(revision.clone()));
        self.changed.insert(path.into());
        self.bytes += text.len();
        Ok(revision)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn rules() -> Rules {
        Rules {
            files: vec!["a".into(), "b".into()],
            max_files: 1,
            max_bytes: 6,
            executions: vec![Execution::Verify(Check::Lint)],
            max_runs: 1,
            lifetime: Duration::from_secs(60),
        }
    }

    #[test]
    fn deny_before_write_or_spawn_and_charge_only_allowed_work() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(Lease::issue(Plan::Plus, root, rules()).is_err());
        let mut lease = Lease::issue(Plan::Pro, root, rules()).unwrap();
        assert_eq!(lease.write("x", "X"), Err(DENY.into()));
        assert_eq!(lease.write("../a", "X"), Err(DENY.into()));
        assert_eq!(lease.write("a", "demasiado"), Err(LIMIT.into()));
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
        lease.write("a", "hola").unwrap();
        assert_eq!(lease.write("b", "B"), Err(LIMIT.into()));
        lease.write("a", "ñ").unwrap();
        assert_eq!(lease.write("a", "x"), Err(LIMIT.into()));
        assert_eq!(fs::read_to_string(root.join("a")).unwrap(), "ñ");
        assert_eq!(lease.usage().bytes, 6);
        assert_eq!(lease.usage().changed, ["a"]);
        assert!(!root.join("b").exists());
        assert!(lease.reserve(Execution::Propose(Cli::ClaudeCode)).is_err());
        assert!(lease.reserve(Execution::Verify(Check::Test)).is_err());
        assert_eq!(lease.usage().runs, 0);
        lease.reserve(Execution::Verify(Check::Lint)).unwrap();
        assert!(lease.reserve(Execution::Verify(Check::Lint)).is_err());
    }

    #[test]
    fn drift_expiry_revocation_and_aliases_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("a"), "local").unwrap();
        let mut lease = Lease::issue(Plan::Pro, root, rules()).unwrap();
        fs::write(root.join("a"), "concurrente").unwrap();
        assert_eq!(lease.write("a", "X"), Err("conflict".into()));
        assert_eq!(fs::read_to_string(root.join("a")).unwrap(), "concurrente");
        assert_eq!(lease.usage().bytes, 0);
        lease.revoke();
        assert_eq!(lease.write("b", "X"), Err(EXPIRED.into()));
        let mut expired = Lease::issue(Plan::Pro, root, rules()).unwrap();
        expired.expires = Instant::now();
        assert_eq!(expired.write("a", "Y"), Err(EXPIRED.into()));
        assert!(expired.reserve(Execution::Verify(Check::Lint)).is_err());
        for bad in [".git/config", ".env", "a:alternate", "../x", "A"] {
            assert!(
                Lease::issue(Plan::Pro, root, Rules { files: vec!["a".into(), bad.into()], ..rules() })
                    .is_err()
            );
        }
    }

    #[test]
    fn changed_parent_must_not_redirect_a_grant() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("src")).unwrap();
        let mut lease =
            Lease::issue(Plan::Pro, root, Rules { files: vec!["src/new.txt".into()], ..rules() }).unwrap();
        fs::rename(root.join("src"), root.join("old")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("old"), root.join("src")).unwrap();
        #[cfg(windows)]
        {
            // On hosts without developer mode the directory stays missing.
            let _ = std::os::windows::fs::symlink_dir(root.join("old"), root.join("src"));
        }
        assert!(lease.write("src/new.txt", "oops").is_err());
        assert!(!root.join("old/new.txt").exists());
    }
}
