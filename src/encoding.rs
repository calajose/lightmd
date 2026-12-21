//! Codificación de ficheros (A-04 / FR-004; feature `011` US5-AC2).
//!
//! Detección de BOM UTF-16LE/BE, UTF-8 válido, heurística UTF-16 sin BOM y
//! fallback Latin-1 / Windows-1252. Sin dependencias de interfaz: lógica pura
//! expuesta en `lib.rs` (`lightmd::encoding`).

/// Descodifica UTF-16LE/BE ya separado de su BOM (A-04 / FR-004).
fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| {
            if little_endian {
                u16::from_le_bytes(*c)
            } else {
                u16::from_be_bytes(*c)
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
