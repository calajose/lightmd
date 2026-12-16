//! Misma visualización con distintas codificaciones (spec 009, US5 / SC-002).

use lightmd::viewer::{decode_file_bytes, WINDOWS_1252_HIGH};

/// Texto representable en Windows-1252 (sin CJK ni emojis).
const SAMPLE: &str = "# Título — “citas” € …\n\nCanción, pingüino y ñandú.\n";

fn utf16(text: &str, little_endian: bool, bom: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if bom {
        if little_endian {
            out.extend_from_slice(&[0xFF, 0xFE]);
        } else {
            out.extend_from_slice(&[0xFE, 0xFF]);
        }
    }
    for unit in text.encode_utf16() {
        if little_endian {
            out.extend_from_slice(&unit.to_le_bytes());
        } else {
            out.extend_from_slice(&unit.to_be_bytes());
        }
    }
    out
}

fn windows_1252(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| {
            let code = c as u32;
            if code < 0x80 || (0xA0..=0xFF).contains(&code) {
                code as u8
            } else {
                let idx = WINDOWS_1252_HIGH
                    .iter()
                    .position(|&t| t == c)
                    .unwrap_or_else(|| panic!("{c:?} no está en Windows-1252"));
                0x80 + idx as u8
            }
        })
        .collect()
}

#[test]
fn sc002_all_encodings_decode_to_the_same_text() {
    let variants = [
        ("utf8", SAMPLE.as_bytes().to_vec()),
        ("utf8+bom", {
            let mut v = vec![0xEF, 0xBB, 0xBF];
            v.extend_from_slice(SAMPLE.as_bytes());
            v
        }),
        ("utf16le+bom", utf16(SAMPLE, true, true)),
        ("utf16be+bom", utf16(SAMPLE, false, true)),
        ("utf16le", utf16(SAMPLE, true, false)),
        ("utf16be", utf16(SAMPLE, false, false)),
        ("windows-1252", windows_1252(SAMPLE)),
    ];

    for (name, bytes) in variants {
        assert_eq!(decode_file_bytes(&bytes), SAMPLE, "variante {name}");
    }
}

#[test]
fn sc002_bom_does_not_leak_into_the_first_line() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(b"# Encabezado\n");
    let text = decode_file_bytes(&bytes);
    assert!(text.starts_with("# Encabezado"));
    assert!(!text.contains('\u{FEFF}'));
}

#[test]
fn windows_1252_unassigned_byte_shows_indicator_not_control() {
    // FR-004 / FR-007: 0x81 no está asignado; nunca debe ser un control.
    let text = decode_file_bytes(b"a\x81b");
    assert_eq!(text, "a◻b");
    assert!(!text.chars().any(|c| ('\u{0080}'..='\u{009F}').contains(&c)));
}

#[test]
fn sc004_isolated_invalid_byte_marks_only_itself() {
    // FR-006: solo el byte dañado se señala.
    let mut bytes = "Canción".as_bytes().to_vec();
    bytes.push(0xFF);
    bytes.extend_from_slice(b" texto");
    let text = decode_file_bytes(&bytes);
    assert_eq!(text, "Canción\u{FFFD} texto");
    assert_eq!(text.matches('\u{FFFD}').count(), 1);
}

#[test]
fn fixture_file_exists_and_covers_scoped_categories() {
    // FR-017: el fixture contiene una sección por categoría dentro de alcance
    // y separa las limitaciones conocidas.
    let text = std::fs::read_to_string("tests/fixtures/unicode.md")
        .expect("tests/fixtures/unicode.md debe existir");
    for heading in [
        "## Latín compuesto",
        "## Latín descompuesto",
        "## Símbolos tipográficos",
        "## Griego",
        "## Cirílico",
        "## CJK",
        "## Símbolos matemáticos y flechas",
        "## Caracteres de caja",
        "## Emojis simples",
        "## Caracteres de ancho cero",
        "## Secuencias compuestas (feature 010 — Opción A)",
        "## Limitaciones conocidas",
    ] {
        assert!(text.contains(heading), "falta la sección {heading}");
    }
    let scoped = text
        .split("## Limitaciones conocidas")
        .next()
        .expect("sección de alcance");
    // Efecto deliberado de la feature `010` sobre FR-017 de `009` (declarado en
    // su spec): las secuencias compuestas dejan de ser limitación y pasan a
    // estar dentro de alcance (SC-001); solo `✘` queda fuera.
    assert!(!scoped.contains('✘'), "las limitaciones van en su sección");
    assert!(
        scoped.contains("👍🏽") && scoped.contains("\u{1F1EA}\u{1F1F8}"),
        "las secuencias compuestas son alcance desde la feature 010"
    );
}
