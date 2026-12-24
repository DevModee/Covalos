//! Follow a session's Git working tree. A shared folder is never proof of authorship.
use super::{
    Editor,
    agent_chat::{git, provider_mark, provider_name, status_color},
    theme::*,
};
use eframe::egui::{self, RichText, Ui};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant, SystemTime},
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Change {
    path: PathBuf,
    code: String,
    from: Option<PathBuf>,
    modified: Option<SystemTime>,
    size: u64,
}
type Snapshot = Result<Vec<Change>, String>;

fn scan(dir: &Path) -> Snapshot {
    let prefix = git(dir, &["rev-parse", "--show-prefix"])?;
    let text = git(
        dir,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--",
            ".",
        ],
    )?;
    let mut fields = text.split_terminator('\0');
    let mut rows = Vec::new();
    while let Some(record) = fields.next() {
        let Some(code) = record.get(..2) else {
            continue;
        };
        let from = if code.contains(['R', 'C']) {
            fields.next().map(PathBuf::from)
        } else {
            None
        };
        let Some(path) = record
            .get(3..)
            .and_then(|s| s.strip_prefix(prefix.trim_end_matches(['\n', '\r'])))
        else {
            continue;
        };
        let path = PathBuf::from(path);
        if path
            .components()
            .any(|p| !matches!(p, std::path::Component::Normal(_)))
        {
            continue;
        }
        let meta = std::fs::symlink_metadata(dir.join(&path)).ok();
        rows.push(Change {
            code: code.trim().into(),
            path,
            from,
            modified: meta.as_ref().and_then(|m| m.modified().ok()),
            size: meta.map_or(0, |m| m.len()),
        });
        if rows.len() == 500 {
            break;
        }
    }
    rows.sort_by_key(|r| std::cmp::Reverse(r.modified));
    Ok(rows)
}

fn safe_path(dir: &Path, relative: &Path) -> Option<PathBuf> {
    let root = dir.canonicalize().ok()?;
    let path = root.join(relative);
    let real = path.canonicalize().ok()?;
    (real == path && real.starts_with(&root) && real.is_file()).then_some(real)
}

#[derive(Default)]
pub(super) struct Live {
    session: Option<String>,
    pub(super) dir: PathBuf,
    pending: Option<Receiver<Snapshot>>,
    last: Option<Instant>,
    snapshot: Option<Snapshot>,
    pub(super) follow: bool,
    pub(super) marker: Option<(PathBuf, usize, Instant)>,
}
impl Live {
    fn poll(&mut self, ctx: &egui::Context, running: bool) -> Option<PathBuf> {
        let mut next = None;
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(result) => {
                    if self.follow
                        && let (Some(Ok(old)), Ok(new)) = (&self.snapshot, &result)
                    {
                        next = new
                            .iter()
                            .find(|row| {
                                row.modified.is_some()
                                    && row.size <= 1024 * 1024
                                    && !old.contains(row)
                            })
                            .map(|r| r.path.clone());
                    }
                    self.snapshot = Some(result);
                    self.pending = None;
                    self.last = Some(Instant::now());
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.last = Some(Instant::now());
                    self.snapshot = Some(Err("Git scan stopped".into()));
                }
                Err(mpsc::TryRecvError::Empty) => return None,
            }
        }
        let interval = Duration::from_millis(if self.follow || running { 550 } else { 3500 });
        if self.last.is_none_or(|t| t.elapsed() >= interval) {
            let dir = self.dir.clone();
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            let wake = ctx.clone();
            std::thread::spawn(move || {
                if tx.send(scan(&dir)).is_ok() {
                    wake.request_repaint();
                }
            });
        }
        ctx.request_repaint_after(interval);
        next
    }
}

impl Editor {
    pub(super) fn select_task(&mut self, id: Option<String>) {
        self.hub.agents.chat.page.clone_from(&id);
        self.hub.agents.chat.dock = id;
        self.remember_chat_layout();
    }
    pub(super) fn task_rail(&mut self, ui: &mut Ui) {
        if !self.ensure_runtime(ui.ctx()) {
            return;
        }
        self.restore_chat_layout();
        let mut pick = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Tasks")).font(heading_font(16.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button_sized(ui, Icon::Add, "New chat", false, 24.0).clicked() {
                    pick = Some(None);
                }
            });
        });
        let runtime = self.hub.agents.runtime.as_ref().unwrap();
        let mut sessions: Vec<_> = runtime
            .sessions
            .iter()
            .filter(|s| {
                !self.preferences.agent_archived.contains(s.meta.id.as_str()) || s.running()
            })
            .collect();
        sessions.sort_by_key(|s| {
            (
                !runtime
                    .approvals
                    .iter()
                    .any(|r| r.session == s.meta.id.as_str()),
                !s.running(),
                std::cmp::Reverse(s.meta.log.last().map_or(s.meta.created_ms, |l| l.at_ms)),
            )
        });
        egui::ScrollArea::vertical()
            .id_salt("task-list")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if sessions.is_empty() {
                    ui.label(muted(tr("No conversations yet")));
                }
                for session in sessions {
                    let m = &session.meta;
                    let selected = self.hub.agents.chat.page.as_deref() == Some(m.id.as_str());
                    let waiting = runtime.approvals.iter().any(|a| a.session == m.id.as_str());
                    let color = if waiting {
                        colors().warning
                    } else {
                        status_color(m.status)
                    };
                    let label = if waiting {
                        "Approval needed"
                    } else {
                        m.status.label()
                    };
                    let r = ui.add_sized(
                        [ui.available_width(), 58.0],
                        egui::Button::new("").frame(false),
                    );
                    let p = ui.painter_at(r.rect);
                    if selected || r.hovered() || r.has_focus() {
                        p.rect_filled(
                            r.rect,
                            9,
                            if selected {
                                colors().elevated
                            } else {
                                colors().hover
                            },
                        );
                    }
                    if selected {
                        p.rect_stroke(
                            r.rect,
                            9,
                            egui::Stroke::new(1.0_f32, colors().control_border),
                            egui::StrokeKind::Inside,
                        );
                    }
                    let at = r.rect.left_top() + egui::vec2(10.0, 16.0);
                    p.circle_filled(at + egui::vec2(3.0, 0.0), 3.0, color);
                    p.text(
                        at + egui::vec2(13.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        tr(label),
                        reading_font(13.0),
                        color,
                    );
                    let project =
                        crate::workspace::filename(m.repo.as_deref().unwrap_or(&m.workdir));
                    let title = if m.title.is_empty() {
                        &project
                    } else {
                        &m.title
                    };
                    let mut job = egui::text::LayoutJob::simple(
                        title.to_owned(),
                        heading_font(14.5),
                        colors().text,
                        (r.rect.width() - 19.0).max(1.0),
                    );
                    job.wrap.max_rows = 1;
                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                    p.galley(at + egui::vec2(0.0, 12.0), galley, colors().text);
                    r.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title)
                    });
                    if r.on_hover_text(format!(
                        "{} · {}\n{}",
                        project,
                        provider_name(&m.provider),
                        title
                    ))
                    .clicked()
                    {
                        pick = Some(Some(m.id.to_string()));
                    }
                }
            });
        if let Some(id) = pick {
            self.select_task(id);
        }
    }

    pub(super) fn live_tick(&mut self, ctx: &egui::Context) {
        let agents = &self.hub.agents;
        let id = if self.hub_open {
            &agents.chat.page
        } else {
            &agents.chat.dock
        };
        let session = agents.runtime.as_ref().and_then(|r| {
            r.sessions
                .iter()
                .find(|s| Some(s.meta.id.as_str()) == id.as_deref())
        });
        let Some(s) = session else {
            self.live = Live::default();
            return;
        };
        if self.live.session != *id || self.live.dir != s.meta.workdir {
            self.live = Live {
                session: id.clone(),
                dir: s.meta.workdir.clone(),
                ..Default::default()
            };
        }
        if !self.hub_open && (!self.preferences.assistant_open || self.clean.focus) {
            self.live.follow = false;
        }
        if !self.hub_open && !self.live.follow {
            return;
        }
        if self.documents.iter().any(|d| d.dirty) {
            self.live.follow = false;
        }
        if let Some(path) = self.live.poll(ctx, s.running())
            && !self.hub_open
            && self.live.follow
            && ctx.input(|i| i.focused && !i.pointer.any_down() && i.keys_down.is_empty())
        {
            self.open_observed(ctx, &path, true);
        }
    }

    fn open_observed(&mut self, ctx: &egui::Context, path: &Path, automatic: bool) {
        let Some(file) = safe_path(&self.live.dir, path) else {
            return;
        };
        if automatic
            && (file
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(".env"))
                || self.clean.is_floating(&file))
        {
            return;
        }
        if let Some(index) = self.load_file(file.clone()) {
            self.hub_open = false;
            self.clean.focus = false;
            self.preferences.assistant_open = true;
            self.activate(index);
            if automatic {
                self.focus_editor = false;
            }
            if self.root.as_ref().is_some_and(|r| file.starts_with(r)) {
                self.reveal_in_explorer(ctx, &file);
            }
            self.disk_checked = None;
        }
    }

    pub(super) fn task_inspector(&mut self, ui: &mut Ui) {
        let Some(rt) = &self.hub.agents.runtime else {
            return;
        };
        let Some(session) = rt
            .sessions
            .iter()
            .find(|s| Some(s.meta.id.as_str()) == self.hub.agents.chat.page.as_deref())
        else {
            return;
        };
        let m = &session.meta;
        let waiting = rt.approvals.iter().any(|a| a.session == m.id.as_str());
        let mut open = None;
        let mut follow = false;
        let c = colors();
        egui::Frame::new()
            .fill(c.surface)
            .corner_radius(14)
            .stroke(egui::Stroke::new(1.0_f32, c.border))
            .inner_margin(14)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    provider_mark(ui, &m.provider, 17.0);
                    ui.label(RichText::new(provider_name(&m.provider)).font(heading_font(16.0)));
                    ui.label(
                        RichText::new(tr(if waiting {
                            "Approval needed"
                        } else {
                            m.status.label()
                        }))
                        .font(reading_font(13.0))
                        .color(if waiting {
                            c.warning
                        } else {
                            status_color(m.status)
                        }),
                    );
                });
                ui.add(
                    egui::Label::new(secondary(m.model.as_deref().unwrap_or(tr("default model"))))
                        .truncate(),
                );
                ui.add_space(6.0);
                ui.separator();
                if m.input_tokens > 0 || m.output_tokens > 0 {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(muted(format!(
                            "{} tokens",
                            m.input_tokens.saturating_add(m.output_tokens)
                        )));
                        if m.cost_micros > 0 {
                            ui.label(secondary(format!("US$ {:.4}", m.cost_micros as f64 / 1e6)));
                        }
                    });
                }
                let branch = m.worktree_branch.as_deref().unwrap_or(tr("Shared folder"));
                for (icon, text) in [
                    (Icon::Folder, crate::workspace::filename(&m.workdir)),
                    (Icon::Git, branch.to_string()),
                ] {
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::Vec2::splat(18.0), egui::Sense::hover());
                        draw_icon_sized(ui.painter(), rect.center(), icon, c.secondary, 15.0);
                        ui.add(egui::Label::new(secondary(text)).truncate())
                            .on_hover_text(m.workdir.display().to_string());
                    });
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("Working tree")).font(heading_font(15.0)));
                    if icon_button_sized(ui, Icon::Refresh, "Refresh", false, 24.0).clicked() {
                        self.live.last = None;
                    }
                });
                if self.live.session.as_deref() != Some(m.id.as_str()) {
                    return;
                }
                match &self.live.snapshot {
                    None => {
                        ui.spinner();
                    }
                    Some(Err(e)) => {
                        ui.label(muted(tr("Git status unavailable")))
                            .on_hover_text(e);
                    }
                    Some(Ok(files)) => {
                        if files.is_empty() {
                            ui.label(muted(tr("No changes in this folder.")));
                        }
                        for file in files.iter().take(50) {
                            let color = if file.modified.is_none() {
                                c.error
                            } else if file.code == "??" || file.code == "A" {
                                c.success
                            } else {
                                c.warning
                            };
                            let r = ui.add_sized(
                                [ui.available_width(), 40.0],
                                egui::Button::new("").frame(false),
                            );
                            let p = ui.painter_at(r.rect);
                            let at = r.rect.left_center() + egui::vec2(7.0, 0.0);
                            p.vline(
                                at.x,
                                r.rect.y_range(),
                                egui::Stroke::new(1.0_f32, c.control_border),
                            );
                            p.line_segment(
                                [at, at + egui::vec2(12.0, 0.0)],
                                egui::Stroke::new(1.0_f32, c.control_border),
                            );
                            p.circle_filled(at, 3.0, color);
                            let node = r.rect.with_min_x(at.x + 12.0).shrink2(egui::vec2(0.0, 2.0));
                            p.rect_filled(
                                node,
                                8,
                                if r.hovered() || r.has_focus() {
                                    c.hover
                                } else {
                                    c.inset
                                },
                            );
                            p.rect_stroke(
                                node,
                                8,
                                egui::Stroke::new(1.0_f32, c.border),
                                egui::StrokeKind::Inside,
                            );
                            let name = file.path.display().to_string();
                            p.with_clip_rect(node.with_max_x(node.right() - 36.0)).text(
                                node.left_center() + egui::vec2(11.0, 0.0),
                                egui::Align2::LEFT_CENTER,
                                &name,
                                reading_font(14.5),
                                c.text,
                            );
                            p.text(
                                node.right_center() - egui::vec2(9.0, 0.0),
                                egui::Align2::RIGHT_CENTER,
                                if file.code == "??" { "+" } else { &file.code },
                                egui::FontId::monospace(12.0),
                                color,
                            );
                            let details = file
                                .from
                                .as_ref()
                                .map(|from| format!("{} → {}", from.display(), file.path.display()))
                                .unwrap_or_else(|| file.path.display().to_string());
                            if r.on_hover_text(details).clicked() && file.modified.is_some() {
                                open = Some(file.path.clone());
                            }
                        }
                        if files.len() > 50 {
                            ui.label(muted(tr("Showing the 50 most recent files")));
                        }
                        ui.add_space(8.0);
                        if ui
                            .add_sized([ui.available_width(), 34.0], primary("Follow in editor"))
                            .clicked()
                        {
                            follow = true;
                            open = files
                                .iter()
                                .find(|r| r.modified.is_some() && r.size <= 1024 * 1024)
                                .map(|r| r.path.clone());
                        }
                        ui.label(muted(tr("Shows folder changes from all sources.")));
                    }
                }
            });
        ui.add_space(10.0);
        if follow || open.is_some() {
            self.live.follow = follow;
            self.hub.agents.chat.dock = self.hub.agents.chat.page.clone();
            self.remember_chat_layout();
            self.hub_open = false;
            self.clean.focus = false;
            self.preferences.assistant_open = true;
            if let Some(path) = open {
                self.open_observed(ui.ctx(), &path, follow);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_real_writes_and_moves_without_losing_local_edits() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().canonicalize().unwrap();
        git(&dir, &["init", "-q"]).unwrap();
        let sub = dir.join("nested");
        std::fs::create_dir(&sub).unwrap();
        let path = sub.join("my file.rs");
        std::fs::write(&path, "fn a() {}").unwrap();
        git(&dir, &["add", "."]).unwrap();
        git(
            &dir,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.org",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "base",
            ],
        )
        .unwrap();
        let before = scan(&sub).unwrap();
        assert!(before.is_empty());
        std::fs::write(dir.join("other.rs"), "outside").unwrap();
        std::fs::write(&path, "fn b() {}").unwrap();
        let after = scan(&sub).unwrap();
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].path, Path::new("my file.rs"));
        assert_eq!(safe_path(&sub, Path::new("../other.rs")), None);
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Ok(after.clone())).unwrap();
        let mut watch = Live {
            follow: true,
            dir: sub.clone(),
            pending: Some(rx),
            snapshot: Some(Ok(before)),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let target = watch.poll(&ctx, true).unwrap();
        assert_eq!(target, Path::new("my file.rs"));
        let mut ed = Editor::new(&ctx, Some(dir.clone()), Default::default());
        ed.live = watch;
        ed.open_observed(&ctx, &target, true);
        assert_eq!(ed.documents[0].text, "fn b() {}");
        std::fs::write(&path, "fn changed() {}").unwrap();
        ed.check_disk(&ctx);
        assert_eq!(ed.documents[0].text, "fn changed() {}");
        assert_eq!(ed.live.marker.as_ref().unwrap().1, 3);
        ed.documents[0].text.push('!');
        ed.documents[0].update_dirty();
        std::fs::write(&path, "another edit").unwrap();
        ed.disk_checked = None;
        ed.check_disk(&ctx);
        assert_eq!(ed.documents[0].text, "fn changed() {}!");
        assert!(ed.disk_conflicts.contains(&path));
        git(&dir, &["restore", "nested/my file.rs"]).unwrap();
        git(&dir, &["mv", "nested/my file.rs", "nested/moved.rs"]).unwrap();
        let rows = scan(&dir).unwrap();
        assert!(rows.iter().any(|r| r.path == Path::new("nested/moved.rs")
            && r.from.as_deref() == Some(Path::new("nested/my file.rs"))));
    }
}
