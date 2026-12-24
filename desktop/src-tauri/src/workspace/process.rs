use super::{
    Result,
    lease::{Execution, Lease},
};
use covalos_engine::process::{contain, kill_tree, own_group};
use std::{
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub(crate) struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
}

/// Do not launch an installed tool from the project. Check both the chosen
/// path and its resolved target, including a link from a PATH directory.
pub(super) fn outside_project(program: &Path, project: &Path) -> bool {
    if !program.is_absolute() || !program.is_file() || program.starts_with(project) {
        return false;
    }
    let (Ok(file), Ok(root)) = (program.canonicalize(), project.canonicalize()) else {
        return false;
    };
    !file.starts_with(root)
}

pub(crate) fn executable(name: &str, outside: &Path) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(&name))
        .find(|p| outside_project(p, outside))
}

fn drain(mut pipe: impl Read + Send + 'static, limit: usize) -> mpsc::Receiver<io::Result<(String, bool)>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut read = || -> io::Result<(String, bool)> {
            let mut data = Vec::new();
            let mut block = [0; 8192];
            let mut truncated = false;
            loop {
                let n = pipe.read(&mut block)?;
                if n == 0 {
                    break;
                }
                let count = n.min(limit - data.len());
                truncated |= count != n;
                data.extend_from_slice(&block[..count]);
            }
            Ok((String::from_utf8_lossy(&data).into_owned(), truncated))
        };
        let _ = tx.send(read());
    });
    rx
}

/// The caller constructs a fixed command from a trusted recipe. Pipes drain in
/// parallel with stdin. Only this child process tree is stopped on cancellation.
pub(crate) fn run(
    mut command: Command,
    input: Option<String>,
    gate: Option<(&mut Lease, Execution)>,
    active: &dyn Fn() -> bool,
    timeout: Duration,
    limit: usize,
) -> Result<Output> {
    const FAILED: &str = "El proceso local no respondió correctamente.";
    own_group(&mut command);
    command
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if !active() {
        return Err("stale".into());
    }
    let wall = match gate {
        Some((lease, action)) => timeout.min(lease.reserve(action)?),
        None => timeout,
    };
    let started = Instant::now();
    let mut child = command.spawn().map_err(|_| "No se pudo iniciar la herramienta local.")?;
    contain(&child);
    let stdout = drain(child.stdout.take().expect("piped"), limit);
    let stderr = drain(child.stderr.take().expect("piped"), limit);
    let writer = input.map(|text| {
        let mut stdin = child.stdin.take().expect("piped");
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(stdin.write_all(text.as_bytes()));
        });
        rx
    });
    let success = loop {
        if !active() {
            kill_tree(&mut child);
            return Err("stale".into());
        }
        if started.elapsed() >= wall {
            kill_tree(&mut child);
            return Err("Se agotó el tiempo acordado para la ejecución.".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(_) => {
                kill_tree(&mut child);
                return Err(FAILED.into());
            }
        }
    };
    let grace = Duration::from_secs(1);
    if let Some(rx) = writer
        && !matches!(rx.recv_timeout(grace), Ok(Ok(())))
    {
        return Err("La herramienta no recibió el pedido completo.".into());
    }
    let (stdout, out) = stdout.recv_timeout(grace).map_err(|_| FAILED)?.map_err(|_| FAILED)?;
    let (stderr, err) = stderr.recv_timeout(grace).map_err(|_| FAILED)?.map_err(|_| FAILED)?;
    Ok(Output { success, stdout, stderr, truncated: out || err })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::{
        lease::{Check, Rules},
        plans::Plan,
    };
    #[test]
    fn tools_must_resolve_outside_the_project() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("repo");
        let outside = d.path().join("installed");
        let inside = root.join("tool.exe");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(&inside, "project").unwrap();
        std::fs::write(outside.join("tool.exe"), "trusted").unwrap();
        assert!(!outside_project(&inside, &root));
        assert!(!outside_project(&outside.join("../repo/tool.exe"), &root));
        assert!(!outside_project(Path::new("tool.exe"), &root));
        assert!(outside_project(&outside.join("tool.exe"), &root));
        #[cfg(unix)]
        {
            let alias = outside.join("alias");
            std::os::unix::fs::symlink(&inside, &alias).unwrap();
            assert!(!outside_project(&alias, &root));
        }
    }

    #[test]
    fn no_process_before_lease_and_output_is_bounded() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let mut lease = Lease::issue(
            Plan::Pro,
            dir,
            Rules {
                files: vec![],
                max_bytes: 0,
                max_files: 0,
                max_runs: 1,
                lifetime: Duration::from_secs(20),
                executions: vec![Execution::Verify(Check::Test)],
            },
        )
        .unwrap();
        let invoke = |lease: &mut Lease, check| {
            let mut cmd = Command::new(executable("node", dir).unwrap());
            cmd.current_dir(dir).args([
                "-e",
                "require('node:fs').writeFileSync('started', 'yes');process.stdout.write('x'.repeat(200000))",
            ]);
            run(cmd, None, Some((lease, Execution::Verify(check))), &|| true, Duration::from_secs(10), 256)
        };
        assert!(invoke(&mut lease, Check::Lint).is_err());
        assert!(!dir.join("started").exists());
        let output = invoke(&mut lease, Check::Test).unwrap();
        assert!(output.success && dir.join("started").exists());
        assert!(output.truncated && output.stdout.len() == 256);
    }
}
