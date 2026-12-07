use eframe::egui::{self, Color32};

pub const WINDOW_SIZE: [f32; 2] = [1280.0, 700.0];
pub const HISTORY_WIDTH: f32 = 264.0;
pub const VARIABLES_WIDTH: f32 = 264.0;
pub const SIDE_PANEL_WIDTHS: std::ops::RangeInclusive<f32> = 160.0..=600.0;
pub const SEARCH_WIDTH: f32 = 240.0;
pub const PANEL_GAP: f32 = 8.0;
pub const PANEL_PADDING: i8 = 8;
pub const PANEL_RADIUS: u8 = 8;
pub const WIDGET_RADIUS: u8 = 5;
pub const RESULTS_FONT_SIZE: f32 = 14.0;
pub const TITLE_FONT_SIZE: f32 = 16.0;
pub const VARIABLES_HEIGHT_FRACTION: f32 = 0.6;

pub const BACKGROUND: Color32 = Color32::from_rgb(35, 37, 45);
pub const PANEL: Color32 = Color32::from_rgb(45, 48, 58);
pub const PANEL_HEADER: Color32 = Color32::from_rgb(57, 61, 72);
pub const INSET: Color32 = Color32::from_rgb(28, 30, 36);
pub const BORDER: Color32 = Color32::from_rgb(69, 73, 86);
pub const ACCENT: Color32 = Color32::from_rgb(159, 131, 237);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(67, 59, 96);
pub const TEXT: Color32 = Color32::from_rgb(233, 235, 241);
pub const TEXT_DIM: Color32 = Color32::from_rgb(169, 174, 187);

pub const PROMPT: Color32 = Color32::from_rgb(204, 144, 228);
pub const COMMAND: Color32 = Color32::from_rgb(125, 213, 174);
pub const ERROR: Color32 = Color32::from_rgb(247, 123, 129);
pub const TABLE_HEADER: Color32 = Color32::from_rgb(130, 218, 232);
pub const TABLE_NUMBER: Color32 = Color32::from_rgb(251, 220, 134);
pub const OK: Color32 = Color32::from_rgb(112, 214, 168);

pub const STRING: Color32 = Color32::from_rgb(239, 150, 138);
pub const COMMENT: Color32 = Color32::from_rgb(127, 182, 166);
pub const MACRO: Color32 = Color32::from_rgb(197, 162, 238);

pub fn apply(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = INSET;
    visuals.selection.bg_fill = ACCENT_SOFT;
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, ACCENT);
    visuals.override_text_color = Some(TEXT);
    visuals.widgets.noninteractive.fg_stroke.color = TEXT_DIM;
    visuals.window_stroke = egui::Stroke::new(1.0_f32, BORDER);
    visuals.window_corner_radius = egui::CornerRadius::same(PANEL_RADIUS);
    visuals.menu_corner_radius = egui::CornerRadius::same(WIDGET_RADIUS);
    let radius = egui::CornerRadius::same(WIDGET_RADIUS);
    let widgets = &mut visuals.widgets;
    for style in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        style.corner_radius = radius;
    }
    widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER);
    widgets.inactive.bg_fill = PANEL_HEADER;
    widgets.inactive.weak_bg_fill = PANEL_HEADER;
    widgets.hovered.bg_fill = ACCENT_SOFT;
    widgets.hovered.weak_bg_fill = ACCENT_SOFT;
    widgets.active.bg_fill = ACCENT_SOFT;
    widgets.active.weak_bg_fill = ACCENT_SOFT;
    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(PANEL_GAP, PANEL_GAP / 2.0);
    });
}

pub fn panel_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(egui::Stroke::new(1.0_f32, BORDER))
        .corner_radius(egui::CornerRadius::same(PANEL_RADIUS))
        .inner_margin(egui::Margin::same(PANEL_PADDING))
        .outer_margin(egui::Margin::same((PANEL_GAP / 2.0) as i8))
}

pub fn inset_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(INSET)
        .corner_radius(egui::CornerRadius::same(WIDGET_RADIUS))
        .inner_margin(egui::Margin::same(PANEL_PADDING))
}

pub fn bar_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(BACKGROUND)
        .inner_margin(egui::Margin::symmetric(PANEL_PADDING, PANEL_PADDING / 2))
}

pub fn toolbar_frame() -> egui::Frame {
    bar_frame().fill(PANEL_HEADER)
}

pub fn panel_title(ui: &mut egui::Ui, title: &str) {
    egui::Frame::new()
        .fill(PANEL_HEADER)
        .corner_radius(egui::CornerRadius::same(WIDGET_RADIUS))
        .inner_margin(egui::Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(egui::RichText::new(title).size(TITLE_FONT_SIZE).color(TEXT));
        });
}
