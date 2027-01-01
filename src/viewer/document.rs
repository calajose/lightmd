//! Carga, recarga, enlaces y maquetación de bloques del documento — feature `011` / US5.

use super::inline_render::render_block;
use super::*;
use std::path::Path;
use std::sync::mpsc;

/// US2 / FR-007 (data-model.md `ASYNC_LOAD_BYTES`): por encima de 1 MB la
/// lectura, decodificación y parseo se hacen en un hilo aparte.
const ASYNC_LOAD_BYTES: u64 = 1_048_576;

/// US2 / FR-007 (`data-model.md` `LoadError`): error de carga en segundo plano.
#[derive(Debug)]
pub(super) enum LoadError {
    Io(std::io::Error),
    TooLarge(u64),
}

/// US2 / FR-007 (`data-model.md` `LoadJob`): estado de la carga en segundo
/// plano — `path`, `receiver` y `started_at`.
pub(super) struct LoadJob {
    pub path: PathBuf,
    pub receiver: mpsc::Receiver<Result<LoadedDoc, LoadError>>,
    pub started_at: Instant,
}

/// Documento ya leído, decodificado y parseado (compartido por la carga
/// síncrona y la de segundo plano).
pub(super) struct LoadedDoc {
    pub content: String,
    pub blocks: Vec<Block>,
    pub parse_ms: f64,
}

/// US2 / FR-006 (`data-model.md` `BlockLayoutCache.key`): clave de invalidación
/// de la caché de alturas. `theme` captura el modo (claro/oscuro) vigente.
#[derive(PartialEq, Clone, Debug)]
pub(super) struct LayoutKey {
    pub zoom: f32,
    pub theme: bool,
    pub width: f32,
    pub query: Option<String>,
    pub doc_generation: u64,
}

/// US2 / FR-006 (`data-model.md` `BlockLayoutCache`): alturas cacheadas por
/// bloque. Se invalida al cambiar la clave; una pasada completa tras la
/// invalidación mide todos los bloques una sola vez.
#[derive(Default)]
pub(super) struct BlockLayoutCache {
    pub heights: Vec<Option<f32>>,
    pub key: Option<LayoutKey>,
}

impl BlockLayoutCache {
    /// Prepara la caché para el fotograma. Devuelve `true` si se invalidó.
    pub(super) fn begin_frame(&mut self, key: LayoutKey, block_count: usize) -> bool {
        let invalidated = self.key.as_ref() != Some(&key);
        if invalidated {
            self.heights.clear();
            self.heights.resize(block_count, None);
            self.key = Some(key);
        } else if self.heights.len() != block_count {
            self.heights.resize(block_count, None);
        }
        invalidated
    }

    /// ¿Queda algún bloque sin medir? (fuerza la pasada completa)
    pub(super) fn needs_full_pass(&self) -> bool {
        self.heights.iter().any(Option::is_none)
    }

    /// Media de las alturas ya medidas (estimación para bloques sin medir).
    pub(super) fn average_height(&self) -> f32 {
        let mut sum = 0.0;
        let mut n = 0usize;
        for h in self.heights.iter().flatten() {
            sum += *h;
            n += 1;
        }
        if n == 0 {
            0.0
        } else {
            sum / n as f32
        }
    }
}

impl MarkdownViewerApp {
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

    /// Abre `path`: validación de tamaño (modal > 8 MB) y carga síncrona o en
    /// segundo plano (> 1 MB, FR-007) según el tamaño del fichero.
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

        // US2 / FR-007: por encima de 1 MB la carga se hace en un hilo aparte;
        // la interfaz muestra «Cargando…» y sigue respondiendo (Esc cancela).
        if meta.len() > ASYNC_LOAD_BYTES {
            if self.load_job.is_some() {
                // Edge case: una carga nueva espera a que termine la activa.
                self.status_text = "Ya hay una carga en curso; espera a que termine".to_string();
                return;
            }
            let (sender, receiver) = mpsc::channel();
            let worker_path = path.clone();
            std::thread::spawn(move || {
                let result = Self::load_sync(&worker_path, true);
                let _ = sender.send(result);
            });
            self.status_text = format!("Cargando… {}", path.display());
            self.load_job = Some(LoadJob {
                path,
                receiver,
                started_at: Instant::now(),
            });
            ctx.request_repaint();
            return;
        }

        match Self::load_sync(&path, false) {
            Ok(doc) => self.apply_loaded_doc(ctx, path, doc),
            Err(LoadError::Io(err)) => {
                self.error_modal = Some(format!("No se pudo leer el archivo:\n{err}"));
            }
            Err(LoadError::TooLarge(len)) => {
                self.pending_large_file = Some((path, len));
            }
        }
    }

    /// Lectura, decodificación (A-04) y parseo de `path` (sin tocar la UI).
    /// Con `enforce_limit` (carga en segundo plano) se rechaza un fichero que
    /// haya crecido por encima de `MAX_FILE_BYTES` mientras se leía.
    fn load_sync(path: &Path, enforce_limit: bool) -> Result<LoadedDoc, LoadError> {
        let bytes = fs::read(path).map_err(LoadError::Io)?;
        if enforce_limit && bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(LoadError::TooLarge(bytes.len() as u64));
        }
        let content = decode_file_bytes(&bytes);
        let started = Instant::now();
        let blocks = parse_markdown(&content);
        Ok(LoadedDoc {
            content,
            blocks,
            parse_ms: started.elapsed().as_secs_f64() * 1000.0,
        })
    }

    /// Aplica un documento ya cargado al estado del visor (compartido por la
    /// carga síncrona y la de segundo plano).
    pub(super) fn apply_loaded_doc(&mut self, ctx: &egui::Context, path: PathBuf, doc: LoadedDoc) {
        let LoadedDoc {
            content,
            blocks,
            parse_ms,
        } = doc;

        // FR-002b / FR-013: la fuente CJK del sistema solo se carga si el
        // documento la necesita. La cobertura de glifos (FR-007) se calcula al
        // inicio del siguiente `update`, cuando egui ya tiene fuentes.
        if fonts::contains_cjk(&content) {
            fonts::load_cjk_fallback(ctx);
        }
        let unique: std::collections::HashSet<char> = content.chars().collect();
        let normalize = fonts::needs_zero_width_fix(&unique);
        self.pending_chars = Some((unique, normalize));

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
                parse_ms
            ));
        }

        let file_name = display_file_name(&path);

        ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title(
            &file_name,
            crate::VERSION,
        )));

        self.status_text = format!(
            "{}  ({} bloques, {:.1} ms)",
            path.display(),
            blocks.len(),
            parse_ms
        );
        self.current_file = Some(path);
        // A-03 / FR-003: anclas de los encabezados para los enlaces `#sección`.
        self.heading_anchors = build_heading_anchors(&blocks);
        let (footnote_refs, footnote_numbers, footnote_section) =
            collect_footnote_metadata(&blocks);
        self.footnote_ref_blocks = footnote_refs;
        self.footnote_numbers = footnote_numbers;
        self.footnote_section_block = footnote_section;
        self.blocks = blocks;
        // US2 / FR-006: documento nuevo → la caché de alturas se reconstruye.
        self.doc_generation = self.doc_generation.wrapping_add(1);
        self.highlight_cache.borrow_mut().clear();
        self.pending_scroll_to_block = None;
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

    pub fn open_link(&mut self, ctx: &egui::Context, target: &str) {
        // T058: enlaces internos de ida y vuelta de las notas al pie.
        if let Some(id) = target.strip_prefix("#fn:") {
            self.pending_scroll_to_block = if self.footnote_numbers.contains_key(id) {
                self.footnote_section_block
            } else {
                None
            };
            return;
        }
        if let Some(id) = target.strip_prefix("#fnref:") {
            self.pending_scroll_to_block = self.footnote_ref_blocks.get(id).copied();
            return;
        }
        // FR-003 / A-75: los clics de *wikilink* llegan con la sintaxis de
        // origen como centinela (`[[destino]]`), igual que `#fn:` en las notas.
        if let Some(inner) = target.strip_prefix("[[").and_then(|t| t.strip_suffix("]]")) {
            self.open_wikilink(ctx, inner);
            return;
        }

        // US1 (A-56/A-57/A-58): toda apertura de enlace pasa por
        // `links::classify_link` antes de cualquier `open::that` (SC-001).
        let base_dir = self
            .current_file
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_default();
        let action = crate::links::classify_link(target, &base_dir);
        self.apply_link_action(ctx, action);
    }

    /// Abre un *wikilink* de Obsidian con el flujo seguro de enlaces
    /// (FR-003 / A-75; contracts/parser-and-blocks.md §3.2). `inner` es el
    /// contenido entre `[[` y `]]`, sin alias. La resolución es local contra el
    /// directorio del documento actual (sin índice global de bóveda); un destino
    /// inexistente avisa en la barra de estado **sin modal** (asimetría
    /// deliberada aceptada por el negocio, Q2, 2027-01-01).
    pub fn open_wikilink(&mut self, ctx: &egui::Context, inner: &str) {
        let link_target = crate::links::wikilink_link_target(inner);
        if link_target.is_empty() {
            self.status_text = "Wikilink sin destino".to_string();
            return;
        }
        let base_dir = self
            .current_file
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_default();
        match crate::links::classify_link(&link_target, &base_dir) {
            // Asimetría deliberada (FR-003): sin modal, aviso en la barra de
            // estado. Los enlaces comunes conservan su modal `NotFound`.
            LinkAction::NotFound(path) => {
                self.status_text = format!("No existe la nota: {}", path.display());
            }
            other => self.apply_link_action(ctx, other),
        }
    }

    /// Aplica una acción ya clasificada por `classify_link` (compartida por
    /// enlaces comunes y *wikilinks*).
    fn apply_link_action(&mut self, ctx: &egui::Context, action: LinkAction) {
        match action {
            LinkAction::Internal(anchor) => {
                self.pending_scroll_to_block = self.anchor_block_index(&anchor);
            }
            LinkAction::OpenInViewer(path, anchor) => {
                self.open_path(ctx, path, false);
                // US1-AC6: el ancla se resuelve contra los encabezados del
                // documento destino (tras `open_path`), no del actual.
                self.pending_scroll_to_block = anchor.and_then(|f| self.anchor_block_index(&f));
            }
            LinkAction::OpenExternal(url) => {
                if let Err(err) = open::that(&url) {
                    self.status_text = format!("No se pudo abrir el navegador: {err}");
                }
            }
            LinkAction::OpenLocal(path) => {
                if let Err(err) = open::that(&path) {
                    self.status_text = format!("No se pudo abrir el archivo: {err}");
                }
            }
            LinkAction::ConfirmExecutable(path) => {
                // US1-AC1 / FR-003: modal con ruta canónica, «Cancelar» por defecto.
                self.confirm_link_modal = Some(path);
            }
            LinkAction::Blocked(scheme) => {
                // US1-AC4 / FR-004: no se abre nada; aviso en la barra de estado.
                self.status_text = format!("Esquema de enlace no permitido: {scheme}");
            }
            LinkAction::NotFound(path) => {
                self.error_modal = Some(format!("No se encontró el enlace:\n{}", path.display()));
            }
        }
    }

    /// Índice de bloque del encabezado cuyo slug coincide con `fragment`
    /// (A-03 / FR-003). Sin coincidencia devuelve `None`: no hay modal de error.
    pub(super) fn anchor_block_index(&self, fragment: &str) -> Option<usize> {
        let wanted = fragment.to_lowercase();
        self.heading_anchors
            .iter()
            .find(|(slug, _)| *slug == wanted)
            .map(|&(_, idx)| idx)
    }

    pub(super) fn render_document(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Ui,
        palette: &ThemePalette,
    ) {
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
                        RichText::new(
                            "Pulsa Ctrl+O o el botón «Abrir» para visualizar un archivo Markdown.",
                        )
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
        // A-15 / FR-015: el documento se itera por referencia; ya no se clona
        // un `Vec<Block>` completo en cada fotograma.
        let blocks = &self.blocks;
        let zoom = self.zoom;
        let scroll_to_match = self.scroll_to_match;
        // A-03 / FR-003: bloque pendiente de ancla; se consume en este frame.
        let scroll_to_block = self.pending_scroll_to_block;
        let highlight_cache = &self.highlight_cache;

        // Feature `010` / FR-007: offset pendiente de la navegación por teclado.
        let pending_offset = self.pending_scroll_offset.take();
        let mut scroll_area = ScrollArea::vertical()
            .id_salt("main_document_scroll")
            .auto_shrink([false, false]);
        if let Some(off) = pending_offset {
            // egui fija el offset cuando se pasa (scroll_area.rs::L543-L544).
            scroll_area = scroll_area.vertical_scroll_offset(off.max(0.0));
        }
        // US2 / FR-006: virtualización por bloque con caché de alturas. Se
        // maquetan solo los bloques visibles más un margen de una pantalla
        // arriba y abajo; el resto ocupa el espacio cacheado (data-model.md
        // `BlockLayoutCache`).
        let key = LayoutKey {
            zoom,
            theme: self.dark_mode,
            width: ui.available_width(),
            query: Some(active_query.clone()).filter(|q| !q.is_empty()),
            doc_generation: self.doc_generation,
        };
        self.layout_cache.begin_frame(key, blocks.len());
        // Mientras quede algún bloque sin medir se hace una pasada completa
        // (una sola vez por configuración) para que las alturas cacheadas
        // reproduzcan la maquetación real.
        let needs_full_pass = self.layout_cache.needs_full_pass();
        let avg_height = self.layout_cache.average_height();
        // Ventana visible a partir de las métricas del fotograma anterior
        // (`scroll_metrics`), con margen de una pantalla arriba y abajo.
        let (prev_offset, _content_h, view_h) = self.scroll_metrics;
        let vis_top = prev_offset - view_h.max(200.0);
        let vis_bottom = prev_offset + 2.0 * view_h.max(200.0);

        let scroll_output = scroll_area.show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(Margin::symmetric(24, 18))
                .show(ui, |ui| {
                    let mut last_was_blank = true;
                    // Acumulador de Y en coordenadas de contenido (para decidir
                    // visibilidad sin maquetar los bloques descartados).
                    let mut content_y = 0.0f32;

                    for (block_idx, block) in blocks.iter().enumerate() {
                        let is_active_block =
                            active_match.is_some_and(|m| m.block_index == block_idx);
                        // A-06: dentro de un mismo bloque sólo la ocurrencia
                        // concreta seleccionada debe pintarse como activa.
                        let active_occurrence = if is_active_block {
                            active_match.map(|m| m.match_in_block)
                        } else {
                            None
                        };
                        // Contador global de coincidencias dentro del bloque,
                        // compartido por todos los nodos y celdas que lo forman.
                        let mut match_counter = 0usize;

                        if let Block::Blank = block {
                            let h = if !last_was_blank {
                                ui.add_space(6.0 * zoom);
                                6.0 * zoom
                            } else {
                                0.0
                            };
                            // Altura determinista: se registra para que la
                            // caché quede completa tras la pasada inicial.
                            self.layout_cache.heights[block_idx] = Some(h);
                            content_y += h;
                            last_was_blank = true;
                            continue;
                        }

                        let cached = self.layout_cache.heights[block_idx];
                        let block_visible =
                            content_y >= vis_top && content_y <= vis_bottom + avg_height;
                        let must_layout = needs_full_pass
                            || block_visible
                            || scroll_to_block == Some(block_idx)
                            || (is_active_block && scroll_to_match);

                        if !must_layout {
                            // Descartado: se sustituye por su altura cacheada
                            // (estimada con la media si aún no se midió).
                            let h = cached.unwrap_or(avg_height);
                            if h > 0.0 {
                                ui.add_space(h);
                                content_y += h;
                            }
                            last_was_blank = false;
                            continue;
                        }

                        let y_before = ui.cursor().min.y;
                        let resp = render_block(
                            ui,
                            block,
                            block_idx,
                            self.doc_generation,
                            0,
                            zoom,
                            palette,
                            &active_query,
                            active_occurrence,
                            &mut match_counter,
                            &mut clicked_link,
                            &mut copied_code,
                            highlight_cache,
                        );
                        // El avance del cursor incluye el `item_spacing` final
                        // de egui; `add_space` no lo añade, así que cachear el
                        // avance total y reproducirlo con `add_space` da paridad
                        // exacta de altura entre bloques medidos y descartados.
                        let consumed = ui.cursor().min.y - y_before;
                        self.layout_cache.heights[block_idx] = Some(consumed);
                        content_y += consumed;
                        if (is_active_block && scroll_to_match)
                            || scroll_to_block == Some(block_idx)
                        {
                            if let Some(resp) = resp {
                                resp.scroll_to_me(Some(Align::Center));
                            }
                        }
                        last_was_blank = false;
                    }
                });
        });

        // Feature `010` / FR-007: métricas del área para la navegación por
        // teclado (`data-model.md`: `AccionNavegacion`).
        self.scroll_metrics = (
            scroll_output.state.offset.y,
            scroll_output.content_size.y,
            scroll_output.inner_rect.height(),
        );

        // US3-AC2: restaurar el scroll proporcional (o el final, estilo
        // `tail -f`) tras una recarga automática, cuando el documento de la
        // generación esperada ya está aplicado.
        if let Some((prev_offset, prev_content, keep_end, gen)) = self.pending_scroll_restore {
            if self.doc_generation == gen {
                self.pending_scroll_restore = None;
                let new_content = scroll_output.content_size.y;
                let view = scroll_output.inner_rect.height();
                let target = if keep_end {
                    (new_content - view).max(0.0)
                } else {
                    crate::watch::proportional_offset(prev_offset, prev_content, new_content)
                };
                self.pending_scroll_offset = Some(target);
            }
        }

        if self.scroll_to_match {
            self.scroll_to_match = false;
        }
        // A-03 / FR-003: la ancla ya se consumió en el frame anterior.
        if scroll_to_block.is_some() {
            self.pending_scroll_to_block = None;
        }
        if copied_code {
            self.status_text = "Código copiado al portapapeles".to_string();
        }
        if let Some(target) = clicked_link {
            self.open_link(ctx, &target);
        }
    }
}

/// Construye el índice `slug → índice de bloque` de los encabezados de un
/// documento ya parseado (A-03 / FR-003). Función libre para poder testearla
/// sin crear una ventana de `eframe`.
pub(super) fn build_heading_anchors(blocks: &[Block]) -> Vec<(String, usize)> {
    blocks
        .iter()
        .enumerate()
        .filter_map(|(idx, block)| match block {
            Block::Heading { inline, .. } => Some((slugify(&inline_visible_text(inline)), idx)),
            _ => None,
        })
        .collect()
}

/// FR-035/T058: primer bloque de nivel superior que referencia cada nota, su
/// número visible y el bloque de la sección final.
pub(super) fn collect_footnote_metadata(
    blocks: &[Block],
) -> (
    HashMap<String, usize>,
    HashMap<String, usize>,
    Option<usize>,
) {
    let mut refs: HashMap<String, usize> = HashMap::new();
    let mut numbers: HashMap<String, usize> = HashMap::new();
    let mut section: Option<usize> = None;

    for (idx, block) in blocks.iter().enumerate() {
        if let Block::FootnoteSection { notes } = block {
            section = Some(idx);
            for note in notes {
                numbers.insert(note.id.clone(), note.number);
            }
        }
        collect_footnote_refs_in_block(block, idx, &mut refs);
    }

    (refs, numbers, section)
}

pub(super) fn collect_footnote_refs_in_block(
    block: &Block,
    block_idx: usize,
    out: &mut HashMap<String, usize>,
) {
    match block {
        Block::Heading { inline, .. } | Block::Paragraph { inline } => {
            collect_footnote_refs_inline(inline, block_idx, out);
        }
        Block::Quote { blocks } => {
            for child in blocks {
                collect_footnote_refs_in_block(child, block_idx, out);
            }
        }
        Block::Callout { title, blocks, .. } => {
            if let Some(nodes) = title {
                collect_footnote_refs_inline(nodes, block_idx, out);
            }
            for child in blocks {
                collect_footnote_refs_in_block(child, block_idx, out);
            }
        }
        Block::List { items, .. } => {
            for item in items {
                for child in &item.blocks {
                    collect_footnote_refs_in_block(child, block_idx, out);
                }
            }
        }
        Block::Table { headers, rows, .. } => {
            for cell in headers {
                collect_footnote_refs_inline(cell, block_idx, out);
            }
            for row in rows {
                for cell in row {
                    collect_footnote_refs_inline(cell, block_idx, out);
                }
            }
        }
        Block::FootnoteSection { .. }
        | Block::Frontmatter { .. }
        | Block::CodeBlock { .. }
        | Block::Html(_)
        | Block::HorizontalRule
        | Block::Blank => {}
    }
}

pub(super) fn collect_footnote_refs_inline(
    nodes: &[InlineNode],
    block_idx: usize,
    out: &mut HashMap<String, usize>,
) {
    for node in nodes {
        match node {
            InlineNode::FootnoteRef { id, .. } => {
                out.entry(id.clone()).or_insert(block_idx);
            }
            InlineNode::Bold(children)
            | InlineNode::Italic(children)
            | InlineNode::Strikethrough(children) => {
                collect_footnote_refs_inline(children, block_idx, out);
            }
            InlineNode::Link { children, .. } => {
                collect_footnote_refs_inline(children, block_idx, out);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_heading_anchors_map_slugs_to_block_indices() {
        // A-03 / FR-003: cada encabezado aporta su slug GFM.
        let blocks = parse_markdown("# Instalación rápida\n\ntexto\n\n## Uso\n");
        let anchors = build_heading_anchors(&blocks);
        assert_eq!(anchors.len(), 2);
        assert_eq!(anchors[0], ("instalación-rápida".to_string(), 0));
        // Los separadores en blanco generan bloques propios, por eso el índice
        // del segundo encabezado no es consecutivo.
        assert_eq!(anchors[1].0, "uso");
        assert!(anchors[1].1 > anchors[0].1);
    }

    #[test]
    fn test_anchor_lookup_is_case_insensitive() {
        // A-03 / FR-003: `#Uso` y `#uso` resuelven al mismo encabezado.
        let blocks = parse_markdown("# Uso\n");
        let anchors = build_heading_anchors(&blocks);
        assert!(anchors.iter().any(|(slug, idx)| slug == "uso" && *idx == 0));
    }

    #[test]
    fn test_open_link_confirm_executable_y_esquema_bloqueado() {
        // US1 (SC-002/SC-001): `open_link` enruta por `classify_link` —
        // ejecutable → modal de confirmación; esquema no permitido → aviso
        // en la barra de estado sin abrir nada.
        let base = std::env::temp_dir().join("lightmd_viewer_link_test");
        std::fs::create_dir_all(&base).unwrap();
        let sh = base.join("script.sh");
        std::fs::write(&sh, "#!/bin/sh\n").unwrap();
        let mut app = test_app();
        app.current_file = Some(base.join("informe.md"));
        let ctx = egui::Context::default();

        app.open_link(&ctx, "script.sh");
        assert_eq!(app.confirm_link_modal.as_deref(), Some(sh.as_path()));

        app.confirm_link_modal = None;
        app.open_link(&ctx, "smb://servidor/recurso");
        assert_eq!(
            app.status_text,
            "Esquema de enlace no permitido: smb".to_string()
        );
        assert!(app.confirm_link_modal.is_none());
    }

    #[test]
    fn test_open_wikilink_navigation_and_not_found_without_modal() {
        // FR-003 / SC-003 / quickstart §4: bóveda temporal de wikilinks —
        // existente abre en el visor, inexistente avisa SIN modal y las anclas
        // no modales (A-03) siguen vigentes.
        let base = std::env::temp_dir().join("lightmd_wikilink_vault_test");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("sub")).unwrap();
        std::fs::write(base.join("indice.md"), "# Índice\n").unwrap();
        std::fs::write(base.join("destino.md"), "# Destino\n\n## Sección\n").unwrap();
        std::fs::write(base.join("sub").join("Nota.md"), "# Nota en subcarpeta\n").unwrap();
        let mut app = test_app();
        app.current_file = Some(base.join("indice.md"));
        let ctx = egui::Context::default();

        // 1. Destino existente → abre dentro del visor.
        app.open_wikilink(&ctx, "destino");
        assert_eq!(
            app.current_file.as_deref(),
            Some(base.join("destino.md").as_path())
        );

        // 2. Subcarpeta y ancla → visor con desplazamiento pendiente.
        app.current_file = Some(base.join("indice.md"));
        app.pending_scroll_to_block = None;
        app.open_wikilink(&ctx, "sub/Nota");
        assert_eq!(
            app.current_file.as_deref(),
            Some(base.join("sub").join("Nota.md").as_path())
        );
        app.current_file = Some(base.join("indice.md"));
        app.open_wikilink(&ctx, "destino#Sección");
        assert_eq!(
            app.current_file.as_deref(),
            Some(base.join("destino.md").as_path())
        );

        // 3. Destino inexistente → aviso en la barra de estado, sin modal.
        app.current_file = Some(base.join("indice.md"));
        app.status_text.clear();
        app.error_modal = None;
        app.open_wikilink(&ctx, "inexistente");
        assert!(
            app.status_text.starts_with("No existe la nota"),
            "status: {}",
            app.status_text
        );
        assert!(app.error_modal.is_none());

        // 4. Ancla interna inexistente → sin modal (A-03 preservado).
        app.open_wikilink(&ctx, "#Uso-inexistente");
        assert!(app.error_modal.is_none());

        // 5. El centinela `[[…]]` del render llega por `open_link`.
        app.current_file = Some(base.join("indice.md"));
        app.open_link(&ctx, "[[destino]]");
        assert_eq!(
            app.current_file.as_deref(),
            Some(base.join("destino.md").as_path())
        );

        // 6. Los enlaces comunes conservan su modal `NotFound`.
        app.current_file = Some(base.join("indice.md"));
        app.error_modal = None;
        app.open_link(&ctx, "no_existe.md");
        assert!(app.error_modal.is_some());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_layout_cache_invalidation_key() {
        // US2 / FR-006 (data-model.md `BlockLayoutCache.key`): la caché se
        // invalida con zoom, tema, ancho, consulta y generación de documento.
        let mut cache = BlockLayoutCache::default();
        let key = LayoutKey {
            zoom: 1.0,
            theme: true,
            width: 800.0,
            query: None,
            doc_generation: 1,
        };
        assert!(cache.begin_frame(key.clone(), 3), "primer uso: se invalida");
        assert!(cache.needs_full_pass());
        cache.heights.iter_mut().for_each(|h| *h = Some(10.0));
        assert!(!cache.needs_full_pass());
        assert!(
            !cache.begin_frame(key.clone(), 3),
            "misma clave: no invalida"
        );

        let mut zoomed = key.clone();
        zoomed.zoom = 1.2;
        assert!(cache.begin_frame(zoomed, 3), "zoom");
        cache.heights.iter_mut().for_each(|h| *h = Some(10.0));
        let mut themed = key.clone();
        themed.theme = false;
        assert!(cache.begin_frame(themed, 3), "tema");
        cache.heights.iter_mut().for_each(|h| *h = Some(10.0));
        let mut widened = key.clone();
        widened.width = 900.0;
        assert!(cache.begin_frame(widened, 3), "ancho");
        cache.heights.iter_mut().for_each(|h| *h = Some(10.0));
        let mut queried = key.clone();
        queried.query = Some("hola".to_string());
        assert!(cache.begin_frame(queried, 3), "consulta");
        cache.heights.iter_mut().for_each(|h| *h = Some(10.0));
        let mut regenerated = key;
        regenerated.doc_generation = 2;
        assert!(cache.begin_frame(regenerated, 3), "documento");
    }

    #[test]
    fn test_virtualization_preserves_content_height() {
        // US2-AC1/AC3: descartar bloques fuera de la vista y sustituirlos por
        // su altura cacheada NO cambia la altura total del contenido (los
        // destinos de navegación siguen midiendo igual que en v0.8.3).
        let md = (0..30)
            .map(|i| {
                format!(
                    "## Sección {i}\n\nContenido del párrafo número {i} con texto suficiente.\n"
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        let palette = ThemePalette::light();
        let ctx = egui::Context::default();
        // Como en `MarkdownViewerApp::new`: la familia bold se registra antes
        // de renderizar.
        register_bold_font(&ctx);

        let mut app = test_app();
        app.blocks = parse_markdown(&md);
        app.doc_generation = 1;
        let n = app.blocks.len();
        assert!(n > 30);

        // 1ª pasada: caché fría → pasada completa que mide todos los bloques.
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 400.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.render_document(ctx, ui, &palette);
            });
        });
        let (_off, full_height, _view) = app.scroll_metrics;
        assert!(full_height > 0.0);
        assert!(
            !app.layout_cache.needs_full_pass(),
            "la pasada completa mide todo"
        );

        // 2ª pasada: misma clave, pero con una ventana visible pequeña en la
        // parte superior → la mayoría de bloques se descartan y ocupan solo su
        // altura cacheada.
        app.scroll_metrics = (0.0, full_height, 100.0);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 200.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.render_document(ctx, ui, &palette);
            });
        });
        let (_off, virtual_height, _view) = app.scroll_metrics;
        assert!(
            (virtual_height - full_height).abs() < 1.5,
            "altura total distinta con virtualización: {virtual_height} vs {full_height}"
        );
    }

    #[test]
    fn test_highlight_cache_isolated_by_doc_generation_and_block_idx() {
        // FR-006 / A-70: la caché de resaltado usa `(doc_generation, block_idx)`
        // y se limpia al aplicar un nuevo documento.
        let ctx = egui::Context::default();
        register_bold_font(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("init");
            });
        });

        let mut app = test_app();
        let palette = ThemePalette::light();
        app.blocks = parse_markdown("```rust\nfn a() {}\n```\n\n```\n```\n\n```\n```\n");
        app.doc_generation = 1;

        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.render_document(ctx, ui, &palette);
            });
        });

        let keys: Vec<(u64, usize)> = app.highlight_cache.borrow().keys().copied().collect();
        assert_eq!(
            keys.len(),
            3,
            "cada bloque tiene su clave (gen, block_idx): {keys:?}"
        );
        assert!(keys.iter().all(|&(g, _)| g == 1));

        // Al aplicar un nuevo documento se limpia la caché y cambia la generación.
        app.apply_loaded_doc(
            &ctx,
            PathBuf::from("/tmp/otro.md"),
            LoadedDoc {
                content: "```rust\nlet y = 2;\n```\n".to_string(),
                blocks: parse_markdown("```rust\nlet y = 2;\n```\n"),
                parse_ms: 0.1,
            },
        );
        assert!(app.highlight_cache.borrow().is_empty());
        assert_eq!(app.doc_generation, 2);
    }
}
