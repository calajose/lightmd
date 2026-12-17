//! Interfaz gráfica nativa de LightMD Viewer construida con egui / eframe.

use crate::diagnostics;
use crate::fonts;
use crate::parser::{inline_visible_text, parse_markdown, slugify, Block, ColumnAlign, InlineNode};
use crate::registration::{
    self, PendingLinuxConfirm, RegisterPlanOutcome, RegistrationFeedback, RegistrationState,
    UnregisterPlanOutcome,
};
use crate::theme::{
    apply_egui_theme, detect_system_dark_mode, register_bold_font, ThemePalette, BOLD_FONT_FAMILY,
};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, CornerRadius, FontFamily, FontId, Key, Margin, Modifiers, Pos2, Rect, RichText,
    ScrollArea, Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui, Vec2,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

pub const APP_NAME: &str = "LightMD Viewer";
pub const DEFAULT_WIDTH: f32 = 980.0;
pub const DEFAULT_HEIGHT: f32 = 700.0;
pub const MAX_COL_PX: f32 = 420.0;
pub const MIN_COL_PX: f32 = 68.0;
/// Tope de filas de tabla visibles: declarado en el parser (A-08) para que el
/// índice de búsqueda y el renderizador compartan la misma constante.
pub use crate::parser::MAX_TABLE_ROWS;
pub const MAX_FILE_BYTES: u64 = 8_000_000;
pub const MAX_SEARCH_MATCHES: usize = 2000;
/// T065 / data-model.md §5: máximo de bloques con spans en caché.
pub const MAX_HIGHLIGHT_CACHE: usize = 256;

type HighlightCache = RefCell<HashMap<usize, Vec<crate::highlight::Span>>>;

/// Rango de zoom (A-15 / FR-015): fuente única de verdad para el `clamp`.
pub const ZOOM_MIN: f32 = 0.7;
pub const ZOOM_MAX: f32 = 2.0;
pub const ZOOM_DEFAULT: f32 = 1.0;

/// Nombre mostrable de un archivo (A-15 / FR-015): centraliza la extracción de
/// `file_name` usada en el título de la ventana y en la barra de herramientas.
pub fn display_file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string())
}

/// Título de la ventana con la versión de la aplicación (FR-014 / SC-006).
pub fn window_title(file_name: &str, version: &str) -> String {
    format!("{file_name} — {APP_NAME} {version}")
}

/// Caracteres del documento que no dibuja ninguna de las tres familias
/// (proporcional, monoespaciada y negrita) y que por tanto deben mostrarse con
/// el indicador de FR-007. Se calcula una sola vez por documento (FR-013) y
/// **después** del primer `Context::run`, porque egui no materializa las fuentes
/// hasta entonces.
fn collect_missing_chars(
    ctx: &egui::Context,
    unique: std::collections::HashSet<char>,
) -> std::collections::HashSet<char> {
    let proportional = FontId::proportional(14.0);
    let monospace = FontId::monospace(14.0);
    let bold = FontId::new(14.0, FontFamily::Name(BOLD_FONT_FAMILY.into()));
    let mut missing = std::collections::HashSet::new();
    for c in unique {
        if fonts::is_invisible(c) {
            continue;
        }
        let mut probe = [0u8; 4];
        let slice: &str = c.encode_utf8(&mut probe);
        let available = ctx.fonts(|f| {
            f.has_glyphs(&proportional, slice)
                || f.has_glyphs(&monospace, slice)
                || f.has_glyphs(&bold, slice)
        });
        if !available {
            missing.insert(c);
        }
    }
    missing
}

const APP_ICON_PNG: &[u8] = include_bytes!("../resources/lightmd.png");

/// A-15 / FR-015: el PNG embebido se decodifica **una sola vez** por proceso y
/// se reutiliza para el icono de la ventana y para la textura de la barra.
static APP_ICON_CACHE: std::sync::OnceLock<Option<AppIconData>> = std::sync::OnceLock::new();

struct AppIconData {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

fn app_icon_data() -> Option<&'static AppIconData> {
    APP_ICON_CACHE
        .get_or_init(|| {
            let img = image::load_from_memory(APP_ICON_PNG).ok()?.into_rgba8();
            Some(AppIconData {
                width: img.width(),
                height: img.height(),
                rgba: img.into_raw(),
            })
        })
        .as_ref()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchMatch {
    pub block_index: usize,
    pub match_in_block: usize,
}

/// FR-014: clasificación pura del arrastre antes de tocar la UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropDecision {
    IgnoredModalOpen,
    NoLocalPaths,
    OpenFile {
        primary: PathBuf,
        ignored_extras: Vec<PathBuf>,
    },
}

/// FR-013 / FR-014: abre sólo la primera ruta local; el resto se notifica.
pub fn classify_dropped_files(
    paths: &[Option<PathBuf>],
    has_open_modal: bool,
) -> DropDecision {
    if has_open_modal {
        return DropDecision::IgnoredModalOpen;
    }
    let mut locals = paths.iter().filter_map(|path| path.clone());
    let Some(primary) = locals.next() else {
        return DropDecision::NoLocalPaths;
    };
    DropDecision::OpenFile {
        primary,
        ignored_extras: locals.collect(),
    }
}

pub fn load_app_icon() -> Option<egui::IconData> {
    let data = app_icon_data()?;
    Some(egui::IconData {
        rgba: data.rgba.clone(),
        width: data.width,
        height: data.height,
    })
}

/// FR-008: bytes del PNG embebido para el icono que instala el registro.
pub fn app_icon_png_bytes() -> &'static [u8] {
    APP_ICON_PNG
}

// ---------------------------------------------------------------------------
// Navegación por teclado (feature `010`; `data-model.md`: `AccionNavegacion`)
// ---------------------------------------------------------------------------

/// Acción de navegación del documento asociada a una tecla (FR-007).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavAction {
    LineUp,
    LineDown,
    PageUp,
    PageDown,
    DocStart,
    DocEnd,
}

/// Offset objetivo de una acción de navegación, acotado al contenido (V10).
/// Una página deja una línea de continuidad (research.md R2).
pub fn nav_target(action: NavAction, offset: f32, content_h: f32, view_h: f32, zoom: f32) -> f32 {
    let line = 24.0 * zoom.max(0.1);
    let page = (view_h - line).max(line);
    let max_off = (content_h - view_h).max(0.0);
    let target = match action {
        NavAction::LineUp => offset - line,
        NavAction::LineDown => offset + line,
        NavAction::PageUp => offset - page,
        NavAction::PageDown => offset + page,
        NavAction::DocStart => 0.0,
        NavAction::DocEnd => max_off,
    };
    target.clamp(0.0, max_off)
}

/// Ventana de información que Escape debe cerrar, por precedencia (V14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalKind {
    About,
    Diagnostics,
}

/// Feature `010` / FR-007 (V9): la navegación por teclado solo está permitida
/// sin foco en campos de texto y sin ventanas modales abiertas.
pub fn nav_allowed_for(wants_keyboard_input: bool, modal_open: bool) -> bool {
    !wants_keyboard_input && !modal_open
}

/// Feature `010` / FR-010: prioridad de cierre con Escape — «Acerca de» antes
/// que «Diagnóstico»; el resto de modales no se cierran con Escape (V13).
pub fn topmost_info_modal(about: bool, diagnostics: bool) -> Option<ModalKind> {
    if about {
        Some(ModalKind::About)
    } else if diagnostics {
        Some(ModalKind::Diagnostics)
    } else {
        None
    }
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
    /// A-03 / FR-003: anclas `slug → índice de bloque` de los encabezados.
    pub heading_anchors: Vec<(String, usize)>,
    /// A-03 / FR-003: bloque al que desplazar el scroll en el siguiente frame.
    pub pending_scroll_to_block: Option<usize>,
    /// FR-035/T058: primer bloque (nivel superior) que referencia cada nota.
    pub footnote_ref_blocks: HashMap<String, usize>,
    /// FR-035/T058: número visible por identificador de nota.
    pub footnote_numbers: HashMap<String, usize>,
    /// T058: bloque de la sección final de notas, para el enlace `↩`.
    pub footnote_section_block: Option<usize>,
    /// FR-007: caché perezosa del estado de registro para el menú «Opciones».
    pub registration_state: Option<RegistrationState>,
    /// FR-008: confirmación pendiente en Linux antes de reemplazar otro visor.
    pub pending_register_confirm: Option<PendingLinuxConfirm>,
    /// FR-011: modal informativo (errores o instrucciones de Windows).
    pub registration_info_modal: Option<(String, String)>,
    /// T065: spans de resaltado por bloque (clave = dirección de `lines`).
    pub highlight_cache: HighlightCache,
    /// Caracteres únicos del documento y si hay que normalizar invisibles,
    /// pendientes de resolver en el primer `update` (FR-007, FR-010).
    pending_chars: Option<(std::collections::HashSet<char>, bool)>,
    /// Feature `010` / FR-007: offset vertical pendiente de aplicar al área
    /// principal del documento (`data-model.md`: `AccionNavegacion`).
    pending_scroll_offset: Option<f32>,
    /// Feature `010` / FR-007: métricas del área de scroll del último fotograma
    /// `(offset, alto de contenido, alto de la vista)`.
    scroll_metrics: (f32, f32, f32),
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
        // A-14 / FR-014: la fuente bold embebida se registra una sola vez.
        register_bold_font(&cc.egui_ctx);

        // A-15 / FR-015: se reutiliza el PNG ya decodificado por `app_icon_data`
        // en lugar de decodificarlo una segunda vez.
        let toolbar_icon = app_icon_data().map(|data| {
            let color_image = egui::ColorImage::from_rgba_unmultiplied(
                [data.width as usize, data.height as usize],
                &data.rgba,
            );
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
            heading_anchors: Vec::new(),
            pending_scroll_to_block: None,
            footnote_ref_blocks: HashMap::new(),
            footnote_numbers: HashMap::new(),
            footnote_section_block: None,
            registration_state: None,
            pending_register_confirm: None,
            registration_info_modal: None,
            highlight_cache: RefCell::new(HashMap::new()),
            pending_chars: None,
            pending_scroll_offset: None,
            scroll_metrics: (0.0, 0.0, 0.0),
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

        // A-04 / FR-004: detección de codificación (BOM UTF-16 → UTF-8 →
        // heurística Latin-1 / UTF-8 dañado) en lugar del fallback Latin-1
        // ciego que estropeaba las tildes UTF-8 válidas.
        let content = decode_file_bytes(&bytes);

        // FR-002b / FR-013: la fuente CJK del sistema solo se carga si el
        // documento la necesita. La cobertura de glifos (FR-007) se calcula al
        // inicio del siguiente `update`, cuando egui ya tiene fuentes.
        if fonts::contains_cjk(&content) {
            fonts::load_cjk_fallback(ctx);
        }
        let unique: std::collections::HashSet<char> = content.chars().collect();
        let normalize = fonts::needs_zero_width_fix(&unique);
        self.pending_chars = Some((unique, normalize));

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

        let file_name = display_file_name(&path);

        ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title(
            &file_name,
            crate::VERSION,
        )));

        self.status_text = format!(
            "{}  ({} bloques, {:.1} ms)",
            path.display(),
            blocks.len(),
            elapsed.as_secs_f64() * 1000.0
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

    pub fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.dark_mode = !self.dark_mode;
        apply_egui_theme(ctx, self.dark_mode);
    }

    /// A-15: método único de cambio de zoom (antes la fórmula y el rango
    /// `[0.7, 2.0]` estaban duplicados en los atajos y en el menú «Ver»).
    fn apply_zoom(&mut self, delta: f32) {
        self.zoom = (self.zoom + delta).clamp(ZOOM_MIN, ZOOM_MAX);
    }

    /// A-15: restablecimiento de zoom centralizado.
    fn reset_zoom(&mut self) {
        self.zoom = ZOOM_DEFAULT;
    }

    /// FR-014: cualquier modal abierto tiene prioridad sobre otras acciones.
    pub fn has_open_modal(&self) -> bool {
        self.show_about_modal
            || self.show_diagnostics_modal
            || self.error_modal.is_some()
            || self.pending_large_file.is_some()
            || self.pending_register_confirm.is_some()
            || self.registration_info_modal.is_some()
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

        if target.starts_with("http://")
            || target.starts_with("https://")
            || target.starts_with("mailto:")
        {
            if let Err(err) = open::that(target) {
                self.status_text = format!("No se pudo abrir el navegador: {err}");
            }
            return;
        }

        // A-03 / FR-003: separar la ruta del fragmento `#ancla`. Un enlace
        // `#seccion` sin ruta apunta al documento abierto.
        let (path_part, fragment) = match target.split_once('#') {
            Some((path, frag)) => (path, Some(frag)),
            None => (target, None),
        };
        let anchor = fragment
            .filter(|f| !f.is_empty())
            .and_then(|f| self.anchor_block_index(f));

        if path_part.is_empty() {
            self.pending_scroll_to_block = anchor;
            return;
        }

        if let Some(current) = &self.current_file {
            if let Some(parent) = current.parent() {
                let candidate = parent.join(path_part);
                if candidate.exists() {
                    let ext = candidate
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    if matches!(ext.as_str(), "md" | "markdown" | "mdown" | "mkd" | "txt") {
                        self.open_path(ctx, candidate, false);
                        // Sólo si el destino existe: si no hay ancla coincide
                        // con `None` y la vista no se mueve ni lanza modal.
                        self.pending_scroll_to_block = anchor;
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

        let _ = open::that(path_part);
    }

    /// Índice de bloque del encabezado cuyo slug coincide con `fragment`
    /// (A-03 / FR-003). Sin coincidencia devuelve `None`: no hay modal de error.
    fn anchor_block_index(&self, fragment: &str) -> Option<usize> {
        let wanted = fragment.to_lowercase();
        self.heading_anchors
            .iter()
            .find(|(slug, _)| *slug == wanted)
            .map(|&(_, idx)| idx)
    }

    /// Feature `010`: ¿hay alguna ventana modal abierta? Desactiva la
    /// navegación por teclado del documento (V9).
    fn any_modal_open(&self) -> bool {
        self.show_about_modal
            || self.show_diagnostics_modal
            || self.error_modal.is_some()
            || self.pending_large_file.is_some()
            || self.registration_info_modal.is_some()
            || self.pending_register_confirm.is_some()
    }

    /// Feature `010` / FR-010: cierra la ventana modal superior («Acerca de» o
    /// «Diagnóstico»). Devuelve `true` si había alguna abierta (V14). Las
    /// demás modales conservan su cierre por botón (V13).
    fn close_topmost_modal(&mut self) -> bool {
        match topmost_info_modal(self.show_about_modal, self.show_diagnostics_modal) {
            Some(ModalKind::About) => {
                self.show_about_modal = false;
                true
            }
            Some(ModalKind::Diagnostics) => {
                self.show_diagnostics_modal = false;
                true
            }
            None => false,
        }
    }

    /// Feature `010` / FR-003 (cierra A-51): la selección de texto copia el
    /// texto de dibujo; aquí se sustituye por la ventana equivalente del texto
    /// fuente (`data-model.md`: `EventoCopia.texto_copiado`, V7–V8).
    fn remap_copy_commands(ctx: &egui::Context) {
        use egui::OutputCommand;
        ctx.output_mut(|output| {
            for cmd in output.commands.iter_mut() {
                if let OutputCommand::CopyText(text) = cmd {
                    if let Some(source) = fonts::map_copied_text(text) {
                        *text = source;
                    }
                }
            }
        });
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

        // Feature `010` / FR-007 / FR-008: la navegación por teclado se
        // desactiva con el foco en un campo de texto (búsqueda) o con una
        // ventana modal abierta (V9, V11).
        let nav_allowed = nav_allowed_for(ctx.wants_keyboard_input(), self.any_modal_open());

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
            // Feature `010` / FR-007: navegación por teclado del documento
            // (`data-model.md`: `AccionNavegacion`). Desactivada con el foco en
            // la búsqueda o con una ventana modal abierta (V9, V11); `←`/`→`
            // quedan sin asignar.
            if nav_allowed {
                let action = if input.consume_key(Modifiers::NONE, Key::ArrowUp) {
                    Some(NavAction::LineUp)
                } else if input.consume_key(Modifiers::NONE, Key::ArrowDown) {
                    Some(NavAction::LineDown)
                } else if input.consume_key(Modifiers::NONE, Key::PageUp) {
                    Some(NavAction::PageUp)
                } else if input.consume_key(Modifiers::NONE, Key::PageDown) {
                    Some(NavAction::PageDown)
                } else if input.consume_key(Modifiers::NONE, Key::Home) {
                    Some(NavAction::DocStart)
                } else if input.consume_key(Modifiers::NONE, Key::End) {
                    Some(NavAction::DocEnd)
                } else {
                    None
                };
                if let Some(action) = action {
                    let (offset, content_h, view_h) = self.scroll_metrics;
                    // V10: documentos cortos → no-op sin error.
                    self.pending_scroll_offset =
                        Some(nav_target(action, offset, content_h, view_h, self.zoom));
                }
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
        if do_escape {
            // Feature `010` / FR-010: Escape cierra primero la ventana modal
            // (Acerca de/Diagnóstico, V14) y sólo si no hay ninguna abierta,
            // la barra de búsqueda (comportamiento previo).
            if !self.close_topmost_modal() && self.search_visible {
                self.hide_search();
            }
        }
        if let Some(d) = zoom_delta {
            self.apply_zoom(d);
        }
        if zoom_reset {
            self.reset_zoom();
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
                    self.apply_zoom(0.1);
                    ui.close_menu();
                }
                if ui.button("Reducir zoom  (Ctrl+-)").clicked() {
                    self.apply_zoom(-0.1);
                    ui.close_menu();
                }
                if ui.button("Restablecer zoom  (Ctrl+0)").clicked() {
                    self.reset_zoom();
                    ui.close_menu();
                }
            });

            ui.menu_button("Opciones", |ui| {
                if self.registration_state.is_none() {
                    self.registration_state = Some(registration::query_registration_state());
                }
                let state_label = match self.registration_state {
                    Some(RegistrationState::Registered) => "Estado: Registrado",
                    Some(RegistrationState::NotRegistered) => "Estado: No registrado",
                    _ => "Estado: Desconocido",
                };
                ui.label(state_label);
                ui.separator();
                if ui.button("Registrar").clicked() {
                    ui.close_menu();
                    self.handle_register();
                }
                if ui.button("Anular Registro").clicked() {
                    ui.close_menu();
                    self.handle_unregister();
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

    fn handle_register(&mut self) {
        match registration::prepare_register() {
            Ok(RegisterPlanOutcome::Ready { actions, feedback }) => {
                match registration::execute_register(&actions) {
                    Ok(()) => self.apply_registration_feedback(feedback),
                    Err(err) => self.report_registration_error(err),
                }
            }
            Ok(RegisterPlanOutcome::NeedsConfirmation {
                current_default,
                actions_on_confirm,
            }) => {
                self.pending_register_confirm = Some(PendingLinuxConfirm {
                    current_default,
                    actions: actions_on_confirm,
                });
            }
            Ok(RegisterPlanOutcome::RefusedForeignDesktop { path }) => {
                let message = format!(
                    "Ya existe una entrada de escritorio ajena en {}.\n\
                     No se ha modificado para respetar la configuración del sistema.\n\
                     Renómbrala o elimínala manualmente si deseas que LightMD la sustituya.",
                    path.display()
                );
                self.report_registration_error(message);
            }
            Err(err) => self.report_registration_error(err),
        }
    }

    fn handle_unregister(&mut self) {
        match registration::prepare_unregister() {
            Ok(UnregisterPlanOutcome::NothingToDo) => {
                diagnostics::append_entry("registro: no hay nada que anular");
                self.status_text = "No hay registro de LightMD que anular".to_string();
                self.registration_state = Some(RegistrationState::NotRegistered);
            }
            Ok(UnregisterPlanOutcome::Ready { actions, summary }) => {
                match registration::execute_unregister(&actions) {
                    Ok(()) => {
                        diagnostics::append_entry("registro: anulación completada");
                        self.status_text = summary;
                        self.registration_state =
                            Some(registration::query_registration_state());
                    }
                    Err(err) => self.report_registration_error(err),
                }
            }
            Err(err) => self.report_registration_error(err),
        }
    }

    fn apply_registration_feedback(&mut self, feedback: RegistrationFeedback) {
        match feedback {
            RegistrationFeedback::StatusMessage(message) => {
                diagnostics::append_entry(&format!("registro: {message}"));
                self.status_text = message;
            }
            RegistrationFeedback::InfoModal { title, message } => {
                diagnostics::append_entry(&format!("registro: {title}"));
                self.registration_info_modal = Some((title, message));
            }
        }
        self.registration_state = Some(registration::query_registration_state());
    }

    fn report_registration_error(&mut self, err: String) {
        diagnostics::append_entry(&format!("registro: ERROR {err}"));
        self.status_text = "No se pudo completar la operación de registro".to_string();
        self.registration_info_modal = Some(("Registro de LightMD".to_string(), err));
        self.registration_state = Some(RegistrationState::Unknown);
    }

    fn confirm_pending_registration(&mut self, confirm: bool) {
        let Some(pending) = self.pending_register_confirm.take() else {
            return;
        };
        if !confirm {
            self.status_text =
                "Registro cancelado; se conserva la asociación actual".to_string();
            return;
        }
        match registration::execute_register(&pending.actions) {
            Ok(()) => {
                diagnostics::append_entry("registro: confirmado reemplazo de asociación previa");
                self.status_text = "LightMD registrado para abrir archivos .md".to_string();
                self.registration_state = Some(registration::query_registration_state());
            }
            Err(err) => self.report_registration_error(err),
        }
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
                .map(|p| display_file_name(p))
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
        let scroll_output = scroll_area.show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(Margin::symmetric(24, 18))
                    .show(ui, |ui| {
                        let mut last_was_blank = true;

                        for (block_idx, block) in blocks.iter().enumerate() {
                            let is_active_block = active_match
                                .is_some_and(|m| m.block_index == block_idx);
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
                                if !last_was_blank {
                                    ui.add_space(6.0 * zoom);
                                    last_was_blank = true;
                                }
                                continue;
                            }
                            let resp = render_block(
                                ui,
                                block,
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

    fn render_modals(&mut self, ctx: &egui::Context) {
        // Feature `010` / FR-009 (Opción A, negocio 2026-12-15): aspa estándar
        // de la barra de título en lugar del botón «Cerrar» (V12). El motor
        // dibuja el aspa cuando la ventana se abre con `open`
        // (egui-0.31.1/src/containers/window.rs::L550).
        if self.show_about_modal {
            let mut open = true;
            egui::Window::new("Acerca de LightMD Viewer")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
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
                    ui.add_space(4.0);
                });
            self.show_about_modal = open;
        }

        if self.show_diagnostics_modal {
            let mut open = true;
            egui::Window::new(format!("Diagnóstico de {APP_NAME}"))
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.monospace(&self.diagnostics_text);
                    ui.add_space(4.0);
                });
            self.show_diagnostics_modal = open;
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

        if let Some(pending) = self.pending_register_confirm.clone() {
            egui::Window::new("Confirmar asociación")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "text/markdown ya está asociado actualmente a «{}».\n\n\
                         ¿Quieres reemplazar esa asociación por LightMD Viewer?",
                        pending.current_default
                    ));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Reemplazar").clicked() {
                            self.confirm_pending_registration(true);
                        }
                        if ui.button("Cancelar").clicked() {
                            self.confirm_pending_registration(false);
                        }
                    });
                });
        }

        if let Some((title, message)) = self.registration_info_modal.clone() {
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(message);
                    ui.add_space(10.0);
                    if ui.button("Aceptar").clicked() {
                        self.registration_info_modal = None;
                    }
                });
        }
    }
}

fn render_code_block(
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
fn build_code_job(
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

#[allow(clippy::too_many_arguments)]
fn render_table_block(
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
        .id_salt(("table_scroll", headers.as_ptr() as usize))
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
    active_occurrence: Option<usize>,
    match_counter: &mut usize,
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

/// Estilo heredado al recorrer nodos inline recursivos (T034).
#[derive(Debug, Clone, Copy, Default)]
struct InlineStyle {
    bold: bool,
    italic: bool,
    strike: bool,
    link: bool,
}

impl InlineStyle {
    fn with_bold(self) -> Self {
        Self { bold: true, ..self }
    }
    fn with_italic(self) -> Self {
        Self { italic: true, ..self }
    }
    fn with_strike(self) -> Self {
        Self { strike: true, ..self }
    }
    fn with_link(self) -> Self {
        Self { link: true, ..self }
    }
}

fn image_label(alt: &str) -> String {
    if alt.is_empty() {
        "🖼 [img]".to_string()
    } else {
        format!("🖼 [{alt}]")
    }
}

/// ¿Hay algún nodo clicable en el subárbol? Permite conservar el camino
/// rápido de una sola `Label` para la mayoría de párrafos.
fn has_clickable(nodes: &[InlineNode]) -> bool {
    nodes.iter().any(|node| match node {
        InlineNode::Link { .. }
        | InlineNode::Image { .. }
        | InlineNode::Autolink { .. }
        | InlineNode::FootnoteRef { .. } => true,
        InlineNode::Bold(children)
        | InlineNode::Italic(children)
        | InlineNode::Strikethrough(children) => has_clickable(children),
        _ => false,
    })
}

#[allow(clippy::too_many_arguments)]
fn render_inline_content(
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
fn render_inline_clickable(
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
fn build_layout_job(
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
fn build_layout_job_styled(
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
fn append_inline_nodes(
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
                format.font_id =
                    FontId::new((font_size - 1.0).max(10.0), FontFamily::Monospace);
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
fn append_node_text(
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

fn base_text_format(style: InlineStyle, font_size: f32, palette: &ThemePalette) -> TextFormat {
    let mut format = TextFormat {
        font_id: FontId::new(font_size, FontFamily::Proportional),
        color: palette.fg,
        ..Default::default()
    };
    if style.italic {
        format.italics = true;
    }
    if style.strike {
        format.strikethrough = Stroke::new(1.2, palette.muted_fg);
        format.color = palette.muted_fg;
    }
    if style.link {
        format.color = palette.link_fg;
        format.underline = Stroke::new(1.0, palette.link_fg);
    }
    format
}

fn token_color(kind: crate::highlight::TokenKind, palette: &ThemePalette) -> Color32 {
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
        TokenKind::Plain => palette.fg,
    }
}

/// Renderiza un bloque y, recursivamente, sus contenedores (T039/T040/T055).
#[allow(clippy::too_many_arguments)]
fn render_block(
    ui: &mut Ui,
    block: &Block,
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
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(avail_w, 2.0), Sense::hover());
            ui.painter().line_segment(
                [rect.left_center(), rect.right_center()],
                Stroke::new(1.2, palette.table_border),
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
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(avail_w, 3.0), Sense::hover());
                ui.painter().line_segment(
                    [rect.left_center(), rect.right_center()],
                    Stroke::new(1.0, palette.table_border),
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
        Block::FootnoteSection { notes } => {
            ui.add_space(10.0 * zoom);
            let avail_w = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, 2.0), Sense::hover());
            ui.painter().line_segment(
                [rect.left_center(), rect.right_center()],
                Stroke::new(1.0, palette.table_border),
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
                                    RichText::new("↩")
                                        .size(13.0 * zoom)
                                        .color(palette.link_fg),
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

fn append_text_with_search(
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

/// Descodifica UTF-16LE/BE ya separado de su BOM (A-04 / FR-004).
fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| {
            if little_endian {
                u16::from_le_bytes([c[0], c[1]])
            } else {
                u16::from_be_bytes([c[0], c[1]])
            }
        })
        .collect();
    String::from_utf16(&units).unwrap_or_else(|_| String::from_utf16_lossy(&units))
}

/// Recorre el buffer contando secuencias multibyte UTF-8 válidas y si aparece
/// algún byte de control C1 (`0x80..=0x9F`), que en un texto Latin-1 real casi
/// nunca se usa y en UTF-8 señala continuaciones sueltas (A-04 / FR-004).
fn scan_utf8(bytes: &[u8]) -> (usize, bool) {
    let mut valid_multibyte = 0usize;
    let mut has_c1 = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if (0x80..=0x9F).contains(&b) {
            has_c1 = true;
        }
        if b < 0x80 {
            i += 1;
            continue;
        }
        let need = match b {
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            _ => 0,
        };
        if need == 0 {
            i += 1;
            continue;
        }
        if i + need <= bytes.len() && std::str::from_utf8(&bytes[i..i + need]).is_ok() {
            valid_multibyte += 1;
            i += need;
        } else {
            i += 1;
        }
    }
    (valid_multibyte, has_c1)
}

/// Construye el índice `slug → índice de bloque` de los encabezados de un
/// documento ya parseado (A-03 / FR-003). Función libre para poder testearla
/// sin crear una ventana de `eframe`.
fn build_heading_anchors(blocks: &[Block]) -> Vec<(String, usize)> {
    blocks
        .iter()
        .enumerate()
        .filter_map(|(idx, block)| match block {
            Block::Heading { inline, .. } => {
                Some((slugify(&inline_visible_text(inline)), idx))
            }
            _ => None,
        })
        .collect()
}

/// FR-035/T058: primer bloque de nivel superior que referencia cada nota, su
/// número visible y el bloque de la sección final.
fn collect_footnote_metadata(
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

fn collect_footnote_refs_in_block(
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
        | Block::CodeBlock { .. }
        | Block::Html(_)
        | Block::HorizontalRule
        | Block::Blank => {}
    }
}

fn collect_footnote_refs_inline(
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

/// Decodifica los bytes de un archivo detectando la codificación, en el orden
/// fijado por `D-02` (A-04 / FR-004): BOM UTF-16LE/BE → UTF-8 válido →
/// heurística que distingue Latin-1 histórico de UTF-8 con bytes sueltos.
pub fn decode_file_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return decode_utf16(&bytes[2..], true);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return decode_utf16(&bytes[2..], false);
    }
    // FR-005: la BOM UTF-8 se descarta antes de validar. Con BOM, el contenido
    // es UTF-8 por definición, aunque tenga bytes dañados.
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    // FR-003: UTF-16 sin BOM. Debe comprobarse **antes** de validar UTF-8 porque
    // el ASCII en UTF-16 (con sus NUL alternos) también es un flujo UTF-8 válido.
    if looks_like_utf16_without_bom(bytes) {
        return decode_utf16_lossy(bytes, looks_like_utf16_le(bytes));
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    let (valid_multibyte, _has_c1) = scan_utf8(bytes);
    if valid_multibyte == 0 {
        // Sin ninguna secuencia multibyte UTF-8: texto histórico Windows-1252 /
        // ISO-8859-1 (`Canci\xf3n` → `Canción`). Los bytes 0x80–0x9F son
        // símbolos de Windows-1252, no controles (A-45 / FR-004).
        return decode_windows_1252(bytes);
    }
    // UTF-8 dañado: conserva las tildes válidas y sustituye sólo el byte
    // suelto por U+FFFD (`Canción\xff` → `Canción�`).
    String::from_utf8_lossy(bytes).into_owned()
}

/// Tabla Windows-1252 para `0x80..=0x9F` (FR-004 / A-45). Los cinco bytes no
/// asignados de la norma (`0x81`, `0x8D`, `0x8F`, `0x90`, `0x9D`) se muestran
/// con el indicador de carácter no disponible (FR-007), nunca como controles.
pub const WINDOWS_1252_HIGH: [char; 32] = [
    '€', '◻', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '◻', 'Ž', '◻', '◻', '‘', '’',
    '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '◻', 'ž', 'Ÿ',
];

fn decode_windows_1252(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9F => WINDOWS_1252_HIGH[(b - 0x80) as usize],
            _ => b as char,
        })
        .collect()
}

/// Heurística de UTF-16 sin BOM: en las primeras 64 muestras, la mitad par o la
/// impar del flujo debe ser casi toda nula (el byte alto de cada unidad).
fn looks_like_utf16_without_bom(bytes: &[u8]) -> bool {
    let sample = bytes.len().min(64) & !1;
    if sample < 4 {
        return false;
    }
    let pairs = sample / 2;
    let (mut zeros_even, mut zeros_odd) = (0usize, 0usize);
    for i in 0..pairs {
        if bytes[i * 2] == 0 {
            zeros_even += 1;
        }
        if bytes[i * 2 + 1] == 0 {
            zeros_odd += 1;
        }
    }
    let threshold = pairs * 3 / 4;
    (zeros_even >= threshold) != (zeros_odd >= threshold)
}

fn looks_like_utf16_le(bytes: &[u8]) -> bool {
    let sample = bytes.len().min(64) & !1;
    let mut zeros_odd = 0usize;
    for i in 0..sample / 2 {
        if bytes[i * 2 + 1] == 0 {
            zeros_odd += 1;
        }
    }
    zeros_odd * 2 >= sample / 2
}

/// Decodifica UTF-16 sin marca, aceptando longitud impar o sustitutos sueltos.
fn decode_utf16_lossy(bytes: &[u8], little_endian: bool) -> String {
    let usable = bytes.len() & !1;
    decode_utf16(&bytes[..usable], little_endian)
}

impl eframe::App for MarkdownViewerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // FR-007: cobertura de glifos del documento recién abierto. Se hace aquí
        // porque egui no expone fuentes antes del primer `run`.
        if let Some((chars, normalize)) = self.pending_chars.take() {
            fonts::set_display_state(collect_missing_chars(ctx, chars), normalize);
        }

        // Feature `010` / FR-003: registro de copia nuevo por fotograma.
        fonts::clear_copy_registry();

        self.handle_shortcuts(ctx);

        // FR-013–FR-015: arrastre de ficheros sobre la ventana.
        let (is_hovering, dropped_paths) = ctx.input(|input| {
            let hovering = !input.raw.hovered_files.is_empty();
            let dropped = input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path.clone())
                .collect::<Vec<_>>();
            (hovering, dropped)
        });
        if !dropped_paths.is_empty() {
            match classify_dropped_files(&dropped_paths, self.has_open_modal()) {
                DropDecision::IgnoredModalOpen => {
                    self.status_text =
                        "Cierra el diálogo actual para abrir el archivo arrastrado".to_string();
                }
                DropDecision::NoLocalPaths => {
                    self.status_text = "Solo se pueden abrir archivos locales".to_string();
                }
                DropDecision::OpenFile {
                    primary,
                    ignored_extras,
                } => {
                    self.open_path(ctx, primary, false);
                    if !ignored_extras.is_empty() && !self.has_open_modal() {
                        let names: Vec<String> = ignored_extras
                            .iter()
                            .map(|path| display_file_name(path))
                            .collect();
                        diagnostics::append_entry(&format!(
                            "arrastre: abierto 1 archivo; ignorados {}: {}",
                            ignored_extras.len(),
                            names.join(", ")
                        ));
                        self.status_text = format!(
                            "{} | {} archivo(s) ignorado(s): {}",
                            self.status_text,
                            ignored_extras.len(),
                            names.join(", ")
                        );
                    }
                }
            }
        }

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
                self.render_document(ctx, ui, &palette);
            });

        // FR-015: aviso visible mientras se arrastra un elemento sobre la ventana.
        if is_hovering && !self.has_open_modal() {
            egui::Area::new(egui::Id::new("drop_hint_overlay"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    egui::Frame::NONE
                        .fill(palette.surface_bg)
                        .stroke(Stroke::new(2.0, palette.link_fg))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(18))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Suelta para abrir")
                                    .size(20.0)
                                    .strong()
                                    .color(palette.fg),
                            );
                        });
                });
        }

        self.render_modals(ctx);

        // Feature `010` / FR-003 (A-51): la copia debe devolver el texto
        // fuente del documento, no el texto de dibujo (V7–V8).
        Self::remap_copy_commands(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_inline;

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

    #[test]
    fn test_decode_file_bytes_bom_utf16() {
        // A-04 / FR-004: BOM UTF-16LE → UTF-8 correcto.
        let mut le = vec![0xFF, 0xFE];
        for unit in "Canción".encode_utf16() {
            le.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_file_bytes(&le), "Canción");

        let mut be = vec![0xFE, 0xFF];
        for unit in "Canción".encode_utf16() {
            be.extend_from_slice(&unit.to_be_bytes());
        }
        assert_eq!(decode_file_bytes(&be), "Canción");
    }

    #[test]
    fn test_decode_file_bytes_valid_utf8_is_untouched() {
        // A-04 / FR-004: el UTF-8 válido jamás se reinterpreta como Latin-1.
        assert_eq!(decode_file_bytes("Canción".as_bytes()), "Canción");
    }

    #[test]
    fn test_decode_file_bytes_legacy_latin1() {
        // A-04 / FR-004: Latin-1 histórico sin BOM (`Canción` en ISO-8859-1).
        assert_eq!(decode_file_bytes(b"Canci\xf3n"), "Canción");
    }

    #[test]
    fn test_decode_file_bytes_broken_utf8_keeps_valid_accents() {
        // A-04 / FR-004: UTF-8 dañado → U+FFFD sólo en el byte suelto.
        let mut bytes = "Canción".as_bytes().to_vec();
        bytes.push(0xFF);
        assert_eq!(decode_file_bytes(&bytes), "Canción\u{FFFD}");
    }

    #[test]
    fn test_decode_file_bytes_quickstart_fixtures() {
        // A-04 / FR-004: las mismas secuencias que quickstart.md §4 genera
        // con `printf`, decodificadas en el orden D-02.
        let utf16le = [0xFF, 0xFE, 0x23, 0x00, 0x20, 0x00];
        assert_eq!(decode_file_bytes(&utf16le), "# ");

        let utf16be = [0xFE, 0xFF, 0x00, 0x23, 0x00, 0x20];
        assert_eq!(decode_file_bytes(&utf16be), "# ");

        assert_eq!(decode_file_bytes(b"Canci\xc3\xb3n\xff"), "Canción\u{FFFD}");
        assert_eq!(decode_file_bytes(b"Canci\xf3n"), "Canción");
    }

    #[test]
    fn test_decode_file_bytes_strips_utf8_bom() {
        // FR-005: la BOM UTF-8 no debe aparecer ni afectar al encabezado.
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("# Título\n".as_bytes());
        assert_eq!(decode_file_bytes(&bytes), "# Título\n");
    }

    #[test]
    fn test_decode_file_bytes_utf16_without_bom() {
        // FR-003: el texto ASCII en UTF-16 también es UTF-8 válido, así que la
        // heurística debe ejecutarse antes que la validación UTF-8.
        let le: Vec<u8> = "# Hola"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert_eq!(decode_file_bytes(&le), "# Hola");

        let be: Vec<u8> = "# Hola"
            .encode_utf16()
            .flat_map(|u| u.to_be_bytes())
            .collect();
        assert_eq!(decode_file_bytes(&be), "# Hola");
    }

    #[test]
    fn test_decode_file_bytes_utf8_with_isolated_nul_is_not_utf16() {
        // Un NUL suelto en UTF-8 no cumple el patrón de UTF-16 sin BOM.
        let bytes = b"texto\0 plano".to_vec();
        assert_eq!(decode_file_bytes(&bytes), "texto\u{0000} plano");
        assert!(!looks_like_utf16_without_bom(&bytes));
    }

    #[test]
    fn test_decode_windows_1252_high_range_symbols() {
        // A-45 / FR-004: 0x80–0x9F debe dar símbolos, no controles.
        assert_eq!(
            decode_file_bytes(b"\x80 \x93citas\x94 \x97 \x85"),
            "€ “citas” — …"
        );
    }

    #[test]
    fn test_decode_windows_1252_unassigned_bytes_use_indicator() {
        // Edge case del spec: los bytes no asignados se señalan, no son control.
        let text = decode_file_bytes(b"a\x81b\x8dc\x90d");
        assert_eq!(text, "a◻b◻c◻d");
        assert!(!text.chars().any(|c| ('\u{0080}'..='\u{009F}').contains(&c)));
    }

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

    /// Concatena el texto de un `LayoutJob` recorriendo sus fragmentos.
    fn job_text(job: &LayoutJob) -> String {
        job.sections
            .iter()
            .map(|s| job.text[s.byte_range.clone()].to_string())
            .collect()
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
        append_text_with_search(&mut job, &original, &fmt, false, "", None, &mut counter, &palette);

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
    fn test_window_title_includes_version() {
        // FR-014 / SC-006: la versión consta en el título de la ventana.
        let title = window_title("README.md", "0.8.1");
        assert!(title.contains("README.md"));
        assert!(title.contains(APP_NAME));
        assert!(title.contains("0.8.1"));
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
    fn sections_with_bg<'a>(job: &'a LayoutJob, bg: Color32) -> Vec<&'a str> {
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
        assert_eq!(sections_with_bg(&job, palette.search_current_bg), vec!["manual"]);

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
        assert_eq!(sections_with_bg(&job, palette.search_current_bg), vec!["cargo"]);
    }

    #[test]
    fn test_heading_uses_bold_font_family() {
        // A-14 / FR-014: los encabezados (force_bold) usan la familia embebida.
        let palette = ThemePalette::light();
        let nodes = vec![InlineNode::Text("Título".into())];
        let mut counter = 0usize;
        let job = build_layout_job(&nodes, 25.0, true, &palette, "", None, &mut counter);
        assert!(job.sections.iter().all(|s| {
            s.format.font_id.family == FontFamily::Name(BOLD_FONT_FAMILY.into())
        }));
        assert_eq!(job_text(&job), "Título");
    }

    #[test]
    fn test_bold_inline_node_uses_bold_font_family() {
        let palette = ThemePalette::light();
        let nodes = parse_inline("**importante**");
        let mut counter = 0usize;
        let job = build_layout_job(&nodes, 14.5, false, &palette, "", None, &mut counter);
        assert!(job.sections.iter().all(|s| {
            s.format.font_id.family == FontFamily::Name(BOLD_FONT_FAMILY.into())
        }));
    }

    #[test]
    fn test_classify_dropped_files_all_branches() {
        // FR-014: modal abierto tiene prioridad.
        let a = PathBuf::from("/tmp/a.md");
        assert_eq!(
            classify_dropped_files(&[Some(a.clone())], true),
            DropDecision::IgnoredModalOpen
        );

        // Sin rutas locales (URL/texto) o sin ficheros.
        assert_eq!(
            classify_dropped_files(&[None, None], false),
            DropDecision::NoLocalPaths
        );
        assert_eq!(classify_dropped_files(&[], false), DropDecision::NoLocalPaths);

        // Un único fichero.
        assert_eq!(
            classify_dropped_files(&[Some(a.clone())], false),
            DropDecision::OpenFile {
                primary: a.clone(),
                ignored_extras: Vec::new()
            }
        );

        // Lote: se abre el primero y se recogen los extras (las entradas sin
        // ruta local se ignoran sin convertirse en extras).
        let b = PathBuf::from("/tmp/b.md");
        let c = PathBuf::from("/tmp/c.md");
        assert_eq!(
            classify_dropped_files(
                &[Some(a.clone()), Some(b.clone()), None, Some(c.clone())],
                false
            ),
            DropDecision::OpenFile {
                primary: a,
                ignored_extras: vec![b, c]
            }
        );
    }

    // -----------------------------------------------------------------------
    // Feature `010` — US1, US3, US4
    // -----------------------------------------------------------------------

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
    fn test_composite_copy_returns_source_text() {
        // US1 / FR-003 (V7, cierra A-51): copiar la representación devuelve el
        // texto original de la secuencia.
        fonts::clear_copy_registry();
        let palette = ThemePalette::light();
        let fmt = TextFormat::default();
        let mut job = LayoutJob::default();
        let mut counter = 0usize;
        append_text_with_search(
            &mut job,
            "a\u{1F1EA}\u{1F1F8}b",
            &fmt,
            false,
            "",
            None,
            &mut counter,
            &palette,
        );
        assert_eq!(job_text(&job), "a\u{1F3F4}\u{200B}b");
        assert_eq!(
            fonts::map_copied_text("a\u{1F3F4}\u{200B}b").as_deref(),
            Some("a\u{1F1EA}\u{1F1F8}b"),
            "el texto copiado vuelve al original byte a byte"
        );
        fonts::clear_copy_registry();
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
        assert_eq!(sections_with_bg(&job, palette.search_current_bg), vec!["aa"]);
    }

    #[test]
    fn test_nav_target_line_page_and_bounds() {
        // US3 / `AccionNavegacion` (V10): una línea, una página con continuidad,
        // inicio/fin de documento y acotado al contenido.
        assert_eq!(nav_target(NavAction::LineDown, 0.0, 1000.0, 400.0, 1.0), 24.0);
        assert_eq!(nav_target(NavAction::LineUp, 30.0, 1000.0, 400.0, 1.0), 6.0);
        // Página = vista − 1 línea = 376.
        assert_eq!(nav_target(NavAction::PageDown, 0.0, 1000.0, 400.0, 1.0), 376.0);
        assert_eq!(nav_target(NavAction::DocStart, 500.0, 1000.0, 400.0, 1.0), 0.0);
        assert_eq!(nav_target(NavAction::DocEnd, 0.0, 1000.0, 400.0, 1.0), 600.0);
        // Acotado: ni negativo ni más allá del final (V10).
        assert_eq!(nav_target(NavAction::LineUp, 0.0, 1000.0, 400.0, 1.0), 0.0);
        assert_eq!(nav_target(NavAction::DocEnd, 0.0, 300.0, 400.0, 1.0), 0.0);
        assert_eq!(nav_target(NavAction::PageDown, 0.0, 300.0, 400.0, 1.0), 0.0);
    }

    #[test]
    fn test_topmost_info_modal_precedence() {
        // US4 / FR-010 (V14): Escape cierra «Acerca de» antes que «Diagnóstico».
        assert_eq!(
            topmost_info_modal(true, true),
            Some(ModalKind::About),
            "con ambas, primero «Acerca de»"
        );
        assert_eq!(topmost_info_modal(false, true), Some(ModalKind::Diagnostics));
        assert_eq!(topmost_info_modal(true, false), Some(ModalKind::About));
        assert_eq!(topmost_info_modal(false, false), None);
    }

    fn test_app() -> MarkdownViewerApp {
        MarkdownViewerApp {
            current_file: None,
            blocks: Vec::new(),
            dark_mode: false,
            debug: false,
            zoom: 1.0,
            status_text: String::new(),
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
            heading_anchors: Vec::new(),
            pending_scroll_to_block: None,
            footnote_ref_blocks: HashMap::new(),
            footnote_numbers: HashMap::new(),
            footnote_section_block: None,
            registration_state: None,
            pending_register_confirm: None,
            registration_info_modal: None,
            highlight_cache: RefCell::new(HashMap::new()),
            pending_chars: None,
            pending_scroll_offset: None,
            scroll_metrics: (0.0, 0.0, 0.0),
            toolbar_icon: None,
        }
    }

    #[test]
    fn test_modal_state_gates_navigation_and_escape() {
        // US3/US4 (V9, V13, V14): los estados de modal desactivan la navegación
        // y Escape sólo cierra las ventanas de información.
        let mut app = test_app();
        assert!(!app.any_modal_open());
        assert!(nav_allowed_for(false, app.any_modal_open()));

        app.show_about_modal = true;
        app.search_visible = true;
        assert!(app.any_modal_open());
        assert!(!nav_allowed_for(false, app.any_modal_open()), "V9");
        // Escape cierra la modal, no la búsqueda (FR-010).
        assert!(app.close_topmost_modal());
        assert!(!app.show_about_modal);
        assert!(app.search_visible, "la búsqueda sigue abierta");

        // V13: la modal de error NO se cierra con Escape.
        app.error_modal = Some("x".into());
        assert!(app.any_modal_open());
        assert!(!app.close_topmost_modal());
        assert!(app.error_modal.is_some());

        // Foco de texto: navegación desactivada (V9).
        assert!(!nav_allowed_for(true, false));
    }
}
