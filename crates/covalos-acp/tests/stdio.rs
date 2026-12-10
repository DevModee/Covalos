//! The integration executable also runs as the mock adapter when spawned with a flag.

use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use covalos_acp::adapter::{LaunchSpec, load_agents};
use covalos_acp::client::{Client, Error, Event};
use covalos_acp::protocol::{
    ContentBlock, KnownUpdate, NewSessionRequest, PermissionOutcome, PromptRequest, SessionUpdate,
    StopReason,
};
use serde_json::{Value, json};

const WAIT: Duration = Duration::from_secs(5);

fn main() {
    match env::args().nth(1).as_deref() {
        Some("--mock-acp") => mock_adapter(),
        Some("--stuck-acp") => stuck_adapter(),
        _ => {
            session_lifecycle();
            stops_unresponsive_adapter(true);
            stops_unresponsive_adapter(false);
            println!("ACP stdio integration passed");
        }
    }
}

fn session_lifecycle() {
    let temp = tempfile::tempdir().unwrap();
    let executable_name = format!("mock adapter{}", env::consts::EXE_SUFFIX);
    fs::copy(
        env::current_exe().unwrap(),
        temp.path().join(&executable_name),
    )
    .unwrap();
    let config = temp.path().join("agents.json");
    let exit_marker = temp.path().join("clean exit");
    fs::write(
        &config,
        serde_json::to_vec(&json!({
            "mock": {
                "command": format!("./{executable_name}"),
                "args": ["--mock-acp"],
                "env": {"ACP_MOCK_EXIT_MARKER": exit_marker},
            }
        }))
        .unwrap(),
    )
    .unwrap();
    let agents = load_agents(config).unwrap();
    let (client, events) = Client::spawn(agents["mock"].command().unwrap()).unwrap();
    assert_eq!(
        client
            .initialize(Default::default(), WAIT)
            .unwrap()
            .protocol_version,
        1
    );

    let first = client
        .new_session(NewSessionRequest {
            cwd: temp.path().to_path_buf(),
            mcp_servers: vec![],
        })
        .unwrap();
    let second = client
        .new_session(NewSessionRequest {
            cwd: temp.path().to_path_buf(),
            mcp_servers: vec![],
        })
        .unwrap();
    assert_eq!(first.wait(WAIT).unwrap().session_id, "first");
    assert_eq!(second.wait(WAIT).unwrap().session_id, "second");

    let prompt = client
        .prompt(PromptRequest {
            session_id: "first".into(),
            prompt: vec![ContentBlock::text("¿Seguimos?\nSí. 🧉")],
        })
        .unwrap();
    let Event::Update(update) = events.recv_timeout(WAIT).unwrap() else {
        panic!("expected stream update");
    };
    assert_eq!(update.session_id, "first");
    let SessionUpdate::Known(KnownUpdate::AgentMessageChunk(chunk)) = update.update else {
        panic!("expected agent message");
    };
    assert_eq!(chunk.content, ContentBlock::text("¡Claro! 😀"));

    let Event::Permission(permission) = events.recv_timeout(WAIT).unwrap() else {
        panic!("expected permission request");
    };
    client
        .respond_permission(
            permission.id,
            PermissionOutcome::Selected {
                option_id: "allow".into(),
            },
        )
        .unwrap();
    assert!(matches!(
        events.recv_timeout(WAIT).unwrap(),
        Event::Permission(_)
    ));
    client.cancel("first").unwrap();
    assert_eq!(
        prompt.wait(WAIT).unwrap().stop_reason,
        StopReason::Cancelled
    );

    let next = client
        .prompt(PromptRequest {
            session_id: "first".into(),
            prompt: vec![ContentBlock::text("Siguiente")],
        })
        .unwrap();
    assert_eq!(next.wait(WAIT).unwrap().stop_reason, StopReason::EndTurn);
    client.shutdown().unwrap();
    assert_eq!(fs::read_to_string(exit_marker).unwrap(), "closed stdin");
}

fn stops_unresponsive_adapter(cancel: bool) {
    let spec = LaunchSpec::new(env::current_exe().unwrap());
    let mut command: Command = spec.command().unwrap();
    command.arg("--stuck-acp");
    let (client, events) = Client::spawn(command).unwrap();
    client.initialize(Default::default(), WAIT).unwrap();
    let prompt = client
        .prompt(PromptRequest {
            session_id: "stuck".into(),
            prompt: vec![ContentBlock::text("Hello")],
        })
        .unwrap();
    assert!(matches!(
        events.recv_timeout(WAIT).unwrap(),
        Event::Update(_)
    ));
    if cancel {
        assert!(matches!(
            client.cancel_and_shutdown("stuck", &prompt, Duration::from_millis(50)),
            Err(Error::Timeout)
        ));
    } else {
        drop(client);
        assert!(matches!(prompt.wait(WAIT), Err(Error::Disconnected)));
    }
    // The reader and writer both release their event senders when the child exits.
    assert!(matches!(
        events.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}

fn mock_adapter() {
    let mut input = io::stdin().lock().lines();
    initialize(&mut input);

    let first = receive(&mut input, "session/new");
    let second = receive(&mut input, "session/new");
    assert_eq!(first["params"]["mcpServers"], json!([]));
    assert_ne!(first["id"], second["id"]);
    reply(&second, json!({"sessionId": "second"}));
    reply(&first, json!({"sessionId": "first"}));

    let prompt = receive(&mut input, "session/prompt");
    assert_eq!(
        prompt["params"],
        json!({
            "sessionId":"first",
            "prompt":[{"type":"text","text":"¿Seguimos?\nSí. 🧉"}],
        })
    );
    update("first");
    // Use the in-flight prompt's ID in the other RPC direction.
    permission(prompt["id"].clone());
    let decision = next_message(&mut input);
    assert_eq!(
        decision,
        json!({
            "jsonrpc":"2.0", "id":prompt["id"],
            "result":{"outcome":{"outcome":"selected","optionId":"allow"}}
        })
    );

    permission(json!("at-cancel"));
    let cancel = receive(&mut input, "session/cancel");
    assert_eq!(
        cancel,
        json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":"first"}})
    );
    assert_cancelled(&mut input, "at-cancel");
    permission(json!("after-cancel"));
    assert_cancelled(&mut input, "after-cancel");
    reply(&prompt, json!({"stopReason":"cancelled"}));

    let next = receive(&mut input, "session/prompt");
    assert_eq!(next["params"]["sessionId"], "first");
    reply(&next, json!({"stopReason":"end_turn"}));
    assert!(input.next().is_none());
    fs::write(env::var_os("ACP_MOCK_EXIT_MARKER").unwrap(), "closed stdin").unwrap();
}

fn stuck_adapter() {
    let mut input = io::stdin().lock().lines();
    initialize(&mut input);
    receive(&mut input, "session/prompt");
    update("stuck");
    loop {
        thread::park();
    }
}

fn initialize(input: &mut impl Iterator<Item = io::Result<String>>) {
    let request = receive(input, "initialize");
    assert_eq!(request["params"]["protocolVersion"], 1);
    reply(
        &request,
        json!({"protocolVersion":1,"agentCapabilities":{},"authMethods":[]}),
    );
}

fn next_message(input: &mut impl Iterator<Item = io::Result<String>>) -> Value {
    let value: Value = serde_json::from_str(&input.next().unwrap().unwrap()).unwrap();
    assert_eq!(value["jsonrpc"], "2.0");
    value
}

fn receive(input: &mut impl Iterator<Item = io::Result<String>>, method: &str) -> Value {
    let value = next_message(input);
    assert_eq!(value["method"], method);
    value
}

fn send(value: Value) {
    let mut output = io::stdout().lock();
    writeln!(output, "{value}").unwrap();
    output.flush().unwrap();
}

fn reply(request: &Value, result: Value) {
    send(json!({"jsonrpc":"2.0","id":request["id"],"result":result}));
}

fn update(session_id: &str) {
    send(json!({"jsonrpc":"2.0","method":"session/update","params":{
        "sessionId":session_id,
        "update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"¡Claro! 😀"}}
    }}));
}

fn permission(id: Value) {
    send(
        json!({"jsonrpc":"2.0","id":id,"method":"session/request_permission","params":{
            "sessionId":"first",
            "toolCall":{"toolCallId":"tool"},
            "options":[{"optionId":"allow","kind":"allow_once","name":"Allow"}]
        }}),
    );
}

fn assert_cancelled(input: &mut impl Iterator<Item = io::Result<String>>, id: &str) {
    assert_eq!(
        next_message(input),
        json!({
            "jsonrpc":"2.0","id":id,"result":{"outcome":{"outcome":"cancelled"}}
        })
    );
}
