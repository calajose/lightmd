//! Conformidad del parser sobre el corpus curado (T012, T067).

mod common;

use lightmd::parser::parse_markdown;
use std::fs;

#[test]
fn named_fixtures_match_their_expected_files() {
    let mut failures = Vec::new();
    let mut total = 0usize;

    for path in common::fixture_paths() {
        if path.file_name().and_then(|name| name.to_str()) == Some("corpus.md") {
            continue;
        }
        total += 1;
        failures.extend(common::check_fixture(&path));
    }

    assert!(total >= 7, "se esperaban al menos 7 fixtures, hay {total}");
    assert!(
        failures.is_empty(),
        "{}",
        failures.join("\n\n")
    );
}

#[test]
fn corpus_reaches_95_percent_and_all_p1() {
    let cases = common::corpus_cases();
    assert!(
        cases.len() >= 150,
        "el corpus debe tener ≥150 casos, tiene {}",
        cases.len()
    );

    let mut failures = Vec::new();
    let mut passed = 0usize;
    let mut p1_total = 0usize;
    let mut p1_passed = 0usize;

    for (id, priority, markdown, expected) in &cases {
        let blocks = parse_markdown(markdown);
        let actual = common::visible_text(&blocks);
        let ok = actual == *expected;
        if priority == "P1" {
            p1_total += 1;
            if ok {
                p1_passed += 1;
            }
        }
        if ok {
            passed += 1;
        } else {
            failures.push(format!(
                "caso {id} ({priority}):\n--- esperado ---\n{expected}\n--- obtenido ---\n{actual}"
            ));
        }
    }

    assert_eq!(
        p1_passed, p1_total,
        "todos los casos P1 deben pasar:\n{}",
        failures.join("\n\n")
    );

    let ratio = passed as f64 / cases.len() as f64;
    assert!(
        ratio >= 0.95,
        "conformidad {:.2}% < 95%; fallos:\n{}",
        ratio * 100.0,
        failures.join("\n\n")
    );
}

#[test]
fn parsing_and_searching_never_write_files() {
    // SC-008: abrir y buscar no modifica el documento ni ningún fixture.
    for path in common::fixture_paths() {
        let before = fs::read(&path).expect("fixture legible");
        let markdown = String::from_utf8(before.clone()).expect("UTF-8");
        let blocks = parse_markdown(&markdown);
        let _index: String = blocks
            .iter()
            .map(|block| block.searchable_text())
            .collect::<Vec<_>>()
            .join("\n");
        let after = fs::read(&path).expect("fixture legible tras parsear");
        assert_eq!(before, after, "{} cambió durante el parseo", path.display());
    }
}
