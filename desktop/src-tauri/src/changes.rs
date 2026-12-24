//! Git view of the project folder. A change here says what differs, never who made it.
use crate::{files, store::Response};
use covalos_engine::process::{ProcessLimits, isolated, run_limited};
use serde::Serialize;
use std::{collections::HashMap, path::Path, time::Duration};

#[derive(Serialize, Debug, PartialEq)]
pub struct Change {
    pub path: String,
    pub kind: &'static str,
    pub added: Option<u32>,
    pub removed: Option<u32>,
}
#[derive(Serialize, Debug)]
pub struct Changes {
    pub branch: Option<String>,
    pub items: Vec<Change>,
}

fn git(root: &Path, args: &[&str]) -> Response<String> {
    let mut command = isolated("git", args);
    command.current_dir(root).env("GIT_OPTIONAL_LOCKS", "0").env("GIT_TERMINAL_PROMPT", "0");
    let limits = ProcessLimits { wall: Duration::from_secs(15), max_output_bytes: 4 * 1024 * 1024 };
    let done = run_limited(command, limits).map_err(|_| "No se encontró Git.".to_owned())?;
    if done.success {
        Ok(done.output)
    } else if done.timed_out {
        Err("Git tardó demasiado en responder.".into())
    } else {
        Err(done.output.trim().to_owned())
    }
}

pub fn list(root: &Path) -> Response<Changes> {
    let status = match git(
        root,
        &[
            "-c",
            "core.quotepath=off",
            "status",
            "--porcelain=v1",
            "-z",
            "--branch",
            "--untracked-files=all",
            "--no-renames",
            "--",
            ".",
        ],
    ) {
        Ok(s) => s,
        Err(e) if e.contains("not a git repository") => {
            return Ok(Changes { branch: None, items: Vec::new() });
        }
        Err(e) => return Err(e),
    };
    let prefix = git(root, &["rev-parse", "--show-prefix"])?;
    let prefix = prefix.trim();
    let mut lines: HashMap<String, (Option<u32>, Option<u32>)> = HashMap::new();
    // Fails before the first commit; the list is still useful without counts.
    if let Ok(stat) = git(root, &["diff", "HEAD", "--numstat", "-z", "--no-renames", "--relative", "--", "."])
    {
        for row in stat.split_terminator('\0') {
            let mut f = row.splitn(3, '\t');
            if let (Some(a), Some(r), Some(p)) = (f.next(), f.next(), f.next()) {
                lines.insert(p.into(), (a.parse().ok(), r.parse().ok()));
            }
        }
    }
    let mut fields = status.split_terminator('\0');
    let branch = fields.next().and_then(|h| h.strip_prefix("## ")).map(|h| {
        let h = h.strip_prefix("No commits yet on ").unwrap_or(h);
        h.split("...").next().unwrap_or(h).to_owned()
    });
    let items = fields
        .filter_map(|row| {
            let (code, path) = (row.get(..2)?, row.get(3..)?.strip_prefix(prefix)?);
            let kind = match code {
                "??" => "new",
                c if c.contains('U') || c == "AA" || c == "DD" => "conflict",
                c if c.contains('D') => "deleted",
                c if c.contains('A') => "new",
                _ => "edited",
            };
            let (added, removed) = lines.get(path).copied().unwrap_or_default();
            Some(Change { path: path.into(), kind, added, removed })
        })
        .take(500)
        .collect();
    Ok(Changes { branch, items })
}

/// The committed text of a file, or an empty one when Git does not have it yet.
pub fn base(root: &Path, relative: &str) -> Response<String> {
    files::resolve(root, relative)?;
    Ok(git(root, &["show", &format!("HEAD:./{relative}")]).unwrap_or_default().replace("\r\n", "\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn reports_edits_new_and_deleted_files_with_their_size() {
        let d = tempfile::tempdir().unwrap();
        let r = files::root(d.path()).unwrap();
        assert!(list(&r).unwrap().branch.is_none());
        git(&r, &["init", "-q", "-b", "main"]).unwrap();
        fs::write(r.join("a b.txt"), "1\n2\n").unwrap();
        fs::write(r.join("gone.txt"), "x\n").unwrap();
        git(&r, &["add", "."]).unwrap();
        git(&r, &["-c", "user.name=t", "-c", "user.email=t@example.test", "commit", "-qm", "base"]).unwrap();
        fs::write(r.join("a b.txt"), "1\n3\n4\n").unwrap();
        fs::remove_file(r.join("gone.txt")).unwrap();
        fs::write(r.join("ñ.txt"), "n").unwrap();
        let c = list(&r).unwrap();
        assert_eq!(c.branch.as_deref(), Some("main"));
        let mut seen: Vec<_> =
            c.items.iter().map(|i| (i.path.as_str(), i.kind, i.added, i.removed)).collect();
        seen.sort();
        assert_eq!(
            seen,
            [
                ("a b.txt", "edited", Some(2), Some(1)),
                ("gone.txt", "deleted", Some(0), Some(1)),
                ("ñ.txt", "new", None, None),
            ]
        );
        assert_eq!(base(&r, "a b.txt").unwrap(), "1\n2\n");
        assert_eq!(base(&r, "ñ.txt").unwrap(), "");
    }
}
