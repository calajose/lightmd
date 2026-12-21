//! Render de tablas nativas — feature `011` / US5.

use super::inline_render::render_inline_content;
use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_table_block(
    ui: &mut Ui,
    headers: &[Vec<InlineNode>],
    alignments: &[ColumnAlign],
    rows: &[Vec<Vec<InlineNode>>],
    zoom: f32,
    palette: &ThemePalette,
    active_query: &str,
    active_occurrence: Option<usize>,
    match_counter: &mut usize,
    clicked_link: &mut Option<String>,
) -> egui::Response {
    let col_count = headers.len();
    if col_count == 0 {
        return ui.allocate_response(Vec2::ZERO, Sense::hover());
    }

    let visible_rows = rows.len().min(MAX_TABLE_ROWS);
    let hidden_rows = rows.len().saturating_sub(MAX_TABLE_ROWS);

    // Calcular el ancho óptimo de cada columna en píxeles a partir del texto visible
    let char_px = 8.2 * zoom;
    let cell_pad_x = 12.0 * zoom;
    let cell_pad_y = 7.0 * zoom;

    let mut col_widths: Vec<f32> = Vec::with_capacity(col_count);
    for (col_idx, header) in headers.iter().enumerate() {
        let mut max_chars = inline_visible_text(header).chars().count();
        for row in rows.iter().take(visible_rows) {
            if let Some(cell) = row.get(col_idx) {
                let len = inline_visible_text(cell).chars().count();
                if len > max_chars {
                    max_chars = len;
                }
            }
        }
        let estimated = (max_chars as f32) * char_px + cell_pad_x * 2.0 + 8.0;
        col_widths.push(estimated.clamp(MIN_COL_PX * zoom, MAX_COL_PX * zoom));
    }

    let total_table_width: f32 = col_widths.iter().sum();

    ScrollArea::horizontal()
        .id_salt(("table_scroll", headers.as_ptr() as usize))
        .show(ui, |ui| {
            let outer_frame = egui::Frame::NONE
                .corner_radius(CornerRadius::same(6))
                .stroke(Stroke::new(1.0f32, palette.table_border))
                .fill(palette.table_row_even_bg);

            outer_frame
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    ui.set_width(total_table_width);

                    // 1. Fila de cabecera
                    render_table_row_cells(
                        ui,
                        headers,
                        &col_widths,
                        alignments,
                        total_table_width,
                        cell_pad_x,
                        cell_pad_y,
                        13.8 * zoom,
                        true,
                        palette.table_header_bg,
                        CornerRadius {
                            nw: 6,
                            ne: 6,
                            sw: 0,
                            se: 0,
                        },
                        true,
                        palette,
                        active_query,
                        active_occurrence,
                        match_counter,
                        clicked_link,
                    );

                    // 2. Filas de datos con zebra striping
                    for (row_idx, row) in rows.iter().take(visible_rows).enumerate() {
                        let is_last_row = row_idx + 1 == visible_rows && hidden_rows == 0;
                        let row_bg = if row_idx % 2 == 0 {
                            palette.table_row_even_bg
                        } else {
                            palette.table_row_odd_bg
                        };
                        let radius = if is_last_row {
                            CornerRadius {
                                nw: 0,
                                ne: 0,
                                sw: 6,
                                se: 6,
                            }
                        } else {
                            CornerRadius::ZERO
                        };

                        render_table_row_cells(
                            ui,
                            row,
                            &col_widths,
                            alignments,
                            total_table_width,
                            cell_pad_x,
                            cell_pad_y,
                            13.5 * zoom,
                            false,
                            row_bg,
                            radius,
                            !is_last_row,
                            palette,
                            active_query,
                            active_occurrence,
                            match_counter,
                            clicked_link,
                        );
                    }

                    // 3. Pie de resumen cuando la tabla supera MAX_TABLE_ROWS
                    if hidden_rows > 0 {
                        egui::Frame::NONE
                            .fill(palette.table_header_bg)
                            .corner_radius(CornerRadius {
                                nw: 0,
                                ne: 0,
                                sw: 6,
                                se: 6,
                            })
                            .inner_margin(Margin::symmetric(cell_pad_x as i8, 6))
                            .show(ui, |ui| {
                                ui.set_width(total_table_width - cell_pad_x * 2.0);
                                ui.label(
                                    RichText::new(format!("… y {hidden_rows} filas más"))
                                        .italics()
                                        .size(13.0 * zoom)
                                        .color(palette.muted_fg),
                                );
                            });
                    }
                })
                .response
        })
        .inner
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_table_row_cells(
    ui: &mut Ui,
    cells: &[Vec<InlineNode>],
    col_widths: &[f32],
    alignments: &[ColumnAlign],
    total_table_width: f32,
    cell_pad_x: f32,
    cell_pad_y: f32,
    font_size: f32,
    is_header: bool,
    row_bg: Color32,
    corner_radius: CornerRadius,
    draw_bottom_border: bool,
    palette: &ThemePalette,
    active_query: &str,
    active_occurrence: Option<usize>,
    match_counter: &mut usize,
    clicked_link: &mut Option<String>,
) {
    let bg_shape_idx = ui.painter().add(Shape::Noop);
    let row_top_left = ui.cursor().min;

    let row_resp = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;

        for (col_idx, &col_w) in col_widths.iter().enumerate() {
            let align = match alignments
                .get(col_idx)
                .copied()
                .unwrap_or(ColumnAlign::Left)
            {
                ColumnAlign::Left => Align::Min,
                ColumnAlign::Center => Align::Center,
                ColumnAlign::Right => Align::Max,
            };

            let inner_w = (col_w - cell_pad_x * 2.0).max(24.0);
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, 0.0),
                egui::Layout::top_down(align),
                |ui| {
                    ui.set_min_width(col_w);
                    ui.set_max_width(col_w);
                    egui::Frame::NONE
                        .inner_margin(Margin::symmetric(
                            cell_pad_x.round() as i8,
                            cell_pad_y.round() as i8,
                        ))
                        .show(ui, |ui| {
                            ui.set_min_width(inner_w);
                            ui.set_max_width(inner_w);
                            if let Some(cell_nodes) = cells.get(col_idx) {
                                if !cell_nodes.is_empty() {
                                    render_inline_content(
                                        ui,
                                        cell_nodes,
                                        font_size,
                                        is_header,
                                        palette,
                                        active_query,
                                        active_occurrence,
                                        match_counter,
                                        clicked_link,
                                    );
                                } else {
                                    ui.add_space(font_size);
                                }
                            } else {
                                ui.add_space(font_size);
                            }
                        });
                },
            );
        }
    });

    let row_height = row_resp
        .response
        .rect
        .height()
        .max(font_size + cell_pad_y * 2.0);
    let row_rect = Rect::from_min_size(row_top_left, Vec2::new(total_table_width, row_height));

    // Pintar el fondo completo de la fila detrás del texto
    ui.painter().set(
        bg_shape_idx,
        Shape::rect_filled(row_rect, corner_radius, row_bg),
    );

    // Pintar líneas divisorias verticales entre columnas a lo largo de toda la altura de la fila
    let mut acc_x = row_rect.min.x;
    for &col_w in col_widths.iter().take(col_widths.len().saturating_sub(1)) {
        acc_x += col_w;
        ui.painter().line_segment(
            [
                Pos2::new(acc_x, row_rect.min.y),
                Pos2::new(acc_x, row_rect.max.y),
            ],
            Stroke::new(1.0f32, palette.table_border),
        );
    }

    // Pintar línea divisoria inferior (más marcada en la cabecera)
    if draw_bottom_border {
        let stroke_w = if is_header { 1.5f32 } else { 1.0f32 };
        ui.painter().line_segment(
            [
                Pos2::new(row_rect.min.x, row_rect.max.y),
                Pos2::new(row_rect.max.x, row_rect.max.y),
            ],
            Stroke::new(stroke_w, palette.table_border),
        );
    }
}
