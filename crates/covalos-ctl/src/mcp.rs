//! MCP stdio adapter for a host-provided control-plane router.

use std::io::{self, BufRead, Write};

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::catalog::catalog;
use crate::router::{
    ErrorObject, Router, RpcError, decode_command, error_response, handle_request, read_frame,
    write_frame,
};

pub const PROTOCOL_VERSION: &str = "2025-11-25";
const FRAME_LIMIT: usize = 16 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InitializeParams {
    protocol_version: String,
    #[serde(rename = "capabilities")]
    _capabilities: Map<String, Value>,
    #[serde(rename = "clientInfo")]
    _client_info: ClientInfo,
}

#[derive(Deserialize)]
struct ClientInfo {
    #[serde(rename = "name")]
    _name: String,
    #[serde(rename = "version")]
    _version: String,
}

#[derive(Deserialize)]
struct ToolCall {
    name: String,
    arguments: Option<Map<String, Value>>,
}

#[derive(Deserialize)]
struct ListParams {
    cursor: Option<String>,
}

#[derive(PartialEq, Eq)]
enum Session {
    New,
    Initializing,
    Ready,
}

pub struct McpServer {
    router: Router,
}

impl McpServer {
    pub fn new(router: Router) -> Self {
        Self { router }
    }

    /// Serve MCP requests on this process's standard input and output until EOF.
    pub fn serve_stdio(&self) -> io::Result<()> {
        self.serve(io::stdin().lock(), io::stdout().lock())
    }

    /// Serve one MCP session using newline-delimited input and output streams.
    pub fn serve(&self, mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
        let mut session = Session::New;
        let mut frame = Vec::new();
        while read_frame(&mut input, &mut frame, FRAME_LIMIT)? {
            let response = match serde_json::from_slice(&frame) {
                Ok(request) => handle_request(request, |method, params, notification| {
                    self.handle(&mut session, method, params, notification)
                }),
                Err(_) => Some(error_response(Value::Null, RpcError::ParseError)),
            };
            if let Some(response) = response {
                write_frame(&mut output, &response)?;
            }
        }
        Ok(())
    }

    fn handle(
        &self,
        session: &mut Session,
        method: &str,
        params: Option<Value>,
        notification: bool,
    ) -> Result<Value, RpcError> {
        if notification {
            if method == "notifications/initialized" && *session == Session::Initializing {
                *session = Session::Ready;
            }
            return Ok(Value::Null);
        }
        match method {
            "ping" => Ok(json!({})),
            "initialize" if *session == Session::New => {
                let initialize: InitializeParams = named_params(params)?;
                let version = match initialize.protocol_version.as_str() {
                    "2025-06-18" => "2025-06-18",
                    _ => PROTOCOL_VERSION,
                };
                *session = Session::Initializing;
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {"name": "covalos-ctl", "version": env!("CARGO_PKG_VERSION")}
                }))
            }
            "initialize" => Err(RpcError::InvalidRequest),
            _ if *session != Session::Ready => Err(RpcError::ServerNotInitialized),
            "tools/list" => {
                let params: ListParams = named_params(params)?;
                if params.cursor.is_some() {
                    return Err(RpcError::InvalidParams("Unknown tools cursor".into()));
                }
                Ok(json!({"tools": catalog()}))
            }
            "tools/call" => self.call_tool(named_params(params)?),
            _ => Err(RpcError::MethodNotFound),
        }
    }

    fn call_tool(&self, call: ToolCall) -> Result<Value, RpcError> {
        let command = decode_command(&call.name, call.arguments.map(Value::Object));
        if matches!(command, Err(RpcError::MethodNotFound)) {
            return Err(RpcError::InvalidParams(format!(
                "Unknown tool: {}",
                call.name
            )));
        }
        let result = command.and_then(|command| self.router.dispatch(command));
        let (text, is_error) = match result {
            Ok(value) => (value.to_string(), false),
            Err(error @ (RpcError::CommandFailed { .. } | RpcError::InvalidParams(_))) => {
                (json!(ErrorObject::from(error)).to_string(), true)
            }
            Err(error) => return Err(error),
        };
        Ok(json!({"content": [{"type": "text", "text": text}], "isError": is_error}))
    }
}

fn named_params<T: serde::de::DeserializeOwned>(params: Option<Value>) -> Result<T, RpcError> {
    let params = params.unwrap_or_else(|| json!({}));
    if !params.is_object() {
        return Err(RpcError::InvalidParams("Expected named parameters".into()));
    }
    serde_json::from_value(params).map_err(|error| RpcError::InvalidParams(error.to_string()))
}
