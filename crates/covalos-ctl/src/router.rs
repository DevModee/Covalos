//! JSON-RPC 2.0 request parsing, dispatch, and response correlation.

use std::io::{self, BufRead, Read, Write};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::catalog::{Command, catalog};

/// A typed error returned by the router or a control-plane handler.
#[derive(Debug, Clone, PartialEq)]
pub enum RpcError {
    ParseError,
    InvalidRequest,
    MethodNotFound,
    InvalidParams(String),
    InternalError,
    CommandFailed {
        message: String,
        data: Option<Value>,
    },
    ServerNotInitialized,
}

/// The JSON-RPC error object sent to clients.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorObject {
    pub code: i64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl std::fmt::Display for ErrorObject {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} ({})", self.message, self.code)
    }
}

impl std::error::Error for ErrorObject {}

impl From<RpcError> for ErrorObject {
    fn from(error: RpcError) -> Self {
        let (code, message, data) = match error {
            RpcError::ParseError => (-32700, "Parse error".into(), None),
            RpcError::InvalidRequest => (-32600, "Invalid Request".into(), None),
            RpcError::MethodNotFound => (-32601, "Method not found".into(), None),
            RpcError::InvalidParams(detail) => {
                (-32602, "Invalid params".into(), Some(json!(detail)))
            }
            RpcError::InternalError => (-32603, "Internal error".into(), None),
            RpcError::CommandFailed { message, data } => (-32000, message, data),
            RpcError::ServerNotInitialized => (-32002, "Server not initialized".into(), None),
        };
        Self {
            code,
            message,
            data,
        }
    }
}

/// Implements VDE operations. IPC connections can invoke the handler concurrently.
pub trait ControlHandler: Send + Sync + 'static {
    fn handle(&self, command: Command) -> Result<Value, RpcError>;
}

#[derive(Clone)]
pub struct Router {
    handler: Arc<dyn ControlHandler>,
}

impl Router {
    pub fn new(handler: impl ControlHandler) -> Self {
        Self {
            handler: Arc::new(handler),
        }
    }

    pub fn dispatch(&self, command: Command) -> Result<Value, RpcError> {
        self.handler.handle(command)
    }

    /// Handles one JSON frame, including a batch, and returns no response for notifications.
    pub fn handle_line(&self, line: impl AsRef<[u8]>) -> Option<Value> {
        let call = |method: &str, params, _| self.dispatch(decode_command(method, params)?);
        match serde_json::from_slice(line.as_ref()) {
            Ok(Value::Array(batch)) if !batch.is_empty() => {
                let responses: Vec<_> = batch
                    .into_iter()
                    .filter_map(|request| handle_request(request, call))
                    .collect();
                (!responses.is_empty()).then_some(Value::Array(responses))
            }
            Ok(request) => handle_request(request, call),
            Err(_) => Some(error_response(Value::Null, RpcError::ParseError)),
        }
    }
}

pub(crate) fn decode_command(method: &str, params: Option<Value>) -> Result<Command, RpcError> {
    if !catalog().iter().any(|tool| tool.name == method) {
        return Err(RpcError::MethodNotFound);
    }
    let params = params.unwrap_or_else(|| json!({}));
    if !params.is_object() {
        return Err(RpcError::InvalidParams("Expected named parameters".into()));
    }
    serde_json::from_value(json!({"method": method, "params": params}))
        .map_err(|error| RpcError::InvalidParams(error.to_string()))
}

pub(crate) fn handle_request(
    request: Value,
    call: impl FnOnce(&str, Option<Value>, bool) -> Result<Value, RpcError>,
) -> Option<Value> {
    let Value::Object(mut request) = request else {
        return Some(error_response(Value::Null, RpcError::InvalidRequest));
    };
    let id = request.remove("id");
    let method = request.get("method").and_then(Value::as_str);
    let valid_id = id
        .as_ref()
        .is_none_or(|id| id.is_null() || id.is_string() || id.is_number());
    let Some(method) = method
        .filter(|_| request.get("jsonrpc").and_then(Value::as_str) == Some("2.0") && valid_id)
    else {
        return Some(error_response(Value::Null, RpcError::InvalidRequest));
    };
    let params = request
        .get("params")
        .cloned()
        .filter(|value| !value.is_null());
    let result = if params
        .as_ref()
        .is_none_or(|params| params.is_object() || params.is_array())
    {
        call(method, params, id.is_none())
    } else {
        Err(RpcError::InvalidParams(
            "Expected an object or array".into(),
        ))
    };
    id.map(|id| match result {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err(error) => error_response(id, error),
    })
}

pub(crate) fn error_response(id: Value, error: RpcError) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": ErrorObject::from(error)})
}

pub(crate) fn read_frame(
    reader: &mut impl BufRead,
    frame: &mut Vec<u8>,
    limit: usize,
) -> io::Result<bool> {
    frame.clear();
    let count = reader.take(limit as u64 + 1).read_until(b'\n', frame)?;
    if count == 0 {
        return Ok(false);
    }
    if count > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Frame exceeds size limit",
        ));
    }
    if frame.pop() != Some(b'\n') {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "Incomplete frame",
        ));
    }
    if frame.last() == Some(&b'\r') {
        frame.pop();
    }
    Ok(true)
}

pub(crate) fn write_frame(writer: &mut impl Write, value: &Value) -> io::Result<()> {
    serde_json::to_writer(&mut *writer, value)?;
    writer.write_all(b"\n")?;
    writer.flush()
}
