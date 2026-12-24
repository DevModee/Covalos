//! Text transports run in an empty directory. Only the explicit proposal
//! envelope can reach the host's per-file review, never prose or shell commands.
use super::{Follow, Response, guide, permissions};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    sync::{PoisonError, atomic::Ordering, mpsc::Receiver},
};

pub(super) const INSTRUCTIONS: &str = r#"Estás en modo Aprobar, sin acceso al proyecto. Solo si te piden cambios, devolvé únicamente JSON con esta forma: {"covalos_changes":[{"path":"src/a.ts","before":"fragmento exacto y único","after":"reemplazo"}]}. Para crear un archivo, before es null. Usá rutas relativas con /, un cambio por archivo, hasta 8 archivos. Usá solo el texto y las citas recibidas. Si falta el original pedilo con «Pregunta: …». No ejecutes comandos ni des por aplicado el cambio. Para consultas respondé normalmente."#;
const INVALID: &str = "El agente no entregó una propuesta válida. Pedile un cambio por archivo, con el texto original y el reemplazo.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    covalos_changes: Vec<Change>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    path: String,
    before: Value,
    after: String,
}

fn parse(text: &str) -> Response<Option<Vec<Change>>> {
    let text = text.trim();
    let body = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .and_then(|s| s.strip_suffix("```"))
        .unwrap_or(text)
        .trim();
    if !body.starts_with('{') || !body.contains("\"covalos_changes\"") {
        return Ok(None);
    }
    if body.len() > 128 * 1024 {
        return Err(INVALID.into());
    }
    let batch: Batch = serde_json::from_str(body).map_err(|_| INVALID)?;
    if !(1..=8).contains(&batch.covalos_changes.len()) {
        return Err(INVALID.into());
    }
    let mut seen = HashSet::new();
    for change in &batch.covalos_changes {
        let safe = |s: &str| permissions::visible(s) && !permissions::sensitive(s) && !s.contains('\u{feff}');
        if !seen.insert(change.path.to_lowercase())
            || !safe(&change.path)
            || !change.before.is_null() && !change.before.as_str().is_some_and(safe)
            || !safe(&change.after)
            || change.before.to_string().len() + change.after.len() > 16_384
        {
            return Err(INVALID.into());
        }
    }
    Ok(Some(batch.covalos_changes))
}

pub(super) fn review(follow: &mut Follow, text: &str, decisions: &Receiver<Value>) -> Response<bool> {
    let Some(changes) = parse(text)? else { return Ok(false) };
    let checkpoint = follow.checkpoint.as_ref().ok_or(INVALID)?;
    // Check the whole batch before showing even the first prompt.
    let proposals = changes
        .iter()
        .map(|c| checkpoint.proposed(&c.path, c.before.as_str(), &c.after))
        .collect::<Response<Vec<_>>>()?;
    follow.meter.response += guide::estimate(text);
    let mut applied = 0;
    let total = changes.len();
    for (c, proposal) in changes.into_iter().zip(proposals) {
        let (tool, input) = match c.before.as_str() {
            Some(old) => ("Edit", json!({"file_path":c.path, "old_string":old, "new_string":c.after})),
            None => ("Write", json!({"file_path":c.path, "content":c.after})),
        };
        let detail = serde_json::to_string_pretty(&input).map_err(|_| INVALID)?;
        follow.with_gate(|gate, active, edits| {
            if !active || !edits {
                return Err("stale".into());
            }
            gate.propose(c.path.clone(), tool, detail)
        })?;
        if decisions.recv().map_err(|_| "Se cerró la revisión.")? != true {
            continue;
        }
        // Stop, timeout and project changes can win between the click and this worker.
        {
            let runs = follow.app.runs.lock().unwrap_or_else(PoisonError::into_inner);
            let open = follow.app.open.lock().unwrap_or_else(PoisonError::into_inner);
            let run = runs.get(&follow.thread).ok_or("stale")?;
            if !run.edits
                || run.stopped.load(Ordering::Acquire)
                || run.workspace != follow.workspace
                || run.epoch != follow.meter.epoch
                || open
                    .as_ref()
                    .is_none_or(|v| v.epoch != run.epoch || v.id != run.workspace || v.root != follow.root)
            {
                return Err("stale".into());
            }
            follow.checkpoint.as_mut().ok_or(INVALID)?.apply_proposal(proposal)?;
        }
        applied += 1;
        if let Some(seq) = follow.record("tool", format!("{tool}\n{}", c.path), Some(c.path.clone())) {
            follow.checkpoint.as_mut().ok_or(INVALID)?.place(&c.path, seq);
        }
    }
    let result = match (applied, total) {
        (0, _) => "No se aplicaron cambios.".to_owned(),
        (1, 1) => "Se aplicó el cambio aprobado.".to_owned(),
        _ => format!("Se aplicaron {applied} de {total} cambios propuestos."),
    };
    follow.record("agent", result, None);
    Ok(true)
}
