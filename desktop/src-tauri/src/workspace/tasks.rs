//! One durable task per Git worktree. Archiving changes metadata only. Build
//! directories and unfinished checkouts are never deleted to recover from errors.
use super::{
    Result,
    context::{self, Graveyard, Handoff},
    paths,
    plans::{Feature, Plan},
};
use covalos_engine::process::{self, ProcessLimits};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

const INVALID: &str = "La tarea no pertenece a este proyecto o su carpeta cambió.";
const GIT: &str = "Se necesita un repositorio Git local con al menos un commit.";
const DATABASE: &str = "No se pudo leer o guardar la bandeja local.";

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Preparing,
    Open,
    Review,
    Archived,
    Interrupted,
}

impl State {
    fn label(self) -> &'static str {
        match self {
            Self::Preparing => "preparing",
            Self::Open => "open",
            Self::Review => "review",
            Self::Archived => "archived",
            Self::Interrupted => "interrupted",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: String,
    pub branch: String,
    pub base: String,
    pub created_at: i64,
    pub state: State,
    pub handoff: Handoff,
}

pub struct Inbox {
    db: Connection,
    data: PathBuf,
    plan: Plan,
    account: String,
    workspace: String,
    root: PathBuf,
    trees: PathBuf,
}

fn database(_: rusqlite::Error) -> String {
    DATABASE.into()
}

fn connect(data: &Path) -> Result<Connection> {
    let db = Connection::open(data.join("workspace-tasks.db")).map_err(database)?;
    db.execute_batch(
        "PRAGMA busy_timeout=3000;
        CREATE TABLE IF NOT EXISTS isolated_task (
            account TEXT NOT NULL, workspace TEXT NOT NULL, id TEXT PRIMARY KEY,
            base TEXT NOT NULL, handoff TEXT NOT NULL, created INTEGER NOT NULL,
            state TEXT NOT NULL CHECK(state IN ('preparing','open','review','archived','interrupted'))
        ) STRICT;
        CREATE TABLE IF NOT EXISTS task_origin (
            id TEXT PRIMARY KEY REFERENCES isolated_task(id), project TEXT NOT NULL,
            repository TEXT NOT NULL, decisions TEXT NOT NULL
        ) STRICT;
        CREATE INDEX IF NOT EXISTS task_inbox ON isolated_task(account, workspace, created DESC);",
    )
    .map_err(database)?;
    Ok(db)
}

pub(crate) fn git(root: &Path, args: &[&str]) -> Result<String> {
    let executable =
        super::process::executable("git", root).ok_or("No se encontró Git fuera del proyecto.")?;
    let mut command = process::isolated(
        executable.to_str().ok_or(GIT)?,
        &[
            "--no-optional-locks",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "submodule.recurse=false",
            "-c",
            "protocol.allow=never",
        ],
    );
    command.current_dir(root).args(args).env("GIT_TERMINAL_PROMPT", "0").env("GIT_LFS_SKIP_SMUDGE", "1");
    let limit = 1024 * 1024;
    let done = process::run_limited(
        command,
        ProcessLimits { wall: Duration::from_secs(90), max_output_bytes: limit },
    )
    .map_err(|_| "No se encontró Git.")?;
    if done.timed_out {
        return Err("Git agotó el tiempo disponible.".into());
    }
    if !done.success || done.output.len() >= limit || done.output.contains('\u{fffd}') {
        return Err(GIT.into());
    }
    Ok(done.output.trim_end_matches(['\r', '\n']).to_string())
}

fn root_of(root: &Path) -> Result<PathBuf> {
    paths::canonical(Path::new(&git(root, &["rev-parse", "--show-toplevel"])?))
}

fn common(root: &Path) -> Result<PathBuf> {
    paths::canonical(Path::new(&git(root, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?))
}

fn branch(id: &str) -> String {
    format!("covalos/task-{id}")
}

fn identifier(id: &str) -> Result<()> {
    (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some(()).ok_or_else(|| INVALID.into())
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Task> {
    let id: String = r.get(0)?;
    let handoff = serde_json::from_str(&r.get::<_, String>(2)?).map_err(|_| rusqlite::Error::InvalidQuery)?;
    let state = match r.get::<_, String>(4)?.as_str() {
        "preparing" => State::Preparing,
        "open" => State::Open,
        "review" => State::Review,
        "archived" => State::Archived,
        _ => State::Interrupted,
    };
    Ok(Task { branch: branch(&id), id, base: r.get(1)?, handoff, created_at: r.get(3)?, state })
}

impl Inbox {
    pub fn open(plan: Plan, data: &Path, account: &str, workspace: &str, root: &Path) -> Result<Self> {
        plan.require(Feature::Inbox)?;
        let root = paths::canonical(root)?;
        let data = paths::canonical(data)?;
        let trees = data.join("worktrees");
        if data.starts_with(&root) {
            return Err("Elegí un proyecto que no contenga los datos locales de Covalos.".into());
        }
        Ok(Self {
            db: connect(&data)?,
            data,
            plan,
            account: account.into(),
            workspace: workspace.into(),
            root,
            trees,
        })
    }

    pub fn list(&self, archived: bool) -> Result<Vec<Task>> {
        let mut query = self
            .db
            .prepare(
                "SELECT id,base,handoff,created,state FROM isolated_task
            WHERE account=?1 AND workspace=?2 AND (state='archived')=?3
            ORDER BY created DESC, id DESC LIMIT 200",
            )
            .map_err(database)?;
        query
            .query_map(params![self.account, self.workspace, archived], row)
            .map_err(database)?
            .collect::<rusqlite::Result<_>>()
            .map_err(database)
    }

    pub fn find(&self, id: &str) -> Result<Task> {
        identifier(id)?;
        self.db
            .query_row(
                "SELECT id,base,handoff,created,state FROM isolated_task
            WHERE account=?1 AND workspace=?2 AND id=?3",
                params![self.account, self.workspace, id],
                row,
            )
            .optional()
            .map_err(database)?
            .ok_or_else(|| INVALID.into())
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn finish_proposal(&self, id: &str, success: bool) -> Result<()> {
        self.transition(id, State::Open, if success { State::Review } else { State::Interrupted })
    }

    pub(crate) fn head(&self) -> Result<String> {
        let head = git(&self.root, &["rev-parse", "--verify", "HEAD^{commit}"])?;
        if !matches!(head.len(), 40 | 64) || !head.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(GIT.into());
        }
        Ok(head)
    }

    pub(crate) fn decisions(&self) -> Result<Graveyard> {
        Ok(local_context(self.plan, &self.data, &self.account, &self.root)?.1)
    }

    pub fn create(&self, handoff: Handoff) -> Result<Task> {
        self.create_at(handoff, &self.head()?, &self.decisions()?)
    }

    pub(crate) fn create_at(&self, handoff: Handoff, base: &str, frozen: &Graveyard) -> Result<Task> {
        let handoff = handoff.freeze()?;
        let source = root_of(&self.root)?;
        if self.trees.starts_with(&source) {
            return Err("Los worktrees deben quedar fuera del repositorio de origen.".into());
        }
        fs::create_dir_all(&self.trees).map_err(|_| "No se pudo preparar la carpeta de tareas.")?;
        if paths::canonical(&self.trees)? != self.trees {
            return Err(INVALID.into());
        }
        let id = paths::id()?;
        let path = self.trees.join(&id);
        let destination = path.to_str().ok_or(INVALID)?;
        let created =
            SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
        let json = serde_json::to_string(&handoff).map_err(|_| DATABASE)?;
        self.db
            .execute(
                "INSERT INTO isolated_task (account,workspace,id,base,handoff,created,state)
                         VALUES (?1,?2,?3,?4,?5,?6,'preparing')",
                params![self.account, self.workspace, id, base, json, created],
            )
            .map_err(database)?;
        let created = git(
            &source,
            &["worktree", "add", "-q", "--no-track", "-b", &branch(&id), "--", destination, base],
        )
        .and_then(|_| self.location(&id))
        .and_then(|project| {
            let repository = common(&project)?;
            let decisions = serde_json::to_string(&frozen.decisions).map_err(|_| DATABASE)?;
            self.db
                .execute(
                    "INSERT INTO task_origin (id,project,repository,decisions) VALUES (?1,?2,?3,?4)",
                    params![
                        id,
                        project.to_str().ok_or(INVALID)?,
                        repository.to_str().ok_or(INVALID)?,
                        decisions
                    ],
                )
                .map_err(database)?;
            Ok(())
        });
        if let Err(error) = created {
            self.transition(&id, State::Preparing, State::Interrupted)?;
            return Err(format!("No se pudo preparar la tarea. {error}"));
        }
        self.transition(&id, State::Preparing, State::Open)?;
        self.find(&id)
    }

    /// Recheck membership, checkout, branch and subproject before handing out a
    /// native path. The UI names only the opaque task id.
    pub fn location(&self, id: &str) -> Result<PathBuf> {
        let task = self.find(id)?;
        let path = self.trees.join(id);
        if paths::canonical(&path)? != path
            || root_of(&path)? != path
            || common(&path)? != common(&self.root)?
            || git(&path, &["symbolic-ref", "--short", "HEAD"])? != task.branch
        {
            return Err(INVALID.into());
        }
        let source = root_of(&self.root)?;
        let prefix = self.root.strip_prefix(&source).map_err(|_| INVALID)?;
        let project = path.join(prefix);
        if paths::canonical(&project)? != project {
            return Err(INVALID.into());
        }
        Ok(project)
    }

    fn transition(&self, id: &str, from: State, to: State) -> Result<()> {
        let count = self
            .db
            .execute(
                "UPDATE isolated_task SET state=?1
                WHERE account=?2 AND workspace=?3 AND id=?4 AND state=?5",
                params![to.label(), self.account, self.workspace, id, from.label()],
            )
            .map_err(database)?;
        (count == 1).then_some(()).ok_or_else(|| "La tarea cambió. Actualizá la bandeja.".into())
    }

    pub fn change(&self, id: &str, from: State, to: State) -> Result<Task> {
        match (from, to) {
            (State::Preparing | State::Interrupted, State::Open) => {
                self.location(id)?;
            }
            (State::Open, State::Review | State::Archived)
            | (State::Review, State::Open | State::Archived)
            | (State::Interrupted | State::Preparing, State::Archived)
            | (State::Archived, State::Open) => {}
            _ => return Err("Ese cambio de estado no es válido.".into()),
        }
        self.transition(id, from, to)?;
        self.find(id)
    }
}

/// Re-resolve the exact checkout and the account before each turn. Files in
/// other folders of the same monorepo must not inherit a private handoff.
pub fn local_context(
    plan: Plan,
    data: &Path,
    account: &str,
    root: &Path,
) -> Result<(Option<Handoff>, Graveyard)> {
    plan.require(Feature::Handoff)?;
    let root = paths::canonical(root)?;
    let trees = paths::canonical(data)?.join("worktrees");
    let mut graveyard = context::load(plan, &root)?;
    let Ok(tail) = root.strip_prefix(&trees) else { return Ok((None, graveyard)) };
    let id = tail.iter().next().and_then(|s| s.to_str()).ok_or(INVALID)?;
    identifier(id)?;
    let record = connect(data)?
        .query_row(
            "SELECT t.id,t.base,t.handoff,t.created,t.state,o.project,o.repository,o.decisions
             FROM isolated_task t JOIN task_origin o ON t.id=o.id
             WHERE t.account=?1 AND t.id=?2",
            params![account, id],
            |r| Ok((row(r)?, r.get::<_, String>(5)?, r.get::<_, String>(6)?, r.get::<_, String>(7)?)),
        )
        .optional()
        .map_err(database)?;
    let Some((task, project, repository, decisions)) = record else { return Ok((None, graveyard)) };
    if Path::new(&project) != root {
        return Ok((None, graveyard));
    }
    if root_of(&root)? != trees.join(id)
        || common(&root)? != Path::new(&repository)
        || git(&root, &["symbolic-ref", "--short", "HEAD"])? != task.branch
    {
        return Err(INVALID.into());
    }
    graveyard.inherit(&decisions)?;
    Ok((Some(task.handoff), graveyard))
}
