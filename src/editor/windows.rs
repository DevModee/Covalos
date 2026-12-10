use std::{collections::BTreeMap, path::PathBuf};

use eframe::egui::{self, Context, Id, Key, Modifiers, Pos2, Rect, Ui, Vec2};
use serde::{Deserialize, Serialize};

use super::{Editor, shell::setting_row, theme::*};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Action {
    Terminal,
    Editor,
    Next,
    Left,
    Right,
    Up,
    Down,
}

impl Action {
    const ALL: [Self; 7] = [
        Self::Terminal,
        Self::Editor,
        Self::Next,
        Self::Left,
        Self::Right,
        Self::Up,
        Self::Down,
    ];

    fn description(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Terminal => (
                "Open floating terminal",
                "Start a shell in an internal window.",
                "Ctrl+Alt+T",
            ),
            Self::Editor => (
                "Open floating editor",
                "Choose a file for an internal editor window.",
                "Ctrl+Alt+E",
            ),
            Self::Next => (
                "Focus next window",
                "Cycle through floating editors and terminals.",
                "Ctrl+Alt+Space",
            ),
            Self::Left => ("Move window left", "", "Ctrl+Alt+Left"),
            Self::Right => ("Move window right", "", "Ctrl+Alt+Right"),
            Self::Up => ("Move window up", "", "Ctrl+Alt+Up"),
            Self::Down => ("Move window down", "", "Ctrl+Alt+Down"),
        }
    }

    fn offset(self) -> Vec2 {
        const STEP: f32 = 48.0;
        match self {
            Self::Left => egui::vec2(-STEP, 0.0),
            Self::Right => egui::vec2(STEP, 0.0),
            Self::Up => egui::vec2(0.0, -STEP),
            Self::Down => egui::vec2(0.0, STEP),
            _ => Vec2::ZERO,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub(super) struct Bindings(BTreeMap<Action, String>);

impl Bindings {
    fn get(&self, action: Action) -> &str {
        self.0
            .get(&action)
            .map_or(action.description().2, String::as_str)
    }

    fn validate(&self, action: Action, value: &str) -> Result<(), &'static str> {
        if value.is_empty() {
            return Ok(());
        }
        let Some(chord) = parse(value) else {
            return Err("Enter a key combination with Ctrl, Alt or Shift.");
        };
        if Action::ALL
            .into_iter()
            .any(|other| other != action && parse(self.get(other)) == Some(chord))
        {
            return Err("Another window action already uses this shortcut.");
        }
        Ok(())
    }

    pub(super) fn settings(&mut self, ui: &mut Ui) {
        ui.label(muted(
            "Use a combination such as Ctrl+Alt+T. Leave a field empty to disable it.",
        ));
        for action in Action::ALL {
            let (title, hint, default) = action.description();
            setting_row(ui, title, hint, |ui| {
                let id = ui.make_persistent_id(("window-keybinding", action as u8));
                let mut value = ui
                    .ctx()
                    .data(|data| data.get_temp::<String>(id))
                    .unwrap_or_else(|| self.get(action).to_owned());
                let mut error = self.validate(action, value.trim()).err();
                let response = ui.add(
                    egui::TextEdit::singleline(&mut value)
                        .id(id)
                        .desired_width(122.0)
                        .char_limit(48)
                        .text_color(if error.is_some() {
                            colors().error
                        } else {
                            colors().text
                        }),
                );
                if response.changed() || response.lost_focus() {
                    let binding = value.trim();
                    error = self.validate(action, binding).err();
                    if response.lost_focus() && error.is_none() {
                        if binding == default {
                            self.0.remove(&action);
                        } else {
                            self.0.insert(action, binding.to_owned());
                        }
                        ui.ctx().data_mut(|data| data.remove::<String>(id));
                    } else {
                        ui.ctx().data_mut(|data| data.insert_temp(id, value));
                    }
                }
                if let Some(error) = error {
                    response.on_hover_text(tr(error));
                }
            });
        }
    }

    fn pressed(&self, ctx: &Context) -> Option<Action> {
        ctx.input_mut(|input| {
            Action::ALL.into_iter().find(|&action| {
                let Some((modifiers, key)) = parse(self.get(action)) else { return false };
                let mut consumed = false;
                input.events.retain(|event| {
                    let pressed = matches!(event, egui::Event::Key { key: pressed, pressed: true, modifiers: held, .. }
                        if *pressed == key && held.matches_exact(modifiers));
                    consumed |= pressed;
                    !pressed
                });
                consumed
            })
        })
    }
}

fn parse(value: &str) -> Option<(Modifiers, Key)> {
    let mut parts = value.split('+').map(str::trim);
    let key = parts.next_back()?;
    let mut modifiers = Modifiers::NONE;
    for part in parts {
        modifiers |= match part.to_ascii_lowercase().as_str() {
            "ctrl" | "cmd" | "command" => Modifiers::COMMAND,
            "alt" | "option" => Modifiers::ALT,
            "shift" => Modifiers::SHIFT,
            _ => return None,
        };
    }
    if modifiers == Modifiers::NONE {
        return None;
    }
    let key = match key.to_ascii_lowercase().as_str() {
        "left" | "arrowleft" => Key::ArrowLeft,
        "right" | "arrowright" => Key::ArrowRight,
        "up" | "arrowup" => Key::ArrowUp,
        "down" | "arrowdown" => Key::ArrowDown,
        "space" => Key::Space,
        _ => Key::from_name(key).or_else(|| Key::from_name(&key.to_ascii_uppercase()))?,
    };
    Some((modifiers, key))
}

#[derive(Default)]
pub(super) struct Placement {
    pub(super) rect: Option<Rect>,
    next: Option<Pos2>,
}

impl Placement {
    pub(super) fn move_by(&mut self, offset: Vec2, bounds: Rect) {
        if let Some(rect) = self.rect {
            let max = (bounds.max - rect.size()).max(bounds.min);
            self.next = Some((self.next.unwrap_or(rect.min) + offset).clamp(bounds.min, max));
        }
    }

    pub(super) fn apply<'a>(&mut self, window: egui::Window<'a>) -> egui::Window<'a> {
        match self.next.take() {
            Some(pos) => window.current_pos(pos),
            None => window,
        }
    }
}

pub(super) fn bounds(ctx: &Context) -> Rect {
    let screen = ctx.content_rect();
    screen
        .shrink2(egui::vec2(8.0, 0.0))
        .with_min_y(screen.top() + CHROME_HEIGHT + 4.0)
        .with_max_y(screen.bottom() - STATUS_HEIGHT - 4.0)
}

/// Capture clicks on a window's chrome, so movement keys also work after dragging its title.
pub(super) fn focus_from_click(ctx: &Context, window: &egui::Response, input: Id) {
    if ctx
        .input(|input| {
            input
                .pointer
                .primary_pressed()
                .then(|| input.pointer.interact_pos())
                .flatten()
        })
        .is_some_and(|pos| {
            window.rect.contains(pos) && ctx.layer_id_at(pos) == Some(window.layer_id)
        })
    {
        ctx.memory_mut(|memory| memory.request_focus(input));
        ctx.request_repaint();
    }
}

impl Editor {
    pub(super) fn window_shortcuts(&mut self, ctx: &Context) {
        if self.settings_open
            || self.about_open
            || self.notifications_open
            || self.companion.open
            || self.entry_draft.is_some()
            || egui::Popup::is_any_open(ctx)
        {
            return;
        }
        let Some(action) = self.preferences.window_bindings.pressed(ctx) else {
            return;
        };
        match action {
            Action::Terminal => self.open_floating_terminal(ctx),
            Action::Editor => {
                if let Some(path) = self.pick_file_path() {
                    self.open_floating_document(path);
                }
            }
            Action::Next => self.focus_next_window(ctx),
            direction => {
                let focused = ctx.memory(|memory| memory.focused());
                let placement = self
                    .terminals
                    .floating
                    .iter_mut()
                    .find(|term| Some(term.shell.input_id()) == focused)
                    .map(|term| &mut term.placement)
                    .or_else(|| {
                        if self.hub_open || self.studio_open {
                            return None;
                        }
                        self.clean
                            .floating
                            .iter_mut()
                            .find(|file| !file.native && Some(file.input_id()) == focused)
                            .map(|file| &mut file.placement)
                    });
                if let Some(placement) = placement {
                    placement.move_by(direction.offset(), bounds(ctx));
                }
            }
        }
    }

    fn open_floating_document(&mut self, path: PathBuf) {
        if let Some(index) = self.load_file(path) {
            self.hub_open = false;
            self.studio_open = false;
            let path = self.documents[index].path.clone();
            if !self.raise_floating(&path) {
                self.detach(index);
            }
        }
    }

    fn focus_next_window(&mut self, ctx: &Context) {
        let editors = self
            .clean
            .floating
            .iter()
            .filter(|file| file.native || (!self.hub_open && !self.studio_open));
        let terminals = self.terminals.floating.iter();
        let targets: Vec<_> = editors
            .map(|file| (file.input_id(), Some(file.path.clone())))
            .chain(terminals.map(|term| (term.shell.input_id(), None::<PathBuf>)))
            .collect();
        if targets.is_empty() {
            return;
        }
        let focused = ctx.memory(|memory| memory.focused());
        let next = targets
            .iter()
            .position(|(id, _)| Some(*id) == focused)
            .map_or(0, |index| (index + 1) % targets.len());
        let (id, file) = &targets[next];
        if let Some(file) = file {
            self.raise_floating(file);
        } else if let Some(term) = self
            .terminals
            .floating
            .iter_mut()
            .find(|term| term.shell.input_id() == *id)
        {
            term.raise = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn floating_windows_open_cycle_and_move_through_editor_shortcuts() -> std::io::Result<()> {
        let project = tempfile::tempdir()?;
        let first = project.path().join("main.rs");
        let second = project.path().join("side.rs");
        std::fs::write(&first, "fn main() {}")?;
        std::fs::write(&second, "fn side() {}")?;
        let ctx = Context::default();
        let mut editor = Editor::new(&ctx, Some(project.path().to_owned()), Default::default());
        editor.open_file(first.clone());
        editor.open_floating_document(second);
        assert_eq!(
            editor.documents[editor.active.unwrap()].path,
            first.canonicalize()?
        );

        let mut draw = |key: Option<Key>| {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1366.0, 800.0))),
                ..Default::default()
            };
            if let Some(key) = key {
                let modifiers = Modifiers {
                    ctrl: true,
                    command: true,
                    alt: true,
                    ..Modifiers::NONE
                };
                input.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                });
            }
            let _ = ctx.run(input, |ctx| {
                editor.window_shortcuts(ctx);
                editor.floating_editors(ctx);
                editor.floating_terminals(ctx);
            });
            let file = editor.clean.floating[0].placement.rect;
            let shell = editor
                .terminals
                .floating
                .first()
                .and_then(|terminal| terminal.placement.rect);
            (file, shell)
        };

        draw(None);
        draw(None);
        draw(Some(Key::T));
        let (_, shell) = draw(None);
        let shell = shell.expect("floating terminal opened by keybind");
        let (_, moved_shell) = draw(Some(Key::ArrowLeft));
        assert!(moved_shell.unwrap().left() < shell.left());

        let (file, _) = draw(Some(Key::Space));
        let (moved_file, _) = draw(Some(Key::ArrowUp));
        assert!(moved_file.unwrap().top() < file.unwrap().top());
        Ok(())
    }

    #[test]
    fn window_shortcuts_have_valid_distinct_defaults_and_allow_disabling() {
        let mut bindings = Bindings::default();
        for action in Action::ALL {
            assert!(bindings.validate(action, bindings.get(action)).is_ok());
        }
        assert!(bindings.validate(Action::Left, "Ctrl+Alt+T").is_err());
        assert!(bindings.validate(Action::Left, "Ctrl+X+Y").is_err());
        bindings.0.insert(Action::Terminal, String::new());
        assert_eq!(parse(bindings.get(Action::Terminal)), None);
        assert_eq!(
            parse("ctrl+alt+left"),
            Some((Modifiers::COMMAND | Modifiers::ALT, Key::ArrowLeft))
        );
    }

    #[test]
    fn window_movement_stops_before_the_application_edges() {
        let bounds = Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(300.0, 220.0));
        let mut placement = Placement {
            rect: Some(Rect::from_min_size(
                egui::pos2(40.0, 50.0),
                egui::vec2(140.0, 120.0),
            )),
            ..Placement::default()
        };
        placement.move_by(egui::vec2(-100.0, 200.0), bounds);
        assert_eq!(placement.next, Some(egui::pos2(10.0, 120.0)));
        placement.move_by(egui::vec2(48.0, 0.0), bounds);
        assert_eq!(placement.next, Some(egui::pos2(58.0, 120.0)));
    }
}
