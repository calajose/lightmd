//! Detección de tema del sistema y paletas de color claro/oscuro para egui.

use egui::Color32;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub bg: Color32,
    pub surface_bg: Color32,
    pub fg: Color32,
    pub muted_fg: Color32,
    pub link_fg: Color32,
    pub code_bg: Color32,
    pub code_header_bg: Color32,
    pub code_border: Color32,
    pub inline_code_fg: Color32,
    pub inline_code_bg: Color32,
    pub quote_bg: Color32,
    pub quote_bar: Color32,
    pub table_header_bg: Color32,
    pub table_row_even_bg: Color32,
    pub table_row_odd_bg: Color32,
    pub table_border: Color32,
    pub search_bg: Color32,
    pub search_current_bg: Color32,
    pub search_fg: Color32,
    pub syntax_keyword: Color32,
    pub syntax_type: Color32,
    pub syntax_function: Color32,
    pub syntax_string: Color32,
    pub syntax_number: Color32,
    pub syntax_comment: Color32,
    pub syntax_operator: Color32,
    pub syntax_punctuation: Color32,
    /// Rojo de líneas eliminadas en bloques `diff`/`patch` (FR-005 / A-78).
    pub syntax_diff_removed: Color32,
}

impl ThemePalette {
    /// Indica si esta paleta corresponde al modo oscuro.
    pub fn is_dark(&self) -> bool {
        self.bg.r() < 128
    }

    pub fn dark() -> Self {
        Self {
            bg: Color32::from_rgb(0x1e, 0x1f, 0x22),
            surface_bg: Color32::from_rgb(0x26, 0x28, 0x2c),
            fg: Color32::from_rgb(0xe8, 0xea, 0xed),
            muted_fg: Color32::from_rgb(0x9a, 0xa0, 0xa6),
            link_fg: Color32::from_rgb(0x8a, 0xb4, 0xf8),
            code_bg: Color32::from_rgb(0x28, 0x2a, 0x30),
            code_header_bg: Color32::from_rgb(0x32, 0x35, 0x3d),
            code_border: Color32::from_rgb(0x42, 0x46, 0x51),
            inline_code_fg: Color32::from_rgb(0x7d, 0xd3, 0xfc),
            inline_code_bg: Color32::from_rgb(0x2d, 0x32, 0x3b),
            quote_bg: Color32::from_rgb(0x25, 0x28, 0x2e),
            quote_bar: Color32::from_rgb(0x58, 0xa6, 0xff),
            table_header_bg: Color32::from_rgb(0x32, 0x36, 0x3f),
            table_row_even_bg: Color32::from_rgb(0x24, 0x26, 0x2b),
            table_row_odd_bg: Color32::from_rgb(0x2b, 0x2e, 0x34),
            table_border: Color32::from_rgb(0x48, 0x4d, 0x58),
            search_bg: Color32::from_rgb(0xff, 0xd5, 0x4f),
            search_current_bg: Color32::from_rgb(0xff, 0x98, 0x00),
            search_fg: Color32::from_rgb(0x11, 0x11, 0x11),
            syntax_keyword: Color32::from_rgb(0xc5, 0x8a, 0xff),
            syntax_type: Color32::from_rgb(0x7f, 0xd1, 0xff),
            syntax_function: Color32::from_rgb(0x82, 0xaa, 0xff),
            syntax_string: Color32::from_rgb(0xa8, 0xd1, 0x8a),
            syntax_number: Color32::from_rgb(0xf5, 0xa6, 0x7a),
            syntax_comment: Color32::from_rgb(0x8b, 0x94, 0x9e),
            syntax_operator: Color32::from_rgb(0xd4, 0xb0, 0xff),
            syntax_punctuation: Color32::from_rgb(0xbf, 0xc7, 0xd1),
            syntax_diff_removed: Color32::from_rgb(0xff, 0x6b, 0x6b),
        }
    }

    pub fn light() -> Self {
        Self {
            bg: Color32::from_rgb(0xff, 0xff, 0xff),
            surface_bg: Color32::from_rgb(0xf4, 0xf6, 0xf8),
            fg: Color32::from_rgb(0x1f, 0x23, 0x28),
            muted_fg: Color32::from_rgb(0x59, 0x63, 0x6e),
            link_fg: Color32::from_rgb(0x09, 0x69, 0xda),
            code_bg: Color32::from_rgb(0xf6, 0xf8, 0xfa),
            code_header_bg: Color32::from_rgb(0xe6, 0xea, 0xef),
            code_border: Color32::from_rgb(0xd0, 0xd7, 0xde),
            inline_code_fg: Color32::from_rgb(0x0f, 0x76, 0x6e),
            inline_code_bg: Color32::from_rgb(0xea, 0xef, 0xf5),
            quote_bg: Color32::from_rgb(0xf6, 0xf8, 0xfa),
            quote_bar: Color32::from_rgb(0x09, 0x69, 0xda),
            table_header_bg: Color32::from_rgb(0xe2, 0xe8, 0xf0),
            table_row_even_bg: Color32::from_rgb(0xff, 0xff, 0xff),
            table_row_odd_bg: Color32::from_rgb(0xf4, 0xf7, 0xfa),
            table_border: Color32::from_rgb(0xcb, 0xd5, 0xe1),
            search_bg: Color32::from_rgb(0xff, 0xd5, 0x4f),
            search_current_bg: Color32::from_rgb(0xff, 0x98, 0x00),
            search_fg: Color32::from_rgb(0x00, 0x00, 0x00),
            syntax_keyword: Color32::from_rgb(0x7a, 0x1f, 0x8a),
            syntax_type: Color32::from_rgb(0x0b, 0x60, 0x8a),
            syntax_function: Color32::from_rgb(0x1a, 0x4f, 0x9e),
            syntax_string: Color32::from_rgb(0x2e, 0x6f, 0x2e),
            syntax_number: Color32::from_rgb(0x9a, 0x4b, 0x00),
            syntax_comment: Color32::from_rgb(0x6a, 0x73, 0x7d),
            syntax_operator: Color32::from_rgb(0x5a, 0x3a, 0x8a),
            syntax_punctuation: Color32::from_rgb(0x4a, 0x53, 0x5d),
            syntax_diff_removed: Color32::from_rgb(0xb3, 0x24, 0x24),
        }
    }
}

/// Colores de acento (barra lateral y título) y fondo suave para un *callout*
/// de Obsidian en tema claro u oscuro (`data-model.md` §3.3 `callout_colors`, FR-012).
pub fn callout_colors(
    kind: &crate::callout::CalloutKind,
    dark_mode: bool,
    _palette: &ThemePalette,
) -> (Color32, Color32) {
    use crate::callout::CalloutKind;
    if dark_mode {
        match kind {
            CalloutKind::Note | CalloutKind::Quote | CalloutKind::Custom(_) => (
                Color32::from_rgb(0xb4, 0xc2, 0xd4),
                Color32::from_rgb(0x23, 0x26, 0x2e),
            ),
            CalloutKind::Info => (
                Color32::from_rgb(0x79, 0xc0, 0xff),
                Color32::from_rgb(0x1d, 0x27, 0x35),
            ),
            CalloutKind::Tip | CalloutKind::Success => (
                Color32::from_rgb(0x56, 0xd4, 0xa0),
                Color32::from_rgb(0x1a, 0x2b, 0x26),
            ),
            CalloutKind::Important | CalloutKind::Example => (
                Color32::from_rgb(0xd2, 0xa8, 0xff),
                Color32::from_rgb(0x28, 0x21, 0x36),
            ),
            CalloutKind::Warning => (
                Color32::from_rgb(0xf0, 0xb4, 0x5a),
                Color32::from_rgb(0x2d, 0x26, 0x1d),
            ),
            CalloutKind::Danger => (
                Color32::from_rgb(0xff, 0x94, 0x92),
                Color32::from_rgb(0x31, 0x1f, 0x22),
            ),
            CalloutKind::Question => (
                Color32::from_rgb(0xa5, 0xb4, 0xfc),
                Color32::from_rgb(0x21, 0x24, 0x3a),
            ),
        }
    } else {
        match kind {
            CalloutKind::Note | CalloutKind::Quote | CalloutKind::Custom(_) => (
                Color32::from_rgb(0x3b, 0x4a, 0x5e),
                Color32::from_rgb(0xf3, 0xf5, 0xf8),
            ),
            CalloutKind::Info => (
                Color32::from_rgb(0x05, 0x50, 0xae),
                Color32::from_rgb(0xef, 0xf6, 0xff),
            ),
            CalloutKind::Tip | CalloutKind::Success => (
                Color32::from_rgb(0x0f, 0x6e, 0x56),
                Color32::from_rgb(0xee, 0xf9, 0xf4),
            ),
            CalloutKind::Important | CalloutKind::Example => (
                Color32::from_rgb(0x6f, 0x42, 0xc1),
                Color32::from_rgb(0xf6, 0xf2, 0xfc),
            ),
            CalloutKind::Warning => (
                Color32::from_rgb(0x8a, 0x4b, 0x08),
                Color32::from_rgb(0xfe, 0xf7, 0xec),
            ),
            CalloutKind::Danger => (
                Color32::from_rgb(0xb4, 0x23, 0x18),
                Color32::from_rgb(0xfe, 0xf2, 0xf2),
            ),
            CalloutKind::Question => (
                Color32::from_rgb(0x43, 0x38, 0xca),
                Color32::from_rgb(0xf2, 0xf4, 0xff),
            ),
        }
    }
}

pub fn apply_egui_theme(ctx: &egui::Context, dark_mode: bool) -> ThemePalette {
    let palette = if dark_mode {
        ThemePalette::dark()
    } else {
        ThemePalette::light()
    };

    let mut visuals = if dark_mode {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.panel_fill = palette.bg;
    visuals.window_fill = palette.surface_bg;
    visuals.faint_bg_color = palette.table_row_odd_bg;
    visuals.extreme_bg_color = palette.code_bg;
    visuals.hyperlink_color = palette.link_fg;
    visuals.override_text_color = Some(palette.fg);

    ctx.set_visuals(visuals);
    palette
}

/// Nombre de la familia de negrita embebida en el binario (A-14 / FR-014).
pub const BOLD_FONT_FAMILY: &str = "lightmd-bold";

/// Open Sans Bold (SIL OFL 1.1 — véase `resources/lightmd-bold-OFL.txt`).
/// Es un recurso, no una dependencia: no requiere aprobación de principio IV.
const BOLD_FONT_TTF: &[u8] = include_bytes!("../resources/lightmd-bold.ttf");

/// Fuentes por defecto de `egui` (`epaint-0.31.1/src/text/fonts.rs::L323-L343`)
/// usadas como respaldo.
pub const FALLBACK_FONTS: [&str; 4] = [
    "Ubuntu-Light",
    "NotoEmoji-Regular",
    "emoji-icon-font",
    "Hack",
];

/// Noto Emoji monocroma (SIL OFL 1.1 — véase `resources/lightmd-emoji-OFL.txt`).
/// Cubre 1512 puntos de código frente a los 887 del subconjunto de `egui`, que no
/// incluye emojis posteriores a 2016 como `🧡` (U+1F9E1) o `🦐` (U+1F990) (A-47).
const EMOJI_FONT_TTF: &[u8] = include_bytes!("../resources/lightmd-emoji.ttf");

/// Nombre de la fuente de emoji incluida en el binario.
pub const EMOJI_FONT_FAMILY: &str = "lightmd-emoji";

/// Nombre de la fuente CJK cargada en tiempo de ejecución (FR-002b).
pub const CJK_FONT_FAMILY: &str = "lightmd-cjk";

/// Definiciones de fuente del visor: las de `egui` más la negrita embebida.
///
/// - La familia de negrita incluye los mismos respaldos que la proporcional más
///   `Hack`; antes solo contenía Open Sans Bold, que no cubre `⚠` (U+26A0) ni
///   `◻` (U+25FB), de donde salía el `??` de A-46.
/// - `Hack` se añade al final de la proporcional porque es la única fuente
///   incluida que cubre el acento combinante `U+0301` (FR-009).
pub fn build_font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        BOLD_FONT_FAMILY.to_owned(),
        egui::FontData::from_static(BOLD_FONT_TTF).into(),
    );
    fonts.font_data.insert(
        EMOJI_FONT_FAMILY.to_owned(),
        egui::FontData::from_static(EMOJI_FONT_TTF).into(),
    );

    let mut bold = vec![BOLD_FONT_FAMILY.to_owned()];
    bold.extend(FALLBACK_FONTS.iter().map(|name| (*name).to_owned()));
    bold.push(EMOJI_FONT_FAMILY.to_owned());
    fonts.families.insert(
        egui::FontFamily::Name(std::sync::Arc::from(BOLD_FONT_FAMILY)),
        bold,
    );

    // La fuente de emoji propia va al final: no altera los caracteres que ya
    // dibujaban las fuentes de egui y solo entra para los que faltaban (A-47).
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        let list = fonts.families.entry(family).or_default();
        if !list.iter().any(|name| name == "Hack") {
            list.push("Hack".to_owned());
        }
        list.push(EMOJI_FONT_FAMILY.to_owned());
    }

    fonts
}

/// Registra las fuentes del visor en egui. Se llama **una sola vez** al
/// arrancar, antes del primer frame, para no invalidar el atlas de fuentes en
/// cada cambio de tema (A-14 / FR-014).
pub fn register_bold_font(ctx: &egui::Context) {
    ctx.set_fonts(build_font_definitions());
}

pub fn detect_system_dark_mode() -> bool {
    if cfg!(target_os = "windows") {
        is_dark_windows()
    } else if cfg!(target_os = "macos") {
        is_dark_macos()
    } else {
        is_dark_linux()
    }
}

fn is_dark_windows() -> bool {
    let output = Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "AppsUseLightTheme",
        ])
        .output();
    if let Ok(out) = output {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
            return text.contains("0x0");
        }
    }
    false
}

fn is_dark_macos() -> bool {
    let output = Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output();
    if let Ok(out) = output {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
            return text.contains("dark");
        }
    }
    false
}

pub fn is_dark_linux() -> bool {
    if let Ok(gtk_theme) = env::var("GTK_THEME") {
        if gtk_theme.to_lowercase().contains("dark") {
            return true;
        }
    }

    for key in ["color-scheme", "gtk-theme"] {
        if let Ok(out) = Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", key])
            .output()
        {
            if out.status.success()
                && String::from_utf8_lossy(&out.stdout)
                    .to_lowercase()
                    .contains("dark")
            {
                return true;
            }
        }
    }

    if let Ok(home) = env::var("HOME") {
        let kde_config = PathBuf::from(home).join(".config").join("kdeglobals");
        if let Ok(content) = fs::read_to_string(kde_config) {
            for line in content.lines() {
                let lower = line.to_lowercase();
                if (lower.contains("colorscheme") || lower.contains("lookandfeelpackage"))
                    && lower.contains("dark")
                {
                    return true;
                }
            }
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_diff_colors_meet_wcag_contrast() {
        // FR-005 / A-78 / data-model.md §3: el rojo de las líneas eliminadas
        // alcanza contraste WCAG ≥ 4,5:1 sobre `code_bg` en ambos temas.
        for (dark_mode, palette) in [(false, ThemePalette::light()), (true, ThemePalette::dark())] {
            let ratio = contrast_ratio(palette.syntax_diff_removed, palette.code_bg);
            assert!(
                ratio >= 4.5,
                "contraste de syntax_diff_removed ({dark_mode}): {ratio:.2}:1"
            );
            // Y el verde de las añadidas (syntax_string) sigue cumpliendo.
            let add_ratio = contrast_ratio(palette.syntax_string, palette.code_bg);
            assert!(
                add_ratio >= 4.5,
                "contraste de syntax_string ({dark_mode}): {add_ratio:.2}:1"
            );
        }
    }

    #[test]
    fn test_palettes_differ() {
        let dark = ThemePalette::dark();
        let light = ThemePalette::light();
        assert_ne!(dark.bg, light.bg);
        assert_ne!(dark.fg, light.fg);
    }

    #[test]
    fn test_bold_font_resource_is_valid_ttf() {
        // A-14 / FR-014: el recurso embebido es un TTF real y su cabecera
        // declara un nombre de familia no vacío.
        assert!(BOLD_FONT_TTF.len() > 1024);
        let sfnt = u32::from_be_bytes(BOLD_FONT_TTF[0..4].try_into().unwrap());
        assert_eq!(sfnt, 0x0001_0000, "no es un TTF/OTF TrueType");
        assert_eq!(BOLD_FONT_FAMILY, "lightmd-bold");
    }

    #[test]
    fn test_register_bold_font_adds_family() {
        // A-14 / FR-014: tras registrar, egui conoce la familia embebida.
        let ctx = egui::Context::default();
        register_bold_font(&ctx);
        // egui sólo materializa las fuentes tras el primer frame.
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label(egui::RichText::new("LightMD").strong());
            });
        });
        let families = ctx.fonts(|f| f.families());
        assert!(
            families.contains(&egui::FontFamily::Name(std::sync::Arc::from(
                BOLD_FONT_FAMILY
            )))
        );

        // Y la familia es utilizable: tiene glifos para texto en negrita.
        let font_id = egui::FontId::new(16.0, egui::FontFamily::Name(BOLD_FONT_FAMILY.into()));
        assert!(ctx.fonts(|f| f.has_glyphs(&font_id, "LightMD áéíóúñ")));
    }

    /// Materializa las fuentes con un frame vacío y devuelve el contexto listo.
    fn ctx_with_fonts() -> egui::Context {
        let ctx = egui::Context::default();
        register_bold_font(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label(egui::RichText::new("x").strong());
            });
        });
        ctx
    }

    #[test]
    fn test_bold_family_has_fallbacks_for_missing_glyphs() {
        // A-46 / FR-011: la negrita debe dibujar `⚠` (solo en NotoEmoji) y el
        // acento combinante (solo en Hack), sin caer en `?` ni en `◻`.
        let ctx = ctx_with_fonts();
        let bold = egui::FontId::new(16.0, egui::FontFamily::Name(BOLD_FONT_FAMILY.into()));
        assert!(
            ctx.fonts(|f| f.has_glyphs(&bold, "⚠")),
            "⚠ debe tener glifo en negrita"
        );
        assert!(
            ctx.fonts(|f| f.has_glyphs(&bold, "\u{0301}")),
            "U+0301 debe tener glifo en negrita"
        );
    }

    #[test]
    fn test_proportional_family_covers_combining_acute() {
        // FR-009: `U+0301` disponible en la proporcional gracias al respaldo Hack.
        // `has_glyphs("◻")` no es comprobable: epaint compara contra el propio
        // glifo de reemplazo y devuelve siempre falso (falso negativo documentado
        // en `epaint-0.31.1/src/text/font.rs::L441`).
        let ctx = ctx_with_fonts();
        let proportional = egui::FontId::proportional(16.0);
        assert!(ctx.fonts(|f| f.has_glyphs(&proportional, "\u{0301}")));
    }

    #[test]
    fn test_bundled_emoji_font_covers_modern_emoji() {
        // A-47: el subconjunto de egui (887 puntos) no incluye `🧡` ni `🦐`;
        // la fuente Noto Emoji monocroma incluida sí.
        let ctx = ctx_with_fonts();
        let proportional = egui::FontId::proportional(16.0);
        assert!(ctx.fonts(|f| f.has_glyphs(&proportional, "🧡🦐")));
        assert!(ctx.fonts(|f| f.has_glyphs(&proportional, "✈⚠❤🎉")));
    }

    #[test]
    fn test_emoji_font_resource_is_valid_ttf() {
        assert!(EMOJI_FONT_TTF.len() > 1024);
        let sfnt = u32::from_be_bytes(EMOJI_FONT_TTF[0..4].try_into().unwrap());
        assert_eq!(sfnt, 0x0001_0000, "no es un TTF/OTF TrueType");
    }

    #[test]
    fn test_monospace_family_covers_box_drawing_and_arrows() {
        // FR-002: caracteres de caja y flechas en bloques de código.
        let ctx = ctx_with_fonts();
        let mono = egui::FontId::monospace(16.0);
        assert!(ctx.fonts(|f| f.has_glyphs(&mono, "→ ⇒ ┌─┐│└─┘ ∑ ≤ ≠")));
    }

    #[test]
    fn test_proportional_family_covers_latin_symbols_and_emoji() {
        // FR-002 / FR-002a: tipografía, griego, cirílico y emojis simples.
        let ctx = ctx_with_fonts();
        let proportional = egui::FontId::proportional(16.0);
        assert!(ctx.fonts(|f| f.has_glyphs(&proportional, "“ ” … — € é")));
        assert!(ctx.fonts(|f| f.has_glyphs(&proportional, "Καλημέρα")));
        assert!(ctx.fonts(|f| f.has_glyphs(&proportional, "Здравствуйте")));
        assert!(ctx.fonts(|f| f.has_glyphs(&proportional, "😀 🚀 ⚠ ❤")));
    }

    fn relative_luminance(c: Color32) -> f64 {
        let lin = |v: u8| -> f64 {
            let s = f64::from(v) / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    }

    fn contrast_ratio(a: Color32, b: Color32) -> f64 {
        let (la, lb) = (relative_luminance(a), relative_luminance(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn test_callout_colors_meet_wcag_contrast_in_light_and_dark_themes() {
        // US4 / FR-012 / data-model.md §3.3: contraste WCAG >= 4,5:1 para título y cuerpo.
        use crate::callout::CalloutKind;
        let kinds = [
            CalloutKind::Note,
            CalloutKind::Info,
            CalloutKind::Tip,
            CalloutKind::Important,
            CalloutKind::Warning,
            CalloutKind::Danger,
            CalloutKind::Success,
            CalloutKind::Question,
            CalloutKind::Example,
            CalloutKind::Quote,
            CalloutKind::Custom("aviso".into()),
        ];
        for (dark_mode, palette) in [(false, ThemePalette::light()), (true, ThemePalette::dark())] {
            for kind in &kinds {
                let (accent, bg) = callout_colors(kind, dark_mode, &palette);
                let title_ratio = contrast_ratio(accent, bg);
                let body_ratio = contrast_ratio(palette.fg, bg);
                assert!(
                    title_ratio >= 4.5,
                    "contraste título insuficiente ({title_ratio:.2}:1) para {kind:?} dark={dark_mode}"
                );
                assert!(
                    body_ratio >= 4.5,
                    "contraste cuerpo insuficiente ({body_ratio:.2}:1) para {kind:?} dark={dark_mode}"
                );
            }
        }
    }
}
