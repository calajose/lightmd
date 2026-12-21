//! Cobertura de glifos de las familias de fuentes del visor (spec 009).
//!
//! Pruebas 100 % headless: solo construyen un `egui::Context` y consultan
//! `has_glyphs`. No abren ventana ni servidor gráfico.

use std::sync::Arc;

use lightmd::theme::{register_bold_font, BOLD_FONT_FAMILY};
use lightmd::viewer::MAX_TABLE_ROWS;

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

fn bold() -> egui::FontId {
    egui::FontId::new(16.0, egui::FontFamily::Name(Arc::from(BOLD_FONT_FAMILY)))
}

fn has(ctx: &egui::Context, font: &egui::FontId, text: &str) -> bool {
    ctx.fonts(|f| f.has_glyphs(font, text))
}

#[test]
fn us1_proportional_covers_latin_and_typographic_symbols() {
    // FR-002: la familia proporcional dibuja `“ ” … — €` y acentos.
    // `data-model.md`: `CoberturaDeGlifos.familia` = `Proportional`.
    let ctx = ctx_with_fonts();
    let proportional = egui::FontId::proportional(16.0);
    assert!(has(&ctx, &proportional, "“ ” … — € £ © ® ™"));
    assert!(has(&ctx, &proportional, "Árbol cañón pingüino ñandú"));
}

#[test]
fn us1_decomposed_and_composed_accents_are_drawable() {
    // FR-009: `é` compuesta y `e` + U+0301 descompuesta tienen glifo.
    let ctx = ctx_with_fonts();
    let proportional = egui::FontId::proportional(16.0);
    assert!(has(&ctx, &proportional, "é"));
    assert!(has(&ctx, &proportional, "e\u{0301}"));
    // Y en negrita, donde antes no había respaldos (A-46).
    assert!(has(&ctx, &bold(), "e\u{0301}"));
}

#[test]
fn us2_proportional_covers_greek_and_cyrillic_without_system_fonts() {
    // FR-002: griego y cirílico con las fuentes incluidas.
    let ctx = ctx_with_fonts();
    let proportional = egui::FontId::proportional(16.0);
    assert!(has(&ctx, &proportional, "Καλημέρα"));
    assert!(has(&ctx, &proportional, "Здравствуйте"));
}

#[test]
fn us2_cjk_is_not_covered_by_bundled_fonts() {
    // FR-002b: CJK exige una fuente del sistema; sin ella se aplica FR-007.
    // Esta prueba documenta que las fuentes incluidas no bastan.
    let ctx = ctx_with_fonts();
    let proportional = egui::FontId::proportional(16.0);
    assert!(!has(&ctx, &proportional, "你"));
    assert!(!has(&ctx, &proportional, "こ"));
    assert!(!has(&ctx, &proportional, "가"));
}

#[test]
fn us3_monospace_covers_box_drawing_math_and_arrows() {
    // FR-002: caracteres de caja, flechas y operadores en bloques de código.
    // `data-model.md`: `CoberturaDeGlifos.familia` = `Monospace`.
    let ctx = ctx_with_fonts();
    let mono = egui::FontId::monospace(16.0);
    assert!(has(&ctx, &mono, "┌─┐│└─┘├┤┬┴┼"));
    assert!(has(&ctx, &mono, "→ ⇒ ≤ ≥ ≠ ≈ ∑ ∏ ∞"));
    assert!(has(&ctx, &mono, "✔"));
}

#[test]
fn us4_proportional_covers_simple_emoji() {
    // FR-002a: emojis simples con las fuentes incluidas.
    // `data-model.md`: `CoberturaDeGlifos.familia` = `Proportional`.
    let ctx = ctx_with_fonts();
    let proportional = egui::FontId::proportional(16.0);
    assert!(has(&ctx, &proportional, "😀🚀⚠❤🎉👍📄🔧✅"));
    // A-47: emojis posteriores a 2016 ausentes del subconjunto de egui.
    assert!(has(&ctx, &proportional, "🧡🦐"));
    // A-48: el avión con selector de variación deja de dibujar un cuadrado.
    assert!(has(&ctx, &proportional, "✈"));
}

#[test]
fn us4_regional_indicators_have_glyphs() {
    // FR-008: cada indicador regional tiene glifo. Desde la feature `010` la
    // bandera se representa con la forma simplificada 🏴 (Opción A).
    let ctx = ctx_with_fonts();
    let proportional = egui::FontId::proportional(16.0);
    assert!(has(&ctx, &proportional, "\u{1F1EA}"));
    assert!(has(&ctx, &proportional, "\u{1F1F8}"));
    assert!(
        has(&ctx, &proportional, "\u{1F3F4}"),
        "glifo simplificado de bandera"
    );
}

#[test]
fn us5_fixture_composites_render_as_single_units() {
    // Feature `010` / FR-001 (C1.1–C1.3): las secuencias compuestas del
    // fixture se dibujan como una única forma simplificada, conservando la
    // longitud en caracteres para búsqueda y copia (FR-002, FR-003).
    use lightmd::fonts::{display_text, has_composite_sequence};

    let fixture = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/unicode.md"
    ))
    .expect("fixture de Unicode");
    for needle in [
        "\u{1F44D}\u{1F3FD}",
        "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
        "\u{1F1EA}\u{1F1F8}",
    ] {
        assert!(fixture.contains(needle), "falta la secuencia {needle:?}");
    }
    assert!(has_composite_sequence(&fixture));

    assert_eq!(
        display_text("\u{1F1EA}\u{1F1F8}").as_ref(),
        "\u{1F3F4}\u{200B}"
    );
    assert_eq!(
        display_text("\u{1F44D}\u{1F3FD}").as_ref(),
        "\u{1F44D}\u{200B}"
    );
    assert_eq!(
        display_text("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}").as_ref(),
        "\u{1F468}\u{200B}\u{200B}\u{200B}\u{200B}"
    );
}

#[test]
fn theme_constants_and_viewer_limits_stay_stable() {
    // Guardia de regresión: la spec 009 no cambia los topes existentes.
    assert_eq!(MAX_TABLE_ROWS, 500);
    assert_eq!(BOLD_FONT_FAMILY, "lightmd-bold");
}
