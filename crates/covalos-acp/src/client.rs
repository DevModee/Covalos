//! Threaded newline-delimited JSON-RPC transport over an adapter's stdio.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::marker::PhantomData;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::protocol::{
    CancelParams, INITIALIZE, InitializeRequest, InitializeResponse, JsonRpc, NewSessionRequest,
    NewSessionResponse, Notification, PROTOCOL_VERSION, PermissionOutcome, PermissionRequest,
    PermissionResponse, PromptRequest, PromptResponse, REQUEST_PERMISSION, Request, RequestId,
    Response, RpcError, SESSION_CANCEL, SESSION_NEW, SESSION_PROMPT, SESSION_UPDATE,
    SessionUpdateParams,
};

const SHUTDOWN_GRACE: Duration = Duration::from_millis(100);

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Json(serde_json::Error),
    Rpc(RpcError),
    Protocol(String),
    Disconnected,
    Timeout,
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "ACP I/O failed: {error}"),
            Self::Json(error) => write!(formatter, "ACP JSON failed: {error}"),
            Self::Rpc(error) => {
                write!(formatter, "ACP RPC error {}: {}", error.code, error.message)
            }
            Self::Protocol(message) => write!(formatter, "ACP protocol error: {message}"),
            Self::Disconnected => formatter.write_str("ACP adapter disconnected"),
            Self::Timeout => formatter.write_str("timed out waiting for the ACP adapter"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub enum Event {
    Update(SessionUpdateParams),
    Permission(Request<PermissionRequest>),
    Notification(Notification<Option<Value>>),
    TransportError(Error),
}

type Reply = Result<Value, RpcError>;

/// An in-flight request. A timeout leaves it available for a later wait.
#[derive(Debug)]
pub struct Pending<R> {
    receiver: mpsc::Receiver<Reply>,
    response: PhantomData<R>,
}

impl<R: DeserializeOwned> Pending<R> {
    pub fn wait(&self, timeout: Duration) -> Result<R, Error> {
        let reply = self
            .receiver
            .recv_timeout(timeout)
            .map_err(|error| match error {
                mpsc::RecvTimeoutError::Timeout => Error::Timeout,
                mpsc::RecvTimeoutError::Disconnected => Error::Disconnected,
            })?;
        serde_json::from_value(reply.map_err(Error::Rpc)?).map_err(Error::Json)
    }
}

#[derive(Debug)]
struct InFlight {
    reply: mpsc::Sender<Reply>,
    session: Option<String>,
}

#[derive(Debug)]
struct State {
    writer: Option<mpsc::Sender<Vec<u8>>>,
    next_id: u64,
    pending: HashMap<RequestId, InFlight>,
    permissions: HashMap<RequestId, PermissionRequest>,
    cancelled_sessions: HashSet<String>,
}

impl State {
    fn send(&self, message: impl Serialize) -> Result<(), Error> {
        let writer = self.writer.as_ref().ok_or(Error::Disconnected)?;
        let mut frame = serde_json::to_vec(&message).map_err(Error::Json)?;
        frame.push(b'\n');
        writer.send(frame).map_err(|_| Error::Disconnected)
    }

    fn permission_response(&self, id: RequestId, outcome: PermissionOutcome) -> Result<(), Error> {
        self.send(Response::Success {
            jsonrpc: JsonRpc::V2,
            id,
            result: PermissionResponse { outcome },
        })
    }

    fn close(&mut self) {
        self.writer = None;
        self.pending.clear();
        self.permissions.clear();
    }
}

/// Owns the adapter process. Dropping it closes stdin and reaps the child,
/// killing it if it fails to exit during a short grace period.
pub struct Client {
    child: Child,
    state: Arc<Mutex<State>>,
}

impl Client {
    /// Start the adapter and return the connection and its event receiver.
    /// Stderr is inherited. Drain events while waiting for a prompt that may request permission.
    pub fn spawn(mut command: Command) -> io::Result<(Self, mpsc::Receiver<Event>)> {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let (writer, outgoing) = mpsc::channel::<Vec<u8>>();
        let state = Arc::new(Mutex::new(State {
            writer: Some(writer),
            next_id: 1,
            pending: HashMap::new(),
            permissions: HashMap::new(),
            cancelled_sessions: HashSet::new(),
        }));
        let mut client = Self { child, state };
        let mut stdin = client
            .child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("missing stdin pipe"))?;
        let stdout = client
            .child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("missing stdout pipe"))?;
        let (events, receiver) = mpsc::channel();

        let write_state = Arc::clone(&client.state);
        let write_events = events.clone();
        thread::Builder::new()
            .name("acp-writer".into())
            .spawn(move || {
                for frame in outgoing {
                    if let Err(error) = stdin.write_all(&frame) {
                        disconnect(&write_state, &write_events, Error::Io(error));
                        break;
                    }
                }
            })?;

        let read_state = Arc::clone(&client.state);
        thread::Builder::new()
            .name("acp-reader".into())
            .spawn(move || {
                let error = read_messages(BufReader::new(stdout), &read_state, &events)
                    .err()
                    .unwrap_or(Error::Disconnected);
                disconnect(&read_state, &events, error);
            })?;
        Ok((client, receiver))
    }

    pub fn initialize(
        &self,
        params: InitializeRequest,
        timeout: Duration,
    ) -> Result<InitializeResponse, Error> {
        if params.protocol_version != PROTOCOL_VERSION {
            return Err(Error::Protocol(format!(
                "unsupported client version {}",
                params.protocol_version
            )));
        }
        let response: InitializeResponse = self.request(INITIALIZE, params, None)?.wait(timeout)?;
        if response.protocol_version != PROTOCOL_VERSION {
            return Err(Error::Protocol(format!(
                "unsupported adapter version {}",
                response.protocol_version
            )));
        }
        Ok(response)
    }

    pub fn new_session(
        &self,
        params: NewSessionRequest,
    ) -> Result<Pending<NewSessionResponse>, Error> {
        if !params.cwd.is_absolute() {
            return Err(Error::Protocol(
                "session working directory must be absolute".into(),
            ));
        }
        self.request(SESSION_NEW, params, None)
    }

    pub fn prompt(&self, params: PromptRequest) -> Result<Pending<PromptResponse>, Error> {
        let session = params.session_id.clone();
        self.request(SESSION_PROMPT, params, Some(session))
    }

    fn request<R>(
        &self,
        method: &str,
        params: impl Serialize,
        session: Option<String>,
    ) -> Result<Pending<R>, Error> {
        let mut state = lock(&self.state);
        if let Some(session) = &session
            && state
                .pending
                .values()
                .any(|pending| pending.session.as_ref() == Some(session))
        {
            return Err(Error::Protocol(format!(
                "session {session} already has a pending prompt"
            )));
        }
        let id = RequestId::Unsigned(state.next_id);
        state.next_id = state
            .next_id
            .checked_add(1)
            .ok_or_else(|| Error::Protocol("request IDs exhausted".into()))?;
        state.send(Request::new(id.clone(), method, params))?;
        if let Some(session) = &session {
            state.cancelled_sessions.remove(session);
        }
        let (reply, receiver) = mpsc::channel();
        state.pending.insert(id, InFlight { reply, session });
        Ok(Pending {
            receiver,
            response: PhantomData,
        })
    }

    /// Stop the current turn and cancel its unanswered permission requests.
    /// Wait on the original prompt for the adapter's stop reason.
    pub fn cancel(&self, session_id: &str) -> Result<(), Error> {
        let mut state = lock(&self.state);
        state.send(Notification::new(
            SESSION_CANCEL,
            CancelParams {
                session_id: session_id.into(),
            },
        ))?;
        state.cancelled_sessions.insert(session_id.into());
        let pending: Vec<_> = state
            .permissions
            .iter()
            .filter(|(_, request)| request.session_id == session_id)
            .map(|(id, _)| id.clone())
            .collect();
        for id in pending {
            state.permission_response(id.clone(), PermissionOutcome::Cancelled)?;
            state.permissions.remove(&id);
        }
        Ok(())
    }

    pub fn respond_permission(
        &self,
        id: RequestId,
        outcome: PermissionOutcome,
    ) -> Result<(), Error> {
        let mut state = lock(&self.state);
        let request = state
            .permissions
            .get(&id)
            .ok_or_else(|| Error::Protocol("permission request is no longer pending".into()))?;
        if let PermissionOutcome::Selected { option_id } = &outcome
            && !request
                .options
                .iter()
                .any(|option| &option.option_id == option_id)
        {
            return Err(Error::Protocol(format!(
                "unknown permission option {option_id}"
            )));
        }
        state.permission_response(id.clone(), outcome)?;
        state.permissions.remove(&id);
        Ok(())
    }

    /// Cancel the turn, wait up to `timeout` for its prompt response, and stop the adapter.
    pub fn cancel_and_shutdown(
        self,
        session_id: &str,
        prompt: &Pending<PromptResponse>,
        timeout: Duration,
    ) -> Result<PromptResponse, Error> {
        self.cancel(session_id)?;
        let response = prompt.wait(timeout);
        self.shutdown().map_err(Error::Io)?;
        response
    }

    pub fn shutdown(mut self) -> io::Result<()> {
        self.stop()
    }

    fn stop(&mut self) -> io::Result<()> {
        lock(&self.state).close();
        let deadline = Instant::now() + SHUTDOWN_GRACE;
        while self.child.try_wait()?.is_none() {
            if Instant::now() >= deadline {
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    let _ = Command::new("taskkill.exe")
                        .creation_flags(0x0800_0000)
                        .args(["/PID", &self.child.id().to_string(), "/T", "/F"])
                        .output();
                }
                // A child can exit between try_wait and kill.
                if let Err(error) = self.child.kill()
                    && self.child.try_wait()?.is_none()
                {
                    return Err(error);
                }
                self.child.wait()?;
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn disconnect(state: &Mutex<State>, events: &mpsc::Sender<Event>, error: Error) {
    let mut state = lock(state);
    if state.writer.is_some() {
        state.close();
        let _ = events.send(Event::TransportError(error));
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Incoming {
    Request(Request<Option<Value>>),
    Notification(Notification<Option<Value>>),
    Response(Response<Value>),
}

fn read_messages(
    mut reader: impl BufRead,
    state: &Mutex<State>,
    events: &mpsc::Sender<Event>,
) -> Result<(), Error> {
    const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = (&mut reader)
            .take((MAX_LINE_BYTES + 1) as u64)
            .read_until(b'\n', &mut line)
            .map_err(Error::Io)?;
        if read == 0 {
            return Ok(());
        }
        if line.len() > MAX_LINE_BYTES {
            return Err(Error::Protocol(
                "ACP message exceeded 16 MiB frame limit".into(),
            ));
        }
        if line.iter().all(|byte| byte.is_ascii_whitespace()) {
            continue;
        }
        let message = serde_json::from_slice(&line).map_err(Error::Json)?;
        let mut state = lock(state);
        if state.writer.is_none() {
            return Ok(());
        }
        match message {
            Incoming::Response(response) => {
                let (id, reply) = match response {
                    Response::Success { id, result, .. } => (id, Ok(result)),
                    Response::Failure {
                        id: Some(id),
                        error,
                        ..
                    } => (id, Err(error)),
                    Response::Failure {
                        id: None, error, ..
                    } => return Err(Error::Rpc(error)),
                };
                if let Some(pending) = state.pending.remove(&id) {
                    let _ = pending.reply.send(reply);
                }
            }
            Incoming::Notification(notification) => {
                let event = if notification.method == SESSION_UPDATE {
                    let update = serde_json::from_value(notification.params.unwrap_or(Value::Null))
                        .map_err(Error::Json)?;
                    Event::Update(update)
                } else {
                    Event::Notification(notification)
                };
                let _ = events.send(event);
            }
            Incoming::Request(request) => handle_request(&mut state, events, request)?,
        }
    }
}

fn handle_request(
    state: &mut State,
    events: &mpsc::Sender<Event>,
    request: Request<Option<Value>>,
) -> Result<(), Error> {
    let error = if request.method == REQUEST_PERMISSION {
        match serde_json::from_value::<PermissionRequest>(request.params.unwrap_or(Value::Null)) {
            Ok(params) => {
                let id = request.id;
                if state.permissions.contains_key(&id) {
                    return Err(Error::Protocol("duplicate permission request ID".into()));
                }
                if !state.cancelled_sessions.contains(&params.session_id) {
                    let event = Event::Permission(Request::new(
                        id.clone(),
                        REQUEST_PERMISSION,
                        params.clone(),
                    ));
                    if events.send(event).is_ok() {
                        state.permissions.insert(id, params);
                        return Ok(());
                    }
                }
                return state.permission_response(id, PermissionOutcome::Cancelled);
            }
            Err(error) => RpcError {
                code: -32602,
                message: error.to_string(),
                data: None,
            },
        }
    } else {
        RpcError {
            code: -32601,
            message: format!("unsupported method: {}", request.method),
            data: None,
        }
    };
    state.send(Response::<Value>::Failure {
        jsonrpc: JsonRpc::V2,
        id: Some(request.id),
        error,
    })
}
