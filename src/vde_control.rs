//! VDE Control Plane integration: CLI (`covalos ctl`), stdio MCP bridge
//! (`covalos mcp`), and the in-process `--automation` IPC server wired into the
//! live `Editor` loop.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    time::Duration,
};

use covalos_ctl::{
    catalog::{Command, catalog},
    ipc::{IpcClient, IpcServer},
    mcp::McpServer,
    router::{ControlHandler, Router, RpcError},
};
use eframe::egui;
use serde_json::{Value, json};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

pub struct IncomingRequest {
    pub command: Command,
    pub reply: Sender<Result<Value, RpcError>>,
}

/// Live automation server owned by `Editor` when launched with `--automation`.
pub struct Host {
    // Drop `rx` before `_server` so any worker blocked in `ChannelBridge::handle`
    // wakes up immediately with `Disconnected` instead of timing out on shutdown.
    rx: Receiver<IncomingRequest>,
    _server: IpcServer,
    discovery_path: PathBuf,
}

impl Host {
    pub fn start(ctx: egui::Context) -> Result<Self, String> {
        let discovery_path = discovery_path().ok_or_else(|| {
            "Could not resolve COVALOS config directory for automation discovery".to_owned()
        })?;
        if let Some(parent) = discovery_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create automation config directory: {e}"))?;
        }
        // Clean up a stale discovery file if no live server answers on it.
        if discovery_path.exists() && IpcClient::connect(&discovery_path).is_err() {
            let _ = std::fs::remove_file(&discovery_path);
        }
        let (tx, rx) = mpsc::channel();
        let router = Router::new(ChannelBridge {
            tx: Mutex::new(tx),
            ctx,
        });
        let server = IpcServer::start(router, &discovery_path)
            .map_err(|e| format!("Could not start VDE automation IPC server: {e}"))?;
        Ok(Self {
            _server: server,
            rx,
            discovery_path,
        })
    }

    pub fn try_recv(&self) -> Option<IncomingRequest> {
        self.rx.try_recv().ok()
    }

    pub fn discovery_path(&self) -> &std::path::Path {
        &self.discovery_path
    }
}

struct ChannelBridge {
    tx: Mutex<Sender<IncomingRequest>>,
    ctx: egui::Context,
}

impl ControlHandler for ChannelBridge {
    fn handle(&self, command: Command) -> Result<Value, RpcError> {
        let (reply_tx, reply_rx) = mpsc::channel();
        let sent = self
            .tx
            .lock()
            .map_err(|_| RpcError::InternalError)?
            .send(IncomingRequest {
                command,
                reply: reply_tx,
            });
        if sent.is_err() {
            return Err(RpcError::CommandFailed {
                message: "COVALOS editor loop is no longer running".into(),
                data: None,
            });
        }
        self.ctx.request_repaint();
        reply_rx.recv_timeout(REQUEST_TIMEOUT).unwrap_or_else(|_| {
            Err(RpcError::CommandFailed {
                message: "Timed out waiting for COVALOS editor frame".into(),
                data: None,
            })
        })
    }
}

/// Forwards stdio MCP tool calls to the running COVALOS `--automation` instance.
struct IpcForwarder {
    discovery_path: PathBuf,
}

impl ControlHandler for IpcForwarder {
    fn handle(&self, command: Command) -> Result<Value, RpcError> {
        let method = command.method();
        let serialized = serde_json::to_value(&command).map_err(|_| RpcError::InternalError)?;
        let params = serialized
            .get("params")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let mut client =
            IpcClient::connect(&self.discovery_path).map_err(|e| RpcError::CommandFailed {
                message: format!(
                    "Could not connect to COVALOS automation server (launch with --automation): {e}"
                ),
                data: None,
            })?;
        client.call(method, params).map_err(|err| match err {
            covalos_ctl::ipc::ClientError::Rpc(obj) => RpcError::CommandFailed {
                message: obj.message,
                data: obj.data,
            },
            covalos_ctl::ipc::ClientError::Io(e) => RpcError::CommandFailed {
                message: e.to_string(),
                data: None,
            },
        })
    }
}

pub fn discovery_path() -> Option<PathBuf> {
    crate::paths::config_dir().map(|dir| dir.join("vde-control.json"))
}

/// Entrypoint for `covalos ctl <subcommand|method> [json-params]`.
pub fn ctl_main(args: &[String]) -> i32 {
    let Some(first) = args.first().map(String::as_str) else {
        eprintln!("Usage: covalos ctl <tools|socket|method> [json-params]");
        return 2;
    };
    match first {
        "tools" => match serde_json::to_string_pretty(catalog()) {
            Ok(out) => {
                println!("{out}");
                0
            }
            Err(error) => {
                eprintln!("covalos ctl: {error}");
                1
            }
        },
        "socket" => match discovery_path() {
            Some(path) => {
                println!("{}", path.display());
                0
            }
            None => {
                eprintln!("covalos ctl: could not determine config directory");
                1
            }
        },
        method => {
            let params: Value = match args.get(1) {
                Some(raw) => match serde_json::from_str(raw) {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("covalos ctl: invalid JSON params: {error}");
                        return 2;
                    }
                },
                None => json!({}),
            };
            let Some(path) = discovery_path() else {
                eprintln!("covalos ctl: could not determine config directory");
                return 1;
            };
            let mut client = match IpcClient::connect(&path) {
                Ok(client) => client,
                Err(error) => {
                    eprintln!(
                        "covalos ctl: could not connect to running COVALOS instance (start with --automation): {error}"
                    );
                    return 1;
                }
            };
            match client.call(method, params) {
                Ok(result) => {
                    if let Ok(text) = serde_json::to_string_pretty(&result) {
                        println!("{text}");
                    }
                    0
                }
                Err(error) => {
                    eprintln!("covalos ctl: {error}");
                    1
                }
            }
        }
    }
}

/// Entrypoint for `covalos mcp` (stdio MCP server backed by the running IDE).
pub fn mcp_main() -> i32 {
    let Some(path) = discovery_path() else {
        eprintln!("covalos mcp: could not determine config directory");
        return 1;
    };
    let router = Router::new(IpcForwarder {
        discovery_path: path,
    });
    let server = McpServer::new(router);
    if let Err(error) = server.serve_stdio() {
        eprintln!("covalos mcp: {error}");
        return 1;
    }
    0
}

/// Helper to create a shared callback suitable for background tasks needing repaint.
#[allow(dead_code)]
pub fn repaint_hook(ctx: &egui::Context) -> Arc<dyn Fn() + Send + Sync> {
    let ctx = ctx.clone();
    Arc::new(move || ctx.request_repaint())
}
