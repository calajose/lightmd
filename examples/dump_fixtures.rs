use lightmd::parser::{parse_markdown, Block, InlineNode};
use std::fs;
use std::path::Path;

fn main() {
    let dir = Path::new("tests/fixtures");
    let mut paths: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md"))
        .collect();
    paths.sort();
    for path in paths {
        if path.file_name().and_then(|s| s.to_str()) == Some("corpus.md") {
            let md = fs::read_to_string(&path).unwrap();
            println!("@@@ corpus");
            for (id, prio, case) in split_corpus(&md) {
                let blocks = parse_markdown(&case);
                println!(
                    "{id}\t{prio}\t{}",
                    visible_text(&blocks)
                        .replace('\\', "\\\\")
                        .replace('\n', "\\n")
                );
            }
            println!("@@@END");
            continue;
        }
        let md = fs::read_to_string(&path).unwrap();
        let blocks = parse_markdown(&md);
        println!("@@@ {}", path.file_name().unwrap().to_string_lossy());
        println!("===TEXT===");
        println!("{}", visible_text(&blocks));
        println!("===LINKS===");
        for link in links(&blocks) {
            println!("{link}");
        }
        println!("===NOTES===");
        for note in notes(&blocks) {
            println!("{note}");
        }
        println!("@@@END");
    }
}

fn split_corpus(md: &str) -> Vec<(usize, String, String)> {
    let mut out = Vec::new();
    let mut current: Option<(usize, String)> = None;
    let mut body = String::new();
    for line in md.lines() {
        if let Some(rest) = line.strip_prefix("<!-- case: ") {
            if let Some((id, prio)) = current.take() {
                out.push((id, prio, body.trim_end_matches('\n').to_string()));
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
        out.push((id, prio, body.trim_end_matches('\n').to_string()));
    }
    out
}

fn visible_text(blocks: &[Block]) -> String {
    blocks
        .iter()
        .map(Block::searchable_text)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn links(blocks: &[Block]) -> Vec<String> {
    let mut out = Vec::new();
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
                InlineNode::Bold(c) | InlineNode::Italic(c) | InlineNode::Strikethrough(c) => {
                    inline(c, out)
                }
                _ => {}
            }
        }
    }
    for block in blocks {
        match block {
            Block::Heading { inline: n, .. } | Block::Paragraph { inline: n } => {
                inline(n, &mut out)
            }
            Block::Quote { blocks } => out.extend(links(blocks)),
            Block::List { items, .. } => {
                for item in items {
                    out.extend(links(&item.blocks));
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
            _ => {}
        }
    }
    out
}

fn notes(blocks: &[Block]) -> Vec<String> {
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
