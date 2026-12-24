//! A disposable snapshot outside the project. Never hard-link editable files,
//! junction a dependency directory, or let a verifier run in the original tree.
use super::{Result, paths};
use cap_std::fs::Dir;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Read, Write},
    path::Path,
};
use tempfile::TempDir;

const COPY_ERROR: &str = "No se pudo aislar el proyecto para verificarlo.";
const LIMIT: &str = "El proyecto supera el límite de la copia de verificación.";
const MAX_BYTES: u64 = 768 * 1024 * 1024;
const MAX_ENTRIES: u32 = 60_000;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Buffer {
    pub path: String,
    /// None uses the current on-disk version. Some("") means an empty buffer.
    pub text: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct Copies {
    pub reflinked: u32,
    pub copied: u32,
    pub overlays: u32,
    pub skipped: u32,
}

pub(crate) struct Snapshot {
    pub dir: TempDir,
    pub copies: Copies,
    pub changed: Vec<String>,
}

struct Copying<'a> {
    attempts: bool,
    entries: u32,
    bytes: u64,
    stats: Copies,
    active: &'a dyn Fn() -> bool,
}

fn skip(name: &str, dependency: bool) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        ".git" | ".covalos" | ".qa" | ".cache" | ".next" | ".turbo" | ".idea" | ".svn" | ".bin"
    ) || (!dependency && matches!(name.to_ascii_lowercase().as_str(), "target" | "dist" | "coverage"))
        || name.starts_with(".covalos-")
        || paths::sensitive_path(name)
}

impl Copying<'_> {
    fn folder(&mut self, source: &Dir, target: &Path, depth: u8, dependency: bool) -> Result<()> {
        if depth > 48 {
            return Err(LIMIT.into());
        }
        for entry in source.entries().map_err(|_| COPY_ERROR)? {
            if !(self.active)() {
                return Err("stale".into());
            }
            self.entries += 1;
            if self.entries > MAX_ENTRIES {
                return Err(LIMIT.into());
            }
            let entry = entry.map_err(|_| COPY_ERROR)?;
            let name = entry.file_name().into_string().map_err(|_| COPY_ERROR)?;
            if skip(&name, dependency) {
                self.stats.skipped += 1;
                continue;
            }
            paths::validate(&name)?;
            let meta = source.symlink_metadata(&name).map_err(|_| COPY_ERROR)?;
            let destination = target.join(&name);
            if paths::link(&meta) || (!meta.is_dir() && !meta.is_file()) {
                self.stats.skipped += 1;
            } else if meta.is_dir() {
                fs::create_dir(&destination).map_err(|_| COPY_ERROR)?;
                // Many checking tools are shipped as node_modules/<tool>/dist.
                self.folder(
                    &paths::child(source, &name)?,
                    &destination,
                    depth + 1,
                    dependency || name.eq_ignore_ascii_case("node_modules"),
                )?;
            } else {
                self.bytes = self.bytes.saturating_add(meta.len());
                if self.bytes > MAX_BYTES {
                    return Err(LIMIT.into());
                }
                let file = source.open(&name).map_err(|_| COPY_ERROR)?.into_std();
                if self.attempts && reflink_copy::reflink_file_to_path(&file, &destination).is_ok() {
                    self.stats.reflinked += 1;
                } else {
                    let permissions = file.metadata().map_err(|_| COPY_ERROR)?.permissions();
                    let mut dest = fs::File::create_new(&destination).map_err(|_| COPY_ERROR)?;
                    let len = io::copy(&mut file.take(meta.len() + 1), &mut dest).map_err(|_| COPY_ERROR)?;
                    if len != meta.len() {
                        return Err("El proyecto cambió durante la copia. Volvé a verificar.".into());
                    }
                    dest.set_permissions(permissions).map_err(|_| COPY_ERROR)?;
                    self.stats.copied += 1;
                }
            }
        }
        Ok(())
    }
}

impl Snapshot {
    pub fn create(
        root: &Path,
        scratch: &Path,
        changes: &[Buffer],
        active: &dyn Fn() -> bool,
    ) -> Result<Self> {
        let scratch = paths::canonical(scratch)?;
        let root = paths::canonical(root)?;
        if scratch.starts_with(&root) || changes.len() > 32 {
            return Err(COPY_ERROR.into());
        }
        let mut names = BTreeSet::new();
        let mut bytes = 0;
        for change in changes {
            paths::check_source(&change.path)?;
            if change.path.split('/').any(|s| skip(s, false) || s.eq_ignore_ascii_case("node_modules"))
                || !names.insert(change.path.to_lowercase())
            {
                return Err(COPY_ERROR.into());
            }
            if let Some(text) = &change.text {
                bytes += text.len();
                if text.contains('\0') || text.len() > paths::MAX_FILE || bytes > 4 * paths::MAX_FILE {
                    return Err(LIMIT.into());
                }
            }
        }
        let dir = tempfile::Builder::new().prefix("shadow-").tempdir_in(&scratch).map_err(|_| COPY_ERROR)?;
        let attempts = !matches!(
            reflink_copy::check_reflink_support(&root, dir.path()),
            Ok(reflink_copy::ReflinkSupport::NotSupported)
        );
        let mut copying = Copying { attempts, entries: 0, bytes: 0, stats: Copies::default(), active };
        copying.folder(&paths::open_dir(&root)?, dir.path(), 0, false)?;
        let directory = paths::open_dir(dir.path())?;
        for buffer in changes {
            let (parent, name) = paths::parent(&directory, &buffer.path)?;
            if let Some(text) = &buffer.text {
                let mut dest = parent.create(name).map_err(|_| COPY_ERROR)?;
                dest.write_all(text.as_bytes()).map_err(|_| COPY_ERROR)?;
                copying.stats.overlays += 1;
            } else if !parent.symlink_metadata(name).is_ok_and(|m| m.is_file() && !paths::link(&m)) {
                return Err(COPY_ERROR.into());
            }
        }
        Ok(Self { dir, copies: copying.stats, changed: changes.iter().map(|c| c.path.clone()).collect() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keep_dependency_distributions_but_exclude_generated_project_outputs() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("source");
        for name in ["dist", "node_modules/tool/dist", "node_modules/tool/.env"] {
            fs::create_dir_all(project.join(name)).unwrap();
            fs::write(project.join(name).join("entry.js"), "module.exports = 1;").unwrap();
        }
        let snap = Snapshot::create(&project, temp.path(), &[], &|| true).unwrap();
        let dir = snap.dir.path();
        assert!(dir.join("node_modules/tool/dist/entry.js").exists());
        assert!(!dir.join("dist").exists());
        assert!(!dir.join("node_modules/tool/.env").exists());
    }

    #[test]
    fn overlays_are_disposable_and_private_files_stay_out() {
        let temp = tempfile::tempdir().unwrap();
        let project = temp.path().join("source");
        fs::create_dir_all(project.join("src")).unwrap();
        fs::write(project.join("src/lib.ts"), "saved").unwrap();
        fs::write(project.join(".env.local"), "private").unwrap();
        fs::write(project.join(".git"), "gitdir: outside").unwrap();
        fs::write(project.join("config"), "original").unwrap();
        let changes = [Buffer { path: "src/lib.ts".into(), text: Some("typing".into()) }];
        let snap = Snapshot::create(&project, temp.path(), &changes, &|| true).unwrap();
        let dir = snap.dir.path().to_path_buf();
        assert_eq!(snap.copies.copied + snap.copies.reflinked, 2);
        assert_eq!(snap.copies.overlays, 1);
        assert_eq!(fs::read_to_string(dir.join("src/lib.ts")).unwrap(), "typing");
        assert!(!dir.join(".git").exists() && !dir.join(".env.local").exists());
        fs::write(dir.join("config"), "tool wrote").unwrap();
        drop(snap);
        assert!(!dir.exists());
        assert_eq!(fs::read_to_string(project.join("config")).unwrap(), "original");
        assert_eq!(fs::read_to_string(project.join("src/lib.ts")).unwrap(), "saved");
        assert!(Snapshot::create(&project, &project, &changes, &|| true).is_err());
        assert!(Snapshot::create(&project, temp.path(), &changes, &|| false).is_err());
        for bad in ["../outside", ".env", ".git/config", "node_modules/code.js", ".covalos/config"] {
            let overlay = [Buffer { path: bad.into(), text: Some("x".into()) }];
            assert!(Snapshot::create(&project, temp.path(), &overlay, &|| true).is_err());
        }
    }
}
