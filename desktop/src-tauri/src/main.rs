#![cfg_attr(not(test), windows_subsystem = "windows")]

#[cfg(all(feature = "hosted-production", any(feature = "hosted-preview", feature = "local-simulation")))]
compile_error!("hosted-production must be built on its own");
#[cfg(all(feature = "hosted-preview", feature = "local-simulation"))]
compile_error!("hosted-preview cannot be combined with local-simulation or qa");

mod agent;
mod changes;
mod checks;
mod files;
mod ghost;
mod graph;
mod history;
mod lang;
mod link;
mod models;
mod permissions;
mod projects;
mod search;
mod spotify;
mod store;
mod stream;
mod terminal;
mod tree;
mod usage;
mod web;
mod workspace_bridge;

use notify::{RecursiveMode, Watcher};
use serde::Serialize;
use std::{
    collections::{BTreeSet, HashMap},
    ops::Deref,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
use store::{Elsewhere, Message, Response, Store, Thread, Workspace};
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder, ipc::Channel};

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    Permission {
        thread: String,
        request: permissions::Prompt,
    },
    PermissionEnd {
        thread: String,
        id: String,
    },
    Status {
        thread: String,
        status: &'static str,
        edited: Vec<String>,
    },
    Text {
        thread: String,
        text: String,
    },
    Message {
        thread: String,
        message: Message,
    },
    Write {
        thread: String,
        path: String,
        old: Option<String>,
    },
    WriteText {
        thread: String,
        text: String,
    },
    WriteEnd {
        thread: String,
    },
    Files {
        paths: Vec<String>,
    },
    /// A covalos:// link asked to see one Marketplace item.
    Install {
        extension: String,
    },
}
#[derive(Clone, Serialize)]
struct Envelope {
    epoch: u32,
    #[serde(flatten)]
    event: Event,
}

struct Open {
    epoch: u32,
    id: String,
    root: PathBuf,
    _watcher: Option<notify::RecommendedWatcher>,
}
pub struct Inner {
    store: Mutex<Store>,
    open: Mutex<Option<Open>>,
    sink: Mutex<Option<Channel<Envelope>>>,
    pub runs: Mutex<HashMap<String, agent::Run>>,
    pub models: Mutex<HashMap<String, Vec<models::Model>>>,
    pub data: PathBuf,
    unsaved: AtomicBool,
    terminal: terminal::Terminal,
    search: search::Search,
    checks: checks::Checks,
    guidance: agent::guide::Memory,
}
#[derive(Clone)]
pub struct App(Arc<Inner>);
impl Deref for App {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}
impl App {
    #[cfg(test)]
    pub fn for_test(data: &std::path::Path) -> Self {
        Self(Arc::new(Inner {
            store: Mutex::new(Store::open(&data.join("test.db")).unwrap()),
            open: Mutex::default(),
            sink: Mutex::default(),
            runs: Mutex::default(),
            models: Mutex::default(),
            data: data.to_owned(),
            unsaved: AtomicBool::new(false),
            terminal: terminal::Terminal::default(),
            search: search::Search::default(),
            checks: checks::Checks::default(),
            guidance: agent::guide::Memory::default(),
        }))
    }
    #[cfg(test)]
    pub fn listen(&self, ws: &Workspace, on: impl Fn(String) + Send + Sync + 'static) {
        *self.open.lock().unwrap() =
            Some(Open { epoch: 1, id: ws.id.clone(), root: PathBuf::from(&ws.path), _watcher: None });
        *self.sink.lock().unwrap() = Some(Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Json(json) = body {
                on(json);
            }
            Ok(())
        }));
    }
    pub fn store(&self) -> Response<MutexGuard<'_, Store>> {
        Ok(self.store.lock().unwrap_or_else(PoisonError::into_inner))
    }
    /// The page names the project it is showing. A late call for another one is refused.
    fn at(&self, epoch: u32) -> Response<(String, PathBuf)> {
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.as_ref()
            .filter(|o| o.epoch == epoch)
            .map(|o| (o.id.clone(), o.root.clone()))
            .ok_or_else(|| "stale".into())
    }
    pub fn emit(&self, workspace: &str, mut event: Event) {
        let epoch = {
            let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            // The list shows every project, so it hears about tasks that end in another one.
            let listed = matches!(event, Event::Status { .. });
            if let Event::Status { edited, .. } = &mut event
                && open.as_ref().is_none_or(|o| o.id != workspace)
            {
                edited.clear();
            }
            open.as_ref().filter(|o| listed || o.id == workspace).map(|o| o.epoch)
        };
        if let Some(epoch) = epoch
            && let Some(sink) = &*self.sink.lock().unwrap_or_else(PoisonError::into_inner)
        {
            let _ = sink.send(Envelope { epoch, event });
        }
    }
    fn enter(&self, ws: Workspace) -> Response<View> {
        let root = files::root(ws.path.as_ref())?;
        let watcher = self.watch(&ws.id, &root);
        let live = watcher.is_some();
        let epoch = {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            let epoch = open.as_ref().map_or(1, |o| o.epoch + 1);
            *open = Some(Open { epoch, id: ws.id.clone(), root, _watcher: watcher });
            epoch
        };
        agent::deny_inactive(self, epoch);
        self.terminal.leave(epoch);
        self.checks.stop();
        let (threads, others) = {
            let store = self.store()?;
            (store.threads(&ws.id)?, store.elsewhere(&ws.id)?)
        };
        Ok(View { epoch, workspace: ws, threads, others, live })
    }
    fn watch(&self, id: &str, root: &std::path::Path) -> Option<notify::RecommendedWatcher> {
        let (tx, rx) = mpsc::channel::<PathBuf>();
        let mut watcher = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
            for path in e.into_iter().filter(|e| !e.kind.is_access()).flat_map(|e| e.paths) {
                let _ = tx.send(path);
            }
        })
        .ok()?;
        watcher.watch(root, RecursiveMode::Recursive).ok()?;
        let (app, id, root) = (self.clone(), id.to_owned(), root.to_owned());
        std::thread::spawn(move || {
            while let Ok(first) = rx.recv() {
                // One save is several notifications; group them.
                let mut paths = BTreeSet::from([first]);
                while let Ok(next) = rx.recv_timeout(Duration::from_millis(60)) {
                    paths.insert(next);
                    if paths.len() > 400 {
                        break;
                    }
                }
                let paths: Vec<String> = paths
                    .iter()
                    .filter_map(|p| files::relative(&root, p))
                    .filter(|p| !p.contains(".covalos-"))
                    .filter(|p| !files::noisy(p) || p == ".git/HEAD" || p == ".git/index")
                    .collect();
                if !paths.is_empty() {
                    app.guidance.invalidate();
                    app.emit(&id, Event::Files { paths });
                }
            }
        });
        Some(watcher)
    }
}

#[derive(Serialize)]
struct View {
    epoch: u32,
    workspace: Workspace,
    threads: Vec<Thread>,
    others: Vec<Elsewhere>,
    /// False when the folder cannot be watched, for example on some network drives.
    live: bool,
}
#[derive(Serialize)]
struct Boot {
    version: &'static str,
    providers: Vec<agent::Provider>,
    recent: Vec<Workspace>,
    view: Option<View>,
}

#[tauri::command(async)]
fn boot(app: State<'_, App>) -> Response<Boot> {
    #[cfg(feature = "qa")]
    if let Some(path) = std::env::var_os("COVALOS_QA_OPEN") {
        let root = files::root(path.as_ref())?;
        app.store()?.open_workspace(&root.to_string_lossy(), "prueba")?;
    }
    let recent = app.store()?.recent()?;
    let view = recent.first().cloned().and_then(|ws| app.enter(ws).ok());
    Ok(Boot {
        version: env!("CARGO_PKG_VERSION"),
        providers: agent::workspace_turn::providers(),
        recent,
        view,
    })
}
#[tauri::command]
fn subscribe(app: State<'_, App>, links: State<'_, link::Pending>, channel: Channel<Envelope>) {
    *app.sink.lock().unwrap_or_else(PoisonError::into_inner) = Some(channel);
    // A link that started the app waits until the window can hear it.
    link::deliver(&app, &links);
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum WindowAction {
    Drag,
    Minimize,
    Toggle,
    Close,
    State,
    Attention,
}

#[tauri::command]
fn window_action(window: tauri::WebviewWindow, action: WindowAction) -> Response<bool> {
    if window.label() != "main" {
        return Err("Ventana desconocida".into());
    }
    let run = || -> tauri::Result<bool> {
        match action {
            WindowAction::Drag => window.start_dragging()?,
            // Blinks in the taskbar. It does not bring the window forward.
            WindowAction::Attention => {
                window.request_user_attention(Some(tauri::UserAttentionType::Informational))?;
            }
            WindowAction::Minimize => window.minimize()?,
            WindowAction::Toggle if window.is_maximized()? => window.unmaximize()?,
            WindowAction::Toggle => window.maximize()?,
            // close() passes through CloseRequested, including the unsaved/running guard.
            WindowAction::Close => {
                window.close()?;
                return Ok(false);
            }
            WindowAction::State => {}
        }
        window.is_maximized()
    };
    run().map_err(|e| e.to_string())
}

/// The page reports unsaved edits so closing the window can ask first.
#[tauri::command]
fn guard(app: State<'_, App>, dirty: bool) {
    app.unsaved.store(dirty, Ordering::Release);
}
/// What would be lost by closing now, in the person's words.
fn at_risk(app: &App) -> Option<&'static str> {
    let running = !app.runs.lock().unwrap_or_else(PoisonError::into_inner).is_empty();
    match (app.unsaved.load(Ordering::Acquire), running) {
        (true, true) => Some(lang::pick(
            "Hay archivos sin guardar y Luma todavía está trabajando.",
            "There are unsaved files and Luma is still working.",
        )),
        (true, false) => Some(lang::pick("Hay archivos sin guardar.", "There are unsaved files.")),
        (false, true) => Some(lang::pick(
            "Luma todavía está trabajando. Si cerrás, la tarea se detiene.",
            "Luma is still working. Closing stops the task.",
        )),
        _ => None,
    }
}
fn on_close(window: &tauri::Window, event: &tauri::WindowEvent) {
    // A test window must never hold the keyboard: leaving at once hands it back.
    #[cfg(feature = "qa")]
    if matches!(event, tauri::WindowEvent::Focused(true)) {
        eprintln!("la ventana de prueba recibió el foco");
        std::process::exit(3);
    }
    if matches!(event, tauri::WindowEvent::Destroyed) {
        window.state::<App>().terminal.leave(0);
        window.state::<App>().checks.stop();
        return;
    }
    let tauri::WindowEvent::CloseRequested { api, .. } = event else { return };
    let Some(risk) = at_risk(&window.state::<App>()) else { return };
    api.prevent_close();
    let window = window.clone();
    tauri::async_runtime::spawn(async move {
        let close = lang::pick("Cerrar igual", "Close anyway");
        let answer = rfd::AsyncMessageDialog::new()
            .set_title(lang::pick("¿Cerrar Covalos?", "Close Covalos?"))
            .set_description(risk)
            .set_level(rfd::MessageLevel::Warning)
            .set_buttons(rfd::MessageButtons::OkCancelCustom(
                close.into(),
                lang::pick("Volver", "Go back").into(),
            ))
            .set_parent(&window)
            .show()
            .await;
        if matches!(answer, rfd::MessageDialogResult::Ok)
            || answer == rfd::MessageDialogResult::Custom(close.into())
        {
            agent::deny_inactive(&window.state::<App>(), 0);
            let _ = window.destroy();
        }
    });
}
#[tauri::command]
async fn workspace_pick(app: State<'_, App>, window: tauri::WebviewWindow) -> Response<Option<View>> {
    let picked = rfd::AsyncFileDialog::new()
        .set_title(lang::pick("Abrir proyecto", "Open project"))
        .set_parent(&window)
        .pick_folder()
        .await;
    let Some(folder) = picked else { return Ok(None) };
    let root = files::root(folder.path())?;
    let name =
        root.file_name().map_or_else(|| root.display().to_string(), |n| n.to_string_lossy().into_owned());
    let ws = app.store()?.open_workspace(&root.to_string_lossy(), &name)?;
    app.enter(ws).map(Some)
}
#[tauri::command(async)]
fn workspace_select(app: State<'_, App>, id: String) -> Response<View> {
    let ws = {
        let store = app.store()?;
        let ws = store.workspace(&id)?;
        files::root(ws.path.as_ref())?;
        store.open_workspace(&ws.path, &ws.name)?
    };
    app.enter(ws)
}
#[tauri::command(async)]
fn files_list(app: State<'_, App>, epoch: u32, dir: String) -> Response<Vec<files::Entry>> {
    files::list(&app.at(epoch)?.1, &dir)
}
#[tauri::command(async)]
fn tree_apply(app: State<'_, App>, epoch: u32, action: tree::Action) -> Response<()> {
    let (_, root) = app.at(epoch)?;
    tree::apply(&root, action)
}
#[tauri::command(async)]
fn files_index(app: State<'_, App>, epoch: u32) -> Response<Vec<String>> {
    Ok(files::index(&app.at(epoch)?.1))
}
#[tauri::command(async)]
fn file_read(app: State<'_, App>, epoch: u32, path: String) -> Response<files::Document> {
    files::read(&app.at(epoch)?.1, &path)
}
#[tauri::command(async)]
fn file_save(app: State<'_, App>, epoch: u32, path: String, text: String, base: String) -> Response<String> {
    files::save(&app.at(epoch)?.1, &path, &text, &base)
}
#[tauri::command(async)]
fn changes_list(app: State<'_, App>, epoch: u32) -> Response<changes::Changes> {
    changes::list(&app.at(epoch)?.1)
}
#[tauri::command(async)]
fn change_base(app: State<'_, App>, epoch: u32, path: String) -> Response<String> {
    changes::base(&app.at(epoch)?.1, &path)
}
#[tauri::command(async)]
fn thread_messages(app: State<'_, App>, epoch: u32, thread: String) -> Response<Vec<Message>> {
    app.store()?.messages(&app.at(epoch)?.0, &thread)
}
#[tauri::command(async)]
fn thread_asked(app: State<'_, App>, epoch: u32) -> Response<Vec<String>> {
    app.store()?.asked(&app.at(epoch)?.0)
}
#[tauri::command(async)]
fn thread_delete(app: State<'_, App>, epoch: u32, thread: String) -> Response<()> {
    let (ws, _) = app.at(epoch)?;
    if app.runs.lock().unwrap_or_else(PoisonError::into_inner).contains_key(&thread) {
        return Err("Detené la tarea antes de borrarla.".into());
    }
    app.store()?.thread_origin(&ws, &thread)?;
    history::forget(&app.data, &ws, &thread)?;
    app.store()?.delete_thread(&ws, &thread)
}
#[tauri::command(async)]
fn history_list(app: State<'_, App>, epoch: u32, thread: String) -> Response<Vec<history::Turn>> {
    let (ws, root) = app.at(epoch)?;
    app.store()?.thread_origin(&ws, &thread)?;
    history::list(&app.data, &root, &ws, &thread)
}
#[tauri::command(async)]
fn history_preview(
    app: State<'_, App>,
    epoch: u32,
    thread: String,
    turn: String,
    path: String,
) -> Response<history::Preview> {
    let (ws, root) = app.at(epoch)?;
    app.store()?.thread_origin(&ws, &thread)?;
    history::preview(&app.data, &root, &ws, &thread, &turn, &path)
}
fn with_restore<T>(
    app: &App,
    epoch: u32,
    thread: &str,
    restore: impl FnOnce(&std::path::Path, &str) -> Response<T>,
) -> Response<T> {
    let (ws, root) = app.at(epoch)?;
    app.store()?.thread_origin(&ws, thread)?;
    // Serialize the preflight check and restore against starting a new editing turn.
    let runs = app.runs.lock().unwrap_or_else(PoisonError::into_inner);
    if runs.values().any(|r| r.workspace == ws && r.edits) {
        return Err("Esperá a que Luma termine de editar antes de restaurar.".into());
    }
    app.at(epoch)?;
    restore(&root, &ws)
}
#[tauri::command(async)]
fn history_restore(
    app: State<'_, App>,
    epoch: u32,
    thread: String,
    turn: String,
    paths: Vec<String>,
) -> Response<()> {
    with_restore(&app, epoch, &thread, |root, ws| {
        history::restore(&app.data, root, ws, &thread, &turn, &paths)
    })
}
#[tauri::command(async)]
fn history_restore_lines(
    app: State<'_, App>,
    epoch: u32,
    thread: String,
    turn: String,
    path: String,
    revision: String,
    lines: Vec<usize>,
) -> Response<()> {
    with_restore(&app, epoch, &thread, |root, ws| {
        history::restore_lines(&app.data, root, ws, &thread, &turn, &path, &revision, &lines)
    })
}
#[tauri::command(async)]
fn replay_list(app: State<'_, App>, epoch: u32, thread: String, turn: String) -> Response<history::Replay> {
    let (ws, root) = app.at(epoch)?;
    app.store()?.thread_origin(&ws, &thread)?;
    history::replay(&app.data, &root, &ws, &thread, &turn)
}
#[tauri::command(async)]
fn replay_frame(
    app: State<'_, App>,
    epoch: u32,
    thread: String,
    turn: String,
    step: usize,
) -> Response<history::Frame> {
    let (ws, root) = app.at(epoch)?;
    app.store()?.thread_origin(&ws, &thread)?;
    history::frame(&app.data, &root, &ws, &thread, &turn, step)
}
#[tauri::command(async)]
fn replay_rewind(
    app: State<'_, App>,
    epoch: u32,
    thread: String,
    turn: String,
    count: usize,
) -> Response<Vec<String>> {
    with_restore(&app, epoch, &thread, |root, ws| history::rewind(&app.data, root, ws, &thread, &turn, count))
}
#[tauri::command(async)]
fn usage_spent(app: State<'_, App>) -> Response<Vec<store::Spent>> {
    app.store()?.spent()
}
#[tauri::command(async)]
fn thread_settle(app: State<'_, App>, epoch: u32, thread: String, settled: bool) -> Response<()> {
    app.store()?.settle(&app.at(epoch)?.0, &thread, settled)
}
#[tauri::command(async)]
fn models_list(app: State<'_, App>, provider: String) -> Response<Vec<models::Model>> {
    models::list(&app, &provider)
}
#[tauri::command(async)]
fn usage_tokens(app: State<'_, App>, refresh: bool) -> Response<Vec<usage::Row>> {
    usage::tokens(&app, refresh)
}
#[tauri::command(async)]
fn usage_quota(app: State<'_, App>, provider: String) -> Response<Option<usage::Quota>> {
    usage::quota(&app, &provider)
}
#[derive(serde::Deserialize)]
struct Task {
    provider: String,
    prompt: String,
    edits: bool,
    #[serde(default)]
    approve: bool,
    model: Option<String>,
    effort: Option<String>,
    budget: Option<f64>,
    #[serde(default)]
    images: Vec<agent::Image>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    fork: Option<String>,
    #[serde(default)]
    brief: bool,
    #[serde(default)]
    hints: bool,
    #[serde(default)]
    compact: bool,
    #[serde(default)]
    ask: bool,
    #[serde(default)]
    guide: agent::guide::Guide,
}
#[tauri::command(async)]
fn turn_start(app: State<'_, App>, epoch: u32, thread: Option<String>, task: Task) -> Response<String> {
    let (workspace, root) = app.at(epoch)?;
    let Task {
        provider,
        prompt,
        edits,
        approve,
        model,
        effort,
        budget,
        images,
        title,
        fork,
        brief,
        hints,
        compact,
        ask,
        guide,
    } = task;
    agent::start(
        &app,
        agent::Request {
            epoch,
            workspace,
            root,
            thread,
            provider,
            prompt,
            edits,
            approve,
            model,
            effort,
            budget,
            images,
            title,
            fork,
            brief,
            hints,
            compact,
            ask,
            guide,
        },
    )
}
#[tauri::command(async)]
fn turn_stop(app: State<'_, App>, epoch: u32, thread: String) -> Response<()> {
    agent::stop(&app, &app.at(epoch)?.0, &thread)
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let builder = tauri::Builder::default();
    // A second launch, such as a clicked link, goes to the open window. QA runs beside it.
    #[cfg(not(feature = "qa"))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }));
    builder
        .plugin(tauri_plugin_deep_link::init())
        .manage(link::Pending::default())
        .manage(Arc::new(workspace_bridge::Runtime::default()))
        .setup(|app| {
            let data = if cfg!(feature = "qa") {
                std::env::current_exe()?.parent().ok_or("Sin carpeta de prueba")?.join("qa-data")
            } else {
                app.path().app_local_data_dir()?.join(if cfg!(feature = "hosted-production") {
                    "production"
                } else if cfg!(feature = "hosted-preview") {
                    "hosted-preview"
                } else if cfg!(feature = "local-simulation") {
                    "simulation"
                } else {
                    "sandbox"
                })
            };
            std::fs::create_dir_all(&data)?;
            app.manage(App(Arc::new(Inner {
                store: Mutex::new(Store::open(&data.join("covalos.db"))?),
                open: Mutex::default(),
                sink: Mutex::default(),
                runs: Mutex::default(),
                models: Mutex::default(),
                data: data.clone(),
                unsaved: AtomicBool::new(false),
                terminal: terminal::Terminal::default(),
                search: search::Search::default(),
                checks: checks::Checks::default(),
                guidance: agent::guide::Memory::default(),
            })));
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Covalos")
                .decorations(false)
                .inner_size(1280.0, 760.0)
                .min_inner_size(700.0, 460.0)
                .disable_drag_drop_handler()
                .background_color(tauri::window::Color(11, 13, 11, 255))
                .data_directory(data.join("webview"))
                .initialization_script_for_all_frames(web::PICKER)
                // The window only ever shows its own files.
                .on_navigation(|url| url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost"));
            // QA opens on a chosen screen and never takes the keyboard.
            #[cfg(feature = "qa")]
            let window = {
                let at = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<f64>().ok());
                match (at("COVALOS_QA_X"), at("COVALOS_QA_Y")) {
                    (Some(x), Some(y)) => window.position(x, y).focused(false).focusable(false),
                    _ => return Err("QA requiere posición y pantalla explícitas".into()),
                }
            };
            #[cfg(not(feature = "qa"))]
            let window = window.center();
            window.build()?;
            link::listen(app.handle());
            Ok(())
        })
        .on_window_event(on_close)
        .manage(projects::Projects::default())
        .invoke_handler(tauri::generate_handler![
            boot,
            projects::project_pick,
            projects::project_create,
            projects::project_cancel,
            projects::github_accounts,
            projects::github_repos,
            projects::cli_updates,
            projects::cli_update,
            subscribe,
            ghost::local_completion,
            ghost::luma_completion,
            search::project_search,
            search::search_cancel,
            checks::checks_list,
            checks::check_run,
            checks::check_stop,
            checks::run_issues,
            web::web_targets,
            terminal::terminal_open,
            terminal::terminal_write,
            terminal::terminal_resize,
            terminal::terminal_close,
            guard,
            history_list,
            history_restore,
            history_preview,
            history_restore_lines,
            replay_list,
            replay_frame,
            replay_rewind,
            usage_spent,
            agent::permission_pending,
            agent::permission_answer,
            tree_apply,
            window_action,
            workspace_pick,
            workspace_select,
            files_list,
            files_index,
            file_read,
            file_save,
            changes_list,
            change_base,
            thread_messages,
            thread_asked,
            thread_delete,
            thread_settle,
            models_list,
            usage_tokens,
            usage_quota,
            spotify::spotify_transport,
            graph::project_graph,
            projects::github_items,
            projects::github_open,
            projects::project_marks,
            workspace_bridge::workspace_action,
            turn_start,
            turn_stop
        ])
        .run(tauri::generate_context!())?;
    Ok(())
}

#[cfg(feature = "qa")]
#[path = "../../tests/stdio_fixture.rs"]
mod stdio_fixture;

fn main() {
    #[cfg(feature = "qa")]
    if std::env::var_os("COVALOS_QA_FIXTURE").is_some()
        && std::env::args().nth(1).as_deref() == Some("--stdio-fixture")
    {
        stdio_fixture::run();
        return;
    }
    if let Err(error) = run() {
        if cfg!(feature = "qa") {
            eprintln!("{error}");
            std::process::exit(1);
        }
        rfd::MessageDialog::new()
            .set_title("Covalos")
            .set_description(format!(
                "{}\n{error}",
                lang::pick("No se pudo iniciar Covalos.", "Covalos couldn't start.")
            ))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}
