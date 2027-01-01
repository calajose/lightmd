//! Búsqueda en el documento y resaltado — feature `011` / US5.

use super::*;

impl MarkdownViewerApp {
    pub fn show_search(&mut self) {
        self.search_visible = true;
        self.search_focus_requested = true;
    }

    pub fn hide_search(&mut self) {
        self.search_visible = false;
        self.search_matches.clear();
        self.search_index = None;
        self.search_truncated = false;
        self.last_search_query.clear();
    }

    pub fn recompute_search(&mut self) {
        let query = self.search_query.trim().to_lowercase();
        self.search_matches.clear();
        self.search_index = None;
        self.search_truncated = false;
        self.last_search_query = self.search_query.trim().to_string();

        if query.is_empty() {
            return;
        }

        'outer: for (block_idx, block) in self.blocks.iter().enumerate() {
            let text = block.searchable_text().to_lowercase();
            if text.is_empty() {
                continue;
            }
            let mut count_in_block = 0usize;
            let mut pos = 0usize;
            while let Some(found) = text[pos..].find(&query) {
                self.search_matches.push(SearchMatch {
                    block_index: block_idx,
                    match_in_block: count_in_block,
                });
                count_in_block += 1;
                pos += found + query.len();
                if self.search_matches.len() >= MAX_SEARCH_MATCHES {
                    self.search_truncated = true;
                    break 'outer;
                }
            }
        }
    }

    pub fn search_next(&mut self) {
        let trimmed = self.search_query.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if trimmed != self.last_search_query || self.search_matches.is_empty() {
            self.recompute_search();
        }
        if self.search_matches.is_empty() {
            self.status_text = "No se encontraron coincidencias".to_string();
            return;
        }
        let next = match self.search_index {
            Some(idx) => (idx + 1) % self.search_matches.len(),
            None => 0,
        };
        self.search_index = Some(next);
        self.scroll_to_match = true;
        self.update_search_status();
    }

    pub fn search_previous(&mut self) {
        let trimmed = self.search_query.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if trimmed != self.last_search_query || self.search_matches.is_empty() {
            self.recompute_search();
        }
        if self.search_matches.is_empty() {
            self.status_text = "No se encontraron coincidencias".to_string();
            return;
        }
        let prev = match self.search_index {
            Some(0) | None => self.search_matches.len() - 1,
            Some(idx) => idx - 1,
        };
        self.search_index = Some(prev);
        self.scroll_to_match = true;
        self.update_search_status();
    }

    pub(super) fn update_search_status(&mut self) {
        if let Some(idx) = self.search_index {
            let suffix = if self.search_truncated {
                " (máximo alcanzado)"
            } else {
                ""
            };
            self.status_text = format!(
                "Coincidencia {} de {}{}",
                idx + 1,
                self.search_matches.len(),
                suffix
            );
        }
    }

    pub(super) fn render_search_bar(&mut self, ui: &mut Ui) {
        if !self.search_visible {
            return;
        }
        ui.horizontal(|ui| {
            ui.label("Buscar:");
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .hint_text("Escribe y pulsa Enter…")
                    .desired_width(280.0),
            );
            if self.search_focus_requested {
                response.request_focus();
                self.search_focus_requested = false;
            }
            if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.search_next();
                response.request_focus();
            }
            if ui.button("Anterior").clicked() {
                self.search_previous();
            }
            if ui.button("Siguiente").clicked() {
                self.search_next();
            }
            if ui.button("Cerrar").clicked() {
                self.hide_search();
            }
        });
    }
}

// Sin cambio de firma: la agrupación de argumentos viaja en el refactor de
// US5 (`specs/011-hardening-performance`, research.md R7).
#[allow(clippy::too_many_arguments)]
pub(super) fn append_text_with_search(
    job: &mut LayoutJob,
    text: &str,
    base_format: &TextFormat,
    is_bold: bool,
    query_lower: &str,
    active_occurrence: Option<usize>,
    match_counter: &mut usize,
    palette: &ThemePalette,
) {
    // FR-007 / FR-011 y feature `010` FR-002/FR-003: la búsqueda se hace sobre
    // el texto **fuente** y se emite el texto de dibujo, con la misma longitud
    // en caracteres (`data-model.md`: `DisplayMap` I1), trasladando cada rango
    // por índice de carácter. Así una secuencia compuesta se localiza y se
    // resalta por su texto original (C1.4).
    let display = fonts::display_text(text);
    let display: &str = display.as_ref();
    fonts::register_copy_pair(display, text);
    // Offsets en bytes de `display` por índice de carácter (incluye el final).
    let mut display_starts: Vec<usize> = display.char_indices().map(|(b, _)| b).collect();
    display_starts.push(display.len());
    let d_slice = |src_start: usize, src_end: usize| -> (usize, usize) {
        let cs = text[..src_start].chars().count();
        let ce = text[..src_end].chars().count();
        (display_starts[cs], display_starts[ce])
    };

    let apply_bold = |fmt: &mut TextFormat| {
        if is_bold && fmt.font_id.family == FontFamily::Proportional {
            // A-14 / FR-014: familia bold embebida en el binario en lugar del
            // truco de `size *= 1.03`, que no cambiaba el trazo. El monoespaciado
            // (código inline dentro de un encabezado) se conserva tal cual.
            fmt.font_id.family = FontFamily::Name(BOLD_FONT_FAMILY.into());
        }
    };

    if query_lower.is_empty() {
        let mut fmt = base_format.clone();
        apply_bold(&mut fmt);
        job.append(display, 0.0, fmt);
        return;
    }

    // A-01: mapear cada byte de la versión en minúsculas a su offset original
    // para no cortar en mitad de un codepoint cuando `to_lowercase` cambia la
    // longitud en bytes (p. ej. `İ` U+0130: 2 bytes → 3 bytes en minúsculas).
    // El mapeo se calcula sobre el texto fuente (búsqueda FR-002).
    let mut lower = String::new();
    let mut map: Vec<usize> = Vec::with_capacity(text.len());
    for (orig_off, ch) in text.char_indices() {
        for lc in ch.to_lowercase() {
            let start = lower.len();
            lower.push(lc);
            for _ in start..lower.len() {
                map.push(orig_off);
            }
        }
    }

    let mut l_pos = 0usize;
    let mut o_pos = 0usize;
    while let Some(rel) = lower[l_pos..].find(query_lower) {
        let l_start = l_pos + rel;
        let l_end = l_start + query_lower.len();
        let o_start = map.get(l_start).copied().unwrap_or(text.len());
        let o_end = if l_end > 0 {
            map.get(l_end - 1)
                .map(|&b| {
                    b + text
                        .get(b..)
                        .and_then(|s| s.chars().next())
                        .map(|c| c.len_utf8())
                        .unwrap_or(0)
                })
                .unwrap_or(text.len())
        } else {
            o_start
        };

        let (d_pos, d_start) = d_slice(o_pos, o_start);
        let (_, d_end) = d_slice(o_start, o_end);

        if d_start > d_pos {
            if let Some(before) = display.get(d_pos..d_start) {
                let mut fmt = base_format.clone();
                apply_bold(&mut fmt);
                job.append(before, 0.0, fmt);
            }
        }
        if let Some(matched) = display.get(d_start..d_end) {
            // A-06: sólo la ocurrencia globalmente seleccionada se pinta como
            // activa; el resto de coincidencias del bloque van en amarillo.
            let is_current = active_occurrence == Some(*match_counter);
            *match_counter += 1;
            let mut match_fmt = base_format.clone();
            apply_bold(&mut match_fmt);
            match_fmt.background = if is_current {
                palette.search_current_bg
            } else {
                palette.search_bg
            };
            match_fmt.color = palette.search_fg;
            job.append(matched, 0.0, match_fmt);
        }
        o_pos = o_end;
        l_pos = l_end;
    }

    if o_pos < text.len() {
        let (d_pos, d_end) = d_slice(o_pos, text.len());
        if let Some(tail) = display.get(d_pos..d_end) {
            let mut fmt = base_format.clone();
            apply_bold(&mut fmt);
            job.append(tail, 0.0, fmt);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::inline_render::build_layout_job;
    use super::*;
    use crate::parser::parse_inline;

    #[test]
    fn test_comment_not_indexed_and_not_drawn() {
        // FR-004 / A-76 (contracts/rendering-and-search.md §2): el comentario
        // `%%…%%` no se dibuja ni se indexa; el texto visible queda continuo.
        let palette = ThemePalette::light();
        let nodes = parse_inline("Texto %%privado%% final");
        let mut job = LayoutJob::default();
        let mut counter = 0usize;
        super::super::inline_render::append_inline_nodes(
            &mut job,
            &nodes,
            14.0,
            Default::default(),
            &palette,
            "",
            None,
            &mut counter,
        );
        let drawn = job_text(&job);
        assert!(drawn.contains("Texto"), "dibujado: {drawn:?}");
        assert!(drawn.contains("final"), "dibujado: {drawn:?}");
        assert!(
            !drawn.contains("privado"),
            "el comentario no debe dibujarse: {drawn:?}"
        );
        assert!(!drawn.contains("%%"), "dibujado: {drawn:?}");
        // Sin búsqueda, el índice del documento tampoco lo contiene.
        let blocks = crate::parser::parse_markdown("Texto %%privado%% final");
        assert!(!blocks[0].searchable_text().contains("privado"));
        assert_eq!(blocks[0].searchable_text(), "Texto final");
        // Y al buscar el texto del comentario no hay coincidencias dibujadas.
        let nodes2 = parse_inline("Texto %%privado%% final");
        let mut job2 = LayoutJob::default();
        let mut counter2 = 0usize;
        super::super::inline_render::append_inline_nodes(
            &mut job2,
            &nodes2,
            14.0,
            Default::default(),
            &palette,
            "privado",
            None,
            &mut counter2,
        );
        assert_eq!(counter2, 0, "el comentario no debe generar coincidencias");
    }

    #[test]
    fn test_append_text_with_search_handles_expanding_lowercase() {
        // A-01 / FR-001: `İ` (U+0130, 2 bytes) pasa a 3 bytes en minúsculas;
        // el mapeo byte→offset evita cortar un codepoint al marcar.
        let palette = ThemePalette::light();
        let fmt = TextFormat::default();
        let mut job = LayoutJob::default();
        let mut counter = 0usize;
        append_text_with_search(
            &mut job,
            "İstanbul ve ist",
            &fmt,
            false,
            &"İstanbul".to_lowercase(),
            None,
            &mut counter,
            &palette,
        );
        assert_eq!(counter, 1);
        assert_eq!(job_text(&job), "İstanbul ve ist");
        // El fragmento marcado es exactamente el match original, sin cortes.
        let highlighted: Vec<&str> = job
            .sections
            .iter()
            .filter(|s| s.format.background == palette.search_bg)
            .map(|s| &job.text[s.byte_range.clone()])
            .collect();
        assert_eq!(highlighted, vec!["İstanbul"]);
    }

    #[test]
    fn test_only_active_occurrence_is_painted_current() {
        // A-06 / FR-006: tres coincidencias, sólo la nº 1 va en `search_current_bg`.
        let palette = ThemePalette::light();
        let fmt = TextFormat::default();
        let mut job = LayoutJob::default();
        let mut counter = 0usize;
        append_text_with_search(
            &mut job,
            "aa bb aa cc aa",
            &fmt,
            false,
            "aa",
            Some(1),
            &mut counter,
            &palette,
        );
        assert_eq!(counter, 3);
        let current: Vec<&str> = job
            .sections
            .iter()
            .filter(|s| s.format.background == palette.search_current_bg)
            .map(|s| &job.text[s.byte_range.clone()])
            .collect();
        assert_eq!(current, vec!["aa"], "sólo la ocurrencia activa");
        let yellow = job
            .sections
            .iter()
            .filter(|s| s.format.background == palette.search_bg)
            .count();
        assert_eq!(yellow, 2);
        assert_eq!(job_text(&job), "aa bb aa cc aa");
    }

    #[test]
    fn test_missing_char_renders_indicator_but_text_is_preserved() {
        // FR-007 / FR-012 / T044: en pantalla se ve `◻`, pero el texto del
        // documento (el que copian los botones) conserva el carácter original.
        let nodes = parse_inline("a\u{E000}b");
        let original = inline_visible_text(&nodes);
        let mut missing = std::collections::HashSet::new();
        missing.insert('\u{E000}');
        fonts::set_missing_chars(missing);

        let palette = ThemePalette::light();
        let fmt = TextFormat::default();
        let mut job = LayoutJob::default();
        let mut counter = 0usize;
        append_text_with_search(
            &mut job,
            &original,
            &fmt,
            false,
            "",
            None,
            &mut counter,
            &palette,
        );

        assert_eq!(job_text(&job), "a◻b");
        assert_eq!(original, "a\u{E000}b", "el texto de Block no se altera");
        fonts::set_missing_chars(Default::default());
    }

    #[test]
    fn test_search_highlight_survives_missing_substitution() {
        // FR-011 / G2: la sustitución 1:1 no desplaza el resaltado de búsqueda.
        let mut missing = std::collections::HashSet::new();
        missing.insert('\u{E000}');
        fonts::set_missing_chars(missing);

        let palette = ThemePalette::light();
        let fmt = TextFormat::default();
        let mut job = LayoutJob::default();
        let mut counter = 0usize;
        append_text_with_search(
            &mut job,
            "a\u{E000}b",
            &fmt,
            false,
            "b",
            Some(0),
            &mut counter,
            &palette,
        );
        assert_eq!(counter, 1);
        assert_eq!(job_text(&job), "a◻b");
        assert_eq!(sections_with_bg(&job, palette.search_current_bg), vec!["b"]);
        fonts::set_missing_chars(Default::default());
    }

    #[test]
    fn test_append_text_without_query_keeps_text_intact() {
        let palette = ThemePalette::light();
        let fmt = TextFormat::default();
        let mut job = LayoutJob::default();
        let mut counter = 0usize;
        append_text_with_search(
            &mut job,
            "sin resaltar",
            &fmt,
            false,
            "",
            None,
            &mut counter,
            &palette,
        );
        assert_eq!(counter, 0);
        assert_eq!(job_text(&job), "sin resaltar");
    }

    /// Secciones cuyo fondo coincide exactamente con `bg`.
    fn sections_with_bg(job: &LayoutJob, bg: Color32) -> Vec<&str> {
        job.sections
            .iter()
            .filter(|s| s.format.background == bg)
            .map(|s| &job.text[s.byte_range.clone()])
            .collect()
    }

    #[test]
    fn test_link_and_image_alt_are_searchable_and_highlighted() {
        // A-05 / FR-005: las etiquetas de enlace y el alt de imagen pasan por
        // `append_text_with_search`, igual que el resto del texto.
        let palette = ThemePalette::light();
        let nodes = parse_inline("Lee [el manual](guia.md) y ![diagrama](d.png)");
        let mut counter = 0usize;
        let job = build_layout_job(
            &nodes,
            14.5,
            false,
            &palette,
            "manual",
            Some(0),
            &mut counter,
        );
        assert_eq!(counter, 1);
        assert_eq!(job_text(&job), "Lee el manual y 🖼 [diagrama]");
        assert_eq!(
            sections_with_bg(&job, palette.search_current_bg),
            vec!["manual"]
        );

        // La búsqueda también ve el alt de la imagen.
        let mut counter = 0usize;
        let job = build_layout_job(
            &nodes,
            14.5,
            false,
            &palette,
            "diagrama",
            Some(0),
            &mut counter,
        );
        assert_eq!(counter, 1);
        assert_eq!(
            sections_with_bg(&job, palette.search_current_bg),
            vec!["diagrama"]
        );
    }

    #[test]
    fn test_inline_code_is_searchable() {
        // A-05 / FR-005: el código inline también se resalta.
        let palette = ThemePalette::light();
        let nodes = parse_inline("usa `cargo test` aquí");
        let mut counter = 0usize;
        let job = build_layout_job(
            &nodes,
            14.5,
            false,
            &palette,
            "cargo",
            Some(0),
            &mut counter,
        );
        assert_eq!(counter, 1);
        assert_eq!(
            sections_with_bg(&job, palette.search_current_bg),
            vec!["cargo"]
        );
    }

    #[test]
    fn test_composite_search_highlights_source_text() {
        // US1 / FR-002 (C1.4): buscar el texto original de una secuencia
        // compuesta localiza y resalta su representación simplificada.
        fonts::clear_copy_registry();
        let palette = ThemePalette::light();
        let fmt = TextFormat::default();
        let mut job = LayoutJob::default();
        let mut counter = 0usize;
        append_text_with_search(
            &mut job,
            "bandera \u{1F1EA}\u{1F1F8} fin",
            &fmt,
            false,
            "\u{1F1EA}\u{1F1F8}",
            Some(0),
            &mut counter,
            &palette,
        );
        assert_eq!(counter, 1);
        assert_eq!(job_text(&job), "bandera \u{1F3F4}\u{200B} fin");
        // El resaltado cubre la representación completa (2 caracteres).
        assert_eq!(
            sections_with_bg(&job, palette.search_current_bg),
            vec!["\u{1F3F4}\u{200B}"]
        );
    }

    #[test]
    fn test_search_on_plain_text_still_aligns_after_refactor() {
        // FR-002: regresión de A-01/A-06 con el nuevo mapeo fuente→dibujo.
        let palette = ThemePalette::light();
        let fmt = TextFormat::default();
        let mut job = LayoutJob::default();
        let mut counter = 0usize;
        append_text_with_search(
            &mut job,
            "aa bb aa",
            &fmt,
            false,
            "aa",
            Some(1),
            &mut counter,
            &palette,
        );
        assert_eq!(counter, 2);
        assert_eq!(
            sections_with_bg(&job, palette.search_current_bg),
            vec!["aa"]
        );
    }

    #[test]
    fn test_multiline_code_and_hard_break_keep_newlines_with_search_and_missing() {
        // A-69 / FR-002 / FR-003: con `MISSING = {'\n'}` y búsqueda activa, tanto
        // un bloque de código multilínea como un salto duro en texto conservan `'\n'`.
        let mut missing = std::collections::HashSet::new();
        missing.insert('\n');
        fonts::set_missing_chars(missing);

        let palette = ThemePalette::dark();
        let fmt = TextFormat::default();
        let mut job = LayoutJob::default();
        let mut counter = 0usize;
        append_text_with_search(
            &mut job,
            "línea uno  \nlínea dos",
            &fmt,
            false,
            "dos",
            Some(0),
            &mut counter,
            &palette,
        );
        assert_eq!(counter, 1);
        assert_eq!(job_text(&job), "línea uno  \nlínea dos");
        assert!(!job.text.contains(fonts::REPLACEMENT_CHAR));

        let mut code_job = LayoutJob::default();
        let mut code_counter = 0usize;
        append_text_with_search(
            &mut code_job,
            "echo 1\n\necho 2",
            &fmt,
            false,
            "echo",
            Some(1),
            &mut code_counter,
            &palette,
        );
        assert_eq!(code_counter, 2);
        assert_eq!(job_text(&code_job), "echo 1\n\necho 2");
        assert!(!code_job.text.contains(fonts::REPLACEMENT_CHAR));

        fonts::set_missing_chars(std::collections::HashSet::new());
    }
}
