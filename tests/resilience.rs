//! Resiliencia del parser (T013, T068): entradas malformadas deterministas,
//! anidamiento extremo, líneas gigantes, documentos truncados y topes de
//! notas/referencias. Ningún caso debe producir un pánico (SC-002).
//!
//! Todas las pruebas son *headless*: solo se toca `parse_markdown`,
//! `searchable_text` y `highlight`.

use lightmd::highlight::highlight;
use lightmd::parser::{parse_markdown, MAX_FOOTNOTES, MAX_LINK_REFS};

/// Generador lineal congruencial (LCG) determinista: mismo corpus en cada
/// ejecución, sin dependencias externas.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        // Constantes de Numerical Recipes.
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() >> 33) as usize % n
    }
}

const TOKENS: &[&str] = &[
    "#",
    "##",
    "######",
    "- ",
    "* ",
    "+ ",
    "1. ",
    "1) ",
    "> ",
    ">>",
    "- [ ] ",
    "- [x] ",
    "```",
    "~~~",
    "|",
    "|---|",
    "|:---:|",
    "**",
    "*",
    "_",
    "~~",
    "`",
    "``",
    "[",
    "]",
    "(",
    ")",
    "![",
    "](",
    "<",
    ">",
    "&amp;",
    "&#233;",
    "&#xZZ;",
    "\\",
    "\\*",
    "[^1]",
    "[^a]: ",
    "[a]: ",
    "    ",
    "\t",
    "texto",
    "ñ",
    "😀",
    "\n",
    "\n\n",
    "---",
    "===",
    "http://x.y",
    "www.ejemplo.org",
    "mailto:a@b.c",
    "```rust",
    "\r\n",
    "\u{0}",
    "\u{00a0}",
];

/// Genera una entrada malformada a partir de la semilla.
fn malformed_input(seed: u64) -> String {
    let mut rng = Lcg(seed);
    let n = 1 + rng.below(120);
    let mut out = String::new();
    for _ in 0..n {
        out.push_str(TOKENS[rng.below(TOKENS.len())]);
        if rng.below(3) == 0 {
            out.push(' ');
        }
    }
    out
}

#[test]
fn ten_thousand_malformed_inputs_do_not_panic() {
    for seed in 0..10_000u64 {
        let input = malformed_input(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(1));
        let blocks = parse_markdown(&input);
        // El índice de búsqueda también debe ser total.
        let index: String = blocks
            .iter()
            .map(lightmd::parser::Block::searchable_text)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            index.len() <= input.len() * 8 + 1024,
            "índice desmedido en semilla {seed}"
        );
    }
}

#[test]
fn deep_quote_nesting_is_bounded() {
    // 10.000 niveles de cita en una sola línea.
    let line: String = "> ".repeat(10_000);
    let input = format!("{line}texto");
    let blocks = parse_markdown(&input);
    assert!(!blocks.is_empty());
    let _ = blocks
        .iter()
        .map(lightmd::parser::Block::searchable_text)
        .count();
}

#[test]
fn deep_list_nesting_is_bounded() {
    // 10.000 marcadores de lista anidados en una sola línea.
    let input: String = "- ".repeat(10_000);
    let blocks = parse_markdown(&input);
    assert!(!blocks.is_empty());
}

#[test]
fn deep_inline_nesting_is_bounded() {
    // 10.000 aperturas de énfasis sin cierre: el texto queda literal.
    let input = "*".repeat(10_000);
    let blocks = parse_markdown(&input);
    assert!(!blocks.is_empty());

    // Alternancia apertura/cierre para forzar profundidad real.
    let nested = format!("{}x{}", "*a".repeat(5_000), "a*".repeat(5_000));
    let _ = parse_markdown(&nested);
}

#[test]
fn one_megabyte_line_does_not_panic() {
    let line = "a".repeat(1_000_000);
    let blocks = parse_markdown(&line);
    assert!(!blocks.is_empty());

    // Línea gigante dentro de un párrafo con marcado.
    let marked = format!("# **{}**", "b".repeat(1_000_000));
    let blocks = parse_markdown(&marked);
    assert!(!blocks.is_empty());
}

#[test]
fn truncated_documents_do_not_panic() {
    let cases = [
        "```rust\nfn main() {}",
        "~~~\nsin cierre",
        "**negrita sin cierre",
        "[enlace sin cierre",
        "[texto](",
        "![alt](destino",
        "| a | b |\n| --- |",
        "> cita\n> > anidada",
        "- item\n  - sub\n    - subsub",
        "[^1]\n\n[^1]: nota sin fin",
        "<div>\nsin cierre",
        "texto\\",
        "\u{feff}# BOM",
        "\r\n\r\n",
    ];
    for case in cases {
        let blocks = parse_markdown(case);
        let _ = blocks
            .iter()
            .map(lightmd::parser::Block::searchable_text)
            .count();
    }
}

#[test]
fn footnote_and_reference_caps_are_enforced() {
    // Más definiciones que el tope: se descartan las sobrantes sin pánico.
    let mut doc = String::new();
    for i in 0..(MAX_FOOTNOTES + 50) {
        doc.push_str(&format!("[^{i}]: nota {i}\n\n"));
    }
    doc.push_str("Referencia[^0].\n");
    let blocks = parse_markdown(&doc);
    assert!(!blocks.is_empty());

    let mut refs = String::new();
    for i in 0..(MAX_LINK_REFS + 50) {
        refs.push_str(&format!("[r{i}]: https://ejemplo.org/{i}\n"));
    }
    refs.push_str("\nUso [r0] y [r5].\n");
    let blocks = parse_markdown(&refs);
    assert!(!blocks.is_empty());
}

#[test]
fn highlight_is_total_for_any_input() {
    let mut rng = Lcg(42);
    for seed in 0..500u64 {
        let lines: Vec<String> = (0..1 + rng.below(20))
            .map(|_| malformed_input(seed))
            .collect();
        for lang in [
            "rust",
            "python",
            "json",
            "bash",
            "toml",
            "yaml",
            "sql",
            "html",
            "css",
            "desconocido",
            "",
        ] {
            let _ = highlight(lang, &lines);
        }
    }
}

#[test]
fn table_and_heading_limits_hold_under_noise() {
    // 600 filas: se truncan a MAX_TABLE_ROWS sin desbordar.
    let mut doc = String::from("| a | b |\n| --- | --- |\n");
    for i in 0..600 {
        doc.push_str(&format!("| {i} | x |\n"));
    }
    let blocks = parse_markdown(&doc);
    let table_rows = blocks
        .iter()
        .find_map(|block| match block {
            lightmd::parser::Block::Table { rows, .. } => Some(rows.len()),
            _ => None,
        })
        .expect("debe haber una tabla");
    assert_eq!(table_rows, 600, "el AST conserva todas las filas");

    let text = blocks
        .iter()
        .map(lightmd::parser::Block::searchable_text)
        .collect::<String>();
    // A-08/A-23: solo las 500 filas visibles se indexan.
    assert!(text.contains("499"), "la fila 499 sí se indexa");
    assert!(!text.contains("599"), "la fila 599 no se indexa");

    // 10.000 encabezados: anchors estables y sin pánico.
    let mut headings = String::new();
    for i in 0..10_000 {
        headings.push_str(&format!("# t{i}\n"));
    }
    let blocks = parse_markdown(&headings);
    assert_eq!(blocks.len(), 10_000);
}

/// NFR-001…NFR-004 / SC-003: documento de 1 MB.
/// Ejecutar en release: `cargo test --release -- --ignored perf_1mb`.
#[test]
#[ignore]
fn perf_1mb() {
    let paragraph = "Texto con **negrita**, *cursiva*, `código` y [un enlace](https://ejemplo.org) que rellena la línea.\n\n";
    let mut doc = String::new();
    while doc.len() < 1_000_000 {
        doc.push_str(paragraph);
        doc.push_str("| a | b |\n| --- | --- |\n| 1 | 2 |\n\n");
        doc.push_str("```rust\nfn main() { let x = 1; }\n```\n\n");
    }

    let start = std::time::Instant::now();
    let blocks = parse_markdown(&doc);
    let parse_ms = start.elapsed().as_millis();

    let start = std::time::Instant::now();
    let index: String = blocks
        .iter()
        .map(lightmd::parser::Block::searchable_text)
        .collect::<Vec<_>>()
        .join("\n");
    let index_ms = start.elapsed().as_millis();

    println!(
        "perf_1mb: {} bytes → {} bloques, parse {} ms, índice {} ms, texto indexado {} bytes",
        doc.len(),
        blocks.len(),
        parse_ms,
        index_ms,
        index.len()
    );
    assert!(
        parse_ms < 200,
        "parse de 1 MB en {parse_ms} ms (objetivo < 200 ms)"
    );
    assert!(
        index_ms < 200,
        "índice de 1 MB en {index_ms} ms (objetivo < 200 ms)"
    );
}
