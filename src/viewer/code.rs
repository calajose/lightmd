//! Render de bloques de código — feature `011` / US5.

use super::inline_render::token_color;
use super::search::append_text_with_search;
use super::*;

/// Ancho mínimo de ajuste de línea en bloques de código para evitar colapsos en
/// anidamientos profundos (`data-model.md` §3.2 `MIN_CODE_WRAP_WIDTH`, FR-005).
pub(super) const MIN_CODE_WRAP_WIDTH: f32 = 120.0;

/// Devuelve la etiqueta limpia de lenguaje para la cabecera del bloque de
/// código (FR-007): primer término no vacío de la cadena de información, o
/// `None` si la cerca no declara lenguaje.
pub(super) fn display_language_label(language: &str) -> Option<&str> {
    language.split_whitespace().next()
}

// Sin cambio de firma lógica: la agrupación de argumentos viaja en el refactor de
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
    doc_generation: u64,
    block_idx: usize,
) -> egui::Response {
    let code_text = lines.join("\n");
    let frame = egui::Frame::NONE
        .fill(palette.code_bg)
        .corner_radius(CornerRadius::same(6))
        .stroke(Stroke::new(1.0f32, palette.code_border));

    frame
        .show(ui, |ui| {
            let frame_inner_w = ui.available_width().max(MIN_CODE_WRAP_WIDTH);

            // Barra superior limpia: etiqueta de lenguaje solo si existe + botón Copiar (FR-007)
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
                        let header_w = ui.available_width();
                        let button_reserve = 68.0 * zoom;
                        let spacing_x = ui.spacing().item_spacing.x;
                        let label_max_w = (header_w - button_reserve - spacing_x).max(24.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(label_max_w, ui.spacing().interact_size.y.max(16.0 * zoom)),
                            egui::Layout::left_to_right(Align::Center),
                            |ui| {
                                if let Some(lang_label) = display_language_label(language) {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(lang_label)
                                                .monospace()
                                                .size(12.0 * zoom)
                                                .strong()
                                                .color(palette.muted_fg),
                                        )
                                        .truncate(),
                                    );
                                }
                            },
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

            // Cuerpo del bloque de código con ajuste automático de línea (soft wrap, FR-005)
            egui::Frame::NONE
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    let wrap_width = ui
                        .available_width()
                        .min(frame_inner_w)
                        .max(MIN_CODE_WRAP_WIDTH);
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
                        let key = (doc_generation, block_idx);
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
                    job.wrap.max_width = wrap_width;
                    job.wrap.break_anywhere = false;
                    let galley = ui.fonts(|f| f.layout_job(job));
                    ui.add(egui::Label::new(galley));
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
    use crate::viewer::collect_missing_chars;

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

    #[test]
    fn test_multiline_code_block_preserves_newlines_and_blank_lines_when_missing_has_newline() {
        // A-69 / FR-001 / FR-003: incluso si `MISSING` contuviese `'\n'`, el
        // bloque de código conserva todos sus saltos de línea, líneas en blanco
        // internas y alineación de spans de resaltado.
        fonts::clear_copy_registry();
        let mut missing = std::collections::HashSet::new();
        missing.insert('\n');
        fonts::set_missing_chars(missing);

        let palette = ThemePalette::dark();
        let fmt = TextFormat::default();
        let code = "echo 1\n\necho 2";
        let spans = [
            crate::highlight::Span {
                start: 0,
                end: 4,
                kind: crate::highlight::TokenKind::Keyword,
            },
            crate::highlight::Span {
                start: 8,
                end: 12,
                kind: crate::highlight::TokenKind::Keyword,
            },
        ];
        let job = build_code_job(code, &spans, &fmt, &palette);
        assert_eq!(job_text(&job), "echo 1\n\necho 2");
        assert!(!job.text.contains(fonts::REPLACEMENT_CHAR));
        assert_eq!(job.text.matches('\n').count(), 2);
        assert_eq!(job.sections.len(), 4, "keyword + plano + keyword + plano");
        assert_eq!(&job.text[job.sections[2].byte_range.clone()], "echo");
        assert_eq!(
            job.sections[2].format.color,
            token_color(crate::highlight::TokenKind::Keyword, &palette)
        );
        fonts::set_missing_chars(std::collections::HashSet::new());
        fonts::clear_copy_registry();
    }

    #[test]
    fn test_collect_missing_chars_ignores_newline_and_covers_example_file_chars() {
        // A-69 / FR-001: un documento multilínea con caracteres de caja, flechas,
        // tildes y emojis comunes no debe marcar `'\n'` ni ningún otro carácter
        // disponible en las fuentes incluidas.
        let ctx = egui::Context::default();
        register_bold_font(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("init");
            });
        });
        let sample = "<proyecto>/ ← repo público (código)\n├── .gitignore → ✅ ❌ 🔗\n";
        let unique: std::collections::HashSet<char> = sample.chars().collect();
        let missing = collect_missing_chars(&ctx, unique);
        assert!(
            missing.is_empty(),
            "no debería haber caracteres faltantes ni '\\n': {missing:?}"
        );
    }

    #[test]
    fn test_display_language_label_extracts_first_token_or_none() {
        // FR-007 / Q3 Opción A: primer token no vacío del info string; None si vacío.
        assert_eq!(
            display_language_label("bash title=\"install.sh\""),
            Some("bash")
        );
        assert_eq!(display_language_label("text"), Some("text"));
        assert_eq!(display_language_label("   rust   ignore  "), Some("rust"));
        assert_eq!(display_language_label(""), None);
        assert_eq!(display_language_label("   \t "), None);
    }

    #[test]
    fn test_render_code_block_soft_wraps_long_lines_without_horizontal_overflow() {
        // FR-005 / FR-006 / SC-002: líneas largas (120 car. y token continuo de 200 car.)
        // se ajustan al ancho disponible en 980×700, 700×600 y 650×450 (zoom 1.0 y 1.25).
        let long_sentence = "Mantén el tono y la longitud del resto del fichero, en español y sin comentarios de más. Enseñármelo antes de guardarlo.".to_string();
        let long_token = "a".repeat(200);
        let lines = vec![long_sentence.clone(), long_token.clone()];
        let expected_copy = format!("{long_sentence}\n{long_token}");

        let palette = ThemePalette::dark();
        for (w, h, zoom) in [
            (980.0_f32, 700.0_f32, 1.0_f32),
            (980.0, 700.0, 1.25),
            (700.0, 600.0, 1.0),
            (650.0, 450.0, 1.0),
            (650.0, 450.0, 1.25),
        ] {
            let ctx = egui::Context::default();
            register_bold_font(&ctx);
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.label("init");
                });
            });

            let cache: HighlightCache = RefCell::new(HashMap::new());
            let mut match_counter = 0usize;
            let mut copied = false;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::Frame::NONE
                        .inner_margin(Margin::symmetric(24, 18))
                        .show(ui, |ui| {
                            let _ = render_code_block(
                                ui,
                                "text",
                                &lines,
                                zoom,
                                &palette,
                                "",
                                None,
                                &mut match_counter,
                                &mut copied,
                                &cache,
                                1,
                                0,
                            );
                        });
                });
            });

            let mut found_code_body = false;
            for clipped in &output.shapes {
                if let egui::Shape::Text(ts) = &clipped.shape {
                    if ts.galley.job.text.contains(&long_sentence) {
                        found_code_body = true;
                        assert!(!ts.galley.elided, "no debe elidirse en {w}x{h} zoom {zoom}");
                        assert!(
                            ts.galley.rows.len() > 2,
                            "las líneas largas deben envolverse en varias filas en {w}x{h} zoom {zoom}, rows={}",
                            ts.galley.rows.len()
                        );
                        let right_edge = ts.pos.x + ts.galley.size().x;
                        assert!(
                            right_edge <= clipped.clip_rect.max.x + 1.0,
                            "desbordamiento derecho en {w}x{h} zoom {zoom}: right={right_edge:.1} > clip_max={:.1}",
                            clipped.clip_rect.max.x
                        );
                        assert_eq!(
                            ts.galley.job.text, expected_copy,
                            "el texto subyacente conserva las líneas originales sin saltos añadidos"
                        );
                    }
                }
            }
            assert!(
                found_code_body,
                "debió renderizarse el cuerpo del bloque en {w}x{h}"
            );
        }
    }

    #[test]
    fn test_render_code_block_header_omits_empty_language_and_handles_long_info_string() {
        // FR-007 / Q3 Opción A: cerca sin lenguaje no muestra "código"; info string
        // largo muestra solo el primer token sin desbordar la cabecera en 650×450.
        let palette = ThemePalette::light();
        for (lang, expect_absent, expect_present) in [
            ("", Some("código"), None),
            (
                "bash title=\"una_descripcion_larguisima_que_no_debe_desbordar_el_marco\"",
                None,
                Some("bash"),
            ),
        ] {
            let ctx = egui::Context::default();
            register_bold_font(&ctx);
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.label("init");
                });
            });
            let cache: HighlightCache = RefCell::new(HashMap::new());
            let mut match_counter = 0usize;
            let mut copied = false;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(650.0, 450.0))),
                ..Default::default()
            };
            let lines = vec!["echo ok".to_string()];
            let output = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::Frame::NONE
                        .inner_margin(Margin::symmetric(24, 18))
                        .show(ui, |ui| {
                            let _ = render_code_block(
                                ui,
                                lang,
                                &lines,
                                1.25,
                                &palette,
                                "",
                                None,
                                &mut match_counter,
                                &mut copied,
                                &cache,
                                1,
                                0,
                            );
                        });
                });
            });

            let texts: Vec<&str> = output
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Text(ts) => Some(ts.galley.job.text.as_str()),
                    _ => None,
                })
                .collect();
            if let Some(absent) = expect_absent {
                assert!(
                    !texts.contains(&absent),
                    "no debe mostrarse {absent:?} cuando language está vacío: {texts:?}"
                );
            }
            if let Some(present) = expect_present {
                assert!(
                    texts.contains(&present),
                    "debe mostrarse {present:?} en la cabecera: {texts:?}"
                );
            }
            assert!(
                texts.contains(&"Copiar"),
                "el botón Copiar debe seguir visible"
            );
        }
    }
}
