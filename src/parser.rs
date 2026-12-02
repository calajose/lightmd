//! Parser Markdown puro y sin dependencias gráficas para LightMD.

/// Máximo de filas de tabla realmente dibujadas (`A-08`): el buscador sólo
/// indexa las filas que el renderizador muestra. Declarado aquí porque
/// `searchable_text` necesita el mismo tope que `viewer::render_table_block`.
pub const MAX_TABLE_ROWS: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineNode {
    Text(String),
    Bold(String),
    Italic(String),
    Strikethrough(String),
    Code(String),
    Link { label: String, target: String },
    Image { alt: String, target: String },
}

impl InlineNode {
    pub fn visible_text(&self) -> String {
        match self {
            InlineNode::Text(s)
            | InlineNode::Bold(s)
            | InlineNode::Italic(s)
            | InlineNode::Strikethrough(s)
            | InlineNode::Code(s) => s.clone(),
            InlineNode::Link { label, .. } => label.clone(),
            // A-07 / D-03: debe devolver exactamente lo que el renderizador dibuja.
            InlineNode::Image { alt, .. } => {
                if alt.is_empty() {
                    "🖼 [img]".to_string()
                } else {
                    format!("🖼 [{alt}]")
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: u8,
        inline: Vec<InlineNode>,
    },
    Paragraph {
        inline: Vec<InlineNode>,
    },
    Quote {
        inline: Vec<InlineNode>,
    },
    Task {
        checked: bool,
        inline: Vec<InlineNode>,
        /// A-09 / FR-009: nivel de sangría derivado de la indentación.
        level: usize,
    },
    Unordered {
        level: usize,
        inline: Vec<InlineNode>,
    },
    Ordered {
        level: usize,
        index: String,
        inline: Vec<InlineNode>,
    },
    CodeBlock {
        language: String,
        lines: Vec<String>,
    },
    Table {
        headers: Vec<Vec<InlineNode>>,
        alignments: Vec<ColumnAlign>,
        rows: Vec<Vec<Vec<InlineNode>>>,
    },
    HorizontalRule,
    Blank,
}

impl Block {
    /// Texto plano visible del bloque (usado para búsqueda en el documento).
    pub fn searchable_text(&self) -> String {
        match self {
            Block::Heading { inline, .. }
            | Block::Paragraph { inline }
            | Block::Quote { inline }
            | Block::Task { inline, .. }
            | Block::Unordered { inline, .. }
            | Block::Ordered { inline, .. } => inline_visible_text(inline),
            Block::CodeBlock { lines, .. } => {
                // A-08: el identificador del lenguaje vive en la cabecera del
                // bloque y no se dibuja como parte del código, así que no se
                // indexa.
                lines.join("\n")
            }
            Block::Table { headers, rows, .. } => {
                // A-08: celda a celda y sólo sobre las filas visibles; el
                // separador "\n" no puede aparecer en una consulta de una sola
                // línea, así que no genera falsos positivos como hacía " | ".
                let mut parts: Vec<String> = Vec::with_capacity(1 + rows.len());
                let header_str: Vec<String> =
                    headers.iter().map(|c| inline_visible_text(c)).collect();
                parts.push(header_str.join("\n"));
                for row in rows.iter().take(MAX_TABLE_ROWS) {
                    let row_str: Vec<String> =
                        row.iter().map(|c| inline_visible_text(c)).collect();
                    parts.push(row_str.join("\n"));
                }
                parts.join("\n")
            }
            Block::HorizontalRule | Block::Blank => String::new(),
        }
    }
}

pub fn inline_visible_text(nodes: &[InlineNode]) -> String {
    let mut out = String::new();
    for node in nodes {
        out.push_str(&node.visible_text());
    }
    out
}

/// A-12 / FR-012: `_`/`__` sólo puede **abrir** énfasis si el carácter que lo
/// precede es blanco, inexistente o de puntuación, y el que sigue no es blanco.
/// Es la regla *intraword* de CommonMark: `foo_bar_baz` es texto literal,
/// mientras que `_foo_bar_baz` sí abre cursiva.
fn underscore_can_open(text: &str, at: usize, delim: &str) -> bool {
    // Un `_` que continúa un run `__` ya evaluado no reabre nada por su cuenta.
    if text[..at].ends_with('_') {
        return false;
    }
    let next = text[at + delim.len()..].chars().next();
    next.is_some_and(|c| !c.is_whitespace())
        && text[..at]
            .chars()
            .next_back()
            .map_or(true, |c| c.is_whitespace() || c.is_ascii_punctuation())
}

/// A-12 / FR-012: el **cierre** de un delimitador `_` debe ir precedido de un
/// carácter no blanco y seguido de blanco, fin de línea o puntuación.
fn underscore_can_close(text: &str, close_end: usize, delim: &str) -> bool {
    text[..close_end - delim.len()]
        .chars()
        .next_back()
        .is_some_and(|c| !c.is_whitespace())
        && text[close_end..]
            .chars()
            .next()
            .map_or(true, |c| c.is_whitespace() || c.is_ascii_punctuation())
}

/// Busca el cierre válido de un delimitador de guion bajo en `text`.
///
/// Devuelve `(contenido, índice tras el cierre)` o `None` cuando el delimitador
/// no abre énfasis o no tiene cierre conforme a las fronteras de CommonMark
/// (A-12 / FR-012). Recorre candidatos en lugar de tomar el primer `_`, porque
/// `_hola_mundo_` sólo cierra en el último.
fn find_underscore_delim<'a>(text: &'a str, open_at: usize, delim: &str) -> Option<(&'a str, usize)> {
    if !underscore_can_open(text, open_at, delim) {
        return None;
    }
    let mut pos = open_at + delim.len();
    while pos < text.len() {
        if text[pos..].starts_with(delim) && underscore_can_close(text, pos + delim.len(), delim) {
            let content = &text[open_at + delim.len()..pos];
            if !content.is_empty() {
                return Some((content, pos + delim.len()));
            }
        }
        let ch = text[pos..].chars().next()?;
        pos += ch.len_utf8();
    }
    None
}

/// Indentación inicial de una línea: devuelve el desplazamiento **en bytes**
/// (seguro para rebanar la línea) y el número de **columnas** visibles.
///
/// A-02 / FR-002: el recorrido corta en cualquier carácter que no sea espacio
/// o tabulador, así que un espacio Unicode multibyte como `U+00A0` ya no puede
/// usarse como índice de bytes. A-11 / FR-011: cada espacio vale 1 columna y
/// cada tabulador 2, de modo que 1 `\t` equivale a 1 nivel de sangría
/// (`level = columnas / 2`).
fn indent_columns(line: &str) -> (usize, usize) {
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
                columns += 2;
            }
            _ => break,
        }
    }
    (byte_off, columns)
}

/// Parsea tokens inline de Markdown: `` `code` ``, `~~strike~~`, `**bold**`, `__bold__`,
/// `*italic*`, `_italic_`, `![alt](url)` y `[label](url)`.
pub fn parse_inline(text: &str) -> Vec<InlineNode> {
    if text.is_empty() {
        return Vec::new();
    }

    let mut nodes: Vec<InlineNode> = Vec::new();
    let mut literal = String::new();
    let bytes = text.as_bytes();
    let mut i = 0;

    let flush_literal = |lit: &mut String, out: &mut Vec<InlineNode>| {
        if !lit.is_empty() {
            out.push(InlineNode::Text(std::mem::take(lit)));
        }
    };

    while i < bytes.len() {
        let rest = &text[i..];

        // 1. Inline code: `...`
        if rest.starts_with('`') {
            if let Some(end) = rest[1..].find('`') {
                if end > 0 {
                    flush_literal(&mut literal, &mut nodes);
                    nodes.push(InlineNode::Code(rest[1..1 + end].to_string()));
                    i += 2 + end;
                    continue;
                }
            }
        }

        // 2. Strikethrough: ~~...~~
        if rest.starts_with("~~") {
            if let Some(end) = rest[2..].find("~~") {
                if end > 0 {
                    flush_literal(&mut literal, &mut nodes);
                    nodes.push(InlineNode::Strikethrough(rest[2..2 + end].to_string()));
                    i += 4 + end;
                    continue;
                }
            }
        }

        // 3. Bold: **...** or __...__
        if rest.starts_with("**") || rest.starts_with("__") {
            if rest.starts_with("**") {
                if let Some(end) = rest[2..].find("**") {
                    if end > 0 && !rest[2..2 + end].contains('*') {
                        flush_literal(&mut literal, &mut nodes);
                        nodes.push(InlineNode::Bold(rest[2..2 + end].to_string()));
                        i += 4 + end;
                        continue;
                    }
                }
            } else if let Some((content, next_i)) = find_underscore_delim(text, i, "__") {
                // A-12 / FR-012: `__` sólo abre negrita en frontera no alfanumérica.
                flush_literal(&mut literal, &mut nodes);
                nodes.push(InlineNode::Bold(content.to_string()));
                i = next_i;
                continue;
            }
        }

        // 4. Italic: *...* or _..._
        if rest.starts_with('*') || rest.starts_with('_') {
            if rest.starts_with('*') {
                if let Some(end) = rest[1..].find('*') {
                    if end > 0 {
                        flush_literal(&mut literal, &mut nodes);
                        nodes.push(InlineNode::Italic(rest[1..1 + end].to_string()));
                        i += 2 + end;
                        continue;
                    }
                }
            } else if let Some((content, next_i)) = find_underscore_delim(text, i, "_") {
                // A-12 / FR-012: `_` no abre cursiva dentro de una palabra.
                flush_literal(&mut literal, &mut nodes);
                nodes.push(InlineNode::Italic(content.to_string()));
                i = next_i;
                continue;
            }
        }

        // 5. Image: ![alt](target) — el alt puede quedar vacío: ![](url) (A-07)
        if rest.starts_with("![") {
            if let Some((alt, target, consumed)) = parse_bracket_paren(&rest[1..], true) {
                flush_literal(&mut literal, &mut nodes);
                nodes.push(InlineNode::Image { alt, target });
                i += 1 + consumed;
                continue;
            }
        }

        // 6. Link: [label](target)
        if rest.starts_with('[') {
            if let Some((label, target, consumed)) = parse_bracket_paren(rest, false) {
                flush_literal(&mut literal, &mut nodes);
                nodes.push(InlineNode::Link { label, target });
                i += consumed;
                continue;
            }
        }

        let ch = rest.chars().next().unwrap();
        literal.push(ch);
        i += ch.len_utf8();
    }

    flush_literal(&mut literal, &mut nodes);
    nodes
}

fn parse_bracket_paren(s: &str, allow_empty_label: bool) -> Option<(String, String, usize)> {
    if !s.starts_with('[') {
        return None;
    }
    let close_bracket = s[1..].find(']')? + 1;
    // `allow_empty_label` sólo lo piden las imágenes: `![](url)` es GFM válido
    // (A-07); los enlaces vacíos `[](url)` siguen rechazándose como antes.
    if close_bracket == 1 && !allow_empty_label {
        return None;
    }
    let label = &s[1..close_bracket];
    if label.contains('[') {
        return None;
    }
    let after_bracket = &s[close_bracket + 1..];
    if !after_bracket.starts_with('(') {
        return None;
    }
    let close_paren = after_bracket[1..].find(')')? + 1;
    if close_paren <= 1 {
        return None;
    }
    let target = &after_bracket[1..close_paren];
    let total_len = close_bracket + 1 + close_paren + 1;
    Some((label.to_string(), target.to_string(), total_len))
}

pub fn is_horizontal_rule(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.len() < 3 {
        return false;
    }
    let mut marker: Option<char> = None;
    let mut count = 0usize;
    for ch in trimmed.chars() {
        if ch.is_whitespace() {
            continue;
        }
        if ch == '-' || ch == '*' || ch == '_' {
            match marker {
                None => {
                    marker = Some(ch);
                    count = 1;
                }
                Some(m) if m == ch => count += 1,
                _ => return false,
            }
        } else {
            return false;
        }
    }
    count >= 3
}

fn parse_heading(line: &str) -> Option<Block> {
    let hash_count = line.chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&hash_count) {
        let rest = &line[hash_count..];
        if rest.starts_with(char::is_whitespace) {
            return Some(Block::Heading {
                level: hash_count as u8,
                inline: parse_inline(rest.trim()),
            });
        }
    }
    None
}

/// Slug de ancla estilo GFM para un encabezado (A-03 / FR-003): minúsculas,
/// espacios → `-` y puntuación eliminada, conservando `-` y `_`.
///
/// `# Instalación rápida!` → `instalación-rápida`.
pub fn slugify(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_whitespace() {
            out.push('-');
        } else if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            for lowered in ch.to_lowercase() {
                out.push(lowered);
            }
        }
    }
    out
}

/// Contenido de una línea de cita (A-27 / FR-021): elimina todos los `>`
/// iniciales —incluidos los de anidamiento `>>`— y un único espacio opcional.
fn parse_quote(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    if !trimmed.starts_with('>') {
        return None;
    }
    let content = trimmed.trim_start_matches('>');
    Some(content.strip_prefix(' ').unwrap_or(content).to_string())
}

fn parse_task(line: &str) -> Option<Block> {
    let (indent, columns) = indent_columns(line);
    let trimmed = &line[indent..];
    let after_bullet = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("+ "))
        .or_else(|| trimmed.strip_prefix("* "))?;
    let after_bullet = after_bullet.trim_start();
    if after_bullet.len() >= 4 && after_bullet.starts_with('[') {
        let bytes = after_bullet.as_bytes();
        let mark = bytes[1] as char;
        if (mark == ' ' || mark == 'x' || mark == 'X') && bytes[2] == b']' {
            let rest = &after_bullet[3..];
            if rest.starts_with(char::is_whitespace) {
                return Some(Block::Task {
                    checked: mark.eq_ignore_ascii_case(&'x'),
                    inline: parse_inline(rest.trim_start()),
                    // A-09 / FR-009: las subtareas conservan su nivel de sangría.
                    level: columns / 2,
                });
            }
        }
    }
    None
}

fn parse_unordered(line: &str) -> Option<Block> {
    let (indent, columns) = indent_columns(line);
    let trimmed = &line[indent..];
    for prefix in ["- ", "+ ", "* "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return Some(Block::Unordered {
                level: columns / 2,
                inline: parse_inline(rest.trim_start()),
            });
        }
    }
    None
}

fn parse_ordered(line: &str) -> Option<Block> {
    let (indent, columns) = indent_columns(line);
    let trimmed = &line[indent..];
    let digit_len = trimmed.chars().take_while(|c| c.is_ascii_digit()).count();
    if digit_len > 0 {
        let digits = &trimmed[..digit_len];
        let after_digits = &trimmed[digit_len..];
        if let Some(rest) = after_digits.strip_prefix('.') {
            if rest.starts_with(char::is_whitespace) {
                return Some(Block::Ordered {
                    level: columns / 2,
                    index: digits.to_string(),
                    inline: parse_inline(rest.trim_start()),
                });
            }
        }
    }
    None
}

fn is_table_separator_line(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty()
        && trimmed.contains('|')
        && trimmed.contains('-')
        && trimmed
            .chars()
            .all(|c| matches!(c, '-' | ':' | '|' | ' '))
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

fn split_table_row(raw_line: &str) -> Vec<String> {
    let mut raw = raw_line.trim();
    if let Some(s) = raw.strip_prefix('|') {
        raw = s;
    }
    if let Some(s) = raw.strip_suffix('|') {
        raw = s;
    }
    // A-10 / FR-010: las celdas vacías finales se conservan; antes se hacía
    // `pop()` y una cabecera `| Col1 | Col2 | |` perdía su tercera columna.
    raw.split('|').map(|p| p.trim().to_string()).collect()
}

fn parse_table(lines: &[String], i: usize) -> Option<(Block, usize)> {
    if i + 1 >= lines.len() {
        return None;
    }
    let line = &lines[i];
    let next_line = &lines[i + 1];

    if !line.contains('|') {
        return None;
    }

    // A-10 / FR-010: GFM exige la línea separadora `|---|` como segunda línea.
    // Sin ella las líneas son contenido normal y no una tabla.
    if !is_table_separator_line(next_line) {
        return None;
    }

    let pipe_count = line.chars().filter(|&c| c == '|').count();
    if pipe_count < 2 && !line.trim_start().starts_with('|') {
        return None;
    }

    // La cabecera fija `col_count` (D-04 / P9, regla protegida).
    let header_cells = split_table_row(line);
    if header_cells.is_empty() {
        return None;
    }
    let col_count = header_cells.len();

    let mut raw_rows: Vec<Vec<String>> = Vec::new();
    let mut j = i + 2;
    while j < lines.len() && lines[j].contains('|') {
        if is_table_separator_line(&lines[j]) {
            j += 1;
            continue;
        }
        let parts = split_table_row(&lines[j]);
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

    let headers: Vec<Vec<InlineNode>> = header_cells.iter().map(|c| parse_inline(c)).collect();
    let rows: Vec<Vec<Vec<InlineNode>>> = raw_rows
        .iter()
        .map(|r| r.iter().map(|c| parse_inline(c)).collect())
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

/// Parsea un documento Markdown completo en bloques estructurados.
pub fn parse_markdown(markdown: &str) -> Vec<Block> {
    if markdown.is_empty() {
        return Vec::new();
    }

    // A-11 / FR-011: ya no se expande `\t` → 4 espacios por todo el documento;
    // los tabuladores se conservan intactos dentro de `Block::CodeBlock`.
    let lines: Vec<String> = markdown.lines().map(ToString::to_string).collect();
    let mut blocks: Vec<Block> = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let line = &lines[i];
        let trimmed = line.trim();

        // Bloque de código con triple backtick
        if let Some(after_fence) = trimmed.strip_prefix("```") {
            let language = after_fence.trim().to_string();
            let mut code_lines: Vec<String> = Vec::new();
            i += 1;
            while i < lines.len() {
                // A-12 / FR-012: sólo una línea que es exactamente ``` (con
                // espacios opcionales alrededor) cierra el bloque; una apertura
                // pegada como ```rust queda dentro como contenido.
                if lines[i].trim() == "```" {
                    i += 1;
                    break;
                }
                code_lines.push(lines[i].clone());
                i += 1;
            }
            blocks.push(Block::CodeBlock {
                language,
                lines: code_lines,
            });
            continue;
        }

        if let Some((table_block, next_i)) = parse_table(&lines, i) {
            blocks.push(table_block);
            i = next_i;
            continue;
        }

        if is_horizontal_rule(line) {
            blocks.push(Block::HorizontalRule);
            i += 1;
            continue;
        }

        if let Some(b) = parse_heading(line) {
            blocks.push(b);
            i += 1;
            continue;
        }

        // A-27 / FR-021: todas las líneas `>` consecutivas forman un único
        // `Block::Quote`; `>>` se apila sin dejar literales `>`.
        if let Some(first_quote) = parse_quote(line) {
            let mut quote_lines = vec![first_quote];
            i += 1;
            while i < lines.len() {
                match parse_quote(&lines[i]) {
                    Some(next_quote) => {
                        quote_lines.push(next_quote);
                        i += 1;
                    }
                    None => break,
                }
            }
            let mut inline: Vec<InlineNode> = Vec::new();
            for (idx, content) in quote_lines.iter().enumerate() {
                if idx > 0 {
                    inline.push(InlineNode::Text("\n".into()));
                }
                inline.extend(parse_inline(content));
            }
            blocks.push(Block::Quote { inline });
            continue;
        }

        if let Some(b) = parse_task(line) {
            blocks.push(b);
            i += 1;
            continue;
        }

        if let Some(b) = parse_unordered(line) {
            blocks.push(b);
            i += 1;
            continue;
        }

        if let Some(b) = parse_ordered(line) {
            blocks.push(b);
            i += 1;
            continue;
        }

        if trimmed.is_empty() {
            blocks.push(Block::Blank);
        } else {
            blocks.push(Block::Paragraph {
                inline: parse_inline(line),
            });
        }
        i += 1;
    }

    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hr_detection() {
        assert!(is_horizontal_rule("---"));
        assert!(is_horizontal_rule("***"));
        assert!(is_horizontal_rule("___"));
        assert!(is_horizontal_rule("-----"));
        assert!(is_horizontal_rule("- - - -"));
        assert!(!is_horizontal_rule("-- "));
        assert!(!is_horizontal_rule("abc"));
    }

    #[test]
    fn test_parse_inline_variants() {
        assert_eq!(
            parse_inline("hello world"),
            vec![InlineNode::Text("hello world".into())]
        );
        assert_eq!(
            parse_inline("**bold**"),
            vec![InlineNode::Bold("bold".into())]
        );
        assert_eq!(
            parse_inline("*italic*"),
            vec![InlineNode::Italic("italic".into())]
        );
        assert_eq!(
            parse_inline("`code`"),
            vec![InlineNode::Code("code".into())]
        );
        assert_eq!(
            parse_inline("~~tachado~~"),
            vec![InlineNode::Strikethrough("tachado".into())]
        );
        assert_eq!(
            parse_inline("[label](url)"),
            vec![InlineNode::Link {
                label: "label".into(),
                target: "url".into()
            }]
        );
        assert_eq!(
            parse_inline("![alt](url.png)"),
            vec![InlineNode::Image {
                alt: "alt".into(),
                target: "url.png".into()
            }]
        );
    }

    #[test]
    fn test_parse_inline_mixed() {
        let nodes = parse_inline("before **bold** and `code` after");
        assert_eq!(
            nodes,
            vec![
                InlineNode::Text("before ".into()),
                InlineNode::Bold("bold".into()),
                InlineNode::Text(" and ".into()),
                InlineNode::Code("code".into()),
                InlineNode::Text(" after".into()),
            ]
        );
    }

    #[test]
    fn test_parse_headings_and_quotes() {
        let blocks = parse_markdown("# Title\n## Sub\n> cita");
        assert_eq!(blocks.len(), 3);
        assert_eq!(
            blocks[0],
            Block::Heading {
                level: 1,
                inline: vec![InlineNode::Text("Title".into())]
            }
        );
        assert_eq!(
            blocks[1],
            Block::Heading {
                level: 2,
                inline: vec![InlineNode::Text("Sub".into())]
            }
        );
        assert_eq!(
            blocks[2],
            Block::Quote {
                inline: vec![InlineNode::Text("cita".into())]
            }
        );
    }

    #[test]
    fn test_parse_lists_and_tasks() {
        // A-09 / FR-009: `Block::Task` lleva `level` y las subtareas anidadas
        // ya no pierden su jerarquía.
        let md = "- [x] done\n- [ ] pending\n  - [ ] subtask\n  * sub\n1. first";
        let blocks = parse_markdown(md);
        assert_eq!(blocks.len(), 5);
        assert_eq!(
            blocks[0],
            Block::Task {
                checked: true,
                level: 0,
                inline: vec![InlineNode::Text("done".into())]
            }
        );
        assert_eq!(
            blocks[1],
            Block::Task {
                checked: false,
                level: 0,
                inline: vec![InlineNode::Text("pending".into())]
            }
        );
        assert_eq!(
            blocks[2],
            Block::Task {
                checked: false,
                level: 1,
                inline: vec![InlineNode::Text("subtask".into())]
            }
        );
        assert_eq!(
            blocks[3],
            Block::Unordered {
                level: 1,
                inline: vec![InlineNode::Text("sub".into())]
            }
        );
        assert_eq!(
            blocks[4],
            Block::Ordered {
                level: 0,
                index: "1".into(),
                inline: vec![InlineNode::Text("first".into())]
            }
        );
    }

    #[test]
    fn test_multibyte_indent_does_not_panic() {
        // A-02 / FR-002: un espacio Unicode multibyte como indentación no debe
        // usarse como índice de bytes (antes: panic por corte de codepoint).
        let blocks = parse_markdown("\u{00a0}- item\n\u{00a0}1. ordered\n\u{00a0}- [ ] task");
        assert!(blocks.iter().all(|b| !matches!(b, Block::Unordered { .. })));
        assert_eq!(blocks.len(), 3);
    }

    #[test]
    fn test_table_requires_gfm_separator() {
        // A-10 / FR-010: sin línea `|---|` no hay tabla.
        let blocks = parse_markdown("a | b\nc | d");
        assert_eq!(blocks.len(), 2);
        assert!(blocks.iter().all(|b| !matches!(b, Block::Table { .. })));
    }

    #[test]
    fn test_table_keeps_trailing_empty_header_cells() {
        // A-10 / FR-010: la cabecera `| Col1 | Col2 | |` define 3 columnas y
        // las filas cortas se rellenan hasta ese `col_count`.
        let blocks = parse_markdown("| Col1 | Col2 | |\n|---|---|---|\n| a | b |");
        match &blocks[0] {
            Block::Table {
                headers, rows, ..
            } => {
                assert_eq!(headers.len(), 3);
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].len(), 3);
                assert!(rows[0][2].is_empty());
            }
            other => panic!("Se esperaba Table, llegó {other:?}"),
        }
    }

    #[test]
    fn test_tabs_preserved_and_counted_as_one_level() {
        // A-11 / FR-011: el tabulador queda intacto en el bloque de código y
        // equivale a un nivel de sangría en las listas.
        let md = "```makefile\ntarget:\n\tcc main.c\n```\n\t- item";
        let blocks = parse_markdown(md);
        match &blocks[0] {
            Block::CodeBlock { lines, .. } => {
                assert_eq!(lines[1], "\tcc main.c");
            }
            other => panic!("Se esperaba CodeBlock, llegó {other:?}"),
        }
        assert_eq!(
            blocks[1],
            Block::Unordered {
                level: 1,
                inline: vec![InlineNode::Text("item".into())]
            }
        );
    }

    #[test]
    fn test_intraword_underscore_is_literal() {
        // A-12 / FR-012: `_` no abre cursiva en mitad de palabra.
        assert_eq!(
            parse_inline("mi_variable_larga"),
            vec![InlineNode::Text("mi_variable_larga".into())]
        );
        assert_eq!(
            parse_inline("foo__bar__"),
            vec![InlineNode::Text("foo__bar__".into())]
        );
        assert_eq!(
            parse_inline("_hola_"),
            vec![InlineNode::Italic("hola".into())]
        );
    }

    #[test]
    fn test_code_block_closes_only_on_exact_fence() {
        // A-12 / FR-012: una apertura pegada ```rust dentro del bloque no lo cierra.
        let md = "```rust\nfn a() {}\n```rust\nfn b() {}\n```";
        let blocks = parse_markdown(md);
        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            Block::CodeBlock { lines, .. } => {
                assert_eq!(lines, &["fn a() {}".to_string(), "```rust".to_string(), "fn b() {}".to_string()]);
            }
            other => panic!("Se esperaba CodeBlock, llegó {other:?}"),
        }
    }

    #[test]
    fn test_consecutive_quote_lines_form_one_block() {
        // A-27 / FR-021: líneas `>` consecutivas → un único bloque, con `>>`
        // anidado y sin literales `>`.
        let blocks = parse_markdown("> línea 1\n> línea 2\n>> anidada");
        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            Block::Quote { inline } => {
                let text = inline_visible_text(inline);
                assert!(!text.contains('>'));
                assert!(text.contains('\n'));
                assert!(text.contains("línea 1"));
                assert!(text.contains("anidada"));
            }
            other => panic!("Se esperaba Quote, llegó {other:?}"),
        }
    }

    #[test]
    fn test_image_with_empty_alt_is_supported() {
        // A-07 / FR-007: `![](url)` es válido y `visible_text()` es exactamente
        // lo que el renderizador dibuja.
        let nodes = parse_inline("![](a.png)");
        assert_eq!(
            nodes,
            vec![InlineNode::Image {
                alt: String::new(),
                target: "a.png".into()
            }]
        );
        assert_eq!(nodes[0].visible_text(), "🖼 [img]");
        assert_eq!(
            parse_inline("![Diagrama](a.png)")[0].visible_text(),
            "🖼 [Diagrama]"
        );
    }

    #[test]
    fn test_slugify_heading_anchors() {
        assert_eq!(slugify("Instalación rápida!"), "instalación-rápida");
        assert_eq!(slugify("Foo Bar"), "foo-bar");
        assert_eq!(slugify("mi_variable"), "mi_variable");
    }

    #[test]
    fn test_searchable_text_matches_rendered_content() {
        // A-08 / FR-008: ni el lenguaje del fence, ni las filas ocultas, ni el
        // separador sintético " | " son texto indexado.
        let code = parse_markdown("```makefile\ntarget:\n```");
        assert!(!code[0].searchable_text().contains("makefile"));

        let mut md = String::from("| h |\n|---|\n");
        for n in 0..600 {
            md.push_str(&format!("| fila{n} |\n"));
        }
        let table = parse_markdown(&md);
        let indexed = table[0].searchable_text();
        assert!(indexed.contains("fila0"));
        assert!(!indexed.contains("fila550"));
        assert!(!indexed.contains(" | "));
    }

    #[test]
    fn test_quickstart_fixture_parses_without_panic() {
        // quickstart.md §2: el fixture completo de validación, con tabulador
        // real, `>>`, cabecera de 3 columnas y bloque makefile.
        let md = "- [ ] Padre\n  - [ ] Hija\n\t- Con tabulador\n\n\
                  > Cita línea 1\n> Cita línea 2\n>> Anidada\n\n\
                  | Col1 | Col2 | |\n|---|---|---|\n| a | b | c |\n\n\
                  ```makefile\ntarget:\n\tcc main.c\n```\n\n\
                  mi_variable_larga\n";
        let blocks = parse_markdown(md);

        // Tarea anidada + viñeta con tabulador (un nivel).
        assert_eq!(
            blocks[0],
            Block::Task {
                checked: false,
                level: 0,
                inline: vec![InlineNode::Text("Padre".into())]
            }
        );
        assert_eq!(
            blocks[1],
            Block::Task {
                checked: false,
                level: 1,
                inline: vec![InlineNode::Text("Hija".into())]
            }
        );
        assert_eq!(
            blocks[2],
            Block::Unordered {
                level: 1,
                inline: vec![InlineNode::Text("Con tabulador".into())]
            }
        );

        // Cita agrupada en un solo bloque, sin literales `>`.
        let quotes: Vec<_> = blocks
            .iter()
            .filter(|b| matches!(b, Block::Quote { .. }))
            .collect();
        assert_eq!(quotes.len(), 1);
        let text = inline_visible_text(match quotes[0] {
            Block::Quote { inline } => inline,
            _ => unreachable!(),
        });
        assert!(text.contains("Cita línea 1\nCita línea 2"));
        assert!(text.contains("Anidada"));
        assert!(!text.contains('>'));

        // Tabla de 3 columnas con la celda vacía de la cabecera conservada.
        let table = blocks
            .iter()
            .find_map(|b| match b {
                Block::Table {
                    headers,
                    alignments,
                    ..
                } => Some((headers.clone(), alignments.clone())),
                _ => None,
            })
            .expect("debe haber tabla");
        assert_eq!(table.0.len(), 3);
        assert!(table.0[2].is_empty());
        assert_eq!(table.1.len(), 3);

        // Bloque de código con el tabulador literal y sin el lenguaje indexado.
        let code = blocks
            .iter()
            .find_map(|b| match b {
                Block::CodeBlock { lines, .. } => Some(lines.clone()),
                _ => None,
            })
            .expect("debe haber bloque de código");
        assert_eq!(code, vec!["target:".to_string(), "\tcc main.c".to_string()]);

        // `mi_variable_larga` es texto literal, no cursiva.
        assert!(
            blocks
                .iter()
                .any(|b| matches!(b, Block::Paragraph { inline }
                    if inline.iter().any(|n| matches!(n, InlineNode::Text(t) if t == "mi_variable_larga"))))
        );
    }

    #[test]
    fn test_parse_code_block() {
        let md = "```rust\nfn main() {}\n```";
        let blocks = parse_markdown(md);
        assert_eq!(
            blocks,
            vec![Block::CodeBlock {
                language: "rust".into(),
                lines: vec!["fn main() {}".into()],
            }]
        );
    }

    #[test]
    fn test_parse_table_with_empty_cells_and_alignments() {
        let md = "| Option | Flag | Default |\n|:---|:---:|---:|\n| `--foo` | | **1.0** |";
        let blocks = parse_markdown(md);
        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            Block::Table {
                headers,
                alignments,
                rows,
            } => {
                assert_eq!(headers.len(), 3);
                assert_eq!(
                    alignments,
                    &vec![ColumnAlign::Left, ColumnAlign::Center, ColumnAlign::Right]
                );
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0][0], vec![InlineNode::Code("--foo".into())]);
                assert!(rows[0][1].is_empty());
                assert_eq!(rows[0][2], vec![InlineNode::Bold("1.0".into())]);
            }
            other => panic!("Se esperaba Table, llegó {other:?}"),
        }
    }

    #[test]
    fn test_pipe_in_list_is_not_table() {
        let blocks = parse_markdown("- item | other");
        assert!(matches!(blocks[0], Block::Unordered { .. }));
    }
}
