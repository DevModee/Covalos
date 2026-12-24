//! Seed a disposable repository from an existing object read-only. No network
//! or commits. All refs, worktrees, hooks and the index live in the fixture.
use std::{fs, path::Path};
pub fn seed(root: &Path) {
    let git = |dir: &Path, args: &[&str]| {
        use covalos_engine::process::{isolated, own_group};
        let mut cmd = isolated("git", args);
        own_group(&mut cmd);
        let out = cmd.current_dir(dir).env("GIT_OPTIONAL_LOCKS", "0").output().unwrap();
        assert!(out.status.success(), "{:?}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
    };
    let source = Path::new(env!("CARGO_MANIFEST_DIR"));
    let objects = git(source, &["rev-parse", "--path-format=absolute", "--git-path", "objects"]);
    let head = git(source, &["rev-parse", "HEAD"]);
    git(root, &["init", "-q", "-b", "main"]);
    fs::write(root.join(".git/objects/info/alternates"), format!("{objects}\n")).unwrap();
    git(root, &["update-ref", "refs/heads/main", &head]);
}
