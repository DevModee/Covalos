use super::{
    context::{self, Cursor, Decision, Edit},
    fixture::{Fixture, handoff},
    plans::Plan,
    tasks::*,
};
use std::{fs, path::Path};

fn handoff_for(data: &Path, account: &str, root: &Path) -> super::Result<Option<context::Handoff>> {
    Ok(local_context(Plan::Plus, data, account, root)?.0)
}

#[test]
fn two_real_worktrees_preserve_local_changes_and_archiving_keeps_work() {
    let f = Fixture::new();
    let inbox = f.inbox();
    let mut frozen = handoff();
    frozen.cursor = Some(Cursor { path: "README.md".into(), line: 12, column: 1 });
    frozen.recent = vec![Edit { path: "README.md".into(), first_line: 11, last_line: 13 }];
    frozen.terminal_error = Some("error TS1234".into());
    let a = inbox.create(frozen.clone()).unwrap();
    frozen.intention = "Probar otra alternativa".into();
    let b = inbox.create(frozen).unwrap();
    let pa = inbox.location(&a.id).unwrap();
    let pb = inbox.location(&b.id).unwrap();
    assert_ne!(pa, pb);
    assert_ne!(a.branch, b.branch);
    assert_eq!(a.base, b.base);
    assert!(!pa.join("no versionado").exists());
    assert_eq!(handoff_for(&f.data, "local", &pa).unwrap(), Some(a.handoff.clone()));
    assert!(handoff_for(&f.data, "other", &pa).unwrap().is_none());
    assert!(handoff_for(&f.data, "local", &f.root).unwrap().is_none());
    let baseline = fs::read(pb.join("README.md")).unwrap();
    fs::write(pa.join("README.md"), b"otro").unwrap();
    assert_eq!(fs::read(pb.join("README.md")).unwrap(), baseline);
    assert_eq!(fs::read_to_string(f.root.join("README.md")).unwrap(), "cambios locales");
    assert_eq!(fs::read_to_string(f.root.join("no versionado")).unwrap(), "privado");
    assert_eq!(git(&f.root, &["symbolic-ref", "--short", "HEAD"]).unwrap(), "main");
    let reopened = f.inbox();
    assert_eq!(reopened.list(false).unwrap().len(), 2);
    assert_eq!(reopened.find(&a.id).unwrap().handoff.intention, "Revisar el editor");
    reopened.change(&a.id, State::Open, State::Review).unwrap();
    assert!(reopened.change(&a.id, State::Open, State::Archived).is_err());
    reopened.change(&a.id, State::Review, State::Archived).unwrap();
    assert_eq!(reopened.list(false).unwrap()[0].id, b.id);
    assert_eq!(reopened.list(true).unwrap()[0].id, a.id);
    assert_eq!(fs::read(pa.join("README.md")).unwrap(), b"otro");
    assert!(reopened.location("../otra").is_err());
    for (account, project) in [("other", "A"), ("local", "B")] {
        let foreign = Inbox::open(Plan::Plus, &f.data, account, project, &f.root).unwrap();
        assert!(foreign.list(false).unwrap().is_empty());
        assert!(foreign.location(&a.id).is_err());
        assert!(foreign.change(&b.id, State::Open, State::Review).is_err());
    }
    assert!(Inbox::open(Plan::Core, &f.data, "local", "A", &f.root).is_err());
    assert!(Inbox::open(Plan::Plus, &f.root, "local", "A", &f.root).is_err());
}

#[test]
fn monorepo_keeps_the_selected_folder_and_rechecks_the_branch() {
    let f = Fixture::new();
    fs::create_dir(f.root.join("src")).unwrap();
    let inbox = Inbox::open(Plan::Pro, &f.data, "local", "child", &f.root.join("src")).unwrap();
    let a = inbox.create(handoff()).unwrap();
    let task = inbox.location(&a.id).unwrap();
    assert!(task.ends_with("src"));
    assert!(handoff_for(&f.data, "local", task.parent().unwrap()).unwrap().is_none());
    assert!(handoff_for(&f.data, "local", &task).unwrap().is_some());
    git(&task, &["branch", "-m", "renamed"]).unwrap();
    assert!(inbox.location(&a.id).is_err());
    assert!(handoff_for(&f.data, "local", &task).is_err());
}

#[test]
fn a_repo_without_a_base_cannot_leave_half_a_task() {
    let f = Fixture::new();
    let empty = f.data.join("empty");
    fs::create_dir(&empty).unwrap();
    git(&empty, &["init", "-q"]).unwrap();
    let inbox = Inbox::open(Plan::Plus, &f.data, "local", "empty", &empty).unwrap();
    assert!(inbox.create(handoff()).is_err());
    assert!(inbox.list(false).unwrap().is_empty());
}
#[test]
fn decisions_follow_a_task_without_dirtying_its_checkout_or_exposing_other_projects() {
    use super::cli::prepare_turn;
    let f = Fixture::new();
    let decision = |avoid: &str| Decision { avoid: avoid.into(), reason: "Un límite del producto".into() };
    let origin = context::save(Plan::Plus, &f.root, None, vec![decision("evitarA")]).unwrap();
    let inbox = f.inbox();
    let task = inbox.create(handoff()).unwrap();
    let work = inbox.location(&task.id).unwrap();
    assert!(!work.join(".covalos/graveyard.json").exists());
    let lookup = || local_context(Plan::Plus, &f.data, "local", &work).unwrap().1;
    assert!(lookup().inherited);
    let turn = || prepare_turn(Plan::Plus, &f.data, "local", &work, "pedido").unwrap();
    assert!(turn().contains("evitarA") && turn().contains("Revisar el editor"));
    assert_eq!(prepare_turn(Plan::Core, &f.data, "local", &work, "pedido").unwrap(), "pedido");
    assert_eq!(prepare_turn(Plan::Plus, &f.data, "otra", &work, "pedido").unwrap(), "pedido");
    context::save(Plan::Plus, &f.root, origin.revision.as_deref(), vec![decision("evitarB")]).unwrap();
    assert!(turn().contains("evitarA") && !turn().contains("evitarB"));
    let own =
        context::save(Plan::Plus, &work, lookup().revision.as_deref(), vec![decision("evitarC")]).unwrap();
    assert!(turn().contains("evitarC") && !turn().contains("evitarA"));
    assert!(!lookup().inherited);
    context::save(Plan::Plus, &work, own.revision.as_deref(), vec![]).unwrap();
    assert!(!turn().contains("evitar"));
    assert_eq!(context::load(Plan::Plus, &f.root).unwrap().decisions[0].avoid, "evitarB");
}
