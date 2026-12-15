//! Launch commands for built-in providers and local agents.json entries.

use std::collections::BTreeMap;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LaunchSpec {
    #[serde(rename = "command")]
    pub program: PathBuf,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_env")]
    pub env: BTreeMap<OsString, OsString>,
}

fn deserialize_env<'de, D>(deserializer: D) -> Result<BTreeMap<OsString, OsString>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let entries = BTreeMap::<String, String>::deserialize(deserializer)?;
    Ok(entries
        .into_iter()
        .map(|(key, value)| (key.into(), value.into()))
        .collect())
}

impl LaunchSpec {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: BTreeMap::new(),
        }
    }

    /// Prefer a locally installed adapter and fall back to npx.
    pub fn codex() -> io::Result<Self> {
        let mut spec = match resolve_executable("codex-acp") {
            Ok(program) => Self::new(program),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let mut spec = Self::new(resolve_executable("npx")?);
                spec.args = vec!["-y".into(), "@agentclientprotocol/codex-acp".into()];
                spec
            }
            Err(error) => return Err(error),
        };
        spec.set_provider_executable("CODEX_PATH", "codex")?;
        Ok(spec)
    }

    pub fn claude_code() -> io::Result<Self> {
        let mut spec = Self::new(resolve_executable("claude-agent-acp")?);
        spec.set_provider_executable("CLAUDE_CODE_EXECUTABLE", "claude")?;
        Ok(spec)
    }

    pub fn opencode() -> io::Result<Self> {
        let mut spec = Self::new(resolve_executable("opencode")?);
        spec.args.push("acp".into());
        Ok(spec)
    }

    pub fn devin() -> io::Result<Self> {
        match Self::devin_from_path("devin") {
            #[cfg(windows)]
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let local = env::var_os("LOCALAPPDATA")
                    .filter(|path| !path.is_empty())
                    .ok_or(error)?;
                Self::devin_from_path(PathBuf::from(local).join("devin/cli/bin/devin.exe"))
            }
            result => result,
        }
    }

    pub fn devin_from_path(program: impl AsRef<Path>) -> io::Result<Self> {
        let mut spec = Self::new(resolve_executable(program)?);
        spec.args.push("acp".into());
        Ok(spec)
    }

    pub fn command(&self) -> io::Result<Command> {
        let path = self
            .env
            .iter()
            .find(|(key, _)| is_path_key(key))
            .map(|(_, value)| value.clone())
            .or_else(|| env::var_os("PATH"));
        let mut command = Command::new(resolve(&self.program, path.as_deref())?);
        command.args(&self.args).envs(&self.env);
        Ok(command)
    }

    fn set_provider_executable(&mut self, key: &str, name: &str) -> io::Result<()> {
        let executable = match env::var_os(key).filter(|value| !value.is_empty()) {
            Some(value) => Some(resolve_executable(value)?),
            None => match resolve_executable(name) {
                Ok(path) => Some(path),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            },
        };
        if let Some(executable) = executable {
            self.env.insert(key.into(), executable.into_os_string());
        }
        Ok(())
    }
}

/// Read a map of agent names to launch specs, such as
/// `{"local":{"command":"./bin/adapter","args":["acp"],"env":{"KEY":"value"}}}`.
/// Explicit relative command paths are relative to this file; bare names use PATH.
pub fn load_agents(path: impl AsRef<Path>) -> io::Result<BTreeMap<String, LaunchSpec>> {
    let path = env::current_dir()?.join(path);
    let base = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "agents.json must be a file"))?;
    let mut agents: BTreeMap<String, LaunchSpec> =
        serde_json::from_reader(io::BufReader::new(fs::File::open(&path)?))
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    for spec in agents.values_mut() {
        if has_directory(&spec.program) && spec.program.is_relative() {
            spec.program = base.join(&spec.program);
        }
    }
    Ok(agents)
}

/// Resolve a binary or script to an absolute path without invoking a shell lookup.
pub fn resolve_executable(program: impl AsRef<Path>) -> io::Result<PathBuf> {
    resolve(program.as_ref(), env::var_os("PATH").as_deref())
}

fn resolve(program: &Path, path: Option<&OsStr>) -> io::Result<PathBuf> {
    let cwd = env::current_dir()?;
    let found = if program.as_os_str().is_empty() {
        None
    } else if has_directory(program) {
        executable(cwd.join(program))
    } else {
        path.into_iter()
            .flat_map(env::split_paths)
            .find_map(|directory| executable(cwd.join(directory).join(program)))
    };
    found.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("ACP executable not found: {}", program.display()),
        )
    })
}

fn has_directory(program: &Path) -> bool {
    program
        .parent()
        .is_some_and(|parent| !parent.as_os_str().is_empty())
        || program.has_root()
}

fn is_path_key(key: &OsStr) -> bool {
    if cfg!(windows) {
        key.eq_ignore_ascii_case("PATH")
    } else {
        key == "PATH"
    }
}

#[cfg(unix)]
fn executable(path: PathBuf) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let metadata = path.metadata().ok()?;
    (metadata.is_file() && metadata.permissions().mode() & 0o111 != 0).then_some(path)
}

#[cfg(windows)]
fn executable(path: PathBuf) -> Option<PathBuf> {
    const EXTENSIONS: [&str; 4] = ["exe", "com", "cmd", "bat"];
    if let Some(extension) = path.extension()
        && EXTENSIONS
            .iter()
            .any(|candidate| extension.eq_ignore_ascii_case(candidate))
    {
        return path.is_file().then_some(path);
    }
    EXTENSIONS.iter().find_map(|extension| {
        let mut candidate = path.as_os_str().to_os_string();
        candidate.push(".");
        candidate.push(extension);
        let candidate = PathBuf::from(candidate);
        candidate.is_file().then_some(candidate)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devin_from_path_builds_an_acp_command() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir
            .path()
            .join(if cfg!(windows) { "devin.exe" } else { "devin" });
        fs::write(&path, b"stub Devin executable")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
        }

        let spec = LaunchSpec::devin_from_path(&path)?;
        let command = spec.command()?;
        assert_eq!(command.get_program(), path.as_os_str());
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["acp"]);
        Ok(())
    }
}
