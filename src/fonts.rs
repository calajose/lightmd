//! Cobertura de glifos y fuentes de respaldo (spec `009-unicode-glyph-coverage`).
//!
//! Contiene la lógica **pura** (sin servidor gráfico) para decidir qué caracteres
//! son invisibles, qué caracteres exigen el indicador de «no disponible» (FR-007),
//! qué documentos necesitan fuentes CJK (FR-002b) y qué fuentes CJK ofrece el
//! sistema (`research.md` R4). Los tests de este módulo son 100 % headless.

use std::borrow::Cow;
use std::path::PathBuf;

/// Indicador de carácter no disponible (FR-007): `◻` (U+25FB), presente en las
/// fuentes incluidas (`NotoEmoji-Regular`, `Hack`).
pub const REPLACEMENT_CHAR: char = '\u{25FB}';

/// Sistema operativo relevante para localizar fuentes del sistema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Windows,
    Other,
}

impl Platform {
    /// Plataforma de la compilación actual.
    pub const fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Other
        }
    }
}

/// Caracteres que nunca deben dibujarse (FR-010): controles, formato y ancho
/// cero. `\t` y `\n` **no** son invisibles: tienen un ancho propio.
pub fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{0000}'..='\u{0008}'
            | '\u{000B}'..='\u{001F}'
            | '\u{007F}'..='\u{009F}'
            | '\u{00AD}' // guion blando
            | '\u{200B}'..='\u{200F}' // ZWSP, ZWNJ, ZWJ, LRM, RLM
            | '\u{2028}'..='\u{202E}' // separadores y marcas de dirección
            | '\u{2060}'..='\u{2064}' // word joiner y afines
            | '\u{FE00}'..='\u{FE0F}' // selectores de variación
            | '\u{FEFF}' // BOM / zero width no-break space
    )
}

/// Caracteres de salto de línea estructurales que el motor de maquetación
/// (`epaint`) procesa como separadores de párrafo, nunca como glifos faltantes
/// (A-69 / FR-001 / FR-002).
pub fn is_line_break(c: char) -> bool {
    matches!(c, '\n' | '\r')
}

/// Sustituye **1 a 1** cada carácter sin glifo por [`REPLACEMENT_CHAR`] y deja
/// intactos los saltos de línea de [`is_line_break`] y los invisibles de
/// [`is_invisible`]. El número de caracteres no cambia, así que los índices de
/// búsqueda siguen siendo válidos (FR-007, FR-011; `data-model.md`:
/// `CoberturaDeGlifos.disponible`).
pub fn substitute_missing(text: &str, has_glyph: impl Fn(char) -> bool) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if is_line_break(ch) || is_invisible(ch) || has_glyph(ch) {
            out.push(ch);
        } else {
            out.push(REPLACEMENT_CHAR);
        }
    }
    out
}

/// Caracteres que `epaint` dibuja con ancho cero
/// (`epaint-0.31.1/src/text/font.rs::L494-L541`). El selector de variación
/// `U+FE00–U+FE0F` **no** está en esa lista, así que se dibuja como cuadrado
/// (A-48).
pub fn epaint_invisible(c: char) -> bool {
    matches!(
        c,
        '\r' | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FEFF}'
    )
}

/// ¿El documento contiene invisibles que `epaint` no sabe dibujar con ancho
/// cero? Si es así, hay que normalizarlos al dibujar (A-48).
pub fn needs_zero_width_fix(chars: &std::collections::HashSet<char>) -> bool {
    chars
        .iter()
        .any(|&c| is_invisible(c) && !epaint_invisible(c))
}

thread_local! {
    /// Caracteres del documento abierto que ninguna fuente disponible dibuja.
    /// Se calcula una vez por documento (no por fotograma) para no penalizar el
    /// arranque con documentos latinos (FR-013).
    static MISSING: std::cell::RefCell<std::collections::HashSet<char>> =
        std::cell::RefCell::new(std::collections::HashSet::new());
    /// Si el documento tiene invisibles que hay que normalizar (A-48).
    static NORMALIZE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Fija el estado de dibujo del documento actual. Un conjunto vacío y sin
/// normalización (caso habitual en documentos latinos) desactiva toda sustitución.
pub fn set_display_state(chars: std::collections::HashSet<char>, normalize: bool) {
    MISSING.with(|m| *m.borrow_mut() = chars);
    NORMALIZE.with(|n| n.set(normalize));
}

/// Atajo para documentos sin invisibles que normalizar.
pub fn set_missing_chars(chars: std::collections::HashSet<char>) {
    set_display_state(chars, false);
}

/// Texto listo para dibujar: devuelve prestado el original si no hay nada que
/// sustituir y, si lo hay, una copia con `◻` en los caracteres sin glifo, con
/// `U+200B` en los invisibles que `epaint` no sabe dibujar (FR-007, FR-010) y
/// con la representación simplificada de las secuencias compuestas (feature
/// `010`, FR-001). El número de caracteres se conserva para no desplazar la
/// búsqueda (FR-011; `data-model.md`: `DisplayMap` I1 e I2).
pub fn display_text(text: &str) -> Cow<'_, str> {
    let normalize = NORMALIZE.with(|n| n.get());
    MISSING.with(|m| {
        let missing = m.borrow();
        let needs_missing = !missing.is_empty()
            && text
                .chars()
                .any(|c| missing.contains(&c) && !is_line_break(c));
        let needs_zero_width = normalize
            && text
                .chars()
                .any(|c| is_invisible(c) && !epaint_invisible(c));
        let needs_composite = has_composite_sequence(text);
        if !needs_missing && !needs_zero_width && !needs_composite {
            Cow::Borrowed(text)
        } else {
            Cow::Owned(rewrite_for_display(text, &missing))
        }
    })
}

fn rewrite_for_display(text: &str, missing: &std::collections::HashSet<char>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < chars.len() {
        // Feature 010 / FR-001: cada secuencia compuesta ocupa exactamente un
        // carácter visible (el representativo) y el resto del rango pasa a
        // `U+200B`, conservando la longitud en caracteres (`DisplayMap` I1/I2).
        if let Some((repr, len)) = composite_at(&chars, i) {
            out.push(char_for_display(repr, missing));
            for _ in 1..len {
                out.push(ZERO_WIDTH);
            }
            i += len;
        } else {
            out.push(char_for_display(chars[i], missing));
            i += 1;
        }
    }
    out
}

fn char_for_display(ch: char, missing: &std::collections::HashSet<char>) -> char {
    if is_line_break(ch) {
        ch
    } else if is_invisible(ch) {
        if epaint_invisible(ch) {
            ch
        } else {
            // Ancho cero real, sin cuadrado (A-48).
            ZERO_WIDTH
        }
    } else if missing.contains(&ch) {
        REPLACEMENT_CHAR
    } else {
        ch
    }
}

// ---------------------------------------------------------------------------
// Secuencias compuestas (feature `010`; `data-model.md`: `SecuenciaCompuesta`)
// ---------------------------------------------------------------------------

/// Ancho cero usado como relleno de los caracteres no representativos.
const ZERO_WIDTH: char = '\u{200B}';

/// Unión de ancho cero (ZWJ) de las secuencias de emoji.
const ZWJ: char = '\u{200D}';

/// Representación simplificada de una bandera (`SecuenciaCompuesta.representacion`,
/// research.md R1): verificada en el `cmap` de `resources/lightmd-emoji.ttf`.
pub const FLAG_GLYPH: char = '\u{1F3F4}';

/// Indicadores regionales de bandera: `U+1F1E6–U+1F1FF`.
fn is_regional_indicator(c: char) -> bool {
    matches!(c, '\u{1F1E6}'..='\u{1F1FF}')
}

/// Modificadores de tono de piel: `U+1F3FB–U+1F3FF`.
fn is_skin_tone_modifier(c: char) -> bool {
    matches!(c, '\u{1F3FB}'..='\u{1F3FF}')
}

/// Componente emoji de una secuencia (base de una unidad). Excluye letras y
/// signos ASCII/BMP menores para no destruir uniones de texto (p. ej. ZWJ en
/// escrituras) que no son emoji (`SecuenciaCompuesta.tipo`, V3).
fn is_emoji_component(c: char) -> bool {
    (c as u32) >= 0x2190
}

/// Longitud en caracteres de la secuencia compuesta que empieza en `chars[i]`
/// junto con su carácter representativo. `None` si no hay secuencia (V3: los
/// fragmentos incompletos se dejan tal cual). Reglas V1, V2 y V4.
fn composite_at(chars: &[char], i: usize) -> Option<(char, usize)> {
    let c0 = chars[i];
    // Regla 1 — bandera: dos indicadores regionales consecutivos → 🏴.
    if is_regional_indicator(c0) && chars.get(i + 1).copied().is_some_and(is_regional_indicator) {
        return Some((FLAG_GLYPH, 2));
    }
    if !is_emoji_component(c0) {
        return None;
    }
    // Unidad emoji: base (+ selectores de variación) (+ modificador de tono).
    let mut j = i + 1;
    while j < chars.len() && matches!(chars[j], '\u{FE00}'..='\u{FE0F}') {
        j += 1;
    }
    let mut has_tone = false;
    if j < chars.len() && is_skin_tone_modifier(chars[j]) {
        has_tone = true;
        j += 1;
    }
    // Regla 3 — secuencia unida: (unidad ZWJ unidad)+
    let mut joined = false;
    loop {
        if !(j + 1 < chars.len() && chars[j] == ZWJ && is_emoji_component(chars[j + 1])) {
            break;
        }
        joined = true;
        j += 2; // ZWJ + base de la unidad siguiente
        while j < chars.len() && matches!(chars[j], '\u{FE00}'..='\u{FE0F}') {
            j += 1;
        }
        if j < chars.len() && is_skin_tone_modifier(chars[j]) {
            j += 1;
        }
    }
    if joined {
        // Secuencia unida → primer componente (`SecuenciaCompuesta.representacion`).
        Some((c0, j - i))
    } else if has_tone {
        // Regla 2 — modificador de tono → emoji base sin el modificador.
        Some((c0, j - i))
    } else {
        None
    }
}

/// ¿Contiene el texto alguna secuencia compuesta que haya que simplificar?
pub fn has_composite_sequence(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len()).any(|i| composite_at(&chars, i).is_some())
}

// ---------------------------------------------------------------------------
// Registro de copia (feature `010`; `data-model.md`: `EventoCopia`)
// ---------------------------------------------------------------------------
//
// La selección de texto de `egui` copia el texto de **dibujo**; para cumplir
// FR-003 (y cerrar A-51) se registran los pares (display, fuente) de cada nodo
// reescrito y, al producirse una copia, se devuelve la ventana equivalente del
// texto fuente (I1 garantiza la correspondencia de índices de caracteres).

thread_local! {
    static COPY_PAIRS: std::cell::RefCell<Vec<(String, String)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Vacía el registro (una vez por fotograma, antes de dibujar).
pub fn clear_copy_registry() {
    COPY_PAIRS.with(|p| p.borrow_mut().clear());
}

/// Registra un nodo cuyo texto de dibujo difiere del fuente.
pub fn register_copy_pair(display: &str, source: &str) {
    if display != source {
        COPY_PAIRS.with(|p| {
            p.borrow_mut()
                .push((display.to_string(), source.to_string()))
        });
    }
}

/// Traduce un texto copiado (del dibujo) al texto fuente equivalente.
/// Devuelve `None` si el fragmento no procede de ningún nodo reescrito (V8).
pub fn map_copied_text(copied: &str) -> Option<String> {
    COPY_PAIRS.with(|p| {
        for (display, source) in p.borrow().iter() {
            if display == copied {
                return Some(source.clone());
            }
            if let Some(byte) = display.find(copied) {
                let skip = display[..byte].chars().count();
                let take = copied.chars().count();
                return Some(source.chars().skip(skip).take(take).collect());
            }
        }
        None
    })
}

/// ¿El documento contiene escrituras CJK? Solo entonces se cargan fuentes del
/// sistema (FR-002b, FR-013).
pub fn contains_cjk(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            c as u32,
            0x3000..=0x303F   // puntuación CJK
                | 0x3040..=0x30FF // hiragana y katakana
                | 0x3400..=0x4DBF // CJK unificado, extensión A
                | 0x4E00..=0x9FFF // CJK unificado
                | 0xAC00..=0xD7AF // sílabas hangul
                | 0xF900..=0xFAFF // compatibilidad CJK
                | 0xFF00..=0xFFEF // formas de ancho completo
        )
    })
}

const CJK_NAME_HINTS: [&str; 8] = [
    "notosanscjk",
    "notoserifcjk",
    "notosanssc",
    "notosansjp",
    "notosanskr",
    "sourcehansans",
    "sourcehanserif",
    "droidsansfallback",
];

/// Rutas de fuentes CJK candidatas para la plataforma, con su índice dentro de
/// la colección (`.ttc`). Debe verificarse en cada sistema antes de confiar en
/// ella (`research.md` R4, marcada `SUPOSICIÓN:`).
pub fn cjk_candidates(platform: Platform) -> Vec<(PathBuf, u32)> {
    match platform {
        // SUPOSICIÓN: nombres de fuente de Windows (research.md R4).
        Platform::Windows => [
            "C:\\Windows\\Fonts\\YuGothM.ttc",
            "C:\\Windows\\Fonts\\msyh.ttc",
            "C:\\Windows\\Fonts\\malgun.ttf",
        ]
        .iter()
        .map(|p| (PathBuf::from(p), 0))
        .collect(),
        Platform::Linux | Platform::Other => {
            let mut out = Vec::new();
            for root in linux_font_roots() {
                collect_cjk_fonts(&root, 0, &mut out);
            }
            // Preferir el peso normal: `NotoSansCJK-Regular` antes que Black/Bold.
            let rank = |path: &PathBuf| {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_lowercase();
                if name.contains("regular") {
                    0
                } else if name.contains("medium") {
                    1
                } else {
                    2
                }
            };
            out.sort_by(|a, b| rank(&a.0).cmp(&rank(&b.0)).then_with(|| a.0.cmp(&b.0)));
            out.dedup();
            out
        }
    }
}

fn linux_font_roots() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from("/usr/share/fonts")];
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        roots.push(home.join(".local/share/fonts"));
        roots.push(home.join(".fonts"));
    }
    roots
}

fn collect_cjk_fonts(dir: &PathBuf, depth: u8, out: &mut Vec<(PathBuf, u32)>) {
    if depth > 6 || out.len() >= 16 {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_cjk_fonts(&path, depth + 1, out);
            continue;
        }
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_lowercase(),
            None => continue,
        };
        let ext_ok = name.ends_with(".ttf") || name.ends_with(".otf") || name.ends_with(".ttc");
        if !ext_ok || !CJK_NAME_HINTS.iter().any(|hint| name.contains(hint)) {
            continue;
        }
        out.push((path, 0));
    }
}

/// Comprueba que los bytes empiezan con una firma de fuente OpenType/TrueType
/// conocida. Evita que una fuente corrupta provoque el `panic!` de `epaint`
/// (`epaint-0.31.1/src/text/fonts.rs`: `Error parsing ... font file`).
pub fn looks_like_font(bytes: &[u8]) -> bool {
    matches!(
        bytes,
        [0x00, 0x01, 0x00, 0x00, ..]
            | [b'O', b'T', b'T', b'O', ..]
            | [b't', b'r', b'u', b'e', ..]
            | [b't', b't', b'c', b'f', ..]
    )
}

/// Carga la primera fuente CJK del sistema que sea legible y válida y la añade
/// como último respaldo de las tres familias (FR-002b). Devuelve `false` sin
/// error si no hay ninguna utilizable: el documento se sigue mostrando y los
/// caracteres CJK caen en el indicador de FR-007.
pub fn load_cjk_fallback(ctx: &egui::Context) -> bool {
    // Una sola carga por proceso: una colección `.ttc` CJK pesa decenas de MB y
    // registrarla en cada documento CJK penalizaría el arranque (FR-013).
    static LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if LOADED.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }

    for (path, index) in cjk_candidates(Platform::current()) {
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(_) => continue,
        };
        if !looks_like_font(&bytes) {
            continue;
        }
        let mut data = egui::FontData::from_owned(bytes);
        data.index = index;

        let mut defs = crate::theme::build_font_definitions();
        defs.font_data
            .insert(crate::theme::CJK_FONT_FAMILY.to_owned(), data.into());
        for family in [
            egui::FontFamily::Proportional,
            egui::FontFamily::Monospace,
            egui::FontFamily::Name(std::sync::Arc::from(crate::theme::BOLD_FONT_FAMILY)),
        ] {
            defs.families
                .entry(family)
                .or_default()
                .push(crate::theme::CJK_FONT_FAMILY.to_owned());
        }
        ctx.set_fonts(defs);
        LOADED.store(true, std::sync::atomic::Ordering::Relaxed);
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn all_available(_: char) -> bool {
        true
    }

    fn none_available(_: char) -> bool {
        false
    }

    #[test]
    fn test_invisible_covers_zero_width_and_controls() {
        for c in [
            '\u{200B}', '\u{200D}', '\u{FE0F}', '\u{FEFF}', '\u{0090}', '\u{0000}',
        ] {
            assert!(is_invisible(c), "{c:?} debería ser invisible");
        }
        for c in ['\t', '\n', 'a', 'é', '⚠', '你'] {
            assert!(!is_invisible(c), "{c:?} no debería ser invisible");
        }
    }

    #[test]
    fn test_substitute_missing_keeps_char_count() {
        let text = "a你b\u{E000}c";
        let out = substitute_missing(text, |c| c != '你' && c != '\u{E000}');
        assert_eq!(out, "a◻b◻c");
        assert_eq!(out.chars().count(), text.chars().count());
    }

    #[test]
    fn test_substitute_missing_leaves_invisible_untouched() {
        let out = substitute_missing("❤\u{FE0F}\u{200D}x", none_available);
        assert_eq!(out, "◻\u{FE0F}\u{200D}◻");
        assert!(!out.contains("◻\u{FE0F}◻"));
    }

    #[test]
    fn test_substitute_missing_noop_when_all_available() {
        let text = "Canción — “citas” €";
        assert_eq!(substitute_missing(text, all_available), text);
    }

    #[test]
    fn test_display_text_is_borrowed_when_nothing_missing() {
        set_missing_chars(HashSet::new());
        let text = "texto latino";
        assert!(matches!(display_text(text), Cow::Borrowed(_)));
    }

    #[test]
    fn test_display_text_substitutes_only_registered_chars() {
        let mut missing = HashSet::new();
        missing.insert('\u{E000}');
        set_missing_chars(missing);
        assert_eq!(display_text("a\u{E000}b").as_ref(), "a◻b");
        assert!(matches!(display_text("todo visible"), Cow::Borrowed(_)));
        set_missing_chars(HashSet::new());
    }

    #[test]
    fn test_display_text_normalizes_variation_selector() {
        // A-48: `✈️` no debe dejar un cuadrado tras el avión.
        set_display_state(HashSet::new(), true);
        assert_eq!(display_text("✈\u{FE0F}").as_ref(), "✈\u{200B}");
        set_display_state(HashSet::new(), false);
    }

    #[test]
    fn test_display_text_keeps_epaint_invisible_untouched() {
        // `epaint` ya dibuja ZWJ con ancho cero: no se reescribe (FR-010).
        set_display_state(HashSet::new(), true);
        assert_eq!(display_text("a\u{200D}b").as_ref(), "a\u{200D}b");
        set_display_state(HashSet::new(), false);
    }

    #[test]
    fn test_needs_zero_width_fix_detects_only_epaint_gaps() {
        let mut selector = HashSet::new();
        selector.insert('\u{FE0F}');
        assert!(needs_zero_width_fix(&selector));

        let mut zwj = HashSet::new();
        zwj.insert('\u{200D}');
        assert!(!needs_zero_width_fix(&zwj), "epaint ya lo dibuja invisible");

        assert!(!needs_zero_width_fix(&HashSet::new()));
    }

    #[test]
    fn test_contains_cjk_detects_each_script() {
        for text in ["你好世界", "こんにちは", "안녕하세요", "、"] {
            assert!(contains_cjk(text), "{text} es CJK");
        }
    }

    #[test]
    fn test_contains_cjk_ignores_latin_and_greek() {
        for text in ["Canción", "Καλημέρα", "Здравствуйте", "→ ┌─┐"] {
            assert!(!contains_cjk(text), "{text} no es CJK");
        }
    }

    #[test]
    fn test_cjk_candidates_are_platform_scoped() {
        let win = cjk_candidates(Platform::Windows);
        assert_eq!(win.len(), 3);
        assert!(win
            .iter()
            .all(|(p, i)| p.to_string_lossy().contains("Fonts") && *i == 0));
        // En Linux y «otros» solo se listan fuentes existentes (posiblemente 0),
        // con el peso normal primero.
        let linux = cjk_candidates(Platform::Linux);
        assert!(linux.iter().all(|(p, _)| p.is_absolute()));
        if let (Some(first), Some(last)) = (linux.first(), linux.last()) {
            let name = |p: &PathBuf| p.to_string_lossy().to_lowercase();
            assert!(!name(&last.0).contains("regular") || name(&first.0).contains("regular"));
        }
    }

    #[test]
    fn test_looks_like_font_rejects_garbage() {
        assert!(looks_like_font(&[0x00, 0x01, 0x00, 0x00, 0x00]));
        assert!(looks_like_font(b"OTTO...."));
        assert!(looks_like_font(b"ttcf...."));
        assert!(!looks_like_font(b""));
        assert!(!looks_like_font(b"not a font"));
    }

    // -----------------------------------------------------------------------
    // Secuencias compuestas — feature `010` (V1–V6)
    // -----------------------------------------------------------------------

    #[test]
    fn test_flag_sequence_becomes_single_flag_glyph() {
        // V1/V2: 🇪🇸 (2 indicadores regionales) → 🏴 + U+200B, misma longitud.
        let src = "a\u{1F1EA}\u{1F1F8}b";
        let out = display_text(src);
        assert_eq!(out.as_ref(), "a\u{1F3F4}\u{200B}b");
        assert_eq!(out.chars().count(), src.chars().count(), "I1");
    }

    #[test]
    fn test_skin_tone_modifier_becomes_base_emoji() {
        // V1/V2: 👍🏽 → 👍 + U+200B.
        let src = "x\u{1F44D}\u{1F3FD}y";
        let out = display_text(src);
        assert_eq!(out.as_ref(), "x\u{1F44D}\u{200B}y");
        assert_eq!(out.chars().count(), src.chars().count(), "I1");
    }

    #[test]
    fn test_joined_sequence_becomes_first_component() {
        // V1/V2: 👨‍👩‍👧 (3 componentes + 2 ZWJ) → 👨 + 4×U+200B.
        let src = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
        let out = display_text(src);
        assert_eq!(out.as_ref(), "\u{1F468}\u{200B}\u{200B}\u{200B}\u{200B}");
        assert_eq!(out.chars().count(), src.chars().count(), "I1");
    }

    #[test]
    fn test_joined_sequence_with_tones_keeps_first_component() {
        // 👨🏽‍👩🏽‍👧🏽 → primer componente + resto U+200B.
        let src = "\u{1F468}\u{1F3FD}\u{200D}\u{1F469}\u{1F3FD}\u{200D}\u{1F467}\u{1F3FD}";
        let out = display_text(src);
        assert_eq!(out.chars().count(), src.chars().count(), "I1");
        assert_eq!(out.chars().next().unwrap(), '\u{1F468}');
        assert!(out.chars().skip(1).all(|c| c == '\u{200B}'));
    }

    #[test]
    fn test_incomplete_sequences_are_untouched() {
        // V3: modificador suelto, indicador regional suelto y ZWJ colgante.
        for src in ["a\u{1F3FD}b", "a\u{1F1EA}b", "a\u{200D}"] {
            assert!(!has_composite_sequence(src), "{src:?}");
        }
    }

    #[test]
    fn test_zwj_between_letters_is_not_a_composite() {
        // Las uniones que no son emoji no se transforman (letras < U+2190).
        let src = "a\u{200D}b";
        assert!(!has_composite_sequence(src));
    }

    #[test]
    fn test_variation_selector_only_text_is_not_composite() {
        // V4: ✈️ no es secuencia compuesta (lo normaliza A-48, no R1).
        assert!(!has_composite_sequence("\u{2708}\u{FE0F}"));
    }

    #[test]
    fn test_plain_text_stays_borrowed() {
        // V6: sin nada que reescribir, `Cow::Borrowed` (sin copia).
        assert!(matches!(display_text("texto plano 123"), Cow::Borrowed(_)));
    }

    #[test]
    fn test_copy_registry_maps_back_to_source() {
        // V7/V8: la copia del texto de dibujo vuelve al texto fuente.
        clear_copy_registry();
        let src = "a\u{1F1EA}\u{1F1F8}b";
        let display = display_text(src).to_string();
        register_copy_pair(&display, src);
        assert_eq!(
            map_copied_text("\u{1F3F4}\u{200B}").as_deref(),
            Some("\u{1F1EA}\u{1F1F8}"),
        );
        assert_eq!(map_copied_text(&display).as_deref(), Some(src));
        // V8: lo que no procede de un nodo reescrito no se toca.
        assert_eq!(map_copied_text("otro texto"), None);
        clear_copy_registry();
    }

    #[test]
    fn test_line_breaks_are_never_substituted_by_replacement_char() {
        // A-69 / FR-001 / FR-002: los saltos de línea `\n` y `\r` son
        // estructurales; jamás se sustituyen por `◻` aunque figuren en `MISSING`.
        assert!(is_line_break('\n'));
        assert!(is_line_break('\r'));
        assert!(!is_line_break('\t'));
        assert!(!is_line_break('a'));

        // `is_invisible` conserva su contrato previo (`!is_invisible('\n')`).
        assert!(!is_invisible('\n'));

        assert_eq!(substitute_missing("a\nb", |c| c != '\n'), "a\nb");
        assert_eq!(substitute_missing("\n\r", |_| false), "\n\r");

        let mut missing = HashSet::new();
        missing.insert('\n');
        set_missing_chars(missing);
        assert!(matches!(display_text("l1\nl2"), Cow::Borrowed("l1\nl2")));
        assert_eq!(display_text("l1\nl2").as_ref(), "l1\nl2");
        set_missing_chars(HashSet::new());
    }
}
