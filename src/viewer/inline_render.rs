//! Render de elementos inline — feature `011` / US5.

use super::callouts::{render_callout_block, render_frontmatter_block};
use super::code::render_code_block;
use super::search::append_text_with_search;
use super::table::render_table_block;
use super::*;

/// Estilo heredado al recorrer nodos inline recursivos (T034).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct InlineStyle {
    bold: bool,
    italic: bool,
    strike: bool,
    link: bool,
}

impl InlineStyle {
    pub(super) fn with_bold(self) -> Self {
        Self { bold: true, ..self }
    }
    pub(super) fn with_italic(self) -> Self {
        Self {
            italic: true,
            ..self
        }
    }
    pub(super) fn with_strike(self) -> Self {
        Self {
            strike: true,
            ..self
        }
    }
    pub(super) fn with_link(self) -> Self {
        Self { link: true, ..self }
    }
}

pub(super) fn image_label(alt: &str) -> String {
    if alt.is_empty() {
        "🖼 [img]".to_string()
    } else {
        format!("🖼 [{alt}]")
    }
}

/// ¿Hay algún nodo clicable en el subárbol? Permite conservar el camino
/// rápido de una sola `Label` para la mayoría de párrafos.
pub(super) fn has_clickable(nodes: &[InlineNode]) -> bool {
    nodes.iter().any(|node| match node {
        InlineNode::Link { .. }
        | InlineNode::Image { .. }
        | InlineNode::Autolink { .. }
        | InlineNode::WikiLink { .. }
        | InlineNode::FootnoteRef { .. } => true,
        InlineNode::Bold(children)
        | InlineNode::Italic(children)
        | InlineNode::Strikethrough(children) => has_clickable(children),
        _ => false,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_inline_content(
    ui: &mut Ui,
    nodes: &[InlineNode],
    font_size: f32,
    force_bold: bool,
    palette: &ThemePalette,
    active_query: &str,
    active_occurrence: Option<usize>,
    match_counter: &mut usize,
    clicked_link: &mut Option<String>,
) -> egui::Response {
    if !has_clickable(nodes) {
        let job = build_layout_job(
            nodes,
            font_size,
            force_bold,
            palette,
            active_query,
            active_occurrence,
            match_counter,
        );
        return ui.add(egui::Label::new(job).wrap());
    }

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        render_inline_clickable(
            ui,
            nodes,
            font_size,
            InlineStyle {
                bold: force_bold,
                ..Default::default()
            },
            palette,
            active_query,
            active_occurrence,
            match_counter,
            clicked_link,
        );
    })
    .response
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_inline_clickable(
    ui: &mut Ui,
    nodes: &[InlineNode],
    font_size: f32,
    style: InlineStyle,
    palette: &ThemePalette,
    active_query: &str,
    active_occurrence: Option<usize>,
    match_counter: &mut usize,
    clicked_link: &mut Option<String>,
) {
    for node in nodes {
        match node {
            InlineNode::Link { target, title, .. } => {
                let job = build_layout_job_styled(
                    std::slice::from_ref(node),
                    font_size,
                    style,
                    palette,
                    active_query,
                    active_occurrence,
                    match_counter,
                );
                let resp = ui
                    .add(egui::Label::new(job).sense(Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(title.as_deref().unwrap_or(target));
                if resp.clicked() {
                    *clicked_link = Some(target.clone());
                }
            }
            InlineNode::Autolink { target, .. } => {
                let job = build_layout_job_styled(
                    std::slice::from_ref(node),
                    font_size,
                    style,
                    palette,
                    active_query,
                    active_occurrence,
                    match_counter,
                );
                let resp = ui
                    .add(egui::Label::new(job).sense(Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(target);
                if resp.clicked() {
                    *clicked_link = Some(target.clone());
                }
            }
            InlineNode::Image { target, title, .. } => {
                let job = build_layout_job_styled(
                    std::slice::from_ref(node),
                    font_size,
                    style,
                    palette,
                    active_query,
                    active_occurrence,
                    match_counter,
                );
                let resp = ui
                    .add(egui::Label::new(job).sense(Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(title.as_deref().unwrap_or(target));
                if resp.clicked() {
                    *clicked_link = Some(target.clone());
                }
            }
            InlineNode::FootnoteRef { id, .. } => {
                let job = build_layout_job_styled(
                    std::slice::from_ref(node),
                    font_size,
                    style.with_link(),
                    palette,
                    active_query,
                    active_occurrence,
                    match_counter,
                );
                let resp = ui
                    .add(egui::Label::new(job).sense(Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Ir a la nota");
                if resp.clicked() {
                    *clicked_link = Some(format!("#fn:{id}"));
                }
            }
            InlineNode::WikiLink { target, anchor, .. } => {
                let job = build_layout_job_styled(
                    std::slice::from_ref(node),
                    font_size,
                    style,
                    palette,
                    active_query,
                    active_occurrence,
                    match_counter,
                );
                let resp = ui
                    .add(egui::Label::new(job).sense(Sense::click()))
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(target.as_str());
                if resp.clicked() {
                    // Centinela con la sintaxis de origen (como `#fn:` en las
                    // notas al pie): `[[destino]]` o `[[destino#ancla]]`.
                    let raw = match anchor {
                        Some(a) => format!("[[{target}#{a}]]"),
                        None => format!("[[{target}]]"),
                    };
                    *clicked_link = Some(raw);
                }
            }
            // Q2 del negocio (2027-01-01): los comentarios `%%…%%` no se dibujan.
            InlineNode::Comment { .. } => {}
            InlineNode::Bold(children) => render_inline_clickable(
                ui,
                children,
                font_size,
                style.with_bold(),
                palette,
                active_query,
                active_occurrence,
                match_counter,
                clicked_link,
            ),
            InlineNode::Italic(children) => render_inline_clickable(
                ui,
                children,
                font_size,
                style.with_italic(),
                palette,
                active_query,
                active_occurrence,
                match_counter,
                clicked_link,
            ),
            InlineNode::Strikethrough(children) => render_inline_clickable(
                ui,
                children,
                font_size,
                style.with_strike(),
                palette,
                active_query,
                active_occurrence,
                match_counter,
                clicked_link,
            ),
            other => {
                let job = build_layout_job_styled(
                    std::slice::from_ref(other),
                    font_size,
                    style,
                    palette,
                    active_query,
                    active_occurrence,
                    match_counter,
                );
                ui.add(egui::Label::new(job).wrap());
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_layout_job(
    nodes: &[InlineNode],
    font_size: f32,
    force_bold: bool,
    palette: &ThemePalette,
    active_query: &str,
    active_occurrence: Option<usize>,
    match_counter: &mut usize,
) -> LayoutJob {
    build_layout_job_styled(
        nodes,
        font_size,
        InlineStyle {
            bold: force_bold,
            ..Default::default()
        },
        palette,
        active_query,
        active_occurrence,
        match_counter,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_layout_job_styled(
    nodes: &[InlineNode],
    font_size: f32,
    style: InlineStyle,
    palette: &ThemePalette,
    active_query: &str,
    active_occurrence: Option<usize>,
    match_counter: &mut usize,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    append_inline_nodes(
        &mut job,
        nodes,
        font_size,
        style,
        palette,
        active_query,
        active_occurrence,
        match_counter,
    );
    job
}

#[allow(clippy::too_many_arguments)]
pub(super) fn append_inline_nodes(
    job: &mut LayoutJob,
    nodes: &[InlineNode],
    font_size: f32,
    style: InlineStyle,
    palette: &ThemePalette,
    active_query: &str,
    active_occurrence: Option<usize>,
    match_counter: &mut usize,
) {
    let query_lower = active_query.trim().to_lowercase();
    for node in nodes {
        match node {
            InlineNode::Text(text) => append_node_text(
                job,
                text,
                font_size,
                style,
                palette,
                &query_lower,
                active_occurrence,
                match_counter,
            ),
            InlineNode::Bold(children) => append_inline_nodes(
                job,
                children,
                font_size,
                style.with_bold(),
                palette,
                active_query,
                active_occurrence,
                match_counter,
            ),
            InlineNode::Italic(children) => append_inline_nodes(
                job,
                children,
                font_size,
                style.with_italic(),
                palette,
                active_query,
                active_occurrence,
                match_counter,
            ),
            InlineNode::Strikethrough(children) => append_inline_nodes(
                job,
                children,
                font_size,
                style.with_strike(),
                palette,
                active_query,
                active_occurrence,
                match_counter,
            ),
            InlineNode::Code(text) => {
                let mut format = base_text_format(style, font_size, palette);
                format.font_id = FontId::new((font_size - 1.0).max(10.0), FontFamily::Monospace);
                format.color = palette.inline_code_fg;
                format.background = palette.inline_code_bg;
                append_text_with_search(
                    job,
                    text,
                    &format,
                    style.bold,
                    &query_lower,
                    active_occurrence,
                    match_counter,
                    palette,
                );
            }
            InlineNode::Link { children, .. } => append_inline_nodes(
                job,
                children,
                font_size,
                style.with_link(),
                palette,
                active_query,
                active_occurrence,
                match_counter,
            ),
            InlineNode::Image { alt, .. } => {
                let text = image_label(alt);
                append_node_text(
                    job,
                    &text,
                    font_size,
                    style.with_link(),
                    palette,
                    &query_lower,
                    active_occurrence,
                    match_counter,
                );
            }
            InlineNode::Autolink { label, .. } => append_node_text(
                job,
                label,
                font_size,
                style.with_link(),
                palette,
                &query_lower,
                active_occurrence,
                match_counter,
            ),
            InlineNode::WikiLink {
                target,
                anchor,
                alias,
            } => {
                let text = crate::parser::wikilink_visible_text(target, anchor, alias);
                append_node_text(
                    job,
                    &text,
                    font_size,
                    style.with_link(),
                    palette,
                    &query_lower,
                    active_occurrence,
                    match_counter,
                );
            }
            // Q2 del negocio (2027-01-01): los comentarios `%%…%%` no se dibujan
            // ni se indexan.
            InlineNode::Comment { .. } => {}
            InlineNode::FootnoteRef { number, .. } => {
                let text = format!("[{number}]");
                append_node_text(
                    job,
                    &text,
                    font_size,
                    style.with_link(),
                    palette,
                    &query_lower,
                    active_occurrence,
                    match_counter,
                );
            }
            InlineNode::Html(text) => append_node_text(
                job,
                text,
                font_size,
                style,
                palette,
                &query_lower,
                active_occurrence,
                match_counter,
            ),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn append_node_text(
    job: &mut LayoutJob,
    text: &str,
    font_size: f32,
    style: InlineStyle,
    palette: &ThemePalette,
    query_lower: &str,
    active_occurrence: Option<usize>,
    match_counter: &mut usize,
) {
    let format = base_text_format(style, font_size, palette);
    append_text_with_search(
        job,
        text,
        &format,
        style.bold,
        query_lower,
        active_occurrence,
        match_counter,
        palette,
    );
}

pub(super) fn base_text_format(
    style: InlineStyle,
    font_size: f32,
    palette: &ThemePalette,
) -> TextFormat {
    let mut format = TextFormat {
        font_id: FontId::new(font_size, FontFamily::Proportional),
        color: palette.fg,
        ..Default::default()
    };
    if style.italic {
        format.italics = true;
    }
    if style.strike {
        format.strikethrough = Stroke::new(1.2f32, palette.muted_fg);
        format.color = palette.muted_fg;
    }
    if style.link {
        format.color = palette.link_fg;
        format.underline = Stroke::new(1.0f32, palette.link_fg);
    }
    format
}

pub(super) fn token_color(kind: crate::highlight::TokenKind, palette: &ThemePalette) -> Color32 {
    use crate::highlight::TokenKind;
    match kind {
        TokenKind::Keyword => palette.syntax_keyword,
        TokenKind::Type => palette.syntax_type,
        TokenKind::Function => palette.syntax_function,
        TokenKind::String => palette.syntax_string,
        TokenKind::Number => palette.syntax_number,
        TokenKind::Comment => palette.syntax_comment,
        TokenKind::Operator => palette.syntax_operator,
        TokenKind::Punctuation => palette.syntax_punctuation,
        TokenKind::DiffDel => palette.syntax_diff_removed,
        TokenKind::Plain => palette.fg,
    }
}

/// Renderiza un bloque y, recursivamente, sus contenedores (T039/T040/T055).
#[allow(clippy::too_many_arguments)]
pub(super) fn render_block(
    ui: &mut Ui,
    block: &Block,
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
    match block {
        Block::Blank => {
            ui.add_space(6.0 * zoom);
            None
        }
        Block::HorizontalRule => {
            ui.add_space(8.0 * zoom);
            let avail_w = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, 2.0), Sense::hover());
            ui.painter().line_segment(
                [rect.left_center(), rect.right_center()],
                Stroke::new(1.2f32, palette.table_border),
            );
            ui.add_space(8.0 * zoom);
            None
        }
        Block::Heading { level, inline } => {
            let (size, top_space, bottom_space) = match level {
                1 => (25.0 * zoom, 14.0 * zoom, 8.0 * zoom),
                2 => (20.5 * zoom, 12.0 * zoom, 6.0 * zoom),
                3 => (17.0 * zoom, 10.0 * zoom, 4.0 * zoom),
                4 => (15.0 * zoom, 8.0 * zoom, 3.0 * zoom),
                _ => (14.0 * zoom, 6.0 * zoom, 2.0 * zoom),
            };
            ui.add_space(top_space);
            let resp = render_inline_content(
                ui,
                inline,
                size,
                true,
                palette,
                active_query,
                active_occurrence,
                match_counter,
                clicked_link,
            );
            if *level <= 2 {
                let avail_w = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, 3.0), Sense::hover());
                ui.painter().line_segment(
                    [rect.left_center(), rect.right_center()],
                    Stroke::new(1.0f32, palette.table_border),
                );
            }
            ui.add_space(bottom_space);
            Some(resp)
        }
        Block::Paragraph { inline } => {
            let resp = render_inline_content(
                ui,
                inline,
                14.5 * zoom,
                false,
                palette,
                active_query,
                active_occurrence,
                match_counter,
                clicked_link,
            );
            ui.add_space(3.0 * zoom);
            Some(resp)
        }
        Block::Quote { blocks } => {
            let frame_resp = egui::Frame::NONE
                .fill(palette.quote_bg)
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin {
                    left: 14,
                    right: 12,
                    top: 6,
                    bottom: 6,
                })
                .show(ui, |ui| {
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
                });
            let r = frame_resp.response.rect;
            ui.painter().rect_filled(
                Rect::from_min_max(r.min, Pos2::new(r.min.x + 4.0, r.max.y)),
                CornerRadius::same(2),
                palette.quote_bar,
            );
            ui.add_space(4.0 * zoom);
            Some(frame_resp.response)
        }
        Block::List {
            ordered,
            start,
            tight,
            items,
        } => {
            let mut last_resp: Option<egui::Response> = None;
            for (item_idx, item) in items.iter().enumerate() {
                let marker = if let Some(checked) = item.task {
                    if checked {
                        "☑".to_string()
                    } else {
                        "☐".to_string()
                    }
                } else if *ordered {
                    format!("{}.", start + item_idx as u64)
                } else {
                    match depth % 3 {
                        0 => "•".to_string(),
                        1 => "◦".to_string(),
                        _ => "▪".to_string(),
                    }
                };
                let marker_color = if item.task == Some(true) {
                    palette.link_fg
                } else if *ordered {
                    palette.muted_fg
                } else {
                    palette.link_fg
                };
                let resp = ui
                    .horizontal_top(|ui| {
                        ui.add_space((8.0 + depth as f32 * 18.0) * zoom);
                        ui.label(
                            RichText::new(marker)
                                .size(14.5 * zoom)
                                .color(marker_color)
                                .strong(),
                        );
                        ui.vertical(|ui| {
                            for child in &item.blocks {
                                render_block(
                                    ui,
                                    child,
                                    block_idx,
                                    doc_generation,
                                    depth + 1,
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
                        });
                    })
                    .response;
                last_resp = Some(resp);
                if !*tight {
                    ui.add_space(2.0 * zoom);
                }
            }
            ui.add_space(2.0 * zoom);
            last_resp
        }
        Block::CodeBlock { language, lines } => {
            ui.add_space(4.0 * zoom);
            let resp = render_code_block(
                ui,
                language,
                lines,
                zoom,
                palette,
                active_query,
                active_occurrence,
                match_counter,
                copied_code,
                highlight_cache,
                doc_generation,
                block_idx,
            );
            ui.add_space(6.0 * zoom);
            Some(resp)
        }
        Block::Table {
            headers,
            alignments,
            rows,
        } => {
            ui.add_space(6.0 * zoom);
            let resp = render_table_block(
                ui,
                headers,
                alignments,
                rows,
                zoom,
                palette,
                active_query,
                active_occurrence,
                match_counter,
                clicked_link,
            );
            ui.add_space(8.0 * zoom);
            Some(resp)
        }
        Block::Html(html) => {
            ui.add_space(4.0 * zoom);
            ui.label(
                RichText::new(html)
                    .monospace()
                    .size(13.0 * zoom)
                    .color(palette.muted_fg),
            );
            ui.add_space(4.0 * zoom);
            None
        }
        Block::Frontmatter { entries, raw } => render_frontmatter_block(
            ui,
            entries,
            raw,
            zoom,
            palette,
            active_query,
            active_occurrence,
            match_counter,
        ),
        Block::Callout {
            kind,
            title,
            blocks,
        } => render_callout_block(
            ui,
            kind,
            title.as_deref(),
            blocks,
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
        ),
        Block::FootnoteSection { notes } => {
            ui.add_space(10.0 * zoom);
            let avail_w = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, 2.0), Sense::hover());
            ui.painter().line_segment(
                [rect.left_center(), rect.right_center()],
                Stroke::new(1.0f32, palette.table_border),
            );
            ui.add_space(6.0 * zoom);
            for note in notes {
                ui.horizontal_top(|ui| {
                    let marker = format!("[{}]", note.number);
                    let marker_resp = ui
                        .add(
                            egui::Label::new(
                                RichText::new(marker)
                                    .size(13.5 * zoom)
                                    .color(palette.link_fg)
                                    .strong(),
                            )
                            .sense(Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("Volver a la referencia");
                    if marker_resp.clicked() {
                        *clicked_link = Some(format!("#fnref:{}", note.id));
                    }
                    ui.vertical(|ui| {
                        for child in &note.blocks {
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
                        let back = ui
                            .add(
                                egui::Label::new(
                                    RichText::new("↩").size(13.0 * zoom).color(palette.link_fg),
                                )
                                .sense(Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Volver a la referencia");
                        if back.clicked() {
                            *clicked_link = Some(format!("#fnref:{}", note.id));
                        }
                    });
                });
            }
            ui.add_space(4.0 * zoom);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_inline;

    #[test]
    fn test_heading_uses_bold_font_family() {
        // A-14 / FR-014: los encabezados (force_bold) usan la familia embebida.
        let palette = ThemePalette::light();
        let nodes = vec![InlineNode::Text("Título".into())];
        let mut counter = 0usize;
        let job = build_layout_job(&nodes, 25.0, true, &palette, "", None, &mut counter);
        assert!(job
            .sections
            .iter()
            .all(|s| { s.format.font_id.family == FontFamily::Name(BOLD_FONT_FAMILY.into()) }));
        assert_eq!(job_text(&job), "Título");
    }

    #[test]
    fn test_bold_inline_node_uses_bold_font_family() {
        let palette = ThemePalette::light();
        let nodes = parse_inline("**importante**");
        let mut counter = 0usize;
        let job = build_layout_job(&nodes, 14.5, false, &palette, "", None, &mut counter);
        assert!(job
            .sections
            .iter()
            .all(|s| { s.format.font_id.family == FontFamily::Name(BOLD_FONT_FAMILY.into()) }));
    }
}
