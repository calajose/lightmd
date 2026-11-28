"""Tests para LightMD Viewer (sin dependencia de Tkinter)."""

from __future__ import annotations

from lightmd import __version__
from lightmd.parser import (
    RE_HR,
    RE_HEADING,
    RE_QUOTE,
    RE_TASK,
    RE_UNORDERED,
    RE_ORDERED,
    RE_TOKEN,
    Block,
    InlineNode,
    parse_inline,
    parse_markdown,
)
from lightmd.viewer import (
    _cap_cell,
    _column_width,
    _fit_cell,
    _is_dark_linux,
    _is_dark_macos,
    _is_dark_windows,
    build_table_visual_lines,
    detect_system_dark_mode,
    format_table_as_text,
    MAX_CELL_CHARS,
    MAX_CELL_LINES,
    MAX_COL_PX,
    MAX_FILE_BYTES,
    MAX_SEARCH_MATCHES,
    MAX_TABLE_ROWS,
    RENDER_CHUNK_BLOCKS,
)


# ── Import / version ─────────────────────────────────────────────

def test_version() -> None:
    assert __version__ == "0.5.0"


def test_table_limits() -> None:
    assert MAX_COL_PX == 480
    assert MAX_TABLE_ROWS == 500


def test_render_limits() -> None:
    assert MAX_CELL_CHARS > 0
    assert MAX_CELL_LINES >= 2
    assert MAX_FILE_BYTES > 0
    assert MAX_SEARCH_MATCHES > 0
    assert 0 < RENDER_CHUNK_BLOCKS <= 1000


# ── Regex de bloque ──────────────────────────────────────────────

def test_hr_regex() -> None:
    assert RE_HR.fullmatch("---")
    assert RE_HR.fullmatch("***")
    assert RE_HR.fullmatch("___")
    assert RE_HR.fullmatch("-----")
    assert RE_HR.fullmatch("- - - -")
    assert not RE_HR.fullmatch("-- ")
    assert not RE_HR.fullmatch("abc")


def test_heading_regex() -> None:
    m = RE_HEADING.match("# Title")
    assert m is not None
    assert m.group(1) == "#"
    assert m.group(2) == "Title"

    m = RE_HEADING.match("## Subtitle")
    assert m is not None
    assert m.group(1) == "##"
    assert m.group(2) == "Subtitle"

    m = RE_HEADING.match("###### Level 6")
    assert m is not None
    assert m.group(1) == "######"
    assert m.group(2) == "Level 6"

    assert RE_HEADING.match("No heading") is None


def test_quote_regex() -> None:
    m = RE_QUOTE.match("> quote")
    assert m is not None
    assert m.group(1) == "quote"

    m = RE_QUOTE.match(">  indented")
    assert m is not None
    assert m.group(1) == " indented"

    assert RE_QUOTE.match("no quote") is None


def test_task_regex() -> None:
    m = RE_TASK.match("- [x] done")
    assert m is not None
    assert m.group(1) == "x"
    assert m.group(2) == "done"

    m = RE_TASK.match("- [ ] pending")
    assert m is not None
    assert m.group(1) == " "
    assert m.group(2) == "pending"

    m = RE_TASK.match("+ [X] uppercase")
    assert m is not None
    assert m.group(1) == "X"
    assert m.group(2) == "uppercase"

    assert RE_TASK.match("- normal item") is None


def test_unordered_regex() -> None:
    m = RE_UNORDERED.match("- item")
    assert m is not None
    assert m.group(1) == ""
    assert m.group(2) == "item"

    m = RE_UNORDERED.match("  * subitem")
    assert m is not None
    assert m.group(1) == "  "
    assert m.group(2) == "subitem"

    m = RE_UNORDERED.match("    + third")
    assert m is not None
    assert m.group(1) == "    "
    assert m.group(2) == "third"


def test_ordered_regex() -> None:
    m = RE_ORDERED.match("1. first")
    assert m is not None
    assert m.group(1) == ""
    assert m.group(2) == "1"
    assert m.group(3) == "first"

    m = RE_ORDERED.match("  2. second")
    assert m is not None
    assert m.group(1) == "  "
    assert m.group(2) == "2"
    assert m.group(3) == "second"


def test_token_regex() -> None:
    text = "before **bold** after"
    match = RE_TOKEN.search(text)
    assert match is not None
    assert match.group(0) == "**bold**"

    text = "text *italic* end"
    match = RE_TOKEN.search(text)
    assert match is not None
    assert match.group(0) == "*italic*"

    text = "text `code` here"
    match = RE_TOKEN.search(text)
    assert match is not None
    assert match.group(0) == "`code`"

    text = "click [link](url) now"
    match = RE_TOKEN.search(text)
    assert match is not None
    assert match.group(0) == "[link](url)"

    text = "__bold__ and _italic_"
    match = RE_TOKEN.search(text)
    assert match is not None
    assert match.group(0) == "__bold__"


# ── parse_inline ─────────────────────────────────────────────────

def test_parse_inline_text_only() -> None:
    assert parse_inline("hello world") == [InlineNode("text", "hello world")]


def test_parse_inline_bold() -> None:
    assert parse_inline("**bold**") == [InlineNode("bold", "bold")]


def test_parse_inline_italic() -> None:
    assert parse_inline("*italic*") == [InlineNode("italic", "italic")]


def test_parse_inline_code() -> None:
    assert parse_inline("`code`") == [InlineNode("code", "code")]


def test_parse_inline_link() -> None:
    assert parse_inline("[label](url)") == [InlineNode("link", "label", target="url")]


def test_parse_inline_mixed() -> None:
    result = parse_inline("before **bold** after")
    assert result == [
        InlineNode("text", "before "),
        InlineNode("bold", "bold"),
        InlineNode("text", " after"),
    ]


def test_parse_inline_underscores() -> None:
    result = parse_inline("__bold__ and _italic_")
    assert result == [
        InlineNode("bold", "bold"),
        InlineNode("text", " and "),
        InlineNode("italic", "italic"),
    ]


def test_parse_inline_multiple_tokens() -> None:
    result = parse_inline("*a* and **b** and `c`")
    assert result == [
        InlineNode("italic", "a"),
        InlineNode("text", " and "),
        InlineNode("bold", "b"),
        InlineNode("text", " and "),
        InlineNode("code", "c"),
    ]


def test_parse_inline_strikethrough() -> None:
    assert parse_inline("~~tachado~~") == [InlineNode("strikethrough", "tachado")]


def test_parse_inline_image() -> None:
    assert parse_inline("![alt](url.png)") == [InlineNode("image", "alt", target="url.png")]


def test_parse_inline_mixed_with_new() -> None:
    result = parse_inline("text **bold** ~~tachado~~")
    assert result == [
        InlineNode("text", "text "),
        InlineNode("bold", "bold"),
        InlineNode("text", " "),
        InlineNode("strikethrough", "tachado"),
    ]


def test_parse_inline_empty() -> None:
    assert parse_inline("") == []


# ── parse_markdown ───────────────────────────────────────────────

def test_parse_empty() -> None:
    assert parse_markdown("") == []


def test_parse_heading() -> None:
    blocks = parse_markdown("# Title")
    assert len(blocks) == 1
    assert blocks[0] == Block(kind="heading", level=1, inline=[InlineNode("text", "Title")])


def test_parse_heading_levels() -> None:
    blocks = parse_markdown("## Sub\n### Subsub")
    assert len(blocks) == 2
    assert blocks[0].kind == "heading" and blocks[0].level == 2
    assert blocks[1].kind == "heading" and blocks[1].level == 3


def test_parse_hr() -> None:
    blocks = parse_markdown("---")
    assert len(blocks) == 1
    assert blocks[0].kind == "hr"


def test_parse_hr_asterisks() -> None:
    blocks = parse_markdown("***")
    assert len(blocks) == 1
    assert blocks[0].kind == "hr"


def test_parse_quote() -> None:
    blocks = parse_markdown("> cita")
    assert len(blocks) == 1
    assert blocks[0] == Block(kind="quote", inline=[InlineNode("text", "cita")])


def test_parse_quote_multiline() -> None:
    blocks = parse_markdown("> first\n> second")
    assert len(blocks) == 2
    assert all(b.kind == "quote" for b in blocks)


def test_parse_task_checked() -> None:
    blocks = parse_markdown("- [x] done")
    assert len(blocks) == 1
    assert blocks[0].kind == "task"
    assert blocks[0].checked is True


def test_parse_task_unchecked() -> None:
    blocks = parse_markdown("- [ ] pendiente")
    assert len(blocks) == 1
    assert blocks[0].kind == "task"
    assert blocks[0].checked is False


def test_parse_unordered() -> None:
    blocks = parse_markdown("- item")
    assert len(blocks) == 1
    assert blocks[0].kind == "unordered"
    assert blocks[0].level == 0


def test_parse_unordered_nested() -> None:
    blocks = parse_markdown("  * sub")
    assert len(blocks) == 1
    assert blocks[0].kind == "unordered"
    assert blocks[0].level == 1


def test_parse_ordered() -> None:
    blocks = parse_markdown("1. first")
    assert len(blocks) == 1
    assert blocks[0].kind == "ordered"
    assert blocks[0].level == 0
    assert blocks[0].ordered_index == "1"


def test_parse_paragraph() -> None:
    blocks = parse_markdown("línea normal")
    assert len(blocks) == 1
    assert blocks[0].kind == "paragraph"
    assert blocks[0].inline == [InlineNode("text", "línea normal")]


def test_parse_blank() -> None:
    blocks = parse_markdown("\n")
    assert len(blocks) == 1
    assert blocks[0].kind == "blank"


def test_parse_code_block_with_lang() -> None:
    blocks = parse_markdown("```python\nprint(1)\n```")
    assert len(blocks) == 3
    assert blocks[0] == Block(kind="code_open", code_language="python")
    assert blocks[1] == Block(kind="code_line", text="print(1)")
    assert blocks[2] == Block(kind="code_close")


def test_parse_code_block_no_lang() -> None:
    blocks = parse_markdown("```\nplain\n```")
    assert len(blocks) == 3
    assert blocks[0].kind == "code_open"
    assert blocks[0].code_language == ""
    assert blocks[1].kind == "code_line"
    assert blocks[1].text == "plain"
    assert blocks[2].kind == "code_close"


def test_parse_code_with_blank_lines() -> None:
    md = "```\na\n\nb\n```"
    blocks = parse_markdown(md)
    assert len(blocks) == 5
    assert blocks[0] == Block(kind="code_open", code_language="")
    assert blocks[1] == Block(kind="code_line", text="a")
    assert blocks[2] == Block(kind="code_line", text="")
    assert blocks[3] == Block(kind="code_line", text="b")
    assert blocks[4] == Block(kind="code_close")


def test_parse_mixed_document() -> None:
    md = "# Título\n\nTexto normal\n\n- [ ] tarea\n"
    blocks = parse_markdown(md)
    assert len(blocks) == 5
    assert blocks[0].kind == "heading"
    assert blocks[1].kind == "blank"
    assert blocks[2].kind == "paragraph"
    assert blocks[3].kind == "blank"
    assert blocks[4].kind == "task"
    assert blocks[4].checked is False


def test_parse_table() -> None:
    md = "| A | B |\n|---|---|\n| 1 | 2 |"
    blocks = parse_markdown(md)
    assert len(blocks) == 1
    assert blocks[0].kind == "table"
    assert blocks[0].table_data == [["A", "B"], ["1", "2"]]


def test_parse_table_without_separator() -> None:
    md = "| Col1 | Col2 |\n| val1 | val2 |\n| val3 | val4 |"
    blocks = parse_markdown(md)
    assert len(blocks) == 1
    assert blocks[0].kind == "table"
    assert blocks[0].table_data == [["Col1", "Col2"], ["val1", "val2"], ["val3", "val4"]]


def test_parse_table_single_row() -> None:
    md = "| Header |\n| data |"
    blocks = parse_markdown(md)
    assert len(blocks) == 1
    assert blocks[0].kind == "table"
    assert blocks[0].table_data == [["Header"], ["data"]]


def test_parse_table_pipe_in_list_is_not_table() -> None:
    md = "- item | other"
    blocks = parse_markdown(md)
    assert blocks[0].kind != "table"


def test_parse_table_empty_cells_normalized() -> None:
    """Regression: rows with fewer columns than header must be padded."""
    md = "| Option | Flag | Default |\n|---|---|---|\n| `--foo` | | `1.0` |"
    blocks = parse_markdown(md)
    assert len(blocks) == 1
    assert blocks[0].kind == "table"
    assert blocks[0].table_data[0] == ["Option", "Flag", "Default"]
    assert blocks[0].table_data[1] == ["`--foo`", "", "`1.0`"]


def test_parse_table_mixed_column_counts() -> None:
    """Regression: rows with different column counts must be normalized."""
    md = "| A | B | C |\n|---|---|---|\n| 1 | 2 |\n| 4 | 5 | 6 |"
    blocks = parse_markdown(md)
    assert len(blocks) == 1
    assert blocks[0].kind == "table"
    assert len(blocks[0].table_data[0]) == 3
    assert len(blocks[0].table_data[1]) == 3
    assert blocks[0].table_data[1] == ["1", "2", ""]
    assert blocks[0].table_data[2] == ["4", "5", "6"]





# ── _cap_cell ─────────────────────────────────────────────────────

def test_cap_cell_short() -> None:
    assert _cap_cell("hola") == "hola"


def test_cap_cell_exact() -> None:
    assert _cap_cell("a" * 40) == "a" * 40


def test_cap_cell_truncated() -> None:
    result = _cap_cell("a" * 50)
    assert len(result) == 40
    assert result.endswith("…")


def test_cap_cell_strips_whitespace() -> None:
    assert _cap_cell("  hola  ") == "hola"


def test_cap_cell_truncated_no_trailing_space() -> None:
    result = _cap_cell("hello world" + "x" * 40)
    assert result.endswith("…")
    assert "  " not in result


# ── _column_width ─────────────────────────────────────────────────

def test_column_width_short() -> None:
    assert _column_width(10, 10) == 100


def test_column_width_hits_max() -> None:
    assert _column_width(100, 10) == MAX_COL_PX


def test_column_width_respects_minimum() -> None:
    assert _column_width(1, 10) == 50


def test_column_width_custom_max() -> None:
    result = _column_width(100, 10, max_px=10_000)
    assert result == 1000
    assert result != MAX_COL_PX


# ── _fit_cell ─────────────────────────────────────────────────────

def test_fit_cell_pads_short_cell() -> None:
    assert _fit_cell("ab", 4) == "ab  "


def test_fit_cell_truncates_long_cell() -> None:
    result = _fit_cell("a" * 20, 6)
    assert len(result) == 6
    assert result.endswith("…")


# ── format_table_as_text / build_table_visual_lines ──────────────

def test_format_table_as_text_empty() -> None:
    assert format_table_as_text([]) == []


def test_format_table_as_text_alignment() -> None:
    lines = format_table_as_text([["A", "B"], ["1", "22"]])
    assert lines == [
        "┌───┬────┐",
        "│ A │ B  │",
        "╞═══╪════╡",
        "│ 1 │ 22 │",
        "└───┴────┘",
    ]
    assert len({len(line) for line in lines}) == 1


def test_format_table_as_text_single_row() -> None:
    assert format_table_as_text([["only"]]) == [
        "┌──────┐",
        "│ only │",
        "╞══════╡",
        "└──────┘",
    ]


def test_format_table_as_text_pads_missing_cells() -> None:
    lines = format_table_as_text([["A", "B", "C"], ["1"]])
    assert lines[3].count("│") == 4
    assert lines[3].startswith("│ 1 ")
    assert len({len(line) for line in lines}) == 1


def test_format_table_as_text_wraps_long_cells() -> None:
    long_cell = "palabra " * 20
    lines = format_table_as_text([["Cabecera"], [long_cell]], max_cell_chars=24)
    # Top border + header + header_sep + >=2 wrapped data lines + bottom border
    assert len(lines) >= 6
    assert len({len(line) for line in lines}) == 1


def test_format_table_as_text_inline_markdown_measured_by_visible_text() -> None:
    vlines = build_table_visual_lines(
        [["Opción", "Valor"], ["`**--foo**`", "[enlace](https://example.com)"]]
    )
    assert len({len(v.text) for v in vlines}) == 1
    data_row = vlines[3]
    assert data_row.bg_tag == "table_row_even"
    assert data_row.cells[1].text == "enlace"
    assert data_row.cells[1].nodes[0].kind == "link"
    assert data_row.cells[1].nodes[0].target == "https://example.com"


def test_format_table_as_text_zebra_striping_tags() -> None:
    vlines = build_table_visual_lines([["H"], ["r0"], ["r1"], ["r2"]])
    data_tags = [v.bg_tag for v in vlines if v.kind.startswith("table_row_")]
    assert data_tags == ["table_row_even", "table_row_odd", "table_row_even"]


def test_format_table_as_text_limits_rows() -> None:
    rows = [["Cabecera"]] + [["v%d" % index] for index in range(MAX_TABLE_ROWS + 5)]
    lines = format_table_as_text(rows)
    assert any("5 filas más" in line for line in lines)
    assert len({len(line) for line in lines}) == 1


def test_format_table_as_text_is_plain_text() -> None:
    lines = format_table_as_text([["A"], ["1"]])
    assert all(isinstance(line, str) for line in lines)


# ── CLI parser ────────────────────────────────────────────────────

def test_cli_version() -> None:
    from lightmd.cli import main

    assert main(["--version"]) == 0


def test_cli_diagnose(capsys) -> None:
    from lightmd.cli import main

    assert main(["--diagnose"]) == 0
    assert "Kernel" in capsys.readouterr().out


# ── Diagnóstico ───────────────────────────────────────────────────

def test_state_dir_respects_xdg(monkeypatch, tmp_path) -> None:
    from lightmd import diagnostics

    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    assert diagnostics.state_dir() == tmp_path / "lightmd"
    assert diagnostics.log_file() == tmp_path / "lightmd" / "lightmd.log"


def test_append_entry_writes_log(monkeypatch, tmp_path) -> None:
    from lightmd import diagnostics

    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    assert diagnostics.append_entry("hola") is True
    assert "hola" in diagnostics.log_file().read_text(encoding="utf-8")


def test_system_report_contains_environment(monkeypatch, tmp_path) -> None:
    from lightmd import diagnostics

    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    report = diagnostics.system_report("0.4.0")
    assert "lightmd 0.4.0" in report
    assert "Kernel" in report
    assert str(tmp_path / "lightmd") in report


# ── Theme detection ───────────────────────────────────────────────

def test_detect_system_dark_mode_type() -> None:
    result = detect_system_dark_mode()
    assert isinstance(result, bool)


def test_is_dark_linux_env_var(monkeypatch) -> None:
    monkeypatch.setenv("GTK_THEME", "Adwaita-dark")
    assert _is_dark_linux() is True

    monkeypatch.setenv("GTK_THEME", "Adwaita")
    # If no gsettings or kdeglobals match, returns False
    monkeypatch.setattr("subprocess.run", lambda *args, **kwargs: Exception("mock fail"))
    assert _is_dark_linux() is False


def test_is_dark_linux_gsettings(monkeypatch) -> None:
    monkeypatch.delenv("GTK_THEME", raising=False)

    class MockCompletedProcess:
        returncode = 0
        stdout = "'prefer-dark'\n"

    monkeypatch.setattr("subprocess.run", lambda *args, **kwargs: MockCompletedProcess())
    assert _is_dark_linux() is True


def test_is_dark_windows(monkeypatch) -> None:
    import sys
    import types

    mock_winreg = types.ModuleType("winreg")
    mock_winreg.HKEY_CURRENT_USER = 1
    mock_winreg.OpenKey = lambda *args: 100
    mock_winreg.QueryValueEx = lambda key, val: (0, 1)  # 0 means dark mode
    mock_winreg.CloseKey = lambda key: None

    monkeypatch.setitem(sys.modules, "winreg", mock_winreg)
    assert _is_dark_windows() is True

    mock_winreg.QueryValueEx = lambda key, val: (1, 1)  # 1 means light mode
    assert _is_dark_windows() is False


def test_is_dark_macos(monkeypatch) -> None:
    class MockCompletedProcess:
        returncode = 0
        stdout = "Dark\n"

    monkeypatch.setattr("subprocess.run", lambda *args, **kwargs: MockCompletedProcess())
    assert _is_dark_macos() is True

    class MockLightProcess:
        returncode = 1
        stdout = ""

    monkeypatch.setattr("subprocess.run", lambda *args, **kwargs: MockLightProcess())
    assert _is_dark_macos() is False

