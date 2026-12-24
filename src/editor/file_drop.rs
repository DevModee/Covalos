use super::{Editor, theme::*};
use crate::workspace;
use eframe::egui::{self, Rect, Response, Ui};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant, SystemTime},
};

#[derive(Default)]
pub(super) struct FileDrop {
    source: Option<PathBuf>,
    hover: Option<(PathBuf, Rect)>,
    columns: Vec<Column>,
    undo: Option<Undo>,
}
struct Undo {
    before: PathBuf,
    after: PathBuf,
    time: Instant,
    stamp: (u64, SystemTime),
}
fn stamp(path: &Path) -> Option<(u64, SystemTime)> {
    let m = std::fs::symlink_metadata(path).ok()?;
    if !m.is_file() {
        return None;
    }
    Some((m.len(), m.modified().ok()?))
}
struct Column {
    dir: PathBuf,
    origin: egui::Pos2,
    pending: Option<Receiver<Result<Vec<PathBuf>, String>>>,
    children: Result<Vec<PathBuf>, String>,
}

impl Column {
    fn start(dir: PathBuf, rect: Rect, ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let path = dir.clone();
        let wake = ctx.clone();
        std::thread::spawn(move || {
            let result = workspace::read_directory(&path)
                .map(|entries| {
                    entries
                        .into_iter()
                        .filter(|e| e.directory)
                        .map(|e| e.path)
                        .collect()
                })
                .map_err(|e| e.to_string());
            if tx.send(result).is_ok() {
                wake.request_repaint();
            }
        });
        Self {
            dir,
            origin: rect.right_top() - egui::vec2(1.0, 5.0),
            pending: Some(rx),
            children: Ok(Vec::new()),
        }
    }
}

impl FileDrop {
    pub(super) fn begin_frame(&mut self) {
        self.hover = None;
    }
    pub(super) fn source(&mut self, response: &Response, path: &Path) {
        if response.drag_started_by(egui::PointerButton::Primary) {
            self.columns.clear();
            self.source = Some(path.to_owned());
        }
    }
    pub(super) fn folder(&mut self, response: &Response, path: &Path) {
        if self.source.is_some() && response.contains_pointer() {
            self.hover = Some((path.to_owned(), response.rect));
        }
    }
    fn target(&mut self, ctx: &egui::Context, depth: usize, path: PathBuf, rect: Rect) {
        if self.columns.get(depth).is_none_or(|col| col.dir != path) {
            self.columns.truncate(depth);
            self.columns.push(Column::start(path, rect, ctx));
        }
    }
    fn drag(&mut self, ui: &Ui, root: &Path) -> Option<(PathBuf, PathBuf)> {
        let source = self.source.as_ref()?.clone();
        let ctx = ui.ctx();
        let (pointer, held, released, cancel) = ctx.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.primary_down(),
                i.pointer.button_released(egui::PointerButton::Primary),
                !i.focused || i.key_pressed(egui::Key::Escape),
            )
        });
        if cancel || (!held && !released) || !source.starts_with(root) {
            self.source = None;
            self.columns.clear();
            return None;
        }
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let mut target = None;
        if let Some((path, rect)) = self.hover.take() {
            ui.painter().rect_stroke(
                rect,
                7,
                egui::Stroke::new(1.0_f32, colors().accent),
                egui::StrokeKind::Inside,
            );
            target = Some(path.clone());
            if path != root {
                self.target(ctx, 0, path, rect);
            }
        }
        let bounds = ctx.content_rect().shrink(8.0);
        let mut next = None;
        for (depth, col) in self.columns.iter_mut().enumerate() {
            if let Some(rx) = &col.pending
                && let Ok(result) = rx.try_recv()
            {
                col.children = result;
                col.pending = None;
            }
            let id = egui::Id::new(("drop-folder", depth, &col.dir));
            let pos = egui::pos2(
                col.origin.x.min(bounds.right() - 214.0),
                col.origin.y.min(bounds.bottom() - 280.0).max(bounds.top()),
            );
            let area = egui::Area::new(id)
                .order(egui::Order::Foreground)
                .fixed_pos(pos)
                .movable(false)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(glass_fill(249))
                        .corner_radius(12)
                        .shadow(floating_shadow(active(), 16))
                        .inner_margin(egui::Margin::same(5))
                        .stroke(egui::Stroke::new(1.0_f32, glass_edge(false)))
                        .show(ui, |ui| {
                            ui.set_width(196.0);
                            let mut hovered = None;
                            let mut item = |ui: &mut Ui, path: &Path, here: bool| {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(196.0, 30.0),
                                    egui::Sense::hover(),
                                );
                                let hot = pointer
                                    .is_some_and(|p| r.intersect(ui.clip_rect()).contains(p));
                                let p = ui.painter_at(r);
                                if hot {
                                    p.rect_filled(r, 7, colors().accent_bg);
                                    p.rect_stroke(
                                        r,
                                        7,
                                        egui::Stroke::new(1.0_f32, glass_edge(true)),
                                        egui::StrokeKind::Inside,
                                    );
                                    hovered = Some((path.to_owned(), r, here));
                                }
                                let color = if here || hot {
                                    colors().accent
                                } else {
                                    colors().secondary
                                };
                                draw_icon_sized(
                                    &p,
                                    r.left_center() + egui::vec2(15.0, 0.0),
                                    if here { Icon::FolderOpen } else { Icon::Folder },
                                    color,
                                    15.0,
                                );
                                let name = workspace::filename(path);
                                p.with_clip_rect(r.shrink2(egui::vec2(25.0, 0.0))).text(
                                    r.left_center() + egui::vec2(30.0, 0.0),
                                    egui::Align2::LEFT_CENTER,
                                    name,
                                    heading_font(14.0),
                                    color,
                                );
                                if !here {
                                    draw_icon_sized(
                                        &p,
                                        r.right_center() - egui::vec2(13.0, 0.0),
                                        Icon::ChevronRight,
                                        color,
                                        13.0,
                                    );
                                }
                                #[cfg(test)]
                                super::motion::record(ui, format!("Drop {}", path.display()), r);
                            };
                            item(ui, &col.dir, true);
                            if col.pending.is_some() {
                                ui.spinner();
                            } else {
                                match &col.children {
                                    Ok(dirs) if !dirs.is_empty() => {
                                        ui.separator();
                                        egui::ScrollArea::vertical().max_height(208.0).show(
                                            ui,
                                            |ui| {
                                                for path in dirs {
                                                    item(ui, path, false);
                                                }
                                            },
                                        );
                                    }
                                    Err(error) => {
                                        ui.label(muted(error));
                                    }
                                    _ => {}
                                }
                            }
                            hovered
                        })
                        .inner
                });
            if pointer.is_some_and(|p| area.response.rect.contains(p)) {
                target = None;
                next = None;
                if let Some((path, r, here)) = area.inner {
                    target = Some(path.clone());
                    if !here {
                        next = Some((depth + 1, path, r));
                    }
                }
            }
        }
        if let Some((depth, path, r)) = next {
            self.target(ctx, depth, path, r);
        }
        if let Some(pos) = pointer {
            let text = target
                .as_ref()
                .map(|dir| {
                    format!(
                        "{}  →  {}",
                        workspace::filename(&source),
                        dir.strip_prefix(root)
                            .ok()
                            .filter(|p| !p.as_os_str().is_empty())
                            .unwrap_or_else(|| root.file_name().map(Path::new).unwrap_or(root))
                            .display()
                    )
                })
                .unwrap_or_else(|| workspace::filename(&source));
            egui::Area::new(egui::Id::new("file-ghost"))
                .order(egui::Order::Tooltip)
                .interactable(false)
                .fixed_pos(pos + egui::vec2(12.0, 20.0))
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .fill(colors().elevated)
                        .show(ui, |ui| {
                            ui.set_max_width(320.0);
                            ui.label(text);
                        });
                });
        }
        if released {
            self.source = None;
            self.columns.clear();
            let dest = target?.join(source.file_name()?);
            if source != dest {
                return Some((source, dest));
            }
        }
        None
    }
}
impl Editor {
    pub(super) fn show_file_drop(&mut self, ui: &Ui, root: &Path) {
        if let Some((before, dest)) = self.file_drop.drag(ui, root) {
            match self.move_dropped_file(&before, &dest) {
                Ok(after) => {
                    self.file_drop.undo = stamp(&after).map(|stamp| Undo {
                        before,
                        after,
                        time: Instant::now(),
                        stamp,
                    });
                }
                Err(e) => self.error(e.to_string()),
            }
        }
        let Some(undo) = &self.file_drop.undo else {
            return;
        };
        if undo.time.elapsed() > Duration::from_secs(10) {
            self.file_drop.undo = None;
            return;
        }
        let clicked = egui::Area::new(egui::Id::new("undo-drop"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -42.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .fill(glass_fill(248))
                    .corner_radius(12)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.set_max_width(480.0);
                            ui.add(
                                egui::Label::new(format!(
                                    "{} {}",
                                    tr("Moved to"),
                                    undo.after
                                        .strip_prefix(root)
                                        .unwrap_or(&undo.after)
                                        .display()
                                ))
                                .truncate(),
                            );
                            ui.button(tr("Undo move")).clicked()
                        })
                        .inner
                    })
                    .inner
            })
            .inner;
        if clicked && let Some(undo) = self.file_drop.undo.take() {
            if stamp(&undo.after) != Some(undo.stamp) {
                self.error(tr("The file changed after moving."));
            } else if let Err(e) = self.move_dropped_file(&undo.after, &undo.before) {
                self.error(e.to_string());
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_move_keeps_buffer_and_never_overwrites() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let src = root.join("a.rs");
        let dst = root.join("one/two/a.rs");
        std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
        std::fs::write(&src, "original").unwrap();
        let mut ed = Editor::new(
            &egui::Context::default(),
            Some(root.clone()),
            Default::default(),
        );
        ed.open_file(src.clone());
        ed.documents[0].text.push('!');
        ed.documents[0].update_dirty();
        ed.move_dropped_file(&src, &dst).unwrap();
        assert_eq!(ed.documents[0].path, dst);
        assert_eq!(ed.documents[0].text, "original!");
        std::fs::write(&src, "other").unwrap();
        assert!(ed.move_dropped_file(&dst, &src).is_err());
        assert_eq!(std::fs::read_to_string(&src).unwrap(), "other");
        std::fs::remove_file(&src).unwrap();
        ed.move_dropped_file(&dst, &src).unwrap();
        assert!(ed.documents[0].dirty);
        assert_eq!(std::fs::read_to_string(&src).unwrap(), "original");
    }
}
