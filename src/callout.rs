//! Reconocimiento de *callouts* de Obsidian (`> [!tipo] [título]`) sin crates externos (`012`, FR-012).

use crate::parser::{Block, InlineNode};

/// Tipo semántico de un *callout* de Obsidian
/// (`specs/012-fix-code-block-rendering/data-model.md` §1.2 `CalloutKind`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalloutKind {
    Note,
    Info,
    Tip,
    Important,
    Warning,
    Danger,
    Success,
    Question,
    Example,
    Quote,
    Custom(String),
}

impl CalloutKind {
    /// Clasifica la etiqueta `[!tipo]` sin distinguir mayúsculas.
    pub fn from_tag(tag: &str) -> Self {
        match tag.to_ascii_lowercase().as_str() {
            "note" | "abstract" | "summary" | "tldr" => Self::Note,
            "info" | "todo" => Self::Info,
            "tip" | "hint" => Self::Tip,
            "important" => Self::Important,
            "warning" | "caution" | "attention" => Self::Warning,
            "danger" | "error" | "bug" | "failure" | "fail" | "missing" => Self::Danger,
            "success" | "check" | "done" => Self::Success,
            "question" | "help" | "faq" => Self::Question,
            "example" => Self::Example,
            "quote" | "cite" => Self::Quote,
            other => Self::Custom(other.to_string()),
        }
    }

    /// Rótulo legible predeterminado en español cuando el *callout* no incluye
    /// título personalizado (nunca muestra la sintaxis cruda `[!tipo]`).
    pub fn default_title(&self) -> String {
        match self {
            Self::Note => "Nota".to_string(),
            Self::Info => "Información".to_string(),
            Self::Tip => "Consejo".to_string(),
            Self::Important => "Importante".to_string(),
            Self::Warning => "Advertencia".to_string(),
            Self::Danger => "Peligro".to_string(),
            Self::Success => "Completado".to_string(),
            Self::Question => "Pregunta".to_string(),
            Self::Example => "Ejemplo".to_string(),
            Self::Quote => "Cita".to_string(),
            Self::Custom(tag) => capitalize_first(tag),
        }
    }
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => {
            let mut out = first.to_uppercase().to_string();
            out.push_str(chars.as_str());
            out
        }
    }
}

/// Indica si una línea de cita (sin el prefijo `>`) abre un *callout* de
/// Obsidian válido (`[!etiqueta]…`).
pub(crate) fn is_callout_start_line(line: &str) -> bool {
    split_callout_header(line.trim_start()).is_some()
}

/// Intenta convertir los bloques parseados de una cita en `Block::Callout` si su
/// primera línea sigue la sintaxis de Obsidian `> [!tipo] [título opcional]`.
/// Si no coincide, devuelve `Block::Quote { blocks }` intacto (FR-012).
pub fn try_parse_callout(mut blocks: Vec<Block>) -> Block {
    // Omitir líneas en blanco iniciales antes de comprobar la cabecera `[!tipo]`.
    while matches!(blocks.first(), Some(Block::Blank)) {
        blocks.remove(0);
    }
    if blocks.is_empty() {
        return Block::Quote { blocks };
    }

    let first_para = match blocks.first_mut() {
        Some(Block::Paragraph { inline }) if !inline.is_empty() => std::mem::take(inline),
        _ => return Block::Quote { blocks },
    };

    let first_text = match first_para.first() {
        Some(InlineNode::Text(s)) => s.clone(),
        _ => {
            // Restaurar el párrafo intacto si el primer nodo no es texto.
            if let Some(Block::Paragraph { inline }) = blocks.first_mut() {
                *inline = first_para;
            }
            return Block::Quote { blocks };
        }
    };

    let Some((tag, after_tag)) = split_callout_header(&first_text) else {
        if let Some(Block::Paragraph { inline }) = blocks.first_mut() {
            *inline = first_para;
        }
        return Block::Quote { blocks };
    };

    let kind = CalloutKind::from_tag(tag);

    // Consumimos el primer párrafo y dividimos sus nodos inline por el primer '\n'
    // en (título opcional, inicio del cuerpo).
    blocks.remove(0);
    let (title_nodes, body_nodes) = split_title_and_body(&first_para, after_tag);

    let mut final_blocks: Vec<Block> = Vec::new();
    if !body_nodes.is_empty() {
        final_blocks.push(Block::Paragraph { inline: body_nodes });
    }
    // Omitir una línea en blanco inicial tras la cabecera si el cuerpo empieza después.
    let mut rest = blocks.into_iter().peekable();
    if final_blocks.is_empty() && matches!(rest.peek(), Some(Block::Blank)) {
        rest.next();
    }
    final_blocks.extend(rest);

    Block::Callout {
        kind,
        title: if title_nodes.is_empty() {
            None
        } else {
            Some(title_nodes)
        },
        blocks: final_blocks,
    }
}

/// Extrae `(tag, resto_tras_corchete)` si `text` empieza por `[!etiqueta]` válida.
fn split_callout_header(text: &str) -> Option<(&str, &str)> {
    let after_open = text.strip_prefix("[!")?;
    let close = after_open.find(']')?;
    let tag = &after_open[..close];
    if tag.is_empty() || tag.len() > 32 {
        return None;
    }
    let valid = tag.chars().enumerate().all(|(idx, c)| {
        if idx == 0 {
            c.is_ascii_alphanumeric()
        } else {
            c.is_ascii_alphanumeric() || c == '-' || c == '_'
        }
    });
    if !valid {
        return None;
    }
    let mut rest = &after_open[close + 1..];
    // Admite marcador opcional de plegado de Obsidian (`[!info]-` / `[!info]+`).
    if let Some(after_fold) = rest.strip_prefix('-').or_else(|| rest.strip_prefix('+')) {
        if after_fold.is_empty() || after_fold.starts_with(char::is_whitespace) {
            rest = after_fold;
        }
    }
    Some((tag, rest))
}

fn split_title_and_body(
    first_para: &[InlineNode],
    after_tag: &str,
) -> (Vec<InlineNode>, Vec<InlineNode>) {
    let mut title_nodes: Vec<InlineNode> = Vec::new();
    let mut body_nodes: Vec<InlineNode> = Vec::new();
    let mut seen_nl = false;

    // Procesar el resto del primer nodo `Text` tras `[!tipo]`.
    if let Some(nl) = after_tag.find('\n') {
        let before = &after_tag[..nl];
        let after = &after_tag[nl + 1..];
        if !before.is_empty() {
            title_nodes.push(InlineNode::Text(before.to_string()));
        }
        if !after.is_empty() {
            body_nodes.push(InlineNode::Text(after.to_string()));
        }
        seen_nl = true;
    } else if !after_tag.is_empty() {
        title_nodes.push(InlineNode::Text(after_tag.to_string()));
    }

    for node in first_para.iter().skip(1) {
        if seen_nl {
            body_nodes.push(node.clone());
            continue;
        }
        if let InlineNode::Text(s) = node {
            if let Some(nl) = s.find('\n') {
                let before = &s[..nl];
                let after = &s[nl + 1..];
                if !before.is_empty() {
                    push_text_merged(&mut title_nodes, before);
                }
                if !after.is_empty() {
                    push_text_merged(&mut body_nodes, after);
                }
                seen_nl = true;
                continue;
            }
        }
        title_nodes.push(node.clone());
    }

    trim_inline_edges(&mut title_nodes);
    trim_inline_edges(&mut body_nodes);
    (title_nodes, body_nodes)
}

fn push_text_merged(nodes: &mut Vec<InlineNode>, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(InlineNode::Text(prev)) = nodes.last_mut() {
        prev.push_str(text);
    } else {
        nodes.push(InlineNode::Text(text.to_string()));
    }
}

fn trim_inline_edges(nodes: &mut Vec<InlineNode>) {
    while let Some(InlineNode::Text(s)) = nodes.first_mut() {
        let trimmed = s.trim_start();
        if trimmed.is_empty() {
            nodes.remove(0);
        } else {
            *s = trimmed.to_string();
            break;
        }
    }
    while let Some(InlineNode::Text(s)) = nodes.last_mut() {
        let trimmed = s.trim_end();
        if trimmed.is_empty() {
            nodes.pop();
        } else {
            *s = trimmed.to_string();
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_callout_kind_tags_and_default_titles() {
        assert_eq!(CalloutKind::from_tag("INFO"), CalloutKind::Info);
        assert_eq!(CalloutKind::from_tag("tip"), CalloutKind::Tip);
        assert_eq!(CalloutKind::from_tag("IMPORTANT"), CalloutKind::Important);
        assert_eq!(CalloutKind::from_tag("warning"), CalloutKind::Warning);
        assert_eq!(CalloutKind::from_tag("danger"), CalloutKind::Danger);
        assert_eq!(
            CalloutKind::from_tag("custom"),
            CalloutKind::Custom("custom".into())
        );

        assert_eq!(CalloutKind::Info.default_title(), "Información");
        assert_eq!(CalloutKind::Tip.default_title(), "Consejo");
        assert_eq!(CalloutKind::Important.default_title(), "Importante");
        assert_eq!(CalloutKind::Warning.default_title(), "Advertencia");
        assert_eq!(CalloutKind::Danger.default_title(), "Peligro");
        assert_eq!(CalloutKind::Custom("aviso".into()).default_title(), "Aviso");
    }

    #[test]
    fn test_try_parse_callout_variants_and_non_callout_quotes() {
        // Con título personalizado (incluyendo código inline) y cuerpo.
        let blocks = vec![Block::Paragraph {
            inline: vec![
                InlineNode::Text("[!important] Rama ".into()),
                InlineNode::Code("main".into()),
                InlineNode::Text(" desde el primer commit\nUn ".into()),
                InlineNode::Code("git clone".into()),
            ],
        }];
        match try_parse_callout(blocks) {
            Block::Callout {
                kind,
                title,
                blocks,
            } => {
                assert_eq!(kind, CalloutKind::Important);
                assert_eq!(
                    title,
                    Some(vec![
                        InlineNode::Text("Rama ".into()),
                        InlineNode::Code("main".into()),
                        InlineNode::Text(" desde el primer commit".into()),
                    ])
                );
                assert_eq!(blocks.len(), 1);
            }
            other => panic!("Se esperaba Callout, llegó {other:?}"),
        }

        // Sin título personalizado → title: None.
        let no_title = vec![Block::Paragraph {
            inline: vec![InlineNode::Text(
                "[!warning]\nCuerpo sin título extra".into(),
            )],
        }];
        match try_parse_callout(no_title) {
            Block::Callout {
                kind,
                title,
                blocks,
            } => {
                assert_eq!(kind, CalloutKind::Warning);
                assert!(title.is_none());
                assert_eq!(
                    blocks,
                    vec![Block::Paragraph {
                        inline: vec![InlineNode::Text("Cuerpo sin título extra".into())],
                    }]
                );
            }
            other => panic!("Se esperaba Callout, llegó {other:?}"),
        }

        // Cita normal y `[!info]` en mitad de texto siguen siendo Block::Quote.
        for plain in [
            "Cita normal",
            "Texto [!info] al medio",
            "[!] etiqueta vacía",
        ] {
            let q = vec![Block::Paragraph {
                inline: vec![InlineNode::Text(plain.into())],
            }];
            assert!(matches!(try_parse_callout(q), Block::Quote { .. }));
        }
    }
}
