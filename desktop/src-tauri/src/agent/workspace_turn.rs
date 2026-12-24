//! Additional text-only transports for the same thread, run registry,
//! cancellation, history and status events as the existing streaming turns.
use super::{Checkpoint, Follow, Gate, Provider, Request, Run, proposals, title};
use crate::{App, store::Response, stream::Step, workspace_bridge::ACCOUNT};
use covalos_desktop::workspace::{cli, commands, lease::Cli, plans::Plan};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(crate) fn providers() -> Vec<Provider> {
    let mut providers = super::providers();
    for cli in [Cli::OpenCode, Cli::Terminal] {
        if cli.available() {
            providers.push(Provider { key: cli.key().into(), label: cli.label().into(), ready: true });
        }
    }
    providers
}

pub(super) fn extra(key: &str) -> Option<Cli> {
    [Cli::OpenCode, Cli::Terminal].into_iter().find(|cli| cli.key() == key)
}

pub(super) fn prepare(app: &App, request: &Request) -> Response<String> {
    cli::prepare_turn(Plan::load(&app.data), &app.data, ACCOUNT, &request.root, request.prompt.trim())
        .map(commands::for_conversation)
}

pub(super) fn start(
    app: &App,
    request: Request,
    cli: Cli,
    prepared: String,
    hints: super::guide::Hints,
    runs: &mut HashMap<String, Run>,
) -> Response<String> {
    if !request.images.is_empty() {
        return Err("Este CLI solo admite texto. Quitá las imágenes o elegí Claude Code o Codex.".into());
    }
    if request.edits != request.approve
        || request.model.is_some()
        || request.effort.is_some()
        || request.budget.is_some()
    {
        return Err("Este CLI solo admite consultas de texto con su configuración local.".into());
    }
    if !cli.available_for(&request.root) {
        return Err("El CLI debe estar disponible fuera del proyecto.".into());
    }
    app.at(request.epoch)?;
    let prepared =
        if request.approve { format!("{}\n\n{prepared}", proposals::INSTRUCTIONS) } else { prepared };
    let mut checkpoint = request
        .approve
        .then(|| Checkpoint::begin(&app.data, &request.root, &request.workspace))
        .transpose()?;
    let (id, input) = record_input(app, &request, cli, prepared)?;
    if let Some(cp) = checkpoint.as_mut() {
        cp.attach(&id);
    }
    let (gate, decisions) = request.approve.then(Gate::channel).unzip();
    let meter = super::guide::Meter::begin(app, &request, super::guide::estimate(&input), hints, &None)?;
    let workspace = request.workspace;
    let stopped = Arc::new(AtomicBool::new(false));
    let epoch = request.epoch;
    runs.insert(
        id.clone(),
        Run {
            epoch,
            workspace: workspace.clone(),
            permissions: gate,
            edits: request.approve,
            child: Arc::default(),
            stopped: stopped.clone(),
        },
    );
    let deadline = super::deadline::start(app, &id, &stopped, request.guide.turn_minutes);
    let mut follow = Follow {
        meter,
        app: app.clone(),
        workspace,
        root: request.root,
        thread: id.clone(),
        checkpoint,
        paragraph: String::new(),
        usage: None,
        context: None,
        window: None,
        failure: None,
    };
    std::thread::spawn(move || {
        let context = follow.app.clone();
        let active = || !stopped.load(Ordering::Acquire) && context.at(epoch).is_ok();
        let result = cli::text_turn(&context.data, &follow.root, cli, input, &active).and_then(|text| {
            if let Some(rx) = &decisions
                && proposals::review(&mut follow, &text, rx)?
            {
                return Ok(None);
            }
            Ok(Some(text))
        });
        follow.close_input();
        let elapsed = super::deadline::elapsed(deadline);
        let cancelled = !active() && !elapsed;
        if elapsed {
            follow.failure = Some(super::deadline::EXPIRED.into());
        } else if !cancelled {
            match result {
                Ok(Some(text)) => follow.step(Step::Text(text)),
                Ok(None) => {}
                Err(error) => follow.step(Step::Failed(error)),
            }
        }
        follow.end(cancelled, None);
    });
    Ok(id)
}

/// Keep the prepared command contract, handoff and decisions out of history.
/// Text-only CLIs receive a bounded context from this thread alone.
fn record_input(app: &App, request: &Request, cli: Cli, prepared: String) -> Response<(String, String)> {
    let store = app.store()?;
    let workspace = &request.workspace;
    let prompt = request.prompt.trim();
    let input = if let Some(id) = &request.thread {
        let history = super::guide::condensed(&store, request, id)?;
        format!("{history}\n\n{prepared}")
    } else {
        prepared
    };
    request.guide.validate(&input, None)?;
    let id = match &request.thread {
        Some(id) => {
            store.set_status(workspace, id, "running")?;
            id.clone()
        }
        None => store.create_thread(workspace, &title(prompt), cli.key())?,
    };
    let saved = super::name(&store, request, &id)
        .and_then(|()| store.add_message(workspace, &id, "user", prompt, None).map(|_| ()));
    if let Err(error) = saved {
        let _ = store.set_status(workspace, &id, "failed");
        return Err(error);
    }
    Ok((id, input))
}

#[cfg(test)]
mod tests {
    use super::*;
    use covalos_desktop::workspace::context::{self, Decision};
    use std::fs;

    #[test]
    fn text_transports_reject_images_before_launch_or_history() {
        let d = tempfile::tempdir().unwrap();
        let app = App::for_test(d.path());
        let ws = app.store().unwrap().open_workspace(d.path().to_str().unwrap(), "p").unwrap();
        app.listen(&ws, |_| {});
        let mut runs = HashMap::new();
        for cli in [Cli::Terminal, Cli::OpenCode] {
            let request = Request {
                epoch: 1,
                workspace: ws.id.clone(),
                root: d.path().into(),
                thread: None,
                provider: cli.key().into(),
                prompt: "Revisar".into(),
                edits: false,
                approve: false,
                model: None,
                effort: None,
                budget: None,
                images: vec![super::super::Image { media: "image/png".into(), data: "AAEC".into() }],
                title: None,
                fork: None,
                brief: false,
                hints: false,
                compact: false,
                ask: false,
                guide: Default::default(),
            };
            let prepared = prepare(&app, &request).unwrap();
            assert!(
                start(&app, request, cli, prepared, Default::default(), &mut runs)
                    .unwrap_err()
                    .contains("imágenes")
            );
            assert!(runs.is_empty());
            assert!(app.store().unwrap().threads(&ws.id).unwrap().is_empty());
        }
    }

    #[test]
    fn one_thread_keeps_the_raw_prompt_and_rereads_the_graveyard_on_resume() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("project");
        fs::create_dir(&root).unwrap();
        fs::write(d.path().join("workspace-plan.json"), r#"{"version":1,"plan":"plus"}"#).unwrap();
        let app = App::for_test(d.path());
        let ws = app.store().unwrap().open_workspace(root.to_str().unwrap(), "p").unwrap();
        app.listen(&ws, |_| {});
        let cli = extra("terminal").unwrap();
        assert_eq!(extra("opencode"), Some(Cli::OpenCode));
        assert!(extra("claude-code").is_none());
        let mut request = Request {
            epoch: 1,
            workspace: ws.id.clone(),
            root: root.clone(),
            thread: None,
            provider: cli.key().into(),
            prompt: "Primer turno".into(),
            edits: false,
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
        };
        let save = |base: Option<&str>, avoid: &str| {
            context::save(
                Plan::Plus,
                &root,
                base,
                vec![Decision { avoid: avoid.into(), reason: "Se revisó".into() }],
            )
            .unwrap()
        };
        let doc = save(None, "Idea anterior");
        request.guide = serde_json::from_value(serde_json::json!({"inputLimit": 1})).unwrap();
        assert!(record_input(&app, &request, cli, prepare(&app, &request).unwrap()).is_err());
        assert!(
            app.store().unwrap().threads(&ws.id).unwrap().is_empty(),
            "over budget must not create a chat"
        );
        request.guide = Default::default();
        let (id, input) = record_input(&app, &request, cli, prepare(&app, &request).unwrap()).unwrap();
        assert!(
            input.contains("Idea anterior")
                && input.contains(r#""kind":"open""#)
                && input.ends_with("Primer turno")
        );
        {
            let db = app.store().unwrap();
            assert_eq!(db.thread_origin(&ws.id, &id).unwrap().0, cli.key());
            assert_eq!(db.messages(&ws.id, &id).unwrap()[0].body, "Primer turno");
            db.add_message(&ws.id, &id, "agent", "Primera respuesta", None).unwrap();
            db.add_message(&ws.id, &id, "tool", "contenido interno", None).unwrap();
            db.set_status(&ws.id, &id, "done").unwrap();
        }
        save(doc.revision.as_deref(), "Idea vigente");
        request.thread = Some(id.clone());
        request.prompt = "Continuar".into();
        let (resumed, input) = record_input(&app, &request, cli, prepare(&app, &request).unwrap()).unwrap();
        assert_eq!(resumed, id);
        assert!(
            input.contains("Idea vigente")
                && input.contains("Primera respuesta")
                && input.ends_with("Continuar")
        );
        assert!(!input.contains("Idea anterior") && !input.contains("contenido interno"));
        let db = app.store().unwrap();
        assert_eq!(db.messages(&ws.id, &id).unwrap().last().unwrap().body, "Continuar");
        assert_eq!(db.threads(&ws.id).unwrap().len(), 1);
    }
}
