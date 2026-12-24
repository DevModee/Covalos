//! Project files. Paths from the page are relative and can never leave the project root.
use crate::store::Response;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};

const MAX_BYTES: u64 = 1024 * 1024;
const MAX_INDEX: usize = 20_000;
const BOM: &str = "\u{feff}";

#[derive(Serialize, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub dir: bool,
}
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub path: String,
    pub text: String,
    pub hash: String,
    /// Set when saving would rewrite bytes the person did not edit.
    pub read_only: Option<&'static str>,
}

pub fn root(path: &Path) -> Response<PathBuf> {
    let real = path.canonicalize().map_err(|_| "La carpeta ya no existe o no se puede leer.".to_owned())?;
    if !real.is_dir() {
        return Err("Elegí una carpeta.".into());
    }
    // Drop the verbatim prefix: Git and the provider CLIs do not accept it as a working folder.
    let text = real.to_string_lossy();
    Ok(match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => real,
    })
}

pub fn resolve(root: &Path, relative: &str) -> Response<PathBuf> {
    let rel = Path::new(relative);
    let inside = rel.components().all(|c| matches!(c, Component::Normal(_)));
    // A colon would address an alternate data stream on Windows.
    if !inside || relative.contains(':') {
        return Err("Esa ruta está fuera del proyecto.".into());
    }
    let path = root.join(rel);
    let base = root.canonicalize().map_err(|_| "La carpeta del proyecto no está disponible.")?;
    let mut probe = path.as_path();
    let real = loop {
        if let Ok(real) = probe.canonicalize() {
            break real;
        }
        probe = probe.parent().ok_or("Esa ruta está fuera del proyecto.")?;
    };
    if !real.starts_with(&base) {
        return Err("Ese enlace apunta fuera del proyecto.".into());
    }
    Ok(path)
}

pub fn relative(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let text = rel.to_string_lossy().replace('\\', "/");
    (!text.is_empty()).then_some(text)
}

/// Folders whose churn is never interesting in the tree, the index or the watcher.
pub fn noisy(relative: &str) -> bool {
    relative.split('/').any(|p| matches!(p, ".git" | "node_modules" | "target" | ".next" | "dist" | ".cache"))
}

pub fn list(root: &Path, dir: &str) -> Response<Vec<Entry>> {
    let path = resolve(root, dir)?;
    let mut out: Vec<Entry> = fs::read_dir(&path)
        .map_err(|e| format!("No se pudo abrir la carpeta ({e})."))?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let kind = e.file_type().ok()?;
            if name == ".git" || kind.is_symlink() {
                return None;
            }
            Some(Entry { path: relative(root, &e.path())?, name, dir: kind.is_dir() })
        })
        .collect();
    out.sort_by_cached_key(|e| (!e.dir, e.name.to_lowercase()));
    Ok(out)
}

pub fn index(root: &Path) -> Vec<String> {
    ignore::WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .filter_entry(|e| !matches!(e.file_name().to_str(), Some(".git" | "node_modules" | "target")))
        .build()
        .flatten()
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .filter_map(|e| relative(root, e.path()))
        .take(MAX_INDEX)
        .collect()
}

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn load(root: &Path, relative: &str) -> Response<(PathBuf, String, String)> {
    let path = resolve(root, relative)?;
    let meta = fs::metadata(&path).map_err(|_| "El archivo ya no existe.".to_owned())?;
    if !meta.is_file() {
        return Err("Eso no es un archivo.".into());
    }
    if meta.len() > MAX_BYTES {
        return Err("El archivo supera 1 MB. Abrilo con otra herramienta.".into());
    }
    let bytes = fs::read(&path).map_err(|e| format!("No se pudo leer el archivo ({e})."))?;
    let digest = hash(&bytes);
    if bytes.contains(&0) {
        return Err("Es un archivo binario.".into());
    }
    let text = String::from_utf8(bytes).map_err(|_| "El archivo no usa UTF-8.".to_owned())?;
    Ok((path, text, digest))
}

pub fn read(root: &Path, relative: &str) -> Response<Document> {
    let (_, text, hash) = load(root, relative)?;
    let crlf = text.matches("\r\n").count();
    let mixed = crlf != 0 && crlf != text.matches('\n').count() || text.replace("\r\n", "").contains('\r');
    Ok(Document {
        path: relative.into(),
        text: text.trim_start_matches(BOM).replace("\r\n", "\n"),
        hash,
        read_only: mixed.then_some("Mezcla finales de línea. Se abre en solo lectura para no reescribirlo."),
    })
}

/// Saves only when the file on disk is still the one that was opened.
pub fn save(root: &Path, relative: &str, text: &str, base: &str) -> Response<String> {
    let (path, old, current) = load(root, relative)?;
    if current != base {
        return Err("conflict".into());
    }
    let mut out = text.replace("\r\n", "\n");
    if old.contains("\r\n") {
        out = out.replace('\n', "\r\n");
    }
    if old.starts_with(BOM) {
        out.insert_str(0, BOM);
    }
    if out.len() as u64 > MAX_BYTES {
        return Err("El archivo supera 1 MB.".into());
    }
    let fail = |e: std::io::Error| format!("No se pudo guardar ({e}). Tu texto sigue en el editor.");
    let permissions = fs::metadata(&path).map_err(fail)?.permissions();
    if permissions.readonly() {
        return Err("El archivo es de solo lectura.".into());
    }
    let mut temp = tempfile::Builder::new()
        .prefix(".covalos-")
        .tempfile_in(path.parent().ok_or("Ruta inválida.")?)
        .map_err(fail)?;
    temp.write_all(out.as_bytes()).map_err(fail)?;
    temp.as_file().sync_all().map_err(fail)?;
    let _ = fs::set_permissions(temp.path(), permissions);
    temp.persist(&path).map_err(|e| fail(e.error))?;
    Ok(hash(out.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_cannot_leave_the_project() {
        let d = tempfile::tempdir().unwrap();
        let r = root(d.path()).unwrap();
        for bad in ["../x", "a/../../x", "/etc", "C:/Windows", "C:x", "a.txt:stream", "./a"] {
            assert!(resolve(&r, bad).is_err(), "{bad}");
        }
        assert!(resolve(&r, "src/new.rs").is_ok());
        assert!(resolve(&r, "").is_ok());
    }

    #[test]
    fn saving_keeps_line_endings_and_bom() {
        let d = tempfile::tempdir().unwrap();
        let r = root(d.path()).unwrap();
        fs::write(r.join("a.txt"), "\u{feff}uno\r\ndos\r\n").unwrap();
        let doc = read(&r, "a.txt").unwrap();
        assert_eq!(doc.text, "uno\ndos\n");
        save(&r, "a.txt", "uno\ntres\n", &doc.hash).unwrap();
        assert_eq!(fs::read(r.join("a.txt")).unwrap(), "\u{feff}uno\r\ntres\r\n".as_bytes());
    }

    #[test]
    fn a_change_made_by_someone_else_is_never_overwritten() {
        let d = tempfile::tempdir().unwrap();
        let r = root(d.path()).unwrap();
        fs::write(r.join("a.txt"), "uno").unwrap();
        let doc = read(&r, "a.txt").unwrap();
        fs::write(r.join("a.txt"), "del agente").unwrap();
        assert_eq!(save(&r, "a.txt", "mío", &doc.hash), Err("conflict".into()));
        assert_eq!(fs::read_to_string(r.join("a.txt")).unwrap(), "del agente");
    }

    #[test]
    fn mixed_line_endings_and_binaries_are_not_editable() {
        let d = tempfile::tempdir().unwrap();
        let r = root(d.path()).unwrap();
        fs::write(r.join("m.txt"), "a\r\nb\n").unwrap();
        fs::write(r.join("b.bin"), [1, 0, 2]).unwrap();
        assert!(read(&r, "m.txt").unwrap().read_only.is_some());
        assert!(read(&r, "b.bin").is_err());
    }

    #[test]
    fn the_tree_lists_folders_first_and_the_index_respects_gitignore() {
        let d = tempfile::tempdir().unwrap();
        let r = root(d.path()).unwrap();
        fs::create_dir_all(r.join("src")).unwrap();
        fs::create_dir_all(r.join(".git")).unwrap();
        fs::write(r.join("a.txt"), "").unwrap();
        fs::write(r.join("secret.log"), "").unwrap();
        fs::write(r.join("src/b.rs"), "").unwrap();
        fs::write(r.join(".gitignore"), "*.log").unwrap();
        let names: Vec<_> = list(&r, "").unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["src", ".gitignore", "a.txt", "secret.log"]);
        let mut all = index(&r);
        all.sort();
        assert_eq!(all, [".gitignore", "a.txt", "src/b.rs"]);
    }
}
