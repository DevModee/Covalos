use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use covalos_ctl::catalog::Command;
use covalos_ctl::ipc::{ClientError, Discovery, IpcClient, IpcServer};
use covalos_ctl::router::{ControlHandler, Router, RpcError};
use serde_json::{Value, json};

#[derive(Clone, Default)]
struct MockHandler(Arc<Mutex<Vec<Command>>>);

impl ControlHandler for MockHandler {
    fn handle(&self, command: Command) -> Result<Value, RpcError> {
        self.0.lock().unwrap().push(command.clone());
        match command {
            Command::WindowList {} => Ok(json!([{"id": "window-1"}])),
            _ => Err(RpcError::CommandFailed {
                message: "The workspace is unavailable".into(),
                data: Some(json!({"workspace_id": "missing"})),
            }),
        }
    }
}

#[test]
fn ipc_round_trip_requires_the_discovery_token() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("control.json");
    let handler = MockHandler::default();
    let router = Router::new(handler.clone());
    let server = IpcServer::start(router.clone(), &path).unwrap();
    let discovery = Discovery::read(&path).unwrap();
    assert_ne!(discovery.port, 0);
    assert_eq!(discovery.token.len(), 64);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
    }

    assert!(matches!(
        IpcServer::start(router.clone(), &path),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists
    ));
    let mut wrong_token = discovery.token.clone();
    let replacement = if wrong_token.starts_with('0') {
        "1"
    } else {
        "0"
    };
    wrong_token.replace_range(..1, replacement);
    assert!(matches!(
        IpcClient::connect_with_token(discovery.port, &wrong_token),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied
    ));
    assert!(handler.0.lock().unwrap().is_empty());

    let mut client = IpcClient::connect(&path).unwrap();
    assert_eq!(
        client.call("window_list", json!({})).unwrap(),
        json!([{"id": "window-1"}])
    );
    assert!(matches!(
        client.call("window_list", json!({"unexpected": true})),
        Err(ClientError::Rpc(error)) if error.code == -32602
    ));
    assert!(matches!(
        client.call("git_status", json!({"workspace_id": "missing"})),
        Err(ClientError::Rpc(error)) if error.code == -32000
            && error.data == Some(json!({"workspace_id": "missing"}))
    ));
    assert_eq!(
        *handler.0.lock().unwrap(),
        [
            Command::WindowList {},
            Command::GitStatus {
                workspace_id: "missing".into()
            },
        ]
    );

    let shutdown_started = Instant::now();
    server.shutdown().unwrap();
    assert!(shutdown_started.elapsed() < Duration::from_secs(3));
    assert!(!path.exists());
    assert!(matches!(
        client.call("window_list", json!({})),
        Err(ClientError::Io(_))
    ));
    let replacement = IpcServer::start(router, &path).unwrap();
    assert_ne!(Discovery::read(&path).unwrap().token, discovery.token);
    drop(replacement);
    assert!(!path.exists());
}

#[test]
fn router_correlates_batch_errors_and_suppresses_notification_responses() {
    let handler = MockHandler::default();
    let router = Router::new(handler.clone());
    assert_eq!(router.handle_line("{").unwrap()["error"]["code"], -32700);
    assert_eq!(router.handle_line("[]").unwrap()["error"]["code"], -32600);

    let response = router
        .handle_line(
            r#"[
            {"jsonrpc":"2.0","id":"window","method":"window_list"},
            {"jsonrpc":"2.0","method":"window_list"},
            {"jsonrpc":"2.0","id":null,"method":"window_list"},
            {"jsonrpc":"2.0","id":7,"method":"no_such_method"},
            42
        ]"#,
        )
        .unwrap();
    let responses = response.as_array().unwrap();
    assert_eq!(responses.len(), 4);
    assert_eq!(responses[0]["id"], "window");
    assert_eq!(responses[1]["id"], Value::Null);
    assert!(responses[1]["result"].is_array());
    assert_eq!(responses[2]["id"], 7);
    assert_eq!(responses[2]["error"]["code"], -32601);
    assert_eq!(responses[3]["id"], Value::Null);
    assert_eq!(responses[3]["error"]["code"], -32600);
    assert_eq!(handler.0.lock().unwrap().len(), 3);
}
