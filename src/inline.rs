//! Motor inline de Markdown: escapes, code spans, énfasis anidado, tachado,
//! enlaces/imágenes (inline y de referencia), autolinks, notas al pie,
//! entidades y HTML inline literal.
//!
//! El énfasis se resuelve con un parser recursivo que respeta las reglas de
//! *flanking* de CommonMark y la regla intraword de `_` (A-12). La profundidad
//! se acota a [`crate::parser::MAX_INLINE_DEPTH`] y, al superarla, el contenido
//! se degrada a texto literal (FR-018).

use crate::parser::{
    normalize_reference_id, unescape_ascii_punct, InlineNode, InlineRefs, MAX_INLINE_DEPTH,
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
    let nodes = parse_seq(text, refs, allow_links, depth);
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

/// Parsea una secuencia inline completa: tokeniza los constructos y resuelve
/// el énfasis con la pila de delimitadores de CommonMark al final.
fn parse_seq(
    text: &str,
    refs: Option<&InlineRefs>,
    allow_links: bool,
    depth: usize,
) -> Vec<InlineNode> {
    if depth > MAX_INLINE_DEPTH {
        return vec![InlineNode::Text(text.to_string())];
    }

    let mut out: Vec<InlineNode> = Vec::new();
    let mut buf = String::new();
    let mut delims: Vec<DelimRun> = Vec::new();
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

        // 3b. Wikilink de Obsidian `[[...]]` (FR-003 / A-75; data-model.md §1.1).
        // Dentro de etiquetas de enlace y de código permanece literal.
        if allow_links && rest.starts_with("[[") {
            if let Some((node, consumed)) = parse_wikilink(rest) {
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

        // 5. Runs de delimitadores de énfasis / tachado (FR-008 / A-79): se
        // registran en la pila y se resuelven al final con el algoritmo de
        // CommonMark (regla del 3 incluida). Los runs de más de dos tildes son
        // texto literal (regla GFM vigente).
        let ch = rest.chars().next().unwrap();
        if ch == '*' || ch == '_' || ch == '~' {
            let run_len = rest.chars().take_while(|&c| c == ch).count();
            if !(ch == '~' && run_len > 2) {
                let (can_open, can_close) = flanking(text, i, run_len, ch);
                flush(&mut buf, &mut out);
                let node_idx = out.len();
                out.push(InlineNode::Text(rest[..run_len].to_string()));
                delims.push(DelimRun {
                    ch,
                    can_open,
                    can_close,
                    node_idx,
                    len: run_len,
                    dead: false,
                });
                i += run_len;
                continue;
            }
            buf.push_str(&rest[..run_len]);
            i += run_len;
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

        // 8. Comentario de Obsidian `%%...%%` (FR-004 / A-76; data-model.md §1.2).
        // Después de los autolinks para no romper URLs con `%`; los code spans
        // ya se han consumido en el paso 2, así que aquí nunca se interpretan.
        // El comentario absorbe un espacio previo para que el texto visible se
        // lea continuo («Texto %%x%% final» → «Texto final», FR-004).
        if rest.starts_with("%%") {
            if let Some((content, consumed)) = parse_obsidian_comment(rest) {
                if buf.ends_with(' ') {
                    buf.pop();
                }
                flush(&mut buf, &mut out);
                out.push(InlineNode::Comment { content });
                i += consumed;
                continue;
            }
        }

        // Los saltos de línea reales de un párrafo llegan como `\r` desde
        // `join_paragraph_lines` (CommonMark §6.8): precedidos de 2+ espacios
        // son salto duro (los espacios se consumen); en caso contrario, salto
        // blando que equivale a un espacio. Los `\n` procedentes de entidades
        // pasan intactos (ejemplo 39 de la suite).
        if ch == '\r' {
            let trailing_spaces = buf.chars().rev().take_while(|c| *c == ' ').count();
            for _ in 0..trailing_spaces {
                buf.pop();
            }
            if trailing_spaces >= 2 {
                buf.push('\n');
            } else {
                buf.push(' ');
            }
            i += 1;
            continue;
        }

        buf.push(ch);
        i += ch.len_utf8();
    }

    flush(&mut buf, &mut out);
    // Resolución del énfasis con la pila de delimitadores (FR-008 / A-79).
    process_emphasis(&mut out, &mut delims);
    out
}

/// Run de delimitadores de énfasis pendiente de resolver (CommonMark §0.1,
/// `data-model.md` §2.3). `len` es la longitud actual restante del run (los
/// caracteres se consumen al emparejar); `node_idx` apunta al nodo `Text` que
/// contiene exactamente el run dentro de la lista de nodos.
#[derive(Debug, Clone)]
struct DelimRun {
    ch: char,
    can_open: bool,
    can_close: bool,
    node_idx: usize,
    len: usize,
    dead: bool,
}

/// Resuelve el énfasis sobre los nodos ya tokenizados: recorre los runs de
/// delimitadores de izquierda a derecha y empareja cada closer con el opener
/// válido más cercano, aplicando la regla del 3 de CommonMark y la cota
/// `openers_bottom` (traducción fiel de `process_emphasis` de cmark 0.31.2,
/// verificada contra la suite oficial y la implementación de referencia).
fn process_emphasis(nodes: &mut Vec<InlineNode>, delims: &mut [DelimRun]) {
    if delims.is_empty() {
        return;
    }
    // Cota inferior de búsqueda de opener por (carácter, can_open, len % 3):
    // '_' → 2 + can_open·3 + len%3 · '*' → 8 + can_open·3 + len%3.
    let mut openers_bottom = [0usize; 15];
    let mut closer_idx = 0usize;
    while closer_idx < delims.len() {
        if delims[closer_idx].dead || !delims[closer_idx].can_close {
            closer_idx += 1;
            continue;
        }
        let bottom_idx = match delims[closer_idx].ch {
            '_' => 2 + if delims[closer_idx].can_open { 3 } else { 0 } + delims[closer_idx].len % 3,
            _ => 8 + if delims[closer_idx].can_open { 3 } else { 0 } + delims[closer_idx].len % 3,
        };
        // Buscar hacia atrás el opener válido más cercano.
        let bound = openers_bottom[bottom_idx];
        let mut opener_idx: Option<usize> = None;
        let mut j = closer_idx;
        while j > bound {
            j -= 1;
            let d = &delims[j];
            if d.dead || !d.can_open || d.ch != delims[closer_idx].ch {
                continue;
            }
            let closer = &delims[closer_idx];
            // Regla GFM vigente del tachado: el cierre debe alcanzar la
            // longitud de la apertura (comportamiento previo preservado;
            // `~~a~` queda literal).
            if d.ch == '~' && closer.len < d.len {
                continue;
            }
            // Regla del 3 (traducción literal de cmark): el emparejamiento se
            // permite si el delimitador no es «odd», o closer.len % 3 == 0, o
            // (opener.len + closer.len) % 3 != 0.
            let odd = closer.can_open || d.can_close;
            if !odd || closer.len.is_multiple_of(3) || !(d.len + closer.len).is_multiple_of(3) {
                opener_idx = Some(j);
                break;
            }
        }
        match opener_idx {
            Some(oi) => {
                // S_insert_emph: devuelve el índice por el que continuar (el
                // mismo closer si aún le quedan caracteres).
                closer_idx = insert_emph(nodes, delims, oi, closer_idx);
            }
            None => {
                // Sin opener: fijar cota para búsquedas futuras y retirar el
                // closer si tampoco puede abrir (su texto queda literal).
                openers_bottom[bottom_idx] = closer_idx;
                if !delims[closer_idx].can_open {
                    delims[closer_idx].dead = true;
                }
                closer_idx += 1;
            }
        }
    }
}

/// Inserta el énfasis entre `op` y `cl` (traducción de `S_insert_emph` de
/// cmark): consume `use_delims` caracteres del run de apertura (por el final)
/// y del de cierre (por el inicio), mata los delimitadores intermedios y
/// envuelve los nodos intermedios. Devuelve el índice del closer por el que
/// continuar (el mismo si no se agotó; el siguiente en caso contrario).
fn insert_emph(
    nodes: &mut Vec<InlineNode>,
    delims: &mut [DelimRun],
    op: usize,
    cl: usize,
) -> usize {
    let on = delims[op].node_idx;
    let cn = delims[cl].node_idx;
    let ch = delims[op].ch;
    let use_delims = if delims[cl].len >= 2 && delims[op].len >= 2 {
        2
    } else {
        1
    };

    // Consumir caracteres del run de apertura (por el final) y del de cierre
    // (por el inicio). Los delimitadores son ASCII de 1 byte.
    if let InlineNode::Text(s) = &mut nodes[on] {
        let new_len = s.len().saturating_sub(use_delims);
        s.truncate(new_len);
    }
    if let InlineNode::Text(s) = &mut nodes[cn] {
        s.drain(..use_delims.min(s.len()));
    }
    delims[op].len -= use_delims;
    delims[cl].len -= use_delims;

    // Los delimitadores estrictamente entre opener y closer mueren: su texto
    // queda literal dentro del contenido envuelto.
    for d in delims.iter_mut().take(cl).skip(op + 1) {
        d.dead = true;
    }

    // Envolver los nodos intermedios en Italic/Bold/Strikethrough.
    let inner: Vec<InlineNode> = nodes.drain(on + 1..cn).collect();
    let emph = make_emphasis(ch, use_delims, inner);
    nodes.insert(on + 1, emph);
    // El rango [on+1, cn) de longitud L pasa a medir 1.
    let shift = (on + 2) as isize - cn as isize;
    for d in delims.iter_mut() {
        if !d.dead && d.node_idx >= cn {
            d.node_idx = (d.node_idx as isize + shift) as usize;
        }
    }

    // Si el opener se agotó, retirar su nodo (y desplazar índices).
    if delims[op].len == 0 {
        delims[op].dead = true;
        nodes.remove(on);
        for d in delims.iter_mut() {
            if !d.dead && d.node_idx > on {
                d.node_idx -= 1;
            }
        }
    }

    // Si el closer se agotó, retirar su nodo y continuar por el siguiente;
    // si no, el mismo closer se reprocesa (puede emparejar de nuevo).
    if delims[cl].len == 0 {
        delims[cl].dead = true;
        let cn_now = delims[cl].node_idx;
        nodes.remove(cn_now);
        for d in delims.iter_mut() {
            if !d.dead && d.node_idx > cn_now {
                d.node_idx -= 1;
            }
        }
        // Puede haber delimitadores muertos justo después: el bucle principal
        // los salta por el flag `dead`.
        cl + 1
    } else {
        cl
    }
}

/// Decodifica las entidades HTML de una cadena (destinos y títulos de enlace,
/// cadenas de información de cerca: CommonMark las decodifica allí, ejemplos
/// 32–34 de la suite). Las entidades desconocidas quedan literales.
pub(crate) fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < text.len() {
        let rest = &text[i..];
        if rest.starts_with('&') {
            if let Some((decoded, consumed)) = parse_entity(rest) {
                out.push_str(&decoded);
                i += consumed;
                continue;
            }
        }
        let ch = rest.chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn flush(buf: &mut String, out: &mut Vec<InlineNode>) {
    if !buf.is_empty() {
        out.push(InlineNode::Text(std::mem::take(buf)));
    }
}

/// Wikilink de Obsidian: `[[destino]]`, `[[destino|alias]]`, `[[destino#ancla]]`
/// y `[[#ancla]]` (FR-003 / A-75; data-model.md §1.1). Devuelve `None` para
/// formas inválidas (`[[]]`, `[[ ]]`, `[[|#x]]`), que quedan literales. El
/// destino se guarda crudo: la resolución de rutas ocurre al hacer clic.
fn parse_wikilink(rest: &str) -> Option<(InlineNode, usize)> {
    let after_open = rest.strip_prefix("[[")?;
    let close = after_open.find("]]")?;
    let inner = &after_open[..close];
    if inner.trim().is_empty() {
        return None;
    }
    let (dest_part, alias_raw) = match inner.split_once('|') {
        Some((d, a)) => (d, Some(a)),
        None => (inner, None),
    };
    let (target, anchor) = match dest_part.split_once('#') {
        Some((t, a)) if !a.is_empty() => (t, Some(a.to_string())),
        Some((t, _)) => (t, None),
        None => (dest_part, None),
    };
    if target.trim().is_empty() && anchor.is_none() {
        return None;
    }
    let alias = alias_raw.filter(|a| !a.is_empty()).map(str::to_string);
    Some((
        InlineNode::WikiLink {
            target: target.to_string(),
            anchor,
            alias,
        },
        2 + close + 2,
    ))
}

/// Comentario inline de Obsidian `%%texto%%` (FR-004 / A-76; data-model.md §1.2).
/// Emparejado por pares de izquierda a derecha; sin pareja de cierre (o con
/// contenido vacío, `%%%%`) queda literal.
fn parse_obsidian_comment(rest: &str) -> Option<(String, usize)> {
    let after_open = rest.strip_prefix("%%")?;
    let close = after_open.find("%%")?;
    let content = &after_open[..close];
    if content.is_empty() {
        return None;
    }
    Some((content.to_string(), 2 + close + 2))
}

/// Construye el nodo de énfasis ya emparejado (FR-008 / data-model.md §2.3):
/// `~` → tachado GFM; 1 carácter → cursiva; 2 → negrita (el anidamiento, como
/// `***x***` → `Italic(Bold)`, lo produce la pila de delimitadores).
fn make_emphasis(ch: char, use_delims: usize, children: Vec<InlineNode>) -> InlineNode {
    if ch == '~' {
        return InlineNode::Strikethrough(children);
    }
    if use_delims == 1 {
        InlineNode::Italic(children)
    } else {
        InlineNode::Bold(children)
    }
}

/// ¿Es `c` puntuación según CommonMark (categorías Unicode P o S)? Aproximación
/// por rangos sobre `std` (sin tablas Unicode externas, Principio IV): ASCII,
/// Latin-1 (incluidos símbolos monetarios y matemáticos), puntuación general,
/// monedas, flechas, operadores matemáticos, formas y símbolos comunes. Sin
/// esto, `*£*bravo.` se interpretaría como énfasis en lugar de texto literal
/// (suite CommonMark, ejemplo 354).
fn is_commonmark_punctuation(c: char) -> bool {
    if c.is_ascii_punctuation() {
        return true;
    }
    matches!(
        c as u32,
        0x00A1..=0x00BF
            | 0x00D7
            | 0x00F7
            | 0x2010..=0x2027
            | 0x2030..=0x205E
            | 0x20A0..=0x20BF
            | 0x2100..=0x214F
            | 0x2190..=0x21FF
            | 0x2200..=0x22FF
            | 0x25A0..=0x25FF
            | 0x2600..=0x26FF
            | 0x2700..=0x27BF
            | 0x2E00..=0x2E7F
            | 0x3001..=0x3003
            | 0xFF01..=0xFF0F
            | 0xFF1A..=0xFF20
            | 0xFF3B..=0xFF40
            | 0xFF5B..=0xFF65
    )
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
    let before_punct = before.is_some_and(is_commonmark_punctuation);
    let after_punct = after.is_some_and(is_commonmark_punctuation);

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
            let mut content = raw.replace(['\n', '\r'], " ");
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
            // Línea base de regresión (specs 000–007): `[]()` —etiqueta Y
            // destino vacíos— permanece literal, aunque CommonMark lo admita
            // como enlace (desviación declarada, documentada en la spec 013).
            // Una etiqueta vacía con destino no vacío sí es enlace (ejemplo 484).
            if !is_image && label.is_empty() && target.is_empty() {
                return None;
            }
            // CommonMark: un enlace no puede contener otro enlace. Si la
            // etiqueta ya contiene un enlace, el enlace exterior falla y queda
            // literal (el interior se parsea al continuar el escáner).
            if !is_image {
                let label_nodes = parse_seq(label, refs, true, depth + 1);
                if contains_link(&label_nodes) {
                    return None;
                }
            }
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
                if !is_image {
                    let label_nodes = parse_seq(label, refs, true, depth + 1);
                    if contains_link(&label_nodes) {
                        return None;
                    }
                }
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
        // El texto alternativo es texto plano del contenido: las imágenes
        // anidadas aportan su propio alt y los enlaces su etiqueta (CommonMark,
        // ejemplos 520 y 574 de la suite).
        let alt = plain_alt_text(&parse_seq(label, refs, false, depth + 1));
        InlineNode::Image { alt, target, title }
    } else {
        let children = parse_seq(label, refs, false, depth + 1);
        InlineNode::Link {
            children,
            target,
            title,
        }
    }
}

/// ¿Contiene el subárbol algún enlace? (CommonMark: los enlaces no anidan.)
fn contains_link(nodes: &[InlineNode]) -> bool {
    nodes.iter().any(|n| match n {
        InlineNode::Link { .. } => true,
        InlineNode::Bold(c) | InlineNode::Italic(c) | InlineNode::Strikethrough(c) => {
            contains_link(c)
        }
        _ => false,
    })
}

/// Texto plano del contenido de una descripción de imagen (CommonMark §6.3):
/// sin el marcador `🖼` ni formato; imágenes anidadas aportan su `alt` y los
/// enlaces el texto de su etiqueta.
fn plain_alt_text(nodes: &[InlineNode]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            InlineNode::Text(s) | InlineNode::Code(s) | InlineNode::Html(s) => out.push_str(s),
            InlineNode::Bold(c) | InlineNode::Italic(c) | InlineNode::Strikethrough(c) => {
                out.push_str(&plain_alt_text(c))
            }
            InlineNode::Link { children, .. } => out.push_str(&plain_alt_text(children)),
            InlineNode::Image { alt, .. } => out.push_str(alt),
            InlineNode::Autolink { label, .. } => out.push_str(label),
            InlineNode::FootnoteRef { number, .. } => out.push_str(&format!("[{number}]")),
            InlineNode::WikiLink {
                target,
                anchor,
                alias,
            } => out.push_str(&crate::parser::wikilink_visible_text(target, anchor, alias)),
            InlineNode::Comment { .. } => {}
        }
    }
    out
}

fn resolve_reference(id: &str, refs: Option<&InlineRefs>) -> Option<(String, Option<String>)> {
    let refs = refs?;
    // CommonMark compara etiquetas SIN procesar escapes (ejemplo 545): la
    // clave es el texto crudo plegado.
    let key = normalize_reference_id(id);
    refs.link_refs
        .get(&key)
        .map(|link| (link.target.clone(), link.title.clone()))
}

/// Índice del `]` que cierra el `[` en `start`. Los *code spans* protegen su
/// contenido: un `]` dentro de `` `…` `` no cierra la etiqueta (CommonMark;
/// ejemplo 342 de la suite).
fn find_matching_bracket(text: &str, start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut escaped = false;
    let mut code_run: Option<usize> = None;
    let mut chars = text[start..].char_indices().peekable();
    while let Some((off, ch)) = chars.next() {
        if escaped {
            escaped = false;
            continue;
        }
        if let Some(open_run) = code_run {
            if ch == '`' {
                let mut run = 1usize;
                while chars.peek().is_some_and(|(_, c)| *c == '`') {
                    chars.next();
                    run += 1;
                }
                if run == open_run {
                    code_run = None;
                }
            }
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '`' => {
                let mut run = 1usize;
                while chars.peek().is_some_and(|(_, c)| *c == '`') {
                    chars.next();
                    run += 1;
                }
                code_run = Some(run);
            }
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
        target = unescape_ascii_punct(&decode_entities(raw));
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
        // Destino vacío permitido (`[link]()`, CommonMark; ejemplo 485): la
        // etiqueta vacía (`[]()`) sigue siendo literal (regresión protegida).
        target = unescape_ascii_punct(&decode_entities(&inner[start..end]));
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
            let title = unescape_ascii_punct(&decode_entities(&inner[pos + 1..close]));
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
            let title = unescape_ascii_punct(&decode_entities(&inner[pos + 1..close]));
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
    // El nombre debe empezar por letra y seguir con letras, dígitos o guiones
    // (CommonMark §6.6); tras él sólo puede venir espacio, `/` o `>`.
    let first_ok = rest[name_start..]
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic());
    if !first_ok {
        return None;
    }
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
    let next_ch = rest[idx..].chars().next();
    if !matches!(next_ch, None | Some('>') | Some('/'))
        && !next_ch.is_some_and(|c| c.is_whitespace())
    {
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
        // FR-002 / A-74: lista cerrada ampliada — acentos latinos
        // precompuestos (español, francés, alemán, portugués).
        "aacute" => "á",
        "Aacute" => "Á",
        "eacute" => "é",
        "Eacute" => "É",
        "iacute" => "í",
        "Iacute" => "Í",
        "oacute" => "ó",
        "Oacute" => "Ó",
        "uacute" => "ú",
        "Uacute" => "Ú",
        "uuml" => "ü",
        "Uuml" => "Ü",
        "ntilde" => "ñ",
        "Ntilde" => "Ñ",
        "auml" => "ä",
        "Auml" => "Ä",
        "ouml" => "ö",
        "Ouml" => "Ö",
        "agrave" => "à",
        "Agrave" => "À",
        "egrave" => "è",
        "Egrave" => "È",
        "ograve" => "ò",
        "Ograve" => "Ò",
        "ugrave" => "ù",
        "Ugrave" => "Ù",
        "acirc" => "â",
        "Acirc" => "Â",
        "ecirc" => "ê",
        "Ecirc" => "Ê",
        "icirc" => "î",
        "Icirc" => "Î",
        "ocirc" => "ô",
        "Ocirc" => "Ô",
        "ucirc" => "û",
        "Ucirc" => "Û",
        "ccedil" => "ç",
        "Ccedil" => "Ç",
        "atilde" => "ã",
        "Atilde" => "Ã",
        "otilde" => "õ",
        "Otilde" => "Õ",
        "aring" => "å",
        "Aring" => "Å",
        "aelig" => "æ",
        "AElig" => "Æ",
        "oslash" => "ø",
        "Oslash" => "Ø",
        "oe" => "œ",
        "OE" => "Œ",
        "szlig" => "ß",
        "eth" => "ð",
        "ETH" => "Ð",
        "thorn" => "þ",
        "THORN" => "Þ",
        // FR-002 / A-74: tipográficas, espaciado y símbolos comunes.
        "ldquo" => "\u{201c}",
        "rdquo" => "\u{201d}",
        "lsquo" => "\u{2018}",
        "rsquo" => "\u{2019}",
        "sbquo" => "\u{201a}",
        "bdquo" => "\u{201e}",
        "oline" => "\u{203e}",
        "minus" => "\u{2212}",
        "shy" => "\u{ad}",
        "ensp" => "\u{2002}",
        "emsp" => "\u{2003}",
        "thinsp" => "\u{2009}",
        "zwj" => "\u{200d}",
        "zwnj" => "\u{200c}",
        "lrm" => "\u{200e}",
        "rlm" => "\u{200f}",
        "sup1" => "\u{b9}",
        "frac34" => "\u{be}",
        "iquest" => "¿",
        "iexcl" => "¡",
        "check" => "✓",
        "star" => "★",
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
    fn test_emphasis_rule_of_three() {
        // FR-008 / A-79: salidas del estándar CommonMark, verificadas el
        // 2027-01-01 con la implementación de referencia oficial (paquete
        // `commonmark` de John MacFarlane).
        assert_eq!(
            parse_inline("****foo****"),
            vec![InlineNode::Bold(vec![InlineNode::Bold(vec![
                InlineNode::Text("foo".into())
            ])])]
        );
        assert_eq!(
            parse_inline("*foo**bar**baz*"),
            vec![InlineNode::Italic(vec![
                InlineNode::Text("foo".into()),
                InlineNode::Bold(vec![InlineNode::Text("bar".into())]),
                InlineNode::Text("baz".into()),
            ])]
        );
        // `***foo**bar***` → salida canónica `foobar**` (el residual final `**`
        // lo produce el propio estándar, como en el ejemplo `**foo***` de la
        // suite; la expectativa inicial «sin restos» quedó refutada).
        assert_eq!(
            parse_inline("***foo**bar***"),
            vec![
                InlineNode::Italic(vec![
                    InlineNode::Bold(vec![InlineNode::Text("foo".into())]),
                    InlineNode::Text("bar".into()),
                ]),
                InlineNode::Text("**".into()),
            ]
        );
        // Casos adicionales verificados contra la implementación de referencia.
        assert_eq!(
            parse_inline("**a *b** c*"),
            vec![InlineNode::Italic(vec![
                InlineNode::Italic(vec![
                    InlineNode::Text("a ".into()),
                    InlineNode::Italic(vec![InlineNode::Text("b".into())]),
                ]),
                InlineNode::Text(" c".into()),
            ])]
        );
        assert_eq!(
            parse_inline("a*b*c"),
            vec![
                InlineNode::Text("a".into()),
                InlineNode::Italic(vec![InlineNode::Text("b".into())]),
                InlineNode::Text("c".into()),
            ]
        );
        assert_eq!(
            parse_inline("**foo**bar**"),
            vec![
                InlineNode::Bold(vec![InlineNode::Text("foo".into())]),
                InlineNode::Text("bar**".into()),
            ]
        );
        // Regresión idéntica de las reglas vigentes.
        assert_eq!(
            parse_inline("**a *b* c**"),
            vec![InlineNode::Bold(vec![
                InlineNode::Text("a ".into()),
                InlineNode::Italic(vec![InlineNode::Text("b".into())]),
                InlineNode::Text(" c".into()),
            ])]
        );
        assert_eq!(
            parse_inline("***x***"),
            vec![InlineNode::Italic(vec![InlineNode::Bold(vec![
                InlineNode::Text("x".into())
            ])])]
        );
        assert_eq!(
            parse_inline("~~a **b**~~"),
            vec![InlineNode::Strikethrough(vec![
                InlineNode::Text("a ".into()),
                InlineNode::Bold(vec![InlineNode::Text("b".into())]),
            ])]
        );
        assert_eq!(
            parse_inline("mi_variable_larga"),
            vec![InlineNode::Text("mi_variable_larga".into())]
        );
        assert_eq!(
            parse_inline("foo__bar__"),
            vec![InlineNode::Text("foo__bar__".into())]
        );
        assert_eq!(
            parse_inline("~~sin cierre"),
            vec![InlineNode::Text("~~sin cierre".into())]
        );
        assert_eq!(
            parse_inline("**sin cierre"),
            vec![InlineNode::Text("**sin cierre".into())]
        );
        assert_eq!(
            parse_inline("``a ` b``"),
            vec![InlineNode::Code("a ` b".into())]
        );
        assert_eq!(
            parse_inline("\\*no cursiva\\*"),
            vec![InlineNode::Text("*no cursiva*".into())]
        );
    }

    #[test]
    fn test_entity_out_of_range_is_literal() {
        assert_eq!(
            parse_inline("&#x110000;"),
            vec![InlineNode::Text("&#x110000;".into())]
        );
    }

    #[test]
    fn test_extended_entities() {
        // FR-002 / A-74: la lista cerrada ampliada decodifica; las desconocidas
        // permanecen literales. La tabla completa se valida nombre a nombre.
        let expected: &[(&str, &str)] = &[
            // Acentos latinos precompuestos (ES/FR/DE/PT).
            ("aacute", "á"),
            ("Aacute", "Á"),
            ("eacute", "é"),
            ("Eacute", "É"),
            ("iacute", "í"),
            ("Iacute", "Í"),
            ("oacute", "ó"),
            ("Oacute", "Ó"),
            ("uacute", "ú"),
            ("Uacute", "Ú"),
            ("uuml", "ü"),
            ("Uuml", "Ü"),
            ("ntilde", "ñ"),
            ("Ntilde", "Ñ"),
            ("auml", "ä"),
            ("Auml", "Ä"),
            ("ouml", "ö"),
            ("Ouml", "Ö"),
            ("agrave", "à"),
            ("Agrave", "À"),
            ("egrave", "è"),
            ("Egrave", "È"),
            ("ograve", "ò"),
            ("Ograve", "Ò"),
            ("ugrave", "ù"),
            ("Ugrave", "Ù"),
            ("acirc", "â"),
            ("Acirc", "Â"),
            ("ecirc", "ê"),
            ("Ecirc", "Ê"),
            ("icirc", "î"),
            ("Icirc", "Î"),
            ("ocirc", "ô"),
            ("Ocirc", "Ô"),
            ("ucirc", "û"),
            ("Ucirc", "Û"),
            ("ccedil", "ç"),
            ("Ccedil", "Ç"),
            ("atilde", "ã"),
            ("Atilde", "Ã"),
            ("otilde", "õ"),
            ("Otilde", "Õ"),
            ("aring", "å"),
            ("Aring", "Å"),
            ("aelig", "æ"),
            ("AElig", "Æ"),
            ("oslash", "ø"),
            ("Oslash", "Ø"),
            ("oe", "œ"),
            ("OE", "Œ"),
            ("szlig", "ß"),
            ("eth", "ð"),
            ("ETH", "Ð"),
            ("thorn", "þ"),
            ("THORN", "Þ"),
            // Tipográficas, espaciado y símbolos comunes.
            ("ldquo", "\u{201c}"),
            ("rdquo", "\u{201d}"),
            ("lsquo", "\u{2018}"),
            ("rsquo", "\u{2019}"),
            ("sbquo", "\u{201a}"),
            ("bdquo", "\u{201e}"),
            ("oline", "\u{203e}"),
            ("minus", "\u{2212}"),
            ("shy", "\u{ad}"),
            ("ensp", "\u{2002}"),
            ("emsp", "\u{2003}"),
            ("thinsp", "\u{2009}"),
            ("zwj", "\u{200d}"),
            ("zwnj", "\u{200c}"),
            ("lrm", "\u{200e}"),
            ("rlm", "\u{200f}"),
            ("sup1", "\u{b9}"),
            ("frac34", "\u{be}"),
            ("iquest", "¿"),
            ("iexcl", "¡"),
            ("check", "✓"),
            ("star", "★"),
        ];
        for (name, ch) in expected {
            let input = format!("&{name};");
            assert_eq!(
                parse_inline(&input),
                vec![InlineNode::Text((*ch).to_string())],
                "la entidad &{name}; debe decodificarse"
            );
        }
        // Mayúsculas y minúsculas son entidades distintas (HTML es case-sensitive).
        assert_ne!(parse_inline("&Aacute;"), parse_inline("&aacute;"));
        assert_eq!(parse_inline("&Aacute;"), vec![InlineNode::Text("Á".into())]);
        // Las desconocidas siguen literales (lista cerrada).
        assert_eq!(
            parse_inline("&desconocida; &notanentity; &acute"),
            vec![InlineNode::Text(
                "&desconocida; &notanentity; &acute".into()
            )]
        );
        // Las previas no regresan y las numéricas no cambian.
        assert_eq!(
            parse_inline("&amp; &lt; &#233; &#xE9;"),
            vec![InlineNode::Text("& < é é".into())]
        );
    }
}
