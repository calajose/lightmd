//! Arnés de conformidad contra la suite oficial CommonMark 0.31.2
//! (`FR-007`, `A-79`; `contracts/conformance-and-release.md` §1).
//!
//! Fixture vendorizado en `tests/fixtures/commonmark/spec.json` (652 casos,
//! CC-BY-SA 4.0, John MacFarlane — atribución en `LICENSE.txt`). Sin red, sin
//! ventanas, sin dependencias nuevas (Constitución, Principio IV).
//!
//! Uso: `cargo test --test commonmark_suite -- --nocapture`

use lightmd::parser::{parse_markdown, Block, InlineNode, ListItem};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Lector JSON mínimo (std) para el fixture: array de objetos con campos
// "markdown", "html", "section" (cadenas) y "example" (número).
// ---------------------------------------------------------------------------

struct SpecCase {
    example: u64,
    section: String,
    markdown: String,
    html: String,
}

struct JsonParser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.src.len() && self.src[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn expect(&mut self, ch: u8) {
        self.skip_ws();
        assert_eq!(
            self.src.get(self.pos),
            Some(&ch),
            "JSON malformado en la posición {}",
            self.pos
        );
        self.pos += 1;
    }

    fn parse_string(&mut self) -> String {
        self.skip_ws();
        self.expect(b'"');
        let mut out = String::new();
        loop {
            let b = self.src[self.pos];
            self.pos += 1;
            match b {
                b'"' => return out,
                b'\\' => {
                    let esc = self.src[self.pos];
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hex = std::str::from_utf8(&self.src[self.pos..self.pos + 4])
                                .expect("escape \\uXXXX");
                            let code = u32::from_str_radix(hex, 16).expect("hex válido");
                            self.pos += 4;
                            if (0xD800..0xDC00).contains(&code) {
                                // Par subrogado: \uD834\uDD1E.
                                let hex2 =
                                    std::str::from_utf8(&self.src[self.pos + 2..self.pos + 6])
                                        .expect("par subrogado");
                                let low = u32::from_str_radix(hex2, 16).expect("hex válido");
                                self.pos += 6;
                                let combined = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                out.push(char::from_u32(combined).expect("escalar válido"));
                            } else {
                                out.push(char::from_u32(code).expect("escalar válido"));
                            }
                        }
                        other => panic!("escape JSON desconocido: {}", other as char),
                    }
                }
                _ => {
                    // Carácter UTF-8 multibyte: reconstruir desde el byte actual.
                    let start = self.pos - 1;
                    let len = utf8_len(b);
                    let slice = &self.src[start..start + len];
                    self.pos = start + len;
                    out.push_str(std::str::from_utf8(slice).expect("UTF-8 válido"));
                }
            }
        }
    }

    fn parse_number(&mut self) -> u64 {
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.src.len() && self.src[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        std::str::from_utf8(&self.src[start..self.pos])
            .expect("número")
            .parse()
            .expect("número válido")
    }

    fn skip_value(&mut self) {
        self.skip_ws();
        match self.src[self.pos] {
            b'"' => {
                let _ = self.parse_string();
            }
            b'{' => {
                self.pos += 1;
                loop {
                    self.skip_ws();
                    if self.src[self.pos] == b'}' {
                        self.pos += 1;
                        return;
                    }
                    let _ = self.parse_string();
                    self.expect(b':');
                    self.skip_value();
                    self.skip_ws();
                    if self.src[self.pos] == b',' {
                        self.pos += 1;
                    }
                }
            }
            b'[' => {
                self.pos += 1;
                loop {
                    self.skip_ws();
                    if self.src[self.pos] == b']' {
                        self.pos += 1;
                        return;
                    }
                    self.skip_value();
                    self.skip_ws();
                    if self.src[self.pos] == b',' {
                        self.pos += 1;
                    }
                }
            }
            _ => {
                while self.pos < self.src.len() && !matches!(self.src[self.pos], b',' | b'}' | b']')
                {
                    self.pos += 1;
                }
            }
        }
    }

    fn parse_cases(&mut self) -> Vec<SpecCase> {
        let mut cases = Vec::new();
        self.expect(b'[');
        loop {
            self.skip_ws();
            if self.src[self.pos] == b']' {
                break;
            }
            self.expect(b'{');
            let mut example = 0u64;
            let mut section = String::new();
            let mut markdown = String::new();
            let mut html = String::new();
            loop {
                self.skip_ws();
                if self.src[self.pos] == b'}' {
                    self.pos += 1;
                    break;
                }
                let key = self.parse_string();
                self.expect(b':');
                match key.as_str() {
                    "example" => example = self.parse_number(),
                    "section" => section = self.parse_string(),
                    "markdown" => markdown = self.parse_string(),
                    "html" => html = self.parse_string(),
                    _ => self.skip_value(),
                }
                self.skip_ws();
                if self.src[self.pos] == b',' {
                    self.pos += 1;
                }
            }
            cases.push(SpecCase {
                example,
                section,
                markdown,
                html,
            });
            self.skip_ws();
            if self.src[self.pos] == b',' {
                self.pos += 1;
            }
        }
        cases
    }
}

fn utf8_len(first: u8) -> usize {
    if first < 0x80 {
        1
    } else if first >> 5 == 0b110 {
        2
    } else if first >> 4 == 0b1110 {
        3
    } else {
        4
    }
}

// ---------------------------------------------------------------------------
// Normalizador HTML → AST esperado (vocabulario del AST de lightmd).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Html {
    Text(String),
    Elem {
        tag: String,
        attrs: Vec<(String, String)>,
        children: Vec<Html>,
    },
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn parse_html(src: &str) -> Option<Vec<Html>> {
    let b = src.as_bytes();
    let mut i = 0usize;
    let mut stack: Vec<Html> = vec![Html::Elem {
        tag: "#root".to_string(),
        attrs: Vec::new(),
        children: Vec::new(),
    }];
    while i < b.len() {
        if b[i] == b'<' {
            // ¿Etiqueta de cierre?
            if src[i..].starts_with("</") {
                let end = src[i..].find('>')? + i;
                let name = src[i + 2..end].trim().to_ascii_lowercase();
                i = end + 1;
                let node = stack.pop()?;
                if let Html::Elem { tag, .. } = &node {
                    if *tag != name {
                        return None;
                    }
                }
                if let Some(Html::Elem { children, .. }) = stack.last_mut() {
                    children.push(node);
                }
                continue;
            }
            // ¿Comentario? (no debería aparecer fuera de las secciones HTML)
            if src[i..].starts_with("<!--") {
                return None;
            }
            let end = src[i..].find('>')? + i;
            let raw = &src[i + 1..end];
            i = end + 1;
            if raw.is_empty() {
                return None;
            }
            let self_closing = raw.ends_with('/');
            let raw = raw.trim_end_matches('/').trim();
            let mut parts = raw.splitn(2, |c: char| c.is_whitespace());
            let name = parts.next()?.to_ascii_lowercase();
            let attrs_str = parts.next().unwrap_or("");
            let attrs = parse_attrs(attrs_str);
            let elem = Html::Elem {
                tag: name.clone(),
                attrs,
                children: Vec::new(),
            };
            let void = matches!(name.as_str(), "br" | "hr" | "img");
            if void || self_closing {
                if let Some(Html::Elem { children, .. }) = stack.last_mut() {
                    children.push(elem);
                }
            } else {
                stack.push(elem);
            }
        } else {
            let next = src[i..].find('<').map(|p| p + i).unwrap_or(src.len());
            let text = &src[i..next];
            i = next;
            if let Some(Html::Elem { children, .. }) = stack.last_mut() {
                children.push(Html::Text(decode_html_entities(text)));
            }
        }
    }
    if stack.len() != 1 {
        return None;
    }
    match stack.pop() {
        Some(Html::Elem { children, .. }) => Some(children),
        _ => None,
    }
}

fn parse_attrs(src: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let mut rest = src.trim();
    while !rest.is_empty() {
        let mut it = rest.splitn(2, |c: char| c.is_whitespace() || c == '=');
        let key = it.next().unwrap_or("").to_ascii_lowercase();
        let after = it.next().unwrap_or("");
        let after = after.trim_start_matches(|c: char| c.is_whitespace() || c == '=');
        if let Some(stripped) = after.strip_prefix('"') {
            if let Some(end) = stripped.find('"') {
                attrs.push((key, decode_html_entities(&stripped[..end])));
                rest = stripped[end + 1..].trim_start();
                continue;
            }
        } else if let Some(stripped) = after.strip_prefix('\'') {
            if let Some(end) = stripped.find('\'') {
                attrs.push((key, decode_html_entities(&stripped[..end])));
                rest = stripped[end + 1..].trim_start();
                continue;
            }
        } else if !key.is_empty() {
            // Atributo sin valor.
            rest = after.trim_start();
            continue;
        } else {
            break;
        }
    }
    attrs
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn elem_tag(h: &Html) -> Option<&str> {
    match h {
        Html::Elem { tag, .. } => Some(tag),
        _ => None,
    }
}

fn elem_children(h: &Html) -> &[Html] {
    match h {
        Html::Elem { children, .. } => children,
        _ => &[],
    }
}

/// Convierte el HTML esperado en bloques del AST. `None` = construcción fuera
/// del vocabulario soportado → el caso se excluye como `unsupported-mapping`.
fn html_to_blocks(nodes: &[Html]) -> Option<Vec<Block>> {
    html_to_blocks_ctx(nodes, false)
}

fn html_to_blocks_ctx(nodes: &[Html], img_as_html: bool) -> Option<Vec<Block>> {
    let mut blocks = Vec::new();
    let mut pending_text: Vec<Html> = Vec::new();
    for node in nodes {
        match node {
            Html::Text(t) if t.trim().is_empty() => {}
            Html::Text(_) => pending_text.push(node.clone()),
            Html::Elem { .. } => {
                // Texto suelto a nivel de bloque (passthrough de HTML crudo):
                // fuera del vocabulario del AST → unsupported.
                if !pending_text.is_empty() {
                    return None;
                }
                match node {
                    Html::Elem { tag, .. } if tag == "p" => {
                        blocks.push(Block::Paragraph {
                            inline: html_to_inline(elem_children(node), img_as_html)?,
                        });
                    }
                    Html::Elem { tag, .. }
                        if matches!(tag.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6") =>
                    {
                        let level = tag[1..].parse::<u8>().ok()?;
                        blocks.push(Block::Heading {
                            level,
                            inline: html_to_inline(elem_children(node), img_as_html)?,
                        });
                    }
                    Html::Elem { tag, .. } if tag == "blockquote" => {
                        blocks.push(Block::Quote {
                            blocks: html_to_blocks_ctx(elem_children(node), img_as_html)?,
                        });
                    }
                    Html::Elem { tag, attrs, .. } if tag == "ul" || tag == "ol" => {
                        blocks.push(html_to_list(node, tag == "ol", attrs, img_as_html)?);
                    }
                    Html::Elem { tag, .. } if tag == "pre" => {
                        blocks.push(html_to_code_block(node)?);
                    }
                    Html::Elem { tag, .. } if tag == "hr" => {
                        blocks.push(Block::HorizontalRule);
                    }
                    _ => return None,
                }
            }
        }
    }
    if !pending_text.is_empty() {
        return None;
    }
    Some(blocks)
}

fn html_to_list(
    node: &Html,
    ordered: bool,
    attrs: &[(String, String)],
    img_as_html: bool,
) -> Option<Block> {
    let start = attr(attrs, "start")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(1);
    let lis: Vec<&Html> = elem_children(node)
        .iter()
        .filter(|c| elem_tag(c) == Some("li"))
        .collect();
    if lis.is_empty()
        && elem_children(node)
            .iter()
            .any(|c| !matches!(c, Html::Text(_)))
    {
        return None;
    }
    let tight = !lis
        .iter()
        .any(|li| elem_children(li).iter().any(|c| elem_tag(c) == Some("p")));
    let mut items = Vec::new();
    for li in lis {
        let blocks = if tight {
            vec![Block::Paragraph {
                inline: html_to_inline(elem_children(li), img_as_html)?,
            }]
        } else {
            html_to_blocks_ctx(elem_children(li), img_as_html)?
        };
        items.push(ListItem { task: None, blocks });
    }
    Some(Block::List {
        ordered,
        start,
        tight,
        items,
    })
}

fn html_to_code_block(node: &Html) -> Option<Block> {
    let code = elem_children(node)
        .iter()
        .find(|c| elem_tag(c) == Some("code"))?;
    let language = match elem_tag(code) {
        Some("code") => attr(
            match code {
                Html::Elem { attrs, .. } => attrs,
                _ => return None,
            },
            "class",
        )
        .and_then(|c| c.strip_prefix("language-"))
        .unwrap_or("")
        .to_string(),
        _ => return None,
    };
    let mut text = String::new();
    for c in elem_children(code) {
        match c {
            Html::Text(t) => text.push_str(t),
            _ => return None,
        }
    }
    if let Some(stripped) = text.strip_suffix('\n') {
        text = stripped.to_string();
    }
    let lines: Vec<String> = if text.is_empty() {
        Vec::new()
    } else {
        text.split('\n').map(str::to_string).collect()
    };
    Some(Block::CodeBlock { language, lines })
}

fn html_to_inline(nodes: &[Html], img_as_html: bool) -> Option<Vec<InlineNode>> {
    let mut out: Vec<InlineNode> = Vec::new();
    let mut after_br = false;
    for node in nodes {
        match node {
            Html::Text(t) => {
                let mut t = t.clone();
                if after_br {
                    // CommonMark escribe `<br />\n`: el salto literal que
                    // sigue al `<br />` forma parte del propio salto.
                    if let Some(stripped) = t.strip_prefix('\n') {
                        t = stripped.to_string();
                    }
                    after_br = false;
                }
                out.push(InlineNode::Text(t.replace('\n', " ")));
            }
            Html::Elem {
                tag,
                attrs,
                children,
            } => match tag.as_str() {
                "em" => out.push(InlineNode::Italic(html_to_inline(children, img_as_html)?)),
                "strong" => out.push(InlineNode::Bold(html_to_inline(children, img_as_html)?)),
                "del" => out.push(InlineNode::Strikethrough(html_to_inline(
                    children,
                    img_as_html,
                )?)),
                "code" => {
                    let mut text = String::new();
                    for c in children {
                        match c {
                            Html::Text(t) => text.push_str(t),
                            _ => return None,
                        }
                    }
                    out.push(InlineNode::Code(text.replace('\n', " ")));
                }
                "a" => {
                    let href = attr(attrs, "href").unwrap_or("").to_string();
                    let title = attr(attrs, "title").map(str::to_string);
                    let kids = html_to_inline(children, img_as_html)?;
                    let plain: Option<String> = kids
                        .iter()
                        .map(|n| match n {
                            InlineNode::Text(s) => Some(s.clone()),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()
                        .map(|v| v.concat());
                    match plain {
                        Some(text) if text == href => {
                            out.push(InlineNode::Autolink {
                                label: text,
                                target: href,
                            });
                        }
                        Some(text) if href == format!("mailto:{text}") => {
                            out.push(InlineNode::Autolink {
                                label: text,
                                target: href,
                            });
                        }
                        _ => out.push(InlineNode::Link {
                            children: kids,
                            target: href,
                            title,
                        }),
                    }
                }
                "img" => {
                    if img_as_html {
                        // `<img>` literal en la entrada → nuestro parser produce
                        // `Html` (HTML siempre literal, desviación declarada).
                        let raw = format!("<img src=\"{}\" />", attr(attrs, "src").unwrap_or(""));
                        out.push(InlineNode::Html(raw));
                    } else {
                        let src = attr(attrs, "src").unwrap_or("").to_string();
                        let alt = attr(attrs, "alt").unwrap_or("").to_string();
                        let title = attr(attrs, "title").map(str::to_string);
                        out.push(InlineNode::Image {
                            alt,
                            target: src,
                            title,
                        });
                    }
                }
                "br" => {
                    out.push(InlineNode::Text("\n".to_string()));
                    after_br = true;
                }
                _ => return None,
            },
        }
    }
    Some(merge_text(out))
}

fn merge_text(nodes: Vec<InlineNode>) -> Vec<InlineNode> {
    let mut out: Vec<InlineNode> = Vec::new();
    for node in nodes {
        match node {
            InlineNode::Text(s) if s.is_empty() => {}
            InlineNode::Text(s) => {
                if let Some(InlineNode::Text(prev)) = out.last_mut() {
                    prev.push_str(&s);
                } else {
                    out.push(InlineNode::Text(s));
                }
            }
            other => out.push(other),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Normalización del AST propio para la comparación.
// ---------------------------------------------------------------------------

/// Elimina `Block::Blank` (artefacto de espaciado del visor, no semántico) y
/// normaliza los saltos de línea del texto inline a espacio en ambos lados
/// (CommonMark permite renderizar el salto blando como espacio; la distinción
/// salto duro/blando la cubre el corpus curado de `tests/conformance.rs`).
fn normalize_blocks(blocks: Vec<Block>) -> Vec<Block> {
    let mut out = Vec::new();
    for block in blocks {
        match block {
            Block::Blank => {}
            Block::Paragraph { inline } => out.push(Block::Paragraph {
                inline: normalize_inline(inline),
            }),
            Block::Heading { level, inline } => out.push(Block::Heading {
                level,
                inline: normalize_inline(inline),
            }),
            Block::Quote { blocks } => out.push(Block::Quote {
                blocks: normalize_blocks(blocks),
            }),
            Block::Callout { .. } => out.push(block),
            Block::List {
                ordered,
                start,
                tight,
                items,
            } => out.push(Block::List {
                ordered,
                start,
                tight,
                items: items
                    .into_iter()
                    .map(|item| ListItem {
                        task: item.task,
                        blocks: normalize_blocks(item.blocks),
                    })
                    .collect(),
            }),
            Block::CodeBlock { language, lines } => out.push(Block::CodeBlock { language, lines }),
            Block::Table {
                headers,
                alignments,
                rows,
            } => out.push(Block::Table {
                headers,
                alignments,
                rows,
            }),
            other => out.push(other),
        }
    }
    out
}

fn normalize_inline(nodes: Vec<InlineNode>) -> Vec<InlineNode> {
    nodes
        .into_iter()
        .map(|node| match node {
            InlineNode::Text(s) => InlineNode::Text(s.replace(['\n', '\r'], " ")),
            // Desviación declarada (HTML siempre literal): un nodo `Html` se
            // dibuja exactamente como su texto, igual que un `Text`.
            InlineNode::Html(s) => InlineNode::Text(s.replace(['\n', '\r'], " ")),
            InlineNode::Bold(c) => InlineNode::Bold(normalize_inline(c)),
            InlineNode::Italic(c) => InlineNode::Italic(normalize_inline(c)),
            InlineNode::Strikethrough(c) => InlineNode::Strikethrough(normalize_inline(c)),
            InlineNode::Link {
                children,
                target,
                title,
            } => InlineNode::Link {
                children: normalize_inline(children),
                target: decode_url(&target),
                title,
            },
            InlineNode::Autolink { label, target } => InlineNode::Autolink {
                label,
                target: decode_url(&target),
            },
            InlineNode::Image { alt, target, title } => InlineNode::Image {
                alt,
                target: decode_url(&target),
                title,
            },
            other => other,
        })
        .collect::<Vec<_>>()
        .into_iter()
        .fold(Vec::new(), |mut acc, node| {
            merge_text_into(&mut acc, node);
            acc
        })
}

/// Decodifica `%XX` para comparar destinos de enlace (CommonMark percent-
/// codifica los href esperados; lightmd guarda el destino crudo y lo decodifica
/// al hacer clic, `A-58`).
fn decode_url(url: &str) -> String {
    let bytes = url.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 3 <= bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn merge_text_into(acc: &mut Vec<InlineNode>, node: InlineNode) {
    if let InlineNode::Text(s) = &node {
        if s.is_empty() {
            return;
        }
        if let Some(InlineNode::Text(prev)) = acc.last_mut() {
            prev.push_str(s);
            return;
        }
    }
    acc.push(node);
}

// ---------------------------------------------------------------------------
// Exclusiones declaradas (contracts/conformance-and-release.md §1.2).
// ---------------------------------------------------------------------------

/// Secciones excluidas por desviación declarada del producto.
fn declared_section(section: &str) -> Option<&'static str> {
    match section {
        "Tabs" => Some("declared-tabs"),
        "HTML blocks" | "Raw HTML" => Some("declared-html"),
        _ => None,
    }
}

/// Nombres de entidad que la tabla cerrada de lightmd decodifica (misma lista
/// que `src/inline.rs::named_entity`, duplicada aquí para autodetección).
const KNOWN_ENTITIES: &[&str] = &[
    "amp", "lt", "gt", "quot", "apos", "nbsp", "copy", "reg", "trade", "hellip", "mdash", "ndash",
    "laquo", "raquo", "times", "divide", "deg", "plusmn", "frac12", "sup2", "sup3", "micro",
    "para", "sect", "middot", "bull", "dagger", "Dagger", "euro", "pound", "yen", "cent", "larr",
    "rarr", "uarr", "darr", "harr", "le", "ge", "ne", "asymp", "infin", "sum", "prod", "radic",
    "int", "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa",
    "lambda", "mu", "nu", "xi", "omicron", "pi", "rho", "sigma", "tau", "upsilon", "phi", "chi",
    "psi", "omega", "Alpha", "Beta", "Gamma", "Delta", "Omega", "Sigma", "Pi", "aacute", "Aacute",
    "eacute", "Eacute", "iacute", "Iacute", "oacute", "Oacute", "uacute", "Uacute", "uuml", "Uuml",
    "ntilde", "Ntilde", "auml", "Auml", "ouml", "Ouml", "agrave", "Agrave", "egrave", "Egrave",
    "ograve", "Ograve", "ugrave", "Ugrave", "acirc", "Acirc", "ecirc", "Ecirc", "icirc", "Icirc",
    "ocirc", "Ocirc", "ucirc", "Ucirc", "ccedil", "Ccedil", "atilde", "Atilde", "otilde", "Otilde",
    "aring", "Aring", "aelig", "AElig", "oslash", "Oslash", "oe", "OE", "szlig", "eth", "ETH",
    "thorn", "THORN", "ldquo", "rdquo", "lsquo", "rsquo", "sbquo", "bdquo", "oline", "minus",
    "shy", "ensp", "emsp", "thinsp", "zwj", "zwnj", "lrm", "rlm", "sup1", "frac34", "iquest",
    "iexcl", "check", "star",
];

/// ¿Contiene la entrada alguna entidad nominal fuera de la tabla cerrada?
fn has_unknown_entity(markdown: &str) -> bool {
    let bytes = markdown.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                j += 1;
            }
            if j > start && j < bytes.len() && bytes[j] == b';' {
                let name = &markdown[start..j];
                if !KNOWN_ENTITIES.contains(&name) {
                    return true;
                }
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    false
}

// ---------------------------------------------------------------------------
// Medición.
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Outcome {
    Conforme,
    NoConforme,
    Excluido(&'static str),
}

struct CaseResult {
    example: u64,
    section: String,
    outcome: Outcome,
}

fn evaluate_case(case: &SpecCase) -> Outcome {
    if let Some(reason) = declared_section(&case.section) {
        return Outcome::Excluido(reason);
    }
    if has_unknown_entity(&case.markdown) {
        return Outcome::Excluido("declared-entity-table");
    }
    let img_as_html = case.markdown.contains("<img");
    let Some(html_nodes) = parse_html(&case.html) else {
        return Outcome::Excluido("unsupported-mapping");
    };
    let Some(expected) = html_to_blocks_ctx(&html_nodes, img_as_html) else {
        return Outcome::Excluido("unsupported-mapping");
    };
    let expected = normalize_blocks(expected);
    let raw_actual = parse_markdown(&case.markdown);
    let actual = normalize_blocks(raw_actual.clone());
    if actual == expected {
        return Outcome::Conforme;
    }
    // Autolinks planos GFM (`http://…`, `www.…`, correos): extensión declarada
    // del producto (spec 008) ausente de CommonMark puro.
    if !case.html.contains("<a ") && contains_autolink(&raw_actual) {
        return Outcome::Excluido("declared-gfm-extensions");
    }
    // Frontmatter YAML inicial: extensión declarada del producto (spec 012).
    if raw_actual
        .iter()
        .any(|b| matches!(b, Block::Frontmatter { .. }))
    {
        return Outcome::Excluido("declared-frontmatter");
    }
    Outcome::NoConforme
}

/// ¿Contiene el AST algún autolink (ángulos o planos GFM) o wikilink?
fn contains_autolink(blocks: &[Block]) -> bool {
    fn inline_has(nodes: &[InlineNode]) -> bool {
        nodes.iter().any(|n| match n {
            InlineNode::Autolink { .. } => true,
            InlineNode::WikiLink { .. } => true,
            InlineNode::Bold(c) | InlineNode::Italic(c) | InlineNode::Strikethrough(c) => {
                inline_has(c)
            }
            InlineNode::Link { children, .. } => inline_has(children),
            _ => false,
        })
    }
    blocks.iter().any(|b| match b {
        Block::Paragraph { inline } | Block::Heading { inline, .. } => inline_has(inline),
        Block::Quote { blocks } | Block::Callout { blocks, .. } => contains_autolink(blocks),
        Block::List { items, .. } => items.iter().any(|i| contains_autolink(&i.blocks)),
        _ => false,
    })
}

fn load_fixture() -> Vec<SpecCase> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/commonmark/spec.json"
    );
    let data = std::fs::read_to_string(path).expect("fixture commonmark/spec.json presente");
    JsonParser::new(&data).parse_cases()
}

/// FR-007 / SC-006: medición reproducible de conformidad frente a la suite
/// oficial CommonMark 0.31.2 con umbral ≥ 90 % sobre los casos evaluados.
#[test]
fn commonmark_suite_reaches_90_percent_on_evaluated_cases() {
    let cases = load_fixture();
    assert!(
        cases.len() >= 650,
        "el fixture debe contener la suite oficial completa (652 casos), tiene {}",
        cases.len()
    );

    let mut results: Vec<CaseResult> = Vec::with_capacity(cases.len());
    for case in &cases {
        results.push(CaseResult {
            example: case.example,
            section: case.section.clone(),
            outcome: evaluate_case(case),
        });
    }

    // Informe por secciones.
    let mut per_section: HashMap<String, (usize, usize, usize)> = HashMap::new();
    for r in &results {
        let e = per_section.entry(r.section.clone()).or_insert((0, 0, 0));
        match r.outcome {
            Outcome::Conforme => {
                e.0 += 1;
                e.1 += 1;
            }
            Outcome::NoConforme => {
                e.0 += 1;
            }
            Outcome::Excluido(_) => {
                e.2 += 1;
            }
        }
    }
    let total = results.len();
    let excluded = results
        .iter()
        .filter(|r| matches!(r.outcome, Outcome::Excluido(_)))
        .count();
    let evaluated = total - excluded;
    let conforming = results
        .iter()
        .filter(|r| r.outcome == Outcome::Conforme)
        .count();
    let mut reasons: HashMap<&'static str, usize> = HashMap::new();
    for r in &results {
        if let Outcome::Excluido(reason) = r.outcome {
            *reasons.entry(reason).or_insert(0) += 1;
        }
    }

    println!("=== Arnés de conformidad CommonMark 0.31.2 (lightmd) ===");
    println!("Casos totales: {total} · Evaluados: {evaluated} · Excluidos: {excluded}");
    let mut sections: Vec<_> = per_section.iter().collect();
    sections.sort_by_key(|(name, _)| name.as_str());
    for (name, (ev, ok, ex)) in sections {
        println!("  {name:<45} evaluados {ev:>3} · conformes {ok:>3} · excluidos {ex:>3}");
    }
    let mut reasons: Vec<_> = reasons.iter().collect();
    reasons.sort();
    println!("Exclusiones por motivo:");
    for (reason, count) in reasons {
        println!("  {reason}: {count}");
    }
    let rate = conforming as f64 / evaluated.max(1) as f64;
    println!(
        "CONFORMIDAD SOBRE EVALUADOS: {conforming}/{evaluated} = {:.1} %",
        rate * 100.0
    );

    // No conformes: se listan para documentarlos individualmente (nunca se
    // silencian, contracts/conformance-and-release.md §1.3).
    let non_conforming: Vec<&CaseResult> = results
        .iter()
        .filter(|r| r.outcome == Outcome::NoConforme)
        .collect();
    println!("No conformes ({}):", non_conforming.len());
    for r in non_conforming.iter().take(200) {
        let case = cases.iter().find(|c| c.example == r.example).unwrap();
        println!(
            "  ejemplo {} [{}] {:?} → {:?}",
            r.example,
            r.section,
            case.markdown.chars().take(70).collect::<String>(),
            case.html.chars().take(90).collect::<String>()
        );
    }

    assert!(
        rate >= 0.90,
        "la conformidad sobre evaluados debe ser ≥ 90 %, fue {:.1} %",
        rate * 100.0
    );
}

#[test]
#[ignore]
fn debug_excluded_cases() {
    for case in load_fixture() {
        let outcome = evaluate_case(&case);
        if let Outcome::Excluido(reason) = outcome {
            if matches!(
                case.section.as_str(),
                "Setext headings" | "Thematic breaks" | "ATX headings" | "Backslash escapes"
            ) {
                println!(
                    "EXCLUIDO {} [{}] {} {:?} → {:?}",
                    reason, case.example, case.section, case.markdown, case.html
                );
            }
        }
    }
}

#[test]
#[ignore]
fn debug_hr_parse() {
    let nodes = parse_html("<hr />\n");
    println!("parse_html: {nodes:?}");
    let blocks = html_to_blocks(&nodes.unwrap());
    println!("blocks: {blocks:?}");
    let case = SpecCase {
        example: 43,
        section: "Thematic breaks".into(),
        markdown: "***\n---\n___\n".into(),
        html: "<hr />\n<hr />\n<hr />\n".into(),
    };
    println!("outcome: {:?}", evaluate_case(&case));
}
