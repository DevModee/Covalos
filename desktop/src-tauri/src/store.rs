//! Local database. Every query names the account and the workspace it belongs to.
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::{path::Path, time::SystemTime};

pub type Response<T> = Result<T, String>;
const ACCOUNT: &str = "local";
const MIGRATIONS: &[&str] =
    &[
    include_str!("../migrations/001_base.sql"),
    include_str!("../migrations/002_settled.sql"),
    include_str!("../migrations/003_parent.sql"),
];

pub struct Store(Connection);

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub path: String,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Thread {
    pub id: String,
    pub title: String,
    pub provider: String,
    pub status: String,
    pub updated_at: i64,
    pub settled: bool,
    /// The conversation this one branched from.
    pub parent: Option<String>,
    /// The start of the last message sent to it.
    pub last: Option<String>,
}
/// A task of a project that is not open. Only what the list shows, never its messages.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Elsewhere {
    pub workspace: String,
    pub project: String,
    #[serde(flatten)]
    pub thread: Thread,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Message {
    pub seq: i64,
    pub role: String,
    pub body: String,
    pub path: Option<String>,
}

/// One turn of Covalos. The cost is in millionths of a dollar, when the provider reports it.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Spent {
    pub workspace: String,
    pub project: String,
    pub thread: String,
    pub title: String,
    pub provider: String,
    pub at: i64,
    pub input: u64,
    pub output: u64,
    pub cost: Option<u64>,
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
pub fn new_id() -> Response<String> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|_| "No se pudo generar un identificador.".to_owned())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
pub(crate) fn db(error: rusqlite::Error) -> String {
    format!("La base local no respondió ({error}).")
}

impl Store {
    pub fn open(path: &Path) -> Response<Self> {
        Self::prepare(Connection::open(path).map_err(db)?)
    }
    fn prepare(mut c: Connection) -> Response<Self> {
        c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA busy_timeout=3000;")
            .map_err(db)?;
        let done: u32 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(db)?;
        let done = done as usize;
        if done > MIGRATIONS.len() {
            return Err("Estos datos son de una versión más nueva de Covalos.".into());
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(done) {
            let tx = c.transaction().map_err(db)?;
            tx.execute_batch(sql).map_err(db)?;
            tx.pragma_update(None, "user_version", i as u32 + 1).map_err(db)?;
            tx.commit().map_err(db)?;
        }
        // A turn cannot outlive the process that was following it.
        c.execute("UPDATE thread SET status='stopped' WHERE status='running'", []).map_err(db)?;
        Ok(Self(c))
    }

    pub fn open_workspace(&self, path: &str, name: &str) -> Response<Workspace> {
        self.0
            .execute(
                "INSERT INTO workspace (account_id,id,path,name,opened_at) VALUES (?1,?2,?3,?4,?5)
                 ON CONFLICT (account_id,path) DO UPDATE SET opened_at=excluded.opened_at",
                params![ACCOUNT, new_id()?, path, name, now()],
            )
            .map_err(db)?;
        self.0
            .query_row(
                "SELECT id,name,path FROM workspace WHERE account_id=?1 AND path=?2",
                [ACCOUNT, path],
                workspace,
            )
            .map_err(db)
    }
    pub fn workspace(&self, id: &str) -> Response<Workspace> {
        self.0
            .query_row(
                "SELECT id,name,path FROM workspace WHERE account_id=?1 AND id=?2",
                [ACCOUNT, id],
                workspace,
            )
            .optional()
            .map_err(db)?
            .ok_or_else(|| "Ese proyecto ya no está en la lista.".into())
    }
    pub fn recent(&self) -> Response<Vec<Workspace>> {
        let mut q = self
            .0
            .prepare(
                "SELECT id,name,path FROM workspace WHERE account_id=?1 ORDER BY opened_at DESC LIMIT 12",
            )
            .map_err(db)?;
        q.query_map([ACCOUNT], workspace).map_err(db)?.collect::<Result<_, _>>().map_err(db)
    }

    pub fn threads(&self, ws: &str) -> Response<Vec<Thread>> {
        let mut q = self
            .0
            .prepare(
                "SELECT t.id,t.title,t.provider,t.status,t.updated_at,t.settled,t.parent,
                   (SELECT substr(m.body,1,160) FROM message m WHERE m.account_id=t.account_id AND m.workspace_id=t.workspace_id
                   AND m.thread_id=t.id AND m.role='user' ORDER BY m.seq DESC LIMIT 1) FROM thread t
                 WHERE t.account_id=?1 AND t.workspace_id=?2 ORDER BY t.updated_at DESC LIMIT 200",
            )
            .map_err(db)?;
        q.query_map([ACCOUNT, ws], thread).map_err(db)?.collect::<Result<_, _>>().map_err(db)
    }
    /// The latest tasks of the account's other projects.
    pub fn elsewhere(&self, ws: &str) -> Response<Vec<Elsewhere>> {
        let mut q = self
            .0
            .prepare(
                "SELECT t.id,t.title,t.provider,t.status,t.updated_at,t.settled,t.parent,
                   (SELECT substr(m.body,1,160) FROM message m WHERE m.account_id=t.account_id AND m.workspace_id=t.workspace_id
                   AND m.thread_id=t.id AND m.role='user' ORDER BY m.seq DESC LIMIT 1),w.id,w.name FROM thread t
                 JOIN workspace w ON w.account_id=t.account_id AND w.id=t.workspace_id
                 WHERE t.account_id=?1 AND t.workspace_id<>?2 ORDER BY t.updated_at DESC LIMIT 40",
            )
            .map_err(db)?;
        q.query_map([ACCOUNT, ws], |r| {
            Ok(Elsewhere { workspace: r.get(8)?, project: r.get(9)?, thread: thread(r)? })
        })
        .map_err(db)?
        .collect::<Result<_, _>>()
        .map_err(db)
    }
    pub fn create_thread(&self, ws: &str, title: &str, provider: &str) -> Response<String> {
        let id = new_id()?;
        self.0
            .execute(
                "INSERT INTO thread (account_id,workspace_id,id,title,provider,status,updated_at)
                 VALUES (?1,?2,?3,?4,?5,'running',?6)",
                params![ACCOUNT, ws, id, title, provider, now()],
            )
            .map_err(db)?;
        Ok(id)
    }
    /// Notes where a branch comes from. Both belong to the same project.
    pub fn set_parent(&self, ws: &str, id: &str, parent: &str) -> Response<()> {
        self.thread_origin(ws, parent)?;
        self.touch(
            "UPDATE thread SET parent=?4,updated_at=?5 WHERE account_id=?1 AND workspace_id=?2 AND id=?3",
            ws,
            id,
            parent,
        )
    }
    pub fn rename(&self, ws: &str, id: &str, title: &str) -> Response<()> {
        self.touch(
            "UPDATE thread SET title=?4,updated_at=?5 WHERE account_id=?1 AND workspace_id=?2 AND id=?3",
            ws,
            id,
            title,
        )
    }
    /// Provider and the provider's own session id, used to resume the conversation.
    pub fn thread_origin(&self, ws: &str, id: &str) -> Response<(String, Option<String>)> {
        self.0
            .query_row(
                "SELECT provider,provider_session FROM thread WHERE account_id=?1 AND workspace_id=?2 AND id=?3",
                [ACCOUNT, ws, id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(db)?
            .ok_or_else(|| "Esa tarea no pertenece a este proyecto.".into())
    }
    pub fn set_status(&self, ws: &str, id: &str, status: &str) -> Response<()> {
        self.touch(
            "UPDATE thread SET status=?4,updated_at=?5,settled=CASE ?4 WHEN 'running' THEN 0 ELSE settled END
             WHERE account_id=?1 AND workspace_id=?2 AND id=?3",
            ws,
            id,
            status,
        )
    }
    pub fn set_session(&self, ws: &str, id: &str, session: &str) -> Response<()> {
        self.touch("UPDATE thread SET provider_session=?4,updated_at=?5 WHERE account_id=?1 AND workspace_id=?2 AND id=?3", ws, id, session)
    }
    fn touch(&self, sql: &str, ws: &str, id: &str, value: &str) -> Response<()> {
        let n = self.0.execute(sql, params![ACCOUNT, ws, id, value, now()]).map_err(db)?;
        (n == 1).then_some(()).ok_or_else(|| "Esa tarea no pertenece a este proyecto.".into())
    }
    /// Keeps the date: settling a task is not working on it.
    pub fn settle(&self, ws: &str, id: &str, settled: bool) -> Response<()> {
        let n = self
            .0
            .execute(
                "UPDATE thread SET settled=?4 WHERE account_id=?1 AND workspace_id=?2 AND id=?3
                 AND status<>'running'",
                params![ACCOUNT, ws, id, settled],
            )
            .map_err(db)?;
        (n == 1).then_some(()).ok_or_else(|| "Esa tarea sigue en curso o ya no está.".into())
    }
    pub fn delete_thread(&self, ws: &str, id: &str) -> Response<()> {
        self.0
            .execute(
                "DELETE FROM thread WHERE account_id=?1 AND workspace_id=?2 AND id=?3",
                [ACCOUNT, ws, id],
            )
            .map(|_| ())
            .map_err(db)
    }
    pub fn add_message(
        &self,
        ws: &str,
        thread: &str,
        role: &str,
        body: &str,
        path: Option<&str>,
    ) -> Response<i64> {
        self.0
            .query_row(
                "INSERT INTO message (account_id,workspace_id,thread_id,seq,role,body,path,at)
                 SELECT ?1,?2,?3,COALESCE(MAX(seq),0)+1,?4,?5,?6,?7 FROM message
                 WHERE account_id=?1 AND workspace_id=?2 AND thread_id=?3 RETURNING seq",
                params![ACCOUNT, ws, thread, role, body, path, now()],
                |r| r.get(0),
            )
            .map_err(db)
    }
    /// Last provider window or the local estimate. Aggregate input may span many model calls.
    pub fn context(&self, ws: &str, thread: &str) -> Response<u64> {
        let body: Option<String> = self.0
            .query_row(
                "SELECT body FROM message WHERE account_id=?1 AND workspace_id=?2
                 AND thread_id=?3 AND role='usage' ORDER BY seq DESC LIMIT 1",
                [ACCOUNT, ws, thread],
                |row| row.get(0),
            )
            .optional()
            .map_err(db)?;
        let values: Vec<_> = body.as_deref().unwrap_or_default().split('\n').collect();
        Ok([3usize, 5]
            .into_iter()
            .filter_map(|i| values.get(i)?.parse::<u64>().ok())
            .find(|n| *n > 0)
            .unwrap_or(0))
    }

    pub fn messages(&self, ws: &str, thread: &str) -> Response<Vec<Message>> {
        let mut q = self
            .0
            .prepare(
                "SELECT seq,role,body,path FROM message
                 WHERE account_id=?1 AND workspace_id=?2 AND thread_id=?3 ORDER BY seq",
            )
            .map_err(db)?;
        q.query_map([ACCOUNT, ws, thread], |r| {
            Ok(Message { seq: r.get(0)?, role: r.get(1)?, body: r.get(2)?, path: r.get(3)? })
        })
        .map_err(db)?
        .collect::<Result<_, _>>()
        .map_err(db)
    }
}

impl Store {
    /// The last things the person asked for in this project, the newest first.
    pub fn asked(&self, ws: &str) -> Response<Vec<String>> {
        let mut q = self
            .0
            .prepare(
                "SELECT substr(body,1,4000) FROM message
                 WHERE account_id=?1 AND workspace_id=?2 AND role='user' ORDER BY at DESC, seq DESC LIMIT 80",
            )
            .map_err(db)?;
        q.query_map([ACCOUNT, ws], |r| r.get(0))
            .map_err(db)?
            .collect::<Result<_, _>>()
            .map_err(db)
    }
    /// What each turn reported, with the project it belongs to. The newest first.
    pub fn spent(&self) -> Response<Vec<Spent>> {
        let mut q = self
            .0
            .prepare(
                "SELECT w.id,w.name,t.id,t.title,t.provider,m.at,m.body FROM message m
                 JOIN thread t ON t.account_id=m.account_id AND t.workspace_id=m.workspace_id AND t.id=m.thread_id
                 JOIN workspace w ON w.account_id=m.account_id AND w.id=m.workspace_id
                 WHERE m.account_id=?1 AND m.role='usage' AND substr(m.body,1,1) <> char(10) ORDER BY m.at DESC LIMIT 5000",
            )
            .map_err(db)?;
        q.query_map([ACCOUNT], |r| {
            let body: String = r.get(6)?;
            let mut numbers = body.split('\n').map(|n| n.trim().parse::<u64>().ok());
            let mut next = || numbers.next().flatten();
            Ok(Spent {
                workspace: r.get(0)?,
                project: r.get(1)?,
                thread: r.get(2)?,
                title: r.get(3)?,
                provider: r.get(4)?,
                at: r.get(5)?,
                input: next().unwrap_or_default(),
                output: next().unwrap_or_default(),
                cost: next(),
            })
        })
        .map_err(db)?
        .collect::<Result<_, _>>()
        .map_err(db)
    }
}

fn thread(r: &rusqlite::Row<'_>) -> rusqlite::Result<Thread> {
    Ok(Thread {
        id: r.get(0)?,
        title: r.get(1)?,
        provider: r.get(2)?,
        status: r.get(3)?,
        updated_at: r.get(4)?,
        settled: r.get(5)?,
        parent: r.get(6)?,
        last: r.get(7)?,
    })
}
fn workspace(r: &rusqlite::Row<'_>) -> rusqlite::Result<Workspace> {
    Ok(Workspace { id: r.get(0)?, name: r.get(1)?, path: r.get(2)? })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn store() -> Store {
        Store::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    #[test]
    fn a_thread_is_invisible_from_another_workspace() {
        let s = store();
        let a = s.open_workspace("C:/a", "a").unwrap().id;
        let b = s.open_workspace("C:/b", "b").unwrap().id;
        let t = s.create_thread(&a, "Refund", "claude-code").unwrap();
        s.add_message(&a, &t, "user", "hola", None).unwrap();
        assert!(s.threads(&b).unwrap().is_empty());
        assert!(s.messages(&b, &t).unwrap().is_empty());
        assert!(s.thread_origin(&b, &t).is_err());
        assert!(s.set_status(&b, &t, "done").is_err());
        assert!(s.add_message(&b, &t, "user", "x", None).is_err());
        s.delete_thread(&b, &t).unwrap();
        assert_eq!(s.messages(&a, &t).unwrap().len(), 1);
    }

    #[test]
    fn tasks_of_other_projects_are_listed_with_their_project() {
        let s = store();
        let a = s.open_workspace("C:/a", "a").unwrap().id;
        let b = s.open_workspace("C:/b", "b").unwrap().id;
        let t = s.create_thread(&a, "Refund", "claude-code").unwrap();
        assert!(s.elsewhere(&a).unwrap().is_empty());
        let seen = s.elsewhere(&b).unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!((seen[0].workspace.as_str(), seen[0].project.as_str()), (a.as_str(), "a"));
        assert_eq!(seen[0].thread.id, t);
    }

    #[test]
    fn a_settled_task_comes_back_when_it_runs_again() {
        let s = store();
        let w = s.open_workspace("C:/a", "a").unwrap().id;
        let t = s.create_thread(&w, "T", "codex").unwrap();
        assert!(s.settle(&w, &t, true).is_err(), "still running");
        s.set_status(&w, &t, "done").unwrap();
        s.settle(&w, &t, true).unwrap();
        assert!(s.threads(&w).unwrap()[0].settled);
        s.set_status(&w, &t, "running").unwrap();
        assert!(!s.threads(&w).unwrap()[0].settled);
    }

    #[test]
    fn spending_names_its_project_and_reads_old_messages() {
        let s = store();
        let a = s.open_workspace("C:/a", "a").unwrap().id;
        let b = s.open_workspace("C:/b", "b").unwrap().id;
        let (ta, tb) =
            (s.create_thread(&a, "A", "claude-code").unwrap(), s.create_thread(&b, "B", "codex").unwrap());
        s.add_message(&a, &ta, "usage", "10\n2\n500\n9\n100", None).unwrap();
        s.add_message(&a, &ta, "agent", "7\n7", None).unwrap();
        s.add_message(&b, &tb, "usage", "3\n4\n", None).unwrap();
        let mut all: Vec<_> =
            s.spent().unwrap().into_iter().map(|x| (x.project, x.input, x.output, x.cost)).collect();
        all.sort();
        assert_eq!(all, [("a".into(), 10, 2, Some(500)), ("b".into(), 3, 4, None)]);
    }

    #[test]
    fn messages_keep_their_order_and_leave_with_the_thread() {
        let s = store();
        let w = s.open_workspace("C:/a", "a").unwrap().id;
        let t = s.create_thread(&w, "T", "codex").unwrap();
        for body in ["uno", "dos", "tres"] {
            s.add_message(&w, &t, "agent", body, None).unwrap();
        }
        let seqs: Vec<_> = s.messages(&w, &t).unwrap().iter().map(|m| m.seq).collect();
        assert_eq!(seqs, [1, 2, 3]);
        s.delete_thread(&w, &t).unwrap();
        assert!(s.messages(&w, &t).unwrap().is_empty());
    }

    #[test]
    fn what_was_asked_stays_in_its_project() {
        let s = store();
        let (a, b) = (s.open_workspace("C:/a", "a").unwrap().id, s.open_workspace("C:/b", "b").unwrap().id);
        for (w, body) in [(&a, "uno"), (&a, "dos"), (&b, "ajeno")] {
            let t = s.create_thread(w, "T", "codex").unwrap();
            s.add_message(w, &t, "user", body, None).unwrap();
            s.add_message(w, &t, "agent", "respuesta", None).unwrap();
        }
        let mut asked = s.asked(&a).unwrap();
        asked.sort();
        assert_eq!(asked, ["dos", "uno"]);
    }

    #[test]
    fn reopening_a_folder_keeps_its_identity() {
        let s = store();
        let first = s.open_workspace("C:/a", "a").unwrap();
        assert_eq!(first, s.open_workspace("C:/a", "a").unwrap());
        assert_eq!(s.recent().unwrap().len(), 1);
    }
}
