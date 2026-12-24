//! A single text boundary for Luma. Existing streaming turns keep their host
//! decoder. Isolated proposals never give a CLI the checkout as its cwd.
use super::{
    Result, context,
    lease::{Cli, Execution, Lease},
    paths,
    plans::{Feature, Plan},
    process, tasks,
};
use covalos_acp::{
    client::{Client, Error, Event},
    protocol::{
        ContentBlock, InitializeRequest, KnownUpdate, NewSessionRequest, PermissionOutcome, PromptRequest,
        SessionUpdate, StopReason,
    },
};
use covalos_agents::{
    Account, AccountId, ConnectionMethod, ProviderSpec,
    credentials::MemoryStore,
    event::{AgentEvent, ClaudeDecoder, CodexDecoder, StreamDecoder},
    launch::{self, Purpose, Sandbox, Turn},
    profile::ProfileStore,
};
use covalos_engine::process::{INHERITED_ENV, isolated};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(180);
const MAX_REPLY: usize = 1024 * 1024;
const FAILED: &str = "El CLI no devolvió una respuesta completa.";
const MISSING: &str = "El CLI elegido no está disponible.";
const ACP_ERROR: &str = "OpenCode no completó la sesión ACP.";
const ACP_VERSION: &str = "No se pudo identificar la versión de OpenCode para bloquear sus herramientas.";

/// One host hook for new/resumed conversations. Return the data for stdin
/// separately from the raw prompt stored in the conversation.
pub fn prepare_turn(plan: Plan, data: &Path, account: &str, root: &Path, prompt: &str) -> Result<String> {
    if !plan.enables(Feature::Graveyard) {
        return context::prepare(prompt, None, &[]);
    }
    let (handoff, graveyard) = tasks::local_context(plan, data, account, root)?;
    context::prepare(prompt, handoff.as_ref(), &graveyard.decisions)
}

impl Cli {
    pub fn key(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
            Self::Terminal => "terminal",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
            Self::OpenCode => "OpenCode",
            Self::Terminal => "CLI de terminal",
        }
    }
    pub fn available(self) -> bool {
        self.program().is_some()
    }
    pub fn available_for(self, root: &Path) -> bool {
        self.program().is_some_and(|p| process::outside_project(&p, root))
    }
    fn spec(self) -> Option<ProviderSpec> {
        Some(match self {
            Self::ClaudeCode => ProviderSpec::claude_code(),
            Self::Codex => ProviderSpec::codex(),
            Self::OpenCode => ProviderSpec::opencode(),
            Self::Terminal => return None,
        })
    }

    fn program(self) -> Option<PathBuf> {
        if let Some(spec) = self.spec() {
            return launch::discover(&spec);
        }
        // A user-installed stdin filter, configured by the host. Never use
        // COMSPEC, SHELL, a PATH search or a command line from the renderer.
        let path = PathBuf::from(std::env::var_os("COVALOS_TERMINAL_BIN")?);
        terminal_filter(&path).then_some(path)
    }

    fn command(
        self,
        data: &Path,
        cwd: &Path,
        program: PathBuf,
        claude_budget: Option<f64>,
    ) -> Result<Command> {
        let Some(spec) = self.spec() else {
            let mut cmd = isolated(program.to_str().ok_or(MISSING)?, &[]);
            cmd.current_dir(cwd);
            return Ok(cmd);
        };
        let account = Account::new(
            AccountId::new("system").map_err(|_| MISSING)?,
            spec.kind.clone(),
            spec.label.clone(),
            ConnectionMethod::SystemCli,
        );
        let profiles = ProfileStore::open(data.join("profiles")).map_err(|_| MISSING)?;
        let purpose = Purpose::Turn(Turn {
            resume: None,
            model: None,
            effort: None,
            sandbox: Sandbox::ReadOnly,
            settings: None,
        });
        let launch =
            launch::plan(&spec, &account, &profiles, &MemoryStore::default(), program, &purpose, Some(cwd))
                .map_err(|_| MISSING)?;
        let mut cmd = launch.isolated_command(INHERITED_ENV);
        if self == Self::ClaudeCode {
            if let Some(usd) = claude_budget.filter(|v| v.is_finite() && *v > 0.0) {
                cmd.args(["--max-budget-usd", &usd.to_string()]);
            }
            cmd.args([
                "--tools",
                "",
                "--disallowedTools",
                "mcp__*",
                "--strict-mcp-config",
                "--disable-slash-commands",
                "--no-session-persistence",
                "--setting-sources",
                "user",
            ]);
        }
        Ok(cmd)
    }
}

// OpenCode reads the project configuration before the ACP handshake. Never
// start a session with an unknown permissions schema or retry without it.
fn opencode_config(version: &str) -> Result<&'static str> {
    let version = version.trim();
    let version = version.strip_prefix("opencode ").unwrap_or(version);
    let version = version.strip_prefix('v').unwrap_or(version);
    let core = version.split(['-', '+']).next().unwrap_or_default();
    let mut numbers = core.split('.');
    let major = numbers.next();
    if version.contains(char::is_whitespace)
        || numbers.clone().count() != 2
        || numbers.any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(ACP_VERSION.into());
    }
    match major {
        Some("1") => Ok(r#"{"permission":{"*":"deny"}}"#),
        Some("2") => Ok(r#"{"permissions":[{"action":"*","resource":"*","effect":"deny"}]}"#),
        _ => Err(ACP_VERSION.into()),
    }
}

fn terminal_filter(path: &Path) -> bool {
    if !path.is_absolute() || !path.is_file() {
        return false;
    }
    if cfg!(windows) && !path.extension().is_some_and(|s| s.eq_ignore_ascii_case("exe")) {
        return false;
    }
    let name = path.file_stem().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    !matches!(
        name.as_str(),
        "cmd"
            | "powershell"
            | "pwsh"
            | "bash"
            | "sh"
            | "zsh"
            | "fish"
            | "python"
            | "python3"
            | "node"
            | "ruby"
            | "perl"
            | "wscript"
            | "cscript"
    )
}

fn checked(text: String) -> Result<String> {
    if text.trim().is_empty() || text.len() > MAX_REPLY || text.contains('\0') {
        return Err(FAILED.into());
    }
    Ok(text)
}

fn decode(cli: Cli, stdout: String) -> Result<String> {
    let mut decoder: Box<dyn StreamDecoder> = match cli {
        Cli::ClaudeCode => Box::<ClaudeDecoder>::default(),
        Cli::Codex => Box::<CodexDecoder>::default(),
        Cli::Terminal => return checked(stdout),
        Cli::OpenCode => return Err(ACP_ERROR.into()),
    };
    let mut text = String::new();
    let mut complete = false;
    for line in stdout.lines() {
        for event in decoder.decode(line) {
            match event {
                AgentEvent::Message { text: content } => text = content,
                AgentEvent::TurnCompleted => complete = true,
                AgentEvent::ToolStarted { .. }
                | AgentEvent::ApprovalRequested { .. }
                | AgentEvent::Failed { .. } => return Err(FAILED.into()),
                _ => {}
            }
        }
    }
    if !complete || decoder.finish(true).iter().any(|e| matches!(e, AgentEvent::Failed { .. })) {
        return Err(FAILED.into());
    }
    checked(text)
}

fn acp(
    cmd: Command,
    cwd: &Path,
    prompt: String,
    wall: Duration,
    active: &dyn Fn() -> bool,
) -> Result<String> {
    let deadline = Instant::now() + wall;
    let remaining = || deadline.saturating_duration_since(Instant::now());
    let (client, events) = Client::spawn(cmd).map_err(|_| ACP_ERROR)?;
    client
        .initialize(InitializeRequest::default(), remaining().min(Duration::from_secs(10)))
        .map_err(|_| ACP_ERROR)?;
    if !active() || remaining().is_zero() {
        return Err("stale".into());
    }
    let session = client
        .new_session(NewSessionRequest { cwd: cwd.to_path_buf(), mcp_servers: Vec::new() })
        .map_err(|_| ACP_ERROR)?
        .wait(remaining().min(Duration::from_secs(10)))
        .map_err(|_| ACP_ERROR)?
        .session_id;
    if !active() || remaining().is_zero() {
        return Err("stale".into());
    }
    let reply = client
        .prompt(PromptRequest { session_id: session.clone(), prompt: vec![ContentBlock::text(prompt)] })
        .map_err(|_| ACP_ERROR)?;
    let mut text = String::new();
    loop {
        if remaining().is_zero() || !active() {
            let _ = client.cancel(&session);
            return Err("Se interrumpió la sesión de OpenCode.".into());
        }
        let finished = match reply.wait(remaining().min(Duration::from_millis(25))) {
            Err(Error::Timeout) => false,
            Ok(result) if result.stop_reason == StopReason::EndTurn => true,
            _ => return Err(ACP_ERROR.into()),
        };
        for event in events.try_iter() {
            match event {
                Event::Permission(request) => {
                    client
                        .respond_permission(request.id, PermissionOutcome::Cancelled)
                        .map_err(|_| ACP_ERROR)?;
                }
                Event::Update(update) if update.session_id == session => {
                    if let SessionUpdate::Known(KnownUpdate::AgentMessageChunk(chunk)) = update.update
                        && let ContentBlock::Text(t) = chunk.content
                    {
                        text.push_str(&t.text);
                        if text.len() > MAX_REPLY {
                            return Err(FAILED.into());
                        }
                    }
                }
                Event::TransportError(_) if !finished => return Err(ACP_ERROR.into()),
                _ => {}
            }
        }
        if finished {
            return checked(text);
        }
    }
}

pub(super) fn exchange(
    cli: Cli,
    cmd: Command,
    dir: &Path,
    prompt: String,
    gate: Option<&mut Lease>,
    active: &dyn Fn() -> bool,
) -> Result<String> {
    if !active() {
        return Err("stale".into());
    }
    let verb = Execution::Propose(cli);
    if cli == Cli::OpenCode {
        let wall = match gate {
            Some(lease) => TIMEOUT.min(lease.reserve(verb)?),
            None => TIMEOUT,
        };
        return acp(cmd, dir, prompt, wall, active);
    }
    let result = process::run(cmd, Some(prompt), gate.map(|l| (l, verb)), active, TIMEOUT, 4 * MAX_REPLY)?;
    if !result.success || result.truncated {
        return Err(FAILED.into());
    }
    decode(cli, result.stdout)
}

/// The configured CLI is a trusted program. The temporary cwd and protocol
/// limit its inputs, but do not claim OS-level process or network isolation.
fn ask(
    data: &Path,
    root: &Path,
    cli: Cli,
    prompt: String,
    gate: Option<&mut Lease>,
    claude_budget: Option<f64>,
    active: &dyn Fn() -> bool,
) -> Result<String> {
    let program = cli.program().ok_or(MISSING)?;
    let root = paths::canonical(root)?;
    let data = paths::canonical(data)?;
    if data.starts_with(&root)
        || !process::outside_project(&program, &root)
        || gate.as_ref().is_some_and(|lease| !process::outside_project(&program, lease.root()))
    {
        return Err("El ejecutable y los datos locales deben estar fuera del proyecto.".into());
    }
    let dir = tempfile::Builder::new().prefix("proposal-").tempdir_in(&data).map_err(|_| MISSING)?;
    if cli == Cli::OpenCode {
        // This discovery call never receives a prompt. The proposal itself
        // still reserves its lease in exchange, with the remaining time.
        let mut probe = isolated(program.to_str().ok_or(MISSING)?, &["--version"]);
        probe.current_dir(dir.path());
        let wall = gate.as_ref().map_or(Ok(TIMEOUT), |lease| lease.remaining())?;
        let result = process::run(probe, None, None, active, wall.min(Duration::from_secs(5)), 4096)?;
        if !result.success || result.truncated {
            return Err(ACP_VERSION.into());
        }
        fs::write(dir.path().join("opencode.json"), opencode_config(&result.stdout)?)
            .map_err(|_| ACP_ERROR)?;
    }
    let cmd = cli.command(&data, dir.path(), program, claude_budget)?;
    exchange(cli, cmd, dir.path(), prompt, gate, active)
}

/// Additional text-only transports for the existing Luma conversation. The
/// caller uses prepare_turn once, before saving or launching anything.
pub fn text_turn(
    data: &Path,
    root: &Path,
    cli: Cli,
    prepared: String,
    active: &dyn Fn() -> bool,
) -> Result<String> {
    if !matches!(cli, Cli::OpenCode | Cli::Terminal) {
        return Err(MISSING.into());
    }
    ask(data, root, cli, prepared, None, None, active)
}

pub(crate) fn propose(
    data: &Path,
    project: &Path,
    lease: &mut Lease,
    cli: Cli,
    prepared: String,
    claude_budget: Option<f64>,
    active: &dyn Fn() -> bool,
) -> Result<String> {
    lease.allowed(Execution::Propose(cli))?;
    ask(data, project, cli, prepared, Some(lease), claude_budget, active)
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
