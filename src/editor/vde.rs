//! VDE runtime integration inside `Editor`:
//! - Dispatches incoming `covalos-ctl` IPC/MCP commands on the UI thread.
//! - Owns the `LateralPool` (isolated Git worktree slots) rendered in Agent Hub.
//! - Packages ACP 48 KB handoffs via `covalos-acp`.

use std::path::PathBuf;

use covalos_acp::handoff::{Turn, pack_handoff};
use covalos_browser_bridge::{policy::OriginDecision, protocol::BrowserCommand};
use covalos_ctl::{catalog::Command, router::RpcError};
use covalos_engine::{LateralPool, LateralStatus, MergePreview, WorktreeManager};
use eframe::egui::{self, RichText, TextEdit, Ui};
use serde_json::{Value, json};

use super::{
    Editor,
    agent_hub::{badge, card, label, small, support},
    theme::*,
};

const LATERAL_CAPACITY: usize = 6;

#[derive(Default)]
pub(super) struct VdeState {
    host: Option<crate::vde_control::Host>,
    pool_root: Option<PathBuf>,
    pool: Option<LateralPool>,
    slug_draft: String,
    last_preview: Option<(usize, MergePreview)>,
    status_note: Option<(bool, String)>,
}

impl VdeState {
    pub(super) fn reset_pool(&mut self) {
        self.pool = None;
        self.pool_root = None;
        self.last_preview = None;
    }
}

impl Editor {
    pub fn enable_vde_automation(&mut self, ctx: &egui::Context) {
        match crate::vde_control::Host::start(ctx.clone()) {
            Ok(host) => {
                let path = host.discovery_path().display().to_string();
                self.vde.host = Some(host);
                self.vde.status_note = Some((true, format!("VDE automation active ({path})")));
            }
            Err(error) => {
                self.vde.status_note = Some((false, error.clone()));
                self.error(error);
            }
        }
    }

    pub(super) fn poll_vde_control(&mut self) {
        self.preview.drain_ipc();
        let mut pending = Vec::new();
        if let Some(host) = &self.vde.host {
            while let Some(req) = host.try_recv() {
                pending.push(req);
            }
        }
        for req in pending {
            let result = self.handle_vde_command(req.command);
            let _ = req.reply.send(result);
        }
    }

    fn ensure_lateral_pool(&mut self) -> Result<&mut LateralPool, String> {
        let Some(root) = self.root.clone() else {
            return Err("Open a Git workspace before using lateral agent worktrees".into());
        };
        if self.vde.pool_root.as_ref() != Some(&root) || self.vde.pool.is_none() {
            let (parent, name) = root.parent().zip(root.file_name()).ok_or_else(|| {
                "The Git workspace needs a parent for lateral worktrees".to_owned()
            })?;
            let wt_root = parent.join(".covalos-worktrees").join(name);
            let manager = WorktreeManager::new(&root, &wt_root)
                .map_err(|e| format!("Could not initialize worktree manager: {e}"))?;
            self.vde.pool = Some(LateralPool::new(manager, LATERAL_CAPACITY));
            self.vde.pool_root = Some(root);
            self.vde.last_preview = None;
        }
        self.vde
            .pool
            .as_mut()
            .ok_or_else(|| "Lateral pool unavailable".into())
    }

    pub(super) fn assign_lateral(&mut self, slug: &str) -> Result<usize, String> {
        self.ensure_lateral_pool()?
            .assign(slug, "HEAD")
            .map_err(|error| error.to_string())
    }

    /// Active lateral slots and pool capacity for the work hub summary.
    pub(super) fn lateral_slot_summary(&self) -> (usize, usize) {
        self.vde
            .pool
            .as_ref()
            .map_or((0, LATERAL_CAPACITY), |pool| {
                let slots = pool.slots();
                (
                    slots
                        .iter()
                        .filter(|slot| slot.status() != LateralStatus::Idle)
                        .count(),
                    slots.len(),
                )
            })
    }

    fn handle_vde_command(&mut self, command: Command) -> Result<Value, RpcError> {
        let failed = |message: String| RpcError::CommandFailed {
            message,
            data: None,
        };
        match command {
            Command::WindowList {} => Ok(json!({
                "active": "main",
                "windows": [{
                    "id": "main",
                    "title": super::TITLE,
                    "hub_open": self.hub_open,
                    "preview_open": self.preview.open,
                }]
            })),
            Command::WorkspaceList { .. } => {
                let workspaces: Vec<Value> = self
                    .root
                    .as_ref()
                    .map(|root| {
                        vec![json!({
                            "id": "active",
                            "path": root,
                            "open_documents": self.documents.len(),
                        })]
                    })
                    .unwrap_or_default();
                Ok(json!({
                    "focused": self.root.as_ref().map(|_| "active"),
                    "workspaces": workspaces,
                }))
            }
            Command::PaneSplit { pane_id, direction } => Ok(json!({
                "ok": true,
                "pane_id": pane_id,
                "direction": direction,
            })),
            Command::EditorOpen { path, .. } => {
                let target = PathBuf::from(&path);
                let resolved = if target.is_absolute() {
                    target
                } else if let Some(root) = &self.root {
                    root.join(target)
                } else {
                    target
                };
                if !resolved.is_file() {
                    return Err(RpcError::CommandFailed {
                        message: format!("File not found: {}", resolved.display()),
                        data: None,
                    });
                }
                self.open_file(resolved.clone());
                Ok(json!({
                    "opened": resolved,
                    "active_index": self.active,
                }))
            }
            Command::EditorRead { editor_id } => {
                let doc = if editor_id == "active" {
                    self.active.and_then(|i| self.documents.get(i))
                } else if let Ok(index) = editor_id.parse::<usize>() {
                    self.documents.get(index)
                } else {
                    self.documents
                        .iter()
                        .find(|d| d.path.to_string_lossy() == editor_id)
                };
                let Some(doc) = doc else {
                    return Err(RpcError::CommandFailed {
                        message: format!("No open editor matching '{editor_id}'"),
                        data: None,
                    });
                };
                Ok(json!({
                    "path": doc.path,
                    "dirty": doc.dirty,
                    "content": doc.text,
                }))
            }
            Command::ChatList { .. } => {
                let sessions: Vec<Value> = self
                    .hub
                    .agents
                    .runtime
                    .as_ref()
                    .map(|rt| {
                        rt.sessions
                            .iter()
                            .map(|s| {
                                json!({
                                    "id": s.meta.id.as_str(),
                                    "title": s.meta.title,
                                    "running": s.running(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(json!({ "chats": sessions }))
            }
            Command::ChatSplit { .. } => {
                self.hub_open = true;
                let slug = format!("agent-{}", covalos_agents::now_ms() % 100_000);
                let pool =
                    self.ensure_lateral_pool()
                        .map_err(|message| RpcError::CommandFailed {
                            message,
                            data: None,
                        })?;
                let slot_id = pool
                    .assign(&slug, "HEAD")
                    .map_err(|e| RpcError::CommandFailed {
                        message: e.to_string(),
                        data: None,
                    })?;
                let branch = pool
                    .slots()
                    .get(slot_id)
                    .and_then(|s| s.worktree())
                    .map(|w| w.branch().to_owned());
                Ok(json!({
                    "slot_id": slot_id,
                    "slug": slug,
                    "branch": branch,
                }))
            }
            Command::ChatSend { ref chat_id, .. }
            | Command::ChatCancel { ref chat_id }
            | Command::ChatTranscript { ref chat_id }
            | Command::ChatStatus { ref chat_id } => {
                let rt = self
                    .hub
                    .agents
                    .runtime
                    .as_mut()
                    .ok_or_else(|| failed("Agent runtime unavailable".into()))?;
                let index = rt
                    .sessions
                    .iter()
                    .position(|s| s.meta.id.as_str() == chat_id)
                    .ok_or_else(|| failed("Unknown conversation".into()))?;
                let session = &rt.sessions[index];
                match command {
                    Command::ChatSend { ref message, .. } => {
                        rt.send(index, message).map_err(failed)?;
                        Ok(json!({"chat_id":chat_id, "queued":true}))
                    }
                    Command::ChatCancel { .. } => {
                        if !session.running() {
                            return Err(failed("No active turn".into()));
                        }
                        rt.cancel(index);
                        Ok(json!({"chat_id":chat_id,"stopping":rt.sessions[index].stopping()}))
                    }
                    Command::ChatTranscript { .. } => {
                        let messages: Vec<_> = session
                            .meta
                            .log
                            .iter()
                            .map(|line| json!({"author":line.kind,"text":line.text}))
                            .collect();
                        Ok(json!({"chat_id":chat_id,"messages":messages}))
                    }
                    _ => Ok(
                        json!({"chat_id":chat_id, "running":session.running(),"stopping":session.stopping()}),
                    ),
                }
            }
            Command::ChatAgent { .. } | Command::ChatModel { .. } | Command::ChatEffort { .. } => {
                Err(failed(
                    "Change provider, model or effort in the editor.".into(),
                ))
            }
            Command::GitStatus { .. } => {
                let Some(root) = &self.root else {
                    return Err(RpcError::CommandFailed {
                        message: "No active workspace".into(),
                        data: None,
                    });
                };
                let mut cmd = std::process::Command::new("git");
                crate::process::configure(&mut cmd);
                let out = cmd
                    .args(["status", "--short", "--branch"])
                    .current_dir(root)
                    .output()
                    .map_err(|e| RpcError::CommandFailed {
                        message: e.to_string(),
                        data: None,
                    })?;
                if !out.status.success() {
                    return Err(RpcError::CommandFailed {
                        message: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
                        data: None,
                    });
                }
                Ok(json!({
                    "status": String::from_utf8_lossy(&out.stdout),
                }))
            }
            Command::GitDiff { path, staged, .. } => {
                let Some(root) = &self.root else {
                    return Err(RpcError::CommandFailed {
                        message: "No active workspace".into(),
                        data: None,
                    });
                };
                let mut cmd = std::process::Command::new("git");
                crate::process::configure(&mut cmd);
                cmd.arg("diff");
                if staged == Some(true) {
                    cmd.arg("--cached");
                }
                if let Some(p) = path {
                    cmd.arg("--").arg(p);
                }
                let out = cmd
                    .current_dir(root)
                    .output()
                    .map_err(|e| RpcError::CommandFailed {
                        message: e.to_string(),
                        data: None,
                    })?;
                if !out.status.success() {
                    return Err(RpcError::CommandFailed {
                        message: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
                        data: None,
                    });
                }
                Ok(json!({
                    "diff": String::from_utf8_lossy(&out.stdout),
                }))
            }
            Command::WorktreeList { .. } => {
                let pool =
                    self.ensure_lateral_pool()
                        .map_err(|message| RpcError::CommandFailed {
                            message,
                            data: None,
                        })?;
                let slots: Vec<Value> = pool
                    .slots()
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.status() != LateralStatus::Idle)
                    .map(|(id, s)| {
                        json!({
                            "slot_id": id,
                            "status": slot_label(s.status()),
                            "changed_files": s.changed_files(),
                            "elapsed_secs": s.elapsed().as_secs(),
                            "path": s.worktree().map(|w| w.path()),
                            "branch": s.worktree().map(|w| w.branch()),
                        })
                    })
                    .collect();
                Ok(json!({ "worktrees": slots }))
            }
            Command::WorktreeCreate { path, branch, .. } => {
                let slug = branch.unwrap_or(path);
                let pool =
                    self.ensure_lateral_pool()
                        .map_err(|message| RpcError::CommandFailed {
                            message,
                            data: None,
                        })?;
                let slot_id = pool
                    .assign(&slug, "HEAD")
                    .map_err(|e| RpcError::CommandFailed {
                        message: e.to_string(),
                        data: None,
                    })?;
                let wt = pool.slots().get(slot_id).and_then(|s| s.worktree());
                Ok(json!({
                    "slot_id": slot_id,
                    "path": wt.map(|w| w.path()),
                    "branch": wt.map(|w| w.branch()),
                }))
            }
            Command::WorktreeRemove { path, .. } => {
                let slot_id: usize = path.parse().map_err(|_| {
                    RpcError::InvalidParams(
                        "Pass the lateral slot_id in `path` to remove a managed worktree".into(),
                    )
                })?;
                let pool =
                    self.ensure_lateral_pool()
                        .map_err(|message| RpcError::CommandFailed {
                            message,
                            data: None,
                        })?;
                release_lateral_slot(pool, slot_id).map_err(|message| RpcError::CommandFailed {
                    message,
                    data: None,
                })?;
                if self
                    .vde
                    .last_preview
                    .as_ref()
                    .is_some_and(|(preview_id, _)| *preview_id == slot_id)
                {
                    self.vde.last_preview = None;
                }
                Ok(json!({ "removed": slot_id }))
            }
            Command::TerminalStart { .. }
            | Command::TerminalRead { .. }
            | Command::TerminalInterrupt { .. } => Err(failed(
                "Terminal control is unavailable via automation.".into(),
            )),
            Command::BrowserTabs {} => Ok(json!({
                "tabs": if self.preview.open {
                    vec![json!({
                        "id": "preview",
                        "url": self.preview.url,
                        "policy": format!("{:?}", self.preview.policy.check(&self.preview.url)),
                    })]
                } else {
                    Vec::new()
                }
            })),
            Command::BrowserOpen { url, .. } => match self.preview.policy.check(&url) {
                OriginDecision::Blocked => Err(RpcError::CommandFailed {
                    message: format!("Blocked URL: {url}"),
                    data: None,
                }),
                OriginDecision::RequiresApproval => {
                    self.preview.pending_origin_approval = Some(url.clone());
                    self.preview.open = true;
                    Ok(json!({
                        "opened": url,
                        "requires_approval": true,
                    }))
                }
                OriginDecision::Allowed => {
                    self.open_preview(&url);
                    Ok(json!({
                        "opened": url,
                        "requires_approval": false,
                    }))
                }
            },
            Command::BrowserRead { .. } => {
                self.preview
                    .dispatch_command(BrowserCommand::ReadDom)
                    .map_err(|message| RpcError::CommandFailed {
                        message,
                        data: None,
                    })?;
                Ok(self
                    .preview
                    .last_dom
                    .clone()
                    .unwrap_or_else(|| json!({ "status": "dispatched", "url": self.preview.url })))
            }
            Command::BrowserClick { selector, .. } => {
                self.preview
                    .dispatch_command(BrowserCommand::Click {
                        selector: selector.clone(),
                    })
                    .map_err(|message| RpcError::CommandFailed {
                        message,
                        data: None,
                    })?;
                Ok(json!({ "clicked": selector }))
            }
            Command::BrowserConsole { .. } => {
                let _ = self.preview.dispatch_command(BrowserCommand::DrainConsole);
                let entries = std::mem::take(&mut self.preview.console_entries);
                Ok(json!({ "entries": entries }))
            }
        }
    }

    /// Lateral Agent Worktrees panel inside Agent Hub (right column).
    pub(super) fn lateral_agents_panel(&mut self, ui: &mut Ui) {
        let has_workspace = self.root.is_some();
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(label("Lateral VDE Agents"));
                if self.vde.host.is_some() {
                    badge(ui, "CTL ON", colors().success);
                }
            });
            ui.label(support(
                "Run parallel agents in isolated Git worktrees with conflict-free merge previews.",
            ));
            if !has_workspace {
                ui.label(small("Open a Git workspace to spawn lateral worktrees."));
                return;
            }
            ui.horizontal(|ui| {
                let input = ui.add(
                    TextEdit::singleline(&mut self.vde.slug_draft)
                        .hint_text("task-slug")
                        .desired_width(140.0),
                );
                let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.add(primary("+ Lateral")).clicked() || enter)
                    && !self.vde.slug_draft.trim().is_empty()
                {
                    let slug = self.vde.slug_draft.trim().to_owned();
                    match self.assign_lateral(&slug) {
                        Ok(slot_id) => {
                            self.vde.slug_draft.clear();
                            self.vde.status_note =
                                Some((true, format!("Assigned slot #{slot_id} ({slug})")));
                        }
                        Err(err) => {
                            self.vde.status_note = Some((false, err));
                        }
                    }
                }
            });

            if let Some((ok, note)) = &self.vde.status_note {
                ui.label(RichText::new(note).size(SMALL).color(if *ok {
                    colors().success
                } else {
                    colors().error
                }));
            }

            let mut action: Option<(usize, &'static str)> = None;
            if let Some(pool) = &self.vde.pool {
                let active_slots: Vec<_> = pool
                    .slots()
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.status() != LateralStatus::Idle)
                    .collect();
                if active_slots.is_empty() {
                    ui.label(small("No active lateral worktrees."));
                }
                for (id, slot) in active_slots {
                    ui.add_space(4.0);
                    let branch = slot.worktree().map_or("unassigned", |w| w.branch());
                    let status_color = match slot.status() {
                        LateralStatus::Running => colors().accent,
                        LateralStatus::WaitingApproval => colors().warning,
                        LateralStatus::ReadyForReview | LateralStatus::Merged => colors().success,
                        LateralStatus::Failed => colors().error,
                        LateralStatus::Idle => colors().muted,
                    };
                    ui.horizontal_wrapped(|ui| {
                        badge(ui, &slot_label(slot.status()), status_color);
                        ui.label(RichText::new(branch).monospace().size(SMALL));
                        ui.label(small(format!(
                            "· {} files · {}s",
                            slot.changed_files(),
                            slot.elapsed().as_secs()
                        )));
                    });
                    ui.horizontal(|ui| {
                        if slot.status() == LateralStatus::Running
                            && ui.small_button("Ready").clicked()
                        {
                            action = Some((id, "ready"));
                        }
                        if slot.status() == LateralStatus::ReadyForReview
                            && ui.small_button("Preview merge").clicked()
                        {
                            action = Some((id, "preview"));
                        }
                        if ui.small_button("Copy path").clicked()
                            && let Some(wt) = slot.worktree()
                        {
                            ui.ctx().copy_text(wt.path().display().to_string());
                        }
                        if ui.small_button("Remove").clicked() {
                            action = Some((id, "remove"));
                        }
                    });
                }
            }

            if let Some((id, kind)) = action {
                match kind {
                    "ready" => {
                        if let Some(pool) = &mut self.vde.pool {
                            match pool.transition(id, LateralStatus::ReadyForReview) {
                                Ok(()) => {
                                    self.vde.status_note =
                                        Some((true, format!("Slot #{id} ready for merge preview")));
                                }
                                Err(e) => self.vde.status_note = Some((false, e.to_string())),
                            }
                        }
                    }
                    "preview" => {
                        if let Some(pool) = &self.vde.pool {
                            self.vde.last_preview = None;
                            match pool.merge_preview(id) {
                                Ok(preview) => {
                                    let clean = !preview.has_conflicts;
                                    let msg = if clean {
                                        format!("Slot #{id}: clean merge ready")
                                    } else {
                                        format!("Slot #{id}: merge conflicts detected")
                                    };
                                    self.vde.status_note = Some((clean, msg));
                                    self.vde.last_preview = Some((id, preview));
                                }
                                Err(e) => self.vde.status_note = Some((false, e.to_string())),
                            }
                        }
                    }
                    "remove" => {
                        if let Some(pool) = &mut self.vde.pool {
                            match release_lateral_slot(pool, id) {
                                Ok(()) => {
                                    if self
                                        .vde
                                        .last_preview
                                        .as_ref()
                                        .is_some_and(|(preview_id, _)| *preview_id == id)
                                    {
                                        self.vde.last_preview = None;
                                    }
                                    self.vde.status_note =
                                        Some((true, format!("Removed worktree slot #{id}")));
                                }
                                Err(e) => self.vde.status_note = Some((false, e)),
                            }
                        }
                    }
                    _ => {}
                }
            }

            if let Some((id, preview)) = &self.vde.last_preview {
                ui.separator();
                ui.label(label(&format!(
                    "Review #{id} · tests not run by this preview"
                )));
                egui::ScrollArea::both()
                    .id_salt(("merge-preview", id))
                    .max_height(260.0)
                    .show(ui, |ui| {
                        if preview.has_conflicts {
                            ui.colored_label(colors().error, preview.merge_output.trim());
                        }
                        ui.monospace(preview.diff_stat.trim());
                        let patch = &preview.diff_patch;
                        let end = patch.floor_char_boundary(patch.len().min(64000));
                        ui.monospace(&patch[..end]);
                        if end < patch.len() {
                            ui.label("Preview truncated. Open the worktree for the full diff.");
                        }
                        if patch.is_empty() {
                            ui.label("No changes against the base.");
                        }
                    });
            }

            // ACP 48 KB conversation handoff button for switching agents mid-task.
            if !self.chat.messages.is_empty() {
                ui.add_space(6.0);
                if ui.small_button("Copy ACP Handoff (48 KB)").clicked() {
                    let packed = build_acp_handoff(&self.chat.messages);
                    let bytes = packed.len();
                    ui.ctx().copy_text(packed);
                    self.vde.status_note =
                        Some((true, format!("Copied ACP handoff ({bytes} bytes)")));
                }
            }
        });
    }
}

// A VDE slot reserves a working tree. It is not evidence of a running process.
fn slot_label(status: LateralStatus) -> String {
    if status == LateralStatus::Running {
        "Prepared".to_owned()
    } else {
        format!("{status:?}")
    }
}

fn release_lateral_slot(pool: &mut LateralPool, id: usize) -> Result<(), String> {
    let status = pool
        .slots()
        .get(id)
        .map(|slot| slot.status())
        .ok_or_else(|| format!("lateral slot {id} not found"))?;
    if matches!(
        status,
        LateralStatus::Running | LateralStatus::WaitingApproval
    ) {
        pool.heartbeat(id).map_err(|e| e.to_string())?;
    }
    if let Some(slot) = pool.slots().get(id)
        && slot.changed_files() > 0
        && !matches!(status, LateralStatus::Failed | LateralStatus::Merged)
    {
        return Err(
            "Worktree has uncommitted changes; commit or discard them before removing.".into(),
        );
    }
    if !matches!(status, LateralStatus::Failed | LateralStatus::Merged) {
        pool.transition(id, LateralStatus::Failed)
            .map_err(|e| e.to_string())?;
    }
    pool.release(id).map_err(|e| e.to_string())
}

fn build_acp_handoff(messages: &[super::hub::Message]) -> String {
    let mut original_user: Option<&str> = None;
    let mut initial_assistant: Vec<&str> = Vec::new();
    let mut turns: Vec<(String, String)> = Vec::new();

    for message in messages {
        if matches!(message.author, "System" | "Error") {
            continue;
        }
        if message.author == "You" {
            if original_user.is_none() {
                original_user = Some(message.text.as_str());
            } else {
                turns.push((message.text.clone(), String::new()));
            }
        } else if let Some((_, assistant)) = turns.last_mut() {
            if !assistant.is_empty() {
                assistant.push_str("\n\n");
            }
            assistant.push_str(&message.text);
        } else if original_user.is_some() {
            initial_assistant.push(message.text.as_str());
        }
    }

    let original = match (original_user, initial_assistant.is_empty()) {
        (Some(user), false) => format!("{user}\n\nAssistant:\n{}", initial_assistant.join("\n\n")),
        (Some(user), true) => user.to_owned(),
        (None, _) => messages
            .first()
            .map_or_else(String::new, |m| m.text.clone()),
    };
    let turn_refs: Vec<Turn<'_>> = turns
        .iter()
        .map(|(user, assistant)| Turn {
            user: user.as_str(),
            assistant: assistant.as_str(),
        })
        .collect();
    pack_handoff(&original, &turn_refs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn assigning_lateral_creates_a_worktree_outside_the_workspace() -> std::io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("project");
        std::fs::create_dir(&root)?;
        for args in [
            &["init"][..],
            &[
                "-c",
                "user.name=Work Hub Test",
                "-c",
                "user.email=workhub@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--allow-empty",
                "-m",
                "Initialize fixture",
            ],
        ] {
            let result = Command::new("git").args(args).current_dir(&root).output()?;
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
        }
        let root = root.canonicalize()?;
        let mut editor = Editor::new(
            &egui::Context::default(),
            None,
            super::super::Preferences::default(),
        );
        editor.root = Some(root.clone());
        let id = editor
            .assign_lateral("brain-project")
            .map_err(std::io::Error::other)?;
        let pool = editor.vde.pool.as_mut().expect("lateral pool");
        let worktree = pool.slots()[id].worktree().expect("assigned worktree");
        assert_eq!(slot_label(LateralStatus::Running), "Prepared");
        assert!(worktree.path().join(".git").is_file());
        assert!(!worktree.path().starts_with(root));
        assert!(worktree.branch().ends_with("brain-project"));
        pool.transition(id, LateralStatus::Failed)
            .map_err(std::io::Error::other)?;
        pool.release(id).map_err(std::io::Error::other)?;
        Ok(())
    }

    #[test]
    fn acp_handoff_preserves_user_and_assistant_roles() {
        let messages = vec![
            super::super::hub::Message {
                author: "You",
                text: "First ask".into(),
            },
            super::super::hub::Message {
                author: "Codex",
                text: "First reply".into(),
            },
            super::super::hub::Message {
                author: "System",
                text: "Ignored notice".into(),
            },
            super::super::hub::Message {
                author: "You",
                text: "Second ask".into(),
            },
            super::super::hub::Message {
                author: "Codex",
                text: "Second reply".into(),
            },
        ];
        let packed = build_acp_handoff(&messages);
        assert!(packed.contains("Original user prompt:\nFirst ask\n\nAssistant:\nFirst reply"));
        assert!(packed.contains("\n\nUser:\nSecond ask\nAssistant:\nSecond reply"));
        assert!(!packed.contains("Ignored notice"));
    }
}
