//! Reconocimiento de frontmatter YAML inicial sin dependencias externas (`012`, FR-011).

/// Entrada clave–valor extraída de un bloque de frontmatter YAML inicial
/// (`specs/012-fix-code-block-rendering/data-model.md` §1.1 `FrontmatterEntry`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontmatterEntry {
    pub key: String,
    pub value: String,
}

/// Texto visible de una entrada de frontmatter (clave sola si el valor está
/// vacío, o `clave: valor`). Fuente única para dibujo y búsqueda (`Ctrl+F`).
pub fn entry_visible_text(entry: &FrontmatterEntry) -> String {
    if entry.value.is_empty() {
        entry.key.clone()
    } else {
        format!("{}: {}", entry.key, entry.value)
    }
}

/// Reconoce un bloque de frontmatter YAML al inicio del documento (línea 0 `---`
/// y cierre `---` en columna 0). Devuelve `(entries, raw, líneas_consumidas)`.
///
/// Devuelve `None` si no abre en la línea 0 con `---` o si carece de línea de
/// cierre `---`, de modo que un `---` suelto o sin cerrar conserva su significado
/// Markdown estándar (`Block::HorizontalRule`, FR-011).
pub fn parse_frontmatter(lines: &[&str]) -> Option<(Vec<FrontmatterEntry>, String, usize)> {
    if lines.len() < 2 {
        return None;
    }
    if !is_delimiter_line(lines[0]) {
        return None;
    }

    let end = (1..lines.len()).find(|&idx| is_delimiter_line(lines[idx]))?;
    let raw = lines[1..end].join("\n");

    let mut entries: Vec<FrontmatterEntry> = Vec::new();
    for &line in &lines[1..end] {
        if line.trim().is_empty() {
            continue;
        }
        let trimmed_start = line.trim_start();
        let is_indented = line.starts_with(' ') || line.starts_with('\t');

        if !is_indented && !trimmed_start.starts_with('#') {
            if let Some(colon) = line.find(':') {
                let key = line[..colon].trim();
                if !key.is_empty() && !key.starts_with('-') {
                    let val = line[colon + 1..].trim().to_string();
                    entries.push(FrontmatterEntry {
                        key: key.to_string(),
                        value: val,
                    });
                    continue;
                }
            }
        }

        // Línea indentada, ítem de lista YAML (`- elem`) o línea de continuación.
        if let Some(last) = entries.last_mut() {
            let piece = trimmed_start
                .strip_prefix("- ")
                .map(str::trim)
                .unwrap_or(trimmed_start);
            if !piece.is_empty() {
                if last.value.is_empty() {
                    last.value = piece.to_string();
                } else {
                    last.value.push_str(", ");
                    last.value.push_str(piece);
                }
            }
        }
    }

    Some((entries, raw, end + 1))
}

fn is_delimiter_line(line: &str) -> bool {
    if line.starts_with(' ') || line.starts_with('\t') {
        return false;
    }
    line.trim() == "---"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_valid_frontmatter_and_multiline_continuation() {
        // US4 / FR-011: frontmatter YAML válido al inicio con propiedades y continuación multilínea.
        let doc = [
            "---",
            "title: Montar specs privadas",
            "tags: [github, sdd]",
            "autor:",
            "  - José Manuel",
            "  - Equipo",
            "---",
            "",
            "# Título real",
        ];
        let (entries, raw, consumed) = parse_frontmatter(&doc).expect("debe detectar frontmatter");
        assert_eq!(consumed, 7);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].key, "title");
        assert_eq!(entries[0].value, "Montar specs privadas");
        assert_eq!(entries[1].key, "tags");
        assert_eq!(entries[1].value, "[github, sdd]");
        assert_eq!(entries[2].key, "autor");
        assert_eq!(entries[2].value, "José Manuel, Equipo");
        assert!(raw.contains("title: Montar specs privadas"));
        assert_eq!(
            entry_visible_text(&entries[0]),
            "title: Montar specs privadas"
        );
    }

    #[test]
    fn test_parse_empty_frontmatter_consumes_two_lines() {
        let doc = ["---", "---", "texto"];
        let (entries, raw, consumed) = parse_frontmatter(&doc).expect("frontmatter vacío válido");
        assert!(entries.is_empty());
        assert!(raw.is_empty());
        assert_eq!(consumed, 2);
    }

    #[test]
    fn test_unclosed_standalone_or_leading_blank_returns_none() {
        // `---` suelto (caso 69 del corpus) -> None
        assert!(parse_frontmatter(&["---"]).is_none());
        // `---` sin línea de cierre -> None
        assert!(parse_frontmatter(&["---", "title: sin cierre"]).is_none());
        // Línea en blanco previa -> None
        assert!(parse_frontmatter(&["", "---", "title: x", "---"]).is_none());
        // `---` indentado -> None
        assert!(parse_frontmatter(&["  ---", "title: x", "---"]).is_none());
    }
}
