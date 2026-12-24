//! Borrow an existing Git object read-only. No commit, network or mutation of
//! the source repository. All refs, hooks, worktrees and data live under TempDir.
use super::{context::Handoff, plans::Plan, tasks::Inbox};
#[path = "../../tests/support/worktree.rs"]
mod worktree;
use std::{fs, path::PathBuf};

pub struct Fixture {
    _temp: tempfile::TempDir,
    pub root: PathBuf,
    pub data: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("repo con espacios");
        let data = temp.path().join("data");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&data).unwrap();
        worktree::seed(&root);
        fs::write(root.join("README.md"), "cambios locales").unwrap();
        fs::write(root.join("no versionado"), "privado").unwrap();
        Self { _temp: temp, root, data }
    }
    pub fn inbox(&self) -> Inbox {
        Inbox::open(Plan::Plus, &self.data, "local", "A", &self.root).unwrap()
    }
}
pub fn handoff() -> Handoff {
    Handoff { intention: "Revisar el editor".into(), ..Default::default() }
}
