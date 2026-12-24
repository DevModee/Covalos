//! Turns a provider's output lines into what the window shows, including the
//! text of a file while the agent is still producing it.
use covalos_agents::event::{AgentEvent, ClaudeDecoder, CodexDecoder, StreamDecoder};
use serde_json::Value;
use std::collections::HashSet;

/// How Claude Code reports that `--max-budget-usd` ran out.
const CAPPED: &str = "error_max_budget_usd";
const OVER_BUDGET: &str = "El turno llegó al tope de gasto y se detuvo. Lo que alcanzó a hacer sigue ahí: pedile que siga, o cambiá el tope en Ajustes › Modelos y permisos.";

#[derive(Debug, PartialEq)]
pub enum Step {
    /// CLI control channel. These frames never become chat messages.
    Control(Value),
    Session(String),
    Text(String),
    /// The current paragraph is complete.
    TextEnd,
    Tool {
        name: String,
        detail: String,
        path: Option<String>,
        /// The text an edit is about to replace. It tells the line of the change.
        near: Option<String>,
    },
    /// The agent started producing a file. `old` is the fragment it replaces.
    Write {
        path: String,
        old: Option<String>,
    },
    WriteText(String),
    WriteEnd,
    Usage {
        input: u64,
        output: u64,
    },
    Cost(u64),
    /// Tokens the conversation takes up after the last answer, and how many the model can hold.
    Context(u64),
    Cached(u64),
    Window(u64),
    Done,
    Failed(String),
}

pub enum Decoder {
    Claude { base: ClaudeDecoder, tool: Option<Tool>, spoke: bool, announced: HashSet<String> },
    Codex(CodexDecoder),
}
pub struct Tool {
    json: String,
    sent: usize,
    open: bool,
}

impl Decoder {
    pub fn new(provider: &str) -> Option<Self> {
        match provider {
            "claude-code" => Some(Self::Claude {
                base: ClaudeDecoder::default(),
                tool: None,
                spoke: false,
                announced: HashSet::new(),
            }),
            "codex" => Some(Self::Codex(CodexDecoder::default())),
            _ => None,
        }
    }

    pub fn line(&mut self, line: &str) -> Vec<Step> {
        let json: Value = serde_json::from_str(line.trim()).unwrap_or_default();
        let mut out = Vec::new();
        match self {
            Self::Claude { base, tool, spoke, announced } => {
                if matches!(
                    json["type"].as_str(),
                    Some("control_request" | "control_cancel_request" | "control_response")
                ) {
                    return vec![Step::Control(json)];
                }
                // Work done by a sub-agent is not this conversation's voice.
                if json["parent_tool_use_id"].is_string() {
                    return out;
                }
                let event = &json["event"];
                match event["type"].as_str() {
                    Some("content_block_start") if event["content_block"]["type"] == "tool_use" => {
                        let name = event["content_block"]["name"].as_str().unwrap_or_default();
                        *tool = matches!(name, "Write" | "Edit").then(|| Tool {
                            json: String::new(),
                            sent: 0,
                            open: false,
                        });
                    }
                    Some("content_block_delta") => {
                        if let (Some(t), Some(part)) =
                            (tool.as_mut(), event["delta"]["partial_json"].as_str())
                        {
                            t.json.push_str(part);
                            t.advance(&mut out);
                        }
                    }
                    Some("content_block_stop") => match tool.take() {
                        Some(t) if t.open => out.push(Step::WriteEnd),
                        Some(_) => {}
                        None => out.push(Step::TextEnd),
                    },
                    _ => {}
                }
                if json["type"] == "result"
                    && let Some(n) = json["usage"]["cache_read_input_tokens"].as_u64()
                {
                    out.push(Step::Cached(n));
                }
                if json["type"] == "assistant" {
                    let usage = &json["message"]["usage"];
                    let parts = [
                        "input_tokens",
                        "cache_read_input_tokens",
                        "cache_creation_input_tokens",
                        "output_tokens",
                    ];
                    let held = parts.iter().filter_map(|k| usage[*k].as_u64()).sum::<u64>();
                    if held > 0 {
                        out.push(Step::Context(held));
                    }
                    for block in json["message"]["content"].as_array().into_iter().flatten() {
                        if block["type"] == "tool_use"
                            && block["id"]
                                .as_str()
                                .filter(|s| !s.is_empty())
                                .is_none_or(|id| announced.insert(id.to_owned()))
                        {
                            out.push(claude_tool(block));
                        }
                    }
                }
                // Other models may have helped: the one that read the most leads the conversation.
                let models = json["modelUsage"].as_object().into_iter().flatten().map(|(_, m)| m);
                let read = |m: &Value| {
                    let of = |k: &str| m[k].as_u64().unwrap_or_default();
                    of("inputTokens") + of("cacheReadInputTokens") + of("cacheCreationInputTokens")
                };
                let window = models.max_by_key(|m| read(m)).and_then(|m| m["contextWindow"].as_u64());
                out.extend(window.filter(|w| *w > 0).map(Step::Window));
                // The shared decoder delays reporting an error until process exit.
                // Tell our bidirectional transport to close stdin even for a failed turn.
                if json["type"] == "result" && (json["is_error"] == true || json["subtype"] == CAPPED) {
                    if json["subtype"] == CAPPED {
                        out.push(Step::Failed(OVER_BUDGET.into()));
                    }
                    out.push(Step::Done);
                }
                for event in base.decode(line) {
                    match event {
                        AgentEvent::ToolStarted { .. } => {}
                        // The closing message repeats text that already streamed.
                        AgentEvent::Message { .. } if *spoke => {}
                        AgentEvent::TextDelta { text } => {
                            *spoke = true;
                            out.push(Step::Text(text));
                        }
                        other => normal(other, &mut out),
                    }
                }
            }
            Self::Codex(base) => {
                if json["type"] == "turn.completed"
                    && let Some(n) = json["usage"]["cached_input_tokens"].as_u64()
                {
                    out.push(Step::Cached(n));
                }
                // Some transports expose the last model call. turn.completed alone is the total of all calls.
                let info = &json["payload"]["info"];
                if json["payload"]["type"] == "token_count" {
                    let last = &info["last_token_usage"];
                    if let Some(input) = last["input_tokens"].as_u64().filter(|n| *n > 0) {
                        out.push(Step::Context(
                            input.saturating_add(last["output_tokens"].as_u64().unwrap_or(0)),
                        ));
                        out.extend(
                            info["model_context_window"].as_u64().filter(|n| *n > 0).map(Step::Window),
                        );
                    }
                }
                let item = &json["item"];
                if json["type"] == "item.started" && item["type"] == "command_execution" {
                    out.push(Step::Tool {
                        name: "shell".into(),
                        detail: item["command"].as_str().unwrap_or_default().into(),
                        path: None,
                        near: None,
                    });
                }
                if json["type"] == "item.completed" && item["type"] == "file_change" {
                    for change in item["changes"].as_array().into_iter().flatten() {
                        let path = change["path"].as_str().unwrap_or_default();
                        out.push(Step::Tool {
                            name: "edit".into(),
                            detail: path.into(),
                            path: Some(path.into()),
                            near: None,
                        });
                    }
                }
                for event in base.decode(line) {
                    if !matches!(event, AgentEvent::ToolStarted { .. }) {
                        normal(event, &mut out);
                    }
                }
            }
        }
        out
    }

    pub fn finish(&mut self, ok: bool) -> Vec<Step> {
        let mut out = Vec::new();
        let events = match self {
            Self::Claude { base, tool, .. } => {
                if tool.take().is_some_and(|t| t.open) {
                    out.push(Step::WriteEnd);
                }
                base.finish(ok)
            }
            Self::Codex(base) => base.finish(ok),
        };
        for event in events {
            normal(event, &mut out);
        }
        out
    }
}

fn normal(event: AgentEvent, out: &mut Vec<Step>) {
    match event {
        AgentEvent::Started { provider_session, .. } => out.push(Step::Session(provider_session)),
        AgentEvent::TextDelta { text } => out.push(Step::Text(text)),
        AgentEvent::Message { text } => out.extend([Step::Text(text), Step::TextEnd]),
        AgentEvent::Usage(u) => out.push(Step::Usage { input: u.input_tokens, output: u.output_tokens }),
        AgentEvent::Cost { usd_micros } => out.push(Step::Cost(usd_micros)),
        AgentEvent::TurnCompleted => out.push(Step::Done),
        AgentEvent::Failed { message } => out.push(Step::Failed(message)),
        _ => {}
    }
}

fn claude_tool(block: &Value) -> Step {
    let input = &block["input"];
    let path = input["file_path"].as_str().or_else(|| input["notebook_path"].as_str());
    let detail = path
        .or_else(|| {
            ["command", "pattern", "query", "url", "description"].iter().find_map(|k| input[*k].as_str())
        })
        .unwrap_or_default();
    Step::Tool {
        name: block["name"].as_str().unwrap_or("tool").into(),
        detail: if crate::permissions::sensitive(detail) {
            "Contenido privado omitido".into()
        } else {
            detail.chars().take(400).collect()
        },
        path: path.map(Into::into),
        near: input["old_string"].as_str().map(Into::into),
    }
}

impl Tool {
    fn advance(&mut self, out: &mut Vec<Step>) {
        let fields = strings(&self.json);
        let get = |k: &str| fields.iter().find(|f| f.0 == k);
        let Some((_, path, true)) = get("file_path") else {
            return;
        };
        let (old, text) = match (get("content"), get("new_string")) {
            (Some(t), _) => (None, t),
            (_, Some(t)) => match get("old_string") {
                Some((_, old, true)) => (Some(old.clone()), t),
                _ => return,
            },
            _ => return,
        };
        if !self.open {
            self.open = true;
            out.push(Step::Write { path: path.clone(), old });
        }
        if let Some(new) = text.1.get(self.sent..).filter(|n| !n.is_empty()) {
            self.sent = text.1.len();
            out.push(Step::WriteText(new.to_owned()));
        }
    }
}

/// Top-level string fields of a JSON object that may still be arriving.
/// Each one says whether its closing quote was seen.
fn strings(json: &str) -> Vec<(String, String, bool)> {
    let mut chars = json.chars().peekable();
    let (mut out, mut key, mut depth) = (Vec::new(), None::<String>, 0);
    while let Some(c) = chars.next() {
        match c {
            '{' | '[' => depth += 1,
            '}' | ']' => depth -= 1,
            ',' if depth == 1 => key = None,
            '"' => {
                let (text, closed) = string(&mut chars);
                if depth != 1 {
                    continue;
                }
                match key.take() {
                    None if closed => key = Some(text),
                    None => {}
                    Some(k) => out.push((k, text, closed)),
                }
            }
            _ => {}
        }
    }
    out
}

fn string(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> (String, bool) {
    let mut text = String::new();
    let hex = |chars: &mut std::iter::Peekable<std::str::Chars<'_>>| {
        let digits: String = chars.by_ref().take(4).collect();
        (digits.len() == 4).then(|| u32::from_str_radix(&digits, 16).ok()).flatten()
    };
    while let Some(c) = chars.next() {
        match c {
            '"' => return (text, true),
            '\\' => match chars.next() {
                Some('n') => text.push('\n'),
                Some('t') => text.push('\t'),
                Some('r') => text.push('\r'),
                Some('b') => text.push('\u{8}'),
                Some('f') => text.push('\u{c}'),
                Some('u') => {
                    let Some(mut code) = hex(chars) else { break };
                    if (0xd800..0xdc00).contains(&code) {
                        // Wait for the second half instead of showing a broken character.
                        if chars.next() != Some('\\') || chars.next() != Some('u') {
                            break;
                        }
                        let Some(low) = hex(chars) else { break };
                        code = 0x10000 + ((code - 0xd800) << 10) + (low.wrapping_sub(0xdc00) & 0x3ff);
                    }
                    text.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                }
                Some(other) => text.push(other),
                None => break,
            },
            c => text.push(c),
        }
    }
    (text, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn delta(part: &str) -> String {
        json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":part}}}).to_string()
    }
    fn start(name: &str) -> String {
        json!({"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"tool_use","name":name}}}).to_string()
    }
    const STOP: &str = r#"{"type":"stream_event","event":{"type":"content_block_stop"}}"#;

    #[test]
    fn repeated_envelopes_do_not_duplicate_an_action() {
        let mut d = Decoder::new("claude-code").unwrap();
        let call = |id| {
            json!({"type":"assistant","message":{"content":[{"type":"tool_use","id":id,"name":"Write","input":{"file_path":"a.ts"}}]}}).to_string()
        };
        for (id, n) in [("a", 1), ("a", 0), ("b", 1)] {
            assert_eq!(d.line(&call(id)).iter().filter(|s| matches!(s, Step::Tool { .. })).count(), n);
        }
    }

    /// Whatever the cut points, the pieces must add up to the file.
    #[test]
    fn a_file_streams_the_same_text_at_every_split() {
        let content = "fn main() {\n\t\"ñ 😀 \\ fin\"\n}\n";
        let input = json!({"content": content, "file_path": "C:\\p\\a.rs"})
            .to_string()
            .replace('😀', "\\ud83d\\ude00");
        // Providers send the path first.
        let input = format!("{{\"file_path\":\"C:\\\\p\\\\a.rs\",{}", &input[1..]);
        let chars: Vec<char> = input.chars().collect();
        for size in 1..9 {
            let mut d = Decoder::new("claude-code").unwrap();
            d.line(&start("Write"));
            let mut text = String::new();
            let mut writes = 0;
            for part in chars.chunks(size) {
                for step in d.line(&delta(&part.iter().collect::<String>())) {
                    match step {
                        Step::Write { path, old } => {
                            assert_eq!((path.as_str(), old), ("C:\\p\\a.rs", None));
                            writes += 1;
                        }
                        Step::WriteText(t) => text.push_str(&t),
                        other => panic!("{other:?}"),
                    }
                }
            }
            assert_eq!((writes, text.as_str()), (1, content), "size {size}");
            assert_eq!(d.line(STOP), [Step::WriteEnd]);
        }
    }

    #[test]
    fn an_edit_names_the_fragment_it_replaces() {
        let mut d = Decoder::new("claude-code").unwrap();
        d.line(&start("Edit"));
        assert!(d.line(&delta(r#"{"replace_all":false,"file_path":"a.ts","old_string":"a - "#)).is_empty());
        assert_eq!(
            d.line(&delta(r#"b","new_string":"a + b"#)),
            [Step::Write { path: "a.ts".into(), old: Some("a - b".into()) }, Step::WriteText("a + b".into())]
        );
    }

    #[test]
    fn commands_are_not_shown_as_files_and_text_is_not_repeated() {
        let mut d = Decoder::new("claude-code").unwrap();
        d.line(&start("Bash"));
        assert!(d.line(&delta(r#"{"command":"ls","content":"x"}"#)).is_empty());
        let say =
            json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"text":"Listo"}}});
        assert_eq!(d.line(&say.to_string()), [Step::Text("Listo".into())]);
        let end = json!({"type":"result","result":"Listo","usage":{"input_tokens":3,"output_tokens":4}});
        assert_eq!(d.line(&end.to_string()), [Step::Usage { input: 3, output: 4 }, Step::Done]);
        assert!(d.finish(true).is_empty());
    }

    #[test]
    fn the_context_is_the_one_of_the_last_answer_and_the_main_model() {
        let mut d = Decoder::new("claude-code").unwrap();
        let say = json!({"type":"assistant","message":{"content":[],"usage":{
            "input_tokens":2,"cache_read_input_tokens":900,"cache_creation_input_tokens":90,"output_tokens":8}}});
        assert!(d.line(&say.to_string()).contains(&Step::Context(1000)));
        let mut helper = say.clone();
        helper["parent_tool_use_id"] = json!("t");
        assert!(d.line(&helper.to_string()).is_empty());
        let end = json!({"type":"result","result":"","modelUsage":{
            "small":{"inputTokens":5,"contextWindow":200},"big":{"cacheReadInputTokens":900,"contextWindow":1000}}});
        assert!(d.line(&end.to_string()).contains(&Step::Window(1000)));
    }

    #[test]
    fn a_turn_over_budget_says_so_and_still_reports_its_cost() {
        let mut d = Decoder::new("claude-code").unwrap();
        let end = json!({"type":"result","subtype":CAPPED,"is_error":true,"total_cost_usd":0.5,
            "usage":{"input_tokens":3,"output_tokens":4}});
        assert_eq!(
            d.line(&end.to_string()),
            [
                Step::Failed(OVER_BUDGET.into()),
                Step::Done,
                Step::Usage { input: 3, output: 4 },
                Step::Cost(500_000)
            ]
        );
    }

    #[test]
    fn codex_aggregates_do_not_fill_the_context_window() {
        let mut d = Decoder::new("codex").unwrap();
        let sum=d.line(r#"{"type":"turn.completed","usage":{"input_tokens":900000,"output_tokens":45,"cached_input_tokens":600000}}"#);
        assert!(sum.contains(&Step::Cached(600000)));
        assert!(!sum.iter().any(|s| matches!(s, Step::Context(_))));
        let event=d.line(r#"{"type":"event_msg","payload":{"type":"token_count","info":{"model_context_window":128000,"last_token_usage":{"input_tokens":1250,"output_tokens":39}}}}"#);
        assert!(event.contains(&Step::Context(1289)) && event.contains(&Step::Window(128000)));
    }

    #[test]
    fn codex_reports_files_and_failures() {
        let mut d = Decoder::new("codex").unwrap();
        let edit = json!({"type":"item.completed","item":{"type":"file_change","changes":[{"path":"a.rs","kind":"update"}]}});
        assert_eq!(
            d.line(&edit.to_string()),
            [Step::Tool {
                name: "edit".into(),
                detail: "a.rs".into(),
                path: Some("a.rs".into()),
                near: None
            }]
        );
        d.line(r#"{"type":"error","message":"sin cuota"}"#);
        assert_eq!(d.finish(false), [Step::Failed("sin cuota".into())]);
    }
}
