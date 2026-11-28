use eframe::egui::{
    self, Rect, Stroke, TextEdit, TextStyle, Ui, text::CCursor, text_edit::TextEditOutput,
};
use serde::{Deserialize, Serialize};
use std::time::Duration;

use super::Preferences;

const SLIDE_SECONDS: f64 = 0.11;
const ANIMATION_FRAME: Duration = Duration::from_millis(16);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Blinking {
    #[default]
    Blink,
    Smooth,
    Steady,
}

impl Blinking {
    pub(super) const ALL: [Self; 3] = [Self::Blink, Self::Smooth, Self::Steady];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Blink => "Blink",
            Self::Smooth => "Smooth fade",
            Self::Steady => "Steady",
        }
    }

    fn opacity(self, idle: f64) -> (f32, Option<Duration>) {
        if self == Self::Steady {
            return (1.0, None);
        }
        if idle < 0.5 {
            return (1.0, Some(Duration::from_secs_f64(0.5 - idle)));
        }
        if self == Self::Smooth {
            let phase = (idle - 0.5) * std::f64::consts::TAU;
            return (((1.0 + phase.cos()) * 0.5) as f32, Some(ANIMATION_FRAME));
        }
        let half_cycle = idle % 0.5;
        (
            if idle % 1.0 < 0.5 { 1.0 } else { 0.0 },
            Some(Duration::from_secs_f64(0.5 - half_cycle)),
        )
    }
}

#[derive(Clone, Copy)]
pub(super) struct Options {
    slide: bool,
    blinking: Blinking,
}

impl Options {
    pub(super) fn from_preferences(prefs: &Preferences) -> Self {
        Self {
            slide: prefs.smooth_caret && !prefs.reduce_motion,
            blinking: if prefs.reduce_motion {
                Blinking::Steady
            } else {
                prefs.caret_blinking
            },
        }
    }

    pub(super) fn show(self, ui: &mut Ui, edit: TextEdit<'_>) -> TextEditOutput {
        let native = ui.visuals().text_cursor.clone();
        // TextEdit still owns selection, scrolling and the IME position.
        let style = &mut ui.visuals_mut().text_cursor;
        style.stroke = Stroke::NONE;
        style.blink = false;
        style.preview = false;
        let output = edit.show(ui);
        ui.visuals_mut().text_cursor = native;
        output
    }

    pub(super) fn paint(self, ui: &Ui, output: &TextEditOutput, edited: bool) {
        let id = output.response.id.with("caret-animation");
        let ctx = ui.ctx();
        let (now, focused) = ui.input(|input| (input.time, input.focused));
        let Some(range) = output
            .cursor_range
            .filter(|_| focused && output.response.has_focus())
        else {
            ctx.data_mut(|data| data.remove::<Motion>(id));
            return;
        };
        let cursor = range.primary;
        let mut target = output.galley.pos_from_cursor(cursor);
        if target.height() <= 0.0 {
            let font = TextStyle::Monospace.resolve(ui.style());
            target.max.y = target.min.y + ui.fonts_mut(|fonts| fonts.row_height(&font));
        }
        let frame = ctx.cumulative_frame_nr();
        let mut state = ctx
            .data(|data| data.get_temp::<Motion>(id))
            .filter(|state| frame.saturating_sub(state.frame) <= 1 && state.slide == self.slide)
            .unwrap_or(Motion {
                frame,
                cursor,
                target,
                from: target,
                moved_at: now,
                active_at: now,
                slide: self.slide,
            });
        if state.cursor != cursor || state.cursor.prefer_next_row != cursor.prefer_next_row {
            state.from = if self.slide {
                state.position(now)
            } else {
                target
            };
            state.moved_at = now;
            state.active_at = now;
        } else if state.target != target {
            // A reflow or font change moves the layout even though the caret stayed put.
            state.from = target;
        }
        if edited {
            state.active_at = now;
        }
        state.frame = frame;
        state.cursor = cursor;
        state.target = target;
        ctx.data_mut(|data| data.insert_temp(id, state));

        let clip = output.text_clip_rect.expand(1.0).intersect(ui.clip_rect());
        let rect = state
            .position(now)
            .translate(output.galley_pos.to_vec2())
            .expand2(egui::vec2(0.0, 1.5));
        if !clip.intersects(rect.expand(1.0)) {
            return;
        }
        if state.from != target && now - state.moved_at < SLIDE_SECONDS {
            ctx.request_repaint_after(ANIMATION_FRAME);
        }
        let (opacity, next) = self.blinking.opacity((now - state.active_at).max(0.0));
        if let Some(next) = next {
            ctx.request_repaint_after(next);
        }
        let stroke = ui.visuals().text_cursor.stroke;
        ui.painter_at(clip).line_segment(
            [rect.center_top(), rect.center_bottom()],
            Stroke::new(stroke.width, stroke.color.gamma_multiply(opacity)),
        );
    }
}

#[derive(Clone, Copy)]
struct Motion {
    frame: u64,
    cursor: CCursor,
    target: Rect,
    from: Rect,
    moved_at: f64,
    active_at: f64,
    slide: bool,
}

impl Motion {
    fn position(self, now: f64) -> Rect {
        let progress = ((now - self.moved_at) / SLIDE_SECONDS).clamp(0.0, 1.0) as f32;
        let ease = 1.0 - (1.0 - progress).powi(3);
        Rect::from_min_max(
            self.from.min.lerp(self.target.min, ease),
            self.from.max.lerp(self.target.max, ease),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caret_slides_across_rows_and_can_retarget_midflight() {
        let from = Rect::from_min_size(egui::pos2(10.0, 12.0), egui::vec2(0.0, 16.0));
        let target = from.translate(egui::vec2(40.0, 60.0));
        let mut state = Motion {
            frame: 0,
            cursor: CCursor::default(),
            target,
            from,
            moved_at: 0.0,
            active_at: 0.0,
            slide: true,
        };
        let now = SLIDE_SECONDS / 2.0;
        let midway = state.position(now);
        assert!(from.min.x < midway.min.x && midway.min.x < target.min.x);
        assert!(from.min.y < midway.min.y && midway.min.y < target.min.y);
        state.from = midway;
        state.target = from;
        state.moved_at = now;
        assert_eq!(state.position(now), midway);
        assert_eq!(state.position(now + SLIDE_SECONDS * 2.0), from);
    }

    #[test]
    fn caret_blink_modes_distinguish_fade_blink_and_steady() {
        assert_eq!(Blinking::Blink.opacity(0.75).0, 0.0);
        assert_eq!(Blinking::Smooth.opacity(0.75).0, 0.5);
        assert_eq!(Blinking::Steady.opacity(0.75), (1.0, None));
    }
}
