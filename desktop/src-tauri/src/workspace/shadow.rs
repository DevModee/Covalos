//! Run a closed set of project checks against unsaved text. Project tools and
//! tests execute code, so the host must obtain trust before enabling automatic runs.
pub use super::snapshot::{Buffer, Copies};
use super::{
    Result, context,
    lease::{Check, Execution, Lease, Rules},
    plans::{Feature, Plan},
    process,
    snapshot::Snapshot,
};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Passed,
    Failed,
    Unavailable,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub check: Check,
    pub tool: &'static str,
    pub outcome: Outcome,
    pub elapsed_ms: u64,
    pub output: String,
    pub truncated: bool,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub copies: Copies,
    pub changed: Vec<String>,
    pub findings: Vec<Finding>,
}

fn command(root: &Path, project: &Path, check: Check, changed: &[String]) -> Option<(&'static str, Command)> {
    let mut node = covalos_engine::process::isolated(process::executable("node", project)?.to_str()?, &[]);
    node.current_dir(root)
        .env("CI", "1")
        .env("NO_COLOR", "1")
        .env("BIOME_MAX_THREADS", "1")
        .env("RAYON_NUM_THREADS", "1")
        .env_remove("HTTP_PROXY")
        .env_remove("HTTPS_PROXY");
    let has = |script: &str| root.join(script).is_file();
    let files = || changed.iter().map(|p| format!("./{p}"));
    const TSC: &str = "node_modules/typescript/bin/tsc";
    const BIOME: &str = "node_modules/@biomejs/biome/bin/biome";
    const ESLINT: &str = "node_modules/eslint/bin/eslint.js";
    const VITEST: &str = "node_modules/vitest/vitest.mjs";
    const JEST: &str = "node_modules/jest/bin/jest.js";
    let tool = match check {
        Check::Typecheck if has(TSC) && has("tsconfig.json") => {
            node.args([TSC, "--project", "./tsconfig.json", "--noEmit", "--pretty", "false"]);
            "TypeScript"
        }
        Check::Lint if has(BIOME) || has(ESLINT) => {
            let biome = has(BIOME);
            if biome {
                node.args([BIOME, "lint"]);
            } else {
                node.arg(ESLINT);
            }
            if changed.is_empty() {
                node.arg(".");
            } else {
                node.args(files());
            }
            if biome { "Biome" } else { "ESLint" }
        }
        Check::Test if has(VITEST) => {
            node.arg(VITEST);
            if changed.is_empty() {
                node.arg("run");
            } else {
                node.args(["related", "--run"]).args(files());
            }
            node.arg("--maxWorkers=1");
            "Vitest"
        }
        Check::Test if has(JEST) => {
            node.args([JEST, "--runInBand"]);
            if !changed.is_empty() {
                node.arg("--findRelatedTests").args(files());
            }
            "Jest"
        }
        Check::Test => {
            // Node has no reverse dependency graph. Prefer the complete suite
            // over marking a partial or empty sample as successful.
            let tests: Vec<_> = ignore::WalkBuilder::new(root)
                .hidden(true)
                .standard_filters(false)
                .follow_links(false)
                .filter_entry(|e| e.file_name() != "node_modules")
                .build()
                .flatten()
                .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
                .filter_map(|e| {
                    let name = e.file_name().to_str()?;
                    [".test.js", ".test.mjs", ".test.cjs", ".spec.mjs", ".spec.js", ".spec.cjs"]
                        .iter()
                        .any(|suffix| name.ends_with(suffix))
                        .then(|| {
                            e.path().strip_prefix(root).ok().map(|p| format!("./{}", p.to_string_lossy()))
                        })?
                })
                .collect();
            if tests.is_empty() || tests.iter().map(String::len).sum::<usize>() > 24_000 {
                return None;
            }
            node.args(["--test", "--test-concurrency=1"]).args(tests);
            "Node (suite)"
        }
        _ => return None,
    };
    Some((tool, node))
}

fn output(text: &str, dir: &Path) -> String {
    text.replace(dir.to_string_lossy().as_ref(), ".")
        .lines()
        .take(100)
        .map(|line| {
            let line = line.trim_end();
            if !line.is_empty() && context::check_text(line, 2048).is_err() { "[dato omitido]" } else { line }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn run(
    root: &Path,
    scratch: &Path,
    buffers: &[Buffer],
    checks: &[Check],
    mut gate: Option<&mut Lease>,
    active: &dyn Fn() -> bool,
) -> Result<Report> {
    if checks.is_empty() || checks.len() > 3 || checks.iter().collect::<BTreeSet<_>>().len() != checks.len() {
        return Err("Elegí verificaciones distintas.".into());
    }
    if let Some(lease) = &gate {
        for &check in checks {
            lease.allowed(Execution::Verify(check))?;
        }
    }
    let snapshot = Snapshot::create(root, scratch, buffers, active)?;
    let dir = snapshot.dir.path();
    let mut findings = Vec::new();
    for &check in checks {
        if !active() {
            return Err("stale".into());
        }
        let Some((tool, cmd)) = command(dir, root, check, &snapshot.changed) else {
            findings.push(Finding {
                check,
                tool: "",
                outcome: Outcome::Unavailable,
                elapsed_ms: 0,
                output: "No se detectó una herramienta compatible en la copia.".into(),
                truncated: false,
            });
            continue;
        };
        let started = Instant::now();
        let done = process::run(
            cmd,
            None,
            gate.as_deref_mut().map(|l| (l, Execution::Verify(check))),
            active,
            Duration::from_secs(60),
            16 * 1024,
        )?;
        let detail = format!("{}\n{}", done.stdout, done.stderr);
        findings.push(Finding {
            check,
            tool,
            outcome: if done.success { Outcome::Passed } else { Outcome::Failed },
            elapsed_ms: started.elapsed().as_millis() as u64,
            output: output(detail.trim(), dir),
            truncated: done.truncated || detail.lines().count() > 100,
        });
    }
    Ok(Report { copies: snapshot.copies, changed: snapshot.changed, findings })
}

/// One explicitly requested editor verification, available even in Core.
pub fn manual(root: &Path, scratch: &Path, check: Check, active: &dyn Fn() -> bool) -> Result<Report> {
    run(root, scratch, &[], &[check], None, active)
}

pub fn automatic(
    plan: Plan,
    root: &Path,
    scratch: &Path,
    buffers: &[Buffer],
    checks: &[Check],
    active: &dyn Fn() -> bool,
) -> Result<Report> {
    plan.require(Feature::Shadow)?;
    if buffers.is_empty() {
        return Err("No hay ediciones para verificar.".into());
    }
    let mut lease = Lease::issue(
        plan,
        root,
        Rules {
            files: vec![],
            max_bytes: 0,
            max_files: 0,
            max_runs: 3,
            lifetime: Duration::from_secs(240),
            executions: checks.iter().copied().map(Execution::Verify).collect(),
        },
    )?;
    verify(&mut lease, scratch, buffers, checks, active)
}

pub fn verify(
    lease: &mut Lease,
    scratch: &Path,
    changes: &[Buffer],
    checks: &[Check],
    active: &dyn Fn() -> bool,
) -> Result<Report> {
    let root = lease.root().to_path_buf();
    run(&root, scratch, changes, checks, Some(lease), active)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn affected_checks_use_exact_arguments_and_no_shell_interpolation() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let changes = ["src/archivo con espacios.ts".to_owned(), "-prueba.ts".to_owned()];
        let recipe = |check| {
            let (tool, cmd) = command(dir, dir, check, &changes).unwrap();
            assert_eq!(cmd.get_current_dir(), Some(dir));
            let args = cmd.get_args().map(|s| s.to_str().unwrap().to_owned()).collect::<Vec<_>>();
            (tool, args)
        };
        let install = |path: &str| {
            let file = dir.join("node_modules").join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        };
        install("jest/bin/jest.js");
        let (tool, args) = recipe(Check::Test);
        assert_eq!(tool, "Jest");
        assert_eq!(
            &args[1..],
            ["--runInBand", "--findRelatedTests", "./src/archivo con espacios.ts", "./-prueba.ts"]
        );
        install("vitest/vitest.mjs");
        let (tool, args) = recipe(Check::Test);
        assert_eq!(tool, "Vitest");
        assert_eq!(
            &args[1..],
            ["related", "--run", "./src/archivo con espacios.ts", "./-prueba.ts", "--maxWorkers=1"]
        );
        install("eslint/bin/eslint.js");
        let (tool, args) = recipe(Check::Lint);
        assert_eq!(tool, "ESLint");
        assert_eq!(&args[1..], ["./src/archivo con espacios.ts", "./-prueba.ts"]);
    }
}
