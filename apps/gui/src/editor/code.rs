use eframe::egui::{self, text_edit::TextEditState};

use crate::{highlight, shell::Shell, theme};

use super::Editor;

impl Editor {
    pub(crate) fn show_code(&mut self, ui: &mut egui::Ui, shell: &Shell) {
        let id = self.widget_id(ui.ctx());
        let scroll_id = ("dofile_scroll", self.active_index());
        let tab = self.active_mut();
        let reveal = std::mem::take(&mut tab.reveal_cursor);
        if reveal {
            let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(tab.cursor));
            state.store(ui.ctx(), id);
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        egui::ScrollArea::both()
            .id_salt(scroll_id)
            .auto_shrink(false)
            .animated(false)
            .show_viewport(ui, |ui, viewport| {
                let origin = ui.max_rect().min;
                let gutter_left = origin.x + viewport.min.x;
                let digits =
                    (tab.text.bytes().filter(|&byte| byte == b'\n').count() + 1).ilog10() + 1;
                let font = egui::FontId::monospace(theme::RESULTS_FONT_SIZE);
                let digit_width = ui.fonts(|fonts| fonts.glyph_width(&font, '0'));
                let gutter_width = (digit_width * digits.max(3) as f32).ceil() + 10.0;
                let padding = egui::Margin {
                    left: (gutter_width + 8.0) as i8,
                    right: 8,
                    top: 4,
                    bottom: 4,
                };
                let highlight_shape = ui.painter().add(egui::Shape::Noop);
                let mut layouter = |ui: &egui::Ui, source: &str, _: f32| {
                    ui.fonts(|fonts| {
                        fonts.layout_job(highlight::layout(source, font.size, &|word| {
                            shell.is_command(word)
                        }))
                    })
                };
                let output = egui::TextEdit::multiline(&mut tab.text)
                    .id(id)
                    .code_editor()
                    .font(font.clone())
                    .frame(false)
                    .margin(padding)
                    .desired_rows(1)
                    .min_size(ui.available_size())
                    .desired_width(f32::INFINITY)
                    .layouter(&mut layouter)
                    .show(ui);
                if let Some(range) = output.cursor_range {
                    tab.cursor = range.as_ccursor_range();
                }
                let cursor = output.galley.from_ccursor(tab.cursor.primary);
                let caret = output
                    .galley
                    .pos_from_cursor(&cursor)
                    .translate(output.galley_pos.to_vec2());
                if reveal {
                    ui.scroll_to_rect(caret.expand2(egui::vec2(gutter_width + 8.0, 4.0)), None);
                }
                let gutter_right = gutter_left + gutter_width;
                let line_rect = egui::Rect::from_x_y_ranges(
                    gutter_right..=ui.clip_rect().right(),
                    caret.y_range(),
                );
                ui.painter().set(
                    highlight_shape,
                    egui::Shape::rect_filled(line_rect, 0.0, theme::BACKGROUND),
                );
                paint_gutter(
                    ui,
                    &output,
                    gutter_left..=gutter_right,
                    cursor.rcursor.row,
                    &font,
                );
            });
    }
}

fn paint_gutter(
    ui: &egui::Ui,
    output: &egui::text_edit::TextEditOutput,
    width: std::ops::RangeInclusive<f32>,
    current_row: usize,
    font: &egui::FontId,
) {
    let clip = ui.clip_rect();
    let right = *width.end();
    let gutter = egui::Rect::from_x_y_ranges(width, clip.y_range());
    let painter = ui.painter_at(gutter);
    painter.rect_filled(gutter, 0.0, theme::PANEL);
    let rows = &output.galley.rows;
    let y = output.galley_pos.y;
    let first = rows.partition_point(|row| y + row.rect.bottom() < clip.top());
    for (index, row) in rows.iter().enumerate().skip(first) {
        let top = y + row.rect.top();
        if top > clip.bottom() {
            break;
        }
        let color = if index == current_row {
            theme::TEXT
        } else {
            theme::TEXT_DIM
        };
        painter.text(
            egui::pos2(right - 6.0, top + row.rect.height() / 2.0),
            egui::Align2::RIGHT_CENTER,
            (index + 1).to_string(),
            font.clone(),
            color,
        );
    }
}
