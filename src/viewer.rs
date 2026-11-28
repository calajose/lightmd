//! Interfaz gráfica nativa de LightMD Viewer construida con egui / eframe.

use crate::diagnostics;
use crate::parser::{inline_visible_text, parse_markdown, Block, ColumnAlign, InlineNode};
use crate::theme::{apply_egui_theme, detect_system_dark_mode, ThemePalette};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, CornerRadius, FontFamily, FontId, Key, Margin, Modifiers, Pos2, Rect, RichText,
    ScrollArea, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
};
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

pub const APP_NAME: &str = "LightMD Viewer";
pub const DEFAULT_WIDTH: f32 = 980.0;
pub const DEFAULT_HEIGHT: f32 = 700.0;
pub const MAX_COL_PX: f32 = 420.0;
pub const MIN_COL_PX: f32 = 68.0;
pub const MAX_TABLE_ROWS: usize = 500;
pub const MAX_FILE_BYTES: u64 = 8_000_000;
pub const MAX_SEARCH_MATCHES: usize = 2000;

const APP_ICON_PNG: &[u8] = include_bytes!("../resources/lightmd.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchMatch {
    pub block_index: usize,
    pub match_in_block: usize,
}

pub fn load_app_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

pub struct MarkdownViewerApp {
    pub current_file: Option<PathBuf>,
    pub blocks: Vec<Block>,
    pub dark_mode: bool,
    pub debug: bool,
    pub zoom: f32,
    pub status_text: String,
    pub search_visible: bool,
    pub search_focus_requested: bool,
    pub search_query: String,
    pub last_search_query: String,
    pub search_matches: Vec<SearchMatch>,
    pub search_index: Option<usize>,
    pub search_truncated: bool,
    pub scroll_to_match: bool,
    pub show_about_modal: bool,
    pub show_diagnostics_modal: bool,
    pub diagnostics_text: String,
    pub error_modal: Option<String>,
    pub pending_large_file: Option<(PathBuf, u64)>,
    toolbar_icon: Option<TextureHandle>,
}

impl MarkdownViewerApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_file: Option<PathBuf>,
        dark_mode: Option<bool>,
        debug: bool,
    ) -> Self {
        let is_dark = dark_mode.unwrap_or_else(detect_system_dark_mode);
        apply_egui_theme(&cc.egui_ctx, is_dark);

        let toolbar_icon = image::load_from_memory(APP_ICON_PNG).ok().map(|img| {
            let rgba = img.into_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            cc.egui_ctx
                .load_texture("lightmd_toolbar_icon", color_image, TextureOptions::LINEAR)
        });

        let mut app = Self {
            current_file: None,
            blocks: Vec::new(),
            dark_mode: is_dark,
            debug,
            zoom: 1.0,
            status_text: "Listo".to_string(),
            search_visible: false,
            search_focus_requested: false,
            search_query: String::new(),
            last_search_query: String::new(),
            search_matches: Vec::new(),
            search_index: None,
            search_truncated: false,
            scroll_to_match: false,
            show_about_modal: false,
            show_diagnostics_modal: false,
            diagnostics_text: String::new(),
            error_modal: None,
            pending_large_file: None,
            toolbar_icon,
        };

        if let Some(path) = initial_file {
            app.open_path(&cc.egui_ctx, path, false);
        }

        app
    }

    pub fn open_file_dialog(&mut self, ctx: &egui::Context) {
        let dialog = rfd::FileDialog::new()
            .set_title("Abrir archivo Markdown")
            .add_filter("Markdown", &["md", "markdown", "mdown", "mkd"])
            .add_filter("Texto", &["txt"])
            .add_filter("Todos los archivos", &["*"]);

        if let Some(path) = dialog.pick_file() {
            self.open_path(ctx, path, false);
        }
    }

    pub fn open_path(&mut self, ctx: &egui::Context, path: PathBuf, force_large: bool) {
        let meta = match fs::metadata(&path) {
            Ok(m) => m,
            Err(err) => {
                self.error_modal = Some(format!("No se pudo abrir el archivo:\n{err}"));
                return;
            }
        };

        if !meta.is_file() {
            self.error_modal = Some(format!("No es un archivo regular:\n{}", path.display()));
            return;
        }

        if meta.len() > MAX_FILE_BYTES && !force_large {
            self.pending_large_file = Some((path, meta.len()));
            return;
        }

        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(err) => {
                self.error_modal = Some(format!("No se pudo leer el archivo:\n{err}"));
                return;
            }
        };

        let content = match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(err) => err
                .into_bytes()
                .into_iter()
                .map(|b| b as char)
                .collect::<String>(),
        };

        let started = Instant::now();
        let blocks = parse_markdown(&content);
        let elapsed = started.elapsed();
        let table_count = blocks
            .iter()
            .filter(|b| matches!(b, Block::Table { .. }))
            .count();

        if self.debug {
            diagnostics::append_entry(&format!(
                "render {:.2} MB, {} bloques, {} tablas en {:.2} ms",
                content.len() as f64 / 1_000_000.0,
                blocks.len(),
                table_count,
                elapsed.as_secs_f64() * 1000.0
            ));
        }

        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());

        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "{file_name} — {APP_NAME}"
        )));

        self.status_text = format!(
            "{}  ({} bloques, {:.1} ms)",
            path.display(),
            blocks.len(),
            elapsed.as_secs_f64() * 1000.0
        );
        self.current_file = Some(path);
        self.blocks = blocks;
        self.search_matches.clear();
        self.search_index = None;
        self.search_truncated = false;
        if !self.search_query.trim().is_empty() {
            self.recompute_search();
        }
    }

    pub fn reload_file(&mut self, ctx: &egui::Context) {
        if let Some(path) = self.current_file.clone() {
            self.open_path(ctx, path, true);
        }
    }

    pub fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.dark_mode = !self.dark_mode;
        apply_egui_theme(ctx, self.dark_mode);
    }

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

    fn update_search_status(&mut self) {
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

    pub fn open_link(&mut self, ctx: &egui::Context, target: &str) {
        if target.starts_with("http://")
            || target.starts_with("https://")
            || target.starts_with("mailto:")
        {
            if let Err(err) = open::that(target) {
                self.status_text = format!("No se pudo abrir el navegador: {err}");
            }
            return;
        }

        if let Some(current) = &self.current_file {
            if let Some(parent) = current.parent() {
                let candidate = parent.join(target);
                if candidate.exists() {
                    let ext = candidate
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    if matches!(ext.as_str(), "md" | "markdown" | "mdown" | "mkd" | "txt") {
                        self.open_path(ctx, candidate, false);
                        return;
                    }
                    let _ = open::that(&candidate);
                    return;
                }
                self.error_modal =
                    Some(format!("No se encontró el enlace:\n{}", candidate.display()));
                return;
            }
        }

        let _ = open::that(target);
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let mut do_open = false;
        let mut do_quit = false;
        let mut do_search = false;
        let mut do_theme = false;
        let mut do_reload = false;
        let mut do_escape = false;
        let mut zoom_delta: Option<f32> = None;
        let mut zoom_reset = false;

        ctx.input_mut(|input| {
            if input.consume_key(Modifiers::CTRL, Key::O) {
                do_open = true;
            }
            if input.consume_key(Modifiers::CTRL, Key::Q) {
                do_quit = true;
            }
            if input.consume_key(Modifiers::CTRL, Key::F) {
                do_search = true;
            }
            if input.consume_key(Modifiers::CTRL, Key::D) {
                do_theme = true;
            }
            if input.consume_key(Modifiers::NONE, Key::F5) {
                do_reload = true;
            }
            if input.consume_key(Modifiers::NONE, Key::Escape) {
                do_escape = true;
            }
            if input.consume_key(Modifiers::CTRL, Key::Plus)
                || input.consume_key(Modifiers::CTRL, Key::Equals)
            {
                zoom_delta = Some(0.1);
            }
            if input.consume_key(Modifiers::CTRL, Key::Minus) {
                zoom_delta = Some(-0.1);
            }
            if input.consume_key(Modifiers::CTRL, Key::Num0) {
                zoom_reset = true;
            }
        });

        if do_open {
            self.open_file_dialog(ctx);
        }
        if do_quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if do_search {
            self.show_search();
        }
        if do_theme {
            self.toggle_theme(ctx);
        }
        if do_reload {
            self.reload_file(ctx);
        }
        if do_escape && self.search_visible {
            self.hide_search();
        }
        if let Some(d) = zoom_delta {
            self.zoom = (self.zoom + d).clamp(0.7, 2.0);
        }
        if zoom_reset {
            self.zoom = 1.0;
        }
    }

    fn render_menubar(&mut self, ctx: &egui::Context, ui: &mut Ui) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("Archivo", |ui| {
                if ui.button("Abrir…  (Ctrl+O)").clicked() {
                    ui.close_menu();
                    self.open_file_dialog(ctx);
                }
                if ui.button("Recargar  (F5)").clicked() {
                    ui.close_menu();
                    self.reload_file(ctx);
                }
                ui.separator();
                if ui.button("Salir  (Ctrl+Q)").clicked() {
                    ui.close_menu();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            ui.menu_button("Ver", |ui| {
                if ui.button("Buscar  (Ctrl+F)").clicked() {
                    ui.close_menu();
                    self.show_search();
                }
                if ui.button("Cambiar tema  (Ctrl+D)").clicked() {
                    ui.close_menu();
                    self.toggle_theme(ctx);
                }
                ui.separator();
                if ui.button("Aumentar zoom  (Ctrl++)").clicked() {
                    self.zoom = (self.zoom + 0.1).clamp(0.7, 2.0);
                    ui.close_menu();
                }
                if ui.button("Reducir zoom  (Ctrl+-)").clicked() {
                    self.zoom = (self.zoom - 0.1).clamp(0.7, 2.0);
                    ui.close_menu();
                }
                if ui.button("Restablecer zoom  (Ctrl+0)").clicked() {
                    self.zoom = 1.0;
                    ui.close_menu();
                }
            });

            ui.menu_button("Ayuda", |ui| {
                if ui.button("Acerca de").clicked() {
                    ui.close_menu();
                    self.show_about_modal = true;
                }
                if ui.button("Diagnóstico").clicked() {
                    ui.close_menu();
                    self.diagnostics_text =
                        diagnostics::system_report(env!("CARGO_PKG_VERSION"));
                    let _ = diagnostics::append_entry("diagnóstico solicitado por el usuario");
                    self.show_diagnostics_modal = true;
                }
            });
        });
    }

    fn render_toolbar(&mut self, ctx: &egui::Context, ui: &mut Ui, palette: &ThemePalette) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if let Some(tex) = &self.toolbar_icon {
                ui.add(egui::Image::new((tex.id(), Vec2::splat(22.0))));
            }
            if ui.button("📂 Abrir").clicked() {
                self.open_file_dialog(ctx);
            }
            if ui
                .add_enabled(self.current_file.is_some(), egui::Button::new("🔄 Recargar"))
                .clicked()
            {
                self.reload_file(ctx);
            }
            let theme_label = if self.dark_mode {
                "☀ Claro"
            } else {
                "🌙 Oscuro"
            };
            if ui.button(theme_label).clicked() {
                self.toggle_theme(ctx);
            }
            if ui.button("🔍 Buscar").clicked() {
                if self.search_visible {
                    self.hide_search();
                } else {
                    self.show_search();
                }
            }

            ui.add_space(8.0);
            let file_label = self
                .current_file
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "Ningún archivo abierto".to_string());
            ui.label(RichText::new(file_label).color(palette.muted_fg).strong());
        });
    }

    fn render_search_bar(&mut self, ui: &mut Ui) {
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

    fn render_document(&mut self, ctx: &egui::Context, ui: &mut Ui, palette: &ThemePalette) {
        if self.blocks.is_empty() && self.current_file.is_none() {
            ui.centered_and_justified(|ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(120.0);
                    ui.label(
                        RichText::new("LightMD Viewer")
                            .size(24.0 * self.zoom)
                            .strong()
                            .color(palette.fg),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Pulsa Ctrl+O o el botón «Abrir» para visualizar un archivo Markdown.")
                            .size(14.0 * self.zoom)
                            .color(palette.muted_fg),
                    );
                });
            });
            return;
        }

        let active_match = self
            .search_index
            .and_then(|idx| self.search_matches.get(idx).copied());
        let active_query = if self.search_visible {
            self.search_query.trim().to_string()
        } else {
            String::new()
        };

        let mut clicked_link: Option<String> = None;
        let mut copied_code = false;
        let blocks = self.blocks.clone();
        let zoom = self.zoom;
        let scroll_to_match = self.scroll_to_match;

        ScrollArea::vertical()
            .id_salt("main_document_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(Margin::symmetric(24, 18))
                    .show(ui, |ui| {
                        let mut last_was_blank = true;

                        for (block_idx, block) in blocks.iter().enumerate() {
                            let is_active_block = active_match
                                .is_some_and(|m| m.block_index == block_idx);

                            match block {
                                Block::Blank => {
                                    if !last_was_blank {
                                        ui.add_space(6.0 * zoom);
                                        last_was_blank = true;
                                    }
                                    continue;
                                }
                                Block::HorizontalRule => {
                                    ui.add_space(8.0 * zoom);
                                    let avail_w = ui.available_width();
                                    let (rect, _) = ui.allocate_exact_size(
                                        Vec2::new(avail_w, 2.0),
                                        Sense::hover(),
                                    );
                                    ui.painter().line_segment(
                                        [rect.left_center(), rect.right_center()],
                                        Stroke::new(1.2, palette.table_border),
                                    );
                                    ui.add_space(8.0 * zoom);
                                }
                                Block::Heading { level, inline } => {
                                    let (size, top_space, bottom_space) = match level {
                                        1 => (25.0 * zoom, 14.0 * zoom, 8.0 * zoom),
                                        2 => (20.5 * zoom, 12.0 * zoom, 6.0 * zoom),
                                        3 => (17.0 * zoom, 10.0 * zoom, 4.0 * zoom),
                                        4 => (15.0 * zoom, 8.0 * zoom, 3.0 * zoom),
                                        _ => (14.0 * zoom, 6.0 * zoom, 2.0 * zoom),
                                    };
                                    if !last_was_blank {
                                        ui.add_space(top_space);
                                    }
                                    let resp = render_inline_content(
                                        ui,
                                        inline,
                                        size,
                                        true,
                                        palette,
                                        &active_query,
                                        is_active_block,
                                        &mut clicked_link,
                                    );
                                    if is_active_block && scroll_to_match {
                                        resp.scroll_to_me(Some(Align::Center));
                                    }
                                    if *level <= 2 {
                                        let avail_w = ui.available_width();
                                        let (rect, _) = ui.allocate_exact_size(
                                            Vec2::new(avail_w, 3.0),
                                            Sense::hover(),
                                        );
                                        ui.painter().line_segment(
                                            [rect.left_center(), rect.right_center()],
                                            Stroke::new(1.0, palette.table_border),
                                        );
                                    }
                                    ui.add_space(bottom_space);
                                }
                                Block::Paragraph { inline } => {
                                    let resp = render_inline_content(
                                        ui,
                                        inline,
                                        14.5 * zoom,
                                        false,
                                        palette,
                                        &active_query,
                                        is_active_block,
                                        &mut clicked_link,
                                    );
                                    if is_active_block && scroll_to_match {
                                        resp.scroll_to_me(Some(Align::Center));
                                    }
                                    ui.add_space(3.0 * zoom);
                                }
                                Block::Quote { inline } => {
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
                                            render_inline_content(
                                                ui,
                                                inline,
                                                14.0 * zoom,
                                                false,
                                                palette,
                                                &active_query,
                                                is_active_block,
                                                &mut clicked_link,
                                            );
                                        });
                                    let r = frame_resp.response.rect;
                                    ui.painter().rect_filled(
                                        Rect::from_min_max(
                                            r.min,
                                            Pos2::new(r.min.x + 4.0, r.max.y),
                                        ),
                                        CornerRadius::same(2),
                                        palette.quote_bar,
                                    );
                                    if is_active_block && scroll_to_match {
                                        frame_resp.response.scroll_to_me(Some(Align::Center));
                                    }
                                    ui.add_space(4.0 * zoom);
                                }
                                Block::Task { checked, inline } => {
                                    let resp = ui.horizontal_top(|ui| {
                                        ui.add_space(8.0);
                                        let icon = if *checked { "☑" } else { "☐" };
                                        let color = if *checked {
                                            palette.link_fg
                                        } else {
                                            palette.muted_fg
                                        };
                                        ui.label(
                                            RichText::new(icon)
                                                .size(15.0 * zoom)
                                                .color(color),
                                        );
                                        render_inline_content(
                                            ui,
                                            inline,
                                            14.5 * zoom,
                                            false,
                                            palette,
                                            &active_query,
                                            is_active_block,
                                            &mut clicked_link,
                                        );
                                    });
                                    if is_active_block && scroll_to_match {
                                        resp.response.scroll_to_me(Some(Align::Center));
                                    }
                                    ui.add_space(2.0 * zoom);
                                }
                                Block::Unordered { level, inline } => {
                                    let bullet = match level % 3 {
                                        0 => "•",
                                        1 => "◦",
                                        _ => "▪",
                                    };
                                    let resp = ui.horizontal_top(|ui| {
                                        ui.add_space((8.0 + (*level as f32) * 18.0) * zoom);
                                        ui.label(
                                            RichText::new(bullet)
                                                .size(14.5 * zoom)
                                                .color(palette.link_fg)
                                                .strong(),
                                        );
                                        render_inline_content(
                                            ui,
                                            inline,
                                            14.5 * zoom,
                                            false,
                                            palette,
                                            &active_query,
                                            is_active_block,
                                            &mut clicked_link,
                                        );
                                    });
                                    if is_active_block && scroll_to_match {
                                        resp.response.scroll_to_me(Some(Align::Center));
                                    }
                                    ui.add_space(2.0 * zoom);
                                }
                                Block::Ordered {
                                    level,
                                    index,
                                    inline,
                                } => {
                                    let resp = ui.horizontal_top(|ui| {
                                        ui.add_space((8.0 + (*level as f32) * 18.0) * zoom);
                                        ui.label(
                                            RichText::new(format!("{index}."))
                                                .size(14.5 * zoom)
                                                .color(palette.muted_fg)
                                                .strong(),
                                        );
                                        render_inline_content(
                                            ui,
                                            inline,
                                            14.5 * zoom,
                                            false,
                                            palette,
                                            &active_query,
                                            is_active_block,
                                            &mut clicked_link,
                                        );
                                    });
                                    if is_active_block && scroll_to_match {
                                        resp.response.scroll_to_me(Some(Align::Center));
                                    }
                                    ui.add_space(2.0 * zoom);
                                }
                                Block::CodeBlock { language, lines } => {
                                    ui.add_space(4.0 * zoom);
                                    let resp = render_code_block(
                                        ui,
                                        block_idx,
                                        language,
                                        lines,
                                        zoom,
                                        palette,
                                        &mut copied_code,
                                    );
                                    if is_active_block && scroll_to_match {
                                        resp.scroll_to_me(Some(Align::Center));
                                    }
                                    ui.add_space(6.0 * zoom);
                                }
                                Block::Table {
                                    headers,
                                    alignments,
                                    rows,
                                } => {
                                    ui.add_space(6.0 * zoom);
                                    let resp = render_table_block(
                                        ui,
                                        block_idx,
                                        headers,
                                        alignments,
                                        rows,
                                        zoom,
                                        palette,
                                        &active_query,
                                        is_active_block,
                                        &mut clicked_link,
                                    );
                                    if is_active_block && scroll_to_match {
                                        resp.scroll_to_me(Some(Align::Center));
                                    }
                                    ui.add_space(8.0 * zoom);
                                }
                            }
                            last_was_blank = false;
                        }
                    });
            });

        if self.scroll_to_match {
            self.scroll_to_match = false;
        }
        if copied_code {
            self.status_text = "Código copiado al portapapeles".to_string();
        }
        if let Some(target) = clicked_link {
            self.open_link(ctx, &target);
        }
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        if self.show_about_modal {
            egui::Window::new("Acerca de LightMD Viewer")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("{APP_NAME} v{}", env!("CARGO_PKG_VERSION")))
                            .size(16.0)
                            .strong(),
                    );
                    ui.add_space(6.0);
                    ui.label("Visor Markdown ultraligero y nativo para Linux y Windows.");
                    ui.label("Construido en Rust con egui / eframe (0 sub-ventanas X11).");
                    ui.add_space(6.0);
                    ui.label("Licencia: MIT");
                    ui.add_space(10.0);
                    if ui.button("Cerrar").clicked() {
                        self.show_about_modal = false;
                    }
                });
        }

        if self.show_diagnostics_modal {
            egui::Window::new(format!("Diagnóstico de {APP_NAME}"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.monospace(&self.diagnostics_text);
                    ui.add_space(10.0);
                    if ui.button("Cerrar").clicked() {
                        self.show_diagnostics_modal = false;
                    }
                });
        }

        if let Some(err_msg) = self.error_modal.clone() {
            egui::Window::new(APP_NAME)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(&err_msg);
                    ui.add_space(10.0);
                    if ui.button("Aceptar").clicked() {
                        self.error_modal = None;
                    }
                });
        }

        if let Some((path, size_bytes)) = self.pending_large_file.clone() {
            egui::Window::new(APP_NAME)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "El archivo ocupa {:.1} MB.\n\nLos documentos muy grandes pueden tardar en mostrarse.\n¿Abrirlo igualmente?",
                        size_bytes as f64 / 1_000_000.0
                    ));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Abrir igualmente").clicked() {
                            self.pending_large_file = None;
                            self.open_path(ctx, path.clone(), true);
                        }
                        if ui.button("Cancelar").clicked() {
                            self.pending_large_file = None;
                            self.status_text = "Apertura cancelada".to_string();
                        }
                    });
                });
        }
    }
}

fn render_code_block(
    ui: &mut Ui,
    block_idx: usize,
    language: &str,
    lines: &[String],
    zoom: f32,
    palette: &ThemePalette,
    copied_code: &mut bool,
) -> egui::Response {
    let code_text = lines.join("\n");
    let frame = egui::Frame::NONE
        .fill(palette.code_bg)
        .corner_radius(CornerRadius::same(6))
        .stroke(Stroke::new(1.0, palette.code_border));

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
                        .id_salt(("code_scroll", block_idx))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&code_text)
                                        .monospace()
                                        .size(13.0 * zoom)
                                        .color(palette.fg),
                                )
                                .extend(),
                            );
                        });
                });
        })
        .response
}

#[allow(clippy::too_many_arguments)]
fn render_table_block(
    ui: &mut Ui,
    block_idx: usize,
    headers: &[Vec<InlineNode>],
    alignments: &[ColumnAlign],
    rows: &[Vec<Vec<InlineNode>>],
    zoom: f32,
    palette: &ThemePalette,
    active_query: &str,
    is_active_block: bool,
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
    for col_idx in 0..col_count {
        let mut max_chars = inline_visible_text(&headers[col_idx]).chars().count();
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
        .id_salt(("table_scroll", block_idx))
        .show(ui, |ui| {
            let outer_frame = egui::Frame::NONE
                .corner_radius(CornerRadius::same(6))
                .stroke(Stroke::new(1.0, palette.table_border))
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
                        is_active_block,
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
                            is_active_block,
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
fn render_table_row_cells(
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
    is_active_block: bool,
    clicked_link: &mut Option<String>,
) {
    let bg_shape_idx = ui.painter().add(Shape::Noop);
    let row_top_left = ui.cursor().min;

    let row_resp = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;

        for (col_idx, &col_w) in col_widths.iter().enumerate() {
            let align = match alignments.get(col_idx).copied().unwrap_or(ColumnAlign::Left) {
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
                                        is_active_block,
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

    let row_height = row_resp.response.rect.height().max(font_size + cell_pad_y * 2.0);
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
            Stroke::new(1.0, palette.table_border),
        );
    }

    // Pintar línea divisoria inferior (más marcada en la cabecera)
    if draw_bottom_border {
        let stroke_w = if is_header { 1.5 } else { 1.0 };
        ui.painter().line_segment(
            [
                Pos2::new(row_rect.min.x, row_rect.max.y),
                Pos2::new(row_rect.max.x, row_rect.max.y),
            ],
            Stroke::new(stroke_w, palette.table_border),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_inline_content(
    ui: &mut Ui,
    nodes: &[InlineNode],
    font_size: f32,
    force_bold: bool,
    palette: &ThemePalette,
    active_query: &str,
    is_active_block: bool,
    clicked_link: &mut Option<String>,
) -> egui::Response {
    let has_links = nodes
        .iter()
        .any(|n| matches!(n, InlineNode::Link { .. } | InlineNode::Image { .. }));

    if !has_links {
        let job = build_layout_job(
            nodes,
            font_size,
            force_bold,
            palette,
            active_query,
            is_active_block,
        );
        return ui.add(egui::Label::new(job).wrap());
    }

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for node in nodes {
            match node {
                InlineNode::Link { label, target } => {
                    let link_text = RichText::new(label)
                        .size(font_size)
                        .color(palette.link_fg)
                        .underline();
                    let link_text = if force_bold {
                        link_text.strong()
                    } else {
                        link_text
                    };
                    let resp = ui
                        .add(egui::Label::new(link_text).sense(Sense::click()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(target);
                    if resp.clicked() {
                        *clicked_link = Some(target.clone());
                    }
                }
                InlineNode::Image { alt, target } => {
                    let display = if alt.is_empty() {
                        "[img]".to_string()
                    } else {
                        format!("🖼 [{alt}]")
                    };
                    let img_text = RichText::new(display)
                        .size(font_size)
                        .color(palette.link_fg)
                        .underline();
                    let resp = ui
                        .add(egui::Label::new(img_text).sense(Sense::click()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(target);
                    if resp.clicked() {
                        *clicked_link = Some(target.clone());
                    }
                }
                other => {
                    let single = std::slice::from_ref(other);
                    let job = build_layout_job(
                        single,
                        font_size,
                        force_bold,
                        palette,
                        active_query,
                        is_active_block,
                    );
                    ui.add(egui::Label::new(job).wrap());
                }
            }
        }
    })
    .response
}

fn build_layout_job(
    nodes: &[InlineNode],
    font_size: f32,
    force_bold: bool,
    palette: &ThemePalette,
    active_query: &str,
    is_active_block: bool,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let query_lower = active_query.trim().to_lowercase();

    for node in nodes {
        let mut format = TextFormat {
            font_id: FontId::new(font_size, FontFamily::Proportional),
            color: palette.fg,
            ..Default::default()
        };

        let text = match node {
            InlineNode::Text(s) => {
                if force_bold {
                    format.color = palette.fg;
                }
                s.as_str()
            }
            InlineNode::Bold(s) => {
                format.color = palette.fg;
                s.as_str()
            }
            InlineNode::Italic(s) => {
                format.italics = true;
                s.as_str()
            }
            InlineNode::Strikethrough(s) => {
                format.strikethrough = Stroke::new(1.2, palette.muted_fg);
                format.color = palette.muted_fg;
                s.as_str()
            }
            InlineNode::Code(s) => {
                format.font_id = FontId::new((font_size - 1.0).max(10.0), FontFamily::Monospace);
                format.color = palette.inline_code_fg;
                format.background = palette.inline_code_bg;
                s.as_str()
            }
            InlineNode::Link { label, .. } => {
                format.color = palette.link_fg;
                format.underline = Stroke::new(1.0, palette.link_fg);
                label.as_str()
            }
            InlineNode::Image { alt, .. } => {
                format.color = palette.link_fg;
                format.underline = Stroke::new(1.0, palette.link_fg);
                alt.as_str()
            }
        };

        let is_bold = force_bold || matches!(node, InlineNode::Bold(_));
        append_text_with_search(
            &mut job,
            text,
            &format,
            is_bold,
            &query_lower,
            is_active_block,
            palette,
        );
    }

    job
}

fn append_text_with_search(
    job: &mut LayoutJob,
    text: &str,
    base_format: &TextFormat,
    is_bold: bool,
    query_lower: &str,
    is_active_block: bool,
    palette: &ThemePalette,
) {
    let apply_bold = |fmt: &mut TextFormat| {
        if is_bold {
            // En egui sin fuente bold separada, un ligero incremento de tamaño y trazo destaca la negrita
            fmt.font_id.size *= 1.03;
        }
    };

    if query_lower.is_empty() {
        let mut fmt = base_format.clone();
        apply_bold(&mut fmt);
        job.append(text, 0.0, fmt);
        return;
    }

    let lower = text.to_lowercase();
    let mut last = 0usize;
    while let Some(rel) = lower[last..].find(query_lower) {
        let start = last + rel;
        let end = (start + query_lower.len()).min(text.len());
        if start > last {
            if let Some(before) = text.get(last..start) {
                let mut fmt = base_format.clone();
                apply_bold(&mut fmt);
                job.append(before, 0.0, fmt);
            }
        }
        if let Some(matched) = text.get(start..end) {
            let mut match_fmt = base_format.clone();
            apply_bold(&mut match_fmt);
            match_fmt.background = if is_active_block {
                palette.search_current_bg
            } else {
                palette.search_bg
            };
            match_fmt.color = palette.search_fg;
            job.append(matched, 0.0, match_fmt);
        }
        last = end;
    }

    if last < text.len() {
        if let Some(tail) = text.get(last..) {
            let mut fmt = base_format.clone();
            apply_bold(&mut fmt);
            job.append(tail, 0.0, fmt);
        }
    }
}

impl eframe::App for MarkdownViewerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_shortcuts(ctx);
        let palette = if self.dark_mode {
            ThemePalette::dark()
        } else {
            ThemePalette::light()
        };

        egui::TopBottomPanel::top("menubar_panel").show(ctx, |ui| {
            self.render_menubar(ctx, ui);
        });

        egui::TopBottomPanel::top("toolbar_panel")
            .frame(
                egui::Frame::NONE
                    .fill(palette.surface_bg)
                    .inner_margin(Margin::symmetric(10, 6))
                    .stroke(Stroke::new(1.0, palette.table_border)),
            )
            .show(ctx, |ui| {
                self.render_toolbar(ctx, ui, &palette);
                if self.search_visible {
                    ui.add_space(4.0);
                    self.render_search_bar(ui);
                }
            });

        egui::TopBottomPanel::bottom("statusbar_panel")
            .frame(
                egui::Frame::NONE
                    .fill(palette.surface_bg)
                    .inner_margin(Margin::symmetric(10, 4))
                    .stroke(Stroke::new(1.0, palette.table_border)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&self.status_text)
                            .size(12.0)
                            .color(palette.muted_fg),
                    );
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("Zoom: {:.0}%", self.zoom * 100.0))
                                .size(12.0)
                                .color(palette.muted_fg),
                        );
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(palette.bg))
            .show(ctx, |ui| {
                // Ocultar el borde de foco innecesario en botones de selección
                let _ = StrokeKind::Inside;
                self.render_document(ctx, ui, &palette);
            });

        self.render_modals(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_embedded_icon_loads_valid_rgba() {
        let icon = load_app_icon().expect("El icono PNG embebido debe decodificarse");
        assert!(icon.width > 0 && icon.height > 0);
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    }

    #[test]
    fn test_viewer_limits_are_sane() {
        assert!(MAX_COL_PX >= MIN_COL_PX);
        assert_eq!(MAX_TABLE_ROWS, 500);
        assert!(MAX_FILE_BYTES > 1_000_000);
        assert_eq!(MAX_SEARCH_MATCHES, 2000);
    }
}
