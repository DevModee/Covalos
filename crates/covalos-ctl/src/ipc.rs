//! Authenticated, newline-delimited JSON-RPC over IPv4 loopback TCP.
//!
//! The discovery file contains a JSON object with `port` and `token` fields.
//! Create it in a user-private directory, especially on Windows where the file
//! inherits its parent directory's permissions. On Unix the file also uses mode 0600.
//! Clients send the 64-character hex token as the first line and wait for `ok`
//! before sending JSON-RPC requests. A failed handshake returns `denied` or closes
//! the connection. JSON-RPC input frames are limited to 16 MiB including the newline.

use std::fs::{self, OpenOptions};
use std::hint::black_box;
use std::io::{self, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddrV4, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::router::{ErrorObject, Router, read_frame, write_frame};

const TOKEN_LENGTH: usize = 64;
const FRAME_LIMIT: usize = 16 * 1024 * 1024;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const ACCEPT_INTERVAL: Duration = Duration::from_millis(20);
const READ_INTERVAL: Duration = Duration::from_millis(100);
const MAX_CONNECTIONS: usize = 64;

/// Connection information read from a discovery file. The token is a credential.
#[derive(Deserialize, Serialize)]
pub struct Discovery {
    pub port: u16,
    pub token: String,
}

impl Discovery {
    pub fn read(path: impl AsRef<Path>) -> io::Result<Self> {
        let discovery: Self = serde_json::from_slice(&fs::read(path)?)?;
        if discovery.port == 0 || !valid_token_format(&discovery.token) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid IPC discovery file",
            ));
        }
        Ok(discovery)
    }
}

struct DiscoveryFile(PathBuf);

impl Drop for DiscoveryFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Owns the listener, active sockets, and discovery file.
///
/// Shut down explicitly to receive listener errors. Dropping the handle also
/// shuts down. Both wait for any handler invocations already in progress.
#[must_use = "dropping the handle shuts down the IPC server"]
pub struct IpcServer {
    stop: Sender<()>,
    worker: Option<JoinHandle<io::Result<()>>>,
}

impl IpcServer {
    /// Binds to an ephemeral loopback port and creates a new discovery file.
    /// An existing discovery file is left intact and reported as an error.
    pub fn start(router: Router, discovery_path: impl AsRef<Path>) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let discovery = Discovery {
            port: listener.local_addr()?.port(),
            token: new_token()?,
        };
        let path = std::path::absolute(discovery_path)?;
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&path)?;
        let discovery_file = DiscoveryFile(path);
        let publication = serde_json::to_writer(&mut file, &discovery)
            .map_err(io::Error::from)
            .and_then(|()| file.write_all(b"\n"));
        drop(file);
        publication?;

        let (stop, stopped) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("covalos-ctl-ipc".into())
            .spawn(move || {
                let _discovery_file = discovery_file;
                accept_connections(listener, router, discovery.token, &stopped)
            })?;
        Ok(Self {
            stop,
            worker: Some(worker),
        })
    }

    pub fn shutdown(mut self) -> io::Result<()> {
        self.stop_and_join()
    }

    fn stop_and_join(&mut self) -> io::Result<()> {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| io::Error::other("IPC listener thread panicked"))??;
        }
        Ok(())
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        let _ = self.stop_and_join();
    }
}

fn accept_connections(
    listener: TcpListener,
    router: Router,
    token: String,
    stopped: &Receiver<()>,
) -> io::Result<()> {
    let stopping = Arc::new(AtomicBool::new(false));
    let mut connections: Vec<(TcpStream, JoinHandle<()>)> = Vec::new();
    let result = loop {
        if stopped.try_recv() != Err(TryRecvError::Empty) {
            break Ok(());
        }
        let mut index = 0;
        while index < connections.len() {
            if connections[index].1.is_finished() {
                let (_, worker) = connections.swap_remove(index);
                let _ = worker.join();
            } else {
                index += 1;
            }
        }
        match listener.accept() {
            Ok((stream, _)) if connections.len() < MAX_CONNECTIONS => {
                let socket = match stream.try_clone() {
                    Ok(socket) => socket,
                    Err(_) => continue,
                };
                let router = router.clone();
                let token = token.clone();
                let stopping = Arc::clone(&stopping);
                if let Ok(worker) = thread::Builder::new()
                    .name("covalos-ctl-client".into())
                    .spawn(move || {
                        let _ = serve_client(stream, &router, &token, &stopping);
                    })
                {
                    connections.push((socket, worker));
                }
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if stopped.recv_timeout(ACCEPT_INTERVAL) != Err(mpsc::RecvTimeoutError::Timeout) {
                    break Ok(());
                }
            }
            Err(error) => break Err(error),
        }
    };

    drop(listener);
    stopping.store(true, Ordering::Relaxed);
    for (socket, _) in &connections {
        let _ = socket.shutdown(Shutdown::Both);
    }
    for (_, worker) in connections {
        let _ = worker.join();
    }
    result
}

struct Connection<'a> {
    stream: TcpStream,
    stopping: &'a AtomicBool,
    auth_deadline: Option<Instant>,
}

impl Read for Connection<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.stopping.load(Ordering::Relaxed) {
                return Ok(0);
            }
            if self
                .auth_deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
            {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "IPC authentication timed out",
                ));
            }
            match self.stream.read(buffer) {
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) => {}
                result => return result,
            }
        }
    }
}

fn serve_client(
    stream: TcpStream,
    router: &Router,
    token: &str,
    stopping: &AtomicBool,
) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    // Windows might leave a pending read blocked after shutdown on a cloned socket.
    stream.set_read_timeout(Some(READ_INTERVAL))?;
    stream.set_write_timeout(Some(HANDSHAKE_TIMEOUT))?;
    let mut reader = BufReader::new(Connection {
        stream,
        stopping,
        auth_deadline: Some(Instant::now() + HANDSHAKE_TIMEOUT),
    });
    let mut frame = Vec::new();
    if !read_frame(&mut reader, &mut frame, TOKEN_LENGTH + 2)? {
        return Ok(());
    }
    if !token_matches(token.as_bytes(), &frame) {
        return reader.get_mut().stream.write_all(b"denied\n");
    }
    reader.get_mut().stream.write_all(b"ok\n")?;
    reader.get_mut().auth_deadline = None;
    while !stopping.load(Ordering::Relaxed) && read_frame(&mut reader, &mut frame, FRAME_LIMIT)? {
        if let Some(response) = router.handle_line(&frame) {
            write_frame(&mut reader.get_mut().stream, &response)?;
        }
    }
    Ok(())
}

fn new_token() -> io::Result<String> {
    let mut bytes = [0; TOKEN_LENGTH / 2];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    let hex = b"0123456789abcdef";
    let mut token = String::with_capacity(TOKEN_LENGTH);
    for byte in bytes {
        token.push(char::from(hex[usize::from(byte >> 4)]));
        token.push(char::from(hex[usize::from(byte & 0x0f)]));
    }
    Ok(token)
}

fn valid_token_format(token: &str) -> bool {
    token.len() == TOKEN_LENGTH && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn token_matches(expected: &[u8], received: &[u8]) -> bool {
    if received.len() != TOKEN_LENGTH {
        return false;
    }
    // Length is public. Accumulate all differences before deciding, and inhibit
    // compiler transformations that could stop at the first mismatching byte.
    let mut difference = 0;
    for (&expected, &received) in expected.iter().zip(received) {
        difference = black_box(difference | (expected ^ received));
    }
    difference == 0
}

#[derive(Debug)]
pub enum ClientError {
    Io(io::Error),
    Rpc(ErrorObject),
}

impl From<io::Error> for ClientError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::Rpc(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for ClientError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Rpc(error) => Some(error),
        }
    }
}

/// A synchronous client with one request in flight per authenticated connection.
pub struct IpcClient {
    reader: BufReader<TcpStream>,
    next_id: u64,
}

impl IpcClient {
    pub fn connect(discovery_path: impl AsRef<Path>) -> io::Result<Self> {
        let discovery = Discovery::read(discovery_path)?;
        Self::connect_with_token(discovery.port, &discovery.token)
    }

    pub fn connect_with_token(port: u16, token: &str) -> io::Result<Self> {
        if !valid_token_format(token) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected a 64-digit hex token",
            ));
        }
        let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
        let mut stream = TcpStream::connect_timeout(&address.into(), HANDSHAKE_TIMEOUT)?;
        stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT))?;
        stream.set_write_timeout(Some(HANDSHAKE_TIMEOUT))?;
        stream.write_all(token.as_bytes())?;
        stream.write_all(b"\n")?;
        let mut reader = BufReader::new(stream);
        let mut frame = Vec::new();
        if !read_frame(&mut reader, &mut frame, 8)? || frame != b"ok" {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "IPC authentication denied",
            ));
        }
        reader.get_ref().set_read_timeout(None)?;
        Ok(Self { reader, next_id: 1 })
    }

    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, ClientError> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        let request = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let result = self.exchange(&request, id);
        if matches!(result, Err(ClientError::Io(_))) {
            let _ = self.reader.get_ref().shutdown(Shutdown::Both);
        }
        result
    }

    fn exchange(&mut self, request: &Value, id: u64) -> Result<Value, ClientError> {
        write_frame(self.reader.get_mut(), request)?;
        let mut frame = Vec::new();
        if !read_frame(&mut self.reader, &mut frame, FRAME_LIMIT)? {
            return Err(
                io::Error::new(io::ErrorKind::UnexpectedEof, "IPC server disconnected").into(),
            );
        }
        let mut response: Value = serde_json::from_slice(&frame).map_err(io::Error::from)?;
        if response["jsonrpc"] == "2.0"
            && response["id"].as_u64() == Some(id)
            && let Some(object) = response.as_object_mut()
        {
            match (object.remove("result"), object.remove("error")) {
                (Some(result), None) => return Ok(result),
                (None, Some(error)) => {
                    return Err(ClientError::Rpc(
                        serde_json::from_value(error).map_err(io::Error::from)?,
                    ));
                }
                _ => {}
            }
        }
        Err(io::Error::new(io::ErrorKind::InvalidData, "Invalid JSON-RPC response").into())
    }
}
