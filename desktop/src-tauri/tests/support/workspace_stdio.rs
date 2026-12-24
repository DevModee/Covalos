//! QA-only host. Local test harness calls dispatch directly. There is no
//! webview or socket, no real provider can run and all inputs are disposable.
use super::{App, Request, Runtime, dispatch, worktree};
use serde_json::json;
use std::{
    fs,
    io::{self, BufRead},
};

#[test]
#[ignore = "used explicitly by tests/workspace/ui.mjs over stdin"]
fn workspace_stdio() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("app-data");
    let root = temp.path().join("tienda");
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir(&data).unwrap();
    worktree::seed(&root);
    fs::write(root.join("README.md"), "local").unwrap();
    fs::write(root.join("src/refund.ts"), "export const x = 1;").unwrap();
    fs::write(root.join("src/order.ts"), "export const y = 2;").unwrap();
    fs::write(
        root.join("readme.test.cjs"),
        "require('node:assert').ok(require('node:fs').readFileSync('README.md','utf8').includes('nota'))",
    )
    .unwrap();
    let plan = std::env::var("COVALOS_QA_PLAN").unwrap();
    assert!(matches!(plan.as_str(), "core" | "plus" | "pro" | "enterprise"));
    fs::write(data.join("workspace-plan.json"), json!({"version":1,"plan":plan}).to_string()).unwrap();
    let app = App::for_test(&data);
    let ws = app.store().unwrap().open_workspace(root.to_str().unwrap(), "tienda").unwrap();
    app.listen(&ws, |_| {});
    let runtime = Runtime::default();
    println!("\n@ready");
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        if line == "end" {
            break;
        }
        let response = match serde_json::from_str::<Request>(&line) {
            Ok(Request::Arena { .. }) => Err("Los proveedores están fuera de la prueba.".to_string()),
            Ok(request) => dispatch(&app, &runtime, 1, request, None, |_| true),
            Err(e) => Err(e.to_string()),
        };
        println!("@answer {}", serde_json::to_string(&response).unwrap());
    }
}
