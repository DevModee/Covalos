use std::io::{Cursor, Write};
use std::sync::{Arc, Mutex};

use covalos_ctl::catalog::{Command, SplitDirection, catalog};
use covalos_ctl::mcp::{McpServer, PROTOCOL_VERSION};
use covalos_ctl::router::{ControlHandler, Router, RpcError};
use serde_json::{Value, json};

#[derive(Clone, Default)]
struct MockHandler(Arc<Mutex<Vec<Command>>>);

impl ControlHandler for MockHandler {
    fn handle(&self, command: Command) -> Result<Value, RpcError> {
        self.0.lock().unwrap().push(command.clone());
        match command {
            Command::ChatSplit { .. } => Ok(json!({"chat_id": "chat-1"})),
            Command::ChatSend { message, .. } => Ok(json!({"sent": message})),
            other => panic!("Unexpected command: {other:?}"),
        }
    }
}

#[test]
fn mcp_lists_the_catalog_and_dispatches_chat_tools() {
    let requests = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {},
            "clientInfo": {"name":"test-client","version":"1"}
        }}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":"split","method":"tools/call","params":{
            "name":"chat_split","arguments":{"pane_id":"pane-1","direction":"vertical"}
        }}),
        json!({"jsonrpc":"2.0","id":"send","method":"tools/call","params":{
            "name":"chat_send","arguments":{"chat_id":"chat-1","message":"hello\nfrom MCP"}
        }}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{
            "name":"chat_send","arguments":{"chat_id":"chat-1"}
        }}),
    ];
    let mut input = Vec::new();
    for request in requests {
        writeln!(&mut input, "{request}").unwrap();
    }
    let handler = MockHandler::default();
    let mut output = Vec::new();
    McpServer::new(Router::new(handler.clone()))
        .serve(Cursor::new(input), &mut output)
        .unwrap();
    let output = String::from_utf8(output).unwrap();
    let responses: Vec<Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses.len(), 5);
    assert_eq!(responses[0]["result"]["protocolVersion"], PROTOCOL_VERSION);
    assert_eq!(responses[1]["id"], 2);
    let tools = &responses[1]["result"]["tools"];
    assert_eq!(*tools, json!(catalog()));
    let tools = tools.as_array().unwrap();
    let names: Vec<_> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "window_list",
            "workspace_list",
            "pane_split",
            "editor_open",
            "editor_read",
            "chat_list",
            "chat_split",
            "chat_send",
            "chat_status",
            "chat_transcript",
            "chat_cancel",
            "chat_agent",
            "chat_model",
            "chat_effort",
            "git_status",
            "git_diff",
            "worktree_list",
            "worktree_create",
            "worktree_remove",
            "terminal_start",
            "terminal_read",
            "terminal_interrupt",
            "browser_tabs",
            "browser_open",
            "browser_read",
            "browser_click",
            "browser_console",
        ]
    );
    let send_tool = tools
        .iter()
        .find(|tool| tool["name"] == "chat_send")
        .unwrap();
    assert_eq!(
        send_tool["inputSchema"]["required"],
        json!(["chat_id", "message"])
    );
    assert_eq!(
        send_tool["inputSchema"]["properties"]["message"]["type"],
        "string"
    );

    for (response, id, result) in [
        (&responses[2], "split", json!({"chat_id": "chat-1"})),
        (&responses[3], "send", json!({"sent": "hello\nfrom MCP"})),
    ] {
        assert_eq!(response["id"], id);
        assert_eq!(response["result"]["isError"], false);
        let content = &response["result"]["content"][0];
        assert_eq!(content["type"], "text");
        assert_eq!(
            serde_json::from_str::<Value>(content["text"].as_str().unwrap()).unwrap(),
            result
        );
    }
    assert_eq!(responses[4]["result"]["isError"], true);
    assert_eq!(
        *handler.0.lock().unwrap(),
        [
            Command::ChatSplit {
                pane_id: Some("pane-1".into()),
                direction: Some(SplitDirection::Vertical)
            },
            Command::ChatSend {
                chat_id: "chat-1".into(),
                message: "hello\nfrom MCP".into()
            },
        ]
    );
}
