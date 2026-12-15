//! Git operations for lateral agents with worktrees under a dedicated root.

use crate::{Error, Result, process::isolated};
use covalos_agents::SessionId;
use std::{
    collections::HashSet,
    ffi::OsString,
    fs,
    io::ErrorKind,
    path::{Component, Path, PathBuf},
    process::{Command, Output},
};

const BRANCH_PREFIX: &str = "covalos/agent-";
const DIFF_ARGS: &[&str] = &[
    "diff",
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--no-relative",
    "--ignore-submodules=none",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeHandle {
    path: PathBuf,
    branch: String,
    base_commit: String,
}

impl WorktreeHandle {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn branch(&self) -> &str {
        &self.branch
    }

    pub fn base_commit(&self) -> &str {
        &self.base_commit
    }
}

/// A registered lateral worktree. Stale entries can outlive their directories.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeInfo {
    pub path: PathBuf,
    pub branch: String,
    pub head: String,
    pub locked: bool,
    pub prunable: bool,
}

/// Review of two pinned commits. Git may write objects during the check, but
/// leaves refs, indexes and checked-out files alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergePreview {
    pub base_commit: String,
    pub agent_commit: String,
    pub diff_stat: String,
    pub diff_patch: String,
    pub has_conflicts: bool,
    pub merge_output: String,
}

#[derive(Debug)]
pub struct WorktreeManager {
    repo: PathBuf,
    common_dir: PathBuf,
    root: PathBuf,
}

impl WorktreeManager {
    /// Uses a dedicated root outside this repository's checked-out worktrees.
    /// Creates the root if needed.
    pub fn new(repo: impl AsRef<Path>, root: impl AsRef<Path>) -> Result<Self> {
        reject_traversal(repo.as_ref())?;
        reject_traversal(root.as_ref())?;
        let repo = fs::canonicalize(repo)?;
        if !checked(git(&repo, &["rev-parse", "--show-prefix"]).output()?)?
            .trim()
            .is_empty()
            || checked(git(&repo, &["rev-parse", "--is-inside-work-tree"]).output()?)?.trim()
                != "true"
        {
            return Err(Error::Invalid(format!(
                "expected a Git worktree root at {}",
                repo.display()
            )));
        }
        let common_dir = common_dir(&repo)?;
        let root = resolve_root(&std::path::absolute(root)?)?;
        for record in registrations(&repo)? {
            if let Some(path) = record.path
                && let Ok(path) = fs::canonicalize(path)
                && root.starts_with(&path)
            {
                return Err(Error::Invalid(format!(
                    "lateral worktree root is inside {}",
                    path.display()
                )));
            }
        }
        fs::create_dir_all(&root)?;
        let manager = Self {
            repo,
            common_dir,
            root,
        };
        manager.check_root()?;
        Ok(manager)
    }

    pub fn create_worktree(&self, slug: &str, base_ref: &str) -> Result<WorktreeHandle> {
        self.check_root()?;
        let slug = SessionId::new(slug)?;
        let branch = format!("{BRANCH_PREFIX}{slug}");
        let path = self.root.join(format!("agent-{slug}"));
        if child_exists(&path)? {
            return Err(Error::Duplicate(path.display().to_string()));
        }
        let base_commit = resolve_commit(&self.repo, base_ref)?;
        checked(
            git(&self.repo, &["worktree", "add", "-b", &branch, "--"])
                .arg(git_path(&path))
                .arg(&base_commit)
                .output()?,
        )?;
        Ok(WorktreeHandle {
            path,
            branch,
            base_commit,
        })
    }

    /// Lists registrations that match this manager's root and branch naming.
    pub fn list_worktrees(&self) -> Result<Vec<WorktreeInfo>> {
        self.check_root()?;
        let mut worktrees = Vec::new();
        for record in registrations(&self.repo)? {
            let (Some(path), Some(branch), Some(head)) = (record.path, record.branch, record.head)
            else {
                continue;
            };
            let Some(slug) = branch.strip_prefix(BRANCH_PREFIX) else {
                continue;
            };
            if SessionId::new(slug).is_err()
                || path.file_name() != Some(format!("agent-{slug}").as_ref())
            {
                continue;
            }
            reject_traversal(&path)?;
            let Some(parent) = path.parent() else {
                continue;
            };
            if !path.is_absolute() || !resolve_root(parent).is_ok_and(|parent| parent == self.root)
            {
                continue;
            }
            let path = self.root.join(format!("agent-{slug}"));
            worktrees.push(WorktreeInfo {
                path,
                branch,
                head,
                locked: record.locked,
                prunable: record.prunable,
            });
        }
        Ok(worktrees)
    }

    /// Shows tracked changes from the creation commit through the working tree.
    pub fn diff_stat(&self, worktree: &WorktreeHandle) -> Result<String> {
        self.check_worktree(worktree)?;
        diff(&worktree.path, &["--stat", &worktree.base_commit, "--"])
    }

    /// Shows tracked changes, including binary patches. Stage new files to
    /// include them in the diff.
    pub fn diff_patch(&self, worktree: &WorktreeHandle) -> Result<String> {
        self.check_worktree(worktree)?;
        diff(&worktree.path, &["--binary", &worktree.base_commit, "--"])
    }

    /// Counts changed paths, including new, untracked files Git does not ignore.
    pub fn changed_files(&self, worktree: &WorktreeHandle) -> Result<usize> {
        self.check_worktree(worktree)?;
        let tracked = git(&worktree.path, DIFF_ARGS)
            .args([
                "--name-only",
                "--no-renames",
                "-z",
                &worktree.base_commit,
                "--",
            ])
            .output()?;
        let untracked = git(
            &worktree.path,
            &["ls-files", "--others", "--exclude-standard", "-z"],
        )
        .output()?;
        if !tracked.status.success() {
            return Err(git_error(&tracked));
        }
        if !untracked.status.success() {
            return Err(git_error(&untracked));
        }
        // A staged deletion followed by recreation can appear in both outputs.
        Ok(tracked
            .stdout
            .split(|byte| *byte == 0)
            .chain(untracked.stdout.split(|byte| *byte == 0))
            .filter(|name| !name.is_empty())
            .collect::<HashSet<_>>()
            .len())
    }

    /// Removes a clean worktree or its stale registration and retains its branch.
    pub fn remove_worktree(&self, worktree: &WorktreeHandle) -> Result<()> {
        self.check_root()?;
        if worktree.path.parent() != Some(self.root.as_path()) {
            return Err(Error::Invalid(format!(
                "worktree is outside the lateral root: {}",
                worktree.path.display()
            )));
        }
        if child_exists(&worktree.path)? {
            self.check_worktree(worktree)?;
        } else if !self
            .list_worktrees()?
            .into_iter()
            .any(|entry| entry.path == worktree.path && entry.branch == worktree.branch)
        {
            return Ok(());
        }
        self.remove_registration(&worktree.path)
    }

    /// Removes missing, unlocked lateral worktree registrations. Uses targeted
    /// removal because Git's prune command applies to the entire repository.
    pub fn prune_stale(&self) -> Result<usize> {
        let mut removed = 0;
        for worktree in self.list_worktrees()? {
            if worktree.prunable && !worktree.locked && !child_exists(&worktree.path)? {
                self.remove_registration(&worktree.path)?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Checks a committed agent branch against the current target ref.
    /// Requires Git with support for `merge-tree --write-tree` (2.38 or later).
    pub fn merge_preview(
        &self,
        worktree: &WorktreeHandle,
        target_ref: &str,
    ) -> Result<MergePreview> {
        self.check_worktree(worktree)?;
        let status = checked(
            git(
                &worktree.path,
                &[
                    "--no-optional-locks",
                    "status",
                    "--porcelain=v1",
                    "-z",
                    "--untracked-files=all",
                    "--ignore-submodules=none",
                ],
            )
            .output()?,
        )?;
        if !status.is_empty() {
            return Err(Error::Invalid(format!(
                "commit changes in {} before reviewing its merge",
                worktree.path.display()
            )));
        }
        let base_commit = resolve_commit(&self.repo, target_ref)?;
        let agent_commit = resolve_commit(&worktree.path, "HEAD")?;
        let output = git(
            &self.repo,
            &["merge-tree", "--write-tree", &base_commit, &agent_commit],
        )
        .output()?;
        let has_conflicts = match output.status.code() {
            Some(0) => false,
            Some(1) => true,
            _ => return Err(git_error(&output)),
        };
        let range = format!("{base_commit}...{agent_commit}");
        Ok(MergePreview {
            base_commit,
            agent_commit,
            diff_stat: diff(&self.repo, &["--stat", &range, "--"])?,
            diff_patch: diff(&self.repo, &["--binary", &range, "--"])?,
            has_conflicts,
            merge_output: String::from_utf8_lossy(&output.stdout).into_owned(),
        })
    }

    fn check_root(&self) -> Result<()> {
        if resolve_root(&self.root)? != self.root {
            return Err(Error::Invalid(format!(
                "lateral worktree root moved: {}",
                self.root.display()
            )));
        }
        Ok(())
    }

    fn check_worktree(&self, worktree: &WorktreeHandle) -> Result<()> {
        if !self.list_worktrees()?.into_iter().any(|entry| {
            entry.path == worktree.path && entry.branch == worktree.branch && !entry.prunable
        }) {
            return Err(Error::NotFound(worktree.path.display().to_string()));
        }
        if !child_exists(&worktree.path)? || common_dir(&worktree.path)? != self.common_dir {
            return Err(Error::Invalid(format!(
                "invalid lateral worktree at {}",
                worktree.path.display()
            )));
        }
        let branch = checked(git(&worktree.path, &["symbolic-ref", "--quiet", "HEAD"]).output()?)?;
        if branch.trim_end() != format!("refs/heads/{}", worktree.branch) {
            return Err(Error::Invalid(format!(
                "unexpected branch at {}",
                worktree.path.display()
            )));
        }
        Ok(())
    }

    fn remove_registration(&self, path: &Path) -> Result<()> {
        checked(
            git(&self.repo, &["worktree", "remove", "--"])
                .arg(git_path(path))
                .output()?,
        )?;
        Ok(())
    }
}

fn reject_traversal(path: &Path) -> Result<()> {
    if path.components().any(|part| part == Component::ParentDir) {
        return Err(Error::Invalid(format!(
            "parent traversal in {}",
            path.display()
        )));
    }
    Ok(())
}

fn resolve_root(path: &Path) -> Result<PathBuf> {
    match fs::canonicalize(path) {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            let parent = path.parent().ok_or(error)?;
            let name = path
                .file_name()
                .ok_or_else(|| Error::Invalid(path.display().to_string()))?;
            Ok(resolve_root(parent)?.join(name))
        }
        Err(error) => Err(error.into()),
    }
}

fn child_exists(path: &Path) -> Result<bool> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    #[cfg(windows)]
    let is_redirected = {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    };
    #[cfg(not(windows))]
    let is_redirected = metadata.is_symlink();
    if is_redirected || !metadata.is_dir() {
        return Err(Error::Invalid(format!(
            "unsafe worktree path {}",
            path.display()
        )));
    }
    Ok(true)
}

fn git(dir: &Path, args: &[&str]) -> Command {
    let mut command = isolated("git", args);
    crate::process::own_group(&mut command);
    command.current_dir(dir);
    command
}

fn git_path(path: &Path) -> OsString {
    #[cfg(windows)]
    {
        use std::path::Prefix;
        let mut parts = path.components();
        if let Some(Component::Prefix(prefix)) = parts.next() {
            let mut normal = match prefix.kind() {
                Prefix::VerbatimDisk(drive) => PathBuf::from(format!("{}:", char::from(drive))),
                Prefix::VerbatimUNC(server, share) => {
                    let mut network = OsString::from(r"\\");
                    network.push(server);
                    network.push(r"\");
                    network.push(share);
                    PathBuf::from(network)
                }
                _ => return path.as_os_str().to_owned(),
            };
            normal.push(parts.as_path());
            return normal.into_os_string();
        }
    }
    path.as_os_str().to_owned()
}

fn common_dir(repo: &Path) -> Result<PathBuf> {
    let output = git(
        repo,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .output()?;
    if !output.status.success() {
        return Err(git_error(&output));
    }
    let path = output.stdout.strip_suffix(b"\n").unwrap_or(&output.stdout);
    fs::canonicalize(porcelain_path(path)?).map_err(Into::into)
}

fn resolve_commit(repo: &Path, reference: &str) -> Result<String> {
    if reference.is_empty() || reference.starts_with('-') {
        return Err(Error::Invalid(format!("invalid Git ref {reference:?}")));
    }
    let revision = format!("{reference}^{{commit}}");
    Ok(checked(
        git(
            repo,
            &["rev-parse", "--verify", "--end-of-options", &revision],
        )
        .output()?,
    )?
    .trim_end()
    .to_owned())
}

fn diff(dir: &Path, args: &[&str]) -> Result<String> {
    checked(git(dir, DIFF_ARGS).args(args).output()?)
}

fn checked(output: Output) -> Result<String> {
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    Err(git_error(&output))
}

fn git_error(output: &Output) -> Error {
    Error::Git(format!(
        "{}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}

#[derive(Default)]
struct Registration {
    path: Option<PathBuf>,
    branch: Option<String>,
    head: Option<String>,
    locked: bool,
    prunable: bool,
}

fn registrations(repo: &Path) -> Result<Vec<Registration>> {
    let output = git(repo, &["worktree", "list", "--porcelain", "-z"]).output()?;
    if !output.status.success() {
        return Err(git_error(&output));
    }
    let mut worktrees = Vec::new();
    let mut record = Registration::default();
    for field in output.stdout.split(|byte| *byte == 0) {
        if field.is_empty() {
            if record.path.is_some() {
                worktrees.push(std::mem::take(&mut record));
            }
        } else if let Some(path) = field.strip_prefix(b"worktree ") {
            record.path = Some(porcelain_path(path)?);
        } else if let Some(head) = field.strip_prefix(b"HEAD ") {
            record.head = Some(String::from_utf8_lossy(head).into_owned());
        } else if let Some(branch) = field.strip_prefix(b"branch refs/heads/") {
            record.branch = Some(String::from_utf8_lossy(branch).into_owned());
        } else if field == b"locked" || field.starts_with(b"locked ") {
            record.locked = true;
        } else if field == b"prunable" || field.starts_with(b"prunable ") {
            record.prunable = true;
        }
    }
    Ok(worktrees)
}

fn porcelain_path(bytes: &[u8]) -> Result<PathBuf> {
    #[cfg(unix)]
    {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        Ok(PathBuf::from(OsStr::from_bytes(bytes)))
    }
    #[cfg(not(unix))]
    {
        let path = std::str::from_utf8(bytes).map_err(|error| Error::Git(error.to_string()))?;
        Ok(PathBuf::from(path))
    }
}
