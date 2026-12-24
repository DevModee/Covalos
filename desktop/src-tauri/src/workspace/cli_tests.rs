use super::*;
use crate::workspace::{
    context::{self, Decision},
    lease::Rules,
    plans::Plan,
};

fn fixture(dir: &Path, script: &str) -> Command {
    let mut cmd = Command::new(process::executable("node", dir).unwrap());
    cmd.current_dir(dir).args(["-e", script]);
    cmd
}

#[test]
fn stdin_only_and_one_answer_for_each_stream() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    for (cli, response) in [
        (
            Cli::ClaudeCode,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"text":"repetido"}}}
{"type":"result","result":"listo"}"#,
        ),
        (
            Cli::Codex,
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"listo"}}
{"type":"turn.completed"}"#,
        ),
        (Cli::Terminal, "listo"),
    ] {
        let script = format!(
            r#"const t=require('node:fs').readFileSync(0,'utf8');
        if (!t.includes('único') || process.argv.some(a=>a.includes('único'))) process.exit(2);
        process.stdout.write({});"#,
            serde_json::to_string(response).unwrap()
        );
        let mut lease = Lease::issue(
            Plan::Pro,
            dir,
            Rules {
                files: vec![],
                executions: vec![Execution::Propose(cli)],
                max_files: 0,
                max_bytes: 0,
                max_runs: 1,
                lifetime: Duration::from_secs(15),
            },
        )
        .unwrap();
        let result = exchange(
            cli,
            fixture(dir, &script),
            dir,
            "único & echo ignored".into(),
            Some(&mut lease),
            &|| true,
        )
        .unwrap();
        assert_eq!(result, "listo");
        assert_eq!(lease.usage().runs, 1);
        assert!(
            exchange(cli, fixture(dir, &script), dir, "único".into(), Some(&mut lease), &|| true).is_err()
        );
    }
    assert!(decode(Cli::ClaudeCode, r#"{"type":"result","is_error":true,"result":"no"}"#.into()).is_err());
    assert!(
        decode(
            Cli::Codex,
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"incompleto"}}"#.into()
        )
        .is_err()
    );
    assert!(!terminal_filter(&process::executable("node", dir).unwrap()));
}

#[test]
fn opencode_permissions_deny_all_before_starting_acp() {
    let config =
        |version| serde_json::from_str::<serde_json::Value>(opencode_config(version).unwrap()).unwrap();
    assert_eq!(config("1.19.6\r\n"), serde_json::json!({"permission":{"*":"deny"}}));
    assert_eq!(
        config("opencode v2.0.0-beta.1"),
        serde_json::json!({"permissions":[{"action":"*","resource":"*","effect":"deny"}]})
    );
    for unknown in ["", "development", "0.9.1", "1.", "2.3.a", "3.0.0", "1.2.3\n2.3.4"] {
        assert!(opencode_config(unknown).is_err());
    }
}

#[test]
fn opencode_acp_rejects_permissions_ignores_thoughts_and_foreign_sessions() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    let cmd = fixture(
        dir,
        r#"
        const send = obj => console.log(JSON.stringify({jsonrpc:'2.0', ...obj}));
        function update(sessionId,sessionUpdate,text) {
          send({method:'session/update',params:{sessionId,update:{sessionUpdate,content:{type:'text',text}}}});
        }
        let last;
        require('node:readline').createInterface({input:process.stdin}).on('line', line=>{
          const {id,method,params,result}=JSON.parse(line);
          if(method==='initialize') send({id,result:{protocolVersion:1}});
          if(method==='session/new') send({id,result:{sessionId:'here'}});
          if(method==='session/prompt') {
            if(params.prompt[0].text!=='pedido') process.exit(5);
            last=id;
            send({id:'permission',method:'session/request_permission',params:{sessionId:'here',toolCall:{toolCallId:'a'},options:[]}});
          }
          if(id==='permission') {
            if (result.outcome.outcome !== 'cancelled') process.exit(6);
            update('elsewhere','agent_message_chunk','otro');
            update('here','agent_thought_chunk','privado');
            update('here','agent_message_chunk','a');
            update('here','agent_message_chunk','b');
            send({id:last,result:{stopReason:'end_turn'}});
          }
        });
    "#,
    );
    assert_eq!(exchange(Cli::OpenCode, cmd, dir, "pedido".into(), None, &|| true).unwrap(), "ab");
}

#[test]
fn plan_arguments_are_safe_and_the_human_prompt_stays_separate() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path();
    let root = data.join("root");
    fs::create_dir(&root).unwrap();
    context::save(
        Plan::Plus,
        &root,
        None,
        vec![Decision { avoid: "repetir".into(), reason: "ya se descartó".into() }],
    )
    .unwrap();
    let prepared = prepare_turn(Plan::Plus, data, "a", &root, "consulta").unwrap();
    assert!(prepared.contains("ya se descartó") && prepared.ends_with("consulta"));
    for cli in [Cli::ClaudeCode, Cli::Codex, Cli::OpenCode, Cli::Terminal] {
        let cmd = cli.command(data, data, PathBuf::from("fixture"), Some(0.5)).unwrap();
        let args: Vec<_> = cmd.get_args().map(|s| s.to_string_lossy()).collect();
        assert!(!args.iter().any(|a| a.contains("consulta") || a.contains("acceptEdits")));
        assert_eq!(args.windows(2).any(|pair| pair == ["--max-budget-usd", "0.5"]), cli == Cli::ClaudeCode);
        match cli {
            Cli::ClaudeCode => assert!(args.windows(2).any(|pair| pair == ["--tools", ""])),
            Cli::Codex => assert!(args.windows(2).any(|pair| pair == ["--sandbox", "read-only"])),
            Cli::OpenCode => assert_eq!(args, ["acp"]),
            Cli::Terminal => assert!(args.is_empty()),
        }
    }
}
