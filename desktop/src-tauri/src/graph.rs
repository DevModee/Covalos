//! Which file of the project uses which, read from the imports. Local, and without any model.
use crate::{App, files, store::Response};
use regex::Regex;
use serde::Serialize;
use std::{
    collections::{BTreeSet, HashMap},
    fs::File,
    io::Read,
    path::Path,
    time::{Duration, Instant},
};

const MAX_FILE: u64 = 256 * 1024;
const MAX_TIME: Duration = Duration::from_secs(5);
const MAX_NAMES: usize = 24;
const SCRIPT: &[&str] = &["ts", "tsx", "js", "jsx", "mjs", "cjs", "vue", "svelte", "astro"];
const STYLE: &[&str] = &["css", "scss", "less"];
const REST: &[&str] = &[
    "html", "md", "py", "rs", "c", "h", "cpp", "hpp", "cc", "java", "kt", "go", "cs", "rb", "php", "lua",
    "gd", "json",
];

#[derive(Debug, Default, Serialize)]
pub struct Graph {
    pub(crate) files: Vec<String>,
    /// Pairs of positions in `files`: the first one uses the second.
    pub(crate) links: Vec<(usize, usize)>,
    /// What each file says it is for, in its own first comment.
    pub(crate) about: Vec<Option<String>>,
    /// What each file defines, with its line.
    pub(crate) names: Vec<Vec<(String, usize)>>,
    /// The time ran out before reading everything.
    partial: bool,
}

struct Patterns {
    script: Regex,
    page: Regex,
    python: Regex,
    module: Regex,
    krate: Regex,
    include: Regex,
    dotted: Regex,
    name: Regex,
    comment: Regex,
}
impl Patterns {
    fn new() -> Self {
        let make = |p: &str| Regex::new(p).expect("fixed pattern");
        Self {
            script: make(
                r#"(?:\bfrom|\bimport|\brequire\s*\(|\bimport\s*\(|@import|@use|\bURL\(|\burl\()\s*["']([^"'\n]+)["']"#,
            ),
            page: make(r#"(?:\b(?:src|href)\s*=\s*["']([^"'#?\n]+)|\]\(([^)#\s]+))"#),
            python: make(r"(?m)^\s*(?:from\s+([.\w]+)\s+import\s+(\w+)|import\s+([\w.]+))"),
            module: make(r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;"),
            krate: make(r"\bcrate::(\w+(?:::\w+)*)"),
            include: make(r#"(?m)^\s*#\s*include\s*"([^"\n]+)""#),
            dotted: make(r"(?m)^\s*import\s+(?:static\s+)?([\w.]+)"),
            name: make(concat!(
                r"(?m)^(?:(?:pub(?:\([^)]*\))?|export|default|async|public|private|static|abstract|final|data|open|sealed)[ \t]+)*",
                r"(?:(?:fn|function\*?|func|fun|def|class|struct|enum|trait|interface|type|class_name)[ \t]+([A-Za-z_$][\w$]*)",
                r"|(?:const|let)[ \t]+([A-Za-z_$][\w$]*)[^=\n]*=[ \t]*(?:async[ \t]*)?(?:\([^)\n]*\)|\w+)[ \t]*=>)",
            )),
            comment: make(r#"\A(?:/\*+|//[/!]?|<!--|\#|\"\"\")[ \t]*(?:\r?\n[ \t]*\*?[ \t]*)?([^\r\n]+)"#),
        }
    }
}
fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}
fn extension(path: &str) -> &str {
    split(path).1.rsplit_once('.').map_or("", |(_, e)| e)
}
/// `dir` and `spec` in one path without dots, or nothing when it leaves the project.
fn join(dir: &str, spec: &str) -> Option<String> {
    let mut parts: Vec<&str> = if dir.is_empty() { Vec::new() } else { dir.split('/').collect() };
    for part in spec.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// The first comment, when it says something about the file and not about its tools or its license.
fn about(p: &Patterns, path: &str, text: &str) -> Option<String> {
    const NOISE: &[&str] = &[
        "license",
        "licencia",
        "copyright",
        "eslint",
        "prettier",
        "biome",
        "@ts-",
        "generated",
        "generado",
        "coding:",
        "<reference",
        "http",
        "todo",
        "region",
        "include",
        "pragma",
        "define",
        "ifndef",
    ];
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    // What comes before: how to run it, and the directives of React.
    while rest.starts_with("#!") || rest.starts_with("\"use ") || rest.starts_with("'use ") {
        rest = rest.split_once('\n')?.1.trim_start();
    }
    if STYLE.contains(&extension(path)) && !rest.starts_with("/*") {
        return None;
    }
    let said = p.comment.captures(rest)?[1].trim_matches(|c: char| "*/#->\"=~ \t".contains(c)).to_owned();
    let low = said.to_lowercase();
    if said.chars().filter(|c| c.is_alphabetic()).count() < 6 || NOISE.iter().any(|n| low.contains(n)) {
        return None;
    }
    let short: String = said.chars().take(180).collect();
    Some(if short.len() < said.len() { format!("{}…", short.trim_end()) } else { short })
}
/// The functions and types at the top level, in the order they are written.
fn names(p: &Patterns, text: &str) -> Vec<(String, usize)> {
    let (mut found, mut line, mut from): (Vec<(String, usize)>, _, _) = (Vec::new(), 1, 0);
    for m in p.name.captures_iter(text) {
        let Some(name) = m.get(1).or(m.get(2)) else { continue };
        line += text[from..name.start()].matches('\n').count();
        from = name.start();
        if !found.iter().any(|(n, _)| n == name.as_str()) {
            found.push((name.as_str().to_owned(), line));
        }
        if found.len() == MAX_NAMES {
            break;
        }
    }
    found
}

type Known<'a> = HashMap<&'a str, usize>;
fn script(known: &Known, base: &str) -> Option<usize> {
    // `./a.js` is how TypeScript names `a.ts`.
    let bare = base.strip_suffix(".js").or_else(|| base.strip_suffix(".jsx"));
    let tries = [Some(base), bare].into_iter().flatten().flat_map(|b| {
        SCRIPT
            .iter()
            .chain(&["json", "css", "scss"])
            .flat_map(move |e| [format!("{b}.{e}"), format!("{b}/index.{e}")])
    });
    known.get(base).copied().or_else(|| tries.into_iter().find_map(|t| known.get(t.as_str()).copied()))
}
/// The longest part of `a::b::c` that is a file under `base`.
fn nested(known: &Known, base: &str, parts: &[&str], ends: &[&str]) -> Option<usize> {
    (1..=parts.len()).rev().find_map(|n| {
        let path = join(base, &parts[..n].join("/"))?;
        ends.iter().find_map(|end| known.get(format!("{path}{end}").as_str()).copied())
    })
}

fn uses(p: &Patterns, known: &Known, path: &str, text: &str) -> BTreeSet<usize> {
    let (dir, name) = split(path);
    let kind = extension(path);
    let mut found = BTreeSet::new();
    let relative = |spec: &str| join(dir, spec).and_then(|b| script(known, &b));
    if SCRIPT.contains(&kind) || STYLE.contains(&kind) {
        for m in p.script.captures_iter(text) {
            let spec = &m[1];
            found.extend(if spec.starts_with('.') || STYLE.contains(&kind) {
                relative(spec)
            } else {
                spec.strip_prefix("@/")
                    .or_else(|| spec.strip_prefix("~/"))
                    .and_then(|s| script(known, &format!("src/{s}")).or_else(|| script(known, s)))
            });
        }
    }
    match kind {
        "html" | "md" | "vue" | "svelte" | "astro" => {
            for m in p.page.captures_iter(text) {
                let spec = m.get(1).or(m.get(2)).map_or("", |s| s.as_str());
                if !spec.contains(':') {
                    let base =
                        if let Some(s) = spec.strip_prefix('/') { join("", s) } else { join(dir, spec) };
                    found.extend(base.and_then(|b| known.get(b.as_str()).copied()));
                }
            }
        }
        "py" => {
            for m in p.python.captures_iter(text) {
                let spec = m.get(1).or(m.get(3)).map_or("", |s| s.as_str());
                let dots = spec.len() - spec.trim_start_matches('.').len();
                let mut parts: Vec<&str> =
                    spec.trim_start_matches('.').split('.').filter(|s| !s.is_empty()).collect();
                parts.extend(m.get(2).map(|s| s.as_str()));
                let near = join(dir, &"../".repeat(dots.saturating_sub(1)));
                let ends = &[".py", "/__init__.py"];
                found.extend(near.and_then(|b| nested(known, &b, &parts, ends)).or_else(|| {
                    if dots > 0 {
                        None
                    } else {
                        nested(known, "", &parts, ends).or_else(|| nested(known, "src", &parts, ends))
                    }
                }));
            }
        }
        "rs" => {
            let ends = &[".rs", "/mod.rs"];
            let own = match name {
                "main.rs" | "lib.rs" | "mod.rs" => dir.to_owned(),
                _ => path.trim_end_matches(".rs").to_owned(),
            };
            for m in p.module.captures_iter(text) {
                found.extend(nested(known, &own, &[&m[1]], ends));
            }
            let source = match path.rfind("/src/") {
                Some(at) => &path[..at + 4],
                None if path.starts_with("src/") => "src",
                None => dir,
            };
            for m in p.krate.captures_iter(text) {
                found.extend(nested(known, source, &m[1].split("::").collect::<Vec<_>>(), ends));
            }
        }
        "c" | "h" | "cpp" | "hpp" | "cc" => {
            for m in p.include.captures_iter(text) {
                let near = join(dir, &m[1]).and_then(|b| known.get(b.as_str()).copied());
                found.extend(near.or_else(|| known.get(&m[1]).copied()));
            }
        }
        "java" | "kt" => {
            for m in p.dotted.captures_iter(text) {
                let base = path.find("/java/").or_else(|| path.find("/kotlin/")).map_or("", |at| {
                    let rest = &path[at + 1..];
                    &path[..at + 1 + rest.find('/').unwrap_or(0)]
                });
                found.extend(nested(known, base, &m[1].split('.').collect::<Vec<_>>(), &[".java", ".kt"]));
            }
        }
        _ => {}
    }
    found
}

pub fn build(root: &Path) -> Graph {
    let all: Vec<String> = files::index(root)
        .into_iter()
        .filter(|p| {
            let e = extension(p);
            (SCRIPT.contains(&e) || STYLE.contains(&e) || REST.contains(&e))
                && !p.contains(".min.")
                && !files::noisy(p)
                && !p.ends_with("lock.json")
        })
        .collect();
    let known: Known = all.iter().enumerate().map(|(i, p)| (p.as_str(), i)).collect();
    let (patterns, began) = (Patterns::new(), Instant::now());
    let (mut links, mut partial) = (Vec::new(), false);
    let (mut abouts, mut defined) = (vec![None; all.len()], vec![Vec::new(); all.len()]);
    for (i, path) in all.iter().enumerate() {
        if extension(path) == "json" {
            continue;
        }
        if began.elapsed() > MAX_TIME {
            partial = true;
            break;
        }
        // The same guard as reading a file: a link never leads out of the project.
        let Ok(full) = files::resolve(root, path) else { continue };
        let mut text = Vec::new();
        if File::open(full).and_then(|f| f.take(MAX_FILE).read_to_end(&mut text)).is_err() {
            continue;
        }
        let text = String::from_utf8_lossy(&text);
        let found = uses(&patterns, &known, path, &text);
        abouts[i] = about(&patterns, path, &text);
        if !STYLE.contains(&extension(path)) && !matches!(extension(path), "md" | "html") {
            defined[i] = names(&patterns, &text);
        }
        links.extend(found.into_iter().filter(|&to| to != i).map(|to| (i, to)));
    }
    drop(known);
    Graph { files: all, links, about: abouts, names: defined, partial }
}

#[tauri::command(async)]
pub fn project_graph(app: tauri::State<'_, App>, epoch: u32) -> Response<Graph> {
    let (_, root) = app.at(epoch)?;
    let graph = build(&root);
    app.at(epoch)?;
    Ok(graph)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_imports_of_each_language_inside_the_project() {
        let d = tempfile::tempdir().unwrap();
        for (path, text) in [
            (
                "src/app.tsx",
                "import { a } from './lib/a.js';\nimport '@/styles.css';\nimport x from 'react';\nimport out from '../../out';",
            ),
            ("src/lib/a.ts", "const b = await import(\"../b\");"),
            ("src/b/index.ts", ""),
            ("src/styles.css", "@import 'base.css';"),
            ("src/base.css", ""),
            ("index.html", "<script src=\"/src/app.tsx\"></script><a href=\"https://x.y/a.md\">"),
            ("api/main.py", "from .models import user\nimport os"),
            ("api/models/user.py", ""),
            ("core/src/main.rs", "mod store;\nuse crate::store::Row;"),
            ("core/src/store.rs", "mod row;"),
            ("core/src/store/row.rs", "use crate::store;"),
            ("node_modules/react/index.js", ""),
        ] {
            let full = d.path().join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, text).unwrap();
        }
        let g = build(&files::root(d.path()).unwrap());
        let mut links: Vec<_> =
            g.links.iter().map(|&(a, b)| format!("{} > {}", g.files[a], g.files[b])).collect();
        links.sort();
        assert_eq!(
            links,
            [
                "api/main.py > api/models/user.py",
                "core/src/main.rs > core/src/store.rs",
                "core/src/store.rs > core/src/store/row.rs",
                "core/src/store/row.rs > core/src/store.rs",
                "index.html > src/app.tsx",
                "src/app.tsx > src/lib/a.ts",
                "src/app.tsx > src/styles.css",
                "src/lib/a.ts > src/b/index.ts",
                "src/styles.css > src/base.css",
            ]
        );
        assert!(!g.partial && !g.files.iter().any(|f| f.contains("node_modules")));
    }

    #[test]
    fn says_what_a_file_is_for_and_what_it_defines() {
        let p = Patterns::new();
        let about = |path, text| about(&p, path, text);
        assert_eq!(
            about("a.ts", "\"use client\";\n// Suma los importes.\nx").as_deref(),
            Some("Suma los importes.")
        );
        assert_eq!(about("a.rs", "//! Guarda los chats.\nuse x;").as_deref(), Some("Guarda los chats."));
        assert_eq!(about("a.css", "/*\n * Colores de la marca\n */").as_deref(), Some("Colores de la marca"));
        assert_eq!(
            about("a.py", "#!/usr/bin/env python\n\"\"\"Envía el correo.\"\"\"").as_deref(),
            Some("Envía el correo.")
        );
        assert_eq!(about("a.md", "# Tienda de prueba\n").as_deref(), Some("Tienda de prueba"));
        assert_eq!(about("a.ts", "import x from 'y';\n// Después"), None);
        assert_eq!(about("a.ts", "/* eslint-disable */"), None);
        assert_eq!(about("a.css", "#menu {}"), None);
        let text = "import x;\nexport const total = (a) => a;\nconst n = 3;\nexport default function App() {\n  function inner() {}\n}\npub(crate) async fn go() {}\nclass Uno:\n";
        assert_eq!(
            names(&p, text),
            [("total".into(), 2), ("App".into(), 4), ("go".into(), 7), ("Uno".into(), 8)]
        );
    }
}
