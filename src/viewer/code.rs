//! Render de bloques de código — feature `011` / US5.

use super::inline_render::token_color;
use super::search::append_text_with_search;
use super::*;

// Sin cambio de firma: la agrupación de argumentos viaja en el refactor de
// US5 (`specs/011-hardening-performance`, research.md R7).
#[allow(clippy::too_many_arguments)]
pub(super) fn render_code_block(
    ui: &mut Ui,
    language: &str,
    lines: &[String],
    zoom: f32,
    palette: &ThemePalette,
    active_query: &str,
    active_occurrence: Option<usize>,
    match_counter: &mut usize,
    copied_code: &mut bool,
    highlight_cache: &HighlightCache,
) -> egui::Response {
    let code_text = lines.join("\n");
    let frame = egui::Frame::NONE
        .fill(palette.code_bg)
        .corner_radius(CornerRadius::same(6))
        .stroke(Stroke::new(1.0f32, palette.code_border));

    frame
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width().min(760.0));

            // Barra superior de lenguaje + botón Copiar
            egui::Frame::NONE
                .fill(palette.code_header_bg)
                .corner_radius(CornerRadius {
                    nw: 6,
                    ne: 6,
                    sw: 0,
                    se: 0,
                })
                .inner_margin(Margin::symmetric(12, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let lang_label = if language.is_empty() {
                            "código"
                        } else {
                            language
                        };
                        ui.label(
                            RichText::new(lang_label)
                                .monospace()
                                .size(12.0 * zoom)
                                .strong()
                                .color(palette.muted_fg),
                        );
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .small_button("Copiar")
                                .on_hover_text("Copiar bloque de código")
                                .clicked()
                            {
                                ui.ctx().copy_text(code_text.clone());
                                *copied_code = true;
                            }
                        });
                    });
                });

            // Cuerpo del bloque de código con scroll horizontal independiente
            egui::Frame::NONE
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ScrollArea::horizontal()
                        .id_salt(("code_scroll", lines.as_ptr() as usize))
                        .show(ui, |ui| {
                            // A-05 / FR-005: el código también pasa por
                            // `append_text_with_search`, igual que el resto del
                            // documento; `code_text` es idéntico a
                            // `Block::searchable_text`, así que los contadores
                            // de ocurrencia cuadran exactamente.
                            let query_lower = active_query.trim().to_lowercase();
                            let mut job = LayoutJob::default();
                            let format = TextFormat {
                                font_id: FontId::new(13.0 * zoom, FontFamily::Monospace),
                                color: palette.fg,
                                ..Default::default()
                            };
                            if !query_lower.is_empty() {
                                // V-04: el color de búsqueda tiene prioridad
                                // sobre el color de token.
                                append_text_with_search(
                                    &mut job,
                                    &code_text,
                                    &format,
                                    false,
                                    &query_lower,
                                    active_occurrence,
                                    match_counter,
                                    palette,
                                );
                            } else {
                                let key = lines.as_ptr() as usize;
                                let spans = {
                                    let mut cache = highlight_cache.borrow_mut();
                                    if !cache.contains_key(&key) {
                                        if cache.len() >= MAX_HIGHLIGHT_CACHE {
                                            cache.clear();
                                        }
                                        let value = crate::highlight::highlight(language, lines)
                                            .unwrap_or_default();
                                        cache.insert(key, value);
                                    }
                                    cache.get(&key).cloned().unwrap_or_default()
                                };
                                job = build_code_job(&code_text, &spans, &format, palette);
                            }
                            ui.add(egui::Label::new(job).extend());
                        });
                });
        })
        .response
}

/// Cuerpo del bloque de código listo para dibujar cuando no hay búsqueda
/// activa. `spans` son rangos de bytes UTF-8 sobre `code_text`
/// (`src/highlight.rs`, A-05) que colorean los tokens.
pub(super) fn build_code_job(
    code_text: &str,
    spans: &[crate::highlight::Span],
    format: &TextFormat,
    palette: &ThemePalette,
) -> LayoutJob {
    // Feature `010` / FR-001 (C1.1 «código», A-53): el texto de dibujo
    // simplifica las secuencias compuestas igual que el resto del documento,
    // conservando la longitud en caracteres (`DisplayMap` I1/I2), y el par
    // (dibujo, fuente) se registra para que la copia devuelva el original
    // (FR-003, `data-model.md`: `EventoCopia`).
    let display = fonts::display_text(code_text);
    let display: &str = display.as_ref();
    fonts::register_copy_pair(display, code_text);
    let mut job = LayoutJob::default();
    if spans.is_empty() {
        job.append(display, 0.0, format.clone());
        return job;
    }
    // Los spans son bytes sobre `code_text`; se trasladan a `display` por
    // índice de carácter (I1) para no descolocar los tokens a la vista.
    let mut display_starts: Vec<usize> = display.char_indices().map(|(b, _)| b).collect();
    display_starts.push(display.len());
    let map = |byte: usize| -> usize {
        let chars = code_text[..byte].chars().count();
        display_starts[chars]
    };
    let mut pos = 0usize;
    for span in spans {
        let (start, end) = (map(span.start), map(span.end));
        if start > pos {
            job.append(&display[pos..start], 0.0, format.clone());
        }
        let mut token_format = format.clone();
        token_format.color = token_color(span.kind, palette);
        job.append(&display[start..end], 0.0, token_format);
        pos = end;
    }
    if pos < display.len() {
        job.append(&display[pos..], 0.0, format.clone());
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_code_block_composites_simplify_without_search() {
        // T027 / FR-001 (C1.1 «código», A-53): el cuerpo del bloque de código
        // simplifica las secuencias compuestas también sin búsqueda activa.
        fonts::clear_copy_registry();
        let palette = ThemePalette::light();
        let fmt = TextFormat::default();
        let code = "echo \u{1F1EA}\u{1F1F8} fin";
        let job = build_code_job(code, &[], &fmt, &palette);
        assert_eq!(job_text(&job), "echo \u{1F3F4}\u{200B} fin");
        // FR-003 / V7: la copia vuelve al texto fuente del bloque.
        assert_eq!(
            fonts::map_copied_text("\u{1F3F4}\u{200B}").as_deref(),
            Some("\u{1F1EA}\u{1F1F8}")
        );
        fonts::clear_copy_registry();
    }

    #[test]
    fn test_code_block_highlight_spans_stay_aligned() {
        // T027 / FR-001 (A-53): los spans de resaltado siguen cortando en los
        // mismos tokens aunque el texto de dibujo se reescribe (I1).
        fonts::clear_copy_registry();
        let palette = ThemePalette::light();
        let fmt = TextFormat::default();
        // 🇪🇸 (2×4 bytes) + ` + "texto"`; el token de cadena son los bytes 11..18.
        let code = "\u{1F1EA}\u{1F1F8} + \"texto\"";
        let spans = [crate::highlight::Span {
            start: 11,
            end: 18,
            kind: crate::highlight::TokenKind::String,
        }];
        let job = build_code_job(code, &spans, &fmt, &palette);
        assert_eq!(job_text(&job), "\u{1F3F4}\u{200B} + \"texto\"");
        assert_eq!(job.sections.len(), 2, "plano + token");
        assert_eq!(
            &job.text[job.sections[0].byte_range.clone()],
            "\u{1F3F4}\u{200B} + "
        );
        assert_eq!(&job.text[job.sections[1].byte_range.clone()], "\"texto\"");
        assert_eq!(
            job.sections[1].format.color,
            token_color(crate::highlight::TokenKind::String, &palette)
        );
        fonts::clear_copy_registry();
    }
}
