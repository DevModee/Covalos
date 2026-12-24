use crate::{App, files, store::Response};
use regex::{Regex, RegexBuilder};
use serde::Serialize;
use std::{
    collections::{HashMap, hash_map::Entry},
    fs::File,
    io::Read,
    path::Path,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

const MAX_FILE: u64 = 1024 * 1024;
const MAX_HITS: usize = 250;
const MAX_QUERY: usize = 1024;
const CANCELLED: &str = "Búsqueda cancelada.";

#[derive(Default)]
pub struct Search(Mutex<HashMap<(u32, u32), Arc<AtomicBool>>>);

impl Search {
    fn start(&self, key: (u32, u32)) -> Response<Arc<AtomicBool>> {
        let mut active = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match active.entry(key) {
            Entry::Occupied(_) => Err("Esa búsqueda ya está en curso.".into()),
            Entry::Vacant(slot) => Ok(slot.insert(Arc::default()).clone()),
        }
    }

    fn cancel(&self, key: (u32, u32)) {
        let active = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(flag) = active.get(&key) {
            flag.store(true, Ordering::Relaxed);
        }
    }

    fn finish(&self, key: (u32, u32)) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(&key);
    }
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Results {
    hits: Vec<Hit>,
    truncated: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Hit {
    path: String,
    line: usize,
    column: usize,
    length: usize,
    text: String,
}

#[tauri::command(async)]
pub async fn project_search(
    app: tauri::State<'_, App>,
    epoch: u32,
    id: u32,
    query: String,
    definition: bool,
    case_sensitive: bool,
) -> Response<Results> {
    let (_, root) = app.at(epoch)?;
    if query.is_empty() {
        return Ok(Results::default());
    }
    if query.len() > MAX_QUERY || query.contains(['\r', '\n']) {
        return Err("Escribí una búsqueda de una sola línea de hasta 1024 bytes.".into());
    }
    let key = (epoch, id);
    let flag = app.search.start(key)?;
    let worker = app.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        struct Active<'a>(&'a Search, (u32, u32));
        impl Drop for Active<'_> {
            fn drop(&mut self) {
                self.0.finish(self.1);
            }
        }
        let _active = Active(&worker.search, key);
        let cancelled = || flag.load(Ordering::Relaxed) || worker.at(epoch).is_err();
        scan(&root, &query, definition, case_sensitive, cancelled)
    })
    .await
    .map_err(|_| "No se pudo completar la búsqueda.")?
}

#[tauri::command]
pub fn search_cancel(app: tauri::State<'_, App>, epoch: u32, id: u32) -> Response<()> {
    app.at(epoch)?;
    app.search.cancel((epoch, id));
    Ok(())
}

enum Language {
    Keyword,
    HashComments,
    CStyle,
}

impl Language {
    fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "rs" | "go" | "swift" | "kt" | "kts" | "scala" => Some(Self::Keyword),
            "py" | "pyi" | "rb" | "sh" | "bash" | "ps1" => Some(Self::HashComments),
            "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" | "vue" | "svelte" | "c" | "h"
            | "cpp" | "cxx" | "cc" | "hpp" | "java" | "cs" | "php" => Some(Self::CStyle),
            _ => None,
        }
    }
}

struct Declarations {
    named: Regex,
    calls_with_body: Regex,
    tokens: Regex,
}

impl Declarations {
    fn new() -> Response<Self> {
        let compile =
            |pattern| Regex::new(pattern).map_err(|_| "No se pudo preparar la búsqueda.".to_owned());
        Ok(Self {
            named: compile(concat!(
                r"^\s*(?:(?:pub(?:\([^)]*\))?|export|default|declare|abstract|static|",
                r"async|unsafe|extern|open|override|private|protected|public|internal|",
                r"sealed|final|partial|local|mut|readonly)\s+)*",
                r"(?:fn|function\*?|def|class|struct|interface|trait|enum|type|const|let|",
                r"var|module|mod|namespace|record|object|fun|func(?:\s*\([^)]*\))?|",
                r"macro_rules!)\s+(?P<name>[\p{XID_Start}_$][\p{XID_Continue}$]*)",
            ))?,
            calls_with_body: compile(concat!(
                r"^\s*(?:(?:[\p{XID_Start}_$][\p{XID_Continue}$:<>,.?\[\]*&]*\s+)+)?",
                r"(?P<name>[\p{XID_Start}_$][\p{XID_Continue}$]*)\s*\([^;{}]*\)",
                r"(?:\s*:[^;{}]+)?\s*\{",
            ))?,
            // Consume quoted strings first so embedded comment markers are ignored.
            tokens: compile(
                r#"(?s)/\*.*?(?:\*/|\z)|//[^\r\n]*|"(?:\\.|[^"\\\r\n])*"|'(?:\\.|[^'\\\r\n])*'|`(?:\\.|[^`\\])*`"#,
            )?,
        })
    }
}

fn scan(
    root: &Path,
    query: &str,
    definition: bool,
    case_sensitive: bool,
    cancelled: impl Fn() -> bool,
) -> Response<Results> {
    let escaped = regex::escape(query);
    let pattern = if definition { format!(r"\A{escaped}\z") } else { escaped };
    let query = RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .build()
        .map_err(|_| "No se pudo preparar la búsqueda.")?;
    let declarations = definition.then(Declarations::new).transpose()?;
    let canonical_root = root.canonicalize().map_err(|_| "La carpeta del proyecto no está disponible.")?;
    let mut out = Results::default();
    let paths = ignore::WalkBuilder::new(root)
        .hidden(false)
        .require_git(false)
        .follow_links(false)
        .max_filesize(Some(MAX_FILE))
        .filter_entry(|e| !e.file_name().to_str().is_some_and(files::noisy))
        .build();
    for entry in paths {
        if cancelled() {
            return Err(CANCELLED.into());
        }
        let Ok(entry) = entry else { continue };
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let path = entry.path();
        let language = Language::from_path(path);
        if definition && language.is_none() {
            continue;
        }
        let Some(relative) = files::relative(root, path) else { continue };
        let Ok(real) = path.canonicalize() else { continue };
        if !real.starts_with(&canonical_root) {
            continue;
        }
        let Ok(file) = File::open(real) else { continue };
        let mut bytes = Vec::new();
        if file.take(MAX_FILE + 1).read_to_end(&mut bytes).is_err()
            || bytes.len() as u64 > MAX_FILE
            || bytes.contains(&0)
        {
            continue;
        }
        let Ok(text) = std::str::from_utf8(&bytes) else { continue };
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut tokens =
            declarations.as_ref().filter(|_| !matches!(language, Some(Language::HashComments))).map(|d| {
                d.tokens
                    .find_iter(text)
                    .filter(|m| m.as_str().starts_with("/*") || m.as_str().starts_with('`'))
                    .peekable()
            });
        let mut offset = 0;
        for (line, raw) in text.split_inclusive('\n').enumerate() {
            if flag_at_line(line, &cancelled) {
                return Err(CANCELLED.into());
            }
            let start = offset;
            offset += raw.len();
            let row = raw.trim_end_matches(['\r', '\n']);
            let mut add = |m: regex::Match<'_>| {
                if out.hits.len() == MAX_HITS {
                    out.truncated = true;
                    return false;
                }
                let snippet_end = row.floor_char_boundary(row.len().min(2048));
                out.hits.push(Hit {
                    path: relative.clone(),
                    line: line + 1,
                    column: row[..m.start()].encode_utf16().count() + 1,
                    length: m.as_str().encode_utf16().count(),
                    text: row[..snippet_end].to_owned(),
                });
                true
            };
            if let Some(d) = &declarations {
                let found = d.named.captures(row).or_else(|| {
                    matches!(language, Some(Language::CStyle))
                        .then(|| d.calls_with_body.captures(row))
                        .flatten()
                });
                let Some(m) = found.and_then(|c| c.name("name")) else { continue };
                let covered = tokens.as_mut().is_some_and(|tokens| {
                    while tokens.peek().is_some_and(|t| t.end() <= start + m.start()) {
                        tokens.next();
                    }
                    tokens.peek().is_some_and(|t| t.start() <= start + m.start())
                });
                if !covered && query.is_match(m.as_str()) && !add(m) {
                    return Ok(out);
                }
            } else {
                for m in query.find_iter(row) {
                    if !add(m) {
                        return Ok(out);
                    }
                }
            }
        }
    }
    if cancelled() {
        return Err(CANCELLED.into());
    }
    Ok(out)
}

fn flag_at_line(line: usize, cancelled: &impl Fn() -> bool) -> bool {
    line.is_multiple_of(128) && cancelled()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn literal_search_respects_ignores_and_reports_utf16_offsets() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::write(root.join(".gitignore"), "ignored.txt\n").unwrap();
        fs::write(root.join("ignored.txt"), "Á.\n").unwrap();
        fs::write(root.join("binary.txt"), b"\0\xc3\xa1.").unwrap();
        fs::write(root.join("visible.txt"), "skip\r\n🌎Á. áx\r\n").unwrap();
        let result = scan(root, "á.", false, false, || false).unwrap();
        let [hit] = result.hits.as_slice() else { panic!("{result:?}") };
        assert_eq!((&*hit.path, hit.line, hit.column, hit.length), ("visible.txt", 2, 3, 2));
    }

    #[test]
    fn definitions_ignore_uses_and_block_comments() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("main.ts"),
            "/*\nfunction target() {}\n*/\ntarget();\nexport function target() {}\n",
        )
        .unwrap();
        let result = scan(tmp.path(), "target", true, true, || false).unwrap();
        let [hit] = result.hits.as_slice() else { panic!("{result:?}") };
        assert_eq!((hit.line, hit.column, hit.length), (5, 17, 6));
    }

    #[test]
    fn caps_results_and_cancels_only_the_requested_epoch_and_id() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("f"), "hit\n".repeat(MAX_HITS + 1)).unwrap();
        let result = scan(tmp.path(), "hit", false, true, || false).unwrap();
        assert_eq!(result.hits.len(), MAX_HITS);
        assert!(result.truncated);

        let search = Search::default();
        let flag = search.start((1, 2)).unwrap();
        search.cancel((2, 2));
        assert!(!flag.load(Ordering::Relaxed));
        search.cancel((1, 2));
        assert_eq!(
            scan(tmp.path(), "hit", false, true, || flag.load(Ordering::Relaxed)).unwrap_err(),
            CANCELLED
        );
        search.finish((1, 2));
        assert!(search.start((1, 2)).is_ok());
    }
}
