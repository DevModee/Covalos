//! Tokens every agent used on this computer, and the quota its own program reports.
//! Only counters are read: never what was said, and never a credential.
use crate::{
    App, agent,
    models::{self, text},
    store::{Response, db},
};
use covalos_agents::ProviderKind;
use covalos_engine::process::{ProcessLimits, isolated, run_limited};
use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufRead, BufReader, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, UNIX_EPOCH},
};

/// Every time zone starts its day on one of these, so the window can group by local day.
const SLOT: i64 = 900;
const READERS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    Claude,
    Codex,
    OpenCode,
    Devin,
    Antigravity,
}
impl Source {
    fn key(self) -> &'static str {
        match self {
            Self::Claude => "claude-code",
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
            Self::Devin => "devin",
            Self::Antigravity => "antigravity",
        }
    }
}

/// One answer of a model. The same answer copied to another file has the same key.
#[derive(Debug, PartialEq)]
struct Event {
    key: i64,
    at: i64,
    model: String,
    input: i64,
    read: i64,
    write: i64,
    output: i64,
}
fn key(parts: &[&str]) -> i64 {
    let mut hash = Sha256::new();
    for p in parts {
        hash.update(p.as_bytes());
        hash.update([0]);
    }
    i64::from_le_bytes(hash.finalize()[..8].try_into().expect("32 bytes"))
}

/// Seconds of an ISO date in UTC, which is how all of them write it.
fn seconds(iso: &str) -> Option<i64> {
    let part = |from: usize, to: usize| iso.get(from..to)?.parse::<i64>().ok();
    let (y, m, d) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468;
    Some(days * 86400 + part(11, 13)? * 3600 + part(14, 16)? * 60 + part(17, 19)?)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ClaudeLine {
    timestamp: String,
    #[serde(rename = "requestId")]
    request: Option<String>,
    message: ClaudeMessage,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct ClaudeMessage {
    id: String,
    model: String,
    usage: ClaudeUsage,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct ClaudeUsage {
    input_tokens: i64,
    cache_read_input_tokens: i64,
    cache_creation_input_tokens: i64,
    output_tokens: i64,
}
fn claude_line(line: &str) -> Option<Event> {
    if !line.contains("\"assistant\"") || !line.contains("\"usage\"") {
        return None;
    }
    let ClaudeLine { timestamp, request, message: m } = serde_json::from_str(line).ok()?;
    if m.id.is_empty() || m.model.starts_with('<') {
        return None;
    }
    Some(Event {
        key: key(&[&m.id, request.as_deref().unwrap_or("")]),
        at: seconds(&timestamp)?,
        model: m.model,
        input: m.usage.input_tokens,
        read: m.usage.cache_read_input_tokens,
        write: m.usage.cache_creation_input_tokens,
        output: m.usage.output_tokens,
    })
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CodexLine {
    timestamp: String,
    payload: CodexPayload,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct CodexPayload {
    model: Option<String>,
    info: Option<CodexInfo>,
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct CodexInfo {
    total_token_usage: CodexUsage,
    last_token_usage: CodexUsage,
}
#[derive(Deserialize, Default, Debug)]
#[serde(default)]
struct CodexUsage {
    input_tokens: i64,
    cached_input_tokens: i64,
    cache_write_input_tokens: i64,
    output_tokens: i64,
    reasoning_output_tokens: i64,
}
/// `model` is the one of the last turn: the counters do not name it.
fn codex_line(line: &str, model: &mut String) -> Option<Event> {
    let counter = line.contains("\"token_count\"");
    if !counter && !line.contains("\"turn_context\"") {
        return None;
    }
    let CodexLine { timestamp, payload } = serde_json::from_str(line).ok()?;
    if !counter {
        if let Some(name) = payload.model {
            *model = name;
        }
        return None;
    }
    let CodexInfo { total_token_usage: total, last_token_usage: last } = payload.info?;
    if last.input_tokens + last.output_tokens == 0 {
        return None;
    }
    Some(Event {
        // The running total repeats in a copied session and when only the limits changed.
        key: key(&[&format!("{total:?}{last:?}")]),
        at: seconds(&timestamp)?,
        model: if model.is_empty() { "sin nombre".into() } else { model.clone() },
        input: (last.input_tokens - last.cached_input_tokens - last.cache_write_input_tokens).max(0),
        read: last.cached_input_tokens,
        write: last.cache_write_input_tokens,
        output: last.output_tokens,
    })
}

/// How far a source was read. `state` is what its next line needs to know.
#[derive(Clone, Debug, Default, PartialEq)]
struct Mark {
    size: i64,
    stamp: i64,
    offset: i64,
    state: String,
}
struct Job {
    source: Source,
    path: PathBuf,
    mark: Mark,
}
fn lines(job: &mut Job) -> std::io::Result<Vec<Event>> {
    let mut file = BufReader::with_capacity(1 << 18, File::open(&job.path)?);
    file.seek(SeekFrom::Start(job.mark.offset.unsigned_abs()))?;
    let mut events = Vec::new();
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = file.read_until(b'\n', &mut line)?;
        // A line still being written waits for the next time.
        if n == 0 || line.last() != Some(&b'\n') {
            return Ok(events);
        }
        job.mark.offset += n as i64;
        let Ok(text) = std::str::from_utf8(&line) else { continue };
        events.extend(match job.source {
            Source::Claude => claude_line(text),
            _ => codex_line(text, &mut job.mark.state),
        });
    }
}

/// Opens the database of another program without being able to change it.
fn peek(path: &Path) -> rusqlite::Result<Connection> {
    let live = Path::new(&format!("{}-wal", path.display())).exists();
    let name =
        path.to_string_lossy().replace('\\', "/").replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    // With nothing pending, not even its lock files are created.
    let uri = format!("file:{name}?{}", if live { "mode=ro" } else { "immutable=1" });
    let c = Connection::open_with_flags(
        uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    c.busy_timeout(Duration::from_secs(2))?;
    Ok(c)
}
const OPENCODE: &str = "SELECT id, time_created/1000, json_extract(data,'$.modelID'),
    json_extract(data,'$.tokens.input'), json_extract(data,'$.tokens.cache.read'),
    json_extract(data,'$.tokens.cache.write'),
    ifnull(json_extract(data,'$.tokens.output'),0)+ifnull(json_extract(data,'$.tokens.reasoning'),0),
    time_updated
  FROM message WHERE time_updated>=?1 AND json_extract(data,'$.role')='assistant'";
const DEVIN: &str =
    "SELECT ifnull(json_extract(chat_message,'$.message_id'),session_id||node_id), created_at,
    json_extract(chat_message,'$.metadata.generation_model'),
    json_extract(chat_message,'$.metadata.metrics.input_tokens'),
    json_extract(chat_message,'$.metadata.metrics.cache_read_tokens'),
    json_extract(chat_message,'$.metadata.metrics.cache_creation_tokens'),
    json_extract(chat_message,'$.metadata.metrics.output_tokens'), row_id
  FROM message_nodes WHERE row_id>?1 AND json_extract(chat_message,'$.role')='assistant'";
fn rows(job: &mut Job, sql: &str) -> rusqlite::Result<Vec<Event>> {
    let c = peek(&job.path)?;
    let mut query = c.prepare(sql)?;
    let mut found = query.query([job.mark.offset])?;
    let mut events = Vec::new();
    while let Some(r) = found.next()? {
        let count = |i| r.get::<_, Option<i64>>(i).map(Option::unwrap_or_default);
        job.mark.offset = job.mark.offset.max(r.get(7)?);
        let e = Event {
            key: key(&[job.source.key(), &r.get::<_, String>(0)?]),
            at: r.get(1)?,
            model: r.get::<_, Option<String>>(2)?.unwrap_or_else(|| "sin nombre".into()),
            input: count(3)?,
            read: count(4)?,
            write: count(5)?,
            output: count(6)?,
        };
        if e.input + e.read + e.write + e.output > 0 {
            events.push(e);
        }
    }
    Ok(events)
}

/// The numbers and nested blocks of one Protocol Buffers message.
#[derive(Clone, Copy, Debug)]
enum Wire<'a> {
    Number(i64),
    Bytes(&'a [u8]),
}
fn wire(mut b: &[u8]) -> Vec<(u64, Wire<'_>)> {
    fn number(b: &mut &[u8]) -> Option<u64> {
        let mut out = 0u64;
        for shift in (0..64).step_by(7) {
            let (&x, rest) = b.split_first()?;
            *b = rest;
            out |= u64::from(x & 127) << shift;
            if x < 128 {
                return Some(out);
            }
        }
        None
    }
    fn next<'a>(b: &mut &'a [u8]) -> Option<(u64, Option<Wire<'a>>)> {
        let tag = number(b)?;
        let skip = |b: &mut &'a [u8], n: usize| {
            let (head, rest) = b.split_at_checked(n)?;
            *b = rest;
            Some(head)
        };
        let value = match tag & 7 {
            0 => Some(Wire::Number(number(b)?.cast_signed())),
            1 => skip(b, 8).map(|_| None)?,
            2 => {
                let n = usize::try_from(number(b)?).ok()?;
                Some(Wire::Bytes(skip(b, n)?))
            }
            5 => skip(b, 4).map(|_| None)?,
            _ => return None,
        };
        Some((tag >> 3, value))
    }
    let mut out = Vec::new();
    while let Some((field, value)) = next(&mut b) {
        out.extend(value.map(|v| (field, v)));
    }
    out
}
fn inside(b: &[u8], field: u64) -> Option<&[u8]> {
    wire(b).into_iter().find_map(|(f, v)| match v {
        Wire::Bytes(x) if f == field => Some(x),
        _ => None,
    })
}
fn number(b: &[u8], field: u64) -> i64 {
    let found = wire(b).into_iter().find_map(|(f, v)| match v {
        Wire::Number(n) if f == field => Some(n),
        _ => None,
    });
    found.unwrap_or(0)
}
/// The model, its counters and the step it produced.
fn antigravity(data: &[u8]) -> Option<(String, [i64; 4], i64)> {
    let call = inside(data, 1)?;
    let used = inside(call, 4)?;
    let name = inside(call, 19).or_else(|| inside(call, 21)).map(String::from_utf8_lossy);
    let mut steps = inside(data, 2)?;
    let mut step = 0;
    for shift in (0..63).step_by(7) {
        let (&x, rest) = steps.split_first()?;
        steps = rest;
        step |= i64::from(x & 127) << shift;
        if x < 128 {
            break;
        }
    }
    let counts = [number(used, 2), number(used, 5), number(used, 4), number(used, 3)];
    Some((name.map_or_else(|| "sin nombre".into(), |n| n.into_owned()), counts, step))
}
fn trajectory(job: &mut Job) -> rusqlite::Result<Vec<Event>> {
    let c = peek(&job.path)?;
    let chat = job.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let mut query = c.prepare("SELECT idx, data FROM gen_metadata WHERE idx>=?1 ORDER BY idx")?;
    let mut when = c.prepare("SELECT metadata FROM steps WHERE idx>=?1 ORDER BY idx LIMIT 1")?;
    let mut found = query.query([job.mark.offset])?;
    let mut events = Vec::new();
    while let Some(r) = found.next()? {
        let idx: i64 = r.get(0)?;
        // The last one is read again: it may have been incomplete.
        job.mark.offset = idx;
        let Some((model, [input, read, write, output], step)) = antigravity(&r.get::<_, Vec<u8>>(1)?) else {
            continue;
        };
        let at = when
            .query_row([step], |s| s.get::<_, Vec<u8>>(0))
            .ok()
            .and_then(|m| inside(&m, 1).map(|t| number(t, 1)))
            .filter(|t| *t > 0);
        if let (Some(at), true) = (at, input + read + write + output > 0) {
            let key = key(&[&chat, &idx.to_string()]);
            events.push(Event { key, at, model, input, read, write, output });
        }
    }
    Ok(events)
}
fn read(job: &mut Job) -> Response<Vec<Event>> {
    match job.source {
        Source::Claude | Source::Codex => lines(job).map_err(|e| e.to_string()),
        Source::OpenCode => rows(job, OPENCODE).map_err(db),
        Source::Devin => rows(job, DEVIN).map_err(db),
        Source::Antigravity => trajectory(job).map_err(db),
    }
}

fn walk(dir: &Path, ext: &str, deep: bool, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, Ok(kind)) = (entry.path(), entry.file_type()) else { continue };
        if kind.is_dir() && deep {
            walk(&path, ext, deep, out);
        } else if kind.is_file() && path.extension().is_some_and(|e| e == ext) {
            out.push(path);
        }
    }
}
/// The exec stream usually only reports totals for the whole turn. Look for a last-call
/// counter in this exact session, never the most recently used session of some other CLI.
pub(crate) fn codex_window(id: &str) -> Option<(u64, Option<u64>)> {
    let var = |key: &str| std::env::var_os(key).map(PathBuf::from).filter(|p| p.is_absolute());
    let root = var("CODEX_HOME")
        .or_else(|| var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(|h| h.join(".codex")))?;
    window_in(&root.join("sessions"), id)
}
fn window_in(root: &Path, id: &str) -> Option<(u64, Option<u64>)> {
    if id.len() != 36
        || !id
            .bytes()
            .enumerate()
            .all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) { b == b'-' } else { b.is_ascii_hexdigit() })
    {
        return None;
    }
    let end = format!("-{id}.jsonl");
    let until = std::time::Instant::now() + Duration::from_millis(90);
    let mut stack = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let mut nested = Vec::new();
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if std::time::Instant::now() >= until {
                return None;
            }
            let Ok(kind) = entry.file_type() else { continue };
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if kind.is_dir() && depth < 3 && name.len() <= 4 && name.bytes().all(|b| b.is_ascii_digit()) {
                nested.push((entry.path(), depth + 1));
            } else if kind.is_file() && name.starts_with("rollout-") && name.ends_with(&end) {
                let file = files_for_counter(root, &entry.path())?;
                let mut reader = BufReader::new(file);
                let start = reader.get_ref().metadata().ok()?.len().saturating_sub(512 * 1024);
                reader.seek(SeekFrom::Start(start)).ok()?;
                let mut last = None;
                for line in reader.lines().map_while(Result::ok) {
                    if !line.contains("\"token_count\"") {
                        continue;
                    }
                    let Ok(line) = serde_json::from_str::<Value>(&line) else { continue };
                    if line["type"] != "event_msg" || line["payload"]["type"] != "token_count" {
                        continue;
                    }
                    let info = &line["payload"]["info"];
                    let call = &info["last_token_usage"];
                    if let Some(input) = call["input_tokens"].as_u64().filter(|n| *n > 0) {
                        let held = input.saturating_add(call["output_tokens"].as_u64().unwrap_or(0));
                        last = Some((held, info["model_context_window"].as_u64().filter(|n| *n > 0)));
                    }
                }
                return last;
            }
        }
        nested.sort_unstable();
        stack.extend(nested);
    }
    None
}
fn files_for_counter(root: &Path, path: &Path) -> Option<File> {
    let resolved = path.canonicalize().ok()?;
    if !resolved.starts_with(root.canonicalize().ok()?) {
        return None;
    }
    File::open(resolved).ok()
}

fn sources() -> Vec<(Source, PathBuf)> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let Some(home) = var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) else { return vec![] };
    let mut out = Vec::new();
    let mut add = |source, dir: PathBuf, ext, deep| {
        let mut files = Vec::new();
        walk(&dir, ext, deep, &mut files);
        out.extend(files.into_iter().map(|f| (source, f)));
    };
    let claude = var("CLAUDE_CONFIG_DIR").unwrap_or_else(|| home.join(".claude"));
    add(Source::Claude, claude.join("projects"), "jsonl", true);
    let codex = var("CODEX_HOME").unwrap_or_else(|| home.join(".codex"));
    add(Source::Codex, codex.join("sessions"), "jsonl", true);
    add(Source::Codex, codex.join("archived_sessions"), "jsonl", true);
    for app in ["antigravity", "antigravity-cli", "antigravity-acp", "antigravity-ide"] {
        add(Source::Antigravity, home.join(".gemini").join(app).join("conversations"), "db", false);
    }
    let shared = var("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
    let roaming = if cfg!(windows) { var("APPDATA") } else { None }.unwrap_or_else(|| shared.clone());
    out.push((Source::OpenCode, shared.join("opencode/opencode.db")));
    out.push((Source::Devin, roaming.join("devin/cli/sessions.db")));
    out
}
/// Size and time of a file, counting what its database has not merged yet.
fn stamp(path: &Path) -> Option<(i64, i64)> {
    let of = |p: &Path| {
        let m = std::fs::metadata(p).ok()?;
        let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis();
        Some((m.len().cast_signed(), i64::try_from(t).ok()?))
    };
    let (size, time) = of(path)?;
    let (more, later) = of(Path::new(&format!("{}-wal", path.display()))).unwrap_or_default();
    Some((size + more, time.max(later)))
}

fn open(path: &Path) -> Response<Connection> {
    let c = Connection::open(path).map_err(db)?;
    c.busy_timeout(Duration::from_secs(5)).map_err(db)?;
    c.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;
         CREATE TABLE IF NOT EXISTS event (provider TEXT, key INTEGER, slot INTEGER, model TEXT,
           input INTEGER, read INTEGER, write INTEGER, output INTEGER, PRIMARY KEY (provider,key)) WITHOUT ROWID;
         CREATE TABLE IF NOT EXISTS source (path TEXT PRIMARY KEY, size INTEGER, stamp INTEGER,
           offset INTEGER, state TEXT) WITHOUT ROWID;",
    )
    .map_err(db)?;
    Ok(c)
}
fn keep(c: &mut Connection, job: &Job, events: &[Event]) -> rusqlite::Result<()> {
    let tx = c.transaction()?;
    {
        // An answer is written several times while it arrives: the largest count is the final one.
        let mut add = tx.prepare_cached(
            "INSERT INTO event VALUES (?1,?2,?3,?4,?5,?6,?7,?8) ON CONFLICT DO UPDATE SET
             slot=min(slot,excluded.slot), input=max(input,excluded.input), read=max(read,excluded.read),
             write=max(write,excluded.write), output=max(output,excluded.output)",
        )?;
        for e in events {
            let slot = e.at.div_euclid(SLOT);
            add.execute(params![job.source.key(), e.key, slot, e.model, e.input, e.read, e.write, e.output])?;
        }
        let m = &job.mark;
        tx.prepare_cached("INSERT OR REPLACE INTO source VALUES (?1,?2,?3,?4,?5)")?.execute(params![
            job.path.to_string_lossy(),
            m.size,
            m.stamp,
            m.offset,
            m.state
        ])?;
    }
    tx.commit()
}
fn sync(c: &mut Connection, found: Vec<(Source, PathBuf)>) -> Response<()> {
    let mut jobs = Vec::new();
    {
        let mut known = c.prepare("SELECT size,stamp,offset,state FROM source WHERE path=?1").map_err(db)?;
        for (source, path) in found {
            let Some((size, stamp)) = stamp(&path) else { continue };
            let old = known
                .query_row([path.to_string_lossy()], |r| {
                    Ok(Mark { size: r.get(0)?, stamp: r.get(1)?, offset: r.get(2)?, state: r.get(3)? })
                })
                .unwrap_or_default();
            if (old.size, old.stamp) == (size, stamp) {
                continue;
            }
            let text = matches!(source, Source::Claude | Source::Codex);
            // Shorter than what was read: it is another file now.
            let from = if text && size < old.offset { Mark::default() } else { old };
            jobs.push(Mutex::new(Job { source, path, mark: Mark { size, stamp, ..from } }));
        }
    }
    let next = AtomicUsize::new(0);
    let (tx, rx) = mpsc::sync_channel::<(usize, Vec<Event>)>(READERS);
    thread::scope(|s| {
        for _ in 0..READERS.min(jobs.len()) {
            let (tx, next, jobs) = (tx.clone(), &next, &jobs);
            s.spawn(move || {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else { return };
                    // One that cannot be read now is tried again the next time.
                    let events = read(&mut job.lock().unwrap_or_else(PoisonError::into_inner));
                    if let Ok(events) = events
                        && tx.send((i, events)).is_err()
                    {
                        return;
                    }
                }
            });
        }
        drop(tx);
        for (i, events) in rx {
            keep(c, &jobs[i].lock().unwrap_or_else(PoisonError::into_inner), &events).map_err(db)?;
        }
        Ok(())
    })
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Row {
    provider: String,
    model: String,
    /// Start of the quarter of an hour, in seconds.
    at: i64,
    input: i64,
    read: i64,
    write: i64,
    output: i64,
    calls: i64,
}
fn summary(c: &Connection) -> rusqlite::Result<Vec<Row>> {
    let mut query = c.prepare(
        "SELECT provider,model,slot,sum(input),sum(read),sum(write),sum(output),count(*)
         FROM event GROUP BY 1,2,3 ORDER BY 3",
    )?;
    let rows = query.query_map([], |r| {
        Ok(Row {
            provider: r.get(0)?,
            model: r.get(1)?,
            at: r.get::<_, i64>(2)? * SLOT,
            input: r.get(3)?,
            read: r.get(4)?,
            write: r.get(5)?,
            output: r.get(6)?,
            calls: r.get(7)?,
        })
    })?;
    rows.collect()
}
/// What is already known, or everything again after reading what is new.
pub fn tokens(app: &App, refresh: bool) -> Response<Vec<Row>> {
    static READING: Mutex<()> = Mutex::new(());
    let mut c = open(&app.data.join("usage.db"))?;
    if refresh {
        let _one = READING.lock().unwrap_or_else(PoisonError::into_inner);
        sync(&mut c, sources())?;
    }
    summary(&c).map_err(db)
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Limit {
    name: String,
    /// From 0 to 100.
    used: f64,
    resets_at: Option<i64>,
    minutes: Option<i64>,
}
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Quota {
    plan: Option<String>,
    limits: Vec<Limit>,
    /// Early resets the provider gave away and are still unused.
    resets: Option<i64>,
}
fn window(minutes: Option<i64>) -> String {
    match minutes {
        Some(10080) => "Semanal".into(),
        Some(m) if m % 1440 == 0 => format!("Últimos {} días", m / 1440),
        Some(m) if m % 60 == 0 => format!("Últimas {} horas", m / 60),
        _ => "Límite".into(),
    }
}
fn claude_quota(v: &Value) -> Quota {
    let limits = v["rate_limits"]["limits"].as_array().into_iter().flatten().filter_map(|l| {
        let minutes = match l["group"].as_str()? {
            "session" => Some(300),
            "weekly" => Some(10080),
            _ => None,
        };
        let scope = &l["scope"];
        let only = text(&scope["model"]["display_name"]).or_else(|| text(&scope["display_name"]));
        Some(Limit {
            name: window(minutes) + &only.map(|o| format!(" · {o}")).unwrap_or_default(),
            used: l["percent_precise"].as_f64().or_else(|| l["percent"].as_f64())?,
            resets_at: l["resets_at"].as_str().and_then(seconds),
            minutes,
        })
    });
    Quota { plan: text(&v["subscription_type"]), limits: limits.collect(), resets: None }
}
fn codex_quota(v: &Value) -> Quota {
    let main = &v["rateLimits"];
    let mut limits = Vec::new();
    let mut add = |of: &Value, name: Option<String>| {
        for l in [&of["primary"], &of["secondary"]] {
            let Some(used) = l["usedPercent"].as_f64() else { continue };
            let minutes = l["windowDurationMins"].as_i64();
            limits.push(Limit {
                name: window(minutes) + &name.as_ref().map(|n| format!(" · {n}")).unwrap_or_default(),
                used,
                resets_at: l["resetsAt"].as_i64(),
                minutes,
            });
        }
    };
    add(main, None);
    for (id, of) in v["rateLimitsByLimitId"].as_object().into_iter().flatten() {
        if main["limitId"] != id.as_str() {
            add(of, Some(text(&of["limitName"]).unwrap_or_else(|| id.clone())));
        }
    }
    Quota {
        plan: text(&main["planType"]),
        limits,
        resets: v["rateLimitResetCredits"]["availableCount"].as_i64(),
    }
}
fn antigravity_quota(v: &Value) -> Quota {
    let groups = v["command"]["data"]["groups"].as_array().into_iter().flatten();
    let limits = groups.flat_map(|g| {
        g["buckets"].as_array().into_iter().flatten().filter_map(|b| {
            let minutes = match b["window"].as_str() {
                Some("weekly") => Some(10080),
                Some("daily") => Some(1440),
                Some("5h" | "five_hour") => Some(300),
                _ => None,
            };
            let group = text(&g["name"]).map(|n| n.replace(" Models", "")).unwrap_or_default();
            Some(Limit {
                name: format!("{} · {group}", window(minutes)),
                used: (1.0 - b["remaining_fraction"].as_f64()?) * 100.0,
                resets_at: b["reset_time"].as_str().and_then(seconds),
                minutes,
            })
        })
    });
    Quota { limits: limits.collect(), ..Quota::default() }
}
fn antigravity_cli() -> Option<PathBuf> {
    let name = if cfg!(windows) { "agy.exe" } else { "agy" };
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let local = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("agy/bin"));
    std::env::split_paths(&paths)
        .chain(local)
        .filter(|d| d.is_absolute())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}
/// Nothing means that this program does not say.
pub fn quota(app: &App, provider: &str) -> Response<Option<Quota>> {
    if provider == Source::Antigravity.key() {
        let Some(program) = antigravity_cli() else { return Ok(None) };
        let mut command = isolated(&program.to_string_lossy(), &["usage", "--json"]);
        command.current_dir(&app.data);
        let limits = ProcessLimits { wall: Duration::from_secs(25), max_output_bytes: 1 << 20 };
        let done = run_limited(command, limits).map_err(|e| e.to_string())?;
        let answer = done.output.find('{').and_then(|i| {
            serde_json::Deserializer::from_str(&done.output[i..]).into_iter::<Value>().next()?.ok()
        });
        let quota = answer.map(|v| antigravity_quota(&v)).filter(|q| !q.limits.is_empty());
        return quota.map(Some).ok_or_else(|| "Antigravity no respondió. Revisá su sesión.".into());
    }
    if !agent::providers().iter().any(|p| p.key == provider && p.ready) {
        return Ok(None);
    }
    let asked = |kind: &ProviderKind| {
        if *kind == ProviderKind::Codex {
            json!({"id":2,"method":"account/rateLimits/read"})
        } else {
            json!({"type":"control_request","request_id":"quota","request":{"subtype":"get_usage"}})
        }
    };
    models::ask(app, provider, asked, |kind, v| {
        let quota = if *kind == ProviderKind::Codex {
            (v["id"] == 2).then(|| codex_quota(&v["result"]))
        } else {
            (v["type"] == "control_response" && v["response"]["request_id"] == "quota")
                .then(|| claude_quota(&v["response"]["response"]))
        }?;
        Some(if quota.limits.is_empty() {
            Err("El proveedor no informó límites.".into())
        } else {
            Ok(Some(quota))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn dates_are_exact() {
        assert_eq!(seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(seconds("2024-02-29T12:30:15.123Z"), Some(1_709_209_815));
        assert_eq!(seconds("2026-12-29T21:16:35+00:00"), Some(1_798_578_995));
        assert_eq!(seconds("mañana"), None);
    }

    #[test]
    fn an_answer_counts_once_however_many_times_it_is_written() {
        let dir = tempfile::tempdir().expect("dir");
        let line = |id: &str, out: i64| {
            json!({"type":"assistant","timestamp":"2026-12-01T10:00:00.000Z","requestId":"r","message":{
                "id":id,"model":"claude-x","usage":{"input_tokens":2,"cache_read_input_tokens":100,
                "cache_creation_input_tokens":10,"output_tokens":out}}})
            .to_string()
        };
        let a = dir.path().join("a.jsonl");
        let half = line("two", 9);
        let mut file = File::create(&a).expect("file");
        write!(file, "{}\n{}\n{}", line("one", 1), line("one", 50), &half[..40]).expect("write");
        // A resumed conversation copies what came before.
        let b = dir.path().join("b.jsonl");
        std::fs::write(&b, line("one", 50) + "\n").expect("write");
        let mut c = open(&dir.path().join("usage.db")).expect("db");
        let all = || vec![(Source::Claude, a.clone()), (Source::Claude, b.clone())];
        sync(&mut c, all()).expect("sync");
        let rows = summary(&c).expect("rows");
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].input, rows[0].read, rows[0].write), (2, 100, 10));
        assert_eq!((rows[0].output, rows[0].calls), (50, 1));
        // The line that was cut is read once it is whole.
        writeln!(file, "{}", &half[40..]).expect("write");
        sync(&mut c, all()).expect("sync");
        let rows = summary(&c).expect("rows");
        assert_eq!((rows[0].output, rows[0].calls), (59, 2));
    }

    #[test]
    fn codex_takes_the_model_from_the_turn_and_does_not_count_the_cache_twice() {
        let mut model = String::new();
        let turn =
            json!({"timestamp":"2026-12-01T10:00:00Z","type":"turn_context","payload":{"model":"gpt-x"}});
        assert_eq!(codex_line(&turn.to_string(), &mut model), None);
        let usage = json!({"input_tokens":100,"cached_input_tokens":80,"output_tokens":7});
        let count = json!({"timestamp":"2026-12-01T10:00:00Z","type":"event_msg","payload":{"type":"token_count",
            "info":{"total_token_usage":usage,"last_token_usage":usage}}});
        let e = codex_line(&count.to_string(), &mut model).expect("event");
        assert_eq!((e.model.as_str(), e.input, e.read, e.output), ("gpt-x", 20, 80, 7));
        let empty = json!({"timestamp":"2026-12-01T10:00:00Z","payload":{"type":"token_count","info":null}});
        assert_eq!(codex_line(&empty.to_string(), &mut model), None);
    }

    #[test]
    fn antigravity_counters_survive_unknown_fields_and_broken_bytes() {
        // 1:{4:{2:5, 3:7, 5:300}, 19:"g"}, 2:[2]
        let used = [0x10, 5, 0x18, 7, 0x28, 0xac, 0x02];
        let mut call = vec![0x22, used.len() as u8];
        call.extend(used);
        call.extend([0x9a, 0x01, 1, b'g']);
        let mut data = vec![0x0a, call.len() as u8];
        data.extend(&call);
        data.extend([0x12, 1, 2, 0x25, 0, 0, 0, 0]);
        assert_eq!(antigravity(&data), Some(("g".into(), [5, 300, 0, 7], 2)));
        for n in 0..data.len() {
            let _ = antigravity(&data[..n]);
        }
    }

    #[test]
    fn quotas_speak_the_same_language() {
        let q = claude_quota(&json!({"subscription_type":"pro","rate_limits":{"limits":[
            {"group":"session","percent":36,"percent_precise":35.8,"resets_at":"2026-12-23T04:30:00+00:00","scope":null},
            {"group":"weekly","percent":10,"resets_at":null,"scope":{"model":{"display_name":"Opus"}}}]}}));
        assert_eq!(q.plan.as_deref(), Some("pro"));
        assert_eq!((q.limits[0].name.as_str(), q.limits[0].used), ("Últimas 5 horas", 35.8));
        assert_eq!(q.limits[1].name, "Semanal · Opus");
        let one = json!({"limitId":"codex","planType":"plus","primary":{"usedPercent":100,"windowDurationMins":300,"resetsAt":9},"secondary":null});
        let q = codex_quota(
            &json!({"rateLimits":one,"rateLimitsByLimitId":{"codex":one},"rateLimitResetCredits":{"availableCount":2}}),
        );
        assert_eq!(
            (q.limits.len(), q.limits[0].used, q.limits[0].resets_at, q.resets),
            (1, 100.0, Some(9), Some(2))
        );
        let q = antigravity_quota(&json!({"command":{"data":{"groups":[{"name":"Gemini Models","buckets":[
            {"window":"weekly","remaining_fraction":0.25,"reset_time":"2026-12-29T21:16:35Z"}]}]}}}));
        assert_eq!((q.limits[0].name.as_str(), q.limits[0].used), ("Semanal · Gemini", 75.0));
    }

    /// Reads the real records of this computer: `cargo test real_records -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs the records of a person"]
    fn real_records() {
        let dir = tempfile::tempdir().expect("dir");
        let mut c = open(&dir.path().join("usage.db")).expect("db");
        for _ in 0..2 {
            let from = std::time::Instant::now();
            sync(&mut c, sources()).expect("sync");
            println!("{:?}", from.elapsed());
        }
        let mut q = c
            .prepare("SELECT provider,count(*),sum(input+read+write+output),sum(CASE WHEN slot*900>unixepoch()-2592000 THEN input+read+write+output END),min(slot)*900 FROM event GROUP BY 1")
            .expect("query");
        let rows = q
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, Option<i64>>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            })
            .expect("rows");
        for r in rows {
            println!("{r:?}");
        }
        println!("{} filas", summary(&c).expect("rows").len());
    }
}
#[cfg(test)]
#[test]
fn codex_window_reads_only_the_exact_session_last_call() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("2026/12/23");
    std::fs::create_dir_all(&dir).unwrap();
    let id = "12345678-1234-1234-1234-123456789abc";
    let usage = |tokens: u64| {
        serde_json::json!({"type":"event_msg","payload":{"type":"token_count","info":{
        "last_token_usage":{"input_tokens":tokens,"cached_input_tokens":55,"output_tokens":13},
        "total_token_usage":{"input_tokens":9999999},"model_context_window":128000}}})
    };
    std::fs::write(
        dir.join(format!("rollout-2026-{id}.jsonl")),
        format!("{}\n{}\nnot json\n", usage(200), usage(800)),
    )
    .unwrap();
    assert_eq!(window_in(d.path(), id), Some((813, Some(128000))));
    assert!(window_in(d.path(), "12345678-1234-1234-1234-123456789abd").is_none());
    assert!(window_in(d.path(), "../otro").is_none());
}
