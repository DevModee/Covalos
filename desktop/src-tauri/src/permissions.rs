//! One queue per running turn. Wire ids, original inputs and file revisions stay here.
//! A local id can resolve exactly one action or one set of questions.
mod questions;
use crate::{agent::shown, files, history, store::Response};
use questions::Question;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    path::Path,
    sync::mpsc::{self, Receiver, SyncSender},
    time::Duration,
};

const INIT: &str = "covalos-init";
const LIMIT: usize = 16;
const CHANNEL_ERROR: &str = "El agente cerró el canal de permisos.";
const REJECT: &str = "Covalos rechazó esta acción. No la reintentes sin permiso.";

#[derive(Clone, Serialize)]
pub struct Prompt {
    pub id: String,
    pub tool: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub questions: Option<Vec<Question>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
}

#[derive(Serialize)]
pub struct Waiting {
    pub thread: String,
    pub request: Prompt,
}

enum Reply {
    Claude { input: Value, path: Option<String> },
    Codex,
    Proposal,
}

struct Pending {
    request: Prompt,
    wire_id: Value,
    reply: Reply,
    revisions: Vec<Option<String>>,
}

impl Pending {
    fn rejected(&self) -> Option<(String, String)> {
        match &self.reply {
            Reply::Claude { path: Some(path), .. } => Some((self.request.tool.clone(), path.clone())),
            _ => None,
        }
    }

    fn response(&self, allow: bool, answers: Option<Value>) -> Value {
        let id = &self.wire_id;
        match &self.reply {
            Reply::Claude { input, .. } => {
                let id = id.as_str().expect("Claude request id");
                if !allow {
                    return denied(id);
                }
                let updated = match answers {
                    Some(answers) => json!({"questions":input["questions"], "answers":answers}),
                    None => input.clone(),
                };
                response(id, json!({"behavior":"allow","updatedInput":updated}))
            }
            Reply::Codex if self.request.questions.is_some() => {
                json!({"id":id,"result":{"answers":answers.unwrap_or_else(||json!({}))}})
            }
            Reply::Codex => json!({"id":id,"result":{"decision":if allow {"accept"} else {"decline"}}}),
            Reply::Proposal => Value::Bool(allow),
        }
    }
}

pub enum Notice {
    Ask(Prompt),
    End(String),
    None,
}

pub struct Gate {
    input: Option<SyncSender<Value>>,
    initial: Option<Value>,
    review: bool,
    pending: Vec<Pending>,
    rejected: Vec<(String, String)>,
}

pub(crate) fn line(mut out: impl Write, frame: &Value) -> io::Result<()> {
    serde_json::to_writer(&mut out, frame)?;
    out.write_all(b"\n")?;
    out.flush()
}

/// Reading stdout must stay independent of writing large stdin frames.
pub fn write(mut out: impl Write, rx: Receiver<Value>) -> io::Result<()> {
    line(
        &mut out,
        &json!({
            "type":"control_request","request_id":INIT,"request":{"subtype":"initialize"}
        }),
    )?;
    let first = rx.recv_timeout(Duration::from_secs(60)).map_err(|_| io::ErrorKind::TimedOut)?;
    line(&mut out, &first)?;
    for frame in rx {
        line(&mut out, &frame)?;
    }
    Ok(())
}

fn response(id: &str, body: Value) -> Value {
    json!({"type":"control_response","response":{
        "subtype":"success","request_id":id,"response":body
    }})
}
fn denied(id: &str) -> Value {
    response(id, json!({"behavior":"deny","message":REJECT}))
}

/// Refuse to display or silently abbreviate commands containing credentials.
pub fn sensitive(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "authorization",
        "bearer ",
        "api-key",
        "api_key",
        "apikey",
        "private key",
        "password",
        "passwd",
        "access_token",
        "auth_token",
        "oauth_token",
        "session_token",
        "secret_key",
        "client_secret",
        "token=",
        "token\"",
        "--token",
        "secret=",
        "cookie:",
        "sk-ant-",
        "sk-proj-",
        "ghp_",
        "github_pat_",
        "xoxb-",
        "akia",
        "id_rsa",
        "id_ed25519",
        ".npmrc",
        ".netrc",
        ".env",
        ".credentials",
    ]
    .iter()
    .any(|k| lower.contains(k))
        || lower.split("://").skip(1).any(|url| url.split('/').next().is_some_and(|h| h.contains('@')))
}

pub(crate) fn visible(s: &str) -> bool {
    !s.chars().any(|c| {
        (c.is_control() && c != '\n' && c != '\t')
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    })
}

fn describe(tool: &str, input: &Value) -> Option<String> {
    let fields = input.as_object()?;
    if fields.is_empty()
        || tool.is_empty()
        || tool.len() > 128
        || !visible(tool)
        || !tool.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
        || matches!(tool, "AskUserQuestion" | "ExitPlanMode" | "EnterPlanMode" | "PermissionRequest")
    {
        return None;
    }
    let all = input.to_string();
    if all.len() > 16_384 || sensitive(&all) || sensitive(tool) {
        return None;
    }
    // Never replace a command with the model's own description of it.
    if matches!(tool, "Bash" | "PowerShell" | "Shell") {
        let command = input["command"].as_str()?;
        if command.trim().is_empty() || !visible(command) {
            return None;
        }
        let mut extra = fields.clone();
        extra.remove("description");
        extra.remove("command");
        return Some(if extra.is_empty() {
            command.into()
        } else {
            format!("{command}\n\n{}", Value::Object(extra))
        });
    }
    if !visible(&all) {
        return None;
    }
    serde_json::to_string_pretty(input).ok()
}

impl Gate {
    /// `content` is the message as the provider takes it: a text, or a list of texts and images.
    pub fn new(content: Value, review: bool) -> (Self, Receiver<Value>) {
        let (mut gate, rx) = Self::channel();
        gate.initial = Some(content);
        gate.review = review;
        (gate, rx)
    }

    pub fn channel() -> (Self, Receiver<Value>) {
        let (tx, rx) = mpsc::sync_channel(LIMIT + 1);
        (Self { input: Some(tx), initial: None, review: true, pending: Vec::new(), rejected: Vec::new() }, rx)
    }

    pub fn send(&self, value: Value) -> Response<()> {
        self.input.as_ref().ok_or(CHANNEL_ERROR)?.try_send(value).map_err(|_| CHANNEL_ERROR.into())
    }

    pub fn waiting(&self, thread: &str) -> Vec<Waiting> {
        self.pending
            .iter()
            .map(|p| Waiting { thread: thread.to_owned(), request: p.request.clone() })
            .collect()
    }

    fn register(&mut self, mut pending: Pending) -> Response<Notice> {
        if self.pending.len() >= LIMIT
            || self.input.is_none()
            || self.pending.iter().any(|p| p.wire_id == pending.wire_id)
        {
            return Err("La solicitud de permiso está fuera de secuencia.".into());
        }
        let mut entropy = [0u8; 16];
        getrandom::fill(&mut entropy).map_err(|_| "No se pudo identificar el permiso.")?;
        pending.request.id = format!("{:032x}", u128::from_le_bytes(entropy));
        let request = pending.request.clone();
        self.pending.push(pending);
        Ok(Notice::Ask(request))
    }

    pub fn cancel(&mut self, wire_id: &Value) -> Notice {
        let Some(i) = self.pending.iter().position(|p| &p.wire_id == wire_id) else { return Notice::None };
        let p = self.pending.remove(i);
        self.rejected.extend(p.rejected());
        Notice::End(p.request.id)
    }

    pub fn codex(
        &mut self,
        id: Value,
        tool: &str,
        detail: String,
        paths: Vec<String>,
        checkpoint: &history::Checkpoint,
    ) -> Response<Notice> {
        let revisions = paths.iter().map(|path| checkpoint.review_revision(path)).collect::<Response<_>>()?;
        self.register(Pending {
            request: Prompt { id: String::new(), tool: tool.into(), detail, questions: None, paths },
            wire_id: id,
            reply: Reply::Codex,
            revisions,
        })
    }

    pub fn propose(&mut self, path: String, tool: &str, detail: String) -> Response<Notice> {
        // The host applies its retained proposal with an exact compare-and-swap.
        self.register(Pending {
            request: Prompt {
                id: String::new(),
                tool: tool.into(),
                detail,
                questions: None,
                paths: vec![path],
            },
            wire_id: Value::Null,
            reply: Reply::Proposal,
            revisions: vec![],
        })
    }

    pub fn ask(&mut self, id: Value, input: &Value, codex: bool) -> Response<Notice> {
        let Some(questions) = questions::parse(input, codex) else {
            self.send(if codex {
                json!({"id":id,"result":{"answers":{}}})
            } else {
                denied(id.as_str().unwrap_or_default())
            })?;
            return Ok(Notice::None);
        };
        let reply = if codex { Reply::Codex } else { Reply::Claude { input: input.clone(), path: None } };
        self.register(Pending {
            request: Prompt {
                id: String::new(),
                tool: "Pregunta".into(),
                detail: String::new(),
                questions: Some(questions),
                paths: vec![],
            },
            wire_id: id,
            reply,
            revisions: vec![],
        })
    }

    pub fn receive(
        &mut self,
        frame: Value,
        root: &Path,
        active: bool,
        edits: bool,
        checkpoint: Option<&history::Checkpoint>,
    ) -> Response<Notice> {
        if frame["type"] == "control_response" {
            let r = &frame["response"];
            if r["request_id"] == INIT && self.initial.is_some() {
                if r["subtype"] != "success" {
                    return Err("Claude Code no pudo iniciar el canal de permisos.".into());
                }
                let prompt = self.initial.take();
                self.send(json!({"type":"user","session_id":"","parent_tool_use_id":null,
                    "message":{"role":"user","content":prompt}}))?;
            }
            return Ok(Notice::None);
        }
        let id = frame["request_id"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 512)
            .ok_or("Claude Code envió una solicitud sin identificador válido.")?;
        if frame["type"] == "control_cancel_request" {
            return Ok(self.cancel(&frame["request_id"]));
        }
        if self.initial.is_some() || self.pending.iter().any(|p| p.wire_id == id) {
            return Err("La solicitud de permiso está fuera de secuencia.".into());
        }
        let req = &frame["request"];
        if req["subtype"] != "can_use_tool" {
            self.send(json!({"type":"control_response","response":{
                "subtype":"error","request_id":id,"error":"Unsupported control request"
            }}))?;
            return Ok(Notice::None);
        }
        let tool = req["tool_name"].as_str().unwrap_or("");
        let input = &req["input"];
        if active && tool == "AskUserQuestion" && self.pending.len() < LIMIT {
            return self.ask(id.into(), input, false);
        }
        let file =
            input.get("file_path").or_else(|| input.get("notebook_path")).or_else(|| input.get("path"));
        let path = file.and_then(Value::as_str).and_then(|p| shown(root, p));
        let safe_path = (file.is_none() || path.is_some())
            && req.get("blocked_path").and_then(Value::as_str).is_none_or(|s| shown(root, s).is_some());
        let supported = !self.review
            || matches!(tool, "Read" | "Glob" | "Grep" | "Edit" | "Write" | "Bash" | "PowerShell");
        let detail = (active && edits && supported && safe_path && self.pending.len() < LIMIT)
            .then(|| describe(tool, input))
            .flatten();
        let Some(detail) = detail else {
            if let Some(path) = path {
                self.rejected.push((tool.to_owned(), path));
            }
            self.send(denied(id))?;
            return Ok(Notice::None);
        };
        let mut revisions = vec![];
        let paths = path.iter().cloned().collect();
        if self.review && matches!(tool, "Edit" | "Write") {
            let Some(revision) = path.as_deref().and_then(|p| checkpoint?.review_revision(p).ok()) else {
                if let Some(path) = path {
                    self.rejected.push((tool.to_owned(), path));
                }
                self.send(denied(id))?;
                return Ok(Notice::None);
            };
            revisions.push(revision);
        }
        self.register(Pending {
            request: Prompt { id: String::new(), tool: tool.into(), detail, questions: None, paths },
            wire_id: id.into(),
            reply: Reply::Claude { input: input.clone(), path },
            revisions,
        })
    }

    pub fn contains(&self, id: &str) -> bool {
        self.pending.iter().any(|p| p.request.id == id)
    }

    pub fn answer(
        &mut self,
        root: &Path,
        id: &str,
        edits: bool,
        allow: bool,
        answers: Option<&[Vec<String>]>,
    ) -> Response<()> {
        let i = self
            .pending
            .iter()
            .position(|p| p.request.id == id)
            .ok_or("Este permiso ya no está pendiente.")?;
        let p = &self.pending[i];
        let answers = match (&p.request.questions, answers, allow) {
            (Some(list), Some(values), true) => Some(
                questions::encode(list, values, matches!(p.reply, Reply::Codex))
                    .ok_or("Revisá las respuestas. Evitá incluir claves o datos privados.")?,
            ),
            (None, None, true) if edits => None,
            (_, None, false) => None,
            _ => return Err("Esa respuesta no corresponde a esta solicitud.".into()),
        };
        let p = self.pending.remove(i);
        let valid = p.request.paths.iter().all(|path| files::resolve(root, path).is_ok())
            && p.request
                .paths
                .iter()
                .zip(&p.revisions)
                .all(|(path, revision)| history::revision_of(root, path).as_ref() == Ok(revision));
        if !allow || !valid {
            self.rejected.extend(p.rejected());
        }
        self.send(p.response(allow && valid, answers))?;
        if allow && !valid {
            return Err("El archivo o la ruta cambió. Se rechazó la acción.".into());
        }
        Ok(())
    }

    pub fn deny_all(&mut self) {
        for p in std::mem::take(&mut self.pending) {
            self.rejected.extend(p.rejected());
            if self.send(p.response(false, None)).is_err() {
                self.input.take();
            }
        }
    }

    pub fn close(&mut self) {
        self.deny_all();
        self.input.take();
    }

    pub fn take_rejected(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.rejected)
    }
}
