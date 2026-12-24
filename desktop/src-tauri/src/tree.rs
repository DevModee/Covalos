//! Operations from the project tree. An occupied destination is never replaced.
use crate::store::Response;
use serde::Deserialize;
use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    File { path: String },
    Folder { path: String },
    Move { path: String, to: String },
    Trash { path: String },
}

fn check_name(name: &str) -> Response<()> {
    // Validate the wire spelling before Path can collapse "a/./b" or "a//b".
    // Win32 strips trailing dots/spaces, recognizes device names even before
    // extensions and can address an NTFS stream after a colon.
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "NUL" | "AUX" | "PRN" | "CON" | "CONIN$" | "CONOUT$")
        || matches!(
            stem.strip_prefix("COM").or_else(|| stem.strip_prefix("LPT")),
            Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
        );
    if name.is_empty()
        || name.ends_with(['.', ' '])
        || name.chars().any(char::is_control)
        || name.contains(['\\', '/', ':', '<', '>', '"', '|', '?', '*'])
        || device
    {
        return Err("Usá nombres válidos y rutas relativas al proyecto, con / entre carpetas.".into());
    }
    if name.eq_ignore_ascii_case(".git")
        || stem.strip_prefix("GIT~").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("La carpeta interna de Git está protegida.".into());
    }
    Ok(())
}

fn failure(err: io::Error) -> String {
    match err.kind() {
        ErrorKind::AlreadyExists => "Ya existe un archivo o carpeta con ese nombre.".into(),
        ErrorKind::NotFound => "La ruta ya no existe. Comprobá la carpeta de destino.".into(),
        _ => format!("No se pudo completar la operación ({err})."),
    }
}

fn inspect(path: &Path) -> Response<fs::Metadata> {
    let meta = fs::symlink_metadata(path).map_err(failure)?;
    // A junction, mount point or another Windows reparse point is not
    // necessarily classified as a symbolic link.
    #[cfg(windows)]
    let linked = {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let linked = meta.is_symlink();
    if linked || !(meta.is_file() || meta.is_dir()) {
        return Err("El árbol no permite modificar enlaces ni archivos especiales.".into());
    }
    Ok(meta)
}

fn target(root: &Path, relative: &str) -> Response<PathBuf> {
    let mut path = root.to_owned();
    for name in relative.split('/') {
        check_name(name)?;
        if !inspect(&path)?.is_dir() {
            return Err("La carpeta superior no es un directorio.".into());
        }
        path.push(name);
    }
    Ok(path)
}

/// A folder move or a trip to the bin must not take a nested repository
/// or a hidden junction with it. Never walk through a link.
fn check_source(path: &Path) -> Response<()> {
    let mut pending = vec![path.to_owned()];
    while let Some(item) = pending.pop() {
        if inspect(&item)?.is_dir() {
            for entry in fs::read_dir(item).map_err(failure)? {
                let entry = entry.map_err(failure)?;
                check_name(entry.file_name().to_str().ok_or("Hay un nombre ilegible en la carpeta.")?)?;
                pending.push(entry.path());
            }
        }
    }
    Ok(())
}

// std::fs::rename can replace a file created between a preflight check and
// the move. Require a single no-clobber operation from the OS instead.
#[cfg(windows)]
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    }
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (from, to) = (wide(from), wide(to));
    // SAFETY: two NUL-terminated UTF-16 strings live for the entire call.
    // No REPLACE_EXISTING, COPY_ALLOWED or delayed operations.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)?;
    Ok(())
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn move_new(_: &Path, _: &Path) -> io::Result<()> {
    Err(ErrorKind::Unsupported.into())
}

pub fn apply(root: &Path, action: Action) -> Response<()> {
    apply_with(root, action, |path| {
        // trash 5.4.2 uses ITransferSource::RecycleItem. When a drive has
        // no Recycle Bin this fails instead of falling back to a hard delete.
        trash::delete(path).map_err(|e| format!("No se pudo enviar a la papelera ({e})."))
    })
}

fn apply_with(root: &Path, action: Action, recycle: impl FnOnce(&Path) -> Response<()>) -> Response<()> {
    match action {
        Action::File { path } => fs::File::create_new(target(root, &path)?).map(drop).map_err(failure),
        Action::Folder { path } => fs::create_dir(target(root, &path)?).map_err(failure),
        Action::Move { path, to } => {
            let from = target(root, &path)?;
            let dest = target(root, &to)?;
            if dest.starts_with(&from) {
                return Err("Elegí un destino distinto y fuera de la carpeta que movés.".into());
            }
            check_source(&from)?;
            move_new(&from, &dest).map_err(failure)
        }
        Action::Trash { path } => {
            let source = target(root, &path)?;
            check_source(&source)?;
            recycle(&source)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create(root: &Path, path: &str) -> Response<()> {
        apply(root, Action::File { path: path.into() })
    }
    fn rename(root: &Path, from: &str, to: &str) -> Response<()> {
        apply(root, Action::Move { path: from.into(), to: to.into() })
    }

    #[test]
    fn create_and_move_preserve_existing_files_and_directories() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let action = serde_json::from_str(r#"{"kind":"folder","path":"diseño"}"#).unwrap();
        apply(root, action).unwrap();
        create(root, "diseño/nuevo.ts").unwrap();
        fs::write(root.join("diseño/nuevo.ts"), b"mine").unwrap();
        assert!(create(root, "diseño/nuevo.ts").is_err());
        create(root, "dest.ts").unwrap();
        assert!(rename(root, "diseño/nuevo.ts", "dest.ts").is_err());
        assert_eq!(fs::read(root.join("dest.ts")).unwrap(), b"");
        assert!(rename(root, "diseño", "diseño/adentro").is_err());
        rename(root, "diseño", "src").unwrap();
        rename(root, "src/nuevo.ts", "listo.ts").unwrap();
        assert_eq!(fs::read(root.join("listo.ts")).unwrap(), b"mine");
    }

    #[test]
    fn invalid_names_and_protected_locations_are_rejected() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        fs::create_dir(root.join("sub")).unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        for path in [
            "",
            "/file",
            "../x",
            "./x",
            "sub/../x",
            "sub/./x",
            "sub//x",
            "sub/",
            "C:foo",
            r"..\out",
            r"\\server\file",
            "a:b",
            "a.",
            "a ",
            "a\0b",
            "*",
            "Con.txt",
            "Lpt9",
            "COM¹.test",
            ".git/config",
            ".GIT",
            "git~1",
            "missing/file",
        ] {
            assert!(create(root, path).is_err(), "accepted {path:?}");
        }
        assert!(rename(root, "sub", ".git/z").is_err());
        assert!(rename(root, ".git", "other").is_err());
        assert!(serde_json::from_str::<Action>(r#"{"kind":"delete","path":"a"}"#).is_err());
        assert!(serde_json::from_str::<Action>(r#"{"kind":"move","path":"a"}"#).is_err());
    }

    #[test]
    fn a_failed_recycle_never_deletes_and_nested_repositories_are_protected() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        fs::create_dir(root.join("sub")).unwrap();
        fs::write(root.join("sub/item"), b"keep").unwrap();
        let action = || Action::Trash { path: "sub".into() };
        let result = apply_with(root, action(), |path| {
            assert_eq!(path, root.join("sub"));
            Err("no bin".into())
        });
        assert_eq!(result.unwrap_err(), "no bin");
        assert_eq!(fs::read(root.join("sub/item")).unwrap(), b"keep");
        fs::write(root.join("sub/.git"), b"gitdir: elsewhere").unwrap();
        assert!(apply_with(root, action(), |_| panic!("protected")).is_err());
        assert!(rename(root, "sub", "elsewhere").is_err());
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn links_are_rejected_as_ancestors_sources_and_descendants() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        fs::create_dir(root.join("sub")).unwrap();
        fs::create_dir(root.join("other")).unwrap();
        #[cfg(unix)]
        use std::os::unix::fs::symlink as link;
        #[cfg(windows)]
        use std::os::windows::fs::symlink_dir as link;
        if let Err(e) = link(root.join("other"), root.join("sub/link")) {
            // Windows may require Developer Mode or elevation to make a link.
            if cfg!(windows) && e.raw_os_error() == Some(1314) {
                return;
            }
            panic!("{e}");
        }
        assert!(create(root, "sub/link/a").is_err());
        assert!(rename(root, "sub/link", "x").is_err());
        assert!(rename(root, "sub", "x").is_err());
        assert!(rename(root, "other", "sub/link/file").is_err());
        assert!(!root.join("other/a").exists());
    }
}
