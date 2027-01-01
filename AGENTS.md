# AGENTS.md — LightMD Viewer

Instrucciones permanentes para sesiones de OpenCode y colaboradores en `lightmd`.

## ⚠️ Reglas críticas

1. **Nunca hacer commit ni push sin solicitud explícita del usuario.**
2. **No modificar archivos ajenos a la tarea** recibida.
3. **Ejecutar `cargo test` tras cualquier cambio relevante** y verificar que compile sin warnings y todos los tests sigan en verde.

## Cierre de feature («cerrar la feature»)

- Cuando te pida **«cerrar la feature»**, ejecuta estos pasos **en orden** y detente si alguno falla:
  1. Verificar *working tree* limpio y commitear los pendientes.
  2. Correr los tests (**parar si fallan**).
  3. `git checkout main`.
  4. `git merge --no-ff <rama-de-feature>` con mensaje `Merge feature NNN: <nombre>`.
  5. Borrar la rama local de la feature (y la remota con `git push origin --delete <rama>` si existe).
  6. Mostrar `git log --oneline --graph -10`.
- Esta orden del usuario cuenta como la solicitud explícita que exige la regla 1.

## Publicación de una release

- Preparación del cambio (en `main` o en la rama de feature):
  1. Subir la versión en `Cargo.toml` y `Cargo.lock` (un `cargo build` resincroniza el lock).
  2. Entrada nueva en `CHANGELOG.md` bajo `## [X.Y.Z] - YYYY-MM-DD` (formato Keep a Changelog).
  3. Actualizar la línea de versión actual del `README.md` y dejar `cargo test` en verde.
- Publicación (requiere solicitud explícita, como el cierre de feature):
  1. `git push origin main`.
  2. `git tag -a vX.Y.Z -m "LightMD X.Y.Z — <resumen>"` y `git push origin vX.Y.Z`.
  3. El tag dispara `.github/workflows/release.yml`: `cargo test --locked` + `cargo build --release --locked` en Ubuntu y Windows, y publica la release con los assets `lightmd-x86_64-linux` y `lightmd-x86_64-windows.exe` (`generate_release_notes: true`).
  4. Verificar con `gh run list` y `gh release view vX.Y.Z` (ambos jobs deben quedar en `success`).

## Constitución vigente (Fase actual: mantenimiento de un sistema en producción)

`.specify/memory/constitution.md` (v2.0.0, ratificada el 2026-11-28, enmendada el 2026-11-29) gobierna la fase actual y prevalece sobre cualquier otra práctica:

- **I. El comportamiento observable puede evolucionar:** el comportamiento (flags de CLI, parser Markdown, renderizado gráfico `egui`/`eframe`, temas, búsqueda, zoom, atajos, límites de seguridad, diagnóstico y logs) ya no es sagrado por defecto; se permiten nuevas funcionalidades y cambios, siempre que nazcan en una spec escrita (`/speckit.specify`) y `cargo test` quede en verde. La línea base documentada en las specs `000`–`005` sigue siendo la referencia de regresión.
- **II. Evidencia obligatoria (INNEGOCIABLE):** toda afirmación sobre el sistema debe respaldarse con fichero y líneas (`src/foo.rs::L10-L25`), dato real de entorno/persistencia o testimonio del negocio (nombre y fecha `YYYY-MM-DD`). Las inferencias no verificadas se etiquetan como `SUPOSICIÓN:` y se convierten en preguntas abiertas.
- **III. Los hallazgos se registran antes de corregirse:** bugs, riesgos y rarezas se anotan primero en el registro de anomalías (*append-only*) con su clasificación; corregir está permitido en esta fase, pero toda corrección debe tener su entrada y añadir al cerrarla la fecha y la evidencia del cambio, sin reescribir lo ya registrado.
- **IV. Dependencias nuevas justificadas y aprobadas:** añadir un crate exige justificación en la spec correspondiente (por qué no basta `std`) y aprobación explícita y por escrito del negocio, con preferencia por la biblioteca estándar; `Cargo.toml`/`Cargo.lock` se actualizan en el mismo cambio y `cargo test` sigue en verde. Los refactors están permitidos si preservan el comportamiento verificado por la suite.
- **V. Ningún cambio retroactivo sobre datos persistentes (INNEGOCIABLE):** si existen datos persistidos (base de datos, ficheros de estado, preferencias), nunca se modifican, transforman ni borran, pase lo que pase con la lógica; ante un conflicto prevalecen los datos y la lógica se adapta a ellos.

## Régimen de especificaciones privadas

- Las especificaciones (`specs/`) y la constitución (`.specify/memory/constitution.md`) viven en un repositorio privado independiente, **nunca** en este repositorio público.
- El repositorio privado está clonado en `specs-privado/`; en la raíz, `specs` y `.specify` son symlinks locales hacia `specs-privado/specs` y `specs-privado/.specify`, y los comandos `/speckit.*` viven en `specs-privado/.opencode/commands/`, enlazados **fichero a fichero** en `.opencode/commands/` (OpenCode no descubre comandos tras symlinks de directorio; verificado el 2026-12-15). Las cuatro rutas están en `.gitignore` y en `exclude` de `Cargo.toml`.
- Para versionar o sincronizar especificaciones: operar con Git dentro de `specs-privado/`.
- **Restricción dura:** nunca escribir el nombre ni la URL del repositorio privado en ficheros públicos (`AGENTS.md`, `README.md`, `.gitignore`, etc.) ni en mensajes de commit, y nunca añadir `specs-privado/` como submódulo (`.gitmodules` no debe existir).
- **Quirk de Spec Kit CLI (`specify >= 1.4.5`):** comandos como `specify extension add` rechazan que `.specify` sea un symlink (`SymlinkDeniedError`). Si se necesita ejecutar el CLI de `specify`, mover temporalmente `specs-privado/.specify` a `./.specify`, ejecutar el comando y restaurar el directorio dentro de `specs-privado/.specify` junto con su symlink.

## Verificación y comandos

```bash
cargo test                                         # Suite completa (252 tests: 249 en verde, 3 ignorados; headless)
cargo test --lib parser::tests::test_hr_detection  # Ejecutar un único test de librería
cargo test --bin lightmd tests::test_cli_version_flag # Ejecutar un único test del binario
cargo run -- --diagnose                            # Informe de entorno (OS, sesión, DISPLAY/WAYLAND, ruta de log)
cargo run -- --debug README.md                     # Arrancar GUI registrando métricas en lightmd.log
RUSTFLAGS="-C target-cpu=native" cargo build --release # Build nativo optimizado (usado por scripts/install_linux.sh)
```

- **Tests 100 % headless:** ninguna prueba abre ventana de `eframe`/Wayland/X11. La suite completa son 252 tests (249 en verde y 3 ignorados: `perf_1mb` y dos sondas de diagnóstico del arnés marcadas `#[ignore]`) entre unitarios (`parser.rs`, `fonts.rs`, `links.rs`, `registration.rs`, `encoding.rs`, `theme.rs`, `highlight.rs`, `main.rs`, `inline.rs`, `watch.rs`, `block.rs`, `diagnostics.rs`, la lógica de `viewer/*`) y de integración en `tests/` (`conformance.rs`, `resilience.rs`, `unicode_coverage.rs`, `unicode_encodings.rs`, `code_and_obsidian_rendering.rs` y el arnés de conformidad `commonmark_suite.rs` contra la suite oficial CommonMark 0.31.2, ≥ 90 % sobre evaluados).
- **CI (`.github/workflows/`):** `ci.yml` se dispara en cada `push` y `pull_request`: `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings` y `cargo test --locked` en `ubuntu-latest` y `windows-latest`, más un job de MSRV con la toolchain declarada en `Cargo.toml` (`rust-version`). `release.yml` se dispara en tags `v*` o `workflow_dispatch`; ejecuta `cargo test --locked` en ambos sistemas y `cargo build --release --locked`.

## Arquitectura y particularidades del código

Visor Markdown nativo de 64 bits en Rust (`egui`/`eframe` 0.31 con `glow`, `wayland` y `x11`). La versión clásica de 32 bits en Python + Tkinter vive únicamente en el tag `v0.5.0`.

- `src/lib.rs`: expone `block`, `diagnostics`, `encoding`, `fonts`, `highlight`, `inline`, `links`, `parser`, `registration`, `theme`, `viewer` y `VERSION`.
- `src/main.rs`: parseo manual de argumentos (`parse_cli_args`) sin `clap`.
  - **Flags heredados silenciosos:** `--safe-render` y `--grid-tables` (de v0.4/v0.5) se aceptan y se ignoran (`no-op`) para no romper lanzadores antiguos; cualquier otro flag desconocido devuelve `ExitCode::from(2)`.
  - Sólo toma el **primer** argumento posicional como ruta de archivo; los siguientes se ignoran **avisando en `stderr`** (A-18), sin alterar el código de salida.
- `src/parser.rs`: parser Markdown propio, línea a línea, sin crates de Markdown externos y sin dependencias de GUI. El AST incluye `InlineNode::WikiLink` (wikilinks de Obsidian `[[Nota]]`/`[[Nota|alias]]`, resueltos al clic contra el directorio del documento) e `InlineNode::Comment` (comentarios `%%...%%` que no se dibujan ni se indexan); el énfasis usa la pila de delimitadores de CommonMark con la regla del 3 (`src/inline.rs`), y la conformidad se mide con `tests/commonmark_suite.rs` (suite oficial 0.31.2 vendorizada con licencia CC-BY-SA 4.0).
  - **No normaliza tabuladores**: el `\t` se conserva literal en los bloques de código y cuenta como **1 nivel** (2 columnas) en listas y tareas (A-11) y como **4 columnas** en bloques de código indentados (FR-021 de la spec `008`).
  - Soporta formato inline anidado hasta tres niveles (p. ej. negrita dentro de cursiva, `***x***`), con las reglas de palabra de CommonMark (README, desde 0.8.0). Las líneas `>` consecutivas **sí** se agrupan en un único `Block::Quote` (con `InlineNode::Text("\n")` entre líneas) y `>>` se anida (A-27); las citas `> [!tipo]` de Obsidian se reconocen como `Block::Callout` (`src/callout.rs`) y el frontmatter YAML inicial (`---`…`---`) como `Block::Frontmatter` (`src/frontmatter.rs`).
  - `_`/`__` sólo abren énfasis en frontera no alfanumérica: `mi_variable_larga` es texto literal (A-12). El cierre de fence exige la misma marca, longitud ≥ apertura y sin texto adicional (A-12); las cercas abiertas exigen sangría ≤ 3 columnas y su etiqueta guarda el primer token del *info string* (A-71).
  - `Block::searchable_text()` define el texto plano exacto sobre el que busca `Ctrl+F`: **sin** el nombre del lenguaje del fence, sólo las filas visibles de tabla (`take(MAX_TABLE_ROWS)`), incluyendo frontmatter y el título visible de los *callouts* y uniendo celdas con `"\n"` (A-08, spec `012`).
- `src/viewer/`: estado y renderizado en un único surface de `eframe` (0 sub-ventanas X11); particionado en `mod` (tipos compartidos y API pública), `app` (bucle de fotograma, menú, toolbar, registro y sondeo de cargas/vigilia), `shortcuts` (teclado y `nav_target`), `modals`, `document` (carga, reload, enlaces y maquetación del documento), `table`, `code` (bloques de código multilínea con *soft wrap*, cabecera limpia y caché de resaltado por `(doc_generation, block_idx)`), `callouts` (tarjetas de frontmatter YAML y *callouts* de Obsidian), `inline_render` (elementos inline y `render_block`) y `search` (spec 011 / US5 y spec 012; cada fichero ≤ 900 líneas, SC-006).
  - **Límites hardcodeados:** `MAX_FILE_BYTES = 8_000_000` (archivos > 8 MB piden confirmación modal antes de leerse), `MAX_TABLE_ROWS = 500` (filas adicionales se truncan mostrando `… y N filas más`), `MAX_SEARCH_MATCHES = 2000`, `MIN_COL_PX = 68.0`, `MAX_COL_PX = 420.0`, zoom `[0.7, 2.0]`.
  - **Codificación:** `src/encoding.rs` — `decode_file_bytes` detecta BOM UTF-16LE/BE → UTF-8 válido → heurística Latin-1 / `from_utf8_lossy`, en lugar del fallback Latin-1 ciego (A-04); reexportado desde `viewer` por compatibilidad.
  - **Enlaces (`src/links.rs`):** toda apertura pasa por `classify_link(target, base_dir) -> LinkAction` (spec 011 / US1): `http`/`https`/`mailto` abren sin confirmación; ejecutables y scripts (lista fija común + bit `+x` en Unix) piden confirmación con ruta canónica y «Cancelar» por defecto; los demás esquemas quedan bloqueados con aviso en la barra de estado; rutas y anclas percent-encoded se decodifican con `std` (A-56/A-57/A-58).
  - **Imágenes Markdown (`![alt](target)`):** no se renderizan como texturas inline en el documento; se muestran como enlaces clicables `🖼 [alt]` (o `[img]` con `alt` vacío`) que se abren tras la clasificación anterior y **sí participan** en el resaltado de búsqueda (A-05, A-07).
  - **Enlaces relativos:** si terminan en `.md`, `.markdown`, `.mdown`, `.mkd` o `.txt` y existen respecto al directorio del archivo actual, se abren dentro del propio visor; el resto se delega al sistema vía `open::that`, siempre tras `classify_link`. Un fragmento `#ancla` resuelve contra los slugs GFM de los encabezados y desplaza el scroll; sin coincidencia no hay modal (A-03).
- `src/theme.rs`: autodetección de modo oscuro sin crates externos (`reg query` en Windows, `defaults read` en macOS, y en Linux `GTK_THEME` → `gsettings` GNOME → `~/.config/kdeglobals` KDE).
- `src/diagnostics.rs`: log *best-effort* en `$XDG_STATE_HOME/lightmd/lightmd.log` (o `~/.local/state/lightmd/lightmd.log`); se trunca automáticamente a vacío cuando supera `MAX_LOG_BYTES = 1_000_000` (1 MB).
