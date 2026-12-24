use super::{
    lease::Check,
    plans::Plan,
    shadow::{self, Buffer, Outcome},
};
use std::{fs, path::Path};

// Keep the fixture small but run the actual tsc and Biome installed by npm ci.
fn tool(source: &Path, script: &str) {
    let installed = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("node_modules").join(script);
    assert!(installed.is_file(), "Instalá las dependencias de Desktop.");
    let destination = source.join("node_modules").join(script);
    fs::create_dir_all(destination.parent().unwrap()).unwrap();
    fs::write(destination, format!("require({});", serde_json::to_string(&installed).unwrap())).unwrap();
}

#[test]
fn unsaved_type_error_lint_and_test_actually_run_away_from_the_source() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    fs::create_dir(&root).unwrap();
    tool(&root, "typescript/bin/tsc");
    tool(&root, "@biomejs/biome/bin/biome");
    fs::write(root.join("biome.json"), r#"{"root":true}"#).unwrap();
    fs::write(
        root.join("tsconfig.json"),
        r#"{"compilerOptions":{"strict":true,"skipLibCheck":true},"files":["main.ts"]}"#,
    )
    .unwrap();
    fs::write(root.join("main.ts"), "export const x: number = 2;").unwrap();
    fs::write(
        root.join("test.test.cjs"),
        r#"
        const fs = require('node:fs');
        require('node:assert/strict').match(fs.readFileSync('main.ts','utf8'), /typing/);
        fs.writeFileSync('tool-output','ok');
    "#,
    )
    .unwrap();
    let buffers =
        [Buffer { path: "main.ts".into(), text: Some("export const x: number = 'typing';".into()) }];
    let checks = [Check::Typecheck, Check::Lint, Check::Test];
    let report = shadow::automatic(Plan::Pro, &root, temp.path(), &buffers, &checks, &|| true).unwrap();
    assert_eq!(report.findings.len(), 3);
    let results = &report.findings;
    assert_eq!(results[0].outcome, Outcome::Failed, "{results:?}");
    assert!(results[0].output.contains("TS2322"), "{results:?}");
    assert_eq!(results[1].outcome, Outcome::Passed, "{results:?}");
    assert_eq!(results[2].outcome, Outcome::Passed, "{results:?}");
    assert!(!root.join("tool-output").exists());
    assert_eq!(fs::read_to_string(root.join("main.ts")).unwrap(), "export const x: number = 2;");
    let manual = shadow::manual(&root, temp.path(), Check::Typecheck, &|| true).unwrap();
    assert_eq!(manual.findings[0].outcome, Outcome::Passed, "{manual:?}");
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
}

#[test]
fn a_missing_tool_a_cancelled_run_and_a_success_are_different() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("x.ts"), "x").unwrap();
    let changes = [Buffer { path: "x.ts".into(), text: None }];
    let verify = |plan, checks: &[Check], active| {
        shadow::automatic(plan, &root, temp.path(), &changes, checks, &|| active)
    };
    assert!(verify(Plan::Core, &[Check::Lint], true).is_err());
    assert!(verify(Plan::Plus, &[Check::Lint], true).is_err());
    assert!(verify(Plan::Pro, &[Check::Test, Check::Test], true).is_err());
    assert!(verify(Plan::Pro, &[Check::Test], false).is_err());
    let report = verify(Plan::Pro, &[Check::Lint, Check::Test], true).unwrap();
    assert!(report.findings.iter().all(|r| r.outcome == Outcome::Unavailable));
}
