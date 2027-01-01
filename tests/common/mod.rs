//! Arnés compartido de conformidad (T003): lectura de fixtures, extracción del
//! texto visible, enlaces y notas, y comparación con los ficheros `.expected`.

#![allow(dead_code)]

use lightmd::parser::{parse_markdown, Block, InlineNode};
use std::fs;
use std::path::{Path, PathBuf};

pub struct Fixture {
    pub path: PathBuf,
    pub markdown: String,
    pub expected_text: Option<String>,
    pub expected_links: Option<Vec<String>>,
    pub expected_notes: Option<Vec<String>>,
}

pub fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// Todos los `.md` de `tests/fixtures/`, incluido `corpus.md`.
pub fn fixture_paths() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(fixture_dir())
        .expect("tests/fixtures debe existir")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("md"))
        .collect();
    paths.sort();
    paths
}

/// Carga un fixture y sus secciones `===TEXT===`, `===LINKS===` y `===NOTES===`.
pub fn load_fixture(path: &Path) -> Fixture {
    let markdown = fs::read_to_string(path).expect("fixture legible");
    let expected_path = path.with_extension("expected");
    let raw = fs::read_to_string(&expected_path).ok();

    let mut expected_text = None;
    let mut expected_links = None;
    let mut expected_notes = None;

    if let Some(raw) = raw {
        let mut section: Option<&str> = None;
        let mut text = String::new();
        let mut links: Vec<String> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        for line in raw.lines() {
            match line {
                "===TEXT===" => section = Some("text"),
                "===LINKS===" => section = Some("links"),
                "===NOTES===" => section = Some("notes"),
                other => match section {
                    Some("text") => {
                        text.push_str(other);
                        text.push('\n');
                    }
                    Some("links") if !other.is_empty() => links.push(other.to_string()),
                    Some("notes") if !other.is_empty() => {
                        notes.push(unescape_corpus(other));
                    }
                    _ => {}
                },
            }
        }
        if !text.is_empty() || raw.contains("===TEXT===") {
            expected_text = Some(text.trim_end_matches('\n').to_string());
        }
        if raw.contains("===LINKS===") {
            expected_links = Some(links);
        }
        if raw.contains("===NOTES===") {
            expected_notes = Some(notes);
        }
    }

    Fixture {
        path: path.to_path_buf(),
        markdown,
        expected_text,
        expected_links,
        expected_notes,
    }
}

/// Texto visible del documento, tal y como lo indexa la búsqueda.
pub fn visible_text(blocks: &[Block]) -> String {
    blocks
        .iter()
        .map(Block::searchable_text)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Destinos de enlaces, autolinks, *wikilinks* e imágenes, en orden de aparición.
pub fn collect_links(blocks: &[Block]) -> Vec<String> {
    fn inline(nodes: &[InlineNode], out: &mut Vec<String>) {
        for node in nodes {
            match node {
                InlineNode::Link {
                    children, target, ..
                } => {
                    out.push(target.clone());
                    inline(children, out);
                }
                InlineNode::Autolink { target, .. } => out.push(target.clone()),
                InlineNode::WikiLink { target, .. } => out.push(target.clone()),
                InlineNode::Bold(children)
                | InlineNode::Italic(children)
                | InlineNode::Strikethrough(children) => inline(children, out),
                _ => {}
            }
        }
    }

    let mut out = Vec::new();
    for block in blocks {
        match block {
            Block::Heading { inline: nodes, .. } | Block::Paragraph { inline: nodes } => {
                inline(nodes, &mut out);
            }
            Block::Quote { blocks } => out.extend(collect_links(blocks)),
            Block::Callout { title, blocks, .. } => {
                if let Some(nodes) = title {
                    inline(nodes, &mut out);
                }
                out.extend(collect_links(blocks));
            }
            Block::List { items, .. } => {
                for item in items {
                    out.extend(collect_links(&item.blocks));
                }
            }
            Block::Table { headers, rows, .. } => {
                for cell in headers {
                    inline(cell, &mut out);
                }
                for row in rows {
                    for cell in row {
                        inline(cell, &mut out);
                    }
                }
            }
            Block::FootnoteSection { notes } => {
                for note in notes {
                    out.extend(collect_links(&note.blocks));
                }
            }
            _ => {}
        }
    }
    out
}

/// Notas al pie como `número|id|texto visible`.
pub fn collect_notes(blocks: &[Block]) -> Vec<String> {
    let mut out = Vec::new();
    for block in blocks {
        if let Block::FootnoteSection { notes } = block {
            for note in notes {
                out.push(format!(
                    "{}|{}|{}",
                    note.number,
                    note.id,
                    visible_text(&note.blocks)
                ));
            }
        }
    }
    out
}

/// Devuelve las discrepancias de un fixture (vacío si pasa).
pub fn check_fixture(path: &Path) -> Vec<String> {
    let fixture = load_fixture(path);
    let blocks = parse_markdown(&fixture.markdown);
    let mut failures = Vec::new();

    if let Some(expected) = &fixture.expected_text {
        let actual = visible_text(&blocks);
        if actual != *expected {
            failures.push(format!(
                "{}: texto visible distinto\n--- esperado ---\n{}\n--- obtenido ---\n{}",
                fixture.path.display(),
                expected,
                actual
            ));
        }
    }
    if let Some(expected) = &fixture.expected_links {
        let actual = collect_links(&blocks);
        if actual != *expected {
            failures.push(format!(
                "{}: enlaces distintos\n--- esperado ---\n{:?}\n--- obtenido ---\n{:?}",
                fixture.path.display(),
                expected,
                actual
            ));
        }
    }
    if let Some(expected) = &fixture.expected_notes {
        let actual = collect_notes(&blocks);
        if actual != *expected {
            failures.push(format!(
                "{}: notas distintas\n--- esperado ---\n{:?}\n--- obtenido ---\n{:?}",
                fixture.path.display(),
                expected,
                actual
            ));
        }
    }

    failures
}

/// Casos del corpus: `(id, prioridad, markdown, texto esperado)`.
pub fn corpus_cases() -> Vec<(usize, String, String, String)> {
    let md = fs::read_to_string(fixture_dir().join("corpus.md")).expect("corpus.md");
    let expected_raw =
        fs::read_to_string(fixture_dir().join("corpus.expected")).expect("corpus.expected");

    let mut expected: std::collections::HashMap<usize, (String, String)> =
        std::collections::HashMap::new();
    for line in expected_raw.lines() {
        let mut parts = line.splitn(3, '\t');
        let id: usize = parts.next().unwrap().parse().unwrap();
        let prio = parts.next().unwrap().to_string();
        let text = unescape_corpus(parts.next().unwrap_or(""));
        expected.insert(id, (prio, text));
    }

    let mut cases = Vec::new();
    let mut current: Option<(usize, String)> = None;
    let mut body = String::new();
    for line in md.lines() {
        if let Some(rest) = line.strip_prefix("<!-- case: ") {
            if let Some((id, prio)) = current.take() {
                let expected_text = expected
                    .remove(&id)
                    .map(|(_, text)| text)
                    .unwrap_or_default();
                cases.push((
                    id,
                    prio,
                    body.trim_end_matches('\n').to_string(),
                    expected_text,
                ));
            }
            let mut parts = rest.trim_end_matches(" -->").split_whitespace();
            let id = parts.next().unwrap().parse().unwrap();
            let prio = parts.next().unwrap().to_string();
            current = Some((id, prio));
            body.clear();
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    if let Some((id, prio)) = current.take() {
        let expected_text = expected
            .remove(&id)
            .map(|(_, text)| text)
            .unwrap_or_default();
        cases.push((
            id,
            prio,
            body.trim_end_matches('\n').to_string(),
            expected_text,
        ));
    }
    cases
}

fn unescape_corpus(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}
