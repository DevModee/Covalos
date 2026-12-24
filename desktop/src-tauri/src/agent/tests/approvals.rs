//! Exercises the same gate, stream and journal as production without accounts.
use super::*;
use crate::history;
use std::{
    fs,
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

fn reviewed(provider: &str) -> Session {
    let mut s = Session::new(true);
    let f = &mut s.follow;
    let thread = f.app.store().unwrap().create_thread(&f.workspace, "Aprobar", provider).unwrap();
    fs::write(f.root.join("a.txt"), "\u{feff}uno\r\ndos\r\n").unwrap();
    let mut cp = Checkpoint::begin(&f.app.data, &f.root, &f.workspace).unwrap();
    cp.attach(&thread);
    f.checkpoint = Some(cp);
    f.meter.epoch = 1;
    let mut runs = f.app.runs.lock().unwrap();
    let mut run = runs.remove("t").unwrap();
    let (gate, input) = Gate::channel();
    run.permissions = Some(gate);
    runs.insert(thread.clone(), run);
    drop(runs);
    f.thread = thread;
    s.input = input;
    s
}

fn next(app: &App) -> Waiting {
    let start = Instant::now();
    loop {
        if let Some(item) = pending(app, 1).unwrap().into_iter().next() {
            return item;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "no prompt arrived");
        thread::sleep(Duration::from_millis(5));
    }
}

fn decide(app: &App, item: &Waiting, allow: bool) -> Response<()> {
    answer(app, 1, item.thread.clone(), item.request.id.clone(), allow)
}

fn take(rx: &Receiver<Value>) -> Value {
    rx.recv_timeout(Duration::from_secs(1)).unwrap()
}

fn task(s: &Session) -> Request {
    Request {
        epoch: 1,
        workspace: s.follow.workspace.clone(),
        root: s.follow.root.clone(),
        thread: None,
        provider: "codex".into(),
        prompt: "Actualizar".into(),
        edits: true,
        approve: true,
        model: Some("gpt-test".into()),
        effort: Some("high".into()),
        budget: None,
        images: vec![],
        title: None,
        fork: None,
        brief: false,
        hints: false,
        compact: false,
        ask: false,
        guide: Default::default(),
    }
}

#[test]
fn review_never_falls_back_to_automatic_edits() {
    let mut args: Vec<_> = ["--permission-mode", "acceptEdits", "--model", "sonnet"].map(String::from).into();
    review_claude(&mut args).unwrap();
    assert_eq!(args[1], "default");
    assert!(!args.iter().any(|s| s == "acceptEdits"));
    assert!(args.iter().any(|s| s.contains(r#""ask":["Edit","Write","Bash","PowerShell"]"#)));
    assert!(review_claude(&mut vec![]).is_err());
    let mut args: Vec<_> = ["-c", "model_provider=\"openai\"", "exec", "--sandbox", "workspace-write", "-"]
        .map(String::from)
        .into();
    codex::server_args(&mut args).unwrap();
    assert_eq!(args, ["-c", "model_provider=\"openai\"", "app-server", "--listen", "stdio://"]);
    assert!(codex::server_args(&mut args).is_err());
    let s = reviewed("codex");
    let mut request = task(&s);
    request.edits = false;
    assert!(start(s.app(), request).unwrap_err().contains("solo lectura"));
}

#[test]
fn claude_live_questions_are_not_tool_grants_even_in_read_only() {
    let mut s = Session::new(false);
    let questions = json!([{"question":"¿Qué color?","multiSelect":true,
        "options":[{"label":"Azul","description":"Mar"},{"label":"Gris"}]}]);
    s.line(&request("q1", "AskUserQuestion", json!({"questions":questions,"answers":{"bad":"x"}})));
    let q = next(s.app());
    assert!(q.request.questions.is_some());
    assert!(decide(s.app(), &q, true).is_err());
    assert!(
        resolve_request(
            s.app(),
            1,
            q.thread.clone(),
            q.request.id.clone(),
            true,
            Some(&[vec!["--token a".into()]])
        )
        .is_err()
    );
    assert_eq!(pending(s.app(), 1).unwrap().len(), 1);
    resolve_request(
        s.app(),
        1,
        q.thread.clone(),
        q.request.id.clone(),
        true,
        Some(&[vec!["Azul".into(), "Gris".into()]]),
    )
    .unwrap();
    assert!(decide(s.app(), &q, true).is_err());
    let lines = s.finish();
    assert_eq!(
        lines[2]["response"]["response"],
        json!({"behavior":"allow","updatedInput":{
        "questions":questions,"answers":{"¿Qué color?":"Azul, Gris"}}})
    );
}

#[test]
fn claude_rechecks_the_file_after_a_human_edit() {
    let mut s = reviewed("claude-code");
    let name = s.follow.root.join("a.txt");
    s.line(&request("edit", "Edit", json!({"file_path":name,"old_string":"dos","new_string":"tres"})));
    let q = next(s.app());
    assert_eq!(q.request.paths, ["a.txt"]);
    fs::write(&name, "otra versión").unwrap();
    assert!(decide(s.app(), &q, true).unwrap_err().contains("cambió"));
    assert_eq!(take(&s.input)["response"]["response"]["behavior"], "deny");
    assert!(pending(s.app(), 1).unwrap().is_empty());
    assert_eq!(fs::read_to_string(&name).unwrap(), "otra versión");
}

fn handshake(s: &mut Session, resume: Option<&str>, fork: bool) -> codex::Server {
    let mut task = task(s);
    task.images.push(Image { media: "image/png".into(), data: "AAEC".into() });
    let dir = pictures(&task.images).unwrap();
    let mut server = codex::Server::new(&task, "instrucciones", resume, fork, dir.as_ref());
    server.line(r#"{"id":1,"result":{}}"#, &mut s.follow).unwrap();
    assert_eq!(take(&s.input)["method"], "initialized");
    let thread = take(&s.input);
    let method = if fork {
        "thread/fork"
    } else if resume.is_some() {
        "thread/resume"
    } else {
        "thread/start"
    };
    assert_eq!(thread["method"], method);
    assert_eq!(thread["params"]["sandbox"], "read-only");
    assert_eq!(thread["params"]["approvalPolicy"], "on-request");
    assert_eq!(thread["params"]["approvalsReviewer"], "user");
    assert_eq!(thread["params"]["config"]["features.default_mode_request_user_input"], true);
    assert_eq!(thread["params"]["threadId"], json!(resume));
    let ok = json!({"id":2,"result":{"thread":{"id":"session"},"cwd":s.follow.root,
        "sandbox":{"type":"readOnly","networkAccess":false},"approvalPolicy":"on-request","approvalsReviewer":"user"}});
    server.line(&ok.to_string(), &mut s.follow).unwrap();
    let turn = take(&s.input);
    let p = &turn["params"];
    assert_eq!(turn["method"], "turn/start");
    assert_eq!(p["threadId"], "session");
    assert_eq!(p["model"], "gpt-test");
    assert_eq!(p["effort"], "high");
    assert_eq!(p["input"][0]["text"], "instrucciones");
    assert_eq!(p["input"][1]["type"], "localImage");
    assert_eq!(fs::read(p["input"][1]["path"].as_str().unwrap()).unwrap(), [0, 1, 2]);
    assert_eq!(p["sandboxPolicy"], json!({"type":"readOnly","networkAccess":false}));
    server.line(r#"{"id":3,"result":{"turn":{"id":"turn"}}}"#, &mut s.follow).unwrap();
    server
}

fn frame(server: &mut codex::Server, s: &mut Session, method: &str, id: Value, params: Value) {
    let mut p = json!({"threadId":"session","turnId":"turn","itemId":"item"});
    p.as_object_mut().unwrap().extend(params.as_object().unwrap().clone());
    let mut frame = json!({"method":method,"params":p});
    if !id.is_null() {
        frame["id"] = id;
    }
    server.line(&frame.to_string(), &mut s.follow).unwrap();
}

const FILE: &str = "item/fileChange/requestApproval";
const COMMAND: &str = "item/commandExecution/requestApproval";
const QUESTION: &str = "item/tool/requestUserInput";

#[test]
fn codex_approve_the_actual_patch_once_then_restore() {
    let mut s = reviewed("codex");
    let mut server = handshake(&mut s, None, false);
    let path = s.follow.root.join("a.txt");
    let mut item = json!({"type":"fileChange","id":"item","status":"inProgress","changes":[
        {"kind":{"type":"update","move_path":null},"path":path,"diff":"@@ -2 +2 @@\n-dos\n+tres\n"}]});
    frame(&mut server, &mut s, "item/started", Value::Null, json!({"item":item}));
    frame(&mut server, &mut s, FILE, json!(0), json!({"grantRoot":null}));
    let q = next(s.app());
    assert!(q.request.detail.contains("-dos\n+tres"));
    assert_eq!(q.request.paths, ["a.txt"]);
    assert_ne!(q.request.id, "0");
    assert!(
        resolve_request(s.app(), 1, q.thread.clone(), q.request.id.clone(), true, Some(&[vec!["Sí".into()]]))
            .is_err()
    );
    assert!(s.input.try_recv().is_err());
    decide(s.app(), &q, true).unwrap();
    assert!(decide(s.app(), &q, true).is_err());
    assert_eq!(take(&s.input), json!({"id":0,"result":{"decision":"accept"}}));
    frame(&mut server, &mut s, "serverRequest/resolved", Value::Null, json!({"requestId":0}));
    fs::write(&path, "tres\n").unwrap();
    item["status"] = "completed".into();
    frame(&mut server, &mut s, "item/completed", Value::Null, json!({"item":item}));
    frame(&mut server, &mut s, "item/agentMessage/delta", Value::Null, json!({"itemId":"m","delta":"Listo"}));
    frame(
        &mut server,
        &mut s,
        "item/completed",
        Value::Null,
        json!({"item":{"id":"m","type":"agentMessage","text":"Listo"}}),
    );
    frame(
        &mut server,
        &mut s,
        "thread/tokenUsage/updated",
        Value::Null,
        json!({"tokenUsage":{
        "total":{"inputTokens":90,"outputTokens":12,"cachedInputTokens":30},"last":{"totalTokens":55},"modelContextWindow":10000}}),
    );
    frame(
        &mut server,
        &mut s,
        "turn/completed",
        Value::Null,
        json!({"turn":{"id":"turn","status":"completed"}}),
    );
    assert!(server.finished());
    assert_eq!(s.follow.usage, Some((90, 12, None)));
    assert_eq!((s.follow.context, s.follow.window, s.follow.meter.cached), (Some(55), Some(10000), Some(30)));
    let f = s.follow;
    let (app, root, ws, id) = (f.app.clone(), f.root.clone(), f.workspace.clone(), f.thread.clone());
    f.end(false, None);
    let store = app.store().unwrap();
    assert_eq!(store.thread_origin(&ws, &id).unwrap().1.as_deref(), Some("session"));
    assert_eq!(
        store.messages(&ws, &id).unwrap().iter().filter(|m| m.role == "agent" && m.body == "Listo").count(),
        1
    );
    let turns = history::list(&app.data, &root, &ws, &id).unwrap();
    assert_eq!(turns[0].steps, 1);
    history::restore(&app.data, &root, &ws, &id, &turns[0].id, &["a.txt".into()]).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "\u{feff}uno\r\ndos\r\n");
}

#[test]
fn a_save_before_the_first_prompt_never_becomes_part_of_the_turn() {
    for provider in ["claude-code", "codex"] {
        let mut s = reviewed(provider);
        let name = s.follow.root.join("a.txt");
        fs::write(&name, "otra versión").unwrap();
        if provider == "codex" {
            let mut server = handshake(&mut s, None, false);
            let item = json!({"type":"fileChange","id":"item","changes":[
                {"kind":{"type":"update"},"path":name,"diff":"-dos\n+tres\n"}]});
            frame(&mut server, &mut s, "item/started", Value::Null, json!({"item":item}));
            frame(&mut server, &mut s, FILE, json!(2), json!({}));
            assert_eq!(take(&s.input)["result"]["decision"], "decline");
        } else {
            s.line(&request(
                "edit",
                "Edit",
                json!({"file_path":name,"old_string":"dos","new_string":"tres"}),
            ));
            assert_eq!(take(&s.input)["response"]["response"]["behavior"], "deny");
            s.line(&request("other", "mcp__custom", json!({"input":"algo"})));
            assert_eq!(take(&s.input)["response"]["response"]["behavior"], "deny");
        }
        assert!(pending(s.app(), 1).unwrap().is_empty());
        assert_eq!(fs::read_to_string(&name).unwrap(), "otra versión");
    }
}

#[test]
fn a_declined_codex_command_does_not_record_an_execution() {
    let mut s = reviewed("codex");
    let mut server = handshake(&mut s, None, false);
    let mut item = json!({"type":"commandExecution","id":"item","status":"inProgress","command":"npm test"});
    frame(&mut server, &mut s, "item/started", Value::Null, json!({"item":item}));
    let cmd = json!({"cwd":s.follow.root,"command":"npm test"});
    frame(&mut server, &mut s, COMMAND, json!(0), cmd);
    decide(s.app(), &next(s.app()), false).unwrap();
    assert_eq!(take(&s.input)["result"]["decision"], "decline");
    item["status"] = "declined".into();
    frame(&mut server, &mut s, "item/completed", Value::Null, json!({"item":item}));
    let f = &s.follow;
    assert!(s.app().store().unwrap().messages(&f.workspace, &f.thread).unwrap().is_empty());
    assert!(history::list(&s.app().data, &f.root, &f.workspace, &f.thread).unwrap().is_empty());
}

#[test]
fn codex_rejects_wrong_scope_hidden_details_and_stale_decisions() {
    let mut s = reviewed("codex");
    let mut server = handshake(&mut s, Some("session"), false);
    let cmd = json!({"command":"npm test","cwd":s.follow.root,"kind":"command","environmentId":"local",
        "availableDecisions":["accept","acceptForSession","decline"],"proposedExecpolicyAmendment":["npm"]});
    for (id, bad) in [
        json!({"threadId":"other"}),
        json!({"turnId":"before"}),
        json!({"cwd":s.app().data}),
        json!({"environmentId":"remote"}),
        json!({"kind":"writeStdin"}),
        json!({"availableDecisions":["acceptForSession"]}),
        json!({"networkApprovalContext":{"host":"example.com"}}),
        json!({"command":"test --token abc"}),
        json!({"command":"test \u{202e}echo"}),
    ]
    .into_iter()
    .enumerate()
    {
        let mut p = cmd.clone();
        p.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        frame(&mut server, &mut s, COMMAND, json!(id), p);
        assert_eq!(take(&s.input), json!({"id":id,"result":{"decision":"decline"}}));
    }
    frame(&mut server, &mut s, FILE, json!("f"), json!({}));
    assert_eq!(take(&s.input)["result"]["decision"], "decline");
    frame(
        &mut server,
        &mut s,
        "item/permissions/requestApproval",
        json!(99),
        json!({"permissions":{"network":{"enabled":true}}}),
    );
    assert_eq!(take(&s.input)["result"]["permissions"], json!({}));
    assert!(pending(s.app(), 1).unwrap().is_empty());
    frame(&mut server, &mut s, COMMAND, json!("wire"), cmd.clone());
    let approved = next(s.app());
    assert!(approved.request.detail.contains("npm test"));
    assert!(!approved.request.detail.contains("Amendment"));
    frame(&mut server, &mut s, "serverRequest/resolved", Value::Null, json!({"requestId":"wire"}));
    assert!(decide(s.app(), &approved, true).is_err());
    assert!(s.input.try_recv().is_err());
    frame(&mut server, &mut s, COMMAND, json!(20), cmd);
    let current = next(s.app());
    deny_inactive(s.app(), 2);
    assert_eq!(take(&s.input), json!({"id":20,"result":{"decision":"decline"}}));
    assert!(decide(s.app(), &current, true).is_err());
}

#[test]
fn codex_fork_and_live_questions_keep_the_server_ids_private() {
    let mut s = reviewed("codex");
    let mut server = handshake(&mut s, Some("parent"), true);
    let mut params =
        json!({"questions":[{"id":"hidden-id","question":"¿Qué archivo?","options":null,"isSecret":true}]});
    frame(&mut server, &mut s, QUESTION, json!("wire"), params.clone());
    assert_eq!(take(&s.input)["result"], json!({"answers":{}}));
    params["questions"][0]["isSecret"] = false.into();
    frame(&mut server, &mut s, QUESTION, json!("wire-2"), params);
    let q = next(s.app());
    let ui = serde_json::to_string(&q).unwrap();
    assert!(!ui.contains("hidden-id") && !ui.contains("wire-2"));
    resolve_request(s.app(), 1, q.thread.clone(), q.request.id.clone(), true, Some(&[vec!["a.txt".into()]]))
        .unwrap();
    assert_eq!(
        take(&s.input),
        json!({"id":"wire-2","result":{"answers":{"hidden-id":{"answers":["a.txt"]}}}})
    );
}

#[test]
fn codex_never_sends_input_to_unconfirmed_or_automatic_sessions() {
    for (key, value) in [
        ("sandbox", json!({"type":"workspaceWrite"})),
        ("approvalsReviewer", json!("auto_review")),
        ("approvalPolicy", json!("never")),
    ] {
        let mut s = reviewed("codex");
        let mut server = codex::Server::new(&task(&s), "No enviar", None, false, None);
        server.line(r#"{"id":1,"result":{}}"#, &mut s.follow).unwrap();
        take(&s.input);
        take(&s.input);
        let mut response = json!({"id":2,"result":{"thread":{"id":"session"},"cwd":s.follow.root,
            "sandbox":{"type":"readOnly","networkAccess":false},"approvalPolicy":"on-request","approvalsReviewer":"user"}});
        response["result"][key] = value;
        assert!(server.line(&response.to_string(), &mut s.follow).is_err());
        assert!(s.input.try_recv().is_err());
    }
}

fn change(path: &str) -> Value {
    json!({"path":path,"before":"dos","after":"tres"})
}

#[test]
fn both_text_connectors_apply_only_reviewed_bytes_and_can_undo() {
    for provider in ["opencode", "terminal"] {
        let s = reviewed(provider);
        let (app, root, ws, id) =
            (s.app().clone(), s.follow.root.clone(), s.follow.workspace.clone(), s.follow.thread.clone());
        let changes = json!({"covalos_changes":[change("a.txt"),{"path":"new.txt","before":null,"after":"nuevo"},
            {"path":"omit.txt","before":null,"after":"cancelado"}]});
        let mut follow = s.follow;
        let worker = thread::spawn(move || {
            assert!(proposals::review(&mut follow, &changes.to_string(), &s.input).unwrap());
            follow.close_input();
            follow.end(false, None);
        });
        let first = next(&app);
        assert_eq!(first.request.tool, "Edit");
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "\u{feff}uno\r\ndos\r\n");
        decide(&app, &first, true).unwrap();
        let second = next(&app);
        assert!(decide(&app, &first, true).is_err());
        assert_eq!(second.request.paths, ["new.txt"]);
        assert!(!root.join("new.txt").exists());
        decide(&app, &second, true).unwrap();
        let third = next(&app);
        decide(&app, &third, false).unwrap();
        worker.join().unwrap();
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "\u{feff}uno\r\ntres\r\n");
        assert_eq!(fs::read_to_string(root.join("new.txt")).unwrap(), "nuevo");
        assert!(!root.join("omit.txt").exists());
        let turns = history::list(&app.data, &root, &ws, &id).unwrap();
        assert_eq!(turns[0].steps, 2);
        assert_eq!(turns[0].files.len(), 2);
        assert!(
            app.store()
                .unwrap()
                .messages(&ws, &id)
                .unwrap()
                .iter()
                .all(|m| !m.body.contains("covalos_changes"))
        );
        history::restore(&app.data, &root, &ws, &id, &turns[0].id, &["a.txt".into(), "new.txt".into()])
            .unwrap();
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "\u{feff}uno\r\ndos\r\n");
        assert!(!root.join("new.txt").exists());
    }
}

#[test]
fn review_checks_the_whole_proposal_before_offering_any_write() {
    let mut s = reviewed("terminal");
    for bad in [
        change("../x"),
        change(".env"),
        change("a.txt"),
        change("C:/a.txt"),
        change(".git/config"),
        json!({"path":"GIT~1","before":null,"after":"x"}),
        json!({"path":"COM¹.txt","before":null,"after":"x"}),
        json!({"path":"sensible.pfx","before":null,"after":"x"}),
        json!({"path":"otro\u{feff}.txt","before":null,"after":"x"}),
        json!({"path":"y.txt","before":null,"after":"--token abc"}),
        json!({"path":"y.txt","before":null,"after":"x","command":"run"}),
        json!({"path":"y.txt","before":null,"after":"x\u{202e}y"}),
        json!({"path":"y.txt","before":null,"after":"x".repeat(17_000)}),
    ] {
        let text = json!({"covalos_changes":[change("a.txt"),bad]}).to_string();
        assert!(proposals::review(&mut s.follow, &text, &s.input).is_err());
        assert!(pending(s.app(), 1).unwrap().is_empty());
    }
    for text in [
        "Pregunta: ¿Qué archivo?",
        "Podés hacer esto: {\"covalos_changes\":[]}",
        "rm -rf /",
        "{\"command\":\"shell\"}",
    ] {
        assert!(!proposals::review(&mut s.follow, text, &s.input).unwrap());
    }
    assert_eq!(fs::read_to_string(s.follow.root.join("a.txt")).unwrap(), "\u{feff}uno\r\ndos\r\n");
}

#[test]
fn stop_switch_and_concurrent_save_do_not_write_a_text_proposal() {
    for action in ["stop", "switch", "save"] {
        let s = reviewed("opencode");
        let app = s.app().clone();
        let path = s.follow.root.join("a.txt");
        let mut follow = s.follow;
        let worker = thread::spawn(move || {
            proposals::review(
                &mut follow,
                &json!({"covalos_changes":[change("a.txt")]}).to_string(),
                &s.input,
            )
        });
        let q = next(&app);
        if action == "save" {
            fs::write(&path, "guardado por otra persona").unwrap();
            decide(&app, &q, true).unwrap();
            assert!(worker.join().unwrap().is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), "guardado por otra persona");
        } else {
            if action == "stop" {
                stop(&app, &app.at(1).unwrap().0, &q.thread).unwrap();
            } else {
                deny_inactive(&app, 2);
            }
            assert!(decide(&app, &q, true).is_err());
            assert!(worker.join().unwrap().unwrap());
            assert_eq!(fs::read_to_string(&path).unwrap(), "\u{feff}uno\r\ndos\r\n");
        }
    }
}

/// External fixture only. An unconfigured developer machine must never fall
/// back to an installed, signed-in provider when running this test.
#[cfg(feature = "qa")]
#[test]
#[ignore = "needs an isolated covalos-qa-* stdin fixture and temporary profile"]
fn offline_transport() {
    let provider = std::env::var("COVALOS_QA_TRANSPORT").unwrap();
    let key = match provider.as_str() {
        "claude-code" => "COVALOS_CLAUDE_BIN",
        "codex" => "COVALOS_CODEX_BIN",
        "opencode" => "COVALOS_OPENCODE_BIN",
        "terminal" => "COVALOS_TERMINAL_BIN",
        _ => panic!("unknown provider"),
    };
    let bin = PathBuf::from(std::env::var_os(key).unwrap());
    let ask_first = std::env::var("COVALOS_QA_QUESTIONS").as_deref() == Ok("1");
    assert!(bin.is_absolute() && bin.is_file());
    assert_eq!(bin.file_stem().unwrap().to_str().unwrap(), format!("covalos-qa-{provider}"));
    let s = Session::new(true);
    let app = s.app();
    app.runs.lock().unwrap().clear();
    let root = &s.follow.root;
    let path = root.join("a.txt");
    fs::write(&path, "old\n").unwrap();
    let mut id = None;
    for allow in [false, true] {
        let mut req = task(&s);
        req.provider = provider.clone();
        req.model = None;
        req.effort = None;
        req.thread = id.clone();
        req.prompt = "En a.txt cambiá old por new.".into();
        let thread = start(app, req).unwrap();
        let began = Instant::now();
        let mut asked = false;
        let mut answered = false;
        while app.runs.lock().unwrap().contains_key(&thread) {
            if began.elapsed() > Duration::from_secs(45) {
                let _ = stop(app, &s.follow.workspace, &thread);
                panic!("fixture timeout");
            }
            for item in pending(app, 1).unwrap() {
                assert_eq!(item.thread, thread);
                assert!(!asked);
                assert_eq!(fs::read_to_string(&path).unwrap(), "old\n");
                if let Some(list) = &item.request.questions {
                    assert!(ask_first && !answered);
                    let list = serde_json::to_value(list).unwrap();
                    assert_eq!(list[0]["text"], "¿Qué color?");
                    assert_eq!(list[0]["options"], json!(["Azul", "Gris"]));
                    resolve_request(
                        app,
                        1,
                        thread.clone(),
                        item.request.id.clone(),
                        true,
                        Some(&[vec!["Gris".into()]]),
                    )
                    .unwrap();
                    assert!(decide(app, &item, true).is_err());
                    answered = true;
                    continue;
                }
                assert_eq!(answered, ask_first);
                assert_eq!(item.request.paths, ["a.txt"]);
                assert!(item.request.detail.contains("new"));
                assert!(item.request.questions.is_none());
                decide(app, &item, allow).unwrap();
                assert!(decide(app, &item, allow).is_err());
                asked = true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let ws = &s.follow.workspace;
        let messages = app.store().unwrap().messages(ws, &thread).unwrap();
        for m in &messages {
            if m.role == "error" {
                println!("Fixture error: {}", m.body);
            }
        }
        assert!(asked);
        assert!(!messages.iter().any(|m| m.role == "error"));
        assert_eq!(fs::read_to_string(&path).unwrap(), if allow { "new\n" } else { "old\n" });
        if let Some(previous) = &id {
            assert_eq!(previous, &thread);
        }
        if allow {
            let turns = history::list(&app.data, root, ws, &thread).unwrap();
            let change = turns.iter().find(|t| !t.files.is_empty()).unwrap();
            history::restore(&app.data, root, ws, &thread, &change.id, &["a.txt".into()]).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), "old\n");
        }
        id = Some(thread);
    }
}
