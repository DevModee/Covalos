//! Luma can request these four actions. No shell, editor write, policy change,
//! project selection or provider invocation is representable on this channel.
use super::{Result, lease::Check, paths};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    version: u8,
    command: Command,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Ide,
    Ade,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum Command {
    Open { target: String },
    Mode { mode: Mode },
    Terminal {},
    Verify { check: Check },
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Action {
    Open { path: String, line: u32 },
    Mode { mode: Mode },
    Terminal,
    Verify { check: Check },
}

/// Describe the closed protocol to the CLI without putting policy, cwd or
/// filesystem authority in the conversation. Keep it out of recorded history.
pub fn for_conversation(input: String) -> String {
    let contract = r#"Covalos permite sugerir acciones del editor. Solo si son útiles, usá un bloque de código Markdown etiquetado covalos por acción. Incluí solo JSON, por ejemplo {"version":1,"command":{"kind":"open","target":"src/a.ts:12"}}. Otros valores de command son {"kind":"mode","mode":"ide"} (o "ade"), {"kind":"terminal"} y {"kind":"verify","check":"lint"} (o "typecheck", "test"). Solo rutas relativas. Cada acción requiere un clic de la persona. No asumas que se ejecutó."#;
    format!("{contract}\n\n{input}")
}

/// Resolution does not start a process. Opening a terminal and running a
/// verifier require an explicit gesture in the trusted Desktop UI.
pub fn resolve(root: &Path, request: Request) -> Result<Action> {
    if request.version != 1 {
        return Err("Versión de comando desconocida.".into());
    }
    Ok(match request.command {
        Command::Open { target } => {
            let (path, line) = target.rsplit_once(':').ok_or("Indicá ruta:línea.")?;
            let line = line
                .parse::<u32>()
                .ok()
                .filter(|&n| (1..=10_000_000).contains(&n) && n.to_string() == line)
                .ok_or("Número de línea inválido.")?;
            paths::check_source(path)?;
            let (parent, name) = paths::parent(&paths::open_dir(root)?, path)?;
            let meta = parent.symlink_metadata(name).map_err(|_| "El archivo no existe.")?;
            if !meta.is_file() || paths::link(&meta) {
                return Err("El destino no es un archivo del proyecto.".into());
            }
            Action::Open { path: path.into(), line }
        }
        Command::Mode { mode } => Action::Mode { mode },
        Command::Terminal {} => Action::Terminal,
        Command::Verify { check } => Action::Verify { check },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn conversation_instructions_are_separate_and_use_the_supported_version() {
        let input = for_conversation("pedido de prueba".into());
        let sample = input.split_once("por ejemplo ").unwrap().1.split_once(". Otros").unwrap().0;
        let request: Request = serde_json::from_str(sample).unwrap();
        assert_eq!(request.version, 1);
        assert!(matches!(request.command, Command::Open { .. }));
        assert!(input.ends_with("\n\npedido de prueba"));
    }

    #[test]
    fn resolves_only_explicit_safe_commands() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a á.ts"), "code").unwrap();
        let parse = |command: Value| {
            let r = serde_json::from_value(json!({"version":1,"command":command})).map_err(|_| "invalid")?;
            resolve(d.path(), r)
        };
        assert_eq!(
            parse(json!({"kind":"open","target":"a á.ts:12"})).unwrap(),
            Action::Open { path: "a á.ts".into(), line: 12 }
        );
        assert_eq!(parse(json!({"kind":"mode","mode":"ade"})).unwrap(), Action::Mode { mode: Mode::Ade });
        assert_eq!(parse(json!({"kind":"terminal"})).unwrap(), Action::Terminal);
        assert_eq!(
            parse(json!({"kind":"verify","check":"lint"})).unwrap(),
            Action::Verify { check: Check::Lint }
        );
        for target in [
            "../a:1",
            "C:/a:1",
            ".env:2",
            "file://a:1",
            "a á.ts",
            "a á.ts:0",
            "a á.ts:12:1",
            "a á.ts:+5",
            "a á.ts:3;echo",
        ] {
            assert!(parse(json!({"kind":"open","target":target})).is_err(), "{target}");
        }
        for bad in [
            json!({"kind":"terminal","stdin":"echo"}),
            json!({"kind":"verify","check":"bash"}),
            json!({"kind":"mode","mode":"superuser"}),
            json!({"kind":"write"}),
            json!({"kind":"verify","check":"test","args":[]}),
        ] {
            assert!(parse(bad).is_err());
        }
    }
}
