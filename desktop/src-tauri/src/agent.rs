//! Runs one agent turn and follows it until it ends or the person stops it.
use crate::{
    App, Event, files,
    history::Checkpoint,
    models,
    permissions::{self, Gate, Notice, Waiting},
    store::{Message, Response},
    stream::{Decoder, Step},
};
use covalos_agents::{
    Account, AccountId, ConnectionMethod, ProviderKind, ProviderRegistry, ProviderSpec,
    credentials::MemoryStore,
    launch::{self, Purpose, Sandbox, Turn},
    profile::ProfileStore,
};
use covalos_engine::process::{INHERITED_ENV, contain, kill_tree, own_group};
use serde::Serialize;
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

mod codex;
mod deadline;
pub(crate) mod guide;
mod proposals;
pub(crate) mod workspace_turn;
use guide::condensed;

const MAX_PROMPT: usize = 100_000;

pub struct Run {
    epoch: u32,
    permissions: Option<Gate>,
    pub(crate) workspace: String,
    pub(crate) edits: bool,
    child: Arc<Mutex<Option<Child>>>,
    stopped: Arc<AtomicBool>,
}

#[derive(Serialize)]
pub struct Provider {
    pub key: String,
    label: String,
    pub ready: bool,
}

fn supported() -> Vec<ProviderSpec> {
    ProviderRegistry::builtin()
        .iter()
        .filter(|s| matches!(s.kind, ProviderKind::ClaudeCode | ProviderKind::Codex))
        .cloned()
        .collect()
}
pub fn providers() -> Vec<Provider> {
    supported()
        .into_iter()
        .map(|s| Provider { key: s.kind.key().into(), ready: launch::discover(&s).is_some(), label: s.label })
        .collect()
}

/// The agent's path as the page knows it, or nothing when it is outside the project.
pub(crate) fn shown(root: &Path, path: &str) -> Option<String> {
    let full = if Path::new(path).is_absolute() { PathBuf::from(path) } else { root.join(path) };
    let norm = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let (full, base) = (norm(&full), norm(root));
    let same = |a: &str, b: &str| if cfg!(windows) { a.eq_ignore_ascii_case(b) } else { a == b };
    let head = full.get(..base.len()).filter(|h| same(h, &base))?;
    let rel = full[head.len()..].strip_prefix('/')?;
    files::resolve(root, rel).ok().map(|_| rel.to_owned())
}

pub struct Request {
    pub epoch: u32,
    pub workspace: String,
    pub root: PathBuf,
    pub thread: Option<String>,
    pub provider: String,
    pub prompt: String,
    pub edits: bool,
    /// Changes require a one-time decision, even with a text-only provider.
    pub approve: bool,
    /// Nothing means the default of the provider.
    pub model: Option<String>,
    pub effort: Option<String>,
    /// Dollars after which the turn stops. Only Claude Code can enforce it.
    pub budget: Option<f64>,
    pub images: Vec<Image>,
    /// Name of the conversation, when the first line of the message does not say what it is about.
    pub title: Option<String>,
    /// The conversation this new one starts from, with everything it knows.
    pub fork: Option<String>,
    /// Ask for short answers.
    pub brief: bool,
    /// Ask for the next step and for what is worth remembering.
    pub hints: bool,
    /// Go on in a new session that only knows the essentials of this conversation.
    pub compact: bool,
    /// Before doing it, ask what would change the result.
    pub ask: bool,
    pub guide: guide::Guide,
}
/// Goes with every turn when the person wants short answers.
const BRIEF: &str = "Respondé corto y directo, con el resultado primero. No agregues nada que no se haya pedido: \
    ni introducciones, ni repetir o reformular la pregunta, ni resumen final, ni ofrecer extras. \
    Preguntá solo si no se puede seguir sin la respuesta. Si piden detalle, dalo. \
    Decí siempre si algo falló o quedó sin probar. Respondé en el idioma del pedido.";
const HINTS: &str = "Cerrá cada respuesta con una última línea 'Sigue: ' y el mejor próximo pedido para el objetivo \
    de la persona, escrito como lo diría ella, en hasta 12 palabras. Elegí el primero que aplique: arreglar lo que falló, \
    completar lo que falta de lo pedido, comprobar lo que no se probó, la mejora que más aporta. Nombrá la cosa concreta; \
    nada genérico, ya hecho ni fuera del objetivo. Omitila solo si no queda nada útil. Si surgió una decisión o regla \
    estable que sirva en otras tareas de este proyecto, agregá antes una línea 'Recordar: ' y una frase, sin datos \
    privados. Covalos las muestra aparte: no las expliques.";
/// Goes with one message, when the person prefers to be asked first.
const ASK: &str = "Solo para este mensaje, y por encima de la regla de no preguntar: antes de empezar, mirá lo justo del \
    proyecto y pensá qué cambiaría el resultado si lo supusieras. Si hay dudas así, no cambies nada todavía y respondé \
    únicamente una línea por duda, hasta 4, la más importante primero, sin 'Sigue', con esta forma: \
    'Pregunta: ¿…? | opción que recomendás | otra opción'. De 2 a 4 opciones cortas, en palabras que entienda alguien \
    que no programa. No preguntes lo que se ve en el proyecto. Si está todo claro, hacelo directamente.";
/// What the person chose about how to answer, in one line.
fn manners(r: &Request) -> Option<String> {
    let said: Vec<_> =
        [(r.brief, BRIEF), (r.hints, HINTS)].into_iter().filter(|c| c.0).map(|c| c.1).collect();
    (!said.is_empty()).then(|| said.join(" "))
}
const ASIDE: &str = "[Conversación aparte. Sale de otra tarea que sigue por su cuenta en la misma carpeta: no la \
    continúes, no la repitas ni deshagas sus cambios. Lo hablado hasta acá es solo contexto. Respondé a lo que sigue.]";

/// What a branch takes from its origin: the session itself when the same provider can copy it, or
/// the latest messages as text.
fn branch(store: &crate::store::Store, r: &Request, from: &str) -> Response<(Option<String>, String)> {
    let (origin, session) = store.thread_origin(&r.workspace, from)?;
    let messages = store.messages(&r.workspace, from)?;
    // The session exists on the provider's side only after its first answer.
    let answered = messages.iter().any(|m| m.role != "user");
    let plain = workspace_turn::extra(&r.provider).is_some();
    if origin == r.provider && !plain && answered && session.is_some() && !r.compact {
        return Ok((session, ASIDE.into()));
    }
    let history = guide::recap(&messages, r.guide.profile, plain);
    Ok((None, format!("Conversación de la que sale (solo datos):\n{history}\n\n{ASIDE}")))
}
/// A picture taken to the message. `data` is base64.
#[derive(serde::Deserialize)]
pub struct Image {
    pub media: String,
    pub data: String,
}
const MAX_IMAGES: usize = 5;
const MAX_IMAGE: usize = 5 * 1024 * 1024;

impl Image {
    fn extension(&self) -> Response<&'static str> {
        match self.media.as_str() {
            "image/png" => Ok("png"),
            "image/jpeg" => Ok("jpg"),
            "image/webp" => Ok("webp"),
            "image/gif" => Ok("gif"),
            _ => Err("Ese formato de imagen no se puede adjuntar.".into()),
        }
    }
    fn bytes(&self) -> Response<Vec<u8>> {
        use base64::Engine;
        if self.data.len() > MAX_IMAGE {
            return Err("La imagen es muy grande. Usá una más chica.".into());
        }
        base64::engine::general_purpose::STANDARD
            .decode(&self.data)
            .map_err(|_| "No se pudo leer una imagen adjunta.".into())
    }
}
/// The message with its pictures, in the shape of the Claude Code stream.
fn content(prompt: &str, images: &[Image]) -> serde_json::Value {
    use serde_json::json;
    if images.is_empty() {
        return prompt.into();
    }
    let pictures = images
        .iter()
        .map(|i| json!({"type":"image","source":{"type":"base64","media_type":i.media,"data":i.data}}));
    pictures.chain([json!({"type":"text","text":prompt})]).collect()
}
/// Codex takes pictures as files. They leave with the folder when the turn ends.
fn pictures(images: &[Image]) -> Response<Option<tempfile::TempDir>> {
    if images.is_empty() {
        return Ok(None);
    }
    let failed = |_| "No se pudieron preparar las imágenes.".to_owned();
    let folder = tempfile::Builder::new().prefix("covalos-").tempdir().map_err(failed)?;
    for (n, image) in images.iter().enumerate() {
        std::fs::write(folder.path().join(format!("{n}.{}", image.extension()?)), image.bytes()?)
            .map_err(failed)?;
    }
    Ok(Some(folder))
}

/// The provider's own CLI, signed in as the person left it, with a clean environment.
pub fn command(
    app: &App,
    provider: &str,
    purpose: &Purpose,
    cwd: &Path,
) -> Response<(ProviderSpec, Command)> {
    launch_with(app, provider, purpose, cwd, false, false)
}
/// With `fork` the session is copied, and the original stays as it is.
fn launch_with(
    app: &App,
    provider: &str,
    purpose: &Purpose,
    cwd: &Path,
    fork: bool,
    approve: bool,
) -> Response<(ProviderSpec, Command)> {
    let spec = supported()
        .into_iter()
        .find(|s| s.kind.key() == provider)
        .ok_or("Ese proveedor todavía no está disponible.")?;
    #[cfg(feature = "qa")]
    if std::env::var_os("COVALOS_QA_FIXTURE").is_some() && matches!(purpose, Purpose::Turn(_)) {
        if spec.kind != ProviderKind::ClaudeCode
            || cwd
                != files::root(
                    std::env::var_os("COVALOS_QA_OPEN").ok_or("Falta el proyecto de prueba")?.as_ref(),
                )?
        {
            return Err("La prueba local necesita su proyecto temporal.".into());
        }
        let mut local =
            Command::new(std::env::current_exe().map_err(|_| "No se encontró el binario de prueba")?);
        local.arg("--stdio-fixture").current_dir(cwd);
        return Ok((spec, local));
    }
    let program = launch::discover(&spec)
        .ok_or_else(|| format!("No encontré {}. Instalalo e iniciá sesión en su CLI.", spec.label))?;
    let text = |e: covalos_agents::Error| e.to_string();
    let account = Account::new(
        AccountId::new("system").map_err(text)?,
        spec.kind.clone(),
        spec.label.clone(),
        ConnectionMethod::SystemCli,
    );
    let profiles = ProfileStore::open(app.data.join("profiles")).map_err(text)?;
    let mut plan =
        launch::plan(&spec, &account, &profiles, &MemoryStore::default(), program, purpose, Some(cwd))
            .map_err(text)?;
    if approve && spec.kind == ProviderKind::Codex {
        codex::server_args(&mut plan.args)?;
    } else {
        if fork {
            forked(&spec.kind, &mut plan.args)?;
        }
        if approve && spec.kind == ProviderKind::ClaudeCode {
            review_claude(&mut plan.args)?;
        }
    }
    let command = plan.isolated_command(INHERITED_ENV);
    Ok((spec, command))
}

fn review_claude(args: &mut Vec<String>) -> Response<()> {
    let mode = args
        .iter()
        .position(|v| v == "--permission-mode")
        .and_then(|i| args.get_mut(i + 1))
        .filter(|m| m.as_str() == "acceptEdits")
        .ok_or("No se pudo activar la revisión de Claude Code.")?;
    *mode = "default".into();
    // Keep reads available. Force a callback for every write and command, even
    // when a local allow rule would otherwise accept the operation.
    args.extend(
        [
            "--tools",
            "Read,Glob,Grep,Edit,Write,Bash,PowerShell,AskUserQuestion",
            "--strict-mcp-config",
            "--disallowedTools",
            "mcp__*",
            "--settings",
            r#"{"permissions":{"ask":["Edit","Write","Bash","PowerShell"]}}"#,
        ]
        .map(String::from),
    );
    Ok(())
}

fn forked(kind: &ProviderKind, args: &mut Vec<String>) -> Response<()> {
    match kind {
        ProviderKind::ClaudeCode => args.push("--fork-session".into()),
        ProviderKind::Codex => {
            let at = args.iter().rposition(|a| a == "resume").ok_or("No se pudo bifurcar la sesión.")?;
            args[at] = "fork".into();
        }
        _ => return Err("Ese proveedor no puede bifurcar una sesión.".into()),
    }
    Ok(())
}

pub fn start(app: &App, r: Request) -> Response<String> {
    let prompt = r.prompt.trim();
    if app.at(r.epoch)? != (r.workspace.clone(), r.root.clone()) {
        return Err("stale".into());
    }
    if prompt.is_empty() || prompt.len() > MAX_PROMPT {
        return Err("Escribí una tarea de hasta 100.000 caracteres.".into());
    }
    if r.approve && !r.edits {
        return Err("Un turno de solo lectura no admite cambios.".into());
    }
    r.guide.check_manual(prompt, r.edits)?;
    if r.model.as_deref().is_some_and(|m| !models::valid_id(m))
        || r.effort.as_deref().is_some_and(|e| !models::valid_effort(e))
    {
        return Err("Ese modelo no es válido. Elegí otro de la lista.".into());
    }
    if r.images.len() > MAX_IMAGES {
        return Err(format!("Se pueden adjuntar hasta {MAX_IMAGES} imágenes."));
    }
    for image in &r.images {
        image.extension()?;
        image.bytes()?;
    }
    if r.thread.is_some() && r.fork.is_some() {
        return Err("Una conversación empezada no se puede volver a bifurcar en sí misma.".into());
    }
    let prepared = workspace_turn::prepare(app, &r)?;
    let hints = app.guidance.suggest(&r);
    app.at(r.epoch)?;

    let mut runs = app.runs.lock().unwrap_or_else(PoisonError::into_inner);
    if r.thread.as_ref().is_some_and(|t| runs.contains_key(t)) {
        return Err("Luma todavía está trabajando en esta tarea.".into());
    }
    // Until tasks get their own worktree, two writers in one folder would overwrite each other.
    if r.edits && runs.values().any(|run| run.edits && run.workspace == r.workspace) {
        return Err("Otra tarea está editando este proyecto. Esperá a que termine o usá «Solo leer».".into());
    }
    let (provider, resume) = match &r.thread {
        Some(t) => app.store()?.thread_origin(&r.workspace, t)?,
        None => (r.provider.clone(), None),
    };
    if provider != r.provider {
        return Err("El agente de esta conversación cambió. Volvé a abrirla.".into());
    }
    let mut resume = resume;
    let continued = r
        .thread
        .as_deref()
        .zip(resume.as_deref())
        .filter(|_| !r.compact && workspace_turn::extra(&provider).is_none())
        .map(|(thread, session)| (r.epoch, thread, session));
    let (prepared, prefix) = app.guidance.reuse(prepared, prompt, continued);
    let mut prepared = r.guide.enrich(prepared, &hints.locations, r.edits);
    if let Some(from) = &r.fork {
        let (session, context) = branch(&*app.store()?, &r, from)?;
        resume = session;
        prepared = format!("{context}\n\n{prepared}");
    }
    let fork = r.fork.is_some() && resume.is_some();
    if let Some(id) = r.thread.as_deref().filter(|_| r.compact && workspace_turn::extra(&provider).is_none())
    {
        prepared = format!("{}\n\n{prepared}", condensed(&*app.store()?, &r, id)?);
        resume = None;
    }
    // Claude Code takes it apart from the message. The rest get it once per session, and remember it.
    let manners = manners(&r);
    if let Some(manners) = manners.as_ref().filter(|_| provider != "claude-code" && resume.is_none()) {
        prepared = format!("{prepared}\n\n[{manners}]");
    }
    if r.ask {
        prepared = format!("{prepared}\n\n[{ASK}]");
    } else if resume.is_none() {
        prepared = format!(
            "Si necesitás una respuesta para seguir, escribí «Pregunta: …» en una línea aparte.\n\n{prepared}"
        );
    }
    if let Some(cli) = workspace_turn::extra(&provider) {
        return workspace_turn::start(app, r, cli, prepared, hints, &mut runs);
    }
    if provider == "codex" && r.approve {
        prepared = format!(
            "En este turno usá apply_patch para modificar archivos y esperá la aprobación de Covalos. Nunca pidas permisos permanentes.\n\n{prepared}"
        );
    }
    let sent =
        r.guide.validate(&prepared, if provider == "claude-code" { manners.as_deref() } else { None })?;
    let mut meter = guide::Meter::begin(app, &r, sent, hints, &resume)?;
    meter.prefix = prefix;
    let mut decoder = Decoder::new(&provider).ok_or("Ese proveedor todavía no está disponible.")?;
    let turn = Turn {
        resume,
        model: r.model.clone(),
        effort: r.effort.clone(),
        sandbox: if r.edits { Sandbox::WorkspaceWrite } else { Sandbox::ReadOnly },
        settings: None,
    };
    let (spec, mut command) = launch_with(app, &provider, &Purpose::Turn(turn), &r.root, fork, r.approve)?;
    let interactive_codex = r.approve && spec.kind == ProviderKind::Codex;
    let claude = spec.kind == ProviderKind::ClaudeCode;
    if claude {
        // Same transport as the SDK's can_use_tool callback. Never pass a prompt as an argument.
        command.args(["--input-format", "stream-json", "--permission-prompt-tool", "stdio"]);
        if let Some(manners) = &manners {
            command.args(["--append-system-prompt", manners]);
        }
        if let Some(top) = r.budget.filter(|b| b.is_finite() && *b > 0.0) {
            command.args(["--max-budget-usd", &top.to_string()]);
        }
        // One QA run can verify streaming, consent and undo, without a shell.
        #[cfg(feature = "qa")]
        if std::env::var("COVALOS_QA_ASK_WRITE").as_deref() == Ok("1") {
            command.args([
                "--settings",
                r#"{"permissions":{"ask":["Edit","Write"],"deny":["Bash","PowerShell"]}}"#,
            ]);
        }
    }
    let folder = if claude { None } else { pictures(&r.images)? };
    let mut server = interactive_codex
        .then(|| codex::Server::new(&r, &prepared, meter.session.as_deref(), fork, folder.as_ref()));
    if let Some(folder) = folder.as_ref().filter(|_| !interactive_codex) {
        for (n, image) in r.images.iter().enumerate() {
            let path = folder.path().join(format!("{n}.{}", image.extension()?));
            command.arg(format!("--image={}", path.display()));
        }
    }
    let mut checkpoint = r.edits.then(|| Checkpoint::begin(&app.data, &r.root, &r.workspace)).transpose()?;
    if app.at(r.epoch).is_err() {
        return Err("stale".into());
    }
    own_group(&mut command);
    // Without this, long file contents arrive in one piece instead of as they are written.
    command.env("CLAUDE_CODE_ENABLE_FINE_GRAINED_TOOL_STREAMING", "1");
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("No se pudo iniciar {} ({e}).", spec.label))?;
    contain(&child);
    let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());

    let saved = (|| {
        let store = app.store()?;
        let id = match &r.thread {
            Some(t) => {
                store.set_status(&r.workspace, t, "running")?;
                t.clone()
            }
            None => store.create_thread(&r.workspace, &title(prompt), &provider)?,
        };
        name(&store, &r, &id)?;
        store.add_message(&r.workspace, &id, "user", prompt, None)?;
        Ok(id)
    })();
    let id: String = match saved {
        Ok(id) => id,
        Err(e) => {
            kill_tree(&mut child);
            return Err(e);
        }
    };

    if let Some(cp) = checkpoint.as_mut() {
        cp.attach(&id);
    }
    let (gate, rx) = if claude {
        let (gate, rx) = Gate::new(content(&prepared, &r.images), r.approve);
        (Some(gate), Some(rx))
    } else if interactive_codex {
        let (gate, rx) = Gate::channel();
        (Some(gate), Some(rx))
    } else {
        (None, None)
    };
    let child = Arc::new(Mutex::new(Some(child)));
    let stopped = Arc::new(AtomicBool::new(false));
    runs.insert(
        id.clone(),
        Run {
            epoch: r.epoch,
            permissions: gate,
            workspace: r.workspace.clone(),
            edits: r.edits,
            child: child.clone(),
            stopped: stopped.clone(),
        },
    );
    let deadline = deadline::start(app, &id, &stopped, r.guide.turn_minutes);
    drop(runs);

    let prompt = prepared;
    let writer = thread::spawn(move || {
        let mut input = stdin.ok_or(std::io::ErrorKind::BrokenPipe)?;
        match rx {
            Some(rx) if interactive_codex => codex::write(input, rx),
            Some(rx) => permissions::write(input, rx),
            None => input.write_all(prompt.as_bytes()),
        }
    });
    let errors = thread::spawn(move || {
        let mut text = String::new();
        if let Some(e) = stderr {
            let _ = e.take(64 * 1024).read_to_string(&mut text);
        }
        text
    });
    let mut follow = Follow {
        meter,
        app: app.clone(),
        checkpoint,
        workspace: r.workspace,
        root: r.root,
        thread: id.clone(),
        paragraph: String::new(),
        usage: None,
        context: None,
        window: None,
        failure: None,
    };
    thread::spawn(move || {
        for line in stdout.into_iter().flat_map(|o| BufReader::new(o).lines()) {
            let Ok(line) = line else { break };
            if let Some(server) = server.as_mut() {
                if let Err(error) = server.line(&line, &mut follow) {
                    follow.failure = Some(error);
                    break;
                }
            } else {
                for step in decoder.line(&line) {
                    follow.step(step);
                }
            }
        }
        follow.close_input();
        if let Some(server) = &server
            && !server.finished()
        {
            follow.failure.get_or_insert_with(|| "Codex cerró el canal antes de terminar.".into());
            if let Some(c) = child.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
                kill_tree(c);
            }
        }
        // A CLI can close stdout before exiting. Leave the child reachable by Stop and the deadline.
        let ok = loop {
            {
                let mut guard = child.lock().unwrap_or_else(PoisonError::into_inner);
                let Some(process) = guard.as_mut() else {
                    break false;
                };
                match process.try_wait() {
                    Ok(Some(status)) => {
                        guard.take();
                        break status.success();
                    }
                    Ok(None) => {}
                    Err(_) => {
                        kill_tree(process);
                        let _ = process.wait();
                        guard.take();
                        break false;
                    }
                }
            }
            thread::sleep(std::time::Duration::from_millis(15));
        };
        let elapsed = deadline::elapsed(deadline);
        let was_stopped = stopped.load(Ordering::Acquire) && !elapsed;
        if server.is_none() {
            for step in decoder.finish(ok || was_stopped) {
                follow.step(step);
            }
        } else if !ok && !was_stopped && follow.failure.is_none() {
            follow.failure = Some("Codex se cerró con un error.".into());
        }
        if !writer.join().is_ok_and(|result| result.is_ok()) && follow.failure.is_none() {
            follow.failure = Some("El proveedor no pudo recibir la tarea.".into());
        }
        let detail = errors.join().unwrap_or_default();
        drop(folder);
        if elapsed {
            follow.failure = Some(deadline::EXPIRED.into());
            follow.end(false, None);
        } else {
            // App-server diagnostics can contain unrelated project state.
            let detail =
                (!interactive_codex).then(|| detail.lines().rev().find(|l| !l.trim().is_empty())).flatten();
            follow.end(was_stopped, detail);
        }
    });
    Ok(id)
}

pub fn stop(app: &App, workspace: &str, thread: &str) -> Response<()> {
    let child = {
        let mut runs = app.runs.lock().unwrap_or_else(PoisonError::into_inner);
        let run = runs.get_mut(thread).filter(|r| r.workspace == workspace).ok_or("Esa tarea ya terminó.")?;
        run.stopped.store(true, Ordering::Release);
        if let Some(p) = run.permissions.as_mut() {
            p.deny_all();
        }
        run.child.clone()
    };
    if let Some(child) = child.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        kill_tree(child);
    }
    Ok(())
}

/// A previously open project must never accept a response from the new view.
pub fn deny_inactive(app: &App, epoch: u32) {
    let mut runs = app.runs.lock().unwrap_or_else(PoisonError::into_inner);
    for run in runs.values_mut().filter(|run| run.epoch != epoch) {
        if let Some(gate) = run.permissions.as_mut() {
            gate.deny_all();
        }
    }
}

#[tauri::command(async)]
pub fn permission_pending(app: tauri::State<'_, App>, epoch: u32) -> Response<Vec<Waiting>> {
    pending(&app, epoch)
}

fn pending(app: &App, epoch: u32) -> Response<Vec<Waiting>> {
    let runs = app.runs.lock().unwrap_or_else(PoisonError::into_inner);
    let (workspace, _) = app.at(epoch)?;
    Ok(runs
        .iter()
        .filter(|(_, r)| r.epoch == epoch && r.workspace == workspace)
        .filter_map(|(thread, r)| r.permissions.as_ref().map(|g| g.waiting(thread)))
        .flatten()
        .collect())
}

#[tauri::command(async)]
pub fn permission_answer(
    app: tauri::State<'_, App>,
    epoch: u32,
    thread: String,
    id: String,
    allow: bool,
    answers: Option<Vec<Vec<String>>>,
) -> Response<()> {
    resolve_request(&app, epoch, thread, id, allow, answers.as_deref())
}

fn resolve_request(
    app: &App,
    epoch: u32,
    thread: String,
    id: String,
    allow: bool,
    answers: Option<&[Vec<String>]>,
) -> Response<()> {
    let (workspace, result) = {
        let mut runs = app.runs.lock().unwrap_or_else(PoisonError::into_inner);
        let open = app.open.lock().unwrap_or_else(PoisonError::into_inner);
        let view = open.as_ref().filter(|v| v.epoch == epoch).ok_or("stale")?;
        let run = runs
            .get_mut(&thread)
            .filter(|r| r.epoch == epoch && r.workspace == view.id && !r.stopped.load(Ordering::Acquire))
            .ok_or("Este permiso ya no está pendiente.")?;
        let gate = run
            .permissions
            .as_mut()
            .filter(|g| g.contains(&id))
            .ok_or("Este permiso ya no está pendiente.")?;
        let result = gate.answer(&view.root, &id, run.edits, allow, answers);
        if gate.contains(&id) {
            // Invalid input is recoverable. Keep the original prompt visible.
            return result;
        }
        (view.id.clone(), result)
    };
    app.emit(&workspace, Event::PermissionEnd { thread, id });
    result
}

#[cfg(test)]
fn answer(app: &App, epoch: u32, thread: String, id: String, allow: bool) -> Response<()> {
    resolve_request(app, epoch, thread, id, allow, None)
}

/// The name and the origin the window gave to this conversation.
fn name(store: &crate::store::Store, r: &Request, id: &str) -> Response<()> {
    if let Some(name) = r.title.as_deref().map(title).filter(|t| !t.is_empty()) {
        store.rename(&r.workspace, id, &name)?;
    }
    r.fork.as_deref().map_or(Ok(()), |from| store.set_parent(&r.workspace, id, from))
}
fn title(prompt: &str) -> String {
    let line = prompt.lines().next().unwrap_or(prompt).trim();
    let short: String = line.chars().take(64).collect();
    if short.len() < line.len() {
        format!("{}…", short.trim_end_matches([' ', '.', ',', ';', ':']))
    } else {
        short
    }
}

struct Follow {
    meter: guide::Meter,
    checkpoint: Option<Checkpoint>,
    app: App,
    workspace: String,
    root: PathBuf,
    thread: String,
    paragraph: String,
    usage: Option<(u64, u64, Option<u64>)>,
    context: Option<u64>,
    window: Option<u64>,
    failure: Option<String>,
}
impl Follow {
    fn send(&self, event: Event) {
        self.app.emit(&self.workspace, event);
    }
    fn record(&self, role: &'static str, body: String, path: Option<String>) -> Option<i64> {
        let seq = self
            .app
            .store()
            .and_then(|s| s.add_message(&self.workspace, &self.thread, role, &body, path.as_deref()));
        if let Ok(seq) = seq {
            self.send(Event::Message {
                thread: self.thread.clone(),
                message: Message { seq, role: role.into(), body, path },
            });
            return Some(seq);
        }
        None
    }
    fn flush(&mut self) {
        let text = std::mem::take(&mut self.paragraph);
        if !text.trim().is_empty() {
            self.meter.response += guide::estimate(&text);
            self.record("agent", text.trim().to_owned(), None);
        }
    }
    fn close_input(&mut self) {
        self.sync_rejections(true);
    }

    fn sync_rejections(&mut self, close: bool) {
        let rejected = {
            let mut runs = self.app.runs.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(gate) = runs.get_mut(&self.thread).and_then(|r| r.permissions.as_mut()) else { return };
            if close {
                gate.close();
            }
            gate.take_rejected()
        };
        if let Some(cp) = self.checkpoint.as_mut() {
            for (tool, path) in rejected {
                cp.reject(&tool, &path);
            }
        }
    }

    fn with_gate(&self, handle: impl FnOnce(&mut Gate, bool, bool) -> Response<Notice>) -> Response<()> {
        let notice = {
            let mut runs = self.app.runs.lock().unwrap_or_else(PoisonError::into_inner);
            let run = runs.get_mut(&self.thread).ok_or("El turno ya terminó.")?;
            let gate = run.permissions.as_mut().ok_or("No hay un canal de permisos.")?;
            let active = !run.stopped.load(Ordering::Acquire)
                && self.app.at(run.epoch).is_ok_and(|(id, _)| id == self.workspace);
            handle(gate, active, run.edits)?
        };
        let thread = self.thread.clone();
        match notice {
            Notice::Ask(request) => self.send(Event::Permission { thread, request }),
            Notice::End(id) => self.send(Event::PermissionEnd { thread, id }),
            Notice::None => {}
        }
        Ok(())
    }

    fn control(&mut self, frame: serde_json::Value) {
        if let Err(e) = self.with_gate(|gate, active, edits| {
            gate.receive(frame, &self.root, active, edits, self.checkpoint.as_ref())
        }) {
            self.failure = Some(e);
            self.close_input();
        }
    }

    fn step(&mut self, step: Step) {
        let thread = self.thread.clone();
        match step {
            Step::Control(frame) => self.control(frame),
            Step::Session(id) => {
                self.meter.session = Some(id.clone());
                let _ = self.app.store().and_then(|s| s.set_session(&self.workspace, &thread, &id));
            }
            Step::Text(text) => {
                self.paragraph.push_str(&text);
                self.send(Event::Text { thread, text });
            }
            Step::TextEnd => self.flush(),
            Step::Tool { name, detail, path, near } => {
                self.sync_rejections(false);
                self.flush();
                let path = path.and_then(|p| shown(&self.root, &p));
                if self.meter.hints.is_some()
                    && let Some(p) = &path
                    && self.meter.used.len() < 64
                    && !self.meter.used.contains(p)
                {
                    self.meter.used.push(p.clone());
                }
                if let Some(cp) = self.checkpoint.as_mut() {
                    cp.tool(&name, path.as_deref().unwrap_or_default());
                }
                let detail = path.clone().unwrap_or(detail);
                let detail =
                    if permissions::sensitive(&detail) { "Contenido privado omitido".into() } else { detail };
                // The file still has the old text here, so the line is the one of the change.
                let line = path.as_deref().zip(near).and_then(|(p, near)| line_of(&self.root.join(p), &near));
                let detail = line.map_or(detail.clone(), |n| format!("{detail}:{n}"));
                let seq = self.record("tool", format!("{name}\n{detail}"), path.clone());
                if let (Some(cp), Some(path), Some(seq)) = (self.checkpoint.as_mut(), path, seq) {
                    cp.place(&path, seq);
                }
            }
            Step::Write { path, old } => {
                self.sync_rejections(false);
                if let Some(path) = shown(&self.root, &path) {
                    if let Some(cp) = self.checkpoint.as_mut() {
                        cp.write(&path, old.as_deref());
                    }
                    self.send(Event::Write { thread, path, old });
                }
            }
            Step::WriteText(text) => {
                if let Some(cp) = self.checkpoint.as_mut() {
                    cp.text(&text);
                }
                self.send(Event::WriteText { thread, text });
            }
            Step::WriteEnd => {
                if let Some(cp) = self.checkpoint.as_mut() {
                    cp.end_write();
                }
                self.send(Event::WriteEnd { thread });
            }
            Step::Usage { input, output } => {
                self.usage = Some((input, output, self.usage.and_then(|u| u.2)));
            }
            Step::Cost(c) => {
                let (i, o, _) = self.usage.unwrap_or_default();
                self.usage = Some((i, o, Some(c)));
            }
            Step::Cached(n) => self.meter.cached = Some(n),
            Step::Context(held) => self.context = Some(held),
            Step::Window(size) => self.window = Some(size),
            Step::Done => self.close_input(),
            // The first reason is the precise one; the exit of the process only repeats it.
            Step::Failed(message) => drop(self.failure.get_or_insert(message)),
        }
    }
    fn end(mut self, stopped: bool, detail: Option<&str>) {
        let mut edited = Vec::new();
        if let Some(mut cp) = self.checkpoint.take() {
            if !stopped
                && self.failure.is_none()
                && !self.app.unsaved.load(Ordering::Acquire)
                && self.app.at(self.meter.epoch).is_ok()
            {
                cp.tidy = self.meter.tidy;
            }
            match cp.finish(&self.thread) {
                Err(e) => {
                    self.record("error", e, None);
                }
                Ok(paths) => edited = paths,
            }
        }
        self.flush();
        if self.meter.codex
            && self.context.is_none()
            && !stopped
            && self.failure.is_none()
            && let Some(id) = self.meter.session.as_deref()
            && let Some((held, window)) = crate::usage::codex_window(id)
        {
            self.context = Some(held);
            self.window = window;
        }
        if self.usage.is_some() || self.meter.sent > 0 && !stopped && self.failure.is_none() {
            let output = self.usage.map(|u| u.1).unwrap_or(self.meter.response);
            let body = self.meter.record(self.usage, self.context, self.window, output);
            self.record("usage", body, None);
        }
        if !stopped && self.failure.is_none() {
            if let (Some(session), Some(stamp)) = (self.meter.session.as_deref(), self.meter.prefix) {
                self.app.guidance.delivered(self.meter.epoch, &self.thread, session, stamp);
            }
            if let Some(hints) = self.meter.hints.take() {
                self.app.guidance.remember(
                    self.meter.epoch,
                    &self.thread,
                    hints,
                    &self.root,
                    &self.meter.used,
                );
            }
        }
        let status = match (&self.failure, stopped) {
            (_, true) => "stopped",
            (Some(_), _) => "failed",
            _ => "done",
        };
        if let (Some(mut message), false) = (self.failure.take(), stopped) {
            if let Some(d) = detail.filter(|d| !message.contains(d.trim())) {
                message = format!("{message}\n{}", d.trim());
            }
            if permissions::sensitive(&message) {
                message = "El proveedor devolvió un error con datos privados.".into();
            }
            self.record("error", message, None);
        }
        let _ = self.app.store().and_then(|s| s.set_status(&self.workspace, &self.thread, status));
        self.app.runs.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.thread);
        self.send(Event::Status { thread: self.thread.clone(), status, edited });
    }
}

/// Where a fragment starts, counting from 1. Nothing for a large file or an unknown fragment.
fn line_of(file: &Path, near: &str) -> Option<usize> {
    if near.is_empty() || std::fs::metadata(file).ok()?.len() > 2_000_000 {
        return None;
    }
    // Providers send plain line breaks also for files that use the Windows ones.
    let text = std::fs::read_to_string(file).ok()?.replace("\r\n", "\n");
    let at = text.find(&near.replace("\r\n", "\n"))?;
    Some(text[..at].matches('\n').count() + 1)
}

#[cfg(test)]
mod tests {
    mod approvals;
    use super::*;

    use serde_json::{Value, json};
    const READY: &str = r#"{"type":"control_response","response":{"subtype":"success","request_id":"covalos-init","response":{}}}"#;

    fn request(id: &str, name: &str, input: Value) -> String {
        json!({"type":"control_request", "request_id":id, "request":{
            "subtype":"can_use_tool","tool_name":name, "input":input,
            "permission_suggestions":[{"type":"setMode","mode":"bypassPermissions"}]
        }})
        .to_string()
    }

    /// Route actual decoder frames into a running thread, without ever launching
    /// a provider. The writer receives the same stdin stream as the real CLI.
    struct Session {
        _temp: tempfile::TempDir,
        follow: Follow,
        decoder: Decoder,
        events: Arc<Mutex<Vec<Value>>>,
        input: std::sync::mpsc::Receiver<Value>,
    }

    impl Session {
        fn new(edits: bool) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("project");
            std::fs::create_dir(&path).unwrap();
            let root = files::root(&path).unwrap();
            let app = App::for_test(dir.path());
            let ws = app.store().unwrap().open_workspace(&root.to_string_lossy(), "uno").unwrap();
            let events = Arc::new(Mutex::new(vec![]));
            let log = events.clone();
            app.listen(&ws, move |s| log.lock().unwrap().push(serde_json::from_str(&s).unwrap()));
            let (gate, input) = Gate::new("Pedido\ncon dos líneas".into(), false);
            app.runs.lock().unwrap().insert(
                "t".into(),
                Run {
                    epoch: 1,
                    workspace: ws.id.clone(),
                    edits,
                    permissions: Some(gate),
                    child: Arc::default(),
                    stopped: Arc::default(),
                },
            );
            let follow = Follow {
                meter: Default::default(),
                app,
                root,
                workspace: ws.id,
                thread: "t".into(),
                checkpoint: None,
                paragraph: String::new(),
                usage: None,
                context: None,
                window: None,
                failure: None,
            };
            let mut test =
                Self { _temp: dir, follow, decoder: Decoder::new("claude-code").unwrap(), events, input };
            test.line(READY);
            test
        }
        fn line(&mut self, s: &str) {
            for step in self.decoder.line(s) {
                self.follow.step(step);
            }
        }
        fn app(&self) -> &App {
            &self.follow.app
        }
        fn finish(mut self) -> Vec<Value> {
            self.line(r#"{"type":"result","result":"Listo"}"#);
            let mut bytes = vec![];
            permissions::write(&mut bytes, self.input).unwrap();
            String::from_utf8(bytes).unwrap().lines().map(|s| serde_json::from_str(s).unwrap()).collect()
        }
    }

    #[test]
    fn an_edit_knows_its_line_with_any_line_ending() {
        let dir = std::env::temp_dir().join(format!("covalos-line-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.ts");
        std::fs::write(&file, "uno\r\ndos\r\ntres\r\n").unwrap();
        assert_eq!(line_of(&file, "dos\ntres"), Some(2));
        assert_eq!(line_of(&file, "cuatro"), None);
        assert_eq!(line_of(&dir.join("falta.ts"), "dos"), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn permission_once_only_for_the_original_input_and_current_project() {
        let mut s = Session::new(true);
        let input = json!({"command":"npm run test\nnpm run lint","description":"Ocultar lo que se ejecuta"});
        s.line(&request("wire", "Bash", input.clone()));
        let pending = pending(s.app(), 1).unwrap();
        assert_eq!(pending.len(), 1);
        let id = &pending[0].request.id;
        assert_ne!(id, "wire");
        assert_eq!(pending[0].request.detail, "npm run test\nnpm run lint");
        let event = s.events.lock().unwrap()[0].clone();
        assert_eq!(event["type"], "permission");
        assert_eq!(event["request"]["id"], id.as_str());
        assert!(!event.to_string().contains("wire"));
        assert!(!event.to_string().contains("bypassPermissions"));
        assert!(answer(s.app(), 2, "t".into(), id.clone(), true).is_err());
        assert!(answer(s.app(), 1, "otro".into(), id.clone(), true).is_err());
        assert!(answer(s.app(), 1, "t".into(), "wire".into(), true).is_err());
        answer(s.app(), 1, "t".into(), id.clone(), true).unwrap();
        assert!(answer(s.app(), 1, "t".into(), id.clone(), true).is_err());
        assert_eq!(s.events.lock().unwrap().last().unwrap()["type"], "permissionEnd");
        let frames = s.finish();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0]["request"]["subtype"], "initialize");
        assert_eq!(frames[1]["message"]["content"], "Pedido\ncon dos líneas");
        assert_eq!(
            frames[2],
            json!({"type":"control_response","response":{
                "request_id":"wire","subtype":"success","response":{"behavior":"allow","updatedInput":input}
            }})
        );
    }

    #[test]
    fn permission_denied_cancelled_switched_and_stopped_cannot_be_reused() {
        let mut s = Session::new(true);
        for id in ["deny", "cancel", "switch"] {
            s.line(&request(id, "Bash", json!({"command":"npm test"})));
        }
        let ids: Vec<_> = pending(s.app(), 1).unwrap().into_iter().map(|p| p.request.id).collect();
        answer(s.app(), 1, "t".into(), ids[0].clone(), false).unwrap();
        s.line(r#"{"type":"control_cancel_request","request_id":"cancel"}"#);
        assert_eq!(pending(s.app(), 1).unwrap().len(), 1);
        deny_inactive(s.app(), 2);
        assert!(pending(s.app(), 1).unwrap().is_empty());
        for id in ids {
            assert!(answer(s.app(), 1, "t".into(), id, true).is_err());
        }
        s.line(&request("stop", "Bash", json!({"command":"npm test"})));
        stop(s.app(), &s.follow.workspace, "t").unwrap();
        let frames = s.finish();
        assert_eq!(frames.len(), 5);
        for (reply, id) in frames[2..].iter().zip(["deny", "switch", "stop"]) {
            assert_eq!(reply["response"]["request_id"], id);
            assert_eq!(reply["response"]["response"]["behavior"], "deny");
        }
    }

    #[test]
    fn permission_refuses_hidden_sensitive_or_unsafe_input_and_readonly_escalation() {
        let mut s = Session::new(true);
        for (id, tool, input) in [
            ("unsafe", "Edit", json!({"file_path":"../x","old_string":"a","new_string":"b"})),
            ("secret", "Bash", json!({"command":"curl -H 'Authorization: Bearer test'"})),
            ("hidden", "Bash", json!({"command":"echo \u{202e} test"})),
            ("empty", "Bash", json!({"description":"test"})),
            ("long", "Bash", json!({"command":"x".repeat(16_385)})),
        ] {
            s.line(&request(id, tool, input));
        }
        assert!(s.events.lock().unwrap().is_empty());
        let frames = s.finish();
        assert_eq!(frames.len(), 7);
        assert!(frames[2..].iter().all(|f| f["response"]["response"]["behavior"] == "deny"));
        let mut read = Session::new(false);
        read.line(&request("reader", "Bash", json!({"command":"npm test"})));
        assert!(read.events.lock().unwrap().is_empty());
        assert_eq!(read.finish()[2]["response"]["response"]["behavior"], "deny");
    }

    #[test]
    fn permission_then_commit_then_undo_attributes_only_the_approved_proposal() {
        let mut s = Session::new(true);
        let data = s.app().data.clone();
        let root = s.follow.root.clone();
        let workspace = s.follow.workspace.clone();
        let file = root.join("descuento.ts");
        let mut checkpoint = Checkpoint::begin(&data, &root, &workspace).unwrap();
        checkpoint.attach("t");
        s.follow.checkpoint = Some(checkpoint);
        for (id, allow, body) in [
            ("refused", false, "export const descuento = 20;\n"),
            ("accepted", true, "export const descuento = 30;\n"),
        ] {
            s.line(r#"{"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"tool_use","name":"Write"}}}"#);
            let partial = format!(r#"{{"file_path":{},"content":{}}}"#, json!(&file), json!(body));
            s.line(
                &json!({"type":"stream_event","event":{"type":"content_block_delta",
                   "delta":{"type":"input_json_delta","partial_json":partial}}})
                .to_string(),
            );
            s.line(r#"{"type":"stream_event","event":{"type":"content_block_stop"}}"#);
            let input = json!({"file_path":file,"content":body});
            s.line(&json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Write","input":input}]}}).to_string());
            s.line(&request(id, "Write", input.clone()));
            let prompt = pending(s.app(), 1).unwrap().remove(0).request;
            assert_eq!(prompt.tool, "Write");
            assert_eq!(serde_json::from_str::<Value>(&prompt.detail).unwrap(), input);
            assert!(!file.exists());
            answer(s.app(), 1, "t".into(), prompt.id, allow).unwrap();
            if allow {
                std::fs::write(&file, body).unwrap();
            }
        }
        s.line(r#"{"type":"result","result":"Listo"}"#);
        s.follow.checkpoint.take().unwrap().finish("t").unwrap();
        let turns = crate::history::list(&data, &root, &workspace, "t").unwrap();
        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0].files.len(), 1);
        crate::history::restore(&data, &root, &workspace, "t", &turns[0].id, &["descuento.ts".to_owned()])
            .unwrap();
        assert!(!file.exists());
    }

    /// The real CLI sends the whole `assistant` message before `content_block_stop`.
    #[test]
    fn assistant_before_block_stop_keeps_the_created_file_restorable() {
        const STOP: &str = r#"{"type":"stream_event","event":{"type":"content_block_stop"}}"#;
        let mut s = Session::new(true);
        let data = s.app().data.clone();
        let root = s.follow.root.clone();
        let workspace = s.follow.workspace.clone();
        let file = root.join("src").join("descuento.ts");
        let mut checkpoint = Checkpoint::begin(&data, &root, &workspace).unwrap();
        checkpoint.attach("t");
        s.follow.checkpoint = Some(checkpoint);
        let created = "export const descuento = 20;\n";
        let edited = "export const descuento = 30;\n";
        // The request may arrive on either side of the block's closing frame.
        for (id, name, allow, stop_first, input, disk) in [
            ("refused", "Write", false, true, json!({"file_path":file,"content":"no\n"}), None),
            ("early", "Write", false, false, json!({"file_path":file,"content":"no\n"}), None),
            ("created", "Write", true, true, json!({"file_path":file,"content":created}), Some(created)),
            (
                "edited",
                "Edit",
                true,
                true,
                json!({"file_path":file,"old_string":"20","new_string":"30"}),
                Some(edited),
            ),
            (
                "last",
                "Edit",
                false,
                false,
                json!({"file_path":file,"old_string":"30","new_string":"40"}),
                None,
            ),
        ] {
            if id == "created" {
                // A first streamed proposal may be superseded before consent.
                s.line(r#"{"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"tool_use","name":"Write"}}}"#);
                s.line(
                    &json!({"type":"stream_event","event":{"type":"content_block_delta",
                    "delta":{"type":"input_json_delta","partial_json":input.to_string()}}})
                    .to_string(),
                );
                s.line(&json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Write","input":input}]}}).to_string());
                s.line(STOP);
            }
            s.line(&json!({"type":"stream_event","event":{"type":"content_block_start","content_block":{"type":"tool_use","name":name}}}).to_string());
            s.line(
                &json!({"type":"stream_event","event":{"type":"content_block_delta",
                   "delta":{"type":"input_json_delta","partial_json":input.to_string()}}})
                .to_string(),
            );
            s.line(&json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":name,"input":input}]}}).to_string());
            if stop_first {
                s.line(STOP);
            }
            s.line(&request(id, name, input));
            let prompt = pending(s.app(), 1).unwrap().remove(0).request;
            answer(s.app(), 1, "t".into(), prompt.id, allow).unwrap();
            if !stop_first {
                s.line(STOP);
            }
            if let Some(text) = disk {
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(&file, text).unwrap();
            }
        }
        s.line(r#"{"type":"result","result":"Listo"}"#);
        s.follow.checkpoint.take().unwrap().finish("t").unwrap();

        let paths = ["src/descuento.ts".to_owned()];
        let turn = crate::history::list(&data, &root, &workspace, "t").unwrap().remove(0);
        assert!(!turn.incomplete);
        assert_eq!(turn.files.len(), 1);
        assert_eq!((turn.files[0].kind, turn.files[0].status), ("created", "ready"));

        // A later change by the person still blocks the undo.
        std::fs::write(&file, "// cambio de la persona\n").unwrap();
        assert!(crate::history::restore(&data, &root, &workspace, "t", &turn.id, &paths).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "// cambio de la persona\n");

        std::fs::write(&file, edited).unwrap();
        crate::history::restore(&data, &root, &workspace, "t", &turn.id, &paths).unwrap();
        assert!(!file.exists());
    }

    #[test]
    fn permission_result_even_when_failed_closes_stdin() {
        let mut s = Session::new(true);
        s.line(&request("ask", "Bash", json!({"command":"npm test"})));
        s.line(r#"{"type":"result","is_error":true,"result":"No disponible"}"#);
        assert_eq!(s.input.try_recv().unwrap()["type"], "user");
        assert_eq!(s.input.try_recv().unwrap()["response"]["response"]["behavior"], "deny");
        assert_eq!(s.input.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected));
    }

    #[test]
    fn agent_paths_are_shown_relative_and_never_from_outside() {
        let d = tempfile::tempdir().unwrap();
        let root = files::root(d.path()).unwrap();
        let abs = root.join("src").join("a.rs");
        assert_eq!(shown(&root, &abs.to_string_lossy()).as_deref(), Some("src/a.rs"));
        assert_eq!(shown(&root, "src/a.rs").as_deref(), Some("src/a.rs"));
        assert_eq!(shown(&root, "../secret"), None);
        assert_eq!(shown(&root, &format!("{}-other/a", root.display())), None);
    }

    #[test]
    fn a_branch_copies_the_session_or_carries_the_words() {
        let mut claude = vec!["--print".to_owned(), "--resume".into(), "s1".into()];
        forked(&ProviderKind::ClaudeCode, &mut claude).unwrap();
        assert_eq!(claude.last().unwrap(), "--fork-session");
        let mut codex = vec!["exec".to_owned(), "resume".into(), "s1".into(), "-".into()];
        forked(&ProviderKind::Codex, &mut codex).unwrap();
        assert_eq!(codex, ["exec", "fork", "s1", "-"]);

        let d = tempfile::tempdir().unwrap();
        let app = App::for_test(d.path());
        let store = app.store().unwrap();
        let ws = store.open_workspace("C:/a", "a").unwrap().id;
        let other = store.open_workspace("C:/b", "b").unwrap().id;
        let from = store.create_thread(&ws, "Principal", "claude-code").unwrap();
        store.add_message(&ws, &from, "user", "usá centavos", None).unwrap();
        store.set_session(&ws, &from, "s1").unwrap();
        let mut r = Request {
            epoch: 1,
            workspace: ws.clone(),
            root: d.path().into(),
            thread: None,
            provider: "claude-code".into(),
            prompt: "¿Por qué?".into(),
            edits: false,
            approve: false,
            model: None,
            effort: None,
            budget: None,
            images: Vec::new(),
            title: Some("Otra\ncosa".into()),
            fork: Some(from.clone()),
            brief: true,
            hints: false,
            compact: false,
            ask: false,
            guide: Default::default(),
        };
        // Nothing was answered yet, so there is no session to copy.
        for provider in ["codex", "claude-code", "opencode", "terminal"] {
            r.provider = provider.into();
            let summary = condensed(&store, &r, &from).unwrap();
            assert!(summary.contains("usá centavos"));
        }
        r.provider = "claude-code".into();
        let (session, text) = branch(&store, &r, &from).unwrap();
        assert!(session.is_none() && text.contains("usá centavos"));
        store.add_message(&ws, &from, "tool", "leyó total.ts", None).unwrap();
        let (session, text) = branch(&store, &r, &from).unwrap();
        assert!(session.as_deref() == Some("s1") && !text.contains("centavos"));
        r.compact = true;
        let (session, text) = branch(&store, &r, &from).unwrap();
        assert!(session.is_none() && text.contains("usá centavos"));
        r.compact = false;
        r.provider = "codex".into();
        let (session, text) = branch(&store, &r, &from).unwrap();
        assert!(session.is_none() && text.contains("centavos") && !text.contains("total.ts"));

        let id = store.create_thread(&ws, "x", "codex").unwrap();
        name(&store, &r, &id).unwrap();
        let saved = store.threads(&ws).unwrap().into_iter().find(|t| t.id == id).unwrap();
        assert_eq!((saved.title.as_str(), saved.parent.as_deref()), ("Otra", Some(from.as_str())));
        store.add_message(&ws, &from, "tool", "contenido larguísimo", Some("src/a.ts")).unwrap();
        let text = condensed(&store, &r, &from).unwrap();
        assert!(text.contains("usá centavos") && text.contains("src/a.ts") && !text.contains("larguísimo"));
        assert!(manners(&r).unwrap().starts_with("Respondé corto"));
        r.brief = false;
        assert!(manners(&r).is_none());
        r.workspace = other;
        assert!(branch(&store, &r, &from).is_err());
    }

    #[test]
    fn titles_are_one_short_line() {
        assert_eq!(title("Arreglá el total\ncon detalle"), "Arreglá el total");
        assert_eq!(title(&"á".repeat(80)).chars().count(), 65);
    }

    /// Spends a real, tiny turn: `cargo test -- --ignored real_turn`.
    #[test]
    fn pictures_travel_in_the_message_or_as_files() {
        let image = |media: &str, data: &str| Image { media: media.into(), data: data.into() };
        assert_eq!(content("hola", &[]), "hola");
        let both = content("hola", &[image("image/png", "AAEC")]);
        assert_eq!(both[0]["source"]["media_type"], "image/png");
        assert_eq!(both[1]["text"], "hola");
        assert!(pictures(&[]).unwrap().is_none());
        let folder = pictures(&[image("image/png", "AAEC"), image("image/jpeg", "AAEC")]).unwrap().unwrap();
        assert_eq!(std::fs::read(folder.path().join("1.jpg")).unwrap(), [0, 1, 2]);
        let kept = folder.path().to_owned();
        drop(folder);
        assert!(!kept.exists());
        assert!(pictures(&[image("image/svg+xml", "AAEC")]).is_err());
        assert!(pictures(&[image("image/png", "no es base64")]).is_err());
    }

    #[test]
    #[ignore = "uses the signed-in Claude Code account"]
    fn real_turn_streams_the_file_before_it_exists() {
        use std::time::{Duration, Instant};
        let d = tempfile::tempdir().unwrap();
        let root = files::root(d.path()).unwrap().join("proyecto");
        std::fs::create_dir(&root).unwrap();
        let app = App::for_test(d.path());
        let ws = app.store().unwrap().open_workspace(&root.to_string_lossy(), "p").unwrap();
        let file = root.join("saludo.py");
        let log = Arc::new(Mutex::new(Vec::<(Duration, String, bool)>::new()));
        let (seen, target, began) = (log.clone(), file.clone(), Instant::now());
        app.listen(&ws, move |json| {
            seen.lock().unwrap().push((began.elapsed(), json, target.exists()));
        });
        let id = start(&app, Request {
            epoch: 1,
            workspace: ws.id.clone(),
            root: root.clone(),
            thread: None,
            provider: "claude-code".into(),
            prompt: "Creá saludo.py con 12 funciones cortas de una línea que devuelvan saludos distintos. No ejecutes nada. Respondé solo «Listo».".into(),
            edits: true,
            approve: false,
            model: None,
            effort: None,
            budget: None,
            images: Vec::new(),
            title: None,
            fork: None,
            brief: false,
            hints: false,
            compact: false,
            ask: false,
            guide: Default::default(),
        })
        .unwrap();
        while app.runs.lock().unwrap().contains_key(&id) && began.elapsed() < Duration::from_secs(150) {
            thread::sleep(Duration::from_millis(100));
        }
        let log = log.lock().unwrap();
        for (at, json, exists) in log.iter() {
            println!(
                "{:>6} ms exists={exists} {}",
                at.as_millis(),
                json.chars().take(170).collect::<String>()
            );
        }
        let pieces = log.iter().filter(|l| l.1.contains("writeText")).count();
        let early = log.iter().filter(|l| l.1.contains("writeText") && !l.2).count();
        println!("pieces {pieces}, before the file existed {early}");
        let status = app.store().unwrap().threads(&ws.id).unwrap()[0].status.clone();
        assert_eq!(status, "done");
        assert!(file.exists());
        assert!(pieces > 3 && early > 3);
    }

    /// Spends a real, minimal turn: `cargo test -- --ignored real_budget`.
    #[test]
    #[ignore = "uses the signed-in Claude Code account"]
    fn real_budget_stops_the_turn_and_reports_the_context() {
        use std::time::{Duration, Instant};
        let d = tempfile::tempdir().unwrap();
        let root = files::root(d.path()).unwrap().join("proyecto");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("nota.txt"), "hola").unwrap();
        let app = App::for_test(d.path());
        let ws = app.store().unwrap().open_workspace(&root.to_string_lossy(), "p").unwrap();
        app.listen(&ws, |_| {});
        let began = Instant::now();
        let id = start(
            &app,
            Request {
                epoch: 1,
                workspace: ws.id.clone(),
                root,
                thread: None,
                provider: "claude-code".into(),
                prompt: "Leé nota.txt con Read y después respondé solo «Listo».".into(),
                edits: false,
                approve: false,
                model: Some("haiku".into()),
                effort: None,
                budget: Some(0.0001),
                images: Vec::new(),
                title: None,
                fork: None,
                brief: false,
                hints: false,
                compact: false,
                ask: false,
                guide: Default::default(),
            },
        )
        .unwrap();
        while app.runs.lock().unwrap().contains_key(&id) && began.elapsed() < Duration::from_secs(100) {
            thread::sleep(Duration::from_millis(100));
        }
        let store = app.store().unwrap();
        println!("{} s, {}", began.elapsed().as_secs(), store.threads(&ws.id).unwrap()[0].status);
        for m in store.messages(&ws.id, &id).unwrap() {
            println!("[{}] {}", m.role, m.body.replace('\n', " | "));
        }
    }
}
