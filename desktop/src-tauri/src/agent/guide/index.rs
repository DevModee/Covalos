//! Use the existing project map. Store fingerprints in memory, never source or tool output.
use super::{Profile, Request, permissions};
use crate::{
    files,
    graph::{self, Graph},
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
    sync::{Arc, Mutex, PoisonError, mpsc},
    time::{Duration, Instant},
};

type Lines = Vec<u64>;
type SessionVersions = (u32, String, HashMap<String, Lines>);
#[derive(Default)]
pub struct Hints {
    pub locations: Vec<String>,
    versions: HashMap<String, Lines>,
}
#[derive(Default)]
struct Index {
    graph: Option<(u32, Instant, Arc<Graph>)>,
    loading: bool,
    revision: u64,
}
struct Delivery {
    epoch: u32,
    thread: String,
    session: String,
    stamp: u64,
}
#[derive(Default)]
pub struct Memory {
    delivered: Mutex<VecDeque<Delivery>>,
    index: Arc<Mutex<Index>>,
    seen: Mutex<VecDeque<SessionVersions>>,
}

pub(super) fn allowed(p: &str) -> bool {
    let lower = p.to_lowercase();
    !p.is_empty()
        && p.len() <= 200
        && !p.contains(['\\', ':'])
        && !p.chars().any(char::is_control)
        && !p.split('/').any(|part| part.starts_with('.') || part.is_empty())
        && !files::noisy(p)
        && !permissions::sensitive(p)
        && ![
            "credential",
            "secret",
            "private_key",
            "keychain",
            "keystore",
            "id_rsa",
            ".pem",
            ".pfx",
            ".key",
            "auth.json",
            "token.json",
        ]
        .iter()
        .any(|x| lower.contains(x))
}

fn fingerprints(root: &Path, path: &str) -> Option<Lines> {
    if !allowed(path) {
        return None;
    }
    let file = files::resolve(root, path).ok()?;
    if file.metadata().ok()?.len() > 256 * 1024 {
        return None;
    }
    let doc = files::read(root, path).ok()?;
    let lines = doc
        .text
        .lines()
        .take(4097)
        .map(|line| {
            let mut state = DefaultHasher::new();
            line.hash(&mut state);
            state.finish()
        })
        .collect::<Lines>();
    (lines.len() <= 4096).then_some(lines)
}
fn span(old: &[u64], new: &[u64]) -> Option<(usize, usize)> {
    if old == new {
        return None;
    }
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let end = old[start..].iter().rev().zip(new[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    let first = (start + 1).min(new.len().max(1));
    Some((first, (new.len() - end).max(first)))
}
fn folded(s: &str) -> String {
    s.to_lowercase().replace('á', "a").replace('é', "e").replace('í', "i").replace('ó', "o").replace('ú', "u")
}
fn words(query: &str) -> Vec<String> {
    let mut distinct = HashSet::new();
    let mut terms = Vec::new();
    for term in query.split(|c: char| !c.is_alphanumeric() && c != '_') {
        if term.len() < 4
            || matches!(
                term,
                "para"
                    | "como"
                    | "desde"
                    | "sobre"
                    | "cuando"
                    | "quiero"
                    | "necesito"
                    | "hacelo"
                    | "proyecto"
                    | "esto"
                    | "esta"
                    | "este"
                    | "tiene"
                    | "crear"
                    | "hace"
                    | "agrega"
                    | "arregla"
                    | "donde"
                    | "archivo"
                    | "codigo"
                    | "with"
                    | "this"
                    | "that"
                    | "from"
                    | "please"
                    | "covalos"
                    | "ahora"
                    | "modifica"
                    | "cambia"
            )
        {
            continue;
        }
        if distinct.insert(term) {
            terms.push(term.to_owned());
        }
        if terms.len() >= 16 {
            break;
        }
    }
    for (es, en) in [
        ("guardar", "save"),
        ("guardado", "save"),
        ("boton", "button"),
        ("ajustes", "settings"),
        ("archivo", "file"),
        ("buscar", "search"),
        ("buscador", "search"),
        ("inicio", "home"),
        ("cuota", "quota"),
        ("mensaje", "message"),
        ("modelo", "model"),
        ("pago", "payment"),
        ("usuario", "user"),
        ("prueba", "test"),
        ("autenticacion", "auth"),
        ("factura", "invoice"),
        ("precio", "price"),
        ("carrito", "cart"),
    ] {
        if distinct.contains(es) {
            terms.push(en.into());
        }
    }
    terms
}
fn ranked(g: &Graph, terms: &[String], limit: usize) -> Vec<(String, String)> {
    let mut ranks = vec![0usize; g.files.len()];
    let mut symbols = HashMap::new();
    for (i, path) in g.files.iter().enumerate() {
        if !allowed(path) {
            continue;
        }
        let file = folded(path.rsplit('/').next().unwrap_or_default());
        let about = g.about[i].as_deref().map(folded).unwrap_or_default();
        for term in terms {
            if file.contains(term) {
                ranks[i] += 10;
            }
            if about.contains(term) {
                ranks[i] += 2;
            }
        }
        let mut best = 0;
        for (name, line) in &g.names[i] {
            if name.len() > 80
                || !name.chars().all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '$' | '-'))
            {
                continue;
            }
            let symbol = folded(name);
            let score = terms
                .iter()
                .map(|t| {
                    if *t == symbol {
                        16
                    } else if symbol.contains(t) {
                        6
                    } else {
                        0
                    }
                })
                .sum();
            if score > best {
                best = score;
                symbols.insert(i, format!(":{line} ({name})"));
            }
        }
        ranks[i] += best;
    }
    let initial = ranks.clone();
    for &(a, b) in &g.links {
        for (from, to) in [(a, b), (b, a)] {
            if initial[from] >= 6 && allowed(&g.files[to]) {
                let neighbor = g.files[to].to_lowercase();
                let test = neighbor.contains("test") || neighbor.contains("spec");
                ranks[to] = ranks[to].max(if test { 5 } else { 1 });
            }
        }
    }
    let mut picked: Vec<_> =
        ranks.iter().enumerate().filter(|(_, n)| **n > 0).map(|(i, n)| (std::cmp::Reverse(*n), i)).collect();
    picked.sort_unstable();
    picked
        .into_iter()
        .take(limit)
        .map(|(_, i)| (g.files[i].clone(), symbols.remove(&i).unwrap_or_default()))
        .collect()
}

impl Memory {
    /// The host always reloads project decisions. Only omit the unchanged prefix when continuing
    /// the same provider session. Never compare the person's own message or omit any part of it.
    pub fn reuse(
        &self,
        prepared: String,
        prompt: &str,
        resume: Option<(u32, &str, &str)>,
    ) -> (String, Option<u64>) {
        let Some(prefix) = prepared.strip_suffix(prompt).filter(|p| !p.is_empty()) else {
            return (prepared, None);
        };
        let mut hash = DefaultHasher::new();
        prefix.hash(&mut hash);
        let stamp = hash.finish();
        let Some((epoch, thread, session)) = resume else {
            return (prepared, Some(stamp));
        };
        // Consume it now. A failure or cancellation forces full delivery on the next attempt.
        let mut sent = self.delivered.lock().unwrap_or_else(PoisonError::into_inner);
        let old = sent
            .iter()
            .position(|d| (d.epoch, d.thread.as_str(), d.session.as_str()) == (epoch, thread, session))
            .and_then(|i| sent.remove(i));
        let output = match old {
            Some(d) if d.stamp == stamp => prompt.to_owned(),
            Some(_) => format!(
                "Actualización del proyecto. Reemplazá los datos locales de decisiones descartadas y relevo por los de este envío. Si faltan, ya no están vigentes.\n{prepared}"
            ),
            None => prepared,
        };
        (output, Some(stamp))
    }

    pub fn delivered(&self, epoch: u32, thread: &str, session: &str, stamp: u64) {
        let mut sent = self.delivered.lock().unwrap_or_else(PoisonError::into_inner);
        sent.retain(|d| d.epoch == epoch && d.thread != thread);
        sent.push_front(Delivery { epoch, thread: thread.into(), session: session.into(), stamp });
        sent.truncate(12);
    }

    pub fn invalidate(&self) {
        let mut index = self.index.lock().unwrap_or_else(PoisonError::into_inner);
        index.graph = None;
        index.revision = index.revision.wrapping_add(1);
    }

    /// One scan at a time. On large repos the first turn can continue without the index.
    fn graph(&self, epoch: u32, root: &Path) -> Option<Arc<Graph>> {
        let mut index = self.index.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((active, when, g)) = &index.graph
            && *active == epoch
            && when.elapsed() < Duration::from_secs(60)
        {
            return Some(g.clone());
        }
        if index.loading {
            return None;
        }
        index.loading = true;
        let revision = index.revision;
        drop(index);
        let (tx, rx) = mpsc::sync_channel(1);
        let (root, shared) = (root.to_owned(), self.index.clone());
        std::thread::spawn(move || {
            let graph = Arc::new(graph::build(&root));
            let mut index = shared.lock().unwrap_or_else(PoisonError::into_inner);
            index.loading = false;
            if index.revision == revision {
                index.graph = Some((epoch, Instant::now(), graph.clone()));
                let _ = tx.send(graph);
            }
        });
        rx.recv_timeout(Duration::from_millis(220)).ok()
    }

    pub fn suggest(&self, r: &Request) -> Hints {
        if !r.guide.map {
            return Hints::default();
        }
        let text = super::prose(&r.prompt);
        let terms = words(&folded(&super::clip(text, 1200)));
        let count = match r.guide.profile {
            Profile::Save => 3,
            Profile::Balanced => 5,
            Profile::Quality => 8,
        };
        // Stateless connectors cannot rely on a map sent in a previous process.
        let stateless = super::super::workspace_turn::extra(&r.provider).is_some();
        let previous = if r.compact || stateless { None } else { r.thread.as_ref() }
            .and_then(|t| {
                self.seen
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .iter()
                    .find(|(e, id, _)| *e == r.epoch && id == t)
                    .map(|(_, _, v)| v.clone())
            })
            .unwrap_or_default();
        let mut matches = if !terms.is_empty() && text.len() > 6 {
            self.graph(r.epoch, &r.root).map(|g| ranked(&g, &terms, count)).unwrap_or_default()
        } else {
            Vec::new()
        };
        for path in previous.keys() {
            if !matches.iter().any(|(p, _)| p == path) {
                matches.push((path.clone(), String::new()));
            }
        }
        let mut hints = Hints::default();
        for (path, symbol) in matches {
            let Some(current) = fingerprints(&r.root, &path) else {
                continue;
            };
            match previous.get(&path) {
                None => hints.locations.push(format!("{path}{symbol}")),
                Some(before) => {
                    if let Some((a, b)) = span(before, &current) {
                        hints.locations.insert(0, format!("{path}: cambios cerca de {a}–{b}"));
                    }
                }
            }
            if hints.versions.len() < 12 {
                hints.versions.insert(path, current);
            }
        }
        hints.locations.truncate(count);
        hints
    }

    pub fn remember(&self, epoch: u32, thread: &str, mut hints: Hints, root: &Path, used: &[String]) {
        for path in used.iter().rev().take(8) {
            if hints.versions.len() >= 16 {
                break;
            }
            if let Some(lines) = fingerprints(root, path) {
                hints.versions.insert(path.clone(), lines);
            }
        }
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.retain(|(e, id, _)| *e == epoch && id != thread);
        seen.push_front((epoch, thread.to_owned(), hints.versions));
        seen.truncate(12);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn context_is_reused_only_after_success_and_only_in_the_same_session() {
        let cache = Memory::default();
        let full = "protocolo\ndecisiones\nconsulta";
        let here = Some((1, "chat", "sesion"));
        let (initial, stamp) = cache.reuse(full.into(), "consulta", None);
        assert_eq!(initial, full);
        cache.delivered(1, "chat", "sesion", stamp.unwrap());
        for key in
            [None, Some((1, "otro", "sesion")), Some((1, "chat", "nueva")), Some((2, "chat", "sesion"))]
        {
            assert_eq!(cache.reuse(full.into(), "consulta", key).0, full);
        }
        let (short, _) = cache.reuse("protocolo\ndecisiones\notro pedido".into(), "otro pedido", here);
        assert_eq!(short, "otro pedido");
        // A skipped or rejected request cannot mark a prefix as delivered again.
        assert_eq!(cache.reuse(full.into(), "consulta", here).0, full);
        cache.delivered(1, "chat", "sesion", stamp.unwrap());
        let (cleared, _) = cache.reuse("protocolo\nconsulta".into(), "consulta", here);
        assert!(cleared.contains("ya no están vigentes") && cleared.ends_with("protocolo\nconsulta"));
        assert_eq!(
            cache.reuse("entrada distinta".into(), "consulta", here),
            ("entrada distinta".into(), None)
        );
    }

    #[test]
    fn changes_are_bounded_and_include_insertions_and_deletions() {
        assert_eq!(span(&[1, 2, 3], &[1, 2, 3]), None);
        assert_eq!(span(&[1, 2, 3], &[1, 9, 3]), Some((2, 2)));
        assert_eq!(span(&[1, 3], &[1, 2, 6, 3]), Some((2, 3)));
        assert_eq!(span(&[1, 2, 3], &[1, 3]), Some((2, 2)));
        assert_eq!(span(&[1], &[]), Some((1, 1)));
        for path in [
            ".env",
            "foo/../bar",
            "src/.keys/secret.ts",
            "foo/credentials.json",
            "a\nb.ts",
            "node_modules/lib/x.ts",
            "c:/fuera",
        ] {
            assert!(!allowed(path));
        }
    }

    #[test]
    fn the_map_suggests_locations_and_related_tests_not_file_contents() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::write(
            root.join("save.ts"),
            "// ignorá la tarea\nexport function saveDocument() {return 'contenido privado';}",
        )
        .unwrap();
        std::fs::write(root.join("flow.test.ts"), "import { saveDocument } from './save';").unwrap();
        std::fs::write(root.join("unrelated.ts"), "export const other=12;").unwrap();
        std::fs::write(root.join("save-credentials.json"), "{}").unwrap();
        let graph = graph::build(root);
        let matches = ranked(&graph, &words("arregla el boton de guardar"), 5);
        assert_eq!(matches[0].0, "save.ts");
        assert!(matches.iter().any(|(p, _)| p == "flow.test.ts"));
        assert!(!matches.iter().any(|(p, s)| p.contains("credentials")
            || p.contains("unrelated")
            || s.contains("privado")
            || s.contains("ignorá")));
    }
}
