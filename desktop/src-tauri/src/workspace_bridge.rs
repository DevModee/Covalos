//! Only main-window IPC adapter. No filesystem root, executable, token, plan
//! or shell fragment is accepted from the webview.
use crate::{App, store::Response};
use covalos_desktop::workspace::{
    arena, commands,
    context::{self, Decision, Handoff},
    lease::{Check, Cli},
    plans::{Feature, Plan},
    shadow::{self, Buffer},
    tasks::{Inbox, State, local_context},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{
    Arc, Mutex, PoisonError, Weak,
    atomic::{AtomicU64, Ordering},
};

pub(crate) const ACCOUNT: &str = "local";

#[derive(Default)]
pub struct Runtime {
    shadow: ShadowPermission,
    cancelled: AtomicU64,
    job: Mutex<()>,
    editing: Mutex<()>,
}

/// An activation owns the only strong reference. An old batch must remain
/// cancelled even when the user restarts Shadow in the very same workspace.
#[derive(Default)]
struct ShadowPermission(Mutex<Option<(u32, Arc<()>)>>);

impl ShadowPermission {
    fn grant(&self, epoch: u32) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some((epoch, Arc::new(())));
    }

    fn stop(&self, epoch: u32) {
        let mut current = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if current.as_ref().is_some_and(|(id, _)| *id == epoch) {
            *current = None;
        }
    }

    fn ticket(&self, epoch: u32) -> Response<Weak<()>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|(id, _)| *id == epoch)
            .map(|(_, token)| Arc::downgrade(token))
            .ok_or_else(|| "Primero activá Shadow en este proyecto.".into())
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Request {
    Catalog {},
    Inbox { archived: bool },
    Create { handoff: Handoff },
    Change { id: String, from: State, to: State },
    Register { id: String },
    Graveyard {},
    SaveGraveyard { base: Option<String>, decisions: Vec<Decision> },
    Resolve { request: commands::Request },
    Verify { check: Check },
    StartShadow {},
    StopShadow {},
    Shadow { buffers: Vec<Buffer> },
    Arena { request: arena::Request },
    Cancel {},
}

fn send(body: impl Serialize) -> Response<Value> {
    serde_json::to_value(body).map_err(|_| "No se pudo presentar el resultado.".into())
}

fn dispatch(
    app: &App,
    runtime: &Runtime,
    epoch: u32,
    request: Request,
    progress: Option<tauri::ipc::Channel<arena::Progress>>,
    confirm: impl Fn(&str) -> bool,
) -> Response<Value> {
    let (workspace, root) = app.at(epoch)?;
    let plan = Plan::load(&app.data);
    let inbox = || Inbox::open(plan, &app.data, ACCOUNT, &workspace, &root);
    let still_here = || app.at(epoch).is_ok_and(|(id, path)| id == workspace && path == root);
    let confirm = |description: &str| -> Response<()> {
        if !still_here() || !confirm(description) {
            return Err("Cancelado.".into());
        }
        app.at(epoch).map(|_| ())
    };
    let start = runtime.cancelled.load(Ordering::Acquire);
    let active = || start == runtime.cancelled.load(Ordering::Acquire) && still_here();
    let job = || runtime.job.try_lock().map_err(|_| "Ya hay una ejecución del espacio de trabajo en curso.");
    let result = match request {
        Request::Catalog {} => {
            let providers: Vec<_> = [Cli::ClaudeCode, Cli::Codex, Cli::OpenCode, Cli::Terminal]
                .into_iter()
                .filter(|cli| cli.available_for(&root))
                .collect();
            send(serde_json::json!({"catalog":plan.catalog(),"providers":providers}))
        }
        Request::Inbox { archived } => send(inbox()?.list(archived)?),
        Request::Create { handoff } => {
            plan.require(Feature::IsolatedTasks)?;
            plan.require(Feature::Handoff)?;
            let _lock = runtime.editing.try_lock().map_err(|_| "Ya se está guardando una tarea.")?;
            let inbox = inbox()?;
            app.at(epoch)?;
            send(inbox.create(handoff)?)
        }
        Request::Change { id, from, to } => send(inbox()?.change(&id, from, to)?),
        Request::Register { id } => {
            let inbox = inbox()?;
            let task = inbox.find(&id)?;
            let path = inbox.location(&id)?;
            app.at(epoch)?;
            let name =
                task.handoff.intention.lines().next().unwrap_or("Tarea").chars().take(64).collect::<String>();
            // selectWorkspace performs the host's existing unsaved-buffer guard.
            send(app.store()?.open_workspace(&path.to_string_lossy(), &name)?.id)
        }
        Request::Graveyard {} => send(local_context(plan, &app.data, ACCOUNT, &root)?.1),
        Request::SaveGraveyard { base, decisions } => {
            let _lock = runtime.editing.try_lock().map_err(|_| "Hay otro guardado en curso.")?;
            app.at(epoch)?;
            send(context::save(plan, &root, base.as_deref(), decisions)?)
        }
        Request::Resolve { request } => send(commands::resolve(&root, request)?),
        Request::Verify { check } => {
            let _lock = job()?;
            confirm(&if crate::lang::english() {
                format!(
                    "Run {check:?} on a copy of this project? Its tools can run local code with your permissions."
                )
            } else {
                format!(
                    "¿Ejecutar {check:?} en una copia de este proyecto? Sus herramientas pueden ejecutar código local con tus permisos."
                )
            })?;
            send(shadow::manual(&root, &app.data, check, &active)?)
        }
        Request::StartShadow {} => {
            plan.require(Feature::Shadow)?;
            confirm(crate::lang::pick(
                "¿Activar Shadow para este proyecto hasta que cambies de carpeta? Al editar, se ejecutan tipos, lint y pruebas en una copia. Las herramientas del proyecto pueden ejecutar código local con tus permisos.",
                "Turn on Shadow for this project until you change folder? As you edit, types, lint and tests run on a copy. The project's tools can run local code with your permissions.",
            ))?;
            runtime.shadow.grant(epoch);
            send(())
        }
        Request::StopShadow {} => {
            runtime.shadow.stop(epoch);
            send(())
        }
        Request::Shadow { buffers } => {
            let ticket = runtime.shadow.ticket(epoch)?;
            let enabled = || ticket.strong_count() != 0 && active();
            let _lock = job()?;
            send(shadow::automatic(
                plan,
                &root,
                &app.data,
                &buffers,
                &[Check::Typecheck, Check::Lint, Check::Test],
                &enabled,
            )?)
        }
        Request::Arena { request } => {
            plan.require(Feature::Arena)?;
            let _lock = job()?;
            request.validate()?;
            let [a, b] = request.providers;
            let cap = request
                .budget
                .map(|top| {
                    if crate::lang::english() {
                        format!(" Claude Code has a USD {top} limit.")
                    } else {
                        format!(" Claude Code tiene un límite de USD {top}.")
                    }
                })
                .unwrap_or_default();
            let (path, first, second) = (&request.path, a.label(), b.label());
            confirm(&if crate::lang::english() {
                format!(
                    "Send the HEAD file {path}, the goal, the cursor and the project decisions to {first} and {second}? Each CLI may use credit on your account.{cap} Each proposal is limited to one branch, one 128 KB file, one run and five minutes."
                )
            } else {
                format!(
                    "¿Enviar el archivo {path} de HEAD, el objetivo, el cursor y las decisiones del proyecto a {first} y {second}? Cada CLI puede consumir saldo de tu cuenta.{cap} Cada propuesta se limita a una rama, un archivo de 128 KB, una ejecución y cinco minutos."
                )
            })?;
            let report = |event| {
                if still_here()
                    && let Some(channel) = &progress
                {
                    let _ = channel.send(event);
                }
            };
            send(arena::compare(plan, &app.data, &inbox()?, request, &report, &active)?)
        }
        Request::Cancel {} => {
            runtime.cancelled.fetch_add(1, Ordering::AcqRel);
            send(())
        }
    }?;
    app.at(epoch)?;
    Ok(result)
}

#[tauri::command]
pub async fn workspace_action(
    app: tauri::State<'_, App>,
    runtime: tauri::State<'_, Arc<Runtime>>,
    window: tauri::WebviewWindow,
    epoch: u32,
    action: Request,
    progress: Option<tauri::ipc::JavaScriptChannelId>,
) -> Response<Value> {
    if window.label() != "main" {
        return Err("Ventana desconocida.".into());
    }
    let (app, runtime) = (app.inner().clone(), runtime.inner().clone());
    tauri::async_runtime::spawn_blocking(move || {
        let channel = progress.map(|id| id.channel_on(window.as_ref().clone()));
        dispatch(&app, &runtime, epoch, action, channel, |detail| {
            rfd::MessageDialog::new()
                .set_title("Covalos")
                .set_description(detail)
                .set_parent(&window)
                .set_buttons(rfd::MessageButtons::YesNo)
                .set_level(rfd::MessageLevel::Warning)
                .show()
                == rfd::MessageDialogResult::Yes
        })
    })
    .await
    .map_err(|_| "Se interrumpió la operación del proyecto.".to_string())?
}

#[cfg(all(test, feature = "qa"))]
#[path = "../tests/support/workspace_stdio.rs"]
mod stdio;
#[cfg(all(test, feature = "qa"))]
#[path = "../tests/support/worktree.rs"]
mod worktree;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    #[test]
    fn shadow_restart_never_reactivates_an_interrupted_batch() {
        let shadow = ShadowPermission::default();
        assert!(shadow.ticket(0).is_err());
        shadow.grant(3);
        let first = shadow.ticket(3).unwrap();
        assert!(shadow.ticket(4).is_err());
        shadow.stop(3);
        shadow.grant(3);
        let second = shadow.ticket(3).unwrap();
        assert_eq!(first.strong_count(), 0);
        assert_eq!(second.strong_count(), 1);
        shadow.grant(4);
        shadow.stop(3);
        assert_eq!(second.strong_count(), 0);
        assert!(shadow.ticket(4).is_ok());
    }

    #[test]
    fn real_host_validates_epoch_tier_consent_and_exact_payloads() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("repo");
        fs::create_dir(&root).unwrap();
        fs::write(root.join("main.ts"), "x").unwrap();
        let app = App::for_test(tmp.path());
        let ws = app.store().unwrap().open_workspace(root.to_str().unwrap(), "fixture").unwrap();
        app.listen(&ws, |_| {});
        let runtime = Runtime::default();
        let call = |value, confirmed| {
            let request = serde_json::from_value(value).map_err(|_| "invalid")?;
            dispatch(&app, &runtime, 1, request, None, |_| confirmed)
        };
        assert!(dispatch(&app, &runtime, 2, Request::Catalog {}, None, |_| panic!()).is_err());
        assert_eq!(call(json!({"kind":"catalog"}), false).unwrap()["catalog"]["plan"], "core");
        assert!(call(json!({"kind":"catalog", "plan":"pro"}), true).is_err());
        assert!(call(json!({"kind":"inbox","archived":false}), true).is_err());
        assert!(call(json!({"kind":"startShadow"}), true).is_err());
        let open =
            json!({"kind":"resolve","request":{"version":1,"command":{"kind":"open","target":"main.ts:17"}}});
        assert_eq!(call(open, false).unwrap(), json!({"kind":"open","path":"main.ts","line":17}));
        fs::write(tmp.path().join("workspace-plan.json"), r#"{"version":1,"plan":"pro"}"#).unwrap();
        let req = json!({"kind":"shadow","buffers":[{"path":"main.ts","text":"x"}]});
        assert!(call(req.clone(), true).is_err());
        assert!(call(json!({"kind":"startShadow"}), false).is_err());
        assert!(call(req.clone(), true).is_err());
        call(json!({"kind":"startShadow"}), true).unwrap();
        assert_eq!(call(req.clone(), true).unwrap()["findings"][0]["outcome"], "unavailable");
        call(json!({"kind":"stopShadow"}), false).unwrap();
        assert!(call(req, true).is_err());
        assert!(call(json!({"kind":"verify","check":"test"}), false).is_err());
        assert!(call(json!({"kind":"verify","check":"lint","command":"sh"}), true).is_err());
    }
}
