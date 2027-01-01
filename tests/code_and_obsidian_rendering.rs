//! Verificación integrada de bloques de código, frontmatter YAML y *callouts* de Obsidian (`012`, T035).

use lightmd::callout::CalloutKind;
use lightmd::encoding::decode_file_bytes;
use lightmd::fonts;
use lightmd::frontmatter::entry_visible_text;
use lightmd::parser::{parse_markdown, Block};
use std::path::Path;

const COMBINED_FIXTURE_MD: &str = "\
---
title: Documento de validación de bloques de código y Obsidian
tags: [prueba, lightmd, codigo]
created: 2026-12-30
status: validación
---

# Documento de prueba

> Cita normal:
>
> Esta es una cita normal
> con varias líneas.

> [!info] Origen
> Primera línea del callout info con **negrita** y `código`.

> [!warning]
> Advertencia sin título personalizado.

> [!important] Rama `main` desde el primer commit
> Un `git clone` multilínea:
>
> ```bash
> git config --global init.defaultBranch main
> echo \"línea 2\"
> ```
>
> Tabla dentro de callout:
>
> | Col1 | Col2 |
> | --- | --- |
> | a | b |

> [!tip] Antes y después
> Texto del consejo con salto duro  
> segunda línea del consejo.

---

## Bloque sin lenguaje y caracteres de caja

```
<proyecto>/                  ← repo público (código)
├── .gitignore               ← specs, .specify, .opencode, specs-privado/
└── .specify   → specs-privado/.specify  (symlink local, ignorado)
```

## Bloque bash multilínea con heredoc y líneas en blanco

```bash
# 1. Ignorar ANTES de nada
cat >> .gitignore <<'EOF'

# Especificaciones
specs
.opencode
EOF

echo it's a test
echo normal line
```

## Bloque con línea larga (120+ caracteres) y token continuo (200+ caracteres)

```text
Mantén el tono y la longitud del resto del fichero, en español y sin comentarios de más. Enseñármelo antes de guardarlo.
https://ejemplo.org/ruta/muy/larga/sin/espacios/que/debe/ajustarse/automaticamente/sin/desbordar/el/marco/del/bloque/en/ningun/tamano/de/ventana/0123456789abcdef0123456789abcdef
```

## Bloque Markdown con cercas triples internas

````markdown
```bash
echo \"hola\"
```
# Título
````

## Sangría de cercas y código indentado

  ```rust
  fn main() {
      println!(\"hola\");
  }
  ```

    ```rust
    fn main() {}
    ```

Código indentado con tabulador:

\ttarget:
\t\tcc main.c

Párrafo tras código indentado.";

fn collect_all_code_blocks<'a>(blocks: &'a [Block], out: &mut Vec<(&'a str, &'a [String])>) {
    for b in blocks {
        match b {
            Block::CodeBlock { language, lines } => out.push((language.as_str(), lines.as_slice())),
            Block::Quote { blocks } | Block::Callout { blocks, .. } => {
                collect_all_code_blocks(blocks, out);
            }
            Block::List { items, .. } => {
                for item in items {
                    collect_all_code_blocks(&item.blocks, out);
                }
            }
            _ => {}
        }
    }
}

type CalloutRef<'a> = (
    &'a CalloutKind,
    Option<&'a [lightmd::parser::InlineNode]>,
    &'a [Block],
);

fn collect_all_callouts<'a>(blocks: &'a [Block], out: &mut Vec<CalloutRef<'a>>) {
    for b in blocks {
        match b {
            Block::Callout {
                kind,
                title,
                blocks,
            } => {
                out.push((kind, title.as_deref(), blocks));
                collect_all_callouts(blocks, out);
            }
            Block::Quote { blocks } => collect_all_callouts(blocks, out),
            Block::List { items, .. } => {
                for item in items {
                    collect_all_callouts(&item.blocks, out);
                }
            }
            _ => {}
        }
    }
}

#[test]
fn combined_fixture_parses_frontmatter_callouts_quotes_and_code_blocks() {
    let blocks = parse_markdown(COMBINED_FIXTURE_MD);

    // 1. Frontmatter YAML al inicio (nunca convertido en H2).
    let fm = match blocks.first() {
        Some(Block::Frontmatter { entries, .. }) => entries,
        other => panic!("Se esperaba Frontmatter al inicio, llegó {other:?}"),
    };
    assert_eq!(fm.len(), 4);
    assert_eq!(
        entry_visible_text(&fm[0]),
        "title: Documento de validación de bloques de código y Obsidian"
    );
    assert!(
        !blocks.iter().any(
            |b| matches!(b, Block::Heading { .. } if b.searchable_text().starts_with("title:"))
        ),
        "el frontmatter no debe convertirse en encabezado H2"
    );

    // 2. Callouts de Obsidian (info, warning, important, tip) + cita normal preservada.
    let mut callouts = Vec::new();
    collect_all_callouts(&blocks, &mut callouts);
    assert_eq!(callouts.len(), 4, "deben reconocerse los 4 callouts");
    assert_eq!(callouts[0].0, &CalloutKind::Info);
    assert_eq!(callouts[1].0, &CalloutKind::Warning);
    assert!(
        callouts[1].1.is_none(),
        "warning sin título extra usa título predeterminado"
    );
    assert_eq!(callouts[1].0.default_title(), "Advertencia");
    assert_eq!(callouts[2].0, &CalloutKind::Important);
    assert_eq!(callouts[3].0, &CalloutKind::Tip);

    assert!(
        blocks.iter().any(|b| matches!(b, Block::Quote { .. })),
        "la cita normal debe permanecer como Block::Quote"
    );

    // 3. Bloques de código multilínea, sangría de cercas, cerca indentada, tabulador y heredoc.
    let mut code_blocks = Vec::new();
    collect_all_code_blocks(&blocks, &mut code_blocks);
    assert!(
        code_blocks.len() >= 8,
        "se esperaban >=8 bloques de código, hay {}",
        code_blocks.len()
    );
    assert!(
        code_blocks
            .iter()
            .any(|(l, lines)| *l == "bash" && lines.iter().any(|s| s.is_empty())),
        "el bloque bash debe conservar sus líneas en blanco internas"
    );
    assert!(
        code_blocks
            .iter()
            .any(|(l, lines)| l.is_empty() && lines.contains(&"\tcc main.c".to_string())),
        "el código indentado con tabulador debe conservarse literal"
    );
    assert!(
        code_blocks
            .iter()
            .any(|(l, lines)| *l == "rust"
                && lines.first().map(String::as_str) == Some("fn main() {")),
        "la cerca con 2 espacios debe descontar su sangría interior"
    );
    assert!(
        code_blocks
            .iter()
            .any(|(l, lines)| l.is_empty() && lines.first().map(String::as_str) == Some("```rust")),
        "la cerca con 4 espacios debe tratarse como código indentado literal"
    );

    // 4. `display_text` nunca sustituye `\n` por `◻` en ningún bloque de código.
    let mut fake_missing = std::collections::HashSet::new();
    fake_missing.insert('\n');
    fonts::set_missing_chars(fake_missing);
    for (_, lines) in &code_blocks {
        let joined = lines.join("\n");
        assert_eq!(fonts::display_text(&joined).as_ref(), joined);
        assert!(!fonts::display_text(&joined).contains(fonts::REPLACEMENT_CHAR));
    }
    fonts::set_missing_chars(std::collections::HashSet::new());
}

#[test]
fn combined_temp_fixture_if_present_parses_cleanly() {
    let temp_fixture = Path::new("/tmp/opencode/code_blocks_fixture.md");
    if !temp_fixture.exists() {
        return;
    }
    let content = std::fs::read_to_string(temp_fixture).expect("leer fixture temporal");
    let blocks = parse_markdown(&content);
    assert!(matches!(blocks.first(), Some(Block::Frontmatter { .. })));
    let mut callouts = Vec::new();
    collect_all_callouts(&blocks, &mut callouts);
    assert_eq!(callouts.len(), 4);
    let mut code_blocks = Vec::new();
    collect_all_code_blocks(&blocks, &mut code_blocks);
    assert!(code_blocks.len() >= 8);
}

#[test]
fn user_example_file_if_present_parses_readonly_with_expected_counts() {
    // SC-001 / SC-004 / SC-005 / Principio V: solo lectura estricta; si el fichero
    // de ejemplo del negocio existe en este equipo, verifica el resultado real.
    let user_file = Path::new(
        "/run/user/1000/74f73a8a2ae04fa695dd68abfba24671/storage/emulated/0/Documents/Obsidian/Privado/Desarrollo/OpenCode/Reglas_y_Prompts/Montar specs privadas en cualquier proyecto.md",
    );
    if !user_file.exists() {
        return;
    }

    let bytes_before = std::fs::read(user_file).expect("leer fichero de ejemplo");
    let content = decode_file_bytes(&bytes_before);
    let blocks = parse_markdown(&content);

    // 1. Frontmatter YAML (líneas 1–6): 0 encabezados H2 espurios con `title:`.
    let fm = match blocks.first() {
        Some(Block::Frontmatter { entries, .. }) => entries,
        other => {
            panic!("Se esperaba Frontmatter al inicio del fichero del negocio, llegó {other:?}")
        }
    };
    assert!(fm.iter().any(|e| e.key == "title"));
    assert!(fm.iter().any(|e| e.key == "status"));
    assert!(
        !blocks.iter().any(
            |b| matches!(b, Block::Heading { .. } if b.searchable_text().starts_with("title:"))
        ),
        "el frontmatter del fichero del negocio no debe generar un H2 espurio"
    );

    // 2. Los 14 bloques de código (13 multilínea + 1 de 1 línea en callout L156–L158).
    let mut code_blocks = Vec::new();
    collect_all_code_blocks(&blocks, &mut code_blocks);
    assert_eq!(
        code_blocks.len(),
        14,
        "el fichero del negocio tiene 14 bloques de código"
    );
    let multiline_count = code_blocks
        .iter()
        .filter(|(_, lines)| lines.len() > 1)
        .count();
    assert_eq!(
        multiline_count, 13,
        "el fichero del negocio tiene 13 bloques multilínea"
    );

    // 3. Los 10 callouts de Obsidian sin marcadores crudos `[!tipo]` en texto buscable.
    let mut callouts = Vec::new();
    collect_all_callouts(&blocks, &mut callouts);
    assert_eq!(
        callouts.len(),
        10,
        "el fichero del negocio tiene 10 callouts de Obsidian"
    );
    for (kind, title, _) in &callouts {
        assert!(
            matches!(
                kind,
                CalloutKind::Info
                    | CalloutKind::Tip
                    | CalloutKind::Important
                    | CalloutKind::Warning
            ),
            "tipo inesperado en el fichero de ejemplo: {kind:?} (title={title:?})"
        );
    }
    let full_searchable: String = blocks
        .iter()
        .map(Block::searchable_text)
        .collect::<Vec<_>>()
        .join("\n");
    for raw_marker in ["[!info]", "[!tip]", "[!important]", "[!warning]"] {
        assert!(
            !full_searchable.contains(raw_marker),
            "no debe quedar el marcador crudo {raw_marker} en el texto visible/buscable"
        );
    }

    // 4. Principio V: verificación de solo lectura byte a byte.
    let bytes_after = std::fs::read(user_file).expect("releer fichero de ejemplo");
    assert_eq!(
        bytes_before, bytes_after,
        "el fichero del usuario no debe modificarse"
    );
}

#[test]
fn readme_declares_1_0_0_reality() {
    // FR-009 / A-80 Opción A / contracts/conformance-and-release.md §2.4: las
    // afirmaciones comprobables del README coinciden con el sistema.
    let readme = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md"))
        .expect("README.md presente");
    assert!(
        readme.contains("v1.0.0"),
        "la línea de versión apunta a v1.0.0"
    );
    assert!(
        readme.contains("lightmd-x86_64-linux"),
        "declara el binario Linux publicado"
    );
    assert!(
        readme.contains("lightmd-x86_64-windows.exe"),
        "declara el binario Windows publicado"
    );
    assert!(
        readme.contains("compilación manual"),
        "aarch64 como compilación manual"
    );
    assert!(
        readme.contains("Math/LaTeX"),
        "math declarado como limitación"
    );
    assert!(
        readme.contains("Wikilinks de Obsidian"),
        "wikilinks en la tabla de sintaxis"
    );
    assert!(
        readme.contains("diff/patch"),
        "resaltado diff en la tabla de sintaxis"
    );
    assert!(
        readme.contains("commonmark_suite"),
        "arnés de conformidad documentado"
    );
    let changelog = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/CHANGELOG.md"))
        .expect("CHANGELOG.md presente");
    assert!(
        changelog.contains("## [1.0.0]"),
        "entrada 1.0.0 en el CHANGELOG"
    );
    let agents = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/AGENTS.md"))
        .expect("AGENTS.md presente");
    assert!(
        !agents.contains("206 tests"),
        "el recuento obsoleto de AGENTS.md ya no está"
    );
}
