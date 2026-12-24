//! A proposed change belongs to the host. The webview only decides whether
//! to apply it. Recheck the exact bytes, path and file mode after that decision.
use super::{
    APPLY, CONFLICT, Checkpoint, Entry, FILE_LIMIT, Response, Snapshot, UNSUPPORTED, current, digest,
    has_secret, install, normalized, project,
};
use crate::permissions::sensitive;
use covalos_desktop::workspace::check_source;
use std::{path::Path, sync::PoisonError};

const INVALID: &str =
    "No se pudo verificar el cambio. Pedile un fragmento original que aparezca una sola vez.";

fn reviewed_file(root: &Path, path: &str) -> Response<Option<Snapshot>> {
    check_source(path)?;
    if sensitive(path) {
        return Err(UNSUPPORTED.into());
    }
    current(root, path)
}

fn revision(snapshot: Option<Snapshot>) -> Option<String> {
    snapshot.map(|s| format!("{}:{}", s.mode, digest(s.text)))
}

pub(crate) fn revision_of(root: &Path, path: &str) -> Response<Option<String>> {
    reviewed_file(root, path).map(revision)
}

pub(crate) struct Proposal {
    path: String,
    before: Option<Snapshot>,
    after: Snapshot,
}

impl Checkpoint {
    /// Don't count a user's save made while the provider was thinking as part
    /// of this turn. Claude may already have streamed its next, unapplied edit.
    pub(crate) fn review_revision(&self, path: &str) -> Response<Option<String>> {
        let disk = reviewed_file(&self.root, path)?;
        let latest = self.journal.entry(path).ok();
        let prior = self
            .previous
            .as_ref()
            .filter(|(p, _)| super::key(p) == super::key(path))
            .and_then(|(_, old)| old.as_ref());
        let matches = |entry: &Entry| entry.reason.is_none() && entry.matches(disk.as_ref());
        if !latest.is_some_and(matches) && !prior.is_some_and(matches) && disk != self.base.before(path)? {
            return Err(CONFLICT.into());
        }
        Ok(revision(disk))
    }

    pub(crate) fn proposed(&self, path: &str, old: Option<&str>, new: &str) -> Response<Proposal> {
        let disk = reviewed_file(&self.root, path)?;
        let before = self.base.before(path)?;
        if disk != before {
            return Err(CONFLICT.into());
        }
        let mut text = match (&before, old) {
            (None, None) if !new.trim().is_empty() => new.to_owned(),
            (Some(s), Some(old)) => {
                let original = normalized(&s.text);
                if old.is_empty()
                    || original.matches(old).take(2).count() != 1
                    || original.contains('\r')
                    || old == new
                {
                    return Err(INVALID.into());
                }
                let mut text = original.replacen(old, new, 1);
                if s.text.contains("\r\n") {
                    if s.text.matches("\r\n").count() != s.text.matches('\n').count() {
                        return Err(UNSUPPORTED.into());
                    }
                    text = text.replace('\n', "\r\n");
                }
                text
            }
            _ => return Err(INVALID.into()),
        };
        if before.as_ref().is_some_and(|s| s.text.starts_with('\u{feff}')) {
            text.insert(0, '\u{feff}');
        }
        if text.len() > FILE_LIMIT || text.contains('\0') || has_secret(&text) {
            return Err(UNSUPPORTED.into());
        }
        // Match read_file on platforms without Unix mode bits.
        let mode = before.as_ref().map_or(if cfg!(unix) { 0o600 } else { 0 }, |s| s.mode);
        Ok(Proposal { path: path.into(), before, after: Snapshot { text, mode } })
    }

    pub(crate) fn apply_proposal(&mut self, proposal: Proposal) -> Response<()> {
        let _guard = APPLY.lock().unwrap_or_else(PoisonError::into_inner);
        let Proposal { path, before, after } = proposal;
        if project(&self.root)? != self.journal.project || self.journal.index(&path).is_some() {
            return Err(CONFLICT.into());
        }
        install(&self.root, &path, before.as_ref(), Some(&after))?;
        self.remember(Entry {
            path,
            before,
            original_after: Some(after),
            partial: None,
            restored: false,
            pending: false,
            reason: None,
        });
        Ok(())
    }
}
