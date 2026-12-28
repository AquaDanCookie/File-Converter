//! Look and feel: fonts, colors and spacing for both light and dark mode.
//!
//! The palette comes from the app icon: charcoal surfaces, signal yellow for
//! the one primary action and the progress bar, red for errors.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke,
    TextStyle, Theme, Visuals,
};

pub const BOLD: &str = "bold";

const YELLOW: Color32 = Color32::from_rgb(0xFD, 0xD0, 0x17);
const CHARCOAL: Color32 = Color32::from_rgb(0x1A, 0x1A, 0x1A);

/// Colors egui's `Visuals` has no slot for. Every text color here is at
/// least 4.5:1 against the surface it is drawn on.
#[derive(Clone, Copy)]
pub struct Palette {
    pub text: Color32,
    pub muted: Color32,
    pub error: Color32,
    pub well: Color32,
    pub well_stroke: Color32,
    pub row_hover: Color32,
    pub row_selected: Color32,
    pub row_selected_text: Color32,
    pub track: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub accent_edge: Stroke,
}

const DARK: Palette = Palette {
    text: Color32::from_rgb(0xE2, 0xE2, 0xE2),
    muted: Color32::from_rgb(0xA3, 0xA3, 0xA3),
    error: Color32::from_rgb(0xFF, 0x7A, 0x66),
    well: Color32::from_rgb(0x16, 0x16, 0x16),
    well_stroke: Color32::from_rgb(0x30, 0x30, 0x30),
    row_hover: Color32::from_rgb(0x24, 0x24, 0x24),
    row_selected: Color32::from_rgb(0x4A, 0x3D, 0x05),
    row_selected_text: Color32::from_rgb(0xFF, 0xE2, 0x7A),
    track: Color32::from_rgb(0x36, 0x36, 0x36),
    accent: YELLOW,
    on_accent: CHARCOAL,
    accent_edge: Stroke::NONE,
};

const LIGHT: Palette = Palette {
    text: Color32::from_rgb(0x1E, 0x1E, 0x1E),
    muted: Color32::from_rgb(0x59, 0x59, 0x59),
    error: Color32::from_rgb(0xB4, 0x23, 0x18),
    well: Color32::WHITE,
    well_stroke: Color32::from_rgb(0xD6, 0xD4, 0xCD),
    row_hover: Color32::from_rgb(0xF0, 0xEF, 0xEA),
    row_selected: Color32::from_rgb(0xFB, 0xE3, 0x8A),
    row_selected_text: Color32::from_rgb(0x3A, 0x2E, 0x00),
    // Yellow on near-white is 1.4:1, so the bar keeps the icon's
    // yellow-on-charcoal pairing in light mode too.
    track: Color32::from_rgb(0x2B, 0x2B, 0x2B),
    accent: YELLOW,
    on_accent: CHARCOAL,
    accent_edge: Stroke {
        width: 1.0,
        color: CHARCOAL,
    },
};

pub fn palette(visuals: &Visuals) -> Palette {
    if visuals.dark_mode {
        DARK
    } else {
        LIGHT
    }
}

pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| {
            let palette = if theme == Theme::Dark { DARK } else { LIGHT };
            style.visuals = visuals(theme, &palette);
            style_spacing(style);
        });
    }
}

fn style_spacing(style: &mut egui::Style) {
    use egui::FontFamily::{Monospace, Name, Proportional};
    style.text_styles = [
        (TextStyle::Small, FontId::new(12.0, Proportional)),
        (TextStyle::Body, FontId::new(14.0, Proportional)),
        (TextStyle::Button, FontId::new(14.0, Proportional)),
        (TextStyle::Heading, FontId::new(15.0, Name(BOLD.into()))),
        (TextStyle::Monospace, FontId::new(12.5, Monospace)),
    ]
    .into();

    let spacing = &mut style.spacing;
    spacing.item_spacing = egui::vec2(8.0, 6.0);
    spacing.button_padding = egui::vec2(10.0, 4.0);
    spacing.interact_size = egui::vec2(40.0, 26.0);
    spacing.combo_height = 320.0;
    spacing.slider_width = 180.0;
    spacing.window_margin = Margin::same(10);
    spacing.menu_margin = Margin::same(6);
    style.interaction.tooltip_delay = 0.35;
}

fn visuals(theme: Theme, palette: &Palette) -> Visuals {
    let dark = theme == Theme::Dark;
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let gray = |dark_value: u32, light_value: u32| {
        let value = if dark { dark_value } else { light_value };
        Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
    };

    let surface = gray(0x1E1E1E, 0xF4F3EF);
    visuals.panel_fill = surface;
    visuals.window_fill = surface;
    visuals.extreme_bg_color = palette.well;
    visuals.faint_bg_color = gray(0x232323, 0xEDECE7);
    visuals.code_bg_color = gray(0x2A2A2A, 0xE6E4DE);
    visuals.window_stroke = Stroke::new(1.0_f32, gray(0x3A3A3A, 0xC9C7C0));
    visuals.error_fg_color = palette.error;
    visuals.warn_fg_color = if dark {
        YELLOW
    } else {
        Color32::from_rgb(0x8A, 0x5A, 0x00)
    };
    visuals.hyperlink_color = if dark {
        YELLOW
    } else {
        Color32::from_rgb(0x6B, 0x4E, 0x00)
    };
    visuals.selection.bg_fill = palette.row_selected;
    visuals.selection.stroke = Stroke::new(1.0_f32, palette.row_selected_text);
    visuals.text_cursor.stroke = Stroke::new(2.0_f32, if dark { YELLOW } else { CHARCOAL });
    visuals.window_corner_radius = CornerRadius::same(6);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.window_shadow.color = Color32::from_black_alpha(if dark { 110 } else { 30 });
    visuals.popup_shadow.color = Color32::from_black_alpha(if dark { 110 } else { 30 });
    visuals.indent_has_left_vline = false;

    let radius = CornerRadius::same(4);
    let widgets = &mut visuals.widgets;

    widgets.noninteractive.bg_fill = surface;
    widgets.noninteractive.weak_bg_fill = surface;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, gray(0x333333, 0xDAD8D1));
    widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, palette.text);
    widgets.noninteractive.corner_radius = radius;

    widgets.inactive.bg_fill = gray(0x333333, 0xE6E4DE);
    widgets.inactive.weak_bg_fill = gray(0x2E2E2E, 0xE6E4DE);
    widgets.inactive.bg_stroke = Stroke::new(1.0_f32, gray(0x3E3E3E, 0xC4C2BB));
    widgets.inactive.fg_stroke = Stroke::new(1.0_f32, gray(0xE6E6E6, 0x1E1E1E));
    widgets.inactive.corner_radius = radius;

    widgets.hovered.bg_fill = gray(0x3D3D3D, 0xDCDAD3);
    widgets.hovered.weak_bg_fill = gray(0x3A3A3A, 0xDCDAD3);
    widgets.hovered.bg_stroke = Stroke::new(1.0_f32, gray(0x6A6A6A, 0x8E8C86));
    widgets.hovered.fg_stroke = Stroke::new(1.5_f32, gray(0xFFFFFF, 0x000000));
    widgets.hovered.corner_radius = radius;
    widgets.hovered.expansion = 0.0;

    // egui draws focused widgets with the active style, so this stroke is
    // also the keyboard focus ring.
    widgets.active.bg_fill = gray(0x2A2A2A, 0xD0CEC7);
    widgets.active.weak_bg_fill = gray(0x2A2A2A, 0xD0CEC7);
    widgets.active.bg_stroke = Stroke::new(1.5_f32, if dark { YELLOW } else { CHARCOAL });
    widgets.active.fg_stroke = Stroke::new(1.5_f32, gray(0xFFFFFF, 0x000000));
    widgets.active.corner_radius = radius;
    widgets.active.expansion = 0.0;

    widgets.open.bg_fill = gray(0x2A2A2A, 0xFFFFFF);
    widgets.open.weak_bg_fill = gray(0x2A2A2A, 0xDCDAD3);
    widgets.open.bg_stroke = Stroke::new(1.0_f32, gray(0x4A4A4A, 0xB5B3AC));
    widgets.open.fg_stroke = Stroke::new(1.0_f32, gray(0xF0F0F0, 0x000000));
    widgets.open.corner_radius = radius;

    visuals
}

/// The yellow button for the one action the window exists for.
pub fn primary_button(ui: &egui::Ui, text: &str) -> egui::Button<'static> {
    let palette = palette(ui.visuals());
    egui::Button::new(
        egui::RichText::new(text.to_owned())
            .color(palette.on_accent)
            .family(FontFamily::Name(BOLD.into())),
    )
    .fill(palette.accent)
    .stroke(palette.accent_edge)
    .min_size(egui::vec2(132.0, 30.0))
}

/// Use the desktop's UI font (Noto Sans on Plasma, Segoe UI on Windows) so the window matches the
/// rest of the system; egui's bundled Ubuntu Light stays as the fallback.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let regular = system_font("sans-serif");
    let bold = system_font("sans-serif:weight=bold");

    let mut proportional = fallback.clone();
    if let Some(data) = regular {
        fonts.font_data.insert("system-sans".into(), Arc::new(data));
        proportional.insert(0, "system-sans".into());
    }
    let mut bold_family = proportional.clone();
    if let Some(data) = bold {
        fonts
            .font_data
            .insert("system-sans-bold".into(), Arc::new(data));
        bold_family.insert(0, "system-sans-bold".into());
    }
    fonts
        .families
        .insert(FontFamily::Proportional, proportional);
    fonts
        .families
        .insert(FontFamily::Name(BOLD.into()), bold_family);
    ctx.set_fonts(fonts);
}

#[cfg(windows)]
fn font_file(pattern: &str) -> Option<(PathBuf, u32)> {
    let name = if pattern.contains("bold") {
        "segoeuib.ttf"
    } else {
        "segoeui.ttf"
    };
    let windows = std::env::var_os("SystemRoot")?;
    Some((PathBuf::from(windows).join("Fonts").join(name), 0))
}

#[cfg(unix)]
fn font_file(pattern: &str) -> Option<(PathBuf, u32)> {
    let output = crate::system::command("fc-match")
        .args(["-f", "%{file}\n%{index}", pattern])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut lines = text.lines();
    let path = PathBuf::from(lines.next()?.trim());
    let index = lines
        .next()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0);
    Some((path, index))
}

fn system_font(pattern: &str) -> Option<FontData> {
    let (path, index) = font_file(pattern)?;
    let bytes = std::fs::read(path).ok()?;
    // epaint panics on data it cannot parse, so only hand it TrueType,
    // OpenType or collection files.
    let magic = bytes.get(..4)?;
    if !matches!(magic, [0, 1, 0, 0] | b"true" | b"OTTO" | b"ttcf") {
        return None;
    }
    let mut data = FontData::from_owned(bytes);
    data.index = index;
    Some(data)
}
