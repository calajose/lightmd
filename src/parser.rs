//! Parser Markdown puro y sin dependencias gráficas para LightMD.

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
            InlineNode::Image { alt, .. } => {
                if alt.is_empty() {
                    "[img]".to_string()
                } else {
                    format!("[{alt}]")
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
            Block::CodeBlock { language, lines } => {
                if language.is_empty() {
                    lines.join("\n")
                } else {
                    format!("{language}\n{}", lines.join("\n"))
                }
            }
            Block::Table { headers, rows, .. } => {
                let mut parts = Vec::with_capacity(1 + rows.len());
                let header_str: Vec<String> =
                    headers.iter().map(|c| inline_visible_text(c)).collect();
                parts.push(header_str.join(" | "));
                for row in rows {
                    let row_str: Vec<String> =
                        row.iter().map(|c| inline_visible_text(c)).collect();
                    parts.push(row_str.join(" | "));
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
            let delim = &rest[..2];
            if let Some(end) = rest[2..].find(delim) {
                if end > 0 && !rest[2..2 + end].contains(&delim[..1]) {
                    flush_literal(&mut literal, &mut nodes);
                    nodes.push(InlineNode::Bold(rest[2..2 + end].to_string()));
                    i += 4 + end;
                    continue;
                }
            }
        }

        // 4. Italic: *...* or _..._
        if rest.starts_with('*') || rest.starts_with('_') {
            let delim = rest.chars().next().unwrap();
            if let Some(end) = rest[1..].find(delim) {
                if end > 0 {
                    flush_literal(&mut literal, &mut nodes);
                    nodes.push(InlineNode::Italic(rest[1..1 + end].to_string()));
                    i += 2 + end;
                    continue;
                }
            }
        }

        // 5. Image: ![alt](target)
        if rest.starts_with("![") {
            if let Some((alt, target, consumed)) = parse_bracket_paren(&rest[1..]) {
                flush_literal(&mut literal, &mut nodes);
                nodes.push(InlineNode::Image { alt, target });
                i += 1 + consumed;
                continue;
            }
        }

        // 6. Link: [label](target)
        if rest.starts_with('[') {
            if let Some((label, target, consumed)) = parse_bracket_paren(rest) {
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

fn parse_bracket_paren(s: &str) -> Option<(String, String, usize)> {
    if !s.starts_with('[') {
        return None;
    }
    let close_bracket = s[1..].find(']')? + 1;
    if close_bracket <= 1 {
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

fn parse_quote(line: &str) -> Option<Block> {
    let trimmed = line.trim_start();
    if let Some(after) = trimmed.strip_prefix('>') {
        let content = after.strip_prefix(' ').unwrap_or(after);
        return Some(Block::Quote {
            inline: parse_inline(content),
        });
    }
    None
}

fn parse_task(line: &str) -> Option<Block> {
    let trimmed = line.trim_start();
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
                });
            }
        }
    }
    None
}

fn parse_unordered(line: &str) -> Option<Block> {
    let indent = line.chars().take_while(|c| c.is_whitespace()).count();
    let trimmed = &line[indent..];
    for prefix in ["- ", "+ ", "* "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return Some(Block::Unordered {
                level: indent / 2,
                inline: parse_inline(rest.trim_start()),
            });
        }
    }
    None
}

fn parse_ordered(line: &str) -> Option<Block> {
    let indent = line.chars().take_while(|c| c.is_whitespace()).count();
    let trimmed = &line[indent..];
    let digit_len = trimmed.chars().take_while(|c| c.is_ascii_digit()).count();
    if digit_len > 0 {
        let digits = &trimmed[..digit_len];
        let after_digits = &trimmed[digit_len..];
        if let Some(rest) = after_digits.strip_prefix('.') {
            if rest.starts_with(char::is_whitespace) {
                return Some(Block::Ordered {
                    level: indent / 2,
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
    let mut parts: Vec<String> = raw.split('|').map(|p| p.trim().to_string()).collect();
    while parts.last().is_some_and(|p| p.is_empty()) {
        parts.pop();
    }
    parts
}

fn parse_table(lines: &[String], i: usize) -> Option<(Block, usize)> {
    if i + 1 >= lines.len() {
        return None;
    }
    let line = &lines[i];
    let next_line = &lines[i + 1];

    if !line.contains('|') || !next_line.contains('|') {
        return None;
    }

    let pipe_count = line.chars().filter(|&c| c == '|').count();
    if pipe_count < 2 && !line.trim_start().starts_with('|') {
        return None;
    }

    let mut raw_rows: Vec<Vec<String>> = Vec::new();
    let mut separator_line: Option<String> = None;
    let mut j = i;

    while j < lines.len() && lines[j].contains('|') {
        if is_table_separator_line(&lines[j]) {
            if separator_line.is_none() {
                separator_line = Some(lines[j].clone());
            }
            j += 1;
            continue;
        }
        let parts = split_table_row(&lines[j]);
        if !parts.is_empty() {
            raw_rows.push(parts);
        }
        j += 1;
    }

    if raw_rows.is_empty() {
        return None;
    }

    let col_count = raw_rows[0].len();
    for row in &mut raw_rows {
        if row.len() < col_count {
            row.resize(col_count, String::new());
        } else if row.len() > col_count {
            row.truncate(col_count);
        }
    }

    let alignments = separator_line
        .as_deref()
        .map(|s| parse_alignments(s, col_count))
        .unwrap_or_else(|| vec![ColumnAlign::Left; col_count]);

    let headers: Vec<Vec<InlineNode>> = raw_rows[0].iter().map(|c| parse_inline(c)).collect();
    let rows: Vec<Vec<Vec<InlineNode>>> = raw_rows[1..]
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

    let normalized = markdown.replace('\t', "    ");
    let lines: Vec<String> = normalized.lines().map(ToString::to_string).collect();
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
                if lines[i].trim().starts_with("```") {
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

        if let Some(b) = parse_quote(line) {
            blocks.push(b);
            i += 1;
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
        let md = "- [x] done\n- [ ] pending\n  * sub\n1. first";
        let blocks = parse_markdown(md);
        assert_eq!(blocks.len(), 4);
        assert_eq!(
            blocks[0],
            Block::Task {
                checked: true,
                inline: vec![InlineNode::Text("done".into())]
            }
        );
        assert_eq!(
            blocks[1],
            Block::Task {
                checked: false,
                inline: vec![InlineNode::Text("pending".into())]
            }
        );
        assert_eq!(
            blocks[2],
            Block::Unordered {
                level: 1,
                inline: vec![InlineNode::Text("sub".into())]
            }
        );
        assert_eq!(
            blocks[3],
            Block::Ordered {
                level: 0,
                index: "1".into(),
                inline: vec![InlineNode::Text("first".into())]
            }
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
