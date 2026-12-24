//! The project's terminal: one local shell in a hidden pseudo console. The page
//! only opens, types, resizes and closes; it never chooses the program or folder.
//!
//! `id` grows with every opening inside an `epoch`. Commands run in parallel, so
//! that order is what stops a late opening from reviving a closed terminal.

use crate::{App, store::Response};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
use tauri::{State, ipc::Channel};

#[derive(Clone, Debug, Serialize)]
pub struct Output {
    pub data: String,
    pub exit: bool,
}

/// Epoch and id.
type Key = (u32, u32);
type Writer = Arc<Mutex<Box<dyn Write + Send>>>;

#[derive(Default)]
struct Slot {
    session: Option<Session>,
    /// Newest terminal opened or closed so far.
    last: Option<Key>,
}

/// The writer goes before the console: closing its pipe first releases a console
/// that is still waiting for an answer from the page.
struct Session {
    key: Key,
    live: Arc<AtomicBool>,
    group: Arc<Group>,
    writer: Writer,
    master: Box<dyn MasterPty + Send>,
}

impl Session {
    /// Closed on purpose: the page hears nothing else from it.
    fn end(self) {
        self.live.store(false, Ordering::Release);
        self.finish();
    }
    /// Processes die now. Closing the console can wait for its last output, so it
    /// happens apart while the reader keeps draining.
    fn finish(self) {
        self.group.kill();
        let _ = thread::Builder::new().name("terminal-close".into()).spawn(move || drop(self));
    }
}

#[derive(Default)]
pub struct Terminal(Arc<Mutex<Slot>>);

impl Drop for Terminal {
    fn drop(&mut self) {
        self.leave(0);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Terminal {
    /// Closes the terminal of any other epoch; 0 closes whichever is open. Call it
    /// after the new epoch is in place and without holding the project's lock.
    pub fn leave(&self, epoch: u32) {
        let old = lock(&self.0).session.take_if(|s| epoch == 0 || s.key.0 != epoch);
        if let Some(old) = old {
            old.end();
        }
    }

    /// `root` is asked under the lock: if the project changes meanwhile, either it
    /// refuses or the `leave` that follows finds this session.
    fn open(
        &self,
        key: Key,
        size: PtySize,
        root: impl FnOnce() -> Response<PathBuf>,
        send: impl Fn(Output) + Send + 'static,
    ) -> Response<()> {
        let mut slot = lock(&self.0);
        if slot.last.is_some_and(|last| key <= last) {
            return Err("stale".into());
        }
        let root = root()?;
        slot.last = Some(key);
        if let Some(old) = slot.session.take() {
            old.end();
        }
        slot.session = Some(self.start(key, size, &root, send)?);
        Ok(())
    }

    fn start(
        &self,
        key: Key,
        size: PtySize,
        root: &Path,
        send: impl Fn(Output) + Send + 'static,
    ) -> Response<Session> {
        let group = Arc::new(Group::new().map_err(failed)?);
        let pair = native_pty_system().openpty(size).map_err(failed)?;
        let reader = pair.master.try_clone_reader().map_err(failed)?;
        let writer = pair.master.take_writer().map_err(failed)?;
        let session = Session {
            key,
            live: Arc::new(AtomicBool::new(true)),
            group,
            writer: Arc::new(Mutex::new(writer)),
            master: pair.master,
        };
        let slave = pair.slave;
        let launch = || -> Response<()> {
            // Reading starts before the shell, so closing never waits on a full pipe.
            let (live, group) = (session.live.clone(), session.group.clone());
            thread::Builder::new()
                .name("terminal-read".into())
                .spawn(move || pump(reader, &live, &group, send))
                .map_err(failed)?;
            allow_interrupt();
            let mut child = slave.spawn_command(shell(root)).map_err(failed)?;
            if let Err(error) = session.group.add(&*child) {
                let _ = child.kill();
                return Err(failed(error));
            }
            let slot = self.0.clone();
            thread::Builder::new()
                .name("terminal-wait".into())
                .spawn(move || {
                    let _ = child.wait();
                    let ended = lock(&slot).session.take_if(|s| s.key == key);
                    if let Some(ended) = ended {
                        ended.finish();
                    }
                })
                .map_err(failed)?;
            Ok(())
        };
        let launched = launch();
        // It shares the console, which must be free to close.
        drop(slave);
        match launched {
            Ok(()) => Ok(session),
            Err(error) => {
                session.end();
                Err(error)
            }
        }
    }

    fn write(&self, key: Key, data: &str) -> Response<()> {
        // Typing can wait for the console; it must not hold the lock that closes it.
        let writer = {
            let slot = lock(&self.0);
            slot.session.as_ref().filter(|s| s.key == key).ok_or("stale")?.writer.clone()
        };
        let mut writer = lock(&writer);
        writer
            .write_all(data.as_bytes())
            .and_then(|()| writer.flush())
            .map_err(|_| "La terminal ya se cerró.".into())
    }

    fn resize(&self, key: Key, size: PtySize) -> Response<()> {
        let slot = lock(&self.0);
        let session = slot.session.as_ref().filter(|s| s.key == key).ok_or("stale")?;
        session.master.resize(size).map_err(|_| "No se pudo ajustar la terminal.".into())
    }

    fn close(&self, key: Key) {
        let old = {
            let mut slot = lock(&self.0);
            slot.last = slot.last.max(Some(key));
            slot.session.take_if(|s| s.key == key)
        };
        if let Some(old) = old {
            old.end();
        }
    }
}

fn failed(error: impl std::fmt::Display) -> String {
    format!("No se pudo abrir la terminal: {error}")
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize { cols: cols.clamp(2, 1000), rows: rows.clamp(1, 1000), pixel_width: 0, pixel_height: 0 }
}

fn shell(root: &Path) -> CommandBuilder {
    #[cfg(windows)]
    let mut command = {
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let mut command =
            CommandBuilder::new(Path::new(&windows).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"));
        command.args(["-NoLogo", "-NoProfile"]);
        command
    };
    #[cfg(not(windows))]
    let mut command = CommandBuilder::new("/bin/sh");
    command.cwd(root);
    command.env("TERM", "xterm-256color");
    command.env("COLORTERM", "truecolor");
    command
}

/// Reads until the console closes, even when nobody listens any more.
fn pump(mut reader: impl Read, live: &AtomicBool, group: &Group, send: impl Fn(Output)) {
    let mut pending = Vec::new();
    let mut buffer = [0_u8; 16 * 1024];
    loop {
        let n = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        if !live.load(Ordering::Acquire) {
            continue;
        }
        let data = decode(&mut pending, &buffer[..n]);
        if !data.is_empty() {
            send(Output { data, exit: false });
        }
    }
    // Without a console the shell is unreachable; do not leave it behind.
    group.kill();
    if live.load(Ordering::Acquire) {
        send(Output { data: String::from_utf8_lossy(&pending).into_owned(), exit: true });
    }
}

/// Text ready to show. A character cut by the end of a read waits in `pending`.
fn decode(pending: &mut Vec<u8>, bytes: &[u8]) -> String {
    pending.extend_from_slice(bytes);
    let mut text = String::new();
    let mut used = 0;
    for chunk in pending.utf8_chunks() {
        text.push_str(chunk.valid());
        used += chunk.valid().len();
        let invalid = chunk.invalid();
        if invalid.is_empty() {
            continue;
        }
        let end = used + invalid.len() == pending.len();
        if end && std::str::from_utf8(invalid).is_err_and(|e| e.error_len().is_none()) {
            break;
        }
        text.push(char::REPLACEMENT_CHARACTER);
        used += invalid.len();
    }
    pending.drain(..used);
    text
}

/// "Ignore Ctrl+C" is inherited from whoever launched the app; the shell must not get it.
fn allow_interrupt() {
    #[cfg(windows)]
    // SAFETY: a null handler with 0 only restores normal Ctrl+C processing.
    unsafe {
        win::SetConsoleCtrlHandler(std::ptr::null(), 0);
    }
}

/// The shell and everything it starts. Windows also ends it if the app crashes,
/// because the only handle to the job closes with the process.
#[cfg(windows)]
pub struct Group(std::os::windows::io::OwnedHandle);

#[cfg(windows)]
impl Group {
    pub fn new() -> std::io::Result<Self> {
        use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
        // SAFETY: creates an unnamed, non-inheritable job; the handle is checked before it is owned.
        let job = unsafe {
            let job = win::CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            OwnedHandle::from_raw_handle(job)
        };
        let limits = win::ExtendedLimits { flags: win::KILL_ON_JOB_CLOSE, ..Default::default() };
        // SAFETY: `limits` has the layout of JOBOBJECT_EXTENDED_LIMIT_INFORMATION and outlives the call.
        let set = unsafe {
            win::SetInformationJobObject(
                job.as_raw_handle(),
                win::EXTENDED_LIMIT_INFORMATION,
                (&raw const limits).cast(),
                size_of::<win::ExtendedLimits>() as u32,
            )
        };
        if set == 0 { Err(std::io::Error::last_os_error()) } else { Ok(Self(job)) }
    }
    pub fn add(&self, child: &dyn Child) -> std::io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        let process = child.as_raw_handle().ok_or(std::io::ErrorKind::NotFound)?;
        // SAFETY: both handles stay open for the call.
        if unsafe { win::AssignProcessToJobObject(self.0.as_raw_handle(), process) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
    pub fn kill(&self) {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: the job handle is owned by self.
        unsafe {
            win::TerminateJobObject(self.0.as_raw_handle(), 1);
        }
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    pub const KILL_ON_JOB_CLOSE: u32 = 0x2000;
    pub const EXTENDED_LIMIT_INFORMATION: i32 = 9;

    /// JOBOBJECT_EXTENDED_LIMIT_INFORMATION, flattened.
    #[repr(C)]
    #[derive(Default)]
    pub struct ExtendedLimits {
        pub times: [i64; 2],
        pub flags: u32,
        pub working_set: [usize; 2],
        pub active_processes: u32,
        pub affinity: usize,
        pub priority_and_scheduling: [u32; 2],
        pub io: [u64; 6],
        pub memory: [usize; 4],
    }
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(size_of::<ExtendedLimits>() == 144);

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> *mut c_void;
        pub fn SetInformationJobObject(job: *mut c_void, class: i32, info: *const c_void, len: u32) -> i32;
        pub fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        pub fn TerminateJobObject(job: *mut c_void, code: u32) -> i32;
        pub fn SetConsoleCtrlHandler(handler: *const c_void, add: i32) -> i32;
    }
}

/// Elsewhere the shell leads its own session; closing the console hangs up the rest.
#[cfg(not(windows))]
#[derive(Default)]
pub struct Group(std::sync::OnceLock<u32>);

#[cfg(not(windows))]
impl Group {
    pub fn new() -> std::io::Result<Self> {
        Ok(Self::default())
    }
    pub fn add(&self, child: &dyn Child) -> std::io::Result<()> {
        let _ = self.0.set(child.process_id().ok_or(std::io::ErrorKind::NotFound)?);
        Ok(())
    }
    pub fn kill(&self) {
        if let Some(pid) = self.0.get() {
            let _ = std::process::Command::new("kill").args(["-KILL", "--", &format!("-{pid}")]).output();
        }
    }
}

#[tauri::command(async)]
pub fn terminal_open(
    app: State<'_, App>,
    epoch: u32,
    id: u32,
    cols: u16,
    rows: u16,
    channel: Channel<Output>,
) -> Response<()> {
    app.terminal.open(
        (epoch, id),
        size(cols, rows),
        || Ok(app.at(epoch)?.1),
        move |output| {
            let _ = channel.send(output);
        },
    )
}

#[tauri::command(async)]
pub fn terminal_write(app: State<'_, App>, epoch: u32, id: u32, data: String) -> Response<()> {
    app.at(epoch)?;
    app.terminal.write((epoch, id), &data)
}

#[tauri::command(async)]
pub fn terminal_resize(app: State<'_, App>, epoch: u32, id: u32, cols: u16, rows: u16) -> Response<()> {
    app.at(epoch)?;
    app.terminal.resize((epoch, id), size(cols, rows))
}

#[tauri::command(async)]
pub fn terminal_close(app: State<'_, App>, epoch: u32, id: u32) -> Response<()> {
    app.at(epoch)?;
    app.terminal.close((epoch, id));
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::{
        sync::mpsc::{Receiver, channel},
        time::{Duration, Instant},
    };

    const LIMIT: Duration = Duration::from_secs(20);

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < LIMIT, "{what}");
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn running(pid: &str) -> bool {
        let mut command = std::process::Command::new("tasklist.exe");
        covalos_engine::process::own_group(&mut command);
        let out = command.args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
    }

    /// Stands in for xterm: gathers output and answers where the cursor is.
    struct Page<'a> {
        terminal: &'a Terminal,
        key: Key,
        rx: Receiver<Output>,
        seen: String,
        exit: bool,
    }
    impl<'a> Page<'a> {
        fn open(terminal: &'a Terminal, key: Key, root: &Path) -> Self {
            let (tx, rx) = channel();
            let send = move |output| {
                let _ = tx.send(output);
            };
            terminal.open(key, size(120, 30), || Ok(root.to_owned()), send).unwrap();
            Self { terminal, key, rx, seen: String::new(), exit: false }
        }
        fn wait<T>(&mut self, found: impl Fn(&Self) -> Option<T>) -> T {
            let start = Instant::now();
            loop {
                if let Some(value) = found(self) {
                    return value;
                }
                assert!(start.elapsed() < LIMIT, "sin respuesta: {:?}", self.seen);
                if let Ok(output) = self.rx.recv_timeout(Duration::from_millis(100)) {
                    if output.data.contains("\x1b[6n") {
                        self.terminal.write(self.key, "\x1b[1;1R").unwrap();
                    }
                    self.seen.push_str(&output.data);
                    self.exit |= output.exit;
                }
            }
        }
        /// Starts a long program from the shell and returns its PID.
        fn program(&mut self) -> String {
            let line = "$p = Start-Process ping.exe '-n 120 127.0.0.1' -NoNewWindow -PassThru; 'pid=' + $p.Id + ';'\r";
            self.terminal.write(self.key, line).unwrap();
            self.wait(|page| {
                page.seen.split("pid=").skip(1).find_map(|rest| {
                    let (pid, _) = rest.split_once(';')?;
                    (!pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit())).then(|| pid.to_owned())
                })
            })
        }
    }

    #[test]
    fn terminal_text_survives_any_cut() {
        let text = "\x1b[32mñandú 🦤\x1b[0m\r\n";
        for step in 1..=text.len() {
            let mut pending = Vec::new();
            let joined: String = text.as_bytes().chunks(step).map(|b| decode(&mut pending, b)).collect();
            assert_eq!((joined.as_str(), pending.len()), (text, 0));
        }
        let mut pending = Vec::new();
        assert_eq!(decode(&mut pending, b"a\xffb\xf0\x9f"), "a\u{fffd}b");
        assert_eq!(decode(&mut pending, b"c"), "\u{fffd}c");
        assert!(pending.is_empty());
    }

    #[test]
    fn terminal_refuses_late_and_foreign_calls() {
        let terminal = Terminal::default();
        terminal.close((3, 2));
        for key in [(3, 1), (3, 2), (2, 9)] {
            let opened = terminal.open(key, size(80, 24), || panic!("no debe abrir"), |_| {});
            assert_eq!(opened.unwrap_err(), "stale");
        }
        let refused = terminal.open((3, 3), size(80, 24), || Err("stale".into()), |_| {});
        assert_eq!(refused.unwrap_err(), "stale");
        assert!(lock(&terminal.0).session.is_none());
        assert_eq!(terminal.write((3, 3), "x").unwrap_err(), "stale");
        assert_eq!(terminal.resize((3, 3), size(0, 0)).unwrap_err(), "stale");
    }

    #[test]
    fn terminal_runs_in_the_project_and_leaves_no_process() {
        let dir = tempfile::tempdir().unwrap();
        let terminal = Terminal::default();
        let mut page = Page::open(&terminal, (1, 1), dir.path());
        terminal.resize((1, 1), size(140, 40)).unwrap();
        terminal.write((1, 1), "'o' + 'k' + [char]241 + (Split-Path -Leaf $PWD)\r").unwrap();
        let expected = format!("okñ{}", dir.path().file_name().unwrap().to_string_lossy());
        page.wait(|page| page.seen.contains(&expected).then_some(()));

        let pid = page.program();
        terminal.leave(1);
        terminal.close((1, 9));
        assert!(running(&pid), "otra terminal o el mismo proyecto no la cierran");
        let start = Instant::now();
        terminal.leave(2);
        assert!(start.elapsed() < Duration::from_secs(2), "cerrar no espera a la consola");
        until("quedó un proceso huérfano", || !running(&pid));
        assert_eq!(terminal.write((1, 1), "x").unwrap_err(), "stale");
        // The reader ends, and a deliberate close is silent.
        let start = Instant::now();
        loop {
            match page.rx.recv_timeout(Duration::from_millis(100)) {
                Ok(output) => assert!(!output.exit),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => assert!(start.elapsed() < LIMIT, "la lectura no terminó"),
            }
        }
    }

    #[test]
    fn terminal_reports_exit_and_drop_kills_the_tree() {
        let dir = tempfile::tempdir().unwrap();
        let terminal = Terminal::default();
        let mut page = Page::open(&terminal, (1, 1), dir.path());
        let pid = page.program();
        terminal.write((1, 1), "exit\r").unwrap();
        page.wait(|page| page.exit.then_some(()));
        until("la sesión terminada sigue ocupando el lugar", || lock(&terminal.0).session.is_none());
        until("salir dejó un proceso", || !running(&pid));

        let pid = Page::open(&terminal, (1, 2), dir.path()).program();
        drop(terminal);
        until("Drop dejó un proceso", || !running(&pid));
    }
}
