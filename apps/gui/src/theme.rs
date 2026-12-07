use eframe::egui::{self, Color32};

pub const WINDOW_SIZE: [f32; 2] = [1280.0, 800.0];
pub const HISTORY_WIDTH: f32 = 250.0;
pub const VARIABLES_WIDTH: f32 = 340.0;
pub const SIDE_PANEL_WIDTHS: std::ops::RangeInclusive<f32> = 160.0..=600.0;
pub const MIN_PANEL_HEIGHT: f32 = 80.0;
pub const SEARCH_WIDTH: f32 = 240.0;
pub const BROWSER_HEIGHT: f32 = 200.0;
pub const EDITOR_HEIGHT: f32 = 240.0;
pub const PANEL_GAP: f32 = 8.0;
pub const PANEL_PADDING: i8 = 8;
pub const PANEL_RADIUS: u8 = 8;
pub const WIDGET_RADIUS: u8 = 5;
pub const RESULTS_FONT_SIZE: f32 = 14.0;
pub const TITLE_FONT_SIZE: f32 = 16.0;
pub const VARIABLES_HEIGHT_FRACTION: f32 = 0.6;

pub const BACKGROUND: Color32 = Color32::from_rgb(30, 33, 44);
pub const PANEL: Color32 = Color32::from_rgb(40, 44, 58);
pub const PANEL_HEADER: Color32 = Color32::from_rgb(52, 57, 74);
pub const INSET: Color32 = Color32::from_rgb(22, 24, 33);
pub const BORDER: Color32 = Color32::from_rgb(62, 68, 88);
pub const ACCENT: Color32 = Color32::from_rgb(110, 90, 200);
pub const ACCENT_SOFT: Color32 = Color32::from_rgb(66, 58, 110);
pub const TEXT: Color32 = Color32::from_rgb(220, 224, 235);
pub const TEXT_DIM: Color32 = Color32::from_rgb(140, 146, 165);

pub const PROMPT: Color32 = Color32::from_rgb(230, 90, 190);
pub const COMMAND: Color32 = Color32::from_rgb(120, 220, 130);
pub const ERROR: Color32 = Color32::from_rgb(240, 90, 90);
pub const TABLE_HEADER: Color32 = Color32::from_rgb(90, 210, 230);
pub const TABLE_NUMBER: Color32 = Color32::from_rgb(240, 215, 90);
pub const OK: Color32 = Color32::from_rgb(90, 210, 120);

pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = INSET;
    visuals.selection.bg_fill = ACCENT;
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
    widgets.active.bg_fill = ACCENT;
    widgets.active.weak_bg_fill = ACCENT;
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

pub fn panel_title(ui: &mut egui::Ui, title: &str) {
    ui.label(egui::RichText::new(title).size(TITLE_FONT_SIZE).color(TEXT));
    ui.separator();
}
