//! Closed path grammar for operations initiated outside the editor. Work with
//! open directory handles so a later rename cannot redirect a pending write.
use super::Result;
use cap_std::fs::{Dir, Metadata, OpenOptions};
use sha2::{Digest, Sha256};
use std::{
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

const BAD: &str = "La ruta no es un archivo permitido del proyecto.";
const IO: &str = "No se pudo acceder al archivo del proyecto.";
pub(crate) const MAX_FILE: usize = 1024 * 1024;

pub(crate) fn id() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| "No se pudo generar un identificador.")?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn invisible(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

pub(crate) fn validate(relative: &str) -> Result<()> {
    if relative.len() > 1024
        || relative.chars().any(invisible)
        || relative.contains(['\\', ':', '*', '?', '<', '>', '"', '|'])
    {
        return Err(BAD.into());
    }
    for part in relative.split('/') {
        let name = part.to_ascii_lowercase();
        let stem = name.split('.').next().unwrap_or_default().trim_end();
        if part.is_empty()
            || part.len() > 255
            || part.ends_with(['.', ' '])
            || matches!(name.as_str(), ".git" | ".hg" | ".svn")
            || name.starts_with("git~")
            || name.starts_with(".git~")
            || matches!(stem, "con" | "prn" | "aux" | "nul" | "conout$" | "conin$")
            || ((stem.starts_with("com") || stem.starts_with("lpt"))
                && stem[3..].chars().count() == 1
                && stem.ends_with(|c: char| c.is_ascii_digit() || matches!(c, '¹' | '²' | '³')))
        {
            return Err(BAD.into());
        }
    }
    Ok(())
}

pub(crate) fn sensitive_path(path: &str) -> bool {
    path.split('/').any(|part| {
        let s = part.to_ascii_lowercase();
        s == ".env"
            || s.starts_with(".env.")
            || s.ends_with(".pem")
            || s.ends_with(".key")
            || s.ends_with(".p12")
            || s.ends_with(".pfx")
            || s.starts_with("id_rsa")
            || s.starts_with("id_ed25519")
            || matches!(
                s.as_str(),
                ".ssh"
                    | ".aws"
                    | ".npmrc"
                    | ".netrc"
                    | ".credentials"
                    | "credentials.json"
                    | ".git-credentials"
            )
    })
}

pub fn check_source(path: &str) -> Result<()> {
    validate(path)?;
    if sensitive_path(path) || path.split('/').any(|s| s.eq_ignore_ascii_case(".covalos")) {
        return Err(BAD.into());
    }
    Ok(())
}

pub(crate) fn canonical(root: &Path) -> Result<PathBuf> {
    let path = root.canonicalize().map_err(|_| BAD)?;
    if !path.is_dir() {
        return Err(BAD.into());
    }
    #[cfg(windows)]
    if let Some(p) = path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        if p.starts_with("UNC\\") {
            return Err("Elegí un proyecto local.".into());
        }
        return Ok(PathBuf::from(p));
    }
    Ok(path)
}

pub(crate) fn open_dir(root: &Path) -> Result<Dir> {
    Dir::open_ambient_dir(root, cap_std::ambient_authority()).map_err(|_| IO.into())
}

pub(crate) fn link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use cap_std::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.is_symlink()
}

pub(crate) fn child(dir: &Dir, name: &str) -> Result<Dir> {
    let meta = dir.symlink_metadata(name).map_err(|_| BAD)?;
    if !meta.is_dir() || link(&meta) {
        return Err(BAD.into());
    }
    dir.open_dir(name).map_err(|_| BAD.into())
}

pub(crate) fn parent<'a>(root: &Dir, relative: &'a str) -> Result<(Dir, &'a str)> {
    validate(relative)?;
    let mut dir = root.try_clone().map_err(|_| IO)?;
    let mut parts = relative.split('/');
    let name = parts.next_back().ok_or(BAD)?;
    for part in parts {
        dir = child(&dir, part)?;
    }
    Ok((dir, name))
}

/// None means genuinely missing (not unreadable, too big or a broken link).
pub(crate) fn read(dir: &Dir, name: &str, limit: usize) -> Result<Option<Vec<u8>>> {
    let meta = match dir.symlink_metadata(name) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(IO.into()),
        Ok(meta) => meta,
    };
    if !meta.is_file() || link(&meta) || meta.len() > limit as u64 {
        return Err(BAD.into());
    }
    let mut bytes = Vec::new();
    dir.open(name).map_err(|_| IO)?.take(limit as u64 + 1).read_to_end(&mut bytes).map_err(|_| IO)?;
    if bytes.len() > limit {
        return Err(BAD.into());
    }
    Ok(Some(bytes))
}

/// Compare the expected disk digest just before replacing. The temporary file
/// is a new inode, never a hard link to the live document.
pub(crate) fn replace(dir: &Dir, name: &str, expected: Option<&str>, bytes: &[u8]) -> Result<String> {
    publish(dir, name, expected, bytes, || Ok(()))
}

pub(crate) fn publish(
    dir: &Dir,
    name: &str,
    expected: Option<&str>,
    bytes: &[u8],
    authorize: impl FnOnce() -> Result<()>,
) -> Result<String> {
    if bytes.len() > MAX_FILE {
        return Err("El archivo supera 1 MB.".into());
    }
    let current = || -> Result<()> {
        let before = read(dir, name, MAX_FILE)?;
        if before.as_deref().map(hash).as_deref() != expected {
            return Err("conflict".into());
        }
        Ok(())
    };
    current()?;
    let temp = format!(".covalos-{}", id()?);
    let mut file = dir.open_with(&temp, OpenOptions::new().write(true).create_new(true)).map_err(|_| IO)?;
    let write = || -> Result<()> {
        file.write_all(bytes).map_err(|_| IO)?;
        if expected.is_some() {
            let permissions = dir.symlink_metadata(name).map_err(|_| IO)?.permissions();
            if permissions.readonly() {
                return Err("El archivo es de solo lectura.".into());
            }
            file.set_permissions(permissions).map_err(|_| IO)?;
        }
        file.sync_all().map_err(|_| IO)?;
        drop(file);
        current()?;
        authorize()?;
        if expected.is_some() {
            dir.rename(&temp, dir, name).map_err(|_| IO)?;
        } else {
            // Publish with create-new semantics. A concurrent creator wins.
            dir.hard_link(&temp, dir, name).map_err(|_| "conflict")?;
            let _ = dir.remove_file(&temp);
        }
        Ok(())
    };
    if let Err(error) = write() {
        let _ = dir.remove_file(&temp);
        return Err(error);
    }
    Ok(hash(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn rejects_escapes_devices_aliases_and_private_targets() {
        for p in [
            "",
            "..",
            ".",
            "/a",
            "a/",
            "a//b",
            "../file",
            "a/../b",
            "C:/x",
            r"..\a",
            "lib:a",
            ".GIT/config",
            "git~1/hooks",
            "a./b",
            "con.txt",
            "prn",
            "LPT1.exe",
            "foo/aux.txt",
            "x/COM²",
            ".env",
            ".env.local",
            "key.pem",
            ".covalos/graveyard.json",
            "a\u{202e}txt",
        ] {
            assert!(check_source(p).is_err(), "{p}");
        }
        assert!(check_source("src/mi módulo.tsx").is_ok());
    }

    #[test]
    fn a_revocation_during_staging_keeps_the_destination_and_removes_the_temp_file() {
        let d = tempfile::tempdir().unwrap();
        let dir = open_dir(d.path()).unwrap();
        let rev = replace(&dir, "file", None, b"saved").unwrap();
        let denied = publish(&dir, "file", Some(&rev), b"late", || Err("stale".into()));
        assert!(denied.is_err());
        assert_eq!(fs::read(d.path().join("file")).unwrap(), b"saved");
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
    }

    #[test]
    fn optimistic_replace_never_updates_a_linked_original_in_place() {
        let d = tempfile::tempdir().unwrap();
        let dir = open_dir(d.path()).unwrap();
        let hash = replace(&dir, "a", None, b"old").unwrap();
        fs::hard_link(d.path().join("a"), d.path().join("linked")).unwrap();
        assert!(replace(&dir, "a", None, b"wrong").is_err());
        replace(&dir, "a", Some(&hash), b"new").unwrap();
        assert!(replace(&dir, "a", Some(&hash), b"wrong").is_err());
        assert_eq!(fs::read(d.path().join("a")).unwrap(), b"new");
        assert_eq!(fs::read(d.path().join("linked")).unwrap(), b"old");
    }
}
