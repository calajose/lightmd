//! Resaltado de sintaxis propio, sin crates externos (Principio IV).
//!
//! Un único lexer genérico parametrizado por [`LangSpec`] cubre los lenguajes
//! documentados en `README.md` y `research.md` R13: Rust, Python, JavaScript/
//! TypeScript, JSON, TOML, YAML, shell, C/C++, SQL, Markdown, HTML y CSS.
//! Los spans son rangos de bytes sobre el código original; nunca transforman el
//! texto (FR-041). Un lenguaje desconocido, un bloque vacío o un bloque que
//! supera los umbrales devuelve `None` y el visor lo dibuja en plano.

/// Categoría de color de un token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    Type,
    Function,
    String,
    Number,
    Comment,
    Operator,
    Punctuation,
}

/// Región clasificada del código, en bytes UTF-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub kind: TokenKind,
}

/// Umbrales del contrato de resaltado (`data-model.md` §4 y §8).
pub const MAX_HIGHLIGHT_LINES: usize = 2_000;
pub const MAX_HIGHLIGHT_BYTES: usize = 200_000;

/// Especificación interna de un lenguaje.
#[derive(Debug, Clone, Copy)]
pub struct LangSpec {
    pub line_comments: &'static [&'static str],
    pub block_comments: Option<(&'static str, &'static str)>,
    pub strings: &'static [char],
    pub keywords: &'static [&'static str],
    pub types: &'static [&'static str],
    pub case_insensitive: bool,
}

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while",
];
const RUST_TYPES: &[&str] = &[
    "bool", "char", "f32", "f64", "i8", "i16", "i32", "i64", "i128", "isize", "str", "u8", "u16",
    "u32", "u64", "u128", "usize", "String", "Vec", "Option", "Result", "Box", "Rc", "Arc",
    "HashMap", "HashSet",
];

const PY_KEYWORDS: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "False", "finally", "for", "from", "global", "if", "import", "in", "is",
    "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True", "try", "while",
    "with", "yield",
];
const PY_TYPES: &[&str] = &[
    "bool", "bytes", "dict", "float", "int", "list", "object", "set", "str", "tuple",
];

const JS_KEYWORDS: &[&str] = &[
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "let",
    "new",
    "null",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "undefined",
    "var",
    "void",
    "while",
    "with",
    "yield",
];
const JS_TYPES: &[&str] = &[
    "Array", "Boolean", "Date", "Error", "Map", "Math", "Number", "Object", "Promise", "RegExp",
    "Set", "String", "Symbol", "JSON",
];

const C_KEYWORDS: &[&str] = &[
    "auto",
    "break",
    "case",
    "const",
    "continue",
    "default",
    "do",
    "else",
    "enum",
    "extern",
    "for",
    "goto",
    "if",
    "inline",
    "register",
    "return",
    "sizeof",
    "static",
    "struct",
    "switch",
    "typedef",
    "union",
    "volatile",
    "while",
    "class",
    "namespace",
    "new",
    "delete",
    "public",
    "private",
    "protected",
    "template",
    "this",
    "throw",
    "try",
    "catch",
    "using",
    "virtual",
];
const C_TYPES: &[&str] = &[
    "bool", "char", "double", "float", "int", "long", "short", "signed", "size_t", "unsigned",
    "void", "wchar_t", "int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t",
    "uint32_t", "uint64_t", "std", "string", "vector",
];

const SHELL_KEYWORDS: &[&str] = &[
    "case", "do", "done", "elif", "else", "esac", "fi", "for", "function", "if", "in", "select",
    "then", "until", "while", "export", "local", "readonly", "return", "shift", "source", "alias",
    "echo", "cd", "exit", "set", "unset",
];

const SQL_KEYWORDS: &[&str] = &[
    "add",
    "all",
    "alter",
    "and",
    "any",
    "as",
    "asc",
    "begin",
    "between",
    "by",
    "case",
    "check",
    "column",
    "commit",
    "constraint",
    "create",
    "database",
    "default",
    "delete",
    "desc",
    "distinct",
    "drop",
    "else",
    "end",
    "exists",
    "from",
    "group",
    "having",
    "in",
    "index",
    "insert",
    "into",
    "is",
    "join",
    "key",
    "left",
    "like",
    "limit",
    "not",
    "null",
    "on",
    "or",
    "order",
    "outer",
    "primary",
    "references",
    "right",
    "rollback",
    "select",
    "set",
    "table",
    "then",
    "union",
    "unique",
    "update",
    "values",
    "view",
    "when",
    "where",
];
const SQL_TYPES: &[&str] = &[
    "bigint",
    "blob",
    "boolean",
    "char",
    "date",
    "decimal",
    "double",
    "float",
    "int",
    "integer",
    "numeric",
    "real",
    "smallint",
    "text",
    "time",
    "timestamp",
    "varchar",
];

const MARKDOWN_KEYWORDS: &[&str] = &["true", "false", "null"];
const HTML_KEYWORDS: &[&str] = &[
    "html", "head", "body", "div", "span", "a", "p", "h1", "h2", "h3", "h4", "h5", "h6", "ul",
    "ol", "li", "table", "tr", "td", "th", "thead", "tbody", "form", "input", "button", "script",
    "style", "link", "meta", "title", "img", "section", "article", "nav", "main", "header",
    "footer",
];
const CSS_KEYWORDS: &[&str] = &[
    "color",
    "background",
    "background-color",
    "display",
    "flex",
    "grid",
    "margin",
    "padding",
    "border",
    "font",
    "font-size",
    "font-family",
    "width",
    "height",
    "position",
    "top",
    "left",
    "right",
    "bottom",
    "important",
    "none",
    "block",
    "inline",
    "absolute",
    "relative",
    "fixed",
];

fn spec_for(language: &str) -> Option<LangSpec> {
    let lang = normalize_language(language)?;
    let spec = match lang.as_str() {
        "rust" => LangSpec {
            line_comments: &["//"],
            block_comments: Some(("/*", "*/")),
            strings: &['"', '\''],
            keywords: RUST_KEYWORDS,
            types: RUST_TYPES,
            case_insensitive: false,
        },
        "python" => LangSpec {
            line_comments: &["#"],
            block_comments: None,
            strings: &['"', '\''],
            keywords: PY_KEYWORDS,
            types: PY_TYPES,
            case_insensitive: false,
        },
        "javascript" => LangSpec {
            line_comments: &["//"],
            block_comments: Some(("/*", "*/")),
            strings: &['"', '\'', '`'],
            keywords: JS_KEYWORDS,
            types: JS_TYPES,
            case_insensitive: false,
        },
        "json" => LangSpec {
            line_comments: &[],
            block_comments: None,
            strings: &['"'],
            keywords: &["true", "false", "null"],
            types: &[],
            case_insensitive: false,
        },
        "toml" => LangSpec {
            line_comments: &["#"],
            block_comments: None,
            strings: &['"', '\''],
            keywords: &["true", "false"],
            types: &[],
            case_insensitive: false,
        },
        "yaml" => LangSpec {
            line_comments: &["#"],
            block_comments: None,
            strings: &['"', '\''],
            keywords: &["true", "false", "null", "yes", "no", "on", "off"],
            types: &[],
            case_insensitive: false,
        },
        "shell" => LangSpec {
            line_comments: &["#"],
            block_comments: None,
            strings: &['"', '\''],
            keywords: SHELL_KEYWORDS,
            types: &[],
            case_insensitive: false,
        },
        "c" => LangSpec {
            line_comments: &["//"],
            block_comments: Some(("/*", "*/")),
            strings: &['"', '\''],
            keywords: C_KEYWORDS,
            types: C_TYPES,
            case_insensitive: false,
        },
        "sql" => LangSpec {
            line_comments: &["--"],
            block_comments: Some(("/*", "*/")),
            strings: &['\'', '"'],
            keywords: SQL_KEYWORDS,
            types: SQL_TYPES,
            case_insensitive: true,
        },
        "markdown" => LangSpec {
            line_comments: &[],
            block_comments: None,
            strings: &['"', '\'', '`'],
            keywords: MARKDOWN_KEYWORDS,
            types: &[],
            case_insensitive: false,
        },
        "html" => LangSpec {
            line_comments: &[],
            block_comments: Some(("<!--", "-->")),
            strings: &['"', '\''],
            keywords: HTML_KEYWORDS,
            types: &[],
            case_insensitive: true,
        },
        "css" => LangSpec {
            line_comments: &[],
            block_comments: Some(("/*", "*/")),
            strings: &['"', '\''],
            keywords: CSS_KEYWORDS,
            types: &[],
            case_insensitive: true,
        },
        _ => return None,
    };
    Some(spec)
}

/// Normaliza la etiqueta de lenguaje a su nombre canónico.
///
/// Acepta alias habituales (`rs`, `py`, `js`, `ts`, `sh`, `yml`, `c++`, `md`,
/// `htm`…). Una etiqueta vacía o desconocida devuelve `None`.
pub fn normalize_language(language: &str) -> Option<String> {
    let first = language.split_whitespace().next()?.trim();
    if first.is_empty() {
        return None;
    }
    let lower = first.to_ascii_lowercase();
    let canonical = match lower.as_str() {
        "rust" | "rs" => "rust",
        "python" | "py" => "python",
        "javascript" | "js" | "jsx" | "typescript" | "ts" | "tsx" => "javascript",
        "json" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "bash" | "sh" | "shell" | "zsh" | "console" => "shell",
        "c" | "h" | "cpp" | "c++" | "cxx" | "hpp" | "cc" => "c",
        "sql" => "sql",
        "markdown" | "md" => "markdown",
        "html" | "htm" | "xml" => "html",
        "css" => "css",
        _ => return None,
    };
    Some(canonical.to_string())
}

/// Calcula los spans de resaltado de un bloque de código.
///
/// Devuelve `None` si el lenguaje no está soportado, el código está vacío o el
/// bloque supera [`MAX_HIGHLIGHT_LINES`] / [`MAX_HIGHLIGHT_BYTES`].
pub fn highlight(language: &str, lines: &[String]) -> Option<Vec<Span>> {
    let spec = spec_for(language)?;
    if lines.is_empty() {
        return None;
    }
    if lines.len() > MAX_HIGHLIGHT_LINES {
        return None;
    }
    let code = lines.join("\n");
    if code.is_empty() || code.len() > MAX_HIGHLIGHT_BYTES {
        return None;
    }
    Some(lex(&code, &spec))
}

fn lex(code: &str, spec: &LangSpec) -> Vec<Span> {
    let bytes = code.as_bytes();
    let mut spans: Vec<Span> = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        let rest = &code[i..];

        // Comentario de línea.
        if spec.line_comments.iter().any(|p| rest.starts_with(*p)) {
            let end = rest.find('\n').map(|off| i + off).unwrap_or(code.len());
            push_span(&mut spans, i, end, TokenKind::Comment);
            i = end;
            continue;
        }

        // Comentario de bloque.
        if let Some((open, close)) = spec.block_comments {
            if rest.starts_with(open) {
                let search_from = i + open.len();
                let end = code[search_from..]
                    .find(close)
                    .map(|off| search_from + off + close.len())
                    .unwrap_or(code.len());
                push_span(&mut spans, i, end, TokenKind::Comment);
                i = end;
                continue;
            }
        }

        // Cadena.
        let ch = rest.chars().next().unwrap();
        if spec.strings.contains(&ch) {
            let end = scan_string(code, i, ch);
            push_span(&mut spans, i, end, TokenKind::String);
            i = end;
            continue;
        }

        // Número.
        if ch.is_ascii_digit()
            || (ch == '.' && rest[1..].chars().next().is_some_and(|c| c.is_ascii_digit()))
        {
            let end = scan_number(code, i);
            push_span(&mut spans, i, end, TokenKind::Number);
            i = end;
            continue;
        }

        // Identificador / palabra clave / tipo / función.
        if ch.is_alphabetic() || ch == '_' {
            let end = scan_ident(code, i);
            let word = &code[i..end];
            let kind = classify_word(word, &code[end..], spec);
            if kind != TokenKind::Plain {
                push_span(&mut spans, i, end, kind);
            }
            i = end;
            continue;
        }

        if ch.is_whitespace() {
            i += ch.len_utf8();
            continue;
        }

        if is_operator(ch) {
            push_span(&mut spans, i, i + ch.len_utf8(), TokenKind::Operator);
        } else {
            push_span(&mut spans, i, i + ch.len_utf8(), TokenKind::Punctuation);
        }
        i += ch.len_utf8();
    }

    spans
}

fn push_span(spans: &mut Vec<Span>, start: usize, end: usize, kind: TokenKind) {
    if end > start {
        spans.push(Span { start, end, kind });
    }
}

fn scan_string(code: &str, start: usize, quote: char) -> usize {
    let mut escaped = false;
    for (off, ch) in code[start + quote.len_utf8()..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == quote {
            return start + quote.len_utf8() + off + ch.len_utf8();
        }
    }
    code.len()
}

fn scan_number(code: &str, start: usize) -> usize {
    let bytes = code.as_bytes();
    let mut i = start;
    if bytes.get(i) == Some(&b'0')
        && matches!(bytes.get(i + 1).copied(), Some(b'x' | b'X' | b'b' | b'o'))
    {
        i += 2;
        while i < bytes.len() && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'_') {
            i += 1;
        }
        return i;
    }
    let mut seen_dot = false;
    let mut seen_exp = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_digit() || b == b'_' {
            i += 1;
        } else if b == b'.' && !seen_dot && !seen_exp {
            seen_dot = true;
            i += 1;
        } else if (b == b'e' || b == b'E') && !seen_exp {
            seen_exp = true;
            i += 1;
            if matches!(bytes.get(i).copied(), Some(b'+' | b'-')) {
                i += 1;
            }
        } else {
            break;
        }
    }
    i
}

fn scan_ident(code: &str, start: usize) -> usize {
    let mut end = start;
    for (off, ch) in code[start..].char_indices() {
        if ch.is_alphanumeric() || ch == '_' {
            end = start + off + ch.len_utf8();
        } else {
            break;
        }
    }
    end
}

fn classify_word(word: &str, after: &str, spec: &LangSpec) -> TokenKind {
    let matches = |list: &[&str]| {
        if spec.case_insensitive {
            list.iter().any(|k| k.eq_ignore_ascii_case(word))
        } else {
            list.contains(&word)
        }
    };
    if matches(spec.keywords) {
        return TokenKind::Keyword;
    }
    if matches(spec.types) {
        return TokenKind::Type;
    }
    if after.trim_start().starts_with('(') {
        return TokenKind::Function;
    }
    TokenKind::Plain
}

fn is_operator(ch: char) -> bool {
    matches!(
        ch,
        '+' | '-' | '*' | '/' | '%' | '=' | '<' | '>' | '!' | '&' | '|' | '^' | '~' | '?'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans_of(lang: &str, code: &str) -> Vec<(String, TokenKind)> {
        let lines: Vec<String> = code.lines().map(str::to_string).collect();
        highlight(lang, &lines)
            .expect("lenguaje soportado")
            .into_iter()
            .map(|s| (code[s.start..s.end].to_string(), s.kind))
            .collect()
    }

    #[test]
    fn test_normalize_language_aliases() {
        assert_eq!(normalize_language("rs").as_deref(), Some("rust"));
        assert_eq!(
            normalize_language("TypeScript").as_deref(),
            Some("javascript")
        );
        assert_eq!(normalize_language("yml").as_deref(), Some("yaml"));
        assert_eq!(normalize_language("c++").as_deref(), Some("c"));
        assert_eq!(normalize_language(""), None);
        assert_eq!(normalize_language("brainfuck"), None);
    }

    #[test]
    fn test_unknown_and_empty_are_plain() {
        assert!(highlight("brainfuck", &["fn main() {}".to_string()]).is_none());
        assert!(highlight("rust", &[]).is_none());
        assert!(highlight("rust", &[String::new()]).is_none());
    }

    #[test]
    fn test_rust_categories() {
        let spans = spans_of("rust", "fn main() {\n    let x: u32 = 42; // nota\n}");
        assert!(spans.contains(&("fn".into(), TokenKind::Keyword)));
        assert!(spans.contains(&("main".into(), TokenKind::Function)));
        assert!(spans.contains(&("u32".into(), TokenKind::Type)));
        assert!(spans.contains(&("42".into(), TokenKind::Number)));
        assert!(spans.contains(&("// nota".into(), TokenKind::Comment)));
    }

    #[test]
    fn test_strings_and_comments_do_not_swallow_each_other() {
        let spans = spans_of("python", "s = \"# no comentario\"  # comentario");
        assert!(spans.contains(&("\"# no comentario\"".into(), TokenKind::String)));
        assert!(spans.contains(&("# comentario".into(), TokenKind::Comment)));
    }

    #[test]
    fn test_sql_is_case_insensitive() {
        let spans = spans_of("sql", "SELECT id FROM users WHERE id = 1;");
        assert!(spans.contains(&("SELECT".into(), TokenKind::Keyword)));
        assert!(spans.contains(&("FROM".into(), TokenKind::Keyword)));
    }

    #[test]
    fn test_spans_are_sorted_and_do_not_overlap() {
        let code = "fn a() { let s = \"x\"; /* c */ 1 + 2 }";
        let lines = vec![code.to_string()];
        let spans = highlight("rust", &lines).unwrap();
        for pair in spans.windows(2) {
            assert!(pair[0].end <= pair[1].start);
        }
        assert!(spans.iter().all(|s| s.start < s.end && s.end <= code.len()));
    }

    #[test]
    fn test_size_threshold() {
        let too_many = vec!["x".to_string(); MAX_HIGHLIGHT_LINES + 1];
        assert!(highlight("rust", &too_many).is_none());
        let big_line = vec!["x".repeat(MAX_HIGHLIGHT_BYTES + 1)];
        assert!(highlight("rust", &big_line).is_none());
    }
}
