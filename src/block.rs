//! Motor de bloques: párrafos multilínea, listas y citas contenedoras, código
//! (cercado e indentado), HTML de bloque, tablas GFM y definiciones de
//! referencia/nota.
//!
//! El parser recorre líneas prestadas y construye el AST recursivo de
//! [`crate::parser::Block`]. La recolección de definiciones se hace en una
//! pasada previa para que una referencia pueda usarse antes de su definición.

use std::collections::{HashMap, HashSet};

use crate::parser::{
    indent_columns, is_horizontal_rule, normalize_reference_id, unescape_ascii_punct, Block,
    ColumnAlign, InlineNode, InlineRefs, LinkRef, ListItem, ParseWarning, MAX_BLOCK_DEPTH,
    MAX_FOOTNOTES, MAX_LINK_REFS,
};

/// Resultado completo del parseo de un documento.
pub struct ParseOutput {
    pub blocks: Vec<Block>,
    pub link_refs: HashMap<String, LinkRef>,
    pub footnote_raw: Vec<(String, Vec<String>)>,
    pub footnote_ids: HashSet<String>,
    pub warnings: Vec<ParseWarning>,
}

/// Parsea un documento y devuelve bloques más las definiciones recolectadas.
pub fn parse_document(markdown: &str) -> ParseOutput {
    let (link_refs, footnote_raw, footnote_ids, warnings) = collect_definitions(markdown);
    let blocks = parse_content_inner(markdown, &link_refs, &footnote_ids, true);
    ParseOutput {
        blocks,
        link_refs,
        footnote_raw,
        footnote_ids,
        warnings,
    }
}

/// Parsea un fragmento (contenido de una nota) sin recolectar definiciones.
pub fn parse_fragment(
    markdown: &str,
    link_refs: &HashMap<String, LinkRef>,
    footnote_ids: &HashSet<String>,
) -> Vec<Block> {
    parse_content_inner(markdown, link_refs, footnote_ids, false)
}

/// Parsea el contenido del documento en bloques.
pub fn parse_content(
    markdown: &str,
    link_refs: &HashMap<String, LinkRef>,
    footnote_ids: &HashSet<String>,
) -> Vec<Block> {
    parse_content_inner(markdown, link_refs, footnote_ids, true)
}

fn parse_content_inner(
    markdown: &str,
    link_refs: &HashMap<String, LinkRef>,
    footnote_ids: &HashSet<String>,
    allow_frontmatter: bool,
) -> Vec<Block> {
    let lines: Vec<String> = markdown.lines().map(str::to_string).collect();
    parse_blocks(&lines, link_refs, footnote_ids, 0, false, allow_frontmatter)
}

fn parse_inline_ctx(
    text: &str,
    link_refs: &HashMap<String, LinkRef>,
    footnote_ids: &HashSet<String>,
) -> Vec<InlineNode> {
    let refs = InlineRefs {
        link_refs,
        footnote_ids,
    };
    crate::inline::parse_inline_with(text, Some(&refs), true, 0)
}

// ---------------------------------------------------------------------------
// Recolección de definiciones
// ---------------------------------------------------------------------------

/// Resultado de recopilar las definiciones de referencias de enlace:
/// `(definiciones, orden de aparición, etiquetas, avisos)`.
type Definitions = (
    HashMap<String, LinkRef>,
    Vec<(String, Vec<String>)>,
    HashSet<String>,
    Vec<ParseWarning>,
);

fn collect_definitions(markdown: &str) -> Definitions {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut link_refs: HashMap<String, LinkRef> = HashMap::new();
    let mut footnote_raw: Vec<(String, Vec<String>)> = Vec::new();
    let mut footnote_ids: HashSet<String> = HashSet::new();
    let mut warnings: Vec<ParseWarning> = Vec::new();

    let mut i = crate::frontmatter::parse_frontmatter(&lines)
        .map(|(_, _, consumed)| consumed)
        .unwrap_or(0);
    let mut in_paragraph = false;
    while i < lines.len() {
        // Las definiciones dentro de bloques de código cercados no existen.
        if let Some((marker, open_len, _)) = parse_fence_open(lines[i]) {
            let mut j = i + 1;
            while j < lines.len() {
                if is_fence_close(lines[j], marker, open_len) {
                    j += 1;
                    break;
                }
                j += 1;
            }
            in_paragraph = false;
            i = j;
            continue;
        }
        if let Some((id, target, title, consumed)) = parse_link_definition_at(&lines, i) {
            // Una definición no puede interrumpir un párrafo (CommonMark §4.7;
            // ejemplo 213): si venimos de un párrafo, esta línea es texto suyo.
            if in_paragraph {
                in_paragraph = !lines[i].trim().is_empty();
                i += 1;
                continue;
            }
            let key = normalize_reference_id(&id);
            if link_refs.contains_key(&key) {
                warnings.push(ParseWarning::DuplicateDefinition { id: key });
            } else if link_refs.len() < MAX_LINK_REFS {
                link_refs.insert(key, LinkRef { target, title });
            }
            in_paragraph = false;
            i += consumed;
            continue;
        }

        if let Some((id, content, consumed)) = parse_footnote_definition(&lines, i) {
            let key = normalize_reference_id(&id);
            if footnote_ids.insert(key.clone()) {
                if footnote_raw.len() < MAX_FOOTNOTES {
                    footnote_raw.push((key, content));
                }
            } else {
                warnings.push(ParseWarning::DuplicateDefinition { id: key });
            }
            in_paragraph = false;
            i += consumed;
            continue;
        }

        // Seguimos en párrafo si la línea no está en blanco ni abre un bloque.
        let line = lines[i];
        if line.trim().is_empty() {
            in_paragraph = false;
        } else {
            in_paragraph = !is_block_start(line) && parse_link_definition_at(&lines, i).is_none();
        }
        i += 1;
    }

    (link_refs, footnote_raw, footnote_ids, warnings)
}

/// Elimina prefijos de contenedor (`>` y marcadores de lista) de una línea.
fn strip_container_prefixes(line: &str) -> &str {
    let mut s = line;
    loop {
        let (byte_off, cols) = indent_columns(s);
        if cols > 3 {
            break;
        }
        let t = &s[byte_off..];
        if let Some(rest) = t.strip_prefix('>') {
            s = rest.strip_prefix(' ').unwrap_or(rest);
            continue;
        }
        if let Some(rest) = strip_list_marker(t) {
            s = rest;
            continue;
        }
        break;
    }
    s
}

fn strip_list_marker(t: &str) -> Option<&str> {
    for bullet in ['-', '+', '*'] {
        if let Some(after) = t.strip_prefix(bullet) {
            if let Some(rest) = after.strip_prefix(' ') {
                return Some(rest);
            }
            if let Some(rest) = after.strip_prefix('\t') {
                return Some(rest);
            }
        }
    }
    let digit_len = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if (1..=9).contains(&digit_len) {
        let after = &t[digit_len..];
        if let Some(after) = after.strip_prefix('.').or_else(|| after.strip_prefix(')')) {
            if let Some(rest) = after.strip_prefix(' ') {
                return Some(rest);
            }
            if let Some(rest) = after.strip_prefix('\t') {
                return Some(rest);
            }
        }
    }
    None
}

/// Definición de referencia `[id]: destino "título"` con destino y título en
/// líneas siguientes (CommonMark §4.7; FR-006 / A-77). Devuelve
/// `(id, destino, título, líneas consumidas)` o `None` si no hay definición.
///
/// Reglas verificadas contra la suite CommonMark 0.31.2:
/// - la etiqueta puede contener un salto de línea (`[\nfoo\n]: /url`);
/// - el destino puede ir en la línea siguiente a `[id]:`;
/// - el título puede ir en la línea siguiente al destino y ocupar varias
///   líneas, pero nunca cruzar una línea en blanco;
/// - texto residual que no sea un título válido invalida la definición entera
///   (queda como texto normal, ejemplo 209 de la suite);
/// - el destino puede estar vacío entre ángulos (`[foo]: <>`, ejemplo 200).
fn parse_link_definition_at(
    lines: &[&str],
    i: usize,
) -> Option<(String, String, Option<String>, usize)> {
    let (_, indent_cols) = indent_columns(lines[i]);
    if indent_cols > 3 {
        return None;
    }
    let first = strip_container_prefixes(lines[i]);
    let first = first.trim_start();
    if !first.starts_with('[') {
        return None;
    }
    // Acumular la etiqueta hasta el `]` sin escapar (puede ocupar varias
    // líneas, pero no cruzar una línea en blanco).
    let mut label_buf = String::new();
    let mut j = i;
    let close;
    loop {
        if j >= lines.len() || j - i > 3 {
            return None;
        }
        let piece: String = if j == i {
            first.to_string()
        } else {
            if lines[j].trim().is_empty() {
                return None;
            }
            lines[j].to_string()
        };
        if !label_buf.is_empty() {
            label_buf.push('\n');
        }
        label_buf.push_str(&piece);
        if let Some(pos) = find_unescaped_char(&label_buf, 1, ']') {
            close = pos;
            break;
        }
        j += 1;
    }
    let id = label_buf[1..close].to_string();
    // CommonMark §4.7: la etiqueta necesita al menos un carácter que no sea
    // espacio, tabulador o salto; los corchetes escapados son válidos dentro
    // (ejemplos 194 y 549 de la suite).
    if id.trim().is_empty() || id.starts_with('^') || contains_unescaped_open_bracket(&id) {
        return None;
    }
    let after_bracket = &label_buf[close + 1..];
    let rest = after_bracket.strip_prefix(':')?;
    let mut consumed = j - i + 1;
    let mut tail = rest.trim_start().to_string();

    // Destino: en la misma línea o en la siguiente.
    let target: String;
    let mut dest_line_extra: Option<&str> = None;
    if tail.is_empty() {
        // El destino debe estar en la línea siguiente (y no puede estar vacía).
        let k = j + 1;
        if k >= lines.len() {
            return None;
        }
        if lines[k].trim().is_empty() {
            return None;
        }
        let stripped = strip_container_prefixes(lines[k]);
        let stripped = stripped.trim_start();
        let (t, rest_after) = parse_destination(stripped)?;
        target = t;
        dest_line_extra = Some(rest_after);
        consumed += 1;
    } else {
        let (t, rest_after) = parse_destination(&tail)?;
        target = t;
        tail = rest_after.to_string();
    }

    // Título: en la línea del destino o en las siguientes (sin cruzar líneas
    // en blanco).
    // Título: en la línea del destino (crudo, sin parsear) o en las
    // siguientes (ya consumido y parseado por `consume_title`).
    let inline_tail = dest_line_extra.unwrap_or(&tail);
    let title: Option<String> = if inline_tail.trim().is_empty() {
        // ¿Título en la línea siguiente?
        let k = if dest_line_extra.is_some() {
            j + 2
        } else {
            j + 1
        };
        if k < lines.len() && !lines[k].trim().is_empty() {
            let stripped = strip_container_prefixes(lines[k]);
            let stripped = stripped.trim();
            if is_title_start(stripped) {
                let (title_text, extra_lines) = consume_title(lines, k, stripped)?;
                consumed += extra_lines;
                if title_text.is_empty() {
                    None
                } else {
                    Some(title_text)
                }
            } else {
                None
            }
        } else {
            None
        }
    } else {
        let t = inline_tail.trim();
        if t.is_empty() {
            None
        } else {
            match parse_title_strict(t) {
                Some(title) => Some(title),
                // Texto residual que no es un título válido → no es definición.
                None => return None,
            }
        }
    };

    Some((id, target, title, consumed))
}

/// Parsea el destino al principio de `s` y devuelve `(destino, resto)`.
fn parse_destination(s: &str) -> Option<(String, &str)> {
    if s.is_empty() {
        return None;
    }
    if let Some(inner) = s.strip_prefix('<') {
        let close = inner.find('>')?;
        let raw = &inner[..close];
        if raw.contains('<') || raw.contains('\n') {
            return None;
        }
        // El destino vacío `<>` es válido (CommonMark, ejemplo 200).
        return Some((
            unescape_ascii_punct(&crate::inline::decode_entities(raw)),
            &inner[close + 1..],
        ));
    }
    let end = s.find(|c: char| c.is_whitespace()).unwrap_or(s.len());
    if end == 0 {
        return None;
    }
    Some((
        unescape_ascii_punct(&crate::inline::decode_entities(&s[..end])),
        &s[end..],
    ))
}

fn is_title_start(s: &str) -> bool {
    matches!(s.chars().next(), Some('"') | Some('\'') | Some('('))
}

/// Consume un título que empieza en la línea `k` y puede ocupar varias líneas
/// (sin cruzar líneas en blanco). Devuelve `(texto_del_título, líneas extra)`.
fn consume_title(lines: &[&str], k: usize, first: &str) -> Option<(String, usize)> {
    let quote = first.chars().next()?;
    let close_ch = match quote {
        '"' => '"',
        '\'' => '\'',
        '(' => ')',
        _ => return None,
    };
    let mut buf = first[1..].to_string();
    let mut extra = 1usize;
    let mut cur = k;
    loop {
        if let Some(pos) = find_title_close(&buf, close_ch) {
            let title = unescape_ascii_punct(&crate::inline::decode_entities(&buf[..pos]));
            let tail = buf[pos + close_ch.len_utf8()..].trim();
            if !tail.is_empty() {
                return None; // texto residual → título inválido
            }
            return Some((title, extra));
        }
        cur += 1;
        if cur >= lines.len() || lines[cur].trim().is_empty() {
            return None;
        }
        buf.push('\n');
        buf.push_str(strip_container_prefixes(lines[cur]).trim());
        extra += 1;
        if extra > 8 {
            return None;
        }
    }
}

fn find_title_close(s: &str, close: char) -> Option<usize> {
    let mut escaped = false;
    for (off, ch) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == close {
            return Some(off);
        }
    }
    None
}

/// Parsea un título contenido en una sola cadena completa (sin saltos de línea
/// pendientes). Devuelve `None` si sobra texto que no es un título válido.
fn parse_title_strict(s: &str) -> Option<String> {
    let quote = s.chars().next()?;
    let close_ch = match quote {
        '"' => '"',
        '\'' => '\'',
        '(' => ')',
        _ => return None,
    };
    let body = &s[quote.len_utf8()..];
    let pos = find_title_close(body, close_ch)?;
    let tail = body[pos + close_ch.len_utf8()..].trim();
    if !tail.is_empty() {
        return None;
    }
    Some(unescape_ascii_punct(&crate::inline::decode_entities(
        &body[..pos],
    )))
}

/// `[^id]: contenido` más sus líneas de continuación.
fn parse_footnote_definition(lines: &[&str], i: usize) -> Option<(String, Vec<String>, usize)> {
    let stripped = strip_container_prefixes(lines[i]);
    let inner = stripped.strip_prefix("[^")?;
    let close = inner.find("]:")?;
    let id = &inner[..close];
    if id.is_empty() || id.contains(' ') || id.contains(']') {
        return None;
    }
    let first = inner[close + 2..].trim_start().to_string();
    let mut content = vec![first];
    let mut j = i + 1;
    while j < lines.len() {
        let line = lines[j];
        if line.trim().is_empty() {
            // Línea en blanco: sólo continúa si la siguiente línea va indentada.
            let mut k = j + 1;
            while k < lines.len() && lines[k].trim().is_empty() {
                k += 1;
            }
            if k < lines.len() && indent_columns(lines[k]).1 >= 4 {
                content.push(String::new());
                j += 1;
                continue;
            }
            break;
        }
        if indent_columns(line).1 >= 4 {
            content.push(strip_indent_columns(line, 4));
            j += 1;
        } else {
            break;
        }
    }
    Some((id.to_string(), content, j - i))
}

/// ¿Contiene la cadena un `[` sin escapar?
fn contains_unescaped_open_bracket(s: &str) -> bool {
    find_unescaped_char(s, 0, '[').is_some()
}

fn find_unescaped_char(s: &str, from: usize, needle: char) -> Option<usize> {
    let mut escaped = false;
    for (off, ch) in s[from..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == needle {
            return Some(from + off);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Parser de bloques
// ---------------------------------------------------------------------------

fn parse_blocks(
    lines: &[String],
    link_refs: &HashMap<String, LinkRef>,
    footnote_ids: &HashSet<String>,
    depth: usize,
    soft_break_newline: bool,
    allow_frontmatter: bool,
) -> Vec<Block> {
    if depth > MAX_BLOCK_DEPTH {
        let text = lines.join(" ");
        if text.trim().is_empty() {
            return Vec::new();
        }
        return vec![Block::Paragraph {
            inline: vec![InlineNode::Text(text)],
        }];
    }

    let mut blocks: Vec<Block> = Vec::new();
    let mut i = 0usize;
    let line_refs: Vec<&str> = lines.iter().map(String::as_str).collect();

    // Frontmatter YAML inicial (solo al comienzo del documento principal, FR-011).
    if depth == 0 && allow_frontmatter && !line_refs.is_empty() {
        if let Some((entries, raw, consumed)) = crate::frontmatter::parse_frontmatter(&line_refs) {
            blocks.push(Block::Frontmatter { entries, raw });
            i = consumed;
        }
    }

    while i < lines.len() {
        let line = &lines[i];

        if line.trim().is_empty() {
            if !matches!(blocks.last(), Some(Block::Blank)) {
                blocks.push(Block::Blank);
            }
            i += 1;
            continue;
        }

        // Definiciones: se omiten (ya recolectadas); el consumo de líneas
        // es simétrico al de `collect_definitions` (FR-006 / A-77).
        let line_refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        if let Some((_, _, _, consumed)) = parse_link_definition_at(&line_refs, i) {
            i += consumed;
            continue;
        }
        if let Some((_, _, consumed)) = parse_footnote_definition(&line_refs, i) {
            i += consumed;
            continue;
        }

        // Cerca de código.
        if let Some((marker, open_len, language, open_indent)) = parse_fence_open_indent(line) {
            let (code_lines, next) = consume_fence(lines, i, marker, open_len, open_indent);
            blocks.push(Block::CodeBlock {
                language,
                lines: code_lines,
            });
            i = next;
            continue;
        }

        // Tabla.
        if let Some((table, next)) = parse_table(lines, i, link_refs, footnote_ids) {
            blocks.push(table);
            i = next;
            continue;
        }

        // Setext: párrafo seguido de subrayado.
        if i + 1 < lines.len() && !is_block_start(line) {
            if let Some(level) = parse_setext_underline(&lines[i + 1]) {
                blocks.push(Block::Heading {
                    level,
                    inline: parse_inline_ctx(line.trim(), link_refs, footnote_ids),
                });
                i += 2;
                continue;
            }
        }

        if is_horizontal_rule(line) {
            blocks.push(Block::HorizontalRule);
            i += 1;
            continue;
        }

        if let Some(level) = parse_atx_level(line) {
            let content = parse_atx_content(line);
            blocks.push(Block::Heading {
                level,
                inline: parse_inline_ctx(&content, link_refs, footnote_ids),
            });
            i += 1;
            continue;
        }

        if is_quote_line(line) {
            let (quote_lines, next) = consume_quote(lines, i);
            let quote_blocks = parse_blocks(
                &quote_lines,
                link_refs,
                footnote_ids,
                depth + 1,
                true,
                false,
            );
            blocks.push(crate::callout::try_parse_callout(quote_blocks));
            i = next;
            continue;
        }

        if parse_list_marker(line).is_some() {
            let (list, next) = parse_list(lines, i, link_refs, footnote_ids, depth);
            blocks.push(list);
            i = next;
            continue;
        }

        if is_html_block_start(line) {
            let (html, next) = consume_html(lines, i);
            blocks.push(Block::Html(html));
            i = next;
            continue;
        }

        if indented_code_columns(line).1 >= 4 {
            let (code_lines, next) = consume_indented_code(lines, i);
            blocks.push(Block::CodeBlock {
                language: String::new(),
                lines: code_lines,
            });
            i = next;
            continue;
        }

        // Párrafo (posiblemente multilínea).
        let (para, next) = consume_paragraph(lines, i, link_refs, footnote_ids, soft_break_newline);
        blocks.push(para);
        i = next;
    }

    blocks
}

fn is_block_start(line: &str) -> bool {
    parse_fence_open(line).is_some()
        || parse_atx_level(line).is_some()
        || is_quote_line(line)
        || parse_list_marker(line).is_some()
        || is_horizontal_rule(line)
        || is_html_block_start(line)
}

/// ¿Puede la línea interrumpir un párrafo? (CommonMark §5.1.) El código
/// indentado y los bloques con sangría ≥ 4 columnas no interrumpen; las listas
/// ordenadas sólo interrumpen si empiezan en 1 (ejemplos 236–238 y 304 de la
/// suite).
fn can_interrupt_paragraph(line: &str) -> bool {
    let (_, cols) = indent_columns(line);
    if cols >= 4 {
        return false;
    }
    if let Some(marker) = parse_list_marker(line) {
        // Un elemento de lista VACÍO no puede interrumpir un párrafo
        // (CommonMark §5.1; ejemplos 285 y 367 de la suite).
        if line[marker.content_byte.min(line.len())..]
            .trim()
            .is_empty()
        {
            return false;
        }
        return !marker.ordered || marker.start == 1;
    }
    is_block_start(line)
}

fn consume_paragraph(
    lines: &[String],
    start: usize,
    link_refs: &HashMap<String, LinkRef>,
    footnote_ids: &HashSet<String>,
    soft_break_newline: bool,
) -> (Block, usize) {
    let mut collected: Vec<String> = Vec::new();
    let mut j = start;
    while j < lines.len() {
        let line = &lines[j];
        if line.trim().is_empty() {
            break;
        }
        if !collected.is_empty() {
            if let Some(level) = parse_setext_underline(line) {
                let text = join_paragraph_lines(&collected, soft_break_newline);
                return (
                    Block::Heading {
                        level,
                        inline: parse_inline_ctx(&text, link_refs, footnote_ids),
                    },
                    j + 1,
                );
            }
            if can_interrupt_paragraph(line) {
                break;
            }
        }
        collected.push(line.clone());
        j += 1;
    }
    let text = join_paragraph_lines(&collected, soft_break_newline);
    (
        Block::Paragraph {
            inline: parse_inline_ctx(&text, link_refs, footnote_ids),
        },
        j,
    )
}

fn join_paragraph_lines(lines: &[String], soft_break_newline: bool) -> String {
    // Dentro de las citas se conserva el comportamiento histórico: los saltos
    // blandos se representan como `\n` en el texto (regresión protegida).
    if soft_break_newline {
        let mut out = String::new();
        for (idx, line) in lines.iter().enumerate() {
            if idx > 0 {
                out.push('\n');
            }
            let trimmed_end = line.trim_end();
            let mut content = trimmed_end.trim_start().to_string();
            let hard_spaces = line.len() - trimmed_end.len() >= 2;
            let is_last_line = idx + 1 == lines.len();
            let hard_backslash =
                !is_last_line && content.ends_with('\\') && !content.ends_with("\\\\");
            if hard_backslash {
                content.pop();
            }
            out.push_str(content.trim_end());
            let _ = (hard_spaces, hard_backslash);
        }
        return out.trim_end().to_string();
    }
    // Párrafos normales: las líneas se unen con `\r` interno, que el parser
    // inline convierte en salto duro (2+ espacios previos, que se consumen) o
    // blando (un espacio), SIN tocar los espacios finales de cada línea —los
    // code spans que abarcan varias líneas deben conservarlos (CommonMark §6.1,
    // ejemplos 335–337 y 640–641 de la suite). Una `\` final que no está en la
    // última línea produce un salto duro directo en forma de `\n` (CommonMark
    // §6.7, ejemplos 644 y 646).
    let mut out = String::new();
    let mut prev_hard_backslash = false;
    for (idx, line) in lines.iter().enumerate() {
        if idx > 0 {
            if prev_hard_backslash {
                out.push('\n');
            } else {
                out.push('\r');
            }
        }
        let mut content = line.trim_start().to_string();
        let is_last_line = idx + 1 == lines.len();
        let hard_backslash = !is_last_line && content.ends_with('\\') && !content.ends_with("\\\\");
        if hard_backslash {
            content.pop();
        }
        out.push_str(&content);
        prev_hard_backslash = hard_backslash;
    }
    out.trim_end().to_string()
}

// ---------------------------------------------------------------------------
// Cercas e indentación
// ---------------------------------------------------------------------------

/// Apertura de cerca de código con `` ` `` o `~` (>= 3) y sangría inicial 0..=3
/// columnas (CommonMark §4.5). Devuelve `(marcador, longitud, lenguaje, sangría)`.
fn parse_fence_open_indent(line: &str) -> Option<(char, usize, String, usize)> {
    let (off, cols) = indent_columns(line);
    if cols > 3 {
        return None;
    }
    let rest = &line[off..];
    let marker = rest.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }
    let len = rest.chars().take_while(|&c| c == marker).count();
    if len < 3 {
        return None;
    }
    let info_raw = rest[len..].trim();
    if marker == '`' && info_raw.contains('`') {
        return None;
    }
    // CommonMark §4.5: la cadena de información decodifica entidades HTML
    // (ejemplo 34 de la suite: ``` f&ouml;&ouml; → lenguaje `föö`).
    let info_decoded = unescape_ascii_punct(&crate::inline::decode_entities(info_raw));
    let language = info_decoded
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string();
    Some((marker, len, language, cols))
}

/// Apertura de cerca de código con `` ` `` o `~` (>= 3).
pub fn parse_fence_open(line: &str) -> Option<(char, usize, String)> {
    parse_fence_open_indent(line).map(|(marker, len, language, _)| (marker, len, language))
}

fn is_fence_close(line: &str, marker: char, open_len: usize) -> bool {
    let (off, cols) = indent_columns(line);
    if cols > 3 {
        return false;
    }
    let trimmed = line[off..].trim();
    let count = trimmed.chars().take_while(|&c| c == marker).count();
    count >= open_len && count == trimmed.chars().count()
}

fn consume_fence(
    lines: &[String],
    start: usize,
    marker: char,
    open_len: usize,
    open_indent: usize,
) -> (Vec<String>, usize) {
    let mut code = Vec::new();
    let mut j = start + 1;
    while j < lines.len() {
        if is_fence_close(&lines[j], marker, open_len) {
            j += 1;
            break;
        }
        code.push(strip_leading_spaces(&lines[j], open_indent));
        j += 1;
    }
    (code, j)
}

/// Retira hasta `max_spaces` espacios ASCII iniciales sin alterar `\t` ni
/// caracteres Unicode multibyte (CommonMark §4.5).
fn strip_leading_spaces(line: &str, max_spaces: usize) -> String {
    if max_spaces == 0 {
        return line.to_string();
    }
    for (stripped, (byte, ch)) in line.char_indices().enumerate() {
        if stripped >= max_spaces || ch != ' ' {
            return line[byte..].to_string();
        }
    }
    String::new()
}

/// Columnas iniciales para código indentado (FR-021 de la spec `008`): cada
/// espacio suma 1 columna y cada tabulador `\t` avanza hasta la siguiente
/// parada de 4 columnas, sin modificar `indent_columns` (A-11) de listas y tareas.
fn indented_code_columns(line: &str) -> (usize, usize) {
    let mut byte_off = 0usize;
    let mut columns = 0usize;
    for ch in line.chars() {
        match ch {
            ' ' => {
                byte_off += 1;
                columns += 1;
            }
            '\t' => {
                byte_off += ch.len_utf8();
                columns += 4 - (columns % 4);
            }
            _ => break,
        }
    }
    (byte_off, columns)
}

/// Retira 4 columnas iniciales de código indentado (4 espacios o un `\t`,
/// preservando los tabuladores o espacios adicionales posteriores de forma literal).
fn strip_indented_code_prefix(line: &str) -> String {
    let mut cols = 0usize;
    let mut byte = 0usize;
    let mut partial_tab_spaces = 0usize;
    for ch in line.chars() {
        if cols >= 4 {
            break;
        }
        match ch {
            ' ' => {
                cols += 1;
                byte += 1;
            }
            '\t' => {
                let advance = 4 - (cols % 4);
                if cols + advance > 4 {
                    partial_tab_spaces = cols + advance - 4;
                }
                cols += advance;
                byte += ch.len_utf8();
            }
            _ => break,
        }
    }
    let mut out = String::with_capacity(partial_tab_spaces + line.len() - byte);
    for _ in 0..partial_tab_spaces {
        out.push(' ');
    }
    out.push_str(&line[byte..]);
    out
}

fn consume_indented_code(lines: &[String], start: usize) -> (Vec<String>, usize) {
    let mut code = Vec::new();
    let mut j = start;
    while j < lines.len() {
        let line = &lines[j];
        if line.trim().is_empty() {
            let mut next_non_blank = j + 1;
            while next_non_blank < lines.len() && lines[next_non_blank].trim().is_empty() {
                next_non_blank += 1;
            }
            if next_non_blank < lines.len() && indented_code_columns(&lines[next_non_blank]).1 >= 4
            {
                for _ in j..next_non_blank {
                    code.push(String::new());
                }
                j = next_non_blank;
                continue;
            }
            // Si sigue contenido tras la línea en blanco, retrocedemos hasta la
            // primera línea en blanco para que `parse_blocks` emita `Block::Blank`.
            let end = if next_non_blank < lines.len() {
                j
            } else {
                next_non_blank
            };
            return (code, end);
        }
        if indented_code_columns(line).1 >= 4 {
            code.push(strip_indented_code_prefix(line));
            j += 1;
        } else {
            break;
        }
    }
    while code.last().is_some_and(|l| l.trim().is_empty()) {
        code.pop();
    }
    (code, j)
}

fn strip_indent_columns(line: &str, n: usize) -> String {
    let mut cols = 0usize;
    let mut byte = 0usize;
    for ch in line.chars() {
        if cols >= n {
            break;
        }
        match ch {
            ' ' => {
                cols += 1;
                byte += 1;
            }
            '\t' => {
                cols += 2;
                byte += ch.len_utf8();
            }
            _ => break,
        }
    }
    line[byte..].to_string()
}

// ---------------------------------------------------------------------------
// Encabezados y citas
// ---------------------------------------------------------------------------

fn parse_setext_underline(line: &str) -> Option<u8> {
    let (_, columns) = indent_columns(line);
    if columns > 3 {
        return None;
    }
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.chars().all(|c| c == '=') {
        Some(1)
    } else if trimmed.chars().all(|c| c == '-') {
        Some(2)
    } else {
        None
    }
}

fn parse_atx_level(line: &str) -> Option<u8> {
    let (off, cols) = indent_columns(line);
    if cols > 3 {
        return None;
    }
    let rest = &line[off..];
    let hashes = rest.chars().take_while(|&c| c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let after = &rest[hashes..];
    if after.is_empty() || after.starts_with(char::is_whitespace) {
        Some(hashes as u8)
    } else {
        None
    }
}

fn parse_atx_content(line: &str) -> String {
    let (off, _) = indent_columns(line);
    let rest = &line[off..];
    let hashes = rest.chars().take_while(|&c| c == '#').count();
    let content = rest[hashes..].trim();
    // CommonMark §4.2: la secuencia de cierre de `#` debe ir precedida de
    // espacios o tabuladores y sin escapar (ejemplos 75 y 76 de la suite).
    let trimmed = strip_closing_atx_hashes(content);
    trimmed.trim_end().to_string()
}

/// Retira la secuencia de cierre `###` de un encabezado ATX sólo si va
/// precedida de espacio y sus `#` no están escapados.
fn strip_closing_atx_hashes(content: &str) -> String {
    let bytes = content.as_bytes();
    let mut end = bytes.len();
    // Recortar espacios finales para localizar la secuencia de cierre.
    while end > 0 && (bytes[end - 1] == b' ' || bytes[end - 1] == b'\t') {
        end -= 1;
    }
    let hashes_end = end;
    while end > 0 && bytes[end - 1] == b'#' {
        // Un `#` escapado (`\#`) cuenta como texto, no como cierre.
        let escaped = end >= 2 && bytes[end - 2] == b'\\' && !is_escaped_parity(content, end - 2);
        if escaped {
            break;
        }
        end -= 1;
    }
    let hashes_start = end;
    if hashes_start == hashes_end {
        // Sin secuencia de cierre.
        return content.to_string();
    }
    // Debe ir precedida de espacio o tabulador (o ser todo el contenido).
    let preceded_by_space =
        hashes_start == 0 || bytes[hashes_start - 1] == b' ' || bytes[hashes_start - 1] == b'\t';
    if !preceded_by_space {
        return content.to_string();
    }
    content[..hashes_start].to_string()
}

/// ¿El byte en `idx` está escapado por un número impar de barras previas?
fn is_escaped_parity(s: &str, idx: usize) -> bool {
    let bytes = s.as_bytes();
    let mut backslashes = 0usize;
    let mut k = idx;
    while k > 0 && bytes[k - 1] == b'\\' {
        backslashes += 1;
        k -= 1;
    }
    backslashes % 2 == 1
}

fn is_quote_line(line: &str) -> bool {
    let (off, cols) = indent_columns(line);
    cols <= 3 && line[off..].starts_with('>')
}

fn strip_quote_marker(line: &str) -> Option<String> {
    let (off, cols) = indent_columns(line);
    if cols > 3 {
        return None;
    }
    let rest = &line[off..];
    let after = rest.strip_prefix('>')?;
    Some(after.strip_prefix(' ').unwrap_or(after).to_string())
}

fn consume_quote(lines: &[String], start: usize) -> (Vec<String>, usize) {
    let mut content = Vec::new();
    let mut j = start;
    let mut pending_blank_start: Option<usize> = None;
    let mut fence: Option<(char, usize)> = None;
    while j < lines.len() {
        let line = &lines[j];
        if let Some(rest) = strip_quote_marker(line) {
            if fence.is_none() && rest.trim().is_empty() {
                if pending_blank_start.is_none() {
                    pending_blank_start = Some(j);
                }
                content.push(rest);
                j += 1;
                continue;
            }
            if pending_blank_start.is_some()
                && fence.is_none()
                && content.iter().any(|l| !l.trim().is_empty())
                && crate::callout::is_callout_start_line(&rest)
            {
                let cut = pending_blank_start.take().unwrap();
                content.truncate(content.len() - (j - cut));
                return (content, cut);
            }
            pending_blank_start = None;
            update_quote_fence(&rest, &mut fence);
            content.push(rest);
            j += 1;
            continue;
        }
        // Continuación perezosa (CommonMark §5.1): sólo continúa un PÁRRAFO
        // —nunca un bloque de código— y nunca tras una línea en blanco de la
        // cita (ejemplos 236, 238 y 249 de la suite).
        let prev_is_paragraphish = content
            .last()
            .is_some_and(|l| !l.trim().is_empty() && indent_columns(l).1 < 4 && !is_block_start(l));
        if !line.trim().is_empty() && prev_is_paragraphish && !can_interrupt_paragraph(line) {
            pending_blank_start = None;
            content.push(line.clone());
            j += 1;
            continue;
        }
        break;
    }
    (content, j)
}

fn update_quote_fence(line: &str, fence: &mut Option<(char, usize)>) {
    if let Some((marker, open_len)) = *fence {
        if is_fence_close(line, marker, open_len) {
            *fence = None;
        }
    } else if let Some((marker, open_len, _)) = parse_fence_open(line) {
        *fence = Some((marker, open_len));
    }
}

// ---------------------------------------------------------------------------
// Listas
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct ListMarker {
    indent: usize,
    ordered: bool,
    start: u64,
    content_col: usize,
    content_byte: usize,
    /// Viñeta (`-`, `+`, `*`) o delimitador ordenado (`.`, `)`): un cambio
    /// abre una lista nueva (CommonMark §5.2, ejemplos 301–302 de la suite).
    bullet: char,
}

fn parse_list_marker(line: &str) -> Option<ListMarker> {
    let (byte_off, cols) = indent_columns(line);
    let rest = &line[byte_off..];

    for bullet in ['-', '+', '*'] {
        if let Some(after) = rest.strip_prefix(bullet) {
            // CommonMark: la viñeta seguida de espacio, tabulador o fin de línea
            // abre un elemento (los elementos vacíos son válidos: `-` seguido
            // de fin de línea, ejemplos 280–284 de la suite).
            if after.starts_with(' ') || after.starts_with('\t') || after.is_empty() {
                let spaces = after
                    .chars()
                    .take_while(|c| *c == ' ' || *c == '\t')
                    .count();
                return Some(ListMarker {
                    indent: cols,
                    ordered: false,
                    start: 1,
                    content_col: cols + 1 + spaces.max(1),
                    content_byte: (byte_off + 1 + spaces).min(line.len()),
                    bullet,
                });
            }
        }
    }

    let digit_len = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if (1..=9).contains(&digit_len) {
        let after = &rest[digit_len..];
        for delim in ['.', ')'] {
            if let Some(after) = after.strip_prefix(delim) {
                if after.starts_with(' ') || after.starts_with('\t') || after.is_empty() {
                    let spaces = after
                        .chars()
                        .take_while(|c| *c == ' ' || *c == '\t')
                        .count();
                    let start = rest[..digit_len].parse().unwrap_or(1);
                    return Some(ListMarker {
                        indent: cols,
                        ordered: true,
                        start,
                        content_col: cols + digit_len + 1 + spaces.max(1),
                        content_byte: (byte_off + digit_len + 1 + spaces).min(line.len()),
                        bullet: delim,
                    });
                }
            }
        }
    }
    None
}

fn parse_list(
    lines: &[String],
    start: usize,
    link_refs: &HashMap<String, LinkRef>,
    footnote_ids: &HashSet<String>,
    depth: usize,
) -> (Block, usize) {
    let first = parse_list_marker(&lines[start]).expect("marcador de lista");
    let ordered = first.ordered;
    let list_start = first.start;
    let first_bullet = first.bullet;
    let mut items: Vec<ListItem> = Vec::new();
    let mut tight = true;
    let mut j = start;

    while let Some(marker) = parse_list_marker(&lines[j]) {
        // CommonMark §5.2: cambiar de viñeta (`-`/`+`/`*`) o de delimitador
        // (`.`/`)`) o de tipo abre una lista nueva (ejemplos 301–302).
        if marker.ordered != ordered || marker.bullet != first_bullet {
            break;
        }
        let content_col = marker.content_col;
        let mut content: Vec<String> = Vec::new();
        content.push(lines[j][marker.content_byte.min(lines[j].len())..].to_string());

        let mut k = j + 1;
        let mut item_had_blank = false;
        while k < lines.len() {
            let line = &lines[k];
            if line.trim().is_empty() {
                let mut m = k + 1;
                while m < lines.len() && lines[m].trim().is_empty() {
                    m += 1;
                }
                if m < lines.len() {
                    let (_, next_cols) = indent_columns(&lines[m]);
                    if next_cols >= content_col || parse_list_marker(&lines[m]).is_some() {
                        content.push(String::new());
                        item_had_blank = true;
                        k += 1;
                        continue;
                    }
                }
                break;
            }
            let (_, cols) = indent_columns(line);
            if cols >= content_col {
                content.push(strip_indent_columns(line, content_col));
                k += 1;
                continue;
            }
            if let Some(next_marker) = parse_list_marker(line) {
                if next_marker.indent < content_col {
                    break;
                }
            }
            if is_block_start(line) {
                break;
            }
            // Continuación perezosa.
            content.push(line.clone());
            k += 1;
        }

        let (task, content) = detect_task(&content, ordered);
        let item_blocks = parse_blocks(&content, link_refs, footnote_ids, depth + 1, false, false);
        items.push(ListItem {
            task,
            blocks: item_blocks,
        });
        if item_had_blank {
            tight = false;
        }
        j = k;

        if j < lines.len() {
            if let Some(next_marker) = parse_list_marker(&lines[j]) {
                if next_marker.ordered == ordered
                    && next_marker.bullet == first_bullet
                    && next_marker.indent < content_col
                {
                    continue;
                }
            }
        }
        break;
    }

    (
        Block::List {
            ordered,
            start: list_start,
            tight,
            items,
        },
        j,
    )
}

fn detect_task(content: &[String], ordered: bool) -> (Option<bool>, Vec<String>) {
    if ordered {
        return (None, content.to_vec());
    }
    let Some(first_idx) = content.iter().position(|l| !l.trim().is_empty()) else {
        return (None, content.to_vec());
    };
    let line = content[first_idx].trim_start();
    if line.len() >= 3 && line.starts_with('[') {
        let bytes = line.as_bytes();
        let mark = bytes[1] as char;
        if (mark == ' ' || mark == 'x' || mark == 'X') && bytes[2] == b']' {
            let rest = &line[3..];
            if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                let mut new_content = content.to_vec();
                new_content[first_idx] = rest.trim_start().to_string();
                return (Some(mark.eq_ignore_ascii_case(&'x')), new_content);
            }
        }
    }
    (None, content.to_vec())
}

// ---------------------------------------------------------------------------
// HTML de bloque
// ---------------------------------------------------------------------------

const BLOCK_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "base",
    "blockquote",
    "body",
    "caption",
    "center",
    "col",
    "colgroup",
    "dd",
    "details",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "iframe",
    "legend",
    "li",
    "link",
    "main",
    "menu",
    "menuitem",
    "nav",
    "noframes",
    "ol",
    "optgroup",
    "option",
    "p",
    "param",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "title",
    "tr",
    "track",
    "ul",
    "script",
    "style",
    "pre",
];

fn is_html_block_start(line: &str) -> bool {
    let (off, cols) = indent_columns(line);
    if cols > 3 {
        return false;
    }
    let rest = &line[off..];
    if rest.starts_with("<!--") || rest.starts_with("<?") || rest.starts_with("<!") {
        return true;
    }
    let Some(after) = rest.strip_prefix('<') else {
        return false;
    };
    let after = after.strip_prefix('/').unwrap_or(after);
    let name_len = after
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .count();
    if name_len == 0 {
        return false;
    }
    let name = after[..name_len].to_ascii_lowercase();
    BLOCK_TAGS.contains(&name.as_str())
}

fn consume_html(lines: &[String], start: usize) -> (String, usize) {
    let mut html = Vec::new();
    let mut j = start;
    while j < lines.len() && !lines[j].trim().is_empty() {
        html.push(lines[j].clone());
        j += 1;
    }
    (html.join("\n"), j)
}

// ---------------------------------------------------------------------------
// Tablas GFM
// ---------------------------------------------------------------------------

fn is_table_separator_line(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty()
        && trimmed.contains('|')
        && trimmed.contains('-')
        && trimmed
            .chars()
            .all(|c| matches!(c, '-' | ':' | '|' | ' ' | '\t'))
}

/// Divide una fila de tabla respetando escapes y code spans (R8).
fn split_table_row(raw_line: &str) -> Vec<String> {
    let mut raw = raw_line.trim();
    if let Some(s) = raw.strip_prefix('|') {
        raw = s;
    }
    if let Some(s) = raw.strip_suffix('|') {
        raw = s;
    }

    let mut cells: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut chars = raw.chars().peekable();
    let mut code_run: Option<usize> = None;

    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(&next) = chars.peek() {
                current.push('\\');
                current.push(next);
                chars.next();
                continue;
            }
            current.push('\\');
            continue;
        }
        if ch == '`' {
            let mut run = 1usize;
            while chars.peek() == Some(&'`') {
                chars.next();
                run += 1;
            }
            match code_run {
                None => code_run = Some(run),
                Some(open) if open == run => code_run = None,
                _ => {}
            }
            for _ in 0..run {
                current.push('`');
            }
            continue;
        }
        if ch == '|' && code_run.is_none() {
            cells.push(current.trim().to_string());
            current.clear();
            continue;
        }
        current.push(ch);
    }
    cells.push(current.trim().to_string());
    cells
}

fn parse_alignments(sep_line: &str, col_count: usize) -> Vec<ColumnAlign> {
    let cells = split_table_row(sep_line);
    let mut out = Vec::with_capacity(col_count);
    for idx in 0..col_count {
        let align = if let Some(cell) = cells.get(idx) {
            let t = cell.trim();
            match (t.starts_with(':'), t.ends_with(':')) {
                (true, true) => ColumnAlign::Center,
                (false, true) => ColumnAlign::Right,
                _ => ColumnAlign::Left,
            }
        } else {
            ColumnAlign::Left
        };
        out.push(align);
    }
    out
}

/// ¿Contiene la línea al menos una tubería sin escapar y fuera de *code spans*?
/// (`A-73`/`FR-001`: las tuberías exteriores son opcionales en GFM.)
fn has_unescaped_pipe(raw_line: &str) -> bool {
    let mut chars = raw_line.chars().peekable();
    let mut code_run: Option<usize> = None;
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            chars.next();
            continue;
        }
        if ch == '`' {
            let mut run = 1usize;
            while chars.peek() == Some(&'`') {
                chars.next();
                run += 1;
            }
            match code_run {
                None => code_run = Some(run),
                Some(open) if open == run => code_run = None,
                _ => {}
            }
            continue;
        }
        if ch == '|' && code_run.is_none() {
            return true;
        }
    }
    false
}

fn parse_table(
    lines: &[String],
    i: usize,
    link_refs: &HashMap<String, LinkRef>,
    footnote_ids: &HashSet<String>,
) -> Option<(Block, usize)> {
    if i + 1 >= lines.len() {
        return None;
    }
    let line = &lines[i];
    let next_line = &lines[i + 1];

    // FR-001 / A-73: cabecera válida con ≥ 1 tubería sin escapar; las tuberías
    // exteriores son opcionales (GFM §Tables). Una cabecera que inicia otro
    // bloque (lista, cita, encabezado, cerca…) nunca abre tabla.
    if !has_unescaped_pipe(line) || is_block_start(line) {
        return None;
    }
    if !is_table_separator_line(next_line) {
        return None;
    }

    let header_cells = split_table_row(line);
    if header_cells.is_empty() {
        return None;
    }
    let col_count = header_cells.len();

    let mut raw_rows: Vec<Vec<String>> = Vec::new();
    let mut j = i + 2;
    // FR-001 / A-73: las filas continúan mientras la línea no esté en blanco
    // ni inicie otro bloque; una fila sin tubería es una fila de una celda
    // (GFM, ejemplo 202).
    while j < lines.len() {
        let row_line = &lines[j];
        if row_line.trim().is_empty() || is_block_start(row_line) {
            break;
        }
        if is_table_separator_line(row_line) {
            j += 1;
            continue;
        }
        let parts = split_table_row(row_line);
        if !parts.is_empty() {
            raw_rows.push(parts);
        }
        j += 1;
    }

    for row in &mut raw_rows {
        if row.len() < col_count {
            row.resize(col_count, String::new());
        } else if row.len() > col_count {
            row.truncate(col_count);
        }
    }

    let alignments = parse_alignments(next_line, col_count);
    let headers: Vec<Vec<InlineNode>> = header_cells
        .iter()
        .map(|c| parse_inline_ctx(c, link_refs, footnote_ids))
        .collect();
    let rows: Vec<Vec<Vec<InlineNode>>> = raw_rows
        .iter()
        .map(|r| {
            r.iter()
                .map(|c| parse_inline_ctx(c, link_refs, footnote_ids))
                .collect()
        })
        .collect();

    Some((
        Block::Table {
            headers,
            alignments,
            rows,
        },
        j,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_single_pipe_table_without_outer_pipes() {
        // A-73 / FR-001: cabecera de una tubería sin pipes exteriores (GFM).
        let blocks = crate::parser::parse_markdown("a | b\n--- | ---\nc | d");
        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            Block::Table { headers, rows, .. } => {
                assert_eq!(headers.len(), 2);
                assert_eq!(crate::parser::inline_visible_text(&headers[0]), "a");
                assert_eq!(crate::parser::inline_visible_text(&headers[1]), "b");
                assert_eq!(rows.len(), 1);
                assert_eq!(crate::parser::inline_visible_text(&rows[0][0]), "c");
                assert_eq!(crate::parser::inline_visible_text(&rows[0][1]), "d");
            }
            other => panic!("Se esperaba Table, llegó {other:?}"),
        }
    }

    #[test]
    fn test_single_pipe_table_with_alignments() {
        // FR-001: alineaciones sin pipes exteriores.
        let blocks = crate::parser::parse_markdown("Col1 | Col2\n:--- | ---:\nx | y");
        match &blocks[0] {
            Block::Table {
                headers,
                alignments,
                rows,
            } => {
                assert_eq!(headers.len(), 2);
                assert_eq!(alignments, &[ColumnAlign::Left, ColumnAlign::Right]);
                assert_eq!(rows.len(), 1);
            }
            other => panic!("Se esperaba Table, llegó {other:?}"),
        }
    }

    #[test]
    fn test_table_row_without_pipe_continues_as_single_cell() {
        // A-73 / FR-001: la fila sin tubería continúa la tabla (GFM, ejemplo 202).
        let blocks = crate::parser::parse_markdown("| a | b |\n|---|---|\nc");
        assert_eq!(
            blocks.len(),
            1,
            "la fila sin tubería no debe salir como párrafo"
        );
        match &blocks[0] {
            Block::Table { headers, rows, .. } => {
                assert_eq!(headers.len(), 2);
                assert_eq!(rows.len(), 1);
                assert_eq!(crate::parser::inline_visible_text(&rows[0][0]), "c");
                assert!(rows[0][1].is_empty());
            }
            other => panic!("Se esperaba Table, llegó {other:?}"),
        }
    }

    #[test]
    fn test_table_ends_at_blank_line_or_next_block() {
        // FR-001: la tabla termina en línea en blanco o al iniciar otro bloque.
        let blocks = crate::parser::parse_markdown("| a |\n|---|\ntexto\n# Titular");
        assert_eq!(blocks.len(), 2);
        match &blocks[0] {
            Block::Table { rows, .. } => {
                assert_eq!(rows.len(), 1);
                assert_eq!(crate::parser::inline_visible_text(&rows[0][0]), "texto");
            }
            other => panic!("Se esperaba Table, llegó {other:?}"),
        }
        assert!(matches!(&blocks[1], Block::Heading { level: 1, .. }));

        let blocks = crate::parser::parse_markdown("| a |\n|---|\n\npárrafo");
        assert_eq!(blocks.len(), 3);
        assert!(matches!(&blocks[0], Block::Table { rows, .. } if rows.is_empty()));
        assert!(matches!(&blocks[1], Block::Blank));
        assert!(matches!(&blocks[2], Block::Paragraph { .. }));
    }

    #[test]
    fn test_table_regressions_are_preserved() {
        // Regresión protegida: sin separador no hay tabla (A-10)…
        let blocks = crate::parser::parse_markdown("a | b\nc | d");
        assert!(matches!(blocks[0], Block::Paragraph { .. }));
        // …la cabecera sin tubería no abre tabla (Setext intacto)…
        let blocks = crate::parser::parse_markdown("texto\n---");
        assert!(matches!(blocks[0], Block::Heading { level: 2, .. }));
        // …una lista con tubería no se convierte en tabla…
        let blocks = crate::parser::parse_markdown("- item | x\n--- | ---");
        assert!(matches!(blocks[0], Block::List { .. }));
        // …y un encabezado con tubería sigue siendo encabezado.
        let blocks = crate::parser::parse_markdown("# a | b\n--- | ---");
        assert!(matches!(blocks[0], Block::Heading { level: 1, .. }));
    }

    #[test]
    fn test_multiline_link_definitions() {
        // FR-006 / A-77 (contracts/parser-and-blocks.md §5): destino y título en
        // líneas siguientes sin párrafos residuales visibles.
        let md = "[id]: https://ejemplo.com\n\"Título\"\n\nVer [enlace][id].";
        let blocks = crate::parser::parse_markdown(md);
        assert!(
            !blocks
                .iter()
                .any(|b| matches!(b, Block::Paragraph { inline }
                if crate::parser::inline_visible_text(inline).contains("Título"))),
            "el título no debe quedar como párrafo suelto: {blocks:?}"
        );
        let text = blocks.last().unwrap().searchable_text();
        assert!(text.contains("enlace"));

        // Destino en la línea siguiente al identificador.
        let md = "[id]:\nhttps://ejemplo.com\n\nVer [x][id].";
        let blocks = crate::parser::parse_markdown(md);
        assert!(!blocks
            .iter()
            .any(|b| matches!(b, Block::Paragraph { inline }
            if crate::parser::inline_visible_text(inline).starts_with("https"))));

        // Una línea en blanco intermedia rompe la definición: el título queda
        // como texto normal (CommonMark §4.7).
        let md = "[id]: destino\n\n\"Título\"";
        let blocks = crate::parser::parse_markdown(md);
        assert!(blocks
            .iter()
            .any(|b| matches!(b, Block::Paragraph { inline }
            if crate::parser::inline_visible_text(inline).contains("Título"))));

        // Una línea que no es un título íntegro no se consume.
        let md = "[id]: destino\nno es un titulo";
        let blocks = crate::parser::parse_markdown(md);
        assert!(blocks
            .iter()
            .any(|b| matches!(b, Block::Paragraph { inline }
            if crate::parser::inline_visible_text(inline).contains("no es un titulo"))));

        // Título en la misma línea y reglas vigentes: sin cambios.
        let md = "[id]: destino \"mismo\"\n\n[x][id]";
        let blocks = crate::parser::parse_markdown(md);
        assert!(blocks.last().unwrap().searchable_text().contains("x"));
        let md = "[x][id]\n\n[id]: uno\n[id]: dos";
        let blocks = crate::parser::parse_markdown(md);
        assert!(blocks[0].searchable_text().contains("x"));
    }

    #[test]
    fn test_split_table_row_escape_and_code() {
        assert_eq!(
            split_table_row("| a \\| b | `x|y` |"),
            vec!["a \\| b", "`x|y`"]
        );
        assert_eq!(split_table_row("| a | b | |"), vec!["a", "b", ""]);
    }

    #[test]
    fn test_fence_open_variants() {
        assert!(parse_fence_open("```rust").is_some());
        assert!(parse_fence_open("~~~").is_some());
        assert!(parse_fence_open("``").is_none());
        assert!(parse_fence_open("```a`b").is_none());
    }

    #[test]
    fn test_indented_code_strips_four_columns() {
        let lines = vec![
            "    code".to_string(),
            "    more".to_string(),
            String::new(),
        ];
        let (code, next) = consume_indented_code(&lines, 0);
        assert_eq!(code, vec!["code", "more"]);
        assert_eq!(next, 3);
    }

    #[test]
    fn test_indented_fences_info_string_and_tab_indented_code_blocks() {
        // A-71 / FR-007 / FR-008 / FR-009:
        // 1) Cerca con 1–3 espacios descuenta sangría interior y toma el primer token como lenguaje.
        let blocks = crate::parser::parse_markdown(
            "  ```bash title=\"install.sh\" {1-3}\n  echo hola\n  ```",
        );
        assert_eq!(
            blocks,
            vec![Block::CodeBlock {
                language: "bash".to_string(),
                lines: vec!["echo hola".to_string()],
            }]
        );

        // 2) Cerca con 4 espacios se trata como bloque de código indentado literal.
        let indented_fence =
            crate::parser::parse_markdown("    ```rust\n    fn main() {}\n    ```");
        assert_eq!(
            indented_fence,
            vec![Block::CodeBlock {
                language: String::new(),
                lines: vec![
                    "```rust".to_string(),
                    "fn main() {}".to_string(),
                    "```".to_string(),
                ],
            }]
        );

        // 3) Código indentado con tabulador inicial (`\t`) — restaura FR-021 de la spec 008.
        let tab_code = crate::parser::parse_markdown("\ttarget:\n\t\tcc main.c");
        assert_eq!(
            tab_code,
            vec![Block::CodeBlock {
                language: String::new(),
                lines: vec!["target:".to_string(), "\tcc main.c".to_string()],
            }]
        );

        // 4) Código indentado conserva la línea en blanco antes del párrafo siguiente.
        let with_blank = crate::parser::parse_markdown("    código\n\nPárrafo siguiente");
        assert_eq!(
            with_blank,
            vec![
                Block::CodeBlock {
                    language: String::new(),
                    lines: vec!["código".to_string()],
                },
                Block::Blank,
                Block::Paragraph {
                    inline: vec![InlineNode::Text("Párrafo siguiente".to_string())],
                },
            ]
        );

        // 5) Código indentado dentro de elemento de lista.
        let in_list = crate::parser::parse_markdown("- Paso:\n\n      echo hola");
        match &in_list[0] {
            Block::List { items, .. } => {
                assert!(items[0].blocks.iter().any(|b| matches!(
                    b,
                    Block::CodeBlock { language, lines }
                        if language.is_empty() && lines == &["echo hola".to_string()]
                )));
            }
            other => panic!("Se esperaba List, llegó {other:?}"),
        }
    }
}
