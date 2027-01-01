//! Parser Markdown puro y sin dependencias gráficas para LightMD.
//!
//! Este módulo es la **fachada pública** del motor Markdown. El AST es
//! recursivo (véase `data-model.md` §1–§2): los nodos inline pueden contener
//! otros nodos inline y los bloques contenedores (citas y listas) contienen
//! bloques hijos. El motor inline vive en [`crate::inline`] y el de bloques en
//! [`crate::block`]; aquí se declaran los tipos compartidos, la resolución de
//! notas al pie y las utilidades históricas (`slugify`, `is_horizontal_rule`…).

use std::collections::{HashMap, HashSet};

pub use crate::callout::CalloutKind;
pub use crate::frontmatter::FrontmatterEntry;

/// Máximo de filas de tabla realmente dibujadas (`A-08`): el buscador sólo
/// indexa las filas que el renderizador muestra.
pub const MAX_TABLE_ROWS: usize = 500;

/// FR-018: profundidad máxima de anidamiento inline.
pub const MAX_INLINE_DEPTH: usize = 32;

/// FR-018: profundidad máxima de contenedores de bloque.
pub const MAX_BLOCK_DEPTH: usize = 64;

/// FR-049: notas al pie por documento.
pub const MAX_FOOTNOTES: usize = 10_000;

/// FR-049: definiciones de referencia por documento.
pub const MAX_LINK_REFS: usize = 10_000;

/// Nodo inline del AST. Las variantes de énfasis y los enlaces contienen
/// `children` para representar formato anidado (`**a *b* c**`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineNode {
    Text(String),
    Bold(Vec<InlineNode>),
    Italic(Vec<InlineNode>),
    Strikethrough(Vec<InlineNode>),
    Code(String),
    Link {
        children: Vec<InlineNode>,
        target: String,
        title: Option<String>,
    },
    Image {
        alt: String,
        target: String,
        title: Option<String>,
    },
    Autolink {
        label: String,
        target: String,
    },
    FootnoteRef {
        id: String,
        number: usize,
    },
    Html(String),
    /// Enlace interno de Obsidian `[[destino]]` / `[[destino|alias]]`
    /// (data-model.md §1.1). Guarda la forma cruda: la resolución contra el
    /// directorio del documento ocurre al hacer clic, en el visor.
    WikiLink {
        target: String,
        anchor: Option<String>,
        alias: Option<String>,
    },
    /// Comentario inline de Obsidian `%%texto%%` (data-model.md §1.2). No se
    /// dibuja ni se indexa (decisión Q2 del negocio, 2027-01-01).
    Comment {
        content: String,
    },
}

impl InlineNode {
    /// Texto plano visible del nodo. Es la fuente de verdad para la búsqueda y
    /// para las pruebas de conformidad (`data-model.md` §1).
    pub fn visible_text(&self) -> String {
        match self {
            InlineNode::Text(s) | InlineNode::Code(s) | InlineNode::Html(s) => s.clone(),
            InlineNode::Bold(children)
            | InlineNode::Italic(children)
            | InlineNode::Strikethrough(children) => inline_visible_text(children),
            InlineNode::Link { children, .. } => inline_visible_text(children),
            // A-07 / D-03: debe devolver exactamente lo que el renderizador dibuja.
            InlineNode::Image { alt, .. } => {
                if alt.is_empty() {
                    "🖼 [img]".to_string()
                } else {
                    format!("🖼 [{alt}]")
                }
            }
            InlineNode::Autolink { label, .. } => label.clone(),
            InlineNode::FootnoteRef { number, .. } => format!("[{number}]"),
            InlineNode::WikiLink {
                target,
                anchor,
                alias,
            } => wikilink_visible_text(target, anchor, alias),
            // Q2 del negocio (2027-01-01): los comentarios no se dibujan ni se
            // indexan; su texto original permanece en el AST para trazabilidad.
            InlineNode::Comment { .. } => String::new(),
        }
    }
}

/// Texto visible de un *wikilink* (`data-model.md` §1.1): el alias si existe y
/// no está vacío; en caso contrario, el destino crudo tal como se escribió
/// (incluida el ancla `#…` si la llevaba). Es lo que se dibuja y lo que indexa
/// `Ctrl+F` (regla `A-08`).
pub fn wikilink_visible_text(
    target: &str,
    anchor: &Option<String>,
    alias: &Option<String>,
) -> String {
    if let Some(alias) = alias {
        if !alias.is_empty() {
            return alias.clone();
        }
    }
    let mut raw = target.to_string();
    if let Some(anchor) = anchor {
        raw.push('#');
        raw.push_str(anchor);
    }
    raw
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnAlign {
    Left,
    Center,
    Right,
}

/// Elemento de una lista. `task = Some(true)` es `[x]`, `Some(false)` es
/// `[ ]` y `None` es un elemento normal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

/// Nota al pie ya numerada y con su contenido parseado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FootnoteNote {
    pub id: String,
    pub number: usize,
    pub blocks: Vec<Block>,
}

/// Bloque del AST recursivo.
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
        blocks: Vec<Block>,
    },
    List {
        ordered: bool,
        start: u64,
        tight: bool,
        items: Vec<ListItem>,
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
    Html(String),
    Blank,
    Frontmatter {
        entries: Vec<FrontmatterEntry>,
        raw: String,
    },
    Callout {
        kind: CalloutKind,
        title: Option<Vec<InlineNode>>,
        blocks: Vec<Block>,
    },
    FootnoteSection {
        notes: Vec<FootnoteNote>,
    },
}

impl Block {
    /// Texto plano visible del bloque (usado para búsqueda en el documento).
    pub fn searchable_text(&self) -> String {
        match self {
            Block::Heading { inline, .. } | Block::Paragraph { inline } => {
                inline_visible_text(inline)
            }
            Block::Quote { blocks } => join_block_text(blocks),
            Block::List { items, .. } => {
                let mut parts: Vec<String> = Vec::with_capacity(items.len());
                for item in items {
                    parts.push(join_block_text(&item.blocks));
                }
                parts.join("\n")
            }
            Block::CodeBlock { lines, .. } => {
                // A-08: el identificador del lenguaje no se indexa.
                lines.join("\n")
            }
            Block::Table { headers, rows, .. } => {
                // A-08: celda a celda y sólo sobre las filas visibles.
                let mut parts: Vec<String> = Vec::with_capacity(1 + rows.len());
                let header_str: Vec<String> =
                    headers.iter().map(|c| inline_visible_text(c)).collect();
                parts.push(header_str.join("\n"));
                for row in rows.iter().take(MAX_TABLE_ROWS) {
                    let row_str: Vec<String> = row.iter().map(|c| inline_visible_text(c)).collect();
                    parts.push(row_str.join("\n"));
                }
                parts.join("\n")
            }
            Block::Html(s) => s.clone(),
            Block::Frontmatter { entries, raw } => {
                if !entries.is_empty() {
                    entries
                        .iter()
                        .map(crate::frontmatter::entry_visible_text)
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    raw.clone()
                }
            }
            Block::Callout {
                kind,
                title,
                blocks,
            } => {
                let title_text = match title {
                    Some(nodes) => inline_visible_text(nodes),
                    None => kind.default_title(),
                };
                let body_text = join_block_text(blocks);
                match (title_text.is_empty(), body_text.is_empty()) {
                    (false, false) => format!("{title_text}\n{body_text}"),
                    (false, true) => title_text,
                    (true, false) => body_text,
                    (true, true) => String::new(),
                }
            }
            Block::FootnoteSection { notes } => {
                let mut parts: Vec<String> = Vec::with_capacity(notes.len());
                for note in notes {
                    parts.push(join_block_text(&note.blocks));
                }
                parts.join("\n")
            }
            Block::HorizontalRule | Block::Blank => String::new(),
        }
    }
}

fn join_block_text(blocks: &[Block]) -> String {
    blocks
        .iter()
        .map(Block::searchable_text)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn inline_visible_text(nodes: &[InlineNode]) -> String {
    let mut out = String::new();
    for node in nodes {
        out.push_str(&node.visible_text());
    }
    out
}

/// Definición de referencia (`[id]: destino "título"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRef {
    pub target: String,
    pub title: Option<String>,
}

/// Diagnóstico opcional del parser. Nunca se muestra como error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseWarning {
    DuplicateDefinition { id: String },
    UnusedFootnote { id: String },
    UnresolvedReference { id: String },
    DepthLimit { kind: String },
}

/// Contexto de documento con las definiciones recolectadas.
#[derive(Debug, Clone, Default)]
pub struct DocumentContext {
    pub link_refs: HashMap<String, LinkRef>,
    pub footnote_defs: HashMap<String, Vec<Block>>,
    pub footnote_order: Vec<String>,
    pub warnings: Vec<ParseWarning>,
}

/// Referencias que necesita el motor inline durante el parseo.
pub(crate) struct InlineRefs<'a> {
    pub link_refs: &'a HashMap<String, LinkRef>,
    pub footnote_ids: &'a HashSet<String>,
}

/// Parsea tokens inline sin contexto de documento. Las referencias sin
/// definición quedan literales.
pub fn parse_inline(text: &str) -> Vec<InlineNode> {
    crate::inline::parse_inline_with(text, None, true, 0)
}

/// Normaliza un identificador de referencia: minúsculas, espacios y
/// tabuladores colapsados, extremos recortados.
pub(crate) fn normalize_reference_id(id: &str) -> String {
    let mut out = String::with_capacity(id.len());
    let mut last_space = false;
    for ch in id.chars() {
        if ch.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            // Plegado de caso completo de CommonMark: `ß` y `ẞ` equivalen a
            // `ss` (ejemplo 540 de la suite: `[ẞ]` resuelve contra `[SS]`).
            if ch == 'ß' || ch == 'ẞ' {
                out.push_str("ss");
            } else {
                for lowered in ch.to_lowercase() {
                    out.push(lowered);
                }
            }
            last_space = false;
        }
    }
    out.trim().to_string()
}

/// Indentación inicial de una línea: devuelve el desplazamiento **en bytes**
/// y el número de **columnas** visibles. Cada espacio vale 1 columna y cada
/// tabulador 2 (A-11 / FR-011).
pub(crate) fn indent_columns(line: &str) -> (usize, usize) {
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

/// FR-001 / CommonMark §2.4: desescapa `\` + puntuación ASCII.
pub fn unescape_ascii_punct(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(&next) = chars.peek() {
                if next.is_ascii_punctuation() {
                    out.push(next);
                    chars.next();
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out
}

pub fn is_horizontal_rule(line: &str) -> bool {
    // CommonMark §4.1: la sangría de una regla horizontal es de 0–3 columnas;
    // con 4 o más es código indentado (ejemplos 48 y 100 de la suite).
    if indent_columns(line).1 > 3 {
        return false;
    }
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

/// Slug de ancla estilo GFM para un encabezado (A-03 / FR-003).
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

fn collect_footnote_order(blocks: &[Block], order: &mut Vec<String>) {
    for block in blocks {
        match block {
            Block::Heading { inline, .. } | Block::Paragraph { inline } => {
                collect_refs_inline(inline, order);
            }
            Block::Quote { blocks } => collect_footnote_order(blocks, order),
            Block::Callout { title, blocks, .. } => {
                if let Some(nodes) = title {
                    collect_refs_inline(nodes, order);
                }
                collect_footnote_order(blocks, order);
            }
            Block::List { items, .. } => {
                for item in items {
                    collect_footnote_order(&item.blocks, order);
                }
            }
            Block::Table { headers, rows, .. } => {
                for cell in headers {
                    collect_refs_inline(cell, order);
                }
                for row in rows {
                    for cell in row {
                        collect_refs_inline(cell, order);
                    }
                }
            }
            Block::FootnoteSection { .. }
            | Block::Frontmatter { .. }
            | Block::CodeBlock { .. }
            | Block::Html(_)
            | Block::HorizontalRule
            | Block::Blank => {}
        }
    }
}

fn collect_refs_inline(nodes: &[InlineNode], order: &mut Vec<String>) {
    for node in nodes {
        match node {
            InlineNode::FootnoteRef { id, .. } => {
                if !order.iter().any(|known| known == id) {
                    order.push(id.clone());
                }
            }
            InlineNode::Bold(children)
            | InlineNode::Italic(children)
            | InlineNode::Strikethrough(children) => collect_refs_inline(children, order),
            InlineNode::Link { children, .. } => collect_refs_inline(children, order),
            _ => {}
        }
    }
}

fn assign_footnote_numbers(blocks: &mut [Block], numbers: &HashMap<String, usize>) {
    for block in blocks {
        match block {
            Block::Heading { inline, .. } | Block::Paragraph { inline } => {
                assign_refs_inline(inline, numbers);
            }
            Block::Quote { blocks } => assign_footnote_numbers(blocks, numbers),
            Block::Callout { title, blocks, .. } => {
                if let Some(nodes) = title {
                    assign_refs_inline(nodes, numbers);
                }
                assign_footnote_numbers(blocks, numbers);
            }
            Block::List { items, .. } => {
                for item in items {
                    assign_footnote_numbers(&mut item.blocks, numbers);
                }
            }
            Block::Table { headers, rows, .. } => {
                for cell in headers {
                    assign_refs_inline(cell, numbers);
                }
                for row in rows {
                    for cell in row {
                        assign_refs_inline(cell, numbers);
                    }
                }
            }
            Block::FootnoteSection { .. }
            | Block::Frontmatter { .. }
            | Block::CodeBlock { .. }
            | Block::Html(_)
            | Block::HorizontalRule
            | Block::Blank => {}
        }
    }
}

fn assign_refs_inline(nodes: &mut [InlineNode], numbers: &HashMap<String, usize>) {
    for node in nodes {
        match node {
            InlineNode::FootnoteRef { id, number } => {
                if let Some(n) = numbers.get(id) {
                    *number = *n;
                }
            }
            InlineNode::Bold(children)
            | InlineNode::Italic(children)
            | InlineNode::Strikethrough(children) => assign_refs_inline(children, numbers),
            InlineNode::Link { children, .. } => assign_refs_inline(children, numbers),
            _ => {}
        }
    }
}

/// Parsea un documento Markdown completo en bloques estructurados.
///
/// Es una función pura: no accede al sistema de archivos, a la red ni a
/// variables de entorno. Dos llamadas con la misma entrada devuelven el mismo
/// AST.
pub fn parse_markdown(markdown: &str) -> Vec<Block> {
    if markdown.is_empty() {
        return Vec::new();
    }

    let output = crate::block::parse_document(markdown);

    // El contenido de las notas se parsea una vez que todas las definiciones
    // de referencia del documento están disponibles.
    let mut footnote_defs: HashMap<String, Vec<Block>> = HashMap::new();
    for (id, raw_lines) in &output.footnote_raw {
        if footnote_defs.contains_key(id) {
            continue;
        }
        let content = raw_lines.join("\n");
        let parsed =
            crate::block::parse_fragment(&content, &output.link_refs, &output.footnote_ids);
        footnote_defs.insert(id.clone(), parsed);
    }

    let mut blocks = output.blocks;
    let mut order: Vec<String> = Vec::new();
    collect_footnote_order(&blocks, &mut order);

    let mut numbers: HashMap<String, usize> = HashMap::new();
    for (idx, id) in order.iter().enumerate() {
        numbers.insert(id.clone(), idx + 1);
    }
    assign_footnote_numbers(&mut blocks, &numbers);

    let mut notes: Vec<FootnoteNote> = Vec::new();
    for id in &order {
        if let Some(note_blocks) = footnote_defs.get(id) {
            if note_blocks.is_empty() {
                continue;
            }
            notes.push(FootnoteNote {
                id: id.clone(),
                number: numbers[id],
                blocks: note_blocks.clone(),
            });
        }
    }
    if !notes.is_empty() {
        blocks.push(Block::FootnoteSection { notes });
    }

    blocks
}

/// Parsea el documento y devuelve también el contexto de definiciones.
pub fn parse_markdown_with_context(markdown: &str) -> (Vec<Block>, DocumentContext) {
    let output = crate::block::parse_document(markdown);
    let mut ctx = DocumentContext {
        link_refs: output.link_refs.clone(),
        ..Default::default()
    };
    let blocks = parse_markdown(markdown);
    // Reconstruir el orden de notas para exponerlo en el contexto.
    let mut order = Vec::new();
    collect_footnote_order(&blocks, &mut order);
    ctx.footnote_order = order;
    ctx.warnings = output.warnings;
    (blocks, ctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Vec<InlineNode> {
        vec![InlineNode::Text(s.to_string())]
    }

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
        assert_eq!(parse_inline("hello world"), text("hello world"));
        assert_eq!(
            parse_inline("**bold**"),
            vec![InlineNode::Bold(text("bold"))]
        );
        assert_eq!(
            parse_inline("*italic*"),
            vec![InlineNode::Italic(text("italic"))]
        );
        assert_eq!(
            parse_inline("`code`"),
            vec![InlineNode::Code("code".into())]
        );
        assert_eq!(
            parse_inline("~~tachado~~"),
            vec![InlineNode::Strikethrough(text("tachado"))]
        );
        assert_eq!(
            parse_inline("[label](url)"),
            vec![InlineNode::Link {
                children: text("label"),
                target: "url".into(),
                title: None
            }]
        );
        assert_eq!(
            parse_inline("![alt](url.png)"),
            vec![InlineNode::Image {
                alt: "alt".into(),
                target: "url.png".into(),
                title: None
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
                InlineNode::Bold(text("bold")),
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
                inline: text("Title")
            }
        );
        assert_eq!(
            blocks[1],
            Block::Heading {
                level: 2,
                inline: text("Sub")
            }
        );
        assert_eq!(
            blocks[2],
            Block::Quote {
                blocks: vec![Block::Paragraph {
                    inline: text("cita")
                }]
            }
        );
    }

    #[test]
    fn test_parse_lists_and_tasks() {
        let md = "- [x] done\n- [ ] pending\n  - [ ] subtask\n  * sub\n1. first";
        let blocks = parse_markdown(md);
        // Dos listas: una no ordenada con dos elementos y una ordenada.
        assert_eq!(blocks.len(), 2);
        match &blocks[0] {
            Block::List {
                ordered,
                items,
                tight,
                ..
            } => {
                assert!(!ordered);
                assert_eq!(items.len(), 2);
                assert!(*tight);
                assert_eq!(items[0].task, Some(true));
                assert_eq!(items[1].task, Some(false));
                // La subtarea y la viñeta anidada viven dentro del segundo item.
                assert!(matches!(items[1].blocks.last(), Some(Block::List { .. })));
            }
            other => panic!("Se esperaba lista, llegó {other:?}"),
        }
        match &blocks[1] {
            Block::List {
                ordered,
                start,
                items,
                ..
            } => {
                assert!(ordered);
                assert_eq!(*start, 1);
                assert_eq!(items.len(), 1);
            }
            other => panic!("Se esperaba lista ordenada, llegó {other:?}"),
        }
    }

    #[test]
    fn test_multibyte_indent_does_not_panic() {
        // A-02 / FR-002: un espacio Unicode multibyte como indentación no debe
        // usarse como índice de bytes (antes: panic por corte de codepoint).
        let blocks = parse_markdown("\u{00a0}- item\n\u{00a0}1. ordered\n\u{00a0}- [ ] task");
        assert_eq!(blocks.len(), 1);
        assert!(matches!(blocks[0], Block::Paragraph { .. }));
    }

    #[test]
    fn test_table_requires_gfm_separator() {
        // A-10 / FR-010: sin línea `|---|` no hay tabla.
        let blocks = parse_markdown("a | b\nc | d");
        assert_eq!(blocks.len(), 1);
        assert!(matches!(blocks[0], Block::Paragraph { .. }));
    }

    #[test]
    fn test_table_keeps_trailing_empty_header_cells() {
        // A-10 / FR-010: la cabecera `| Col1 | Col2 | |` define 3 columnas y
        // las filas cortas se rellenan hasta ese `col_count`.
        let blocks = parse_markdown("| Col1 | Col2 | |\n|---|---|---|\n| a | b |");
        match &blocks[0] {
            Block::Table { headers, rows, .. } => {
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
        // A-11 / FR-011: el tabulador queda intacto en el bloque de código.
        let md = "```makefile\ntarget:\n\tcc main.c\n```";
        let blocks = parse_markdown(md);
        match &blocks[0] {
            Block::CodeBlock { lines, .. } => {
                assert_eq!(lines[1], "\tcc main.c");
            }
            other => panic!("Se esperaba CodeBlock, llegó {other:?}"),
        }
    }

    #[test]
    fn test_intraword_underscore_is_literal() {
        // A-12 / FR-012: `_` no abre cursiva en mitad de palabra.
        assert_eq!(parse_inline("mi_variable_larga"), text("mi_variable_larga"));
        assert_eq!(parse_inline("foo__bar__"), text("foo__bar__"));
        assert_eq!(
            parse_inline("_hola_"),
            vec![InlineNode::Italic(text("hola"))]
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
                assert_eq!(
                    lines,
                    &[
                        "fn a() {}".to_string(),
                        "```rust".to_string(),
                        "fn b() {}".to_string()
                    ]
                );
            }
            other => panic!("Se esperaba CodeBlock, llegó {other:?}"),
        }
    }

    #[test]
    fn test_consecutive_quote_lines_form_one_block() {
        // A-27 / FR-021: líneas `>` consecutivas → un único bloque.
        let blocks = parse_markdown("> línea 1\n> línea 2\n>> anidada");
        assert_eq!(blocks.len(), 1);
        match &blocks[0] {
            Block::Quote { blocks } => {
                let text = join_block_text(blocks);
                assert!(!text.contains('>'));
                assert!(text.contains("línea 1"));
                assert!(text.contains("anidada"));
            }
            other => panic!("Se esperaba Quote, llegó {other:?}"),
        }
    }

    #[test]
    fn test_image_with_empty_alt_is_supported() {
        // A-07 / FR-007: `![](url)` es válido.
        let nodes = parse_inline("![](a.png)");
        assert_eq!(
            nodes,
            vec![InlineNode::Image {
                alt: String::new(),
                target: "a.png".into(),
                title: None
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
        let md = "- [ ] Padre\n  - [ ] Hija\n\t- Con tabulador\n\n\
                  > Cita línea 1\n> Cita línea 2\n>> Anidada\n\n\
                  | Col1 | Col2 | |\n|---|---|---|\n| a | b | c |\n\n\
                  ```makefile\ntarget:\n\tcc main.c\n```\n\n\
                  mi_variable_larga\n";
        let blocks = parse_markdown(md);

        let list = blocks
            .iter()
            .find_map(|b| match b {
                Block::List { items, .. } => Some(items),
                _ => None,
            })
            .expect("debe haber lista");
        assert_eq!(list[0].task, Some(false));

        let quote = blocks
            .iter()
            .find_map(|b| match b {
                Block::Quote { blocks } => Some(join_block_text(blocks)),
                _ => None,
            })
            .expect("debe haber cita");
        assert!(quote.contains("Cita línea 1"));
        assert!(quote.contains("Anidada"));
        assert!(!quote.contains('>'));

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

        let code = blocks
            .iter()
            .find_map(|b| match b {
                Block::CodeBlock { lines, .. } => Some(lines.clone()),
                _ => None,
            })
            .expect("debe haber bloque de código");
        assert_eq!(code, vec!["target:".to_string(), "\tcc main.c".to_string()]);

        assert!(blocks.iter().any(|b| matches!(b, Block::Paragraph { inline }
            if inline.iter().any(|n| matches!(n, InlineNode::Text(t) if t == "mi_variable_larga")))));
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
                assert_eq!(rows[0][2], vec![InlineNode::Bold(text("1.0"))]);
            }
            other => panic!("Se esperaba Table, llegó {other:?}"),
        }
    }

    #[test]
    fn test_pipe_in_list_is_not_table() {
        let blocks = parse_markdown("- item | other");
        assert!(matches!(blocks[0], Block::List { .. }));
    }

    #[test]
    fn test_backslash_escapes_ascii_punctuation() {
        assert_eq!(parse_inline("\\*no cursiva\\*"), text("*no cursiva*"));
        assert_eq!(parse_inline("\\|"), text("|"));
        assert_eq!(parse_inline("\\`no código\\`"), text("`no código`"));
        assert_eq!(parse_inline("\\\\"), text("\\"));
        assert_eq!(parse_inline("\\a"), text("\\a"));
        assert_eq!(parse_inline("fin \\"), text("fin \\"));
    }

    #[test]
    fn test_escaped_delimiters_do_not_open_or_close_inline_format() {
        assert_eq!(
            parse_inline("*a\\*b*"),
            vec![InlineNode::Italic(text("a*b"))]
        );
        assert_eq!(
            parse_inline("**a\\*b**"),
            vec![InlineNode::Bold(text("a*b"))]
        );
        assert_eq!(
            parse_inline("\\*\\*no negrita\\*\\*"),
            text("**no negrita**")
        );
    }

    #[test]
    fn test_escapes_do_not_apply_inside_code() {
        assert_eq!(parse_inline("`\\*`"), vec![InlineNode::Code("\\*".into())]);
        let blocks = parse_markdown("```\n\\*\n```");
        assert_eq!(
            blocks,
            vec![Block::CodeBlock {
                language: String::new(),
                lines: vec!["\\*".into()],
            }]
        );
    }

    #[test]
    fn test_searchable_text_uses_unescaped_text() {
        let blocks = parse_markdown("\\*ejemplo\\*");
        assert_eq!(blocks[0].searchable_text(), "*ejemplo*");
    }

    #[test]
    fn test_tilde_and_long_fences() {
        let blocks = parse_markdown("~~~\n```\n~~~");
        assert_eq!(
            blocks,
            vec![Block::CodeBlock {
                language: String::new(),
                lines: vec!["```".into()],
            }]
        );

        let blocks = parse_markdown("````rust\n```\n````");
        assert_eq!(
            blocks,
            vec![Block::CodeBlock {
                language: "rust".into(),
                lines: vec!["```".into()],
            }]
        );

        let blocks = parse_markdown("~~~\nsin cierre");
        assert_eq!(
            blocks,
            vec![Block::CodeBlock {
                language: String::new(),
                lines: vec!["sin cierre".into()],
            }]
        );
    }

    #[test]
    fn test_fence_open_rejects_backticks_in_info_string() {
        assert!(crate::block::parse_fence_open("```a`b").is_none());
        assert!(crate::block::parse_fence_open("~~~a`b").is_some());
        assert!(crate::block::parse_fence_open("``").is_none());
        let blocks = parse_markdown("```bash title=\"install.sh\" {1-3}\necho ok\n```");
        match &blocks[0] {
            Block::CodeBlock { language, lines } => {
                assert_eq!(language, "bash");
                assert_eq!(lines, &["echo ok".to_string()]);
            }
            other => panic!("Se esperaba CodeBlock, llegó {other:?}"),
        }
        // A-08: el identificador del lenguaje no se indexa en la búsqueda.
        assert!(!blocks[0].searchable_text().contains("bash"));
        assert_eq!(blocks[0].searchable_text(), "echo ok");
    }

    #[test]
    fn test_setext_headings() {
        let blocks = parse_markdown("Título\n===\n\nSubtítulo\n---");
        assert_eq!(
            blocks[0],
            Block::Heading {
                level: 1,
                inline: text("Título")
            }
        );
        assert_eq!(blocks[1], Block::Blank);
        assert_eq!(
            blocks[2],
            Block::Heading {
                level: 2,
                inline: text("Subtítulo")
            }
        );
    }

    #[test]
    fn test_setext_keeps_horizontal_rule_outside_paragraphs() {
        assert_eq!(parse_markdown("---"), vec![Block::HorizontalRule]);
        assert_eq!(
            parse_markdown("texto\n\n---"),
            vec![
                Block::Paragraph {
                    inline: text("texto")
                },
                Block::Blank,
                Block::HorizontalRule
            ]
        );
        assert_eq!(
            parse_markdown("- item\n---"),
            vec![
                Block::List {
                    ordered: false,
                    start: 1,
                    tight: true,
                    items: vec![ListItem {
                        task: None,
                        blocks: vec![Block::Paragraph {
                            inline: text("item")
                        }]
                    }]
                },
                Block::HorizontalRule
            ]
        );
        assert_eq!(
            parse_markdown("texto\n- - -"),
            vec![
                Block::Paragraph {
                    inline: text("texto")
                },
                Block::HorizontalRule
            ]
        );
    }

    #[test]
    fn test_link_and_image_titles() {
        assert_eq!(
            parse_inline("[a](url \"Desc\")"),
            vec![InlineNode::Link {
                children: text("a"),
                target: "url".into(),
                title: Some("Desc".into())
            }]
        );
        assert_eq!(
            parse_inline("[a](url 'Desc')"),
            vec![InlineNode::Link {
                children: text("a"),
                target: "url".into(),
                title: Some("Desc".into())
            }]
        );
        assert_eq!(
            parse_inline("[a](url (Desc))"),
            vec![InlineNode::Link {
                children: text("a"),
                target: "url".into(),
                title: Some("Desc".into())
            }]
        );
        assert_eq!(
            parse_inline("![alt](img.png \"Pie\")"),
            vec![InlineNode::Image {
                alt: "alt".into(),
                target: "img.png".into(),
                title: Some("Pie".into())
            }]
        );
    }

    #[test]
    fn test_angle_destinations_and_balanced_parentheses() {
        assert_eq!(
            parse_inline("[a](<mi doc.md> \"T\")"),
            vec![InlineNode::Link {
                children: text("a"),
                target: "mi doc.md".into(),
                title: Some("T".into())
            }]
        );
        assert_eq!(
            parse_inline("[w](https://x.org/P_(v2))"),
            vec![InlineNode::Link {
                children: text("w"),
                target: "https://x.org/P_(v2)".into(),
                title: None
            }]
        );
        assert_eq!(
            parse_inline("[a\\]b](url)"),
            vec![InlineNode::Link {
                children: text("a]b"),
                target: "url".into(),
                title: None
            }]
        );
    }

    #[test]
    fn test_invalid_links_stay_literal() {
        assert_eq!(parse_inline("[]()"), text("[]()"));
        assert_eq!(
            parse_inline("[etiqueta](\"solo titulo\")"),
            text("[etiqueta](\"solo titulo\")")
        );
    }

    #[test]
    fn test_link_title_is_not_indexed_for_search() {
        let blocks = parse_markdown("[a](url \"SoloTitulo\")");
        assert_eq!(blocks[0].searchable_text(), "a");
        assert!(!blocks[0].searchable_text().contains("SoloTitulo"));
    }

    // --- Feature 008: referencias, autolinks, anidamiento y notas ---------

    #[test]
    fn test_reference_links_resolve_in_all_forms() {
        let md = "[completa][id] [colapsada][] [abreviada]\n\n[id]: https://a\n[colapsada]: https://b\n[abreviada]: https://c";
        let blocks = parse_markdown(md);
        let text = blocks[0].searchable_text();
        assert!(text.contains("completa"));
        assert!(text.contains("colapsada"));
        assert!(text.contains("abreviada"));
        let links = count_links(&blocks);
        assert_eq!(links, 3);
    }

    #[test]
    fn test_missing_reference_stays_literal() {
        let blocks = parse_markdown("[sin][definicion]");
        assert_eq!(count_links(&blocks), 0);
        assert_eq!(blocks[0].searchable_text(), "[sin][definicion]");
    }

    #[test]
    fn test_first_definition_wins() {
        let md = "[x][id]\n\n[id]: https://primera\n[id]: https://segunda";
        let blocks = parse_markdown(md);
        let targets = collect_link_targets(&blocks);
        assert_eq!(targets, vec!["https://primera".to_string()]);
    }

    #[test]
    fn test_autolinks_angle_and_plain() {
        let nodes = parse_inline("Ver <https://a.example> y https://b.example y www.c.example");
        let autolinks: Vec<&str> = nodes
            .iter()
            .filter_map(|n| match n {
                InlineNode::Autolink { target, .. } => Some(target.as_str()),
                _ => None,
            })
            .collect();
        assert!(autolinks.contains(&"https://a.example"));
        assert!(autolinks.contains(&"https://b.example"));
        assert!(autolinks.contains(&"http://www.c.example"));
    }

    #[test]
    fn test_plain_autolink_trims_trailing_punctuation() {
        let nodes = parse_inline("mira https://a.example/fin.");
        let target = nodes
            .iter()
            .find_map(|n| match n {
                InlineNode::Autolink { target, .. } => Some(target.clone()),
                _ => None,
            })
            .expect("autolink");
        assert_eq!(target, "https://a.example/fin");
    }

    #[test]
    fn test_nested_emphasis() {
        assert_eq!(
            parse_inline("**a *b* c**"),
            vec![InlineNode::Bold(vec![
                InlineNode::Text("a ".into()),
                InlineNode::Italic(text("b")),
                InlineNode::Text(" c".into()),
            ])]
        );
        assert_eq!(
            parse_inline("~~a **b**~~"),
            vec![InlineNode::Strikethrough(vec![
                InlineNode::Text("a ".into()),
                InlineNode::Bold(text("b")),
            ])]
        );
        assert_eq!(
            parse_inline("***x***"),
            vec![InlineNode::Italic(vec![InlineNode::Bold(text("x"))])]
        );
    }

    #[test]
    fn test_unpaired_delimiters_stay_literal() {
        assert_eq!(parse_inline("**sin cierre"), text("**sin cierre"));
        assert_eq!(parse_inline("~~sin cierre"), text("~~sin cierre"));
    }

    #[test]
    fn test_code_span_runs() {
        assert_eq!(
            parse_inline("``a ` b``"),
            vec![InlineNode::Code("a ` b".into())]
        );
        assert_eq!(parse_inline("` a `"), vec![InlineNode::Code("a".into())]);
        assert_eq!(parse_inline("`` ``"), vec![InlineNode::Code(" ".into())]);
    }

    #[test]
    fn test_entities_decode() {
        assert_eq!(parse_inline("&amp; &lt; &#65; &#x42;"), text("& < A B"));
        assert_eq!(parse_inline("&desconocida;"), text("&desconocida;"));
    }

    #[test]
    fn test_footnotes_number_by_first_reference() {
        let md = "Uno[^b] y dos[^a].\n\n[^a]: Nota A\n[^b]: Nota B";
        let blocks = parse_markdown(md);
        let refs = collect_footnote_numbers(&blocks);
        assert_eq!(refs, vec![("b".to_string(), 1), ("a".to_string(), 2)]);
        let section = blocks
            .iter()
            .find_map(|b| match b {
                Block::FootnoteSection { notes } => Some(notes.clone()),
                _ => None,
            })
            .expect("sección de notas");
        assert_eq!(section[0].id, "b");
        assert_eq!(section[0].number, 1);
        assert_eq!(section[1].id, "a");
        assert_eq!(section[1].number, 2);
    }

    #[test]
    fn test_unused_footnote_is_not_emitted() {
        let md = "Texto sin nota.\n\n[^sola]: No usada";
        let blocks = parse_markdown(md);
        assert!(!blocks
            .iter()
            .any(|b| matches!(b, Block::FootnoteSection { .. })));
    }

    #[test]
    fn test_multiline_paragraph_and_soft_break() {
        let blocks = parse_markdown("línea uno\nlínea dos");
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].searchable_text(), "línea uno línea dos");
    }

    #[test]
    fn test_hard_break_from_two_spaces() {
        let blocks = parse_markdown("línea uno  \nlínea dos");
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].searchable_text(), "línea uno\nlínea dos");
    }

    #[test]
    fn test_table_pipe_escape_and_code_span() {
        let md = "| a | b |\n|---|---|\n| x \\| y | `p|q` |";
        let blocks = parse_markdown(md);
        match &blocks[0] {
            Block::Table { rows, .. } => {
                assert_eq!(inline_visible_text(&rows[0][0]), "x | y");
                assert_eq!(inline_visible_text(&rows[0][1]), "p|q");
            }
            other => panic!("Se esperaba Table, llegó {other:?}"),
        }
    }

    #[test]
    fn test_html_block_and_inline_are_literal() {
        let blocks = parse_markdown("<div>\nhola\n</div>");
        assert!(matches!(blocks[0], Block::Html(_)));
        assert_eq!(
            parse_inline("<span>x</span>"),
            vec![
                InlineNode::Html("<span>".into()),
                InlineNode::Text("x".into()),
                InlineNode::Html("</span>".into()),
            ]
        );
    }

    #[test]
    fn test_parse_is_deterministic() {
        let md = "# T\n\n- a\n- b\n\n[^n]: nota\n\nx[^n]";
        assert_eq!(parse_markdown(md), parse_markdown(md));
    }

    #[test]
    fn test_frontmatter_and_callouts_parse_with_search_and_links() {
        // US4 / FR-011 / FR-012: frontmatter YAML, callouts con código/tabla/enlaces/notas,
        // y citas normales preservadas.
        let md = "---\ntitle: Prueba\ntags: [a, b]\n---\n\n\
                  > [!info] Ver [guía](guia.md)[^n]\n\
                  > Detalle del cuerpo.\n\n\
                  > [!warning]\n\
                  > ```bash\n\
                  > echo ok\n\
                  > ```\n\n\
                  > Cita normal\n\n\
                  [^n]: Nota al pie";
        let blocks = parse_markdown(md);
        assert!(matches!(blocks[0], Block::Frontmatter { .. }));
        assert_eq!(blocks[0].searchable_text(), "title: Prueba\ntags: [a, b]");

        let callout1 = blocks.iter().find_map(|b| match b {
            Block::Callout {
                kind: CalloutKind::Info,
                title,
                blocks,
            } => Some((title, blocks)),
            _ => None,
        });
        assert!(callout1.is_some(), "debe existir callout Info");
        let (title1, body1) = callout1.unwrap();
        assert!(title1.is_some());
        assert_eq!(
            collect_link_targets(&blocks),
            vec!["guia.md".to_string()],
            "el enlace en el título del callout debe resolverse"
        );
        assert!(!body1.is_empty());
        let fn_nums = collect_footnote_numbers(&blocks);
        assert!(
            fn_nums.iter().any(|(id, n)| id == "n" && *n == 1),
            "la nota en el título del callout debe numerarse: {fn_nums:?}"
        );

        let callout_warn = blocks.iter().find(|b| {
            matches!(
                b,
                Block::Callout {
                    kind: CalloutKind::Warning,
                    title: None,
                    ..
                }
            )
        });
        assert!(callout_warn.is_some());
        assert!(
            callout_warn
                .unwrap()
                .searchable_text()
                .contains("Advertencia"),
            "el título predeterminado debe indexarse en searchable_text"
        );
        assert!(
            matches!(
                blocks.iter().find(|b| matches!(b, Block::Quote { .. })),
                Some(Block::Quote { .. })
            ),
            "la cita normal debe permanecer como Block::Quote"
        );
    }

    #[test]
    fn test_entities_are_searchable_decoded() {
        // FR-002 / A-08: el carácter decodificado es el texto indexado.
        let blocks = parse_markdown("Camión &aacute;rbol y &ldquo;cita&rdquo;");
        let text = blocks[0].searchable_text();
        assert!(text.contains("árbol"));
        assert!(text.contains("“cita”"));
        assert!(!text.contains("&aacute;"));
    }

    #[test]
    fn test_wikilink_grammar_and_visible_text() {
        // FR-003 / A-75: gramática y texto visible (data-model.md §1.1).
        let nodes = parse_inline("Ver [[Otra Nota]] aqui");
        assert_eq!(
            nodes,
            vec![
                InlineNode::Text("Ver ".into()),
                InlineNode::WikiLink {
                    target: "Otra Nota".into(),
                    anchor: None,
                    alias: None,
                },
                InlineNode::Text(" aqui".into()),
            ]
        );
        assert_eq!(nodes[1].visible_text(), "Otra Nota");

        let nodes = parse_inline("[[Carpeta/Nota|mi alias]]");
        assert_eq!(
            nodes,
            vec![InlineNode::WikiLink {
                target: "Carpeta/Nota".into(),
                anchor: None,
                alias: Some("mi alias".into()),
            }]
        );
        assert_eq!(nodes[0].visible_text(), "mi alias");

        let nodes = parse_inline("[[Nota#Sección]]");
        assert_eq!(
            nodes,
            vec![InlineNode::WikiLink {
                target: "Nota".into(),
                anchor: Some("Sección".into()),
                alias: None,
            }]
        );
        assert_eq!(nodes[0].visible_text(), "Nota#Sección");

        let nodes = parse_inline("[[#Ancla]]");
        assert_eq!(
            nodes,
            vec![InlineNode::WikiLink {
                target: String::new(),
                anchor: Some("Ancla".into()),
                alias: None,
            }]
        );

        let nodes = parse_inline("[[a|b|c]]");
        assert_eq!(
            nodes,
            vec![InlineNode::WikiLink {
                target: "a".into(),
                anchor: None,
                alias: Some("b|c".into()),
            }]
        );
        assert_eq!(nodes[0].visible_text(), "b|c");

        // Formas inválidas quedan literales (data-model.md §2.4).
        assert_eq!(parse_inline("[[]]"), text("[[]]"));
        assert_eq!(parse_inline("[[ ]]"), text("[[ ]]"));
        assert_eq!(parse_inline("[[|#x]]"), text("[[|#x]]"));

        // Literal dentro de code span y de etiqueta de enlace.
        assert_eq!(
            parse_inline("`[[Nota]]`"),
            vec![InlineNode::Code("[[Nota]]".into())]
        );
        let nodes = parse_inline("[ver [[Nota]]](destino)");
        match &nodes[0] {
            InlineNode::Link { children, .. } => {
                assert!(children
                    .iter()
                    .all(|n| !matches!(n, InlineNode::WikiLink { .. })));
            }
            other => panic!("Se esperaba Link, llegó {other:?}"),
        }
    }

    #[test]
    fn test_obsidian_comments_hidden() {
        // FR-004 / A-76: comentarios %%...%% ocultos (gramática; data-model §1.2).
        let nodes = parse_inline("Texto %%privado%% final");
        assert_eq!(
            nodes,
            vec![
                InlineNode::Text("Texto".into()),
                InlineNode::Comment {
                    content: "privado".into(),
                },
                InlineNode::Text(" final".into()),
            ]
        );
        assert_eq!(nodes[1].visible_text(), "");
        let blocks = parse_markdown("Texto %%privado%% final");
        assert_eq!(blocks[0].searchable_text(), "Texto final");

        // Sin pareja de cierre → literal (degradación segura).
        assert_eq!(
            parse_inline("Sin pareja %% aqui"),
            text("Sin pareja %% aqui")
        );
        // Dentro de code span y bloque de código → literal.
        assert_eq!(
            parse_inline("`%%code%%`"),
            vec![InlineNode::Code("%%code%%".into())]
        );
        let blocks = parse_markdown("```\n%%code%%\n```");
        assert_eq!(blocks[0].searchable_text(), "%%code%%");
        // Varios comentarios en el mismo párrafo: el texto se lee continuo.
        let blocks = parse_markdown("uno %%a%% medio %%b%% fin");
        assert_eq!(blocks[0].searchable_text(), "uno medio fin");
        // Comentario en título de callout: oculto igualmente.
        let blocks = parse_markdown("> [!info] Título %%oculto%% visible\n> cuerpo");
        match &blocks[0] {
            Block::Callout { title, .. } => {
                let title_text = crate::parser::inline_visible_text(title.as_deref().unwrap());
                assert!(title_text.contains("Título"));
                assert!(!title_text.contains("oculto"));
            }
            other => panic!("Se esperaba Callout, llegó {other:?}"),
        }
    }

    // --- utilidades de test ------------------------------------------------

    fn count_links(blocks: &[Block]) -> usize {
        fn in_inline(nodes: &[InlineNode]) -> usize {
            nodes
                .iter()
                .map(|n| match n {
                    InlineNode::Link { children, .. } => 1 + in_inline(children),
                    InlineNode::Bold(c) | InlineNode::Italic(c) | InlineNode::Strikethrough(c) => {
                        in_inline(c)
                    }
                    _ => 0,
                })
                .sum()
        }
        blocks
            .iter()
            .map(|b| match b {
                Block::Heading { inline, .. } | Block::Paragraph { inline } => in_inline(inline),
                Block::Quote { blocks } => count_links(blocks),
                Block::Callout { title, blocks, .. } => {
                    title.as_deref().map(in_inline).unwrap_or(0) + count_links(blocks)
                }
                Block::List { items, .. } => items.iter().map(|i| count_links(&i.blocks)).sum(),
                _ => 0,
            })
            .sum()
    }

    fn collect_link_targets(blocks: &[Block]) -> Vec<String> {
        fn in_inline(nodes: &[InlineNode], out: &mut Vec<String>) {
            for n in nodes {
                match n {
                    InlineNode::Link {
                        children, target, ..
                    } => {
                        out.push(target.clone());
                        in_inline(children, out);
                    }
                    InlineNode::Bold(c) | InlineNode::Italic(c) | InlineNode::Strikethrough(c) => {
                        in_inline(c, out)
                    }
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        for b in blocks {
            match b {
                Block::Heading { inline, .. } | Block::Paragraph { inline } => {
                    in_inline(inline, &mut out)
                }
                Block::Quote { blocks } => out.extend(collect_link_targets(blocks)),
                Block::Callout { title, blocks, .. } => {
                    if let Some(nodes) = title {
                        in_inline(nodes, &mut out);
                    }
                    out.extend(collect_link_targets(blocks));
                }
                Block::List { items, .. } => {
                    for item in items {
                        out.extend(collect_link_targets(&item.blocks));
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn collect_footnote_numbers(blocks: &[Block]) -> Vec<(String, usize)> {
        fn in_inline(nodes: &[InlineNode], out: &mut Vec<(String, usize)>) {
            for n in nodes {
                match n {
                    InlineNode::FootnoteRef { id, number } => {
                        out.push((id.clone(), *number));
                    }
                    InlineNode::Bold(c) | InlineNode::Italic(c) | InlineNode::Strikethrough(c) => {
                        in_inline(c, out)
                    }
                    InlineNode::Link { children, .. } => in_inline(children, out),
                    _ => {}
                }
            }
        }
        let mut out = Vec::new();
        for b in blocks {
            match b {
                Block::Heading { inline, .. } | Block::Paragraph { inline } => {
                    in_inline(inline, &mut out)
                }
                Block::Quote { blocks } => out.extend(collect_footnote_numbers(blocks)),
                Block::Callout { title, blocks, .. } => {
                    if let Some(nodes) = title {
                        in_inline(nodes, &mut out);
                    }
                    out.extend(collect_footnote_numbers(blocks));
                }
                Block::List { items, .. } => {
                    for item in items {
                        out.extend(collect_footnote_numbers(&item.blocks));
                    }
                }
                _ => {}
            }
        }
        out
    }
}
