pub(super) use super::i18n::{tr, trf};
use eframe::egui::{self, Color32, Context, FontId, Frame, Margin, RichText, Stroke, TextStyle};

pub(crate) const TITLE: &str = crate::brand::TITLE;

pub(super) const UNIT: f32 = 4.0;
pub(super) const SMALL: f32 = 12.5;
pub(super) const BODY: f32 = 13.5;
pub(super) const LEAD: f32 = 15.5;
pub(super) const HEADING: f32 = 20.0;
pub(super) const DISPLAY: f32 = 40.0;
pub(super) const CHROME_HEIGHT: f32 = 46.0;
pub(super) const RAIL_WIDTH: f32 = 44.0;
pub(super) const TAB_HEIGHT: f32 = 40.0;
pub(super) const BREADCRUMB_HEIGHT: f32 = 26.0;
pub(super) const STATUS_HEIGHT: f32 = 24.0;
pub(super) const PANEL_PADDING: i8 = 10;
pub(super) const CONTROL_RADIUS: u8 = 8;
pub(super) const CHECKBOX_RADIUS: u8 = 2;
pub(super) const MODAL_RADIUS: u8 = 12;
pub(super) const HOVER_SECONDS: f32 = super::motion::HOVER;
pub(super) const MIN_EDITOR_WIDTH: f32 = 320.0;
pub(super) const CHAT_COMPOSER_HEIGHT: f32 = 132.0;
pub(super) const CODE_LINE_HEIGHT: f32 = 1.32;
pub(super) const COMPACT_CODE_LINE_HEIGHT: f32 = 1.16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Theme {
    #[default]
    Obsidian,
    OledDark,
    Nocturne,
    Dark,
    Midnight,
    Violet,
    Light,
    /// Matte warm-paper light theme for screens under direct sunlight or glare.
    Daylight,
    HighContrast,
}
impl Theme {
    pub(super) const ALL: [Self; 9] = [
        Self::Obsidian,
        Self::Nocturne,
        Self::OledDark,
        Self::Dark,
        Self::Midnight,
        Self::Violet,
        Self::Light,
        Self::Daylight,
        Self::HighContrast,
    ];
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Obsidian => "Covalos Obsidian",
            Self::Nocturne => "Covalos Nocturne",
            Self::OledDark => "OLED Dark",
            Self::Dark => "Covalos Graphite",
            Self::Midnight => "Covalos Midnight",
            Self::Violet => "Covalos Violet",
            Self::Light => "Covalos Light",
            Self::Daylight => "Covalos Daylight",
            Self::HighContrast => "High Contrast",
        }
    }
    pub(super) fn uses_oled_layout(self) -> bool {
        self == Self::OledDark
    }

    pub(super) fn is_dark(self) -> bool {
        !matches!(self, Self::Light | Self::Daylight)
    }
}
#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub(super) canvas: Color32,
    pub(super) surface: Color32,
    pub(super) inset: Color32,
    pub(super) elevated: Color32,
    pub(super) hover: Color32,
    pub(super) border: Color32,
    pub(super) control_border: Color32,
    pub(super) text: Color32,
    pub(super) secondary: Color32,
    pub(super) muted: Color32,
    pub(super) disabled: Color32,
    pub(super) accent: Color32,
    pub(super) accent_hover: Color32,
    pub(super) accent_bg: Color32,
    pub(super) success: Color32,
    pub(super) error: Color32,
    pub(super) warning: Color32,
    pub(super) syntax_string: Color32,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) syntax_number: Color32,
    /// Text caret and the selection tint used by every text field and the code editor.
    pub(super) caret: Color32,
    pub(super) selection: Color32,
}
impl Theme {
    pub(super) fn colors(self) -> Palette {
        match self {
            // Charcoal chrome with a slightly darker writing surface and a lime accent.
            Self::Obsidian => Palette {
                canvas: Color32::from_rgb(16, 19, 16),
                surface: Color32::from_rgb(29, 34, 29),
                inset: Color32::from_rgb(10, 13, 11),
                elevated: Color32::from_rgb(35, 40, 35),
                hover: Color32::from_rgb(48, 55, 48),
                border: Color32::from_rgb(52, 59, 52),
                control_border: Color32::from_rgb(81, 91, 80),
                text: Color32::from_rgb(243, 246, 238),
                secondary: Color32::from_rgb(186, 196, 183),
                muted: Color32::from_rgb(152, 164, 149),
                disabled: Color32::from_rgb(104, 116, 100),
                accent: Color32::from_rgb(213, 247, 132),
                accent_hover: Color32::from_rgb(228, 255, 165),
                accent_bg: Color32::from_rgb(48, 61, 32),
                success: Color32::from_rgb(132, 223, 187),
                error: Color32::from_rgb(255, 147, 142),
                warning: Color32::from_rgb(246, 204, 128),
                syntax_string: Color32::from_rgb(165, 230, 184),
                syntax_number: Color32::from_rgb(249, 185, 135),
                caret: Color32::from_rgb(213, 247, 132),
                selection: Color32::from_rgba_unmultiplied(213, 247, 132, 60),
            },
            // True black canvas with pure neutral grays stepping up by value and a pale
            // ice-blue accent matching the OLED dither backdrop.
            Self::OledDark => Palette {
                canvas: Color32::from_rgb(0, 0, 0),
                inset: Color32::from_rgb(3, 4, 5),
                surface: Color32::from_rgb(8, 9, 11),
                elevated: Color32::from_rgb(16, 18, 20),
                hover: Color32::from_rgb(25, 27, 32),
                border: Color32::from_rgb(32, 35, 40),
                control_border: Color32::from_rgb(55, 59, 64),
                text: Color32::from_rgb(241, 244, 247),
                secondary: Color32::from_rgb(186, 192, 195),
                muted: Color32::from_rgb(151, 155, 160),
                disabled: Color32::from_rgb(101, 107, 112),
                accent: Color32::from_rgb(154, 203, 255),
                accent_hover: Color32::from_rgb(198, 225, 255),
                accent_bg: Color32::from_rgb(18, 42, 66),
                success: Color32::from_rgb(126, 224, 176),
                error: Color32::from_rgb(255, 140, 156),
                warning: Color32::from_rgb(244, 202, 128),
                syntax_string: Color32::from_rgb(149, 223, 204),
                syntax_number: Color32::from_rgb(249, 188, 146),
                caret: Color32::from_rgb(154, 203, 255),
                selection: Color32::from_rgba_unmultiplied(154, 203, 255, 60),
            },
            // Plum-charcoal surfaces, ivory text, low-contrast hairlines and a peach accent.
            Self::Nocturne => Palette {
                canvas: Color32::from_rgb(25, 21, 29),
                surface: Color32::from_rgb(39, 32, 45),
                inset: Color32::from_rgb(17, 15, 21),
                elevated: Color32::from_rgb(48, 39, 50),
                hover: Color32::from_rgb(62, 50, 62),
                border: Color32::from_rgb(64, 51, 66),
                control_border: Color32::from_rgb(105, 84, 103),
                text: Color32::from_rgb(249, 238, 241),
                secondary: Color32::from_rgb(211, 191, 203),
                muted: Color32::from_rgb(180, 158, 175),
                disabled: Color32::from_rgb(128, 107, 126),
                accent: Color32::from_rgb(255, 181, 141),
                accent_hover: Color32::from_rgb(255, 206, 170),
                accent_bg: Color32::from_rgb(73, 46, 41),
                success: Color32::from_rgb(144, 223, 204),
                error: Color32::from_rgb(255, 149, 172),
                warning: Color32::from_rgb(250, 210, 122),
                syntax_string: Color32::from_rgb(153, 224, 204),
                syntax_number: Color32::from_rgb(255, 181, 141),
                caret: Color32::from_rgb(255, 181, 141),
                selection: Color32::from_rgba_unmultiplied(255, 181, 141, 60),
            },
            Self::Dark => Palette {
                canvas: Color32::from_rgb(28, 32, 33),
                surface: Color32::from_rgb(35, 40, 41),
                inset: Color32::from_rgb(25, 28, 29),
                elevated: Color32::from_rgb(43, 49, 50),
                hover: Color32::from_rgb(52, 60, 60),
                border: Color32::from_rgb(61, 70, 70),
                control_border: Color32::from_rgb(89, 101, 104),
                text: Color32::from_rgb(240, 246, 245),
                secondary: Color32::from_rgb(195, 206, 205),
                muted: Color32::from_rgb(162, 176, 174),
                disabled: Color32::from_rgb(114, 122, 124),
                accent: Color32::from_rgb(143, 228, 206),
                accent_hover: Color32::from_rgb(183, 246, 221),
                accent_bg: Color32::from_rgb(32, 62, 57),
                success: Color32::from_rgb(137, 202, 171),
                error: Color32::from_rgb(239, 147, 154),
                warning: Color32::from_rgb(224, 187, 128),
                syntax_string: Color32::from_rgb(173, 204, 164),
                syntax_number: Color32::from_rgb(224, 183, 144),
                caret: Color32::from_rgb(143, 228, 206),
                selection: Color32::from_rgba_unmultiplied(143, 228, 206, 60),
            },
            Self::Midnight => Palette {
                canvas: Color32::from_rgb(15, 25, 41),
                surface: Color32::from_rgb(20, 33, 54),
                inset: Color32::from_rgb(12, 20, 34),
                elevated: Color32::from_rgb(28, 43, 66),
                hover: Color32::from_rgb(36, 54, 80),
                border: Color32::from_rgb(42, 63, 89),
                control_border: Color32::from_rgb(69, 92, 125),
                text: Color32::from_rgb(236, 250, 255),
                secondary: Color32::from_rgb(185, 206, 230),
                muted: Color32::from_rgb(148, 171, 200),
                disabled: Color32::from_rgb(97, 120, 147),
                accent: Color32::from_rgb(244, 213, 145),
                accent_hover: Color32::from_rgb(255, 227, 179),
                accent_bg: Color32::from_rgb(66, 53, 34),
                success: Color32::from_rgb(137, 202, 171),
                error: Color32::from_rgb(239, 147, 154),
                warning: Color32::from_rgb(224, 187, 128),
                syntax_string: Color32::from_rgb(173, 204, 164),
                syntax_number: Color32::from_rgb(224, 183, 144),
                caret: Color32::from_rgb(244, 213, 145),
                selection: Color32::from_rgba_unmultiplied(244, 213, 145, 60),
            },
            Self::Violet => Palette {
                canvas: Color32::from_rgb(32, 27, 48),
                surface: Color32::from_rgb(40, 33, 56),
                inset: Color32::from_rgb(26, 22, 39),
                elevated: Color32::from_rgb(51, 42, 72),
                hover: Color32::from_rgb(66, 54, 91),
                border: Color32::from_rgb(68, 55, 97),
                control_border: Color32::from_rgb(99, 86, 127),
                text: Color32::from_rgb(245, 239, 255),
                secondary: Color32::from_rgb(206, 195, 226),
                muted: Color32::from_rgb(181, 166, 206),
                disabled: Color32::from_rgb(127, 113, 154),
                accent: Color32::from_rgb(205, 178, 255),
                accent_hover: Color32::from_rgb(228, 215, 255),
                accent_bg: Color32::from_rgb(70, 49, 102),
                success: Color32::from_rgb(137, 202, 171),
                error: Color32::from_rgb(239, 147, 154),
                warning: Color32::from_rgb(224, 187, 128),
                syntax_string: Color32::from_rgb(173, 204, 164),
                syntax_number: Color32::from_rgb(224, 183, 144),
                caret: Color32::from_rgb(205, 178, 255),
                selection: Color32::from_rgba_unmultiplied(205, 178, 255, 60),
            },
            Self::Light => Palette {
                canvas: Color32::from_rgb(239, 243, 244),
                surface: Color32::from_rgb(246, 248, 250),
                inset: Color32::from_rgb(252, 254, 255),
                elevated: Color32::from_rgb(255, 255, 255),
                hover: Color32::from_rgb(228, 235, 237),
                border: Color32::from_rgb(209, 220, 224),
                control_border: Color32::from_rgb(131, 149, 155),
                text: Color32::from_rgb(20, 37, 47),
                secondary: Color32::from_rgb(53, 76, 86),
                muted: Color32::from_rgb(75, 99, 110),
                disabled: Color32::from_rgb(119, 133, 142),
                accent: Color32::from_rgb(7, 94, 121),
                accent_hover: Color32::from_rgb(1, 76, 98),
                accent_bg: Color32::from_rgb(209, 236, 244),
                success: Color32::from_rgb(34, 111, 76),
                error: Color32::from_rgb(175, 43, 59),
                warning: Color32::from_rgb(135, 88, 13),
                syntax_string: Color32::from_rgb(44, 103, 60),
                syntax_number: Color32::from_rgb(145, 76, 25),
                caret: Color32::from_rgb(7, 94, 121),
                selection: Color32::from_rgba_unmultiplied(7, 94, 121, 60),
            },
            // Matte warm paper for glare: no burnt-out white anywhere in the chrome, near-black
            // ink, firm borders and a selection that stays visible under direct light.
            Self::Daylight => Palette {
                canvas: Color32::from_rgb(239, 233, 218),
                surface: Color32::from_rgb(245, 239, 227),
                inset: Color32::from_rgb(251, 246, 234),
                elevated: Color32::from_rgb(255, 251, 240),
                hover: Color32::from_rgb(231, 223, 205),
                border: Color32::from_rgb(210, 199, 175),
                control_border: Color32::from_rgb(132, 119, 97),
                text: Color32::from_rgb(38, 30, 23),
                secondary: Color32::from_rgb(72, 62, 49),
                muted: Color32::from_rgb(101, 84, 63),
                disabled: Color32::from_rgb(136, 121, 99),
                accent: Color32::from_rgb(153, 63, 33),
                accent_hover: Color32::from_rgb(128, 49, 18),
                accent_bg: Color32::from_rgb(245, 217, 200),
                success: Color32::from_rgb(22, 98, 60),
                error: Color32::from_rgb(158, 30, 44),
                warning: Color32::from_rgb(112, 70, 0),
                syntax_string: Color32::from_rgb(24, 98, 36),
                syntax_number: Color32::from_rgb(146, 60, 0),
                caret: Color32::from_rgb(153, 63, 33),
                selection: Color32::from_rgba_unmultiplied(153, 63, 33, 60),
            },
            Self::HighContrast => Palette {
                canvas: Color32::from_rgb(0, 0, 0),
                surface: Color32::from_rgb(6, 6, 6),
                inset: Color32::from_rgb(0, 0, 0),
                elevated: Color32::from_rgb(16, 16, 16),
                hover: Color32::from_rgb(37, 37, 37),
                border: Color32::from_rgb(154, 154, 154),
                control_border: Color32::from_rgb(210, 210, 210),
                text: Color32::from_rgb(255, 255, 255),
                secondary: Color32::from_rgb(235, 235, 235),
                muted: Color32::from_rgb(194, 194, 194),
                disabled: Color32::from_rgb(150, 150, 150),
                accent: Color32::from_rgb(218, 202, 255),
                accent_hover: Color32::from_rgb(243, 235, 255),
                accent_bg: Color32::from_rgb(47, 31, 67),
                success: Color32::from_rgb(153, 255, 190),
                error: Color32::from_rgb(255, 168, 175),
                warning: Color32::from_rgb(255, 224, 135),
                syntax_string: Color32::from_rgb(183, 240, 169),
                syntax_number: Color32::from_rgb(255, 208, 152),
                caret: Color32::from_rgb(255, 255, 255),
                selection: Color32::from_rgba_unmultiplied(218, 202, 255, 96),
            },
        }
    }
}
thread_local! {
    // egui renders on its UI thread. Each test and viewport installs its palette before drawing.
    static OPAQUE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static ACTIVE_THEME: std::cell::Cell<Theme> = const { std::cell::Cell::new(Theme::Obsidian) };
    static SURFACE_BRIGHTNESS: std::cell::Cell<f32> = const { std::cell::Cell::new(0.35) };
}
pub(super) fn active() -> Theme {
    ACTIVE_THEME.with(|theme| theme.get())
}

pub(super) fn set_brightness(brightness: f32) {
    let clamped = if brightness.is_finite() {
        brightness.clamp(0.0, 1.0)
    } else {
        0.35
    };
    SURFACE_BRIGHTNESS.with(|b| b.set(clamped));
}

fn shift_rgb(color: Color32, delta: i16) -> Color32 {
    let apply = |c: u8| (i16::from(c) + delta).clamp(0, 255) as u8;
    Color32::from_rgba_unmultiplied(
        apply(color.r()),
        apply(color.g()),
        apply(color.b()),
        color.a(),
    )
}

pub(super) fn colors() -> Palette {
    let theme = ACTIVE_THEME.with(|theme| theme.get());
    let mut palette = theme.colors();
    if theme.is_dark() && !matches!(theme, Theme::HighContrast | Theme::OledDark) {
        let brightness = SURFACE_BRIGHTNESS.with(|b| b.get());
        let delta = ((brightness - 0.35) * 32.0).round() as i16;
        if delta != 0 {
            palette.canvas = shift_rgb(palette.canvas, delta);
            palette.surface = shift_rgb(palette.surface, delta);
            palette.inset = shift_rgb(palette.inset, (delta * 3) / 4);
            palette.elevated = shift_rgb(palette.elevated, delta);
            palette.hover = shift_rgb(palette.hover, delta);
            palette.border = shift_rgb(palette.border, delta);
            palette.control_border = shift_rgb(palette.control_border, delta);
        }
    }
    palette
}

const READING_FAMILY: &str = "Source Sans 3";
const HEADING_FAMILY: &str = "Source Sans 3 Semibold";

pub(super) fn reading_font(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(READING_FAMILY.into()))
}

pub(super) fn heading_font(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(HEADING_FAMILY.into()))
}

pub(super) fn install_fonts(ctx: &Context, ubuntu: bool, hack: bool) {
    let mut definitions = egui::FontDefinitions::default();
    definitions.font_data.insert(
        "Geist".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../../assets/fonts/Geist.ttf"
        ))),
    );
    definitions.font_data.insert(
        "IBM Plex Mono".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../../assets/fonts/IBMPlexMono.ttf"
        ))),
    );
    for (family, bundled, use_alternative) in [
        (egui::FontFamily::Proportional, "Geist", ubuntu),
        (egui::FontFamily::Monospace, "IBM Plex Mono", hack),
    ] {
        let fonts = definitions.families.entry(family).or_default();
        fonts.insert(
            if use_alternative {
                1.min(fonts.len())
            } else {
                0
            },
            bundled.into(),
        );
    }
    for (family, font) in [
        (
            READING_FAMILY,
            include_bytes!("../../assets/fonts/SourceSans3-Regular.ttf").as_slice(),
        ),
        (
            HEADING_FAMILY,
            include_bytes!("../../assets/fonts/SourceSans3-Semibold.ttf").as_slice(),
        ),
    ] {
        definitions.font_data.insert(
            family.into(),
            std::sync::Arc::new(egui::FontData::from_static(font)),
        );
        let mut fallbacks = definitions.families[&egui::FontFamily::Proportional].clone();
        fallbacks.insert(0, family.into());
        definitions
            .families
            .insert(egui::FontFamily::Name(family.into()), fallbacks);
    }
    ctx.set_fonts(definitions);
}

pub(super) fn install(ctx: &Context, font_size: f32, high_contrast: bool, theme: Theme) {
    ACTIVE_THEME.with(|active| active.set(theme));
    let mut style = egui::Style::default();
    style.spacing.item_spacing = egui::vec2(8.0, 4.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.window_margin = Margin::same(20);
    style.spacing.menu_margin = Margin::same(5);
    style.spacing.indent = 16.0;
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating_width = 3.0;
    style.animation_time = HOVER_SECONDS;
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(BODY));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(BODY));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(SMALL));
    style
        .text_styles
        .insert(TextStyle::Heading, heading_font(HEADING));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(font_size));
    let visuals = &mut style.visuals;
    *visuals = if theme.is_dark() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    let prominent_borders = high_contrast || theme == Theme::HighContrast;
    OPAQUE.set(prominent_borders);
    let border = if high_contrast {
        colors().secondary
    } else {
        colors().border
    };
    visuals.override_text_color = Some(colors().text);
    visuals.weak_text_color = Some(colors().muted);
    visuals.panel_fill = colors().canvas;
    visuals.window_fill = glass_fill(244);
    visuals.window_highlight_topmost = true;
    visuals.window_stroke = Stroke::new(
        1.0_f32,
        if high_contrast {
            colors().secondary
        } else {
            colors().control_border
        },
    );
    visuals.window_corner_radius = MODAL_RADIUS.into();

    visuals.window_shadow = floating_shadow(theme, 28);
    visuals.popup_shadow = floating_shadow(theme, 18);
    visuals.menu_corner_radius = 10.into();
    visuals.extreme_bg_color = colors().inset;
    visuals.faint_bg_color = colors().surface;
    visuals.selection.bg_fill = colors().selection;
    visuals.selection.stroke = Stroke::new(1.0_f32, colors().accent_hover);
    visuals.hyperlink_color = colors().accent_hover;
    visuals.text_cursor.stroke = Stroke::new(2.0_f32, colors().caret);
    visuals.indent_has_left_vline = true;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, colors().text);
    visuals.disabled_alpha = 0.5;
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = CONTROL_RADIUS.into();
        widget.bg_stroke = if theme.uses_oled_layout() || prominent_borders {
            Stroke::new(1.0_f32, border)
        } else {
            Stroke::NONE
        };
        widget.fg_stroke = Stroke::new(1.0_f32, colors().text);
        widget.bg_fill = colors().elevated;
        widget.weak_bg_fill = Color32::TRANSPARENT;
    }
    visuals.widgets.hovered.bg_fill = colors().hover;
    visuals.widgets.hovered.weak_bg_fill = colors().hover;
    if theme.uses_oled_layout() || prominent_borders {
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, colors().control_border);
    }
    visuals.widgets.open.weak_bg_fill = colors().accent_bg;
    visuals.widgets.hovered.expansion = 0.0;
    visuals.widgets.active.bg_fill = colors().accent_bg;
    visuals.widgets.active.weak_bg_fill = colors().accent_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, colors().accent);
    let mode = if theme.is_dark() {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(mode);
    ctx.set_style_of(mode, style);
}

/// Soft drop shadow for popups, menus and floating windows; stronger on dark themes so
/// elevated surfaces separate from near-black backgrounds.
pub(super) fn floating_shadow(theme: Theme, blur: u8) -> egui::Shadow {
    egui::Shadow {
        offset: [0, i8::try_from(blur / 3).unwrap_or(8)],
        blur,
        spread: 0,
        color: Color32::from_black_alpha(if theme.is_dark() { 202 } else { 78 }),
    }
}

/// Hand cursor over the small, enabled, click-only control under the pointer (buttons,
/// tabs, rows, chips) when it did not choose a cursor itself. Large click areas such as
/// empty backgrounds, and text fields (which also sense drags), keep the default cursor.
pub(super) fn pointer_cursor(ctx: &Context) {
    let Some(hit) = ctx.viewport(|viewport| viewport.hits.click) else {
        return;
    };
    let size = hit.interact_rect.size();
    let control = hit.enabled
        && hit.sense.senses_click()
        && !hit.sense.senses_drag()
        && size.x <= 640.0
        && size.y <= 72.0;
    if control && ctx.output(|o| o.cursor_icon) == egui::CursorIcon::Default {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// Shows the hand cursor over an interactive control and returns it unchanged.
pub(super) fn pointer(response: egui::Response) -> egui::Response {
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Dimensions of the rounded panels used by OLED Dark.
pub(super) const ISLAND_RADIUS: u8 = 13;
pub(super) const ISLAND_GAP: i8 = 4;

/// Window chrome (title bar, activity rail, status bar): flat, on the continuous outer shell.
pub(super) fn panel_frame(margin: Margin) -> Frame {
    Frame::new().fill(colors().canvas).inner_margin(margin)
}

/// Draw a subtle resize highlight without changing the panel's control styles.
pub(super) fn show_resizable_side_panel<R>(
    panel: egui::SidePanel,
    ctx: &Context,
    show: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let normal = ctx.style();
    let mut resize = (*normal).clone();
    resize.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, colors().control_border);
    resize.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, colors().control_border);
    ctx.set_style(resize);
    let result = panel.show(ctx, |ui| {
        ui.set_style(normal.clone());
        show(ui)
    });
    ctx.set_style(normal);
    result
}

/// Use translucent overlays only for chrome. The text buffer keeps a solid background.
pub(super) fn glass_fill(alpha: u8) -> Color32 {
    let c = colors();
    if OPAQUE.get() || active() == Theme::HighContrast {
        return c.surface;
    }
    let tint = super::motion::blend(c.elevated, c.accent, 0.035);
    Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), alpha)
}

pub(super) fn glass_edge(focused: bool) -> Color32 {
    let c = colors();
    if OPAQUE.get() || active() == Theme::HighContrast {
        return if focused { c.accent } else { c.secondary };
    }
    super::motion::blend(
        c.control_border,
        c.accent,
        if focused { 0.64 } else { 0.09 },
    )
}

pub(super) fn floating_frame(ctx: &Context, id: egui::Id, margin: Margin) -> Frame {
    let focused = ctx.top_layer_id().is_some_and(|layer| layer.id == id);
    Frame::new()
        .inner_margin(margin)
        .corner_radius(14)
        .fill(if focused {
            glass_fill(244)
        } else {
            colors().surface
        })
        .stroke(Stroke::new(
            if focused { 1.6_f32 } else { 1.0_f32 },
            glass_edge(focused),
        ))
        .shadow(floating_shadow(active(), if focused { 46 } else { 22 }))
}

pub(super) fn dimmer() -> Color32 {
    Color32::from_black_alpha(if active().is_dark() { 156 } else { 86 })
}

/// Docked tools sit above the shell and below floating windows.
pub(super) fn sidebar_frame(margin: Margin) -> Frame {
    island(margin).outer_margin(Margin {
        left: 2,
        right: 5,
        top: 0,
        bottom: 4,
    })
}

pub(super) fn island(margin: Margin) -> Frame {
    Frame::new()
        .fill(colors().surface)
        .inner_margin(margin)
        .outer_margin(Margin::same(ISLAND_GAP))
        .corner_radius(ISLAND_RADIUS)
        .stroke(Stroke::new(1.0_f32, colors().border))
        .shadow(floating_shadow(active(), 10))
}

/// Writing surface between the workbench side panels.
pub(super) fn editor_frame() -> Frame {
    Frame::new()
        .fill(colors().inset)
        .outer_margin(Margin {
            left: 2,
            right: 6,
            top: 0,
            bottom: 4,
        })
        .corner_radius(if active().uses_oled_layout() {
            ISLAND_RADIUS
        } else {
            8
        })
        .stroke(Stroke::new(1.0_f32, colors().border))
}

/// Right-side conversation surface.
pub(super) fn side_island(margin: Margin) -> Frame {
    island(margin)
        .outer_margin(Margin {
            left: 2,
            right: 7,
            top: 0,
            bottom: 4,
        })
        .fill(super::motion::blend(
            colors().surface,
            colors().elevated,
            0.32,
        ))
}

pub(super) fn placeholder(text: impl Into<egui::WidgetText>) -> RichText {
    let text = text.into();
    let color = colors()
        .text
        .gamma_multiply(if active() == Theme::HighContrast {
            0.68
        } else {
            0.54
        });
    match text {
        egui::WidgetText::RichText(text) => (*text).clone().color(color),
        other => RichText::new(tr(other.text())).color(color),
    }
}

pub(super) fn muted(text: impl Into<String>) -> RichText {
    let text = text.into();
    RichText::new(tr(&text)).size(SMALL).color(colors().muted)
}

pub(super) fn secondary(text: impl Into<String>) -> RichText {
    let text = text.into();
    RichText::new(tr(&text))
        .font(reading_font(BODY))
        .color(colors().secondary)
}

pub(super) fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(tr(text)).strong().color(colors().canvas))
        .fill(colors().accent)
        .stroke(Stroke::NONE)
        .corner_radius(CONTROL_RADIUS)
}

/// A text input with room to breathe: inset fill, 10x8 padding, a quiet 1px border that
/// eases to the accent while focused. The caller configures `edit` (hint, rows, width,
/// limits); the field draws the frame, so `edit` should not draw its own.
pub(super) fn text_field(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash,
    edit: egui::TextEdit<'_>,
) -> egui::Response {
    let id = ui.make_persistent_id(salt);
    let focused = ui.memory(|m| m.has_focus(id));
    let progress = super::motion::state(ui, id.with("focus-ring"), focused, super::motion::CONTROL);
    let stroke = super::motion::blend(
        colors().border,
        colors().accent.gamma_multiply(0.75),
        progress,
    );
    Frame::new()
        .fill(colors().inset)
        .stroke(Stroke::new(1.0_f32, stroke))
        .corner_radius(CONTROL_RADIUS)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.add(edit.id(id).frame(false).margin(Margin::ZERO))
        })
        .inner
}

pub(super) fn search_field(
    ui: &mut egui::Ui,
    salt: &str,
    text: &mut String,
    hint: &str,
    limit: usize,
) -> egui::Response {
    let id = ui.make_persistent_id(salt);
    let focused = ui.memory(|m| m.has_focus(id));
    let progress = super::motion::state(ui, id.with("focus-ring"), focused, super::motion::CONTROL);
    let stroke = super::motion::blend(colors().control_border, colors().accent, progress);
    Frame::new()
        .fill(colors().inset)
        .stroke(Stroke::new(1.0_f32, stroke))
        .corner_radius(CONTROL_RADIUS)
        .inner_margin(Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (r, icon) =
                    ui.allocate_exact_size(egui::vec2(14.0, 21.0), egui::Sense::click());
                draw_icon_sized(ui.painter(), r.center(), Icon::Search, colors().muted, 13.0);
                let width = ui.available_width() - if text.is_empty() { 0.0 } else { 26.0 };
                let input = ui.add(
                    egui::TextEdit::singleline(text)
                        .margin(Margin::ZERO)
                        .id(id)
                        .frame(false)
                        .desired_width(width.max(16.0))
                        .hint_text(super::theme::placeholder(tr(hint)))
                        .char_limit(limit),
                );
                if icon.clicked() {
                    input.request_focus();
                }
                if !text.is_empty()
                    && icon_button_sized(ui, Icon::Close, "Clear filter", false, 20.0).clicked()
                {
                    text.clear();
                    input.request_focus();
                    let mut response = input;
                    response.mark_changed();
                    return response;
                }
                input
            })
            .inner
        })
        .inner
}

pub(super) fn checkbox(
    ui: &mut egui::Ui,
    checked: &mut bool,
    label: impl Into<egui::WidgetText>,
) -> egui::Response {
    ui.scope(|ui| {
        let visuals = &mut ui.style_mut().visuals.widgets;
        for state in [
            &mut visuals.inactive,
            &mut visuals.hovered,
            &mut visuals.active,
            &mut visuals.open,
        ] {
            state.corner_radius = CHECKBOX_RADIUS.into();
        }
        if !active().uses_oled_layout() && visuals.inactive.bg_stroke.is_empty() {
            // An unchecked control still needs a visible edge.
            visuals.inactive.bg_stroke = Stroke::new(1.0_f32, colors().control_border);
            visuals.hovered.bg_stroke = Stroke::new(1.0_f32, colors().secondary);
        }
        ui.checkbox(checked, label)
    })
    .inner
}

/// The dot-matrix loader; it draws a still frame itself when motion is off or the
/// window is in the background.
pub(super) fn busy_indicator(ui: &mut egui::Ui) -> egui::Response {
    super::dot_loader::dot_glyph(
        ui,
        14.0,
        super::dot_loader::LoaderPattern::Blocks,
        colors().accent,
    )
}

pub(super) fn section(ui: &mut egui::Ui, title: &str, description: &str) {
    ui.label(RichText::new(tr(title)).font(heading_font(LEAD)).strong());
    if !description.is_empty() {
        ui.add(egui::Label::new(secondary(description)).wrap());
    }
    ui.add_space(UNIT * 3.0);
}

pub(super) fn row(ui: &mut egui::Ui, label: &str, detail: &str, selected: bool) -> egui::Response {
    let (label, detail) = (tr(label), tr(detail));
    let height = ui.spacing().interact_size.y.max(24.0);
    let response = ui.add_sized(
        [ui.available_width(), height],
        egui::Button::new("").frame(false).selected(selected),
    );
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::SelectableLabel, true, label));
    let painter = ui.painter_at(response.rect);
    let hovered = super::motion::state(
        ui,
        response.id.with("row-hover"),
        response.hovered(),
        super::motion::HOVER,
    );
    let selection = super::motion::state(
        ui,
        response.id.with("row-selection"),
        selected,
        super::motion::CONTROL,
    );
    let fill = super::motion::blend(
        colors().hover.gamma_multiply(hovered),
        colors().accent_bg,
        selection,
    );
    painter.rect_filled(response.rect, 4, fill);
    if selected {
        painter.rect_filled(
            egui::Rect::from_min_size(
                response.rect.left_top() + egui::vec2(0.0, 4.0),
                egui::vec2(2.0, height - 8.0),
            ),
            1,
            colors().accent,
        );
    }
    let detail_width = if detail.is_empty() { 0.0 } else { 104.0 };
    let max_width = (response.rect.width() - 24.0 - detail_width).max(1.0);
    let galley = ui.fonts_mut(|fonts| {
        fonts.layout_job(egui::text::LayoutJob {
            wrap: egui::text::TextWrapping {
                max_width,
                max_rows: 1,
                break_anywhere: true,
                ..Default::default()
            },
            ..egui::text::LayoutJob::simple(
                label.to_owned(),
                FontId::proportional(BODY),
                if selected {
                    colors().text
                } else {
                    colors().secondary
                },
                max_width,
            )
        })
    });
    painter.galley(
        response.rect.left_center() + egui::vec2(12.0, -galley.size().y / 2.0),
        galley,
        colors().text,
    );
    if !detail.is_empty() {
        painter.text(
            response.rect.right_center() - egui::vec2(12.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            detail,
            FontId::proportional(SMALL),
            colors().muted,
        );
    }
    if response.has_focus() {
        painter.rect_stroke(
            response.rect,
            4,
            Stroke::new(1.0_f32, colors().accent),
            egui::StrokeKind::Inside,
        );
    }
    pointer(response)
}

/// Interface icons. Everything except the COVALOS mark is a Lucide icon (ISC) rasterized to a
/// mipmapped mask, so every surface shares one stroke weight, grid and corner language.
// The full interface vocabulary is declared up front so new surfaces reuse it instead of
// drawing ad-hoc glyphs; not every icon is placed yet.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Icon {
    Brand,
    Home,
    Explorer,
    Search,
    Git,
    Hub,
    Settings,
    Close,
    Add,
    Refresh,
    Minimize,
    Maximize,
    Restore,
    Code,
    Terminal,
    Folder,
    FolderOpen,
    ChevronRight,
    ChevronDown,
    Play,
    Pause,
    Save,
    Bell,
    PanelLeft,
    PanelBottom,
    Detach,
    Dock,
    More,
    Check,
    Alert,
    Send,
    Stop,
    History,
    Commit,
    Diff,
    Sparkles,
    Collapse,
    FilePlus,
    Focus,
    Palette,
    Languages,
    Sliders,
    Undo,
    Trash,
    ExternalLink,
    Copy,
    Compare,
    Grip,
    Layers,
    Back,
    ChevronUp,
    ArrowDown,
    Library,
    Connectors,
    Heart,
    Star,
    Download,
    Package,
    Book,
    Offline,
    Globe,
    Blocks,
    Type,
    Chart,
    Image,
    Template,
    Wand,
    Clipboard,
    Shield,
    Warning,
    Spinner,
}

impl Icon {
    pub(super) fn asset(self) -> Option<&'static str> {
        Some(match self {
            Self::Brand => return None,
            Self::Home => "lucide-house",
            Self::Explorer => "lucide-files",
            Self::Search => "lucide-search",
            Self::Git => "lucide-git-branch",
            Self::Hub => "lucide-bot",
            Self::Settings => "lucide-settings",
            Self::Close => "lucide-x",
            Self::Add => "lucide-plus",
            Self::Refresh => "lucide-refresh-cw",
            Self::Minimize => "lucide-minus",
            Self::Maximize => "lucide-square",
            Self::Restore => "lucide-copy",
            Self::Code => "lucide-code",
            Self::Terminal => "lucide-square-terminal",
            Self::Folder => "lucide-folder",
            Self::FolderOpen => "lucide-folder-open",
            Self::ChevronRight => "lucide-chevron-right",
            Self::ChevronDown => "lucide-chevron-down",
            Self::Play => "lucide-play",
            Self::Pause => "lucide-pause",
            Self::Save => "lucide-save",
            Self::Bell => "lucide-bell",
            Self::PanelLeft => "lucide-panel-left",
            Self::PanelBottom => "lucide-panel-bottom",
            Self::Detach => "lucide-picture-in-picture-2",
            Self::Dock => "lucide-arrow-down-to-line",
            Self::More => "lucide-ellipsis",
            Self::Check => "lucide-check",
            Self::Alert => "lucide-circle-alert",
            Self::Send => "lucide-arrow-up",
            Self::Stop => "lucide-circle-stop",
            Self::History => "lucide-history",
            Self::Commit => "lucide-git-commit-horizontal",
            Self::Diff => "lucide-file-diff",
            Self::Sparkles => "lucide-sparkles",
            Self::Collapse => "lucide-chevrons-down-up",
            Self::FilePlus => "lucide-file-plus",
            Self::Focus => "lucide-focus",
            Self::Palette => "lucide-palette",
            Self::Languages => "lucide-languages",
            Self::Sliders => "lucide-sliders-horizontal",
            Self::Undo => "lucide-undo-2",
            Self::Trash => "lucide-trash-2",
            Self::ExternalLink => "lucide-external-link",
            Self::Copy => "lucide-copy",
            Self::Compare => "lucide-git-compare",
            Self::Grip => "lucide-grip-vertical",
            Self::Layers => "lucide-layers",
            Self::Back => "lucide-chevron-left",
            Self::ChevronUp => "lucide-chevron-up",
            Self::ArrowDown => "lucide-chevron-down",
            Self::Library => "lucide-library-big",
            Self::Connectors => "lucide-blocks",
            Self::Heart => "lucide-heart",
            Self::Star => "lucide-star",
            Self::Download => "lucide-download",
            Self::Package => "lucide-package",
            Self::Book => "lucide-book-open",
            Self::Offline => "lucide-wifi-off",
            Self::Globe => "lucide-globe",
            Self::Blocks => "lucide-blocks",
            Self::Type => "lucide-type",
            Self::Chart => "lucide-chart-column",
            Self::Image => "lucide-image",
            Self::Template => "lucide-layout-template",
            Self::Wand => "lucide-wand-sparkles",
            Self::Clipboard => "lucide-clipboard-copy",
            Self::Shield => "lucide-shield-check",
            Self::Warning => "lucide-triangle-alert",
            Self::Spinner => "lucide-loader-circle",
        })
    }
}

/// Standard interface icon size in points (Lucide's 24 px grid drawn at 16 pt).
pub(super) const ICON_SIZE: f32 = 16.0;

pub(super) fn icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    selected: bool,
) -> egui::Response {
    icon_button_sized(ui, icon, label, selected, 32.0)
}

pub(super) fn icon_button_sized(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    side: f32,
) -> egui::Response {
    let response = ui.add(
        egui::Button::new("")
            .small()
            .frame(false)
            .selected(selected)
            .min_size(egui::Vec2::splat(side)),
    );
    #[cfg(test)]
    super::motion::record(ui, label, response.rect);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let hover = response.hovered() || response.has_focus();
    let color = if selected || hover {
        colors().accent_hover
    } else {
        colors().muted
    };
    let progress = ui.ctx().animate_bool_with_easing(
        response.id.with("hover"),
        hover,
        egui::emath::easing::cubic_out,
    );
    if selected || progress > 0.0 {
        ui.painter().rect_filled(
            response.rect.shrink(1.0),
            8,
            if selected {
                colors().elevated
            } else {
                colors().hover.gamma_multiply(progress)
            },
        );
    }
    if selected {
        ui.painter().rect_stroke(
            response.rect.shrink(1.0),
            8,
            Stroke::new(1.0_f32, colors().border),
            egui::StrokeKind::Inside,
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect,
            8,
            Stroke::new(1.0_f32, colors().accent),
            egui::StrokeKind::Inside,
        );
    }
    let press = super::motion::state(
        ui,
        response.id.with("press"),
        response.is_pointer_button_down_on(),
        super::motion::CONTROL,
    );
    draw_icon(
        ui.painter(),
        response.rect.center() + egui::vec2(0.0, press * 0.75),
        icon,
        color,
    );
    pointer(response).on_hover_text(tr(label))
}

pub(super) fn draw_icon(painter: &egui::Painter, center: egui::Pos2, icon: Icon, color: Color32) {
    draw_icon_sized(painter, center, icon, color, ICON_SIZE);
}

pub(super) fn draw_icon_sized(
    painter: &egui::Painter,
    center: egui::Pos2,
    icon: Icon,
    color: Color32,
    size: f32,
) {
    if let Some(name) = icon.asset() {
        super::assets::tinted(
            painter,
            egui::Rect::from_center_size(center, egui::Vec2::splat(size)),
            name,
            color,
        );
        return;
    }
    let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(size * 1.15));
    let tint = if active() == Theme::HighContrast {
        color
    } else {
        colors().accent
    };
    super::assets::tinted(painter, rect, "covalos_mark_mono", tint);
}

pub(super) fn modal_frame() -> Frame {
    Frame::new()
        .fill(glass_fill(239))
        .inner_margin(Margin::same(20))
        .corner_radius(MODAL_RADIUS)
        .stroke(Stroke::new(1.0_f32, glass_edge(true)))
        .shadow(floating_shadow(active(), 44))
}

/// Thin accent-tinted highlight along the top edge of a card or editor surface.
pub(super) fn ambient_top_glow(painter: &egui::Painter, rect: egui::Rect, inset: f32) {
    if !active().is_dark() || active() == Theme::HighContrast {
        return;
    }
    let width = (rect.width() - inset * 2.0).max(0.0);
    if width < 24.0 {
        return;
    }
    let y = rect.top() + 1.0;
    let center = rect.center().x;
    let half = width * 0.42;
    painter.line_segment(
        [egui::pos2(center - half, y), egui::pos2(center + half, y)],
        Stroke::new(1.0_f32, colors().accent.gamma_multiply(0.22)),
    );
    let inner = half * 0.45;
    painter.line_segment(
        [egui::pos2(center - inner, y), egui::pos2(center + inner, y)],
        Stroke::new(1.0_f32, colors().accent_hover.gamma_multiply(0.18)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: Color32) -> f64 {
        let channel = |v: u8| {
            let value = f64::from(v) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
    }

    #[test]
    fn normal_text_tokens_keep_readable_contrast() {
        for theme in Theme::ALL {
            ACTIVE_THEME.with(|active| active.set(theme));
            for (foreground, background) in [
                (colors().text, colors().canvas),
                (colors().text, colors().surface),
                (colors().secondary, colors().surface),
                (colors().muted, colors().surface),
                (colors().accent, colors().accent_bg),
                (colors().syntax_string, colors().canvas),
                (colors().syntax_number, colors().canvas),
            ] {
                let a = luminance(foreground);
                let b = luminance(background);
                let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(
                    ratio >= 4.5,
                    "{}: insufficient contrast {ratio:.2}",
                    theme.name()
                );
            }
        }
        ACTIVE_THEME.with(|active| active.set(Theme::Dark));
    }

    #[test]
    fn docked_panels_stand_apart_from_chrome_and_code() {
        for theme in Theme::ALL {
            ACTIVE_THEME.with(|active| active.set(theme));
            let chrome = panel_frame(Margin::ZERO);
            for panel in [
                sidebar_frame(Margin::ZERO),
                side_island(Margin::ZERO),
                island(Margin::ZERO),
            ] {
                assert_ne!(panel.fill, chrome.fill, "{}", theme.name());
                assert_ne!(panel.fill, editor_frame().fill);
                assert!(!panel.stroke.is_empty(), "{}", theme.name());
                assert!(panel.shadow.blur > 0);
            }
            assert!(!editor_frame().stroke.is_empty(), "{}", theme.name());
        }
    }

    #[test]
    fn oled_dark_stays_black_and_neutral() {
        let p = Theme::OledDark.colors();
        assert_eq!(p.canvas, Color32::BLACK);
        for c in [
            p.inset,
            p.surface,
            p.elevated,
            p.hover,
            p.border,
            p.control_border,
            p.text,
            p.secondary,
            p.muted,
        ] {
            let spread = c.r().max(c.g()).max(c.b()) - c.r().min(c.g()).min(c.b());
            assert!(spread <= 10, "tinted neutral {c:?}");
        }
        assert!(p.surface.r() < 16 && p.inset.r() < p.surface.r());
    }
}
