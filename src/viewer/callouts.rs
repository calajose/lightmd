//! Render de frontmatter YAML y *callouts* de Obsidian — feature `012` / US4.

use super::inline_render::render_block;
use super::search::append_text_with_search;
use super::*;

/// Dibuja un bloque de frontmatter YAML inicial como tarjeta compacta de
/// metadatos (FR-011, `contracts/rendering-and-search.md` §2). Omite dibujo si
/// el frontmatter está completamente vacío (`---\n---`).
#[allow(clippy::too_many_arguments)]
pub(super) fn render_frontmatter_block(
    ui: &mut Ui,
    entries: &[crate::frontmatter::FrontmatterEntry],
    raw: &str,
    zoom: f32,
    palette: &ThemePalette,
    active_query: &str,
    active_occurrence: Option<usize>,
    match_counter: &mut usize,
) -> Option<egui::Response> {
    if entries.is_empty() && raw.trim().is_empty() {
        return None;
    }

    let query_lower = active_query.trim().to_lowercase();
    let avail_before = ui.available_width().max(120.0);
    ui.add_space(4.0 * zoom);

    let frame_resp = egui::Frame::NONE
        .fill(palette.surface_bg)
        .corner_radius(CornerRadius::same(6))
        .stroke(Stroke::new(1.0f32, palette.table_border))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            let wrap_w = ui.available_width().min(avail_before).max(120.0);
            if !entries.is_empty() {
                let key_fmt = TextFormat {
                    font_id: FontId::new(12.5 * zoom, FontFamily::Name(BOLD_FONT_FAMILY.into())),
                    color: palette.muted_fg,
                    ..Default::default()
                };
                let val_fmt = TextFormat {
                    font_id: FontId::new(13.0 * zoom, FontFamily::Proportional),
                    color: palette.fg,
                    ..Default::default()
                };
                for (idx, entry) in entries.iter().enumerate() {
                    if idx > 0 {
                        ui.add_space(2.0 * zoom);
                    }
                    let mut job = LayoutJob::default();
                    let key_part = format!("{}: ", entry.key);
                    append_text_with_search(
                        &mut job,
                        &key_part,
                        &key_fmt,
                        true,
                        &query_lower,
                        active_occurrence,
                        match_counter,
                        palette,
                    );
                    if !entry.value.is_empty() {
                        append_text_with_search(
                            &mut job,
                            &entry.value,
                            &val_fmt,
                            false,
                            &query_lower,
                            active_occurrence,
                            match_counter,
                            palette,
                        );
                    }
                    job.wrap.max_width = wrap_w;
                    let galley = ui.fonts(|f| f.layout_job(job));
                    ui.add(egui::Label::new(galley));
                }
            } else {
                let raw_fmt = TextFormat {
                    font_id: FontId::new(13.0 * zoom, FontFamily::Proportional),
                    color: palette.fg,
                    ..Default::default()
                };
                let mut job = LayoutJob::default();
                append_text_with_search(
                    &mut job,
                    raw,
                    &raw_fmt,
                    false,
                    &query_lower,
                    active_occurrence,
                    match_counter,
                    palette,
                );
                job.wrap.max_width = wrap_w;
                let galley = ui.fonts(|f| f.layout_job(job));
                ui.add(egui::Label::new(galley));
            }
        });

    ui.add_space(6.0 * zoom);
    Some(frame_resp.response)
}

/// Dibuja un *callout* de Obsidian (`> [!tipo] [título]`) como recuadro
/// destacado con barra lateral de acento, título limpio y bloques hijos
/// recursivos (FR-012, `contracts/rendering-and-search.md` §3).
#[allow(clippy::too_many_arguments)]
pub(super) fn render_callout_block(
    ui: &mut Ui,
    kind: &crate::callout::CalloutKind,
    title: Option<&[InlineNode]>,
    blocks: &[Block],
    block_idx: usize,
    doc_generation: u64,
    depth: usize,
    zoom: f32,
    palette: &ThemePalette,
    active_query: &str,
    active_occurrence: Option<usize>,
    match_counter: &mut usize,
    clicked_link: &mut Option<String>,
    copied_code: &mut bool,
    highlight_cache: &HighlightCache,
) -> Option<egui::Response> {
    let (accent, bg) = crate::theme::callout_colors(kind, palette.is_dark(), palette);
    let query_lower = active_query.trim().to_lowercase();
    let title_font_size = 14.0 * zoom;

    ui.add_space(4.0 * zoom);
    let frame_resp = egui::Frame::NONE
        .fill(bg)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin {
            left: 14,
            right: 12,
            top: 8,
            bottom: 8,
        })
        .show(ui, |ui| {
            let wrap_w = ui.available_width().max(120.0);

            // Fila de título: personalizado (con formato inline) o predeterminado en español.
            let mut title_palette = *palette;
            title_palette.fg = accent;
            title_palette.inline_code_fg = accent;
            match title {
                Some(nodes) if !nodes.is_empty() => {
                    let mut job = super::inline_render::build_layout_job(
                        nodes,
                        title_font_size,
                        true,
                        &title_palette,
                        active_query,
                        active_occurrence,
                        match_counter,
                    );
                    if !super::inline_render::has_clickable(nodes) {
                        job.wrap.max_width = wrap_w;
                        let galley = ui.fonts(|f| f.layout_job(job));
                        ui.add(egui::Label::new(galley));
                    } else {
                        let _ = job;
                        let _ = super::inline_render::render_inline_content(
                            ui,
                            nodes,
                            title_font_size,
                            true,
                            &title_palette,
                            active_query,
                            active_occurrence,
                            match_counter,
                            clicked_link,
                        );
                    }
                }
                _ => {
                    let default_title = kind.default_title();
                    let title_fmt = TextFormat {
                        font_id: FontId::new(
                            title_font_size,
                            FontFamily::Name(BOLD_FONT_FAMILY.into()),
                        ),
                        color: accent,
                        ..Default::default()
                    };
                    let mut job = LayoutJob::default();
                    append_text_with_search(
                        &mut job,
                        &default_title,
                        &title_fmt,
                        true,
                        &query_lower,
                        active_occurrence,
                        match_counter,
                        palette,
                    );
                    job.wrap.max_width = wrap_w;
                    let galley = ui.fonts(|f| f.layout_job(job));
                    ui.add(egui::Label::new(galley));
                }
            }

            if !blocks.is_empty() {
                ui.add_space(4.0 * zoom);
                for child in blocks {
                    render_block(
                        ui,
                        child,
                        block_idx,
                        doc_generation,
                        depth,
                        zoom,
                        palette,
                        active_query,
                        active_occurrence,
                        match_counter,
                        clicked_link,
                        copied_code,
                        highlight_cache,
                    );
                }
            }
        });

    let r = frame_resp.response.rect;
    ui.painter().rect_filled(
        Rect::from_min_max(r.min, Pos2::new(r.min.x + 4.0, r.max.y)),
        CornerRadius::same(2),
        accent,
    );
    ui.add_space(4.0 * zoom);
    Some(frame_resp.response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_markdown;

    fn rendered_texts(output: &egui::FullOutput) -> Vec<String> {
        output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(ts) => Some(ts.galley.job.text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn test_frontmatter_renders_compact_card_and_empty_is_skipped() {
        // US4 / FR-011 / contracts/rendering-and-search.md §2
        let ctx = egui::Context::default();
        register_bold_font(&ctx);
        let palette = ThemePalette::light();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("init");
            });
        });

        let blocks = parse_markdown("---\ntitle: Mi nota\nstatus: ok\n---\n\n# Título\n");
        let mut app = test_app();
        app.blocks = blocks;
        app.doc_generation = 1;

        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.render_document(ctx, ui, &palette);
            });
        });
        let texts = rendered_texts(&output);
        assert!(
            texts.iter().any(|t| t == "title: Mi nota"),
            "debe renderizar la propiedad de frontmatter: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "status: ok"),
            "debe renderizar status de frontmatter: {texts:?}"
        );

        // Frontmatter vacío (`---\n---`) no dibuja ninguna tarjeta.
        let ctx_empty = egui::Context::default();
        register_bold_font(&ctx_empty);
        let _ = ctx_empty.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("init");
            });
        });
        let mut app_empty = test_app();
        app_empty.blocks = parse_markdown("---\n---\n");
        app_empty.doc_generation = 1;
        let input_empty = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            ..Default::default()
        };
        let out_empty = ctx_empty.run(input_empty, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app_empty.render_document(ctx, ui, &palette);
            });
        });
        assert!(
            rendered_texts(&out_empty).is_empty(),
            "frontmatter vacío no debe emitir texto: {:?}",
            rendered_texts(&out_empty)
        );
    }

    #[test]
    fn test_callout_renders_clean_title_with_table_and_wrapped_code_and_normal_quote_stays_quote() {
        // US4 / FR-012 / SC-004: callouts con título limpio, sin `[!tipo]`,
        // con bloque de código multilínea envuelto dentro del callout, tabla interna,
        // y cita normal preservada.
        let ctx = egui::Context::default();
        register_bold_font(&ctx);
        let palette = ThemePalette::dark();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("init");
            });
        });

        let md = "\
> [!important] Rama `main` desde el primer commit
> Detalle del comando:
>
> ```bash
> git config --global init.defaultBranch main
> echo segunda línea
> ```
>
> [!warning]
> Aviso sin título extra.
>
> | A | B |
> | --- | --- |
> | 1 | 2 |

> Cita normal
> segunda línea";
        let mut app = test_app();
        app.blocks = parse_markdown(md);
        app.doc_generation = 1;

        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 700.0))),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.render_document(ctx, ui, &palette);
            });
        });
        let texts = rendered_texts(&output);
        assert!(
            texts
                .iter()
                .any(|t| t == "Rama main desde el primer commit"),
            "debe mostrar título personalizado formateado: {texts:?}"
        );
        assert!(
            !texts
                .iter()
                .any(|t| t.contains("[!important]") || t.contains("[!warning]")),
            "no debe aparecer la marca cruda [!tipo]: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "Advertencia"),
            "debe mostrar título predeterminado 'Advertencia': {texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|t| t == "git config --global init.defaultBranch main\necho segunda línea"),
            "el bloque de código dentro del callout debe conservar sus saltos de línea: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("Cita normal")),
            "la cita normal debe seguir renderizándose: {texts:?}"
        );
    }

    #[test]
    fn test_search_highlights_matches_across_frontmatter_and_callout() {
        // US4 / SC-005: Ctrl+F localiza y resalta tanto en frontmatter como en callouts.
        let ctx = egui::Context::default();
        register_bold_font(&ctx);
        let palette = ThemePalette::light();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("init");
            });
        });

        let mut app = test_app();
        app.blocks = parse_markdown(
            "---\ntitle: Guía principal\n---\n\n> [!warning] Aviso clave\n> Contenido clave del cuerpo.\n",
        );
        app.search_visible = true;
        app.search_query = "clave".to_string();
        app.recompute_search();
        app.doc_generation = 1;
        assert_eq!(
            app.search_matches.len(),
            2,
            "debe hallar 'clave' en el título y en el cuerpo del callout"
        );

        app.search_index = Some(0);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.render_document(ctx, ui, &palette);
            });
        });
        let highlighted: Vec<&str> = output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(ts) => Some(ts.galley.as_ref()),
                _ => None,
            })
            .flat_map(|g| {
                g.job
                    .sections
                    .iter()
                    .filter(|s| {
                        s.format.background == palette.search_current_bg
                            || s.format.background == palette.search_bg
                    })
                    .map(|s| &g.job.text[s.byte_range.clone()])
            })
            .collect();
        assert_eq!(highlighted, vec!["clave", "clave"]);
    }

    #[test]
    fn test_render_user_example_file_has_zero_replacement_glyphs_zero_raw_callouts_and_zero_overflow(
    ) {
        // SC-001..SC-006 sobre el fichero real del negocio (solo lectura, si existe):
        // verifica en render headless de `render_document` en claro y oscuro, 980×700
        // y 650×450, zoom 1.0 y 1.25, que ningún bloque de código tiene `◻` espurias,
        // ningún callout muestra `[!tipo]` crudo, el frontmatter no genera H2 espurio
        // y ninguna línea de código desborda el recorte horizontal.
        let user_file = std::path::Path::new(
            "/run/user/1000/74f73a8a2ae04fa695dd68abfba24671/storage/emulated/0/Documents/Obsidian/Privado/Desarrollo/OpenCode/Reglas_y_Prompts/Montar specs privadas en cualquier proyecto.md",
        );
        if !user_file.exists() {
            return;
        }

        let bytes_before = std::fs::read(user_file).expect("leer fichero del negocio");
        let content = decode_file_bytes(&bytes_before);
        let blocks = parse_markdown(&content);

        let unique: std::collections::HashSet<char> = content.chars().collect();
        let normalize = fonts::needs_zero_width_fix(&unique);

        for (dark_mode, w, h, zoom) in [
            (true, 980.0_f32, 700.0_f32, 1.0_f32),
            (false, 650.0, 450.0, 1.25),
        ] {
            fonts::clear_copy_registry();
            fonts::set_display_state(std::collections::HashSet::new(), normalize);

            let ctx = egui::Context::default();
            register_bold_font(&ctx);
            let palette = if dark_mode {
                ThemePalette::dark()
            } else {
                ThemePalette::light()
            };
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.label("init");
                });
            });
            let unique_clone = unique.clone();
            let missing = collect_missing_chars(&ctx, unique_clone);
            assert!(
                missing.is_empty(),
                "el fichero del negocio no debe tener caracteres faltantes (dark={dark_mode}): {missing:?}"
            );
            fonts::set_display_state(missing, normalize);

            let mut app = test_app();
            app.dark_mode = dark_mode;
            app.zoom = zoom;
            app.blocks = blocks.clone();
            app.doc_generation = 1;

            let mut all_texts: Vec<String> = Vec::new();
            let mut offset_y = 0.0_f32;
            for _step in 0..40 {
                app.pending_scroll_offset = Some(offset_y);
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))),
                    ..Default::default()
                };
                let output = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        app.render_document(ctx, ui, &palette);
                    });
                });

                let step_texts = rendered_texts(&output);
                assert!(
                    !step_texts.iter().any(|t| t.contains(fonts::REPLACEMENT_CHAR)),
                    "no debe aparecer ningún carácter ◻ en el render (dark={dark_mode}, w={w}, zoom={zoom}, y={offset_y})"
                );
                assert!(
                    !step_texts.iter().any(|t| t.contains("[!info]")
                        || t.contains("[!tip]")
                        || t.contains("[!important]")
                        || t.contains("[!warning]")),
                    "no debe aparecer ninguna marca cruda [!tipo] en el render (dark={dark_mode}, y={offset_y})"
                );
                for clipped in &output.shapes {
                    if let egui::Shape::Text(ts) = &clipped.shape {
                        let is_code_body = ts
                            .galley
                            .job
                            .sections
                            .first()
                            .is_some_and(|s| s.format.font_id.family == FontFamily::Monospace)
                            && !ts.galley.job.text.is_empty();
                        if is_code_body {
                            let right_edge = ts.pos.x + ts.galley.size().x;
                            assert!(
                                right_edge <= clipped.clip_rect.max.x + 1.0,
                                "bloque de código desbordado en dark={dark_mode} w={w} zoom={zoom} y={offset_y}: right={right_edge:.1} > clip_max={:.1} text={:?}",
                                clipped.clip_rect.max.x,
                                ts.galley.job.text.chars().take(60).collect::<String>()
                            );
                        }
                    }
                }
                all_texts.extend(step_texts);

                let (_, content_h, view_h) = app.scroll_metrics;
                if offset_y + view_h >= content_h || content_h == 0.0 {
                    break;
                }
                offset_y += (view_h * 0.8).max(200.0);
            }

            let texts = all_texts;
            assert!(
                !app.blocks.iter().any(|b| matches!(
                    b,
                    Block::Heading { inline, .. }
                        if inline_visible_text(inline).starts_with("title:")
                )),
                "el frontmatter no debe parsearse como encabezado H2"
            );
            assert!(
                texts
                    .iter()
                    .any(|t| t == "title: Montar specs privadas en cualquier proyecto"),
                "debe renderizarse el frontmatter como propiedad de metadatos"
            );
            assert!(
                texts
                    .iter()
                    .any(|t| t.contains("Mantén el tono y la longitud")),
                "debe renderizarse el bloque de Prompt 2 con su línea larga"
            );
            assert!(
                texts
                    .iter()
                    .any(|t| t.contains("Rama main desde el primer commit")),
                "debe renderizarse el título del callout Important L149"
            );
            assert!(
                texts
                    .iter()
                    .any(|t| t.contains("git config --global init.defaultBranch main")),
                "debe renderizarse el bloque de código dentro del callout L156–L158"
            );
        }

        // También con búsqueda Ctrl+F activa sobre el fichero real.
        fonts::clear_copy_registry();
        fonts::set_display_state(std::collections::HashSet::new(), normalize);
        let ctx = egui::Context::default();
        register_bold_font(&ctx);
        let palette = ThemePalette::dark();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("init");
            });
        });
        let mut app = test_app();
        app.dark_mode = true;
        app.blocks = blocks;
        app.search_visible = true;
        app.search_query = "EOF".to_string();
        app.recompute_search();
        app.doc_generation = 1;
        assert!(
            !app.search_matches.is_empty(),
            "debe encontrar 'EOF' en el bloque bash"
        );
        app.search_index = Some(0);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(980.0, 700.0))),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.render_document(ctx, ui, &palette);
            });
        });
        let texts = rendered_texts(&output);
        assert!(
            !texts.iter().any(|t| t.contains(fonts::REPLACEMENT_CHAR)),
            "ni siquiera con Ctrl+F activo debe aparecer ◻ en el fichero real"
        );

        // Principio V: el archivo en disco permanece intacto byte a byte.
        let bytes_after = std::fs::read(user_file).expect("releer fichero del negocio");
        assert_eq!(
            bytes_before, bytes_after,
            "el fichero del usuario no cambió"
        );
    }
}
