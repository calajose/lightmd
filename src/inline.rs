//! Motor inline de Markdown: escapes, code spans, énfasis anidado, tachado,
//! enlaces/imágenes (inline y de referencia), autolinks, notas al pie,
//! entidades y HTML inline literal.
//!
//! El énfasis se resuelve con un parser recursivo que respeta las reglas de
//! *flanking* de CommonMark y la regla intraword de `_` (A-12). La profundidad
//! se acota a [`crate::parser::MAX_INLINE_DEPTH`] y, al superarla, el contenido
//! se degrada a texto literal (FR-018).

use crate::parser::{
    inline_visible_text, normalize_reference_id, unescape_ascii_punct, InlineNode, InlineRefs,
    MAX_INLINE_DEPTH,
};

/// Punto de entrada del motor inline.
///
/// `refs` aporta las definiciones de referencia y los identificadores de nota
/// definidos; sin él, las referencias quedan literales. `allow_links` se pone a
/// `false` al parsear la etiqueta de un enlace para impedir enlaces anidados.
pub(crate) fn parse_inline_with(
    text: &str,
    refs: Option<&InlineRefs>,
    allow_links: bool,
    depth: usize,
) -> Vec<InlineNode> {
    if text.is_empty() {
        return Vec::new();
    }
    if depth > MAX_INLINE_DEPTH {
        return vec![InlineNode::Text(text.to_string())];
    }
    let (nodes, _) = parse_seq(text, refs, allow_links, depth, None)
        .unwrap_or_else(|| (vec![InlineNode::Text(text.to_string())], text.len()));
    merge_text(nodes)
}

/// Concatena nodos `Text` adyacentes para que el AST sea estable y legible.
fn merge_text(nodes: Vec<InlineNode>) -> Vec<InlineNode> {
    let mut out: Vec<InlineNode> = Vec::with_capacity(nodes.len());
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

/// Resultado de un tramo: nodos y byte tras el que continuar.
type SeqResult = Option<(Vec<InlineNode>, usize)>;

/// Parsea una secuencia inline. Si `stop` es `Some((ch, needed))`, la secuencia
/// termina en el primer run de `ch` que pueda cerrar y tenga al menos `needed`
/// caracteres; devuelve `None` si no aparece ese cierre.
fn parse_seq(
    text: &str,
    refs: Option<&InlineRefs>,
    allow_links: bool,
    depth: usize,
    stop: Option<(char, usize)>,
) -> SeqResult {
    if depth > MAX_INLINE_DEPTH {
        return Some((vec![InlineNode::Text(text.to_string())], text.len()));
    }

    let mut out: Vec<InlineNode> = Vec::new();
    let mut buf = String::new();
    let mut i = 0usize;

    while i < text.len() {
        let rest = &text[i..];

        // 1. Escape: `\` + puntuación ASCII (FR-015).
        if rest.starts_with('\\') {
            let mut chars = rest.chars();
            chars.next();
            if let Some(next) = chars.next() {
                if next.is_ascii_punctuation() {
                    buf.push(next);
                    i += 1 + next.len_utf8();
                    continue;
                }
            }
            buf.push('\\');
            i += 1;
            continue;
        }

        // 2. Code span con runs de acentos (FR-012/FR-013).
        if rest.starts_with('`') {
            if let Some((content, consumed)) = parse_code_span(rest) {
                flush(&mut buf, &mut out);
                out.push(InlineNode::Code(content));
                i += consumed;
                continue;
            }
        }

        // 3. Imagen `![...]` / enlace `[...]`.
        if rest.starts_with("![") {
            if let Some((node, consumed)) = parse_link_or_image(rest, true, refs, true, depth) {
                flush(&mut buf, &mut out);
                out.push(node);
                i += consumed;
                continue;
            }
        }
        if rest.starts_with('[') {
            if let Some((node, consumed)) =
                parse_link_or_image(rest, false, refs, allow_links, depth)
            {
                flush(&mut buf, &mut out);
                out.push(node);
                i += consumed;
                continue;
            }
        }

        // 4. Autolink entre ángulos / HTML inline.
        if rest.starts_with('<') {
            if let Some((label, target, consumed)) = parse_angle_autolink(rest) {
                if allow_links {
                    flush(&mut buf, &mut out);
                    out.push(InlineNode::Autolink { label, target });
                    i += consumed;
                    continue;
                }
            }
            if let Some((html, consumed)) = parse_inline_html(rest) {
                flush(&mut buf, &mut out);
                out.push(InlineNode::Html(html));
                i += consumed;
                continue;
            }
        }

        // 5. Delimitadores de énfasis / tachado.
        let ch = rest.chars().next().unwrap();
        if ch == '*' || ch == '_' || ch == '~' {
            let run_len = rest.chars().take_while(|&c| c == ch).count();
            let (can_open, can_close) = flanking(text, i, run_len, ch);

            if let Some((stop_ch, needed)) = stop {
                if ch == stop_ch && can_close && run_len >= needed {
                    flush(&mut buf, &mut out);
                    return Some((out, i + needed));
                }
            }

            // GFM: el tachado usa runs de 1 o 2 tildes; runs mayores son texto.
            let usable = if ch == '~' {
                if run_len > 2 {
                    0
                } else {
                    run_len
                }
            } else {
                run_len.min(3)
            };

            if usable > 0 && can_open {
                if let Some((children, next)) = parse_seq(
                    &text[i + run_len..],
                    refs,
                    allow_links,
                    depth + 1,
                    Some((ch, usable)),
                ) {
                    flush(&mut buf, &mut out);
                    out.push(make_emphasis(ch, usable, children));
                    i += run_len + next;
                    continue;
                }
            }

            // Sin cierre válido: el run queda literal.
            buf.push_str(&rest[..run_len * ch.len_utf8()]);
            i += run_len * ch.len_utf8();
            continue;
        }

        // 6. Entidad HTML (FR-016).
        if rest.starts_with('&') {
            if let Some((decoded, consumed)) = parse_entity(rest) {
                buf.push_str(&decoded);
                i += consumed;
                continue;
            }
        }

        // 7. Autolink GFM plano (FR-005).
        if allow_links && is_autolink_boundary(text, i) {
            if let Some((label, target, consumed)) = parse_plain_autolink(rest) {
                flush(&mut buf, &mut out);
                out.push(InlineNode::Autolink { label, target });
                i += consumed;
                continue;
            }
        }

        buf.push(ch);
        i += ch.len_utf8();
    }

    flush(&mut buf, &mut out);
    if stop.is_some() {
        None
    } else {
        Some((out, i))
    }
}

fn flush(buf: &mut String, out: &mut Vec<InlineNode>) {
    if !buf.is_empty() {
        out.push(InlineNode::Text(std::mem::take(buf)));
    }
}

fn make_emphasis(ch: char, len: usize, children: Vec<InlineNode>) -> InlineNode {
    if ch == '~' {
        return InlineNode::Strikethrough(children);
    }
    match len {
        0 | 1 => InlineNode::Italic(children),
        2 => InlineNode::Bold(children),
        _ => InlineNode::Italic(vec![InlineNode::Bold(children)]),
    }
}

/// Calcula `(can_open, can_close)` para un run de delimitadores.
fn flanking(text: &str, at: usize, run_len: usize, ch: char) -> (bool, bool) {
    let before = text[..at].chars().next_back();
    let after = text[at + run_len * ch.len_utf8()..].chars().next();

    // `map_or(true, …)` no se reescribe como `is_none_or` por el MSRV 1.80.
    let before_ws = match before {
        Some(c) => c.is_whitespace(),
        None => true,
    };
    let after_ws = match after {
        Some(c) => c.is_whitespace(),
        None => true,
    };
    let before_punct = before.is_some_and(|c| c.is_ascii_punctuation());
    let after_punct = after.is_some_and(|c| c.is_ascii_punctuation());

    let left_flanking = !after_ws && (!after_punct || before_ws || before_punct);
    let right_flanking = !before_ws && (!before_punct || after_ws || after_punct);

    if ch == '_' {
        let can_open = left_flanking && (!right_flanking || before_punct);
        let can_close = right_flanking && (!left_flanking || after_punct);
        (can_open, can_close)
    } else {
        (left_flanking, right_flanking)
    }
}

/// Code span: run de `n` acentos, cierre de exactamente `n`.
fn parse_code_span(rest: &str) -> Option<(String, usize)> {
    let run = rest.chars().take_while(|&c| c == '`').count();
    if run == 0 {
        return None;
    }
    let after_open = run;
    let mut search = after_open;
    while let Some(rel) = rest[search..].find('`') {
        let pos = search + rel;
        let close_run = rest[pos..].chars().take_while(|&c| c == '`').count();
        if close_run == run {
            let raw = &rest[after_open..pos];
            let mut content = raw.replace('\n', " ");
            if content.len() >= 2
                && content.starts_with(' ')
                && content.ends_with(' ')
                && content.chars().any(|c| c != ' ')
            {
                content = content[1..content.len() - 1].to_string();
            }
            return Some((content, pos + run));
        }
        search = pos + close_run;
    }
    None
}

/// Enlace o imagen: `[texto](destino "título")`, `[texto][id]`,
/// `[texto][]` y `[texto]`; las imágenes usan `![...]`.
fn parse_link_or_image(
    rest: &str,
    is_image: bool,
    refs: Option<&InlineRefs>,
    allow_links: bool,
    depth: usize,
) -> Option<(InlineNode, usize)> {
    let start = if is_image { 2 } else { 1 };
    let label_end = find_matching_bracket(rest, start - 1)?;
    let label = &rest[start..label_end];
    let after = &rest[label_end + 1..];

    // Nota al pie `[^id]` (solo enlaces, no imágenes).
    if !is_image {
        if let Some(id_raw) = label.strip_prefix('^') {
            if !id_raw.is_empty()
                && !id_raw.contains(']')
                && !id_raw.contains('[')
                && !id_raw.contains('^')
            {
                let id = normalize_reference_id(id_raw);
                if let Some(refs) = refs {
                    if refs.footnote_ids.contains(&id) {
                        return Some((InlineNode::FootnoteRef { id, number: 0 }, label_end + 1));
                    }
                }
            }
        }
    }

    // Destino inline `(...)`.
    if let Some(after_paren) = after.strip_prefix('(') {
        if let Some((target, title, consumed)) = parse_destination_title(after_paren) {
            let total = label_end + 1 + 1 + consumed;
            return Some((
                build_link_node(label, target, title, is_image, refs, depth),
                total,
            ));
        }
    }

    // Referencia completa `[texto][id]` o colapsada `[texto][]`.
    if let Some(after_bracket) = after.strip_prefix('[') {
        if let Some(ref_end) = after_bracket.find(']') {
            let ref_label = &after_bracket[..ref_end];
            let id = if ref_label.is_empty() {
                label
            } else {
                ref_label
            };
            if let Some((target, title)) = resolve_reference(id, refs) {
                let total = label_end + 1 + 1 + ref_end + 1;
                return Some((
                    build_link_node(label, target, title, is_image, refs, depth),
                    total,
                ));
            }
            return None;
        }
    }

    // Referencia abreviada `[texto]`.
    if let Some((target, title)) = resolve_reference(label, refs) {
        return Some((
            build_link_node(label, target, title, is_image, refs, depth),
            label_end + 1,
        ));
    }

    let _ = allow_links;
    None
}

fn build_link_node(
    label: &str,
    target: String,
    title: Option<String>,
    is_image: bool,
    refs: Option<&InlineRefs>,
    depth: usize,
) -> InlineNode {
    if is_image {
        let alt = inline_visible_text(
            &parse_seq(label, refs, false, depth + 1, None)
                .map(|(n, _)| n)
                .unwrap_or_default(),
        );
        InlineNode::Image { alt, target, title }
    } else {
        let children = parse_seq(label, refs, false, depth + 1, None)
            .map(|(n, _)| n)
            .unwrap_or_else(|| vec![InlineNode::Text(label.to_string())]);
        InlineNode::Link {
            children,
            target,
            title,
        }
    }
}

fn resolve_reference(id: &str, refs: Option<&InlineRefs>) -> Option<(String, Option<String>)> {
    let refs = refs?;
    let key = normalize_reference_id(&unescape_ascii_punct(id));
    refs.link_refs
        .get(&key)
        .map(|link| (link.target.clone(), link.title.clone()))
}

/// Índice del `]` que cierra el `[` en `start`.
fn find_matching_bracket(text: &str, start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut escaped = false;
    for (off, ch) in text[start..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '[' => depth += 1,
            ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(start + off);
                }
            }
            _ => {}
        }
    }
    None
}

/// Parsea `destino [título])` y devuelve `(destino, título, bytes_consumidos)`.
fn parse_destination_title(inner: &str) -> Option<(String, Option<String>, usize)> {
    let bytes = inner.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() && (bytes[pos] == b' ' || bytes[pos] == b'\t') {
        pos += 1;
    }
    if pos >= bytes.len() {
        return None;
    }

    let target: String;
    if bytes[pos] == b'<' {
        let close = find_unescaped(inner, pos + 1, '>')?;
        let raw = &inner[pos + 1..close];
        if raw.contains('<') || raw.contains('\n') || raw.contains('\r') {
            return None;
        }
        target = unescape_ascii_punct(raw);
        pos = close + 1;
    } else {
        let start = pos;
        let mut depth = 0usize;
        let mut end = None;
        while pos < bytes.len() {
            match bytes[pos] {
                b'\\' => {
                    pos += 1;
                    if pos < bytes.len() {
                        pos += 1;
                    }
                }
                b'(' => {
                    depth += 1;
                    pos += 1;
                }
                b')' if depth == 0 => {
                    end = Some(pos);
                    break;
                }
                b')' => {
                    depth -= 1;
                    pos += 1;
                }
                b' ' | b'\t' if depth == 0 => {
                    end = Some(pos);
                    break;
                }
                _ => pos += 1,
            }
        }
        let end = end?;
        if end == start {
            return None;
        }
        target = unescape_ascii_punct(&inner[start..end]);
        pos = end;
    }

    while pos < bytes.len() && (bytes[pos] == b' ' || bytes[pos] == b'\t') {
        pos += 1;
    }
    if pos >= bytes.len() {
        return None;
    }

    match bytes[pos] {
        b')' => Some((target, None, pos + 1)),
        quote @ (b'"' | b'\'') => {
            let close = find_unescaped(inner, pos + 1, quote as char)?;
            let title = unescape_ascii_punct(&inner[pos + 1..close]);
            pos = close + 1;
            while pos < bytes.len() && (bytes[pos] == b' ' || bytes[pos] == b'\t') {
                pos += 1;
            }
            if pos < bytes.len() && bytes[pos] == b')' {
                Some((target, Some(title), pos + 1))
            } else {
                None
            }
        }
        b'(' => {
            let close = find_unescaped(inner, pos + 1, ')')?;
            let title = unescape_ascii_punct(&inner[pos + 1..close]);
            pos = close + 1;
            while pos < bytes.len() && (bytes[pos] == b' ' || bytes[pos] == b'\t') {
                pos += 1;
            }
            if pos < bytes.len() && bytes[pos] == b')' {
                Some((target, Some(title), pos + 1))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn find_unescaped(s: &str, from: usize, needle: char) -> Option<usize> {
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

/// Autolink entre ángulos: `<https://…>`, `<mailto:…>` o `<correo>`.
fn parse_angle_autolink(rest: &str) -> Option<(String, String, usize)> {
    let close = rest.find('>')?;
    let inner = &rest[1..close];
    if inner.is_empty() || inner.contains('<') || inner.contains(' ') || inner.contains('\n') {
        return None;
    }

    if let Some(colon) = inner.find(':') {
        let scheme = &inner[..colon];
        if (2..=32).contains(&scheme.len())
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '.' || c == '-')
        {
            return Some((inner.to_string(), inner.to_string(), close + 1));
        }
    }

    if is_email(inner) {
        return Some((inner.to_string(), format!("mailto:{inner}"), close + 1));
    }

    None
}

/// Autolink GFM plano: `http://`, `https://`, `www.` y correo.
fn parse_plain_autolink(rest: &str) -> Option<(String, String, usize)> {
    for prefix in ["https://", "http://", "www."] {
        if rest.starts_with(prefix) {
            let end = rest
                .find(|c: char| c.is_whitespace() || c == '<' || c == '>')
                .unwrap_or(rest.len());
            let (trimmed, _) = trim_autolink(&rest[..end]);
            if trimmed.len() <= prefix.len() {
                return None;
            }
            let target = if prefix == "www." {
                format!("http://{trimmed}")
            } else {
                trimmed.to_string()
            };
            return Some((trimmed.to_string(), target, trimmed.len()));
        }
    }

    // Correo: token hasta un separador, con una única `@`.
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '(' | ')' | '[' | ']'))
        .unwrap_or(rest.len());
    let candidate = &rest[..end];
    if is_email(candidate) {
        return Some((
            candidate.to_string(),
            format!("mailto:{candidate}"),
            candidate.len(),
        ));
    }
    None
}

/// Recorta puntuación final y paréntesis de cierre no balanceados (R5).
fn trim_autolink(text: &str) -> (&str, ()) {
    let mut end = text.len();
    loop {
        let slice = &text[..end];
        let Some(last) = slice.chars().next_back() else {
            break;
        };
        let trim = match last {
            '.' | ',' | ':' | ';' | '!' | '?' | '\'' | '"' => true,
            ')' => {
                let opens = slice.chars().filter(|&c| c == '(').count();
                let closes = slice.chars().filter(|&c| c == ')').count();
                closes > opens
            }
            _ => false,
        };
        if trim {
            end -= last.len_utf8();
        } else {
            break;
        }
    }
    (&text[..end], ())
}

fn is_autolink_boundary(text: &str, at: usize) -> bool {
    if at == 0 {
        return true;
    }
    match text[..at].chars().next_back() {
        Some(c) => c.is_whitespace() || matches!(c, '(' | '[' | '*' | '_' | '~' | '>' | '"' | '\''),
        None => true,
    }
}

fn is_email(text: &str) -> bool {
    let Some(at) = text.find('@') else {
        return false;
    };
    if text[at + 1..].contains('@') {
        return false;
    }
    let local = &text[..at];
    let domain = &text[at + 1..];
    if local.is_empty() || domain.is_empty() {
        return false;
    }
    if !domain.contains('.') || domain.starts_with('.') || domain.ends_with('.') {
        return false;
    }
    local.chars().all(|c| {
        c.is_ascii_alphanumeric()
            || matches!(
                c,
                '.' | '_'
                    | '%'
                    | '+'
                    | '-'
                    | '!'
                    | '#'
                    | '$'
                    | '&'
                    | '\''
                    | '*'
                    | '/'
                    | '='
                    | '?'
                    | '^'
                    | '`'
                    | '{'
                    | '|'
                    | '}'
                    | '~'
            )
    }) && domain
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// HTML inline literal: etiquetas, comentarios y declaraciones.
fn parse_inline_html(rest: &str) -> Option<(String, usize)> {
    if let Some(inner) = rest.strip_prefix("<!--") {
        let end = inner.find("-->")?;
        return Some((rest[..3 + end + 3].to_string(), 3 + end + 3));
    }
    if let Some(inner) = rest.strip_prefix("<![CDATA[") {
        let end = inner.find("]]>")?;
        return Some((rest[..9 + end + 3].to_string(), 9 + end + 3));
    }
    if rest.starts_with("<?") {
        let end = rest.find("?>")?;
        return Some((rest[..end + 2].to_string(), end + 2));
    }
    if rest.starts_with("<!") {
        let end = rest.find('>')?;
        return Some((rest[..=end].to_string(), end + 1));
    }

    let mut chars = rest.char_indices();
    chars.next(); // '<'
    let mut idx = 1;
    if rest[1..].starts_with('/') {
        idx = 2;
    }
    let name_start = idx;
    while idx < rest.len()
        && rest[idx..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        idx += rest[idx..].chars().next().unwrap().len_utf8();
    }
    if idx == name_start {
        return None;
    }
    let end = rest[idx..].find('>')?;
    let total = idx + end + 1;
    Some((rest[..total].to_string(), total))
}

/// Entidad nominal o numérica (tabla acotada, R6).
fn parse_entity(rest: &str) -> Option<(String, usize)> {
    let semi = rest.find(';')?;
    if semi > 32 {
        return None;
    }
    let body = &rest[1..semi];
    if let Some(num) = body.strip_prefix('#') {
        let value = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            num.parse::<u32>().ok()?
        };
        let ch = char::from_u32(value)?;
        return Some((ch.to_string(), semi + 1));
    }
    let decoded = named_entity(body)?;
    Some((decoded.to_string(), semi + 1))
}

fn named_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{00a0}",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "hellip" => "…",
        "mdash" => "—",
        "ndash" => "–",
        "laquo" => "«",
        "raquo" => "»",
        "times" => "×",
        "divide" => "÷",
        "deg" => "°",
        "plusmn" => "±",
        "frac12" => "½",
        "sup2" => "²",
        "sup3" => "³",
        "micro" => "µ",
        "para" => "¶",
        "sect" => "§",
        "middot" => "·",
        "bull" => "•",
        "dagger" => "†",
        "Dagger" => "‡",
        "euro" => "€",
        "pound" => "£",
        "yen" => "¥",
        "cent" => "¢",
        "larr" => "←",
        "rarr" => "→",
        "uarr" => "↑",
        "darr" => "↓",
        "harr" => "↔",
        "le" => "≤",
        "ge" => "≥",
        "ne" => "≠",
        "asymp" => "≈",
        "infin" => "∞",
        "sum" => "∑",
        "prod" => "∏",
        "radic" => "√",
        "int" => "∫",
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" => "θ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "omicron" => "ο",
        "pi" => "π",
        "rho" => "ρ",
        "sigma" => "σ",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" => "φ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        "Alpha" => "Α",
        "Beta" => "Β",
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Omega" => "Ω",
        "Sigma" => "Σ",
        "Pi" => "Π",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{parse_inline, unescape_ascii_punct};

    #[test]
    fn test_escape_before_delimiters() {
        assert_eq!(
            parse_inline("\\*x\\*"),
            vec![InlineNode::Text("*x*".into())]
        );
        assert_eq!(unescape_ascii_punct("a\\*b"), "a*b");
    }

    #[test]
    fn test_code_span_exact_run() {
        assert_eq!(
            parse_inline("``a ` b``"),
            vec![InlineNode::Code("a ` b".into())]
        );
        assert_eq!(parse_inline("` `` `"), vec![InlineNode::Code("``".into())]);
    }

    #[test]
    fn test_strikethrough_requires_same_length() {
        assert_eq!(
            parse_inline("~~a~~"),
            vec![InlineNode::Strikethrough(vec![InlineNode::Text(
                "a".into()
            )])]
        );
        assert_eq!(
            parse_inline("~~~a~~~"),
            vec![InlineNode::Text("~~~a~~~".into())]
        );
    }

    #[test]
    fn test_autolink_inside_link_label_is_not_created() {
        let nodes = parse_inline("[https://a.example](url)");
        assert!(nodes
            .iter()
            .all(|n| !matches!(n, InlineNode::Autolink { .. })));
    }

    #[test]
    fn test_entity_out_of_range_is_literal() {
        assert_eq!(
            parse_inline("&#x110000;"),
            vec![InlineNode::Text("&#x110000;".into())]
        );
    }
}
