use covalos_engine::{LateralPool, LateralStatus, WorktreeManager};
use std::{fs, path::Path, process::Command, time::Duration};
use tempfile::TempDir;

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn fixture() -> TempDir {
    let temp = tempfile::tempdir().unwrap();
    let repo = temp.path().join("base repo");
    fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.invalid"),
        ("commit.gpgsign", "false"),
        ("core.autocrlf", "false"),
    ] {
        git(&repo, &["config", key, value]);
    }
    fs::write(repo.join("first.txt"), "first\n").unwrap();
    fs::write(repo.join("second.txt"), "second\n").unwrap();
    commit(&repo, "Initialize repository");
    temp
}

fn commit(repo: &Path, message: &str) {
    git(repo, &["add", "-A"]);
    git(repo, &["commit", "-qm", message]);
}

#[test]
fn isolated_agents_preview_clean_and_conflicting_merges() {
    let temp = fixture();
    let repo = temp.path().join("base repo");
    let root = temp.path().join("lateral agents ü").join("worktrees");
    let manager = WorktreeManager::new(&repo, &root).unwrap();
    let observer = WorktreeManager::new(&repo, &root).unwrap();
    let mut pool = LateralPool::new(manager, 2);
    assert!(
        pool.slots()
            .iter()
            .all(|slot| slot.status() == LateralStatus::Idle)
    );
    assert!(pool.assign("../escape", "main").is_err());
    assert!(pool.assign("invalid-base", "--detach").is_err());

    let first = pool.assign("first", "main").unwrap();
    assert!(pool.assign("first", "main").is_err());
    let second = pool.assign("second", "main").unwrap();
    assert!(pool.assign("overflow", "main").is_err());
    assert!(pool.merge_preview(first).is_err());
    let first_tree = pool.slots()[first].worktree().unwrap().clone();
    let second_tree = pool.slots()[second].worktree().unwrap().clone();
    assert_ne!(first_tree.path(), second_tree.path());
    assert_eq!(first_tree.branch(), "covalos/agent-first");
    assert_eq!(second_tree.branch(), "covalos/agent-second");
    assert_eq!(observer.list_worktrees().unwrap().len(), 2);

    fs::write(first_tree.path().join("first.txt"), "first agent\n").unwrap();
    fs::write(second_tree.path().join("second.txt"), "second agent\n").unwrap();
    fs::write(second_tree.path().join("new.txt"), "untracked\n").unwrap();
    assert_eq!(
        fs::read_to_string(repo.join("first.txt")).unwrap(),
        "first\n"
    );
    assert_eq!(
        fs::read_to_string(repo.join("second.txt")).unwrap(),
        "second\n"
    );
    assert_eq!(
        fs::read_to_string(second_tree.path().join("first.txt")).unwrap(),
        "first\n"
    );
    assert_eq!(
        fs::read_to_string(first_tree.path().join("second.txt")).unwrap(),
        "second\n"
    );
    let stat = observer.diff_stat(&first_tree).unwrap();
    assert!(stat.contains("first.txt"));
    assert!(!stat.contains("second.txt"));
    assert!(
        observer
            .diff_patch(&second_tree)
            .unwrap()
            .contains("+second agent")
    );
    assert!(observer.remove_worktree(&first_tree).is_err());

    let assigned = pool.slots()[second].last_heartbeat().unwrap();
    pool.transition(second, LateralStatus::WaitingApproval)
        .unwrap();
    pool.heartbeat(second).unwrap();
    assert_eq!(pool.slots()[second].changed_files(), 2);
    assert!(pool.slots()[second].last_heartbeat().unwrap() >= assigned);
    assert!(
        pool.slots()[second].elapsed()
            >= pool.slots()[second]
                .last_heartbeat()
                .unwrap()
                .duration_since(assigned)
    );
    assert!(pool.transition(second, LateralStatus::Merged).is_err());
    pool.transition(second, LateralStatus::Running).unwrap();
    pool.transition(second, LateralStatus::ReadyForReview)
        .unwrap();
    assert!(pool.merge_preview(second).is_err());
    commit(first_tree.path(), "Edit first file");
    commit(second_tree.path(), "Edit second file");
    pool.transition(first, LateralStatus::ReadyForReview)
        .unwrap();

    let original_base = git(&repo, &["rev-parse", "HEAD"]);
    let first_preview = pool.merge_preview(first).unwrap();
    assert!(!first_preview.has_conflicts);
    assert_eq!(first_preview.base_commit, original_base.trim());
    assert!(first_preview.diff_stat.contains("first.txt"));
    assert!(first_preview.diff_patch.contains("+first agent"));

    git(&repo, &["merge", "--ff-only", first_tree.branch()]);
    pool.transition(first, LateralStatus::Merged).unwrap();
    pool.release(first).unwrap();
    assert!(!first_tree.path().exists());
    assert_eq!(pool.slots()[first].elapsed(), Duration::ZERO);
    assert_eq!(
        git(&repo, &["rev-parse", first_tree.branch()]).trim(),
        first_preview.agent_commit
    );
    let second_preview = pool.merge_preview(second).unwrap();
    assert!(!second_preview.has_conflicts);
    assert_eq!(second_preview.base_commit, first_preview.agent_commit);
    assert!(second_preview.diff_stat.contains("second.txt"));
    assert!(second_preview.diff_stat.contains("new.txt"));
    assert!(!second_preview.diff_stat.contains("first.txt"));

    fs::write(repo.join("second.txt"), "base edit on the same line\n").unwrap();
    commit(&repo, "Edit second file on main");
    fs::write(repo.join("first.txt"), "staged base work\n").unwrap();
    git(&repo, &["add", "first.txt"]);
    let base_head = git(&repo, &["rev-parse", "HEAD"]);
    let base_index = git(&repo, &["ls-files", "--stage"]);
    let base_status = git(&repo, &["status", "--porcelain=v1"]);
    let conflict = pool.merge_preview(second).unwrap();
    assert!(conflict.has_conflicts);
    assert_eq!(conflict.base_commit, base_head.trim());
    assert_eq!(conflict.agent_commit, second_preview.agent_commit);
    assert!(conflict.diff_patch.contains("+second agent"));
    assert_eq!(
        git(&repo, &["symbolic-ref", "HEAD"]).trim(),
        "refs/heads/main"
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), base_head);
    assert_eq!(git(&repo, &["ls-files", "--stage"]), base_index);
    assert_eq!(git(&repo, &["status", "--porcelain=v1"]), base_status);
    assert_eq!(
        fs::read_to_string(repo.join("first.txt")).unwrap(),
        "staged base work\n"
    );
    assert_eq!(
        fs::read_to_string(repo.join("second.txt")).unwrap(),
        "base edit on the same line\n"
    );
    assert_eq!(git(second_tree.path(), &["status", "--porcelain=v1"]), "");

    pool.transition(second, LateralStatus::Failed).unwrap();
    pool.release(second).unwrap();
    assert!(observer.list_worktrees().unwrap().is_empty());
    assert_eq!(pool.assign("replacement", "main").unwrap(), first);
}

#[test]
fn cleanup_is_scoped_to_the_managed_root() {
    let temp = fixture();
    let repo = temp.path().join("base repo");
    let root = temp.path().join("managed");
    let outside = temp.path().join("elsewhere");
    assert!(WorktreeManager::new(&repo, repo.join("inside")).is_err());
    assert!(!repo.join("inside").exists());
    assert!(WorktreeManager::new(&repo, root.join("..").join("escape")).is_err());
    let manager = WorktreeManager::new(&repo, &root).unwrap();
    let outside_manager = WorktreeManager::new(&repo, &outside).unwrap();
    let stale = manager.create_worktree("stale", "main").unwrap();
    let foreign = outside_manager.create_worktree("foreign", "main").unwrap();
    assert!(manager.diff_stat(&foreign).is_err());
    assert!(manager.remove_worktree(&foreign).is_err());
    fs::rename(stale.path(), temp.path().join("moved stale")).unwrap();
    fs::rename(foreign.path(), temp.path().join("moved foreign")).unwrap();
    assert!(manager.list_worktrees().unwrap()[0].prunable);
    assert_eq!(manager.prune_stale().unwrap(), 1);
    assert_eq!(manager.prune_stale().unwrap(), 0);
    assert!(outside_manager.list_worktrees().unwrap()[0].prunable);
    assert_eq!(
        git(&repo, &["rev-parse", stale.branch()]).trim(),
        stale.base_commit()
    );
    assert!(temp.path().join("moved stale").join("first.txt").is_file());

    let mut pool = LateralPool::new(manager, 1);
    let id = pool.assign("interrupted", "main").unwrap();
    let tree = pool.slots()[id].worktree().unwrap();
    fs::rename(tree.path(), temp.path().join("moved interrupted")).unwrap();
    let manager = WorktreeManager::new(&repo, &root).unwrap();
    assert_eq!(manager.prune_stale().unwrap(), 1);
    pool.transition(id, LateralStatus::Failed).unwrap();
    pool.release(id).unwrap();
    assert_eq!(pool.slots()[id].status(), LateralStatus::Idle);
}

#[cfg(unix)]
#[test]
fn rejects_redirected_worktree_paths() {
    use std::os::unix::fs::symlink;

    let temp = fixture();
    let repo = temp.path().join("base repo");
    let root = temp.path().join("managed");
    let manager = WorktreeManager::new(&repo, &root).unwrap();
    symlink(&repo, root.join("agent-alias")).unwrap();
    assert!(manager.create_worktree("alias", "main").is_err());

    let tree = manager.create_worktree("redirected", "main").unwrap();
    fs::rename(tree.path(), temp.path().join("moved tree")).unwrap();
    symlink(&repo, tree.path()).unwrap();
    assert!(manager.diff_stat(&tree).is_err());
    assert!(manager.remove_worktree(&tree).is_err());
    assert!(repo.join("first.txt").is_file());
}
