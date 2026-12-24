//! Models the signed-in account can use, as its own CLI reports them. Asking costs no tokens.
use crate::{App, agent, store::Response};
use covalos_agents::{ProviderKind, launch::Purpose};
use covalos_engine::process::{contain, kill_tree, own_group};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::Stdio,
    sync::{PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(25);
const EFFORTS: [&str; 8] = ["none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra"];

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    id: String,
    name: String,
    efforts: Vec<String>,
    default_effort: Option<String>,
    is_default: bool,
    /// Older or less common: shown after asking for more.
    more: bool,
}

pub fn valid_effort(effort: &str) -> bool {
    EFFORTS.contains(&effort)
}
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('-')
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._:/[]".contains(&b))
}

pub(crate) fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|s| !s.trim().is_empty()).map(str::to_owned)
}
fn effort(value: &Value) -> Option<String> {
    text(value).filter(|e| valid_effort(e))
}
fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn claude(list: &Value) -> Vec<Model> {
    // The first row only says which of the others is the default.
    let standard = items(list).find(|m| m["value"] == "default").map(|m| &m["resolvedModel"]);
    items(list)
        .filter(|m| m["value"] != "default")
        .filter_map(|m| {
            let id = text(&m["value"]).filter(|id| valid_id(id))?;
            Some(Model {
                name: text(&m["displayName"]).unwrap_or_else(|| id.clone()),
                efforts: items(&m["supportedEffortLevels"]).filter_map(effort).collect(),
                default_effort: effort(&m["defaultEffort"]),
                is_default: standard.is_some_and(|s| !s.is_null() && *s == m["resolvedModel"]),
                more: m["overflow"] == true,
                id,
            })
        })
        .collect()
}
fn codex(list: &Value) -> Vec<Model> {
    items(list)
        .filter(|m| m["hidden"] != true)
        .filter_map(|m| {
            let id = text(&m["model"]).filter(|id| valid_id(id))?;
            Some(Model {
                name: text(&m["displayName"]).unwrap_or_else(|| id.clone()).replace('-', " "),
                efforts: items(&m["supportedReasoningEfforts"])
                    .filter_map(|e| effort(&e["reasoningEffort"]))
                    .collect(),
                default_effort: effort(&m["defaultReasoningEffort"]),
                is_default: m["isDefault"] == true,
                more: false,
                id,
            })
        })
        .collect()
}

/// The models inside one message of the CLI, or nothing when the message is something else.
fn answer(kind: &ProviderKind, v: &Value) -> Option<Response<Vec<Model>>> {
    let refused = || Err("El proveedor no entregó su lista de modelos.".to_owned());
    let models = if *kind == ProviderKind::Codex {
        if v["id"] != 2 {
            return None;
        }
        codex(&v["result"]["data"])
    } else {
        let r = &v["response"];
        if v["type"] != "control_response" || r["request_id"] != "start" {
            return None;
        }
        claude(&r["response"]["models"])
    };
    Some(if models.is_empty() { refused() } else { Ok(models) })
}

/// Starts the provider's own CLI, asks one thing and leaves. Nothing here reaches a model.
pub(crate) fn ask<T>(
    app: &App,
    provider: &str,
    question: impl Fn(&ProviderKind) -> Value,
    answer: impl Fn(&ProviderKind, &Value) -> Option<Response<T>>,
) -> Response<T> {
    let (spec, mut command) = agent::command(app, provider, &Purpose::Inspect, &app.data)?;
    let mut requests = if spec.kind == ProviderKind::Codex {
        command.arg("app-server");
        vec![
            json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"covalos","version":env!("CARGO_PKG_VERSION")}}}),
            json!({"method":"initialized"}),
        ]
    } else {
        command.args(["--print", "--input-format", "stream-json", "--output-format", "stream-json"]);
        command.args(["--verbose", "--setting-sources", "user"]);
        vec![json!({"type":"control_request","request_id":"start","request":{"subtype":"initialize"}})]
    };
    let question = question(&spec.kind);
    if !question.is_null() {
        requests.push(question);
    }
    own_group(&mut command);
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo iniciar {} ({e}).", spec.label))?;
    contain(&child);
    let (mut input, output) = (child.stdin.take(), child.stdout.take());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in output.into_iter().flat_map(|o| BufReader::new(o).lines()).map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    if let Some(input) = &mut input {
        for r in &requests {
            let _ = writeln!(input, "{r}");
        }
        let _ = input.flush();
    }
    let end = Instant::now() + PATIENCE;
    let found = loop {
        let Ok(line) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) else {
            break Err(format!("{} no respondió. Revisá que tengas la sesión iniciada.", spec.label));
        };
        let message: Option<Value> = serde_json::from_str(&line).ok();
        if let Some(found) = message.and_then(|m| answer(&spec.kind, &m)) {
            break found;
        }
    };
    // Its input stays open until here: the CLI leaves as soon as it closes.
    drop(input);
    kill_tree(&mut child);
    let _ = child.wait();
    found
}

pub fn list(app: &App, provider: &str) -> Response<Vec<Model>> {
    if let Some(known) = app.models.lock().unwrap_or_else(PoisonError::into_inner).get(provider) {
        return Ok(known.clone());
    }
    let question = |kind: &ProviderKind| {
        if *kind == ProviderKind::Codex {
            json!({"id":2,"method":"model/list","params":{"limit":100,"includeHidden":false,"cursor":null}})
        } else {
            Value::Null
        }
    };
    let found = ask(app, provider, question, answer)?;
    app.models.lock().unwrap_or_else(PoisonError::into_inner).insert(provider.to_owned(), found.clone());
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_names_its_default_and_what_goes_under_more() {
        let line = json!({"type":"control_response","response":{"request_id":"start","response":{"models":[
            {"value":"default","resolvedModel":"claude-b-2","displayName":"Default"},
            {"value":"a","resolvedModel":"claude-a-1","displayName":"A 1","supportedEffortLevels":["low","weird"]},
            {"value":"b","resolvedModel":"claude-b-2","displayName":"B 2","overflow":true},
            {"value":"--flag","displayName":"Bad"}]}}});
        let m = answer(&ProviderKind::ClaudeCode, &line).unwrap().unwrap();
        assert_eq!(m.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(m[0].efforts, ["low"]);
        assert_eq!((m[0].is_default, m[1].is_default, m[1].more), (false, true, true));
    }
    #[test]
    fn codex_answers_only_to_our_request() {
        assert!(answer(&ProviderKind::Codex, &json!({"id":1,"result":{}})).is_none());
        let line = json!({"id":2,"result":{"data":[{"model":"gpt-9","displayName":"GPT-9","isDefault":true,
            "defaultReasoningEffort":"low","supportedReasoningEfforts":[{"reasoningEffort":"low"}]}]}});
        let m = answer(&ProviderKind::Codex, &line).unwrap().unwrap();
        assert_eq!(m[0].default_effort.as_deref(), Some("low"));
        assert!(answer(&ProviderKind::Codex, &json!({"id":2,"error":{}})).unwrap().is_err());
    }
    #[test]
    #[ignore = "asks the CLIs installed on this computer"]
    fn installed_providers_report_their_models() {
        let d = tempfile::tempdir().unwrap();
        let app = App::for_test(d.path());
        for provider in ["claude-code", "codex"] {
            let models = list(&app, provider).unwrap();
            println!("{provider}: {:?}", models.iter().map(|m| &m.name).collect::<Vec<_>>());
            assert_eq!(models.iter().filter(|m| m.is_default).count(), 1);
        }
    }
}
