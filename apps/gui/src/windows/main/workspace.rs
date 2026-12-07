use eframe::egui::{
    self, Align, Color32, FontId, Frame, Layout, Rect, RichText, Sense, Stroke, Ui,
};
use egui_phosphor::regular as icons;

use crate::{
    highlight, panels, results,
    shell::{HistoryEntry, Shell, VariableRow},
    theme,
};

const HISTORY_HEIGHT: f32 = 48.0;
const VARIABLE_HEIGHT: f32 = 23.0;
const STRIPE: Color32 = Color32::from_rgb(38, 40, 49);

pub(super) fn card() -> Frame {
    theme::panel_frame().inner_margin(0)
}

fn header(ui: &mut Ui, title: &str, actions: impl FnOnce(&mut Ui)) {
    ui.spacing_mut().item_spacing.y = 0.0;
    Frame::new()
        .fill(theme::PANEL_HEADER)
        .corner_radius(egui::CornerRadius {
            nw: theme::PANEL_RADIUS - 1,
            ne: theme::PANEL_RADIUS - 1,
            ..Default::default()
        })
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).size(theme::TITLE_FONT_SIZE));
                ui.with_layout(Layout::right_to_left(Align::Center), actions);
            });
        });
}

pub(super) fn history(
    ui: &mut Ui,
    entries: &[HistoryEntry],
    selected: &mut Option<usize>,
    input: &mut String,
) -> Option<String> {
    let active = history_selection(entries.len(), *selected);
    let entry = active.and_then(|index| entries.get(index));
    let mut rerun = None;
    header(ui, "History", |ui| {
        ui.menu_button(icons::DOTS_THREE, |ui| {
            ui.set_min_width(120.0);
            if let Some(entry) = entry {
                if ui.button("Copy command").clicked() {
                    ui.ctx().copy_text(entry.command.clone());
                    ui.close_menu();
                }
                if ui.button("Run again").clicked() {
                    rerun = Some(entry.command.clone());
                    ui.close_menu();
                }
            } else {
                ui.label("No commands yet");
            }
        })
        .response
        .on_hover_text("History actions");
    });
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show_rows(ui, HISTORY_HEIGHT, entries.len(), |ui, range| {
            for index in range {
                let entry = &entries[index];
                let response = history_card(ui, entry, active == Some(index));
                if response.clicked() {
                    *selected = Some(index);
                    *input = entry.command.clone();
                }
                if response.double_clicked() {
                    rerun = Some(entry.command.clone());
                }
            }
        });
    rerun
}

fn history_selection(len: usize, selected: Option<usize>) -> Option<usize> {
    selected.filter(|&index| index < len).or(len.checked_sub(1))
}

fn history_status(rc: i32) -> (&'static str, Color32) {
    if rc == 0 {
        (icons::CHECK, theme::OK)
    } else {
        (icons::X, theme::ERROR)
    }
}

fn history_timestamp(entry: &HistoryEntry) -> String {
    format!("{}  {}", icons::CLOCK, entry.time)
}

fn history_card(ui: &mut Ui, entry: &HistoryEntry, selected: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), HISTORY_HEIGHT),
        Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            &entry.command,
        )
    });
    let fill = if response.hovered() || response.has_focus() {
        theme::PANEL_HEADER
    } else {
        theme::PANEL
    };
    row_background(ui, rect, selected, fill);
    let bounds = rect.shrink2(egui::vec2(9.0, 6.0));
    let (glyph, color) = history_status(entry.rc);
    ui.painter().text(
        bounds.right_top(),
        egui::Align2::RIGHT_TOP,
        glyph,
        FontId::proportional(14.0),
        color,
    );
    let top = Rect::from_min_max(
        bounds.min,
        egui::pos2(bounds.right() - 22.0, bounds.top() + 15.0),
    );
    row_text(
        ui,
        top,
        &history_timestamp(entry),
        FontId::proportional(12.0),
        theme::TEXT_DIM,
    );
    let command = Rect::from_min_max(egui::pos2(bounds.left() + 15.0, top.bottom()), bounds.max);
    let elided = row_text(
        ui,
        command,
        &entry.command,
        FontId::monospace(13.0),
        theme::TEXT,
    );
    if entry.rc != 0 {
        response.on_hover_text(format!(
            "{}\n{} r({})",
            entry.command, entry.message, entry.rc
        ))
    } else if elided {
        response.on_hover_text(&entry.command)
    } else {
        response
    }
}

fn row_background(ui: &Ui, rect: Rect, selected: bool, fill: Color32) {
    let fill = if selected { theme::ACCENT_SOFT } else { fill };
    ui.painter().rect_filled(rect, 0, fill);
    if selected {
        let bar = Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height()));
        ui.painter().rect_filled(bar, 0, theme::ACCENT);
    }
}

fn row_text(ui: &Ui, rect: Rect, text: &str, font: FontId, color: Color32) -> bool {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap.max_width = rect.width().max(0.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.fonts(|fonts| fonts.layout_job(job));
    let pos = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
    let elided = galley.elided;
    ui.painter_at(rect).galley(pos, galley, color);
    elided
}

pub(super) fn variables(
    ui: &mut Ui,
    rows: &[VariableRow],
    selected: &mut Option<String>,
    properties_open: bool,
) {
    let height = ui.available_height();
    let table_height = if properties_open {
        (height * 0.49 - 34.0).max(0.0)
    } else {
        (height - 70.0).max(0.0)
    };
    card().show(ui, |ui| {
        header(ui, "Variables", |_| {});
        let width = ui.available_width().max(245.0);
        egui::ScrollArea::both()
            .id_salt("variable_table")
            .auto_shrink(false)
            .max_height(table_height)
            .show_rows(ui, VARIABLE_HEIGHT, rows.len() + 1, |ui, range| {
                for index in range {
                    if index == 0 {
                        variable_table_row(ui, width, ["Name", "Label", "Type", "Format"], None);
                    } else {
                        let row = &rows[index - 1];
                        let active = selected.as_deref() == Some(row.name.as_str());
                        if variable_table_row(
                            ui,
                            width,
                            variable_fields(row),
                            Some((index, active)),
                        )
                        .clicked()
                        {
                            *selected = Some(row.name.clone());
                        }
                    }
                }
            });
    });
}

fn variable_fields(row: &VariableRow) -> [&str; 4] {
    [&row.name, &row.label, &row.storage_type, &row.format]
}

fn variable_table_row(
    ui: &mut Ui,
    width: f32,
    fields: [&str; 4],
    state: Option<(usize, bool)>,
) -> egui::Response {
    let sense = if state.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, VARIABLE_HEIGHT), sense);
    let (selected, fill) = match state {
        None => (false, theme::PANEL_HEADER),
        Some((_, selected)) if response.hovered() || response.has_focus() => {
            (selected, theme::PANEL_HEADER)
        }
        Some((index, selected)) => (selected, if index % 2 == 0 { theme::PANEL } else { STRIPE }),
    };
    if state.is_some() {
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                ui.is_enabled(),
                selected,
                fields[0],
            )
        });
    }
    row_background(ui, rect, selected, fill);

    let mut left = rect.left();
    for (fraction, text) in [0.27, 0.35, 0.18, 0.20].into_iter().zip(fields) {
        let right = left + width * fraction;
        let cell = Rect::from_x_y_ranges(left..=right, rect.y_range());
        row_text(
            ui,
            cell.shrink2(egui::vec2(7.0, 0.0)),
            text,
            FontId::proportional(13.0),
            theme::TEXT,
        );
        if state.is_none() && right < rect.right() - 1.0 {
            ui.painter().line_segment(
                [cell.right_top(), cell.right_bottom()],
                Stroke::new(1.0_f32, theme::BORDER),
            );
        }
        left = right;
    }
    response
}

pub(super) fn properties(ui: &mut Ui, row: Option<&VariableRow>, open: &mut bool) {
    card().show(ui, |ui| {
        header(ui, "Properties", |ui| {
            let glyph = if *open {
                icons::CARET_DOWN
            } else {
                icons::CARET_RIGHT
            };
            let label = if *open {
                "Collapse Properties"
            } else {
                "Expand Properties"
            };
            if ui
                .add(egui::Button::new(glyph).frame(false))
                .on_hover_text(label)
                .clicked()
            {
                *open = !*open;
            }
        });
        if *open {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    Frame::new()
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            panels::property_fields(ui, row);
                        });
                });
        }
    });
}

pub(super) fn results_view(ui: &mut Ui, text: &str) {
    header(ui, "Results", |_| {});
    Frame::new()
        .fill(theme::INSET)
        .corner_radius(egui::CornerRadius {
            sw: theme::PANEL_RADIUS - 1,
            se: theme::PANEL_RADIUS - 1,
            ..Default::default()
        })
        .inner_margin(egui::Margin::same(theme::PANEL_PADDING))
        .show(ui, |ui| {
            egui::ScrollArea::both()
                .auto_shrink(false)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(results::layout(text))
                            .wrap_mode(egui::TextWrapMode::Extend),
                    );
                });
        });
}

pub(super) fn command(ui: &mut Ui, input: &mut String, shell: &Shell) -> bool {
    header(ui, "Command", |_| {});
    Frame::new()
        .inner_margin(egui::Margin::same(5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 58.0 - ui.spacing().item_spacing.x).max(0.0);
                let response = Frame::new()
                    .fill(theme::INSET)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .corner_radius(theme::WIDGET_RADIUS)
                    .inner_margin(egui::Margin::symmetric(7, 4))
                    .show(ui, |ui| {
                        ui.set_width((width - 16.0).max(0.0));
                        command_field(ui, input, shell)
                    })
                    .inner;
                let submit = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let run = ui
                    .add_sized([58.0, 26.0], egui::Button::new("Run"))
                    .clicked();
                if submit || run {
                    response.request_focus();
                }
                submit || run
            })
            .inner
        })
        .inner
}

fn command_field(ui: &mut Ui, input: &mut String, shell: &Shell) -> egui::Response {
    ui.label(
        RichText::new(".")
            .monospace()
            .size(theme::RESULTS_FONT_SIZE)
            .color(theme::PROMPT),
    );
    let mut layouter = |ui: &Ui, text: &str, _width: f32| {
        ui.fonts(|fonts| {
            fonts.layout_job(highlight::layout(text, theme::RESULTS_FONT_SIZE, &|word| {
                shell.is_command(word)
            }))
        })
    };
    ui.add(
        egui::TextEdit::singleline(input)
            .desired_width(ui.available_width())
            .font(FontId::monospace(theme::RESULTS_FONT_SIZE))
            .text_color(theme::TEXT)
            .margin(egui::Margin::ZERO)
            .frame(false)
            .layouter(&mut layouter),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_card_shows_local_timestamp_and_result_icon() {
        let entry = HistoryEntry {
            command: "count".into(),
            time: "10:00:00 AM".into(),
            rc: 0,
            message: String::new(),
        };
        assert_eq!(
            history_timestamp(&entry),
            format!("{}  10:00:00 AM", icons::CLOCK)
        );
        assert_eq!(history_status(entry.rc), (icons::CHECK, theme::OK));
        assert_eq!(history_status(111), (icons::X, theme::ERROR));
    }

    #[test]
    fn history_defaults_to_latest_and_honors_existing_selection() {
        assert_eq!(history_selection(0, None), None);
        assert_eq!(history_selection(2, None), Some(1));
        assert_eq!(history_selection(3, Some(1)), Some(1));
        assert_eq!(history_selection(1, Some(1)), Some(0));
    }

    #[test]
    fn variable_cells_follow_header_order() {
        let mut shell = Shell::default();
        shell.run("set obs 1");
        shell.run("generate int mpg = 32");
        shell.run("label variable mpg \"Mileage\"");
        shell.run("format mpg %8.2f");
        assert_eq!(
            variable_fields(&shell.variables()[0]),
            ["mpg", "Mileage", "int", "%8.2f"]
        );
    }
}
