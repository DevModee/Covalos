//! Codex app-server v2 over the child's own stdio. One process per turn,
//! one thread subscription, and no grants that survive the current action.
use super::{Follow, Gate, Notice, Request, Response, Step, files, permissions, shown};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    io::{self, Write},
    path::Path,
    sync::mpsc::Receiver,
    time::Duration,
};

const PROTOCOL: &str =
    "Codex no pudo iniciar o completar el turno con aprobación. Revisá la versión del CLI.";
const POLICY: &str = "Codex no confirmó la carpeta y los permisos de revisión. No se envió el pedido.";
const LIMIT: usize = 64 * 1024;

pub(super) fn server_args(args: &mut Vec<String>) -> Response<()> {
    // Preserve the account's launch plan and model provider, replacing only exec.
    let at = args.iter().position(|v| v == "exec").ok_or(PROTOCOL)?;
    args.truncate(at);
    args.extend(["app-server", "--listen", "stdio://"].map(String::from));
    Ok(())
}

pub(super) fn write(mut stdin: impl Write, rx: Receiver<Value>) -> io::Result<()> {
    permissions::line(
        &mut stdin,
        &json!({"id":1,"method":"initialize","params":{
            "clientInfo":{"name":"covalos","version":env!("CARGO_PKG_VERSION")}
        }}),
    )?;
    // Only bound the handshake. A human can take longer to decide.
    for _ in 0..3 {
        let frame = rx.recv_timeout(Duration::from_secs(45)).map_err(|_| io::ErrorKind::TimedOut)?;
        permissions::line(&mut stdin, &frame)?;
    }
    for frame in rx {
        permissions::line(&mut stdin, &frame)?;
    }
    Ok(())
}

#[derive(PartialEq)]
enum Stage {
    Init,
    Thread,
    Turn,
    Running,
    Done,
}

pub(super) struct Server {
    stage: Stage,
    thread_request: Value,
    turn_request: Value,
    thread: String,
    turn: String,
    patches: HashMap<String, Value>,
    streaming: HashSet<String>,
    outstanding: HashMap<String, Value>,
    baseline: Option<[u64; 3]>,
}

fn identifier(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.is_empty() && s.len() <= 512 && permissions::visible(s))
}

fn tokens(usage: &Value) -> Option<[u64; 3]> {
    let total = &usage["total"];
    Some([
        total["inputTokens"].as_u64()?,
        total["outputTokens"].as_u64()?,
        total["cachedInputTokens"].as_u64()?,
    ])
}

impl Server {
    pub(super) fn new(
        r: &Request,
        prepared: &str,
        resume: Option<&str>,
        fork: bool,
        folder: Option<&tempfile::TempDir>,
    ) -> Self {
        let method = if fork {
            "thread/fork"
        } else if resume.is_some() {
            "thread/resume"
        } else {
            "thread/start"
        };
        let mut thread = json!({
            "cwd":r.root, "approvalPolicy":"on-request", "approvalsReviewer":"user", "sandbox":"read-only",
            "config":{"features.default_mode_request_user_input":true}
        });
        if let Some(id) = resume {
            thread["threadId"] = id.into();
            thread["excludeTurns"] = true.into();
        }
        let mut input = vec![json!({"type":"text","text":prepared})];
        if let Some(dir) = folder {
            // pictures() has already validated and materialized all images.
            for (n, image) in r.images.iter().enumerate() {
                let ext = image.extension().expect("validated image");
                input.push(json!({"type":"localImage","path":dir.path().join(format!("{n}.{ext}"))}));
            }
        }
        let mut turn = json!({
            "cwd":r.root, "approvalPolicy":"on-request", "approvalsReviewer":"user",
            "sandboxPolicy":{"type":"readOnly","networkAccess":false}, "input":input
        });
        if let Some(model) = &r.model {
            thread["model"] = model.clone().into();
            turn["model"] = model.clone().into();
        }
        if let Some(effort) = &r.effort {
            turn["effort"] = effort.clone().into();
        }
        Self {
            stage: Stage::Init,
            thread_request: json!({"id":2,"method":method,"params":thread}),
            turn_request: json!({"id":3,"method":"turn/start","params":turn}),
            thread: String::new(),
            turn: String::new(),
            patches: HashMap::new(),
            streaming: HashSet::new(),
            outstanding: HashMap::new(),
            baseline: resume.is_none().then_some([0; 3]),
        }
    }

    pub(super) fn finished(&self) -> bool {
        self.stage == Stage::Done
    }

    fn handshake(&mut self, frame: &Value, follow: &mut Follow) -> Response<()> {
        let result = &frame["result"];
        if !frame["error"].is_null() || !result.is_object() {
            return Err(PROTOCOL.into());
        }
        match (&self.stage, frame["id"].as_i64()) {
            (Stage::Init, Some(1)) => {
                self.stage = Stage::Thread;
                follow.with_gate(|gate, active, _| {
                    if !active {
                        return Err("stale".into());
                    }
                    gate.send(json!({"method":"initialized"}))?;
                    gate.send(self.thread_request.clone())?;
                    Ok(Notice::None)
                })
            }
            (Stage::Thread, Some(2)) => {
                let id = identifier(&result["thread"]["id"]).ok_or(PROTOCOL)?;
                let cwd = result["cwd"].as_str().ok_or(POLICY)?;
                let prior = &self.thread_request["params"]["threadId"];
                if result["sandbox"]["type"] != "readOnly"
                    || result["sandbox"]["networkAccess"] == true
                    || result["approvalPolicy"] != "on-request"
                    || result["approvalsReviewer"] != "user"
                    || files::root(Path::new(cwd)).ok().as_ref() != Some(&follow.root)
                    || (self.thread_request["method"] == "thread/resume" && prior != id)
                    || (self.thread_request["method"] == "thread/fork" && prior == id)
                {
                    return Err(POLICY.into());
                }
                self.thread = id.into();
                self.stage = Stage::Turn;
                self.turn_request["params"]["threadId"] = id.into();
                follow.with_gate(|gate, active, edits| {
                    if !active || !edits {
                        return Err("stale".into());
                    }
                    gate.send(self.turn_request.take())?;
                    Ok(Notice::None)
                })?;
                follow.step(Step::Session(self.thread.clone()));
                Ok(())
            }
            (Stage::Turn, Some(3)) => {
                self.turn = identifier(&result["turn"]["id"]).ok_or(PROTOCOL)?.to_owned();
                self.stage = Stage::Running;
                Ok(())
            }
            _ => Err(PROTOCOL.into()),
        }
    }

    pub(super) fn line(&mut self, line: &str, follow: &mut Follow) -> Response<()> {
        if self.finished() || line.trim().is_empty() {
            return Ok(());
        }
        let frame: Value = serde_json::from_str(line).map_err(|_| PROTOCOL)?;
        let Some(method) = frame["method"].as_str() else { return self.handshake(&frame, follow) };
        let p = &frame["params"];
        let mine = !self.thread.is_empty() && p["threadId"] == self.thread;
        let running = self.stage == Stage::Running && mine && p["turnId"] == self.turn;
        if let Some(id) = frame.get("id") {
            if id.as_i64().is_none() && identifier(id).is_none() {
                return Err(PROTOCOL.into());
            }
            return self.request(follow, method, id, p, running);
        }
        if !mine {
            return Ok(());
        }
        if method == "serverRequest/resolved" {
            let id = &p["requestId"];
            self.outstanding.retain(|_, wire| wire != id);
            return follow.with_gate(|gate, _, _| Ok(gate.cancel(id)));
        }
        if method == "thread/tokenUsage/updated" && self.stage == Stage::Turn {
            self.baseline = tokens(&p["tokenUsage"]);
        }
        if self.stage == Stage::Running && method == "turn/completed" && p["turn"]["id"] == self.turn {
            if p["turn"]["status"] != "completed" {
                let message = p["turn"]["error"]["message"]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 2048)
                    .unwrap_or("Codex interrumpió el turno.");
                follow.step(Step::Failed(message.to_owned()));
            }
            self.stage = Stage::Done;
            follow.step(Step::Done);
            return Ok(());
        }
        if !running {
            return Ok(());
        }
        let item = &p["item"];
        match method {
            "item/agentMessage/delta" => {
                if let (Some(id), Some(text)) = (identifier(&p["itemId"]), p["delta"].as_str()) {
                    self.streaming.insert(id.to_owned());
                    follow.step(Step::Text(text.into()));
                }
            }
            "item/started" if item["type"] == "fileChange" => {
                self.patch(&item["id"], &item["changes"])?;
            }
            "item/fileChange/patchUpdated" => self.patch(&p["itemId"], &p["changes"])?,
            "item/completed" => {
                let Some(id) = identifier(&item["id"]) else { return Ok(()) };
                if let Some(wire) = self.outstanding.remove(id) {
                    follow.with_gate(|gate, _, _| Ok(gate.cancel(&wire)))?;
                }
                match item["type"].as_str() {
                    Some("commandExecution")
                        if matches!(item["status"].as_str(), Some("completed" | "failed")) =>
                    {
                        follow.step(Step::Tool {
                            name: "shell".into(),
                            detail: item["command"].as_str().unwrap_or_default().into(),
                            path: None,
                            near: None,
                        });
                    }
                    Some("agentMessage") => {
                        if !self.streaming.remove(id)
                            && let Some(text) = item["text"].as_str()
                        {
                            follow.step(Step::Text(text.into()));
                        }
                        if let Some(list) = item["questions"].as_array() {
                            for q in list.iter().take(4) {
                                if let Some(text) = q["title"].as_str() {
                                    let options = q["options"]
                                        .as_array()
                                        .into_iter()
                                        .flatten()
                                        .filter_map(Value::as_str)
                                        .take(4)
                                        .map(|s| format!(" | {s}"))
                                        .collect::<String>();
                                    follow.step(Step::Text(format!("\nPregunta: {text}{options}")));
                                }
                            }
                        }
                        follow.step(Step::TextEnd);
                    }
                    Some("fileChange") => {
                        self.patches.remove(id);
                        if item["status"] == "completed" {
                            for change in item["changes"].as_array().into_iter().flatten() {
                                for path in [&change["path"], &change["kind"]["move_path"]]
                                    .into_iter()
                                    .filter_map(Value::as_str)
                                {
                                    follow.step(Step::Tool {
                                        name: "edit".into(),
                                        detail: path.into(),
                                        path: Some(path.into()),
                                        near: None,
                                    });
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            "thread/tokenUsage/updated" => {
                let usage = &p["tokenUsage"];
                // Totals can include earlier turns on resume. Never charge those again.
                if let (Some(now), Some(base)) = (tokens(usage), self.baseline) {
                    follow.step(Step::Usage {
                        input: now[0].saturating_sub(base[0]),
                        output: now[1].saturating_sub(base[1]),
                    });
                    follow.step(Step::Cached(now[2].saturating_sub(base[2])));
                }
                if let Some(n) = usage["last"]["totalTokens"].as_u64() {
                    follow.step(Step::Context(n));
                }
                if let Some(n) = usage["modelContextWindow"].as_u64() {
                    follow.step(Step::Window(n));
                }
            }
            "error" if p["willRetry"] == false => {
                follow.step(Step::Failed("Codex no pudo completar el turno.".into()));
            }
            _ => {}
        }
        Ok(())
    }

    fn patch(&mut self, id: &Value, changes: &Value) -> Response<()> {
        let id = identifier(id).ok_or(PROTOCOL)?;
        if self.outstanding.contains_key(id) && self.patches.get(id) != Some(changes) {
            return Err("La propuesta de Codex cambió durante la revisión. Se canceló el turno.".into());
        }
        if self.patches.len() >= 16 || changes.to_string().len() > LIMIT {
            self.patches.remove(id);
        } else {
            self.patches.insert(id.into(), changes.clone());
        }
        Ok(())
    }

    fn request(
        &mut self,
        follow: &Follow,
        method: &str,
        id: &Value,
        p: &Value,
        running: bool,
    ) -> Response<()> {
        if self.outstanding.values().any(|wire| wire == id) {
            return Err(PROTOCOL.into());
        }
        let item = identifier(&p["itemId"]);
        let eligible =
            running && item.is_some_and(|v| !self.outstanding.contains_key(v)) && self.outstanding.len() < 16;
        let root = &follow.root;
        follow.with_gate(|gate, active, edits| {
            let decline = |gate: &Gate, result: Value| -> Response<Notice> {
                gate.send(json!({"id":id,"result":result}))?;
                Ok(Notice::None)
            };
            let ok = eligible && active;
            let notice = match method {
                "item/tool/requestUserInput" if ok => gate.ask(id.clone(), p, true)?,
                "item/tool/requestUserInput" => return decline(gate, json!({"answers":{}})),
                "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => {
                    let review = if !ok || !edits {
                        None
                    } else if method == "item/commandExecution/requestApproval" {
                        command(p, root)
                    } else {
                        item.and_then(|key| self.patches.get(key))
                            .and_then(|changes| patch_detail(p, changes, root))
                    };
                    let Some((tool, detail, paths)) = review else {
                        return decline(gate, json!({"decision":"decline"}));
                    };
                    let Some(checkpoint) = follow.checkpoint.as_ref() else {
                        return decline(gate, json!({"decision":"decline"}));
                    };
                    match gate.codex(id.clone(), tool, detail, paths, checkpoint) {
                        Ok(notice) => notice,
                        Err(_) => return decline(gate, json!({"decision":"decline"})),
                    }
                }
                // These APIs grant whole scopes or credentials, never a single
                // inspectable operation. They are deliberately not approval buttons.
                "item/permissions/requestApproval" => {
                    return decline(gate, json!({"permissions":{},"scope":"turn"}));
                }
                "mcpServer/elicitation/request" => {
                    return decline(gate, json!({"action":"decline","content":null}));
                }
                "execCommandApproval" | "applyPatchApproval" => {
                    return decline(gate, json!({"decision":"denied"}));
                }
                _ => {
                    gate.send(json!({"id":id, "error":{"code":-32601,"message":"Unsupported request"}}))?;
                    return Ok(Notice::None);
                }
            };
            if let (Some(key), Notice::Ask(_)) = (item, &notice) {
                self.outstanding.insert(key.to_owned(), id.clone());
            }
            Ok(notice)
        })
    }
}

type Review = (&'static str, String, Vec<String>);

fn safe(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= LIMIT && permissions::visible(s) && !permissions::sensitive(s)
}

fn command(p: &Value, root: &Path) -> Option<Review> {
    let cmd = p["command"].as_str()?;
    let cwd = p["cwd"].as_str()?;
    let path = Path::new(cwd);
    if !safe(cmd)
        || !safe(cwd)
        || cwd.contains(['\n', '\t'])
        || !path.is_absolute()
        || !files::root(path).ok()?.starts_with(root)
        || (!p["kind"].is_null() && p["kind"] != "command")
        || (!p["environmentId"].is_null() && p["environmentId"] != "local")
        || !p["networkApprovalContext"].is_null()
        || !p["additionalPermissions"].is_null()
        || !p["availableDecisions"].is_null()
            && !p["availableDecisions"].as_array()?.iter().any(|v| v == "accept")
    {
        return None;
    }
    Some((
        "ejecutar un comando",
        format!("Puede ejecutarse fuera del entorno restringido.\nCarpeta: {cwd}\n\n{cmd}"),
        vec![],
    ))
}

fn patch_detail(p: &Value, changes: &Value, root: &Path) -> Option<Review> {
    if !p["grantRoot"].is_null() {
        return None;
    }
    let changes = changes.as_array()?;
    if !(1..=16).contains(&changes.len()) {
        return None;
    }
    let mut detail = String::new();
    let mut paths = Vec::new();
    for change in changes {
        let path = shown(root, change["path"].as_str()?)?;
        let kind = &change["kind"];
        let verb = match kind["type"].as_str()? {
            "update" => "Editar",
            "delete" => "Eliminar",
            "add" => "Crear",
            _ => return None,
        };
        let diff = change["diff"].as_str()?.replace("\r\n", "\n");
        if !safe(&path) || !safe(&diff) || !kind["movePath"].is_null() {
            return None;
        }
        detail.push_str(&format!("{verb} {path}"));
        paths.push(path);
        if !kind["move_path"].is_null() {
            let to = shown(root, kind["move_path"].as_str()?)?;
            if !safe(&to) {
                return None;
            }
            detail.push_str(&format!(" → {to}"));
            paths.push(to);
        }
        detail.push_str(&format!("\n{diff}\n\n"));
    }
    (detail.len() <= LIMIT).then_some(("cambiar archivos", detail, paths))
}
