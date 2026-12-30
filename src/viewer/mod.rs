//! Interfaz gráfica nativa de LightMD Viewer construida con egui / eframe.

use crate::diagnostics;
use crate::fonts;
use crate::links::LinkAction;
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

// Submódulos de la partición de `viewer.rs` (feature `011` / US5) y soporte
// de frontmatter/callouts (feature `012` / US4).
mod app;
mod callouts;
mod code;
mod document;
mod inline_render;
mod modals;
mod search;
mod shortcuts;
mod table;

// Compatibilidad de API: los tipos y funciones públicos siguen en `viewer::`.
pub use modals::*;
pub use shortcuts::*;
pub const APP_NAME: &str = "LightMD Viewer";
pub const DEFAULT_WIDTH: f32 = 980.0;
pub const DEFAULT_HEIGHT: f32 = 700.0;
pub const MAX_COL_PX: f32 = 420.0;
pub const MIN_COL_PX: f32 = 68.0;
/// US5-AC2: la codificación vive en `crate::encoding`; se reexporta por
/// compatibilidad con `tests/unicode_encodings.rs`.
pub use crate::encoding::{decode_file_bytes, WINDOWS_1252_HIGH};
/// Tope de filas de tabla visibles: declarado en el parser (A-08) para que el
/// índice de búsqueda y el renderizador compartan la misma constante.
pub use crate::parser::MAX_TABLE_ROWS;
pub const MAX_FILE_BYTES: u64 = 8_000_000;
pub const MAX_SEARCH_MATCHES: usize = 2000;
/// T065 / data-model.md §5: máximo de bloques con spans en caché.
pub const MAX_HIGHLIGHT_CACHE: usize = 256;

type HighlightCache = RefCell<HashMap<(u64, usize), Vec<crate::highlight::Span>>>;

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
pub(super) fn collect_missing_chars(
    ctx: &egui::Context,
    unique: std::collections::HashSet<char>,
) -> std::collections::HashSet<char> {
    let proportional = FontId::proportional(14.0);
    let monospace = FontId::monospace(14.0);
    let bold = FontId::new(14.0, FontFamily::Name(BOLD_FONT_FAMILY.into()));
    let mut missing = std::collections::HashSet::new();
    for c in unique {
        // A-69 / FR-001: `\n` y `\r` los procesa `epaint` como saltos de línea,
        // no tienen glifo propio (`has_glyph('\n') == false`) y jamás deben
        // registrarse como caracteres faltantes.
        if fonts::is_invisible(c) || fonts::is_line_break(c) {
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

const APP_ICON_PNG: &[u8] = include_bytes!("../../resources/lightmd.png");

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
pub fn classify_dropped_files(paths: &[Option<PathBuf>], has_open_modal: bool) -> DropDecision {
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
    /// US1 / FR-003 (A-56): confirmación pendiente para abrir un ejecutable;
    /// guarda la ruta ya clasificada por `links::classify_link`.
    pub confirm_link_modal: Option<PathBuf>,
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
    /// T065: spans de resaltado por bloque (clave = `(doc_generation, block_idx)`).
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
    /// US2 / SC-003: acumulador de métricas de fotograma bajo `--debug`
    /// `(número de fotogramas, suma de ms, máximo de ms)`.
    frame_stats: (u32, f64, f64),
    /// US2 / FR-007 (`data-model.md` `LoadJob`): carga en segundo plano activa.
    load_job: Option<document::LoadJob>,
    /// US2 / FR-006 (`data-model.md` `BlockLayoutCache`): caché de alturas.
    layout_cache: document::BlockLayoutCache,
    /// US2 / FR-006: generación del documento, parte de la clave de invalidación.
    doc_generation: u64,
    /// US3 / FR-008: recarga automática activa (menú «Opciones» o `--watch`).
    pub(super) watch_enabled: bool,
    /// US3 / FR-008: último sello observado del fichero vigilado (`FileStamp`).
    watch_stamp: Option<crate::watch::FileStamp>,
    /// US3: recarga automática en pausa mientras se decide el modal de tamaño.
    watch_paused: bool,
    /// US3: instante del último sondeo de `FileStamp`.
    watch_last_poll: Option<Instant>,
    /// US3 / AC2: `(offset_prev, contenido_prev, seguir_final, generación)`
    /// pendiente de restaurar tras una recarga automática.
    pending_scroll_restore: Option<(f32, f32, bool, u64)>,
    toolbar_icon: Option<TextureHandle>,
}

/// Concatena el texto de un `LayoutJob` recorriendo sus fragmentos.
/// Helper de tests compartido por los submódulos de render (US5).
#[cfg(test)]
pub(super) fn job_text(job: &egui::text::LayoutJob) -> String {
    job.sections
        .iter()
        .map(|s| job.text[s.byte_range.clone()].to_string())
        .collect()
}

/// Helper de tests reutilizable desde los submódulos.
#[cfg(test)]
pub(super) fn test_app() -> MarkdownViewerApp {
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
        confirm_link_modal: None,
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
        frame_stats: (0, 0.0, 0.0),
        load_job: None,
        layout_cache: document::BlockLayoutCache::default(),
        doc_generation: 0,
        watch_enabled: false,
        watch_stamp: None,
        watch_paused: false,
        watch_last_poll: None,
        pending_scroll_restore: None,
        toolbar_icon: None,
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
        // NFR-004: los límites de seguridad vigentes no cambian.
        assert_eq!(MIN_COL_PX, 68.0);
        assert_eq!(MAX_COL_PX, 420.0);
        assert_eq!(MAX_TABLE_ROWS, 500);
        assert_eq!(MAX_FILE_BYTES, 8_000_000);
        assert_eq!(MAX_SEARCH_MATCHES, 2000);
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
        assert_eq!(
            classify_dropped_files(&[], false),
            DropDecision::NoLocalPaths
        );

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
}
