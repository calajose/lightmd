# Changelog
All notable changes to LightMD Viewer will be documented in this file.
The format is based on [Keep a Changelog][keepachangelog],
and this project adheres to [Semantic Versioning][semver].
[keepachangelog]: https://keepachangelog.com/
[semver]: https://semver.org/
## [Unreleased]

## [1.0.0] - 2027-01-01

Primera versión estable de LightMD Viewer (spec `013-gfm-conformance-and-wikilinks`):
conformidad **CommonMark/GFM medida y verificada** contra la suite oficial, **wikilinks
de Obsidian navegables** y limpieza de la sintaxis pendiente. Cierra las anomalías
**A-73…A-81** (registradas antes de tocar el código) sin dependencias externas nuevas.
A partir de esta versión se establece el compromiso SemVer de la 1.0.

### Added

- **Wikilinks de Obsidian navegables (US3, cierra A-75)**: `[[Nota]]`,
  `[[Nota|alias]]`, `[[Nota#sección]]` y `[[#ancla]]` se dibujan como enlaces
  clicables que abren la nota dentro del visor, resueltos contra el directorio del
  documento con `.md` implícito y por el mismo flujo seguro de enlaces
  (`classify_link`). El alias se dibuja e indexa en `Ctrl+F`; una nota inexistente
  avisa en la barra de estado sin modal. Decisión del negocio (Q1, 2027-01-01).
- **Arnés de conformidad contra la suite oficial CommonMark 0.31.2 (US4, cierra
  A-79)**: nuevo `tests/commonmark_suite.rs` con la suite vendorizada (652 casos,
  CC-BY-SA 4.0 atribuida en `tests/fixtures/commonmark/LICENSE.txt`), medición
  reproducible con `cargo test --test commonmark_suite -- --nocapture` y umbral
  automático ≥ 90 % sobre los casos evaluados. **Resultado verificado: 93,3 %
  (502/538)**; las desviaciones declaradas (HTML literal, tabuladores = 2 columnas,
  frontmatter, autolinks/wikilinks GFM-Obsidian, entidades fuera de la lista
  cerrada) y los 36 casos no conformes restantes quedan documentados en la salida
  del arnés y en las limitaciones del README.
- **Resaltado de bloques `diff`/`patch` (US6, cierra A-78)**: líneas añadidas en
  verde, eliminadas en rojo (nuevo color con contraste WCAG ≥ 4,5:1 verificado en
  ambos temas) y cabeceras `@@` en gris, sin alterar el texto ni la copia.
- **Comentarios `%%...%%` de Obsidian ocultos (US5, cierra A-76)**: no se dibujan
  ni se indexan, como en Obsidian; un `%%` sin pareja permanece literal. Decisión
  del negocio (Q2, 2027-01-01).

### Fixed

- **Tablas GFM con una sola tubería y sin pipes exteriores (US1, cierra A-73)**:
  `a | b` sobre `--- | ---` ya se dibuja como tabla nativa (GFM), las filas sin
  tubería continúan la tabla como celdas de una columna y la tabla termina en la
  primera línea en blanco o al iniciar otro bloque.
- **Entidades HTML acentuadas y tipográficas (US2, cierra A-74)**: la tabla cerrada
  crece con 77 nombres nuevos —acentos latinos precompuestos (`&aacute;`, `&ntilde;`,
  `&uuml;`…), comillas y guiones (`&ldquo;`, `&mdash;`…) y separadores (`&zwj;`…)—
  decodificados en párrafos, celdas, títulos y etiquetas; las desconocidas siguen
  literales.
- **Énfasis conforme al estándar CommonMark (US4, cierra A-79)**: la resolución de
  énfasis se sustituye por la pila de delimitadores de CommonMark con la regla
  del 3 (traducción verificada de cmark 0.31.2, 128/130 casos de la sección de la
  suite en verde). `****foo****` ya no deja restos, `*foo**bar**baz*` anida la
  negrita y los espacios dentro de code spans multilínea se conservan.
- **Definiciones de referencia multilínea (US7, cierra A-77)**: el destino y el
  título pueden ocupar la línea siguiente (CommonMark §4.7) sin dejar párrafos
  residuales visibles.
- **Puntuación Unicode en el énfasis, listas y citas conformes**: `*£*bravo.` ya no
  se interpreta como énfasis (puntuación Unicode P/S), las listas vacías no
  interrumpen párrafos, cambiar de viñeta abre una lista nueva y la continuación
  perezosa de citas sólo continúa párrafos.
- **La línea base compila sin warnings (cierra A-81)**: dos variables sin uso en
  `tests/code_and_obsidian_rendering.rs` rompían `cargo clippy --all-targets
  --locked -- -D warnings` en la 0.10.0; corregidas.

### Changed

- **Documentación exacta de la 1.0.0 (US8, cierra A-80 con la Opción A del
  negocio)**: el README declara que los binarios publicados en las releases son
  `lightmd-x86_64-linux` y `lightmd-x86_64-windows.exe`, con `aarch64` soportado
  por compilación manual (sin binario publicado; `release.yml` sin cambios), math/
  LaTeX queda declarado como limitación fuera de alcance (decisión Q3) y se
  documenta la sintaxis no soportada. La entrada 0.6.0 del CHANGELOG no se
  reescribe: esta entrada deja constancia de la aclaración de binarios.

## [0.10.0] - 2026-12-30

Sexta entrega de la fase de mantenimiento (spec `012-fix-code-block-rendering`):
corrección del renderizado y parseo de bloques de código, ajuste automático de
línea (*soft wrap*), cabecera limpia y soporte de **frontmatter YAML** y
***callouts* de Obsidian**. Cierra las anomalías **A-69…A-72** (registradas
antes de tocar el código), sin dependencias externas nuevas.

### Fixed

- **Bloques de código multilínea colapsados en una sola línea con `◻` (US1,
  cierra A-69)**: `collect_missing_chars` marcaba `\n` (U+000A) como carácter
  sin glifo y `display_text` lo sustituía por `◻`, colapsando todos los bloques
  de código multilínea y los saltos duros de párrafos/citas. Los saltos de
  línea (`\n`, `\r`) quedan ahora protegidos en dos capas (`fonts::is_line_break`)
  y se dibujan renglón a renglón —también con `Ctrl+F` activo— conservando los
  tokens del resaltado de sintaxis alineados.
- **Líneas largas recortadas y scroll horizontal frágil en código (US2, cierra
  A-70)**: se elimina `ScrollArea::horizontal()` de los bloques de código y se
  aplica ajuste automático de línea (*soft wrap*) al ancho disponible del
  contenedor (incluidas líneas continuas sin espacios), manteniendo intacto el
  texto original al copiar. La caché de resaltado pasa a indexarse de forma
  determinista por `(doc_generation, block_idx)` sin direcciones de memoria.
- **Parseo y resaltado de bloques de código (US3, cierra A-71)**:
  - Las cercas con 1–3 espacios de sangría descuentan esa sangría de sus líneas
    interiores, las cercas con 4 espacios se tratan como código indentado literal
    y la cabecera toma el primer token limpio de la cadena de información.
  - Los bloques de código indentados reconocen tabuladores iniciales (`\t` = 4
    columnas, restaurando FR-021 de la spec `008`), se admiten dentro de listas
    y conservan la línea en blanco posterior (`Block::Blank`).
  - El resaltado de sintaxis evita trocear cercas triples en bloques `markdown`,
    impide que una comilla simple sin cerrar en `shell`/`python`/`yaml`/`toml`/`json`
    engulle las líneas siguientes y reconoce *heredocs* en `shell`.

### Added

- **Ajuste automático de línea (*soft wrap*) y cabecera limpia en bloques de
  código (US2)**: las líneas largas se ajustan al ancho disponible sin exigir
  scroll horizontal, la cabecera muestra el identificador de lenguaje solo
  cuando la cerca lo declara (sin «código» en bloques sin lenguaje ni números
  de línea) junto al botón «Copiar».
- **Soporte de frontmatter YAML inicial (US4, cierra A-72)**: un bloque YAML
  delimitado por `---` al comienzo del documento se representa como una tarjeta
  compacta y legible de metadatos, sin convertirse en una regla horizontal ni en
  un encabezado H2 espurio, manteniendo sus claves y valores indexados en
  `Ctrl+F`. Un `---` suelto o sin cierre conserva su interpretación Markdown
  estándar.
- **Soporte de *callouts* de Obsidian (US4, cierra A-72)**: las citas
  `> [!tipo]` (como `[!info]`, `[!tip]`, `[!important]`, `[!warning]`, `[!note]`,
  `[!danger]` y etiquetas personalizadas) se dibujan como recuadros destacados
  con barra lateral de color, contraste WCAG ≥ 4,5:1 en tema claro y oscuro,
  título formateado o predeterminado en español, soporte íntegro de bloques
  internos (párrafos, listas, tablas y bloques de código) y búsqueda `Ctrl+F`
  sobre título y cuerpo. Las citas `>` normales conservan su formato habitual.

## [0.9.0] - 2026-12-21

Quinta entrega de la fase de mantenimiento (spec `011-hardening-performance`):
apertura segura de enlaces, fluidez con documentos grandes, recarga automática,
CI en cada push, refactor del visor y mitigación del arrastre en Wayland.
Cierra las anomalías **A-56…A-64 y A-66** (registradas antes de tocar el
código) y deja **A-65** registrada como bloqueada por una dependencia
upstream, sin dependencias nuevas.

### Security

- **Apertura segura de enlaces (US1, cierra A-56, A-57 y A-58)**: todo clic en
  un enlace pasa por una clasificación previa (`classify_link`):
  - Los destinos ejecutables o de script (lista de extensiones común a todas
    las plataformas más el permiso de ejecución en Unix) piden confirmación en
    un modal con la ruta canónica completa; «Cancelar» es la opción por
    defecto y Enter/Esc cancelan.
  - Solo `http`, `https` y `mailto` se abren sin confirmación como URL
    externa; cualquier otro esquema (`smb:`, `ms-msdt:`, `search-ms:`,
    `javascript:`, …) se bloquea con aviso en la barra de estado.
  - `file:` se trata como ruta local con las mismas reglas.
  - Las rutas y anclas percent-encoded (`mi%20informe.md#secci%C3%B3n`) se
    decodifican con `std` y resuelven al fichero real.
  - Un documento Markdown con permiso de ejecución se abre en el visor, nunca
    se ejecuta.

### Performance

- **Fluidez con documentos grandes (US2, cierra A-59 y A-60)**:
  - Virtualización por bloque: solo se maquetan los bloques visibles más un
    margen de una pantalla; el resto ocupa el espacio de su altura cacheada
    (invalidada al cambiar zoom, tema, ancho, búsqueda o documento). Con el
    fixture de ~5 MB / 190.000 bloques el fotograma pasa de 118–129 ms (v0.8.3)
    a ~4 ms de media (medición en el portátil de referencia, 2026-12-21).
  - Carga en segundo plano para ficheros de más de 1 MB: la lectura y el
    parseo se hacen en un hilo aparte, la interfaz muestra «Cargando…» y
    sigue respondiendo, y Esc cancela la carga conservando el documento
    anterior.

### Added

- **Recarga automática (US3, cierra A-61)**: flag `--watch` y opción de menú
  «Opciones → Recargar automáticamente» (desactivada por defecto, sin
  persistencia). El visor sondea el fichero cada ~500 ms y se recarga solo en
  ≤ 1,5 s, conservando la posición de scroll proporcional y la búsqueda
  activa; si el scroll estaba al final se permanece al final (estilo
  `tail -f`). Si el fichero desaparece se avisa sin perder el documento y el
  sondeo continúa; si crece por encima de 8 MB aparece el modal de tamaño y
  la recarga automática queda en pausa hasta la decisión del usuario.
- **CI en cada push y PR (US4, cierra A-62)**: nuevo workflow
  `.github/workflows/ci.yml` con `cargo fmt --check`, `cargo clippy -D
  warnings` y `cargo test --locked` en Ubuntu y Windows, más un job de MSRV
  con la toolchain declarada. `release.yml` ejecuta los tests también en
  Windows antes de publicar.
- **Diagnóstico del arrastre (US6, mitigación de A-65)**: `--diagnose` informa
  de si el arrastre de ficheros está disponible en el backend activo (en
  Wayland nativo no: limitación de `winit 0.30`; el workaround
  `LIGHTMD_BACKEND=x11` ya estaba documentado y se conserva). US6-AC4 queda
  condicional a un `eframe` con winit ≥ 0.31 (decisión del negocio
  2026-12-21).

### Changed

- **Refactor sin cambio de comportamiento (US5, cierra A-63 y A-64)**: el
  monolito `src/viewer.rs` (3.781 líneas) se dividió en `src/viewer/`
  (`mod`, `app`, `shortcuts`, `modals`, `document`, `table`, `code`,
  `inline_render`, `search`; cada fichero ≤ 900 líneas) y la codificación se
  extrajo a `src/encoding.rs`. La API pública (`lightmd::viewer::*`,
  `decode_file_bytes`, `WINDOWS_1252_HIGH`) se preserva. `AGENTS.md` refleja
  ahora el estado real del código (tests, inline anidado, estructura).
- **MSRV 1.80 → 1.89 (cierra A-66)**: el MSRV declarado era imposible
  (`egui/eframe 0.31.1` exigen 1.81 y el árbol de dependencias bloqueado llega
  a 1.89). Decisión del negocio del 2026-12-21: declarar el mínimo que
  construye el árbol, verificado con `cargo +1.89 test --locked`.

## [0.8.3] - 2026-12-17

Parche sobre la 0.8.2 (spec `010-viewer-ux-adjustments`): corrige la única
brecha detectada en la revisión de convergencia. Cierra la anomalía **A-53**,
registrada antes de tocar el código.

### Fixed

- **Emojis compuestos en bloques de código** (`A-53`): las secuencias
  compuestas (banderas, modificadores de tono y secuencias unidas) dentro de
  bloques de código con valla se dibujaban con sus componentes sueltos cuando
  no había una búsqueda activa; ahora muestran la misma representación
  simplificada que el resto del documento. El texto original se conserva
  intacto para búsqueda y copia, y el resaltado de sintaxis no se desplaza.

## [0.8.2] - 2026-12-16

Quinta entrega de la fase de mantenimiento (spec `010-viewer-ux-adjustments`):
cuatro ajustes de UX del visor. Cierra las anomalías **A-51** y **A-52**,
registradas antes de tocar el código, y no añade ninguna dependencia.

### Added

- **Emojis compuestos con representación simplificada** (Opción A): las banderas
  se dibujan como una única bandera `🏴`, los emojis con modificador de tono
  como su emoji base y las secuencias unidas como su primer componente. El
  texto original se conserva intacto para búsqueda (`Ctrl+F`) y copia.
- **Navegación por teclado del documento**: `↑`/`↓` (una línea), `Re Pág`/`Av
  Pág` (una página con línea de continuidad) e `Inicio`/`Fin` (extremos del
  documento). No interfiere con la búsqueda ni con los atajos existentes.

### Fixed

- **Icono de la ventana en Linux** (`A-52`): el identificador de la ventana
  (`Lightmd`) no coincidía con `lightmd.desktop`, de modo que el compositor
  (KDE Wayland) mostraba su icono genérico. Ahora `app_id` y `StartupWMClass`
  son `lightmd`, y `--diagnose` informa de si el `.desktop` y el icono están
  instalados. *Pendiente de verificación visual en el entorno del negocio.*
- **Copiar texto devuelve el original** (`A-51`): la selección copiaba el texto
  de dibujo (con sustituciones de ancho cero); ahora la copia se traduce al
  texto fuente del documento.
- **Ventanas «Acerca de» y «Diagnóstico»**: cierre con el aspa estándar de la
  barra de título y con `Escape` (antes solo con su botón «Cerrar»), con
  precedencia sobre el cierre de la barra de búsqueda.

## [0.8.1] - 2026-12-08

Cuarta entrega de la fase de mantenimiento (spec `009-unicode-glyph-coverage`):
corrección de la **visualización de caracteres Unicode** y de la **detección de
codificaciones**. Cierra las anomalías **A-45** y **A-46**, registradas antes de
tocar el código, y no añade ninguna dependencia.

### Fixed

- **Símbolos que se veían como `??`** (`A-46`): la familia de negrita solo
  contenía la fuente embebida y no tenía respaldos, así que `⚠` (U+26A0)
  terminaba en el carácter de reemplazo del motor. Ahora la negrita incluye las
  mismas fuentes de respaldo que el texto normal y `Hack` como último recurso.
- **Emojis modernos que se veían como `◻`** (`A-47`): el subconjunto de
  `NotoEmoji` que trae `egui` solo cubre 887 puntos de código y no incluye
  emojis posteriores a 2016 (`🧡`, `🦐`). Se incluye la fuente **Noto Emoji
  monocroma** completa (1512 puntos, SIL OFL 1.1) como respaldo.
- **Cuadrado después de `✈`** (`A-48`): el selector de variación `U+FE0F` no se
  considera invisible en `epaint` y se dibujaba con el carácter de reemplazo.
  Al dibujar se normaliza a un espacio de ancho cero.
- **Símbolos tipográficos corruptos en Windows-1252** (`A-45`): los bytes
  `0x80–0x9F` se convertían en caracteres de control en lugar de `€`, comillas
  tipográficas, guiones o `…`. Se decodifican con la tabla de Windows-1252; los
  cinco bytes no asignados se muestran con el indicador `◻`.

### Added

- **Detección de UTF-16 sin BOM** por heurística de bytes nulos y descarte de la
  BOM UTF-8, que ya no aparece ni afecta a la primera línea.
- **Cobertura de glifos** verificada por pruebas: latín compuesto y descompuesto,
  griego, cirílico, símbolos matemáticos, flechas, caracteres de caja y emojis
  monocromos se dibujan con las fuentes incluidas en el binario.
- **Carga de fuentes CJK del sistema** en tiempo de ejecución y solo cuando el
  documento las necesita, para no penalizar el arranque con texto latino.
- **Indicador único de carácter no disponible** (`◻`) sin errores ni cierres.
- **Fichero de prueba** `tests/fixtures/unicode.md` con una sección por categoría
  y otra separada de limitaciones conocidas.
- **Fuente de emoji incluida**: `resources/lightmd-emoji.ttf` (Noto Emoji
  monocroma, 885 KB) con su licencia en `resources/lightmd-emoji-OFL.txt`.

### Changed

- La versión aparece en el título de la ventana (`LightMD Viewer 0.8.1`), en
  `Cargo.toml`/`Cargo.lock` y en este registro.

### Known limitations

- Escrituras de derecha a izquierda, índicas y tailandés; emojis en color;
  codificaciones de Asia oriental anteriores a Unicode.
- CJK depende de una fuente CJK instalada en el sistema.
- Las secuencias de emoji con unión se dibujan por componentes, las banderas como
  letras regionales, los modificadores de tono como `◻` y los símbolos ausentes
  de las fuentes incluidas (por ejemplo `✘`) como `◻`.

## [0.8.0] - 2026-12-08

Tercera entrega de la fase de mantenimiento (spec `008-commonmark-gfm-parser`):
compatibilidad **CommonMark/GFM** con un parser propio, sin dependencias nuevas.
Cierra las anomalías **A-36 a A-44** registradas en el repositorio de
especificaciones antes de tocar el código.

### Added

- **Enlaces e imágenes de referencia** (`FR-001`…`FR-003`): `[texto][id]`,
  `[texto][]`, `[texto]` y `![alt][id]` resuelven contra definiciones
  `[id]: destino "título"` situadas en cualquier punto del documento, que dejan
  de mostrarse como texto. Identificadores insensibles a mayúsculas y espacios.
- **Autolinks** (`FR-004`…`FR-006`): `<https://…>`, `<mailto:…>`, `<correo>` y las
  formas planas `http://`, `https://`, `www.` (con `http://` añadido) y correos,
  con recorte de puntuación final, paréntesis balanceados y sin crear enlaces
  dentro de código, destinos ni etiquetas.
- **Énfasis anidado y tachado GFM** (`FR-010`, `FR-014`): `***x***`,
  `**a *b* c**`, `~~x~~` y `~x~`, con la regla intraword de `_` (A-12) intacta.
- **Code spans con runs de acentos** (`FR-012`, `FR-013`) y **entidades HTML**
  nominales/numéricas (`FR-016`); las desconocidas quedan literales.
- **Párrafos multilínea y saltos duros** (`FR-019`, `FR-020`): líneas
  consecutivas forman un solo párrafo; `␠␠` y `\` finales producen salto duro.
- **Listas y citas contenedoras** (`FR-022`…`FR-024`): elementos multilínea con
  sublistas, listas `1)` con número inicial, citas con cualquier bloque interno y
  anidamiento `>>`, además de **código indentado** con 4 espacios o tabulador.
- **Tablas GFM robustas** (`FR-027`…`FR-032`): `\|` literal, barras dentro de
  code spans, formato inline en celdas y alineación tomada del primer separador.
- **Notas al pie** (`FR-033`…`FR-037`): `[^id]` y `[^id]: …` con párrafos de
  continuación, numeración por primera referencia, sección final y `↩` de vuelta;
  las notas se indexan en la búsqueda.
- **Resaltado de sintaxis propio** (`FR-038`…`FR-042`) en `src/highlight.rs` para
  Rust, Python, JavaScript/TypeScript, JSON, TOML, YAML, shell, C/C++, HTML/CSS,
  SQL y Markdown, con paleta clara/oscura y caché de 256 entradas; los lenguajes
  desconocidos y los bloques de más de 2.000 líneas o 200 KB se ven planos.
- **Suite de conformidad** (`tests/conformance.rs`, `tests/fixtures/`) con más de
  150 casos y **resiliencia** (`tests/resilience.rs`): 10.000 entradas
  malformadas deterministas, anidamiento de 10.000 niveles, líneas de 1 MB,
  documentos truncados y los topes de notas/referencias.

### Changed

- El parser se reparte en `src/inline.rs` (motor inline), `src/block.rs` (motor
  de bloques) y `src/highlight.rs` (resaltado), manteniendo `src/parser.rs` como
  fachada pública.
- El **HTML** de bloque y en línea se muestra como texto literal, conservando su
  contenido.
- El **cierre de cerca** acepta la misma marca con longitud igual o mayor que la
  de apertura y sin texto adicional.
- Los límites de seguridad no cambian: `MAX_FILE_BYTES` (8 MB),
  `MAX_TABLE_ROWS` (500), `MAX_SEARCH_MATCHES` (2.000), zoom `[0,7, 2,0]`,
  10.000 notas y 10.000 referencias por documento.

### Limitaciones conocidas

- Las **listas de tareas siguen siendo de solo lectura** (`FR-048`): el documento
  abierto nunca se modifica.
- **Arrastrar y soltar en Wayland nativo:** `winit 0.30` (la versión que fija
  `eframe 0.31`) solo emite eventos de ficheros arrastrados en X11. Arranca con
  `LIGHTMD_BACKEND=x11` para usar X11/XWayland, donde sí funciona.

## [0.7.0] - 2026-12-05

Entrega centrada en la fidelidad Markdown, la apertura por arrastre y la
asociación de LightMD como visor por defecto (spec
`007-formatos-markdown-arrastre-y-asociacion`). Sin dependencias nuevas:
`Cargo.toml` y `Cargo.lock` solo cambian de versión.

### Added

- **Extensiones Markdown** (feature `007`): escapes de puntuación ASCII con `\`
  (incluidos `\\` y la inmunidad dentro de código), cercas de código `~~~` y de
  cuatro o más acentos graves con cierre del mismo marcador y longitud mayor o
  igual que la apertura, encabezados Setext H1/H2 (`===` / `---`) y títulos
  opcionales en enlaces e imágenes (`"..."`, `'...'`, `(...)`), con destinos
  entre `<...>` y paréntesis balanceados. El título se muestra como tooltip y no
  se indexa en la búsqueda.
- **Menú «Opciones»** para registrar LightMD como visor por defecto de `.md` y
  anular el registro sin salir de la aplicación. En Linux respeta un
  `lightmd.desktop` ajeno, pide confirmación antes de reemplazar otro visor y
  conserva `mimeapps.list` byte a byte; en Windows opera solo en `HKCU` y no
  sobrescribe la asociación de otra aplicación (indica cómo elegir LightMD en
  Configuración). Sin dependencias nuevas.
- **Apertura por arrastre**: soltar un archivo sobre la ventana lo abre por el
  mismo flujo que «Abrir…»; con varios archivos se abre el primero y se avisa de
  los ignorados; se muestra «Suelta para abrir» mientras se arrastra. En Wayland
  nativo requiere `LIGHTMD_BACKEND=x11` (ver «Limitaciones conocidas»).
- Tests nuevos de parser, planificación de registro y clasificación de arrastre:
  **72 tests** en total (66 lib + 6 bin), 100 % *headless*.

### Changed

- **`---` inmediatamente debajo de un párrafo** ahora se interpreta como
  encabezado Setext H2 (CommonMark) en lugar de regla horizontal. Al inicio del
  documento, tras una línea en blanco o tras listas, citas o tablas sigue siendo
  regla horizontal; `- - -` también.
- `InlineNode::Link` e `InlineNode::Image` incorporan `title: Option<String>`
  (cambio interno del AST, sin API pública externa).

### Limitaciones conocidas

- **Arrastrar y soltar en Wayland nativo:** `winit 0.30` (la versión que fija
  `eframe 0.31`) solo emite eventos de ficheros arrastrados en X11; en Wayland
  nativo la ventana no recibe el arrastre. Arranca con `LIGHTMD_BACKEND=x11`
  para usar X11/XWayland, donde sí funciona. No se añaden dependencias y el
  backend por defecto no cambia (Wayland nativo si está disponible).

## [0.6.1] - 2026-12-02
Segunda entrega de la fase de **mantenimiento** (spec `006-modernization-corrections`).
Corrige las anomalías **A-01 a A-20** y **A-27** del registro de reconocimiento,
más el hallazgo **A-28** detectado al instalar. Sin cambios de API pública ni
nuevas dependencias: `Cargo.toml` **pierde** `egui_extras` y gana `rust-version = "1.80"`.
### Fixed
- **Búsqueda `Ctrl+F` con caracteres multibyte** (A-01): el mapeo byte-minúscula →
  offset original evita cortar codepoints cuando `.to_lowercase()` cambia la
  longitud en bytes (`İ` U+0130: 2 B → 3 B). Antes podía panicar o resaltar a medias.
- **Panic del parser con sangrías Unicode** (A-02): la indentación se cuenta en
  columnas de forma byte-segura (`indent_columns`); un espacio `\u{00A0}` ya no
  se usa como índice de bytes.
- **Enlaces con ancla** (A-03): `archivo.md#seccion` y `#titulo` abren y desplazan
  el scroll al encabezado correspondiente (slugs GFM). Un ancla inexistente ya no
  muestra modal de error: se queda arriba.
- **Apertura de archivos con codificación heredada** (A-04): detección en orden
  BOM UTF-16LE/BE → UTF-8 válido → heurística Latin-1 / `from_utf8_lossy`. Un byte
  suelto ya no degrada todo el archivo a Latin-1 y los UTF-16 se abren legibles.
- **Resaltado de búsqueda incompleto** (A-05): las etiquetas de enlace, el `alt`
  de imagen, el código en línea y los bloques de código pasan por
  `append_text_with_search`; todo lo contado se pinta.
- **Ocupación de naranja** (A-06): sólo la ocurrencia *activa* usa
  `search_current_bg`; el resto del bloque queda en amarillo (`match_in_block`
  se lee de verdad, con contador compartido entre nodos y celdas).
- **`![](url)` con `alt` vacío** (A-07): ahora es válido y renderiza `🖼 [img]`,
  idéntico a lo que declara `visible_text()`.
- **Índice de búsqueda de tablas** (A-08): no indexa el lenguaje del fence, ni las
  filas ocultas tras `MAX_TABLE_ROWS`, ni el separador sintético `" | "`.
- **Subtareas anidadas** (A-09): `Block::Task` lleva `level` y el margen izquierdo
  escala con el zoom; ya no pierden su jerarquía.
- **Tablas falsas** (A-10): se exige la línea separadora GFM `|---|` y se conservan
  las celdas vacías de la cabecera (`col_count` lo fija la cabecera).
- **Tabuladores** (A-11): eliminada la expansión global `\t` → 4 espacios; el `\t`
  queda intacto en los bloques de código (al copiar) y cuenta como 1 nivel en listas.
- **Cursiva accidental en `snake_case`** (A-12): `_`/`__` sólo abren énfasis en
  frontera no alfanumérica; `mi_variable_larga` es texto literal. El cierre de
  fence de código exige ahora la línea exacta ` ``` `.
- **Margen de encabezados** (A-13): `top_space` se aplica siempre; una línea en
  blanco previa lo añade en lugar de sustituirlo.
- **Citas multilínea** (A-27): las líneas `>` consecutivas se agrupan en un único
  `Block::Quote` continuo y `>>` se anida sin caracteres `>` literales.
### Added
- **Negrita real** (A-14): fuente **Open Sans Bold** embebida en el binario
  (`resources/lightmd-bold.ttf`, licencia SIL OFL 1.1 en
  `resources/lightmd-bold-OFL.txt`) y registrada una sola vez en `egui`. Es un
  recurso, no una dependencia. Sustituye al antiguo truco `size *= 1.03`, que no
  cambiaba el trazo.
- **Desinstalador para Windows** (`scripts/uninstall_windows.ps1`, A-17): elimina
  `%LOCALAPPDATA%\lightmd`, el acceso directo del Menú de inicio y la clave
  `HKCU:\Software\Classes\LightMD.Markdown`; la asociación de `.md` sólo se
  retira si sigue apuntando a LightMD.
- **Aviso de archivos extra en la CLI** (A-18): `lightmd a.md b.md` abre el
  primero y avisa en `stderr` (`solo se admite un archivo a la vez`) sin cambiar
  el código de salida.
- **Enlace en el `PATH`** (A-28 / FR-022): `scripts/install_linux.sh` garantiza que
  `~/.local/bin/lightmd` es un symlink al binario Rust instalado, sustituyendo el
  launcher Python heredado de la v0.5.0 que quedó roto tras borrar el `venv`.
  `scripts/uninstall_linux.sh` lo retira sólo si es nuestro.
- Tests nuevos: `slugify`, anclas, codificación, ocurrencia activa, fuente bold,
  fixture completo de quickstart y el CLI de archivos extra (**39 + 4 tests**).
### Changed
- **Instalador de Linux** (A-16): `resources/lightmd.desktop` es la plantilla única
  (`Name=LightMD Viewer`, `Categories=Office;Utility;Viewer;`, `StartupNotify=true`)
  y el script la instancia con `sed` en lugar de un heredoc divergente; el `venv`
  heredado se borra **después** de una compilación exitosa; el icono se instala
  ahora en **256×256** real (`resources/lightmd.png` redimensionado, antes
  `1254×1254` en una ruta que decía 256x256).
- **Rendimiento** (A-15): el documento se itera por referencia (sin
  `self.blocks.clone()` por fotograma), el PNG del icono se decodifica **una sola
  vez** por proceso (`OnceLock`, antes dos veces de `1254×1254`) y la lógica de
  zoom/`file_name` queda centralizada.
- **Higiene de build** (A-19, A-20): eliminada la expresión muerta
  `let _ = StrokeKind::Inside;`, retirada la dependencia sin uso `egui_extras`,
  declarado `rust-version = "1.80"` y limpiados los patrones Python de `.gitignore`.
### Notes
- Anomalías protegidas **A-21 a A-26** fuera de alcance, tal como fija la spec.
- Registro de anomalías actualizado en el repositorio privado de especificaciones
  (secciones 4 y 5, *append-only*).
## [0.6.0] - 2026-11-28
### Changed
- **BREAKING — Cambio total de tecnología: de Python + Tkinter a Rust + `egui`/`eframe`.**
- **BREAKING — Se elimina la compatibilidad con arquitecturas de 32 bits.** LightMD 0.6.0 solo
  soporta **64 bits** (`x86_64` y `aarch64`) en Linux (Wayland y X11) y Windows. La última
  versión en Python compatible con 32 bits queda cerrada y conservada en el tag
  [`v0.5.0`](https://github.com/calajose/lightmd/releases/tag/v0.5.0).
### Motivos del cambio
- **Colgones esporádicos del sistema:** en Python/Tkinter las tablas y bloques se renderizaban
  con widgets embebidos en un `Text` de Tk; cada uno creaba una **sub-ventana X11 real** bajo
  Xwayland. En gráficas Intel (i915) esto provocaba **GPU hangs** (`GPU HANG: in Xwayland`) que
  dejaban el equipo bloqueado. Al dibujar todo en un único *surface* de `eframe`, la 0.6.0 hace
  **imposible** esa causa raíz.
- **Rendimiento:** binario nativo único, arranque casi instantáneo y mucho menor consumo de RAM
  que un intérprete de Python + Tkinter.
- **Multiplataforma:** un único código compila en Linux (Wayland/X11) y Windows 64 bits sin
  dependencias de runtime.
### Added
- Reescritura completa en **Rust** con **`egui` / `eframe`** (soporte nativo 64 bits para Linux Wayland/X11 y Windows): un único binario compilado sin intérprete ni dependencias de runtime.
- **Tablas gráficas nativas en `egui`** (`render_table_block`): tarjeta con bordes redondeados, cabecera destacada, *zebra striping*, líneas divisorias vectoriales de 1 px a altura completa, tipografía proporcional con ajuste multilínea, alineación por columna (`:---`, `:---:`, `---:`), Markdown inline en celdas y scroll horizontal independiente por tabla.
- **Bloques de código en tarjeta** con barra superior de lenguaje, botón **«Copiar»** al portapapeles y scroll horizontal propio.
- Control de **zoom** del documento (`Ctrl++`, `Ctrl+-`, `Ctrl+0`) con indicador en la barra de estado.
- Icono PNG embebido en tiempo de compilación (`include_bytes!`) tanto para la ventana como para la barra de herramientas.
- **Instalador para Windows** (`scripts/install_windows.ps1`): compila en release con `target-cpu=native`, instala en `%LOCALAPPDATA%\lightmd\bin\lightmd.exe`, crea acceso directo en el Menú de inicio y, con `-RegisterMd`, asocia la extensión `.md` para el usuario actual (HKCU, sin administrador).
### Changed
- Eliminada por completo la dependencia de Python y Tkinter (la rama Python/Tkinter compatible con 32 bits queda cerrada y conservada en el tag `v0.5.0`).
- Todo el visor se dibuja en un único *surface* de `eframe` (Wayland nativo o X11/Windows), haciendo físicamente imposible la creación de sub-ventanas X11 anidadas que saturaban Xwayland.
- `scripts/install_linux.sh` compila ahora el binario `release` con Cargo, lo instala en `~/.local/share/lightmd/bin/lightmd` y limpia automáticamente el antiguo `venv` de Python si existía.
## [0.5.0] - 2026-11-28
### Added
- Tablas **Rich Box** en el propio `tk.Text` (`build_table_visual_lines`): marco Unicode continuo (`┌─┬─┐`, `╞═╪═╡`, `└─┴─┘`), cabecera con tipografía en negrita y fondo destacado (`table_header`), filas con *zebra striping* (`table_row_even` / `table_row_odd`) y bordes atenuados (`table_border`), sin crear ninguna sub-ventana X11.
- Soporte de **Markdown inline dentro de las celdas de tabla**: negrita, cursiva, tachado, código en línea con color de acento (`table_code`) y enlaces/imágenes clicables (`table_link`), midiendo el ancho real por texto visible.
- Ajuste multilínea por celda (*word-wrap* hasta `MAX_CELL_LINES = 4` líneas de `MAX_CELL_CHARS = 48` caracteres) en lugar de cortar las celdas largas en una sola línea.
### Changed
- El documento principal vuelve a usar `wrap="word"` para que los párrafos, citas y listas se ajusten al ancho de la ventana, manteniendo `wrap="none"` únicamente en los tags de tablas y bloques de código.
- Bloques de código renderizados como cajas rectangulares continuas de ancho uniforme (`MIN_CODE_BOX_CHARS = 64`), con barra superior para el nombre del lenguaje (`code_lang`).
- Colapso inteligente de líneas en blanco (`blank`) para evitar huecos verticales duplicados tras encabezados, tablas, bloques de código y separadores.
### Notes
- Última versión de la rama Python/Tkinter compatible con sistemas de 32 bits.
## [0.4.0] - 2026-11-17
### Fixed
- Congelación del sistema al abrir o recargar documentos con muchas tablas. Las tablas y los bloques de código se renderizan ahora como **texto alineado dentro del `Text` principal**: se eliminan las decenas de ventanas X hijas (`window_create` + `ttk.Treeview` + scrollbars) que generaban una ráfaga de `ConfigureNotify`/`Expose` a través de Xwayland y saturaban el motor gráfico.
- El cambio de tema (claro/oscuro) ya no vuelve a renderizar el documento: solo reconfigura los tags del `Text`. Antes destruía y recreaba todas las ventanas embebidas en cada pulsación.
- Fuga de fuentes Tcl: `_apply_theme()` creaba una `Font` nueva en cada llamada; ahora se reutiliza `font_italic`.
### Added
- `src/lightmd/diagnostics.py`: registro *best-effort* de fallos (`faulthandler`), volcado de trazas cuando el hilo principal se bloquea más de 5 s (watchdog con latido desde Tk) y métricas de render. Permite distinguir «la app está atascada» de «el sistema gráfico se ha colgado».
- Log en `$XDG_STATE_HOME/lightmd/lightmd.log` (por defecto `~/.local/state/lightmd/lightmd.log`), con rotación a 1 MB.
- Excepciones de callbacks Tk registradas en el log y mostradas en la barra de estado, en lugar de perderse en `stderr`.
- Opciones de CLI: `--safe-render` (fuerza render en texto), `--grid-tables` (mantiene el `ttk.Treeview` experimental), `--diagnose` (informe del entorno y salida) y `--debug` (métricas de render).
- Menú **Ayuda → Diagnóstico** con el informe del entorno.
- Render troceado (`RENDER_CHUNK_BLOCKS = 200`) con `after_idle`: el bucle de eventos respira durante documentos grandes y un nuevo documento cancela el render en curso.
### Changed
- Tablas Markdown: se dibujan como texto monoespaciado alineado, con celdas truncadas a 40 caracteres (`MAX_CELL_CHARS`) y resumen «… y N filas más» a partir de 500 filas. Se pierden el grid interactivo y el scroll por tabla, pero también el tráfico gráfico que provocaba los bloqueos. `--grid-tables` permite recuperar el comportamiento anterior.
- Bloques de código: sin `Text` interior ni scrollbar propia; usan el scroll horizontal del documento.
- Líneas en blanco: se preservan al renderizar (antes se descartaban y los párrafos quedaban pegados).
### Notes
- Investigación del incidente del 2026-11-17 (congelación total al abrir un informe con tablas, con reinicio obligado): `journalctl -b -1 -k` muestra `GPU HANG: ecode 12:1:8796fff9, in Xwayland`, seguido de `GT0: Failed to reset GuC, ret = -110`, `device wedged, needs recovery` y fallos de asignación en `kwin_wayland`. Es un fallo del driver i915, no un bucle de Python: el parser tarda 1,2 s con 2 MB y 160 000 líneas. La app era el detonante por la carga gráfica que generaba, y eso es lo que se corrige aquí. El fallo del driver debe reportarse upstream.
## [0.3.4] - 2026-10-13
### Fixed
- Posible bloqueo de la interfaz al renderizar tablas: eliminada la llamada `frame.update_idletasks()` dentro de `_insert_table`, que forzaba la negociación de geometría de Tk a mitad del renderizado (ingrediente clásico de los bucles de geometría del widget `Text` con ventanas embebidas).
### Changed
- Tablas con muchas filas: el número de filas insertadas en el `Treeview` se limita a 500 (`MAX_TABLE_ROWS`); las filas restantes se resumen en una fila final «… y N filas más». Mantiene la UI receptiva en máquinas modestas al abrir informes grandes.
### Notes
- Investigación del incidente del 2026-10-13 (congelación total del PC al abrir un informe de correo): los logs del kernel (`journalctl -b -1`) muestran un cuelgue de la GPU Intel i915 (timeouts de forcewake, fallo en el reset de GuC), no un bucle de la aplicación. La app se verificó con el mismo fichero: render estable (<0,2 s), RAM ~56 MB, CPU ~0 %.
## [0.3.3] - 2026-08-30
### Fixed
- Cierre inesperado al abrir ficheros Markdown con tablas que contienen celdas vacías o filas con distinto número de columnas (`IndexError` en `_insert_table`).
- Parser de tablas normaliza ahora el número de columnas de todas las filas para que coincidan con el encabezado.
- Rendering defensivo en `_insert_table`: acceso seguro a datos de filas y `try-except` aislado para que un error en una tabla no cierre la aplicación.
### Changed
- Script de instalación (`scripts/install_linux.sh`): el archivo `.desktop` se instala siempre en `~/.local/share/applications/` (ruta estándar XDG) independientemente del valor de `XDG_DATA_HOME`.
## [0.3.1] - 2026-07-24
### Added
- Detección automática del tema del sistema (oscuro/claro) al iniciar la aplicación en Linux, Windows y macOS.
### Changed
- El botón de cambio de tema en la barra de herramientas cambia dinámicamente su texto a "Claro" en modo oscuro y "Oscuro" en modo claro.
## [0.3.0] - 2026-07-24
### Fixed
- Solucionado bloqueo del sistema gráfico al intentar renderizar tablas anchas (causado por un bucle recursivo de cálculo geométrico en `Text` widget con `wrap="word"` + `grid`).
- Scroll horizontal funcional para todo el documento: el widget `Text` principal ahora permite desplazamiento horizontal sin causar inestabilidad.
- Refactorización del layout principal para usar `pack` en lugar de `grid`, evitando colapsos del compositor de ventanas.
- Mejora en el renderizado de bloques de código: ahora se aíslan en contenedores independientes para permitir scroll horizontal sin afectar al layout general.
---
## [0.2.1] - 2026-07-16
### Added
- Icono de la aplicación visible dentro de la ventana (barra de herramientas) y en la barra de tareas (vía `iconphoto` + `iconname` + `StartupWMClass` en el `.desktop`).
- Scripts de instalación y desinstalación para Linux (`scripts/install_linux.sh`, `scripts/uninstall_linux.sh`).
- Soporte de imágenes inline: se renderizan como enlaces clickeables con el texto alternativo.
- Soporte de tachado (`~~texto~~`): renderizado con estilo overstrike.
### Changed
- Tablas Markdown renderizadas como grid real (`ttk.Treeview`) con columnas alineadas, scroll horizontal funcional y ancho máximo de columna fijado a 480px.
- Tablas: las celdas muestran el texto completo sin truncado; columnas redimensionables arrastrando la cabecera.
- El `.desktop` del repo y el generado por el instalador incluyen `StartupWMClass=Lightmd` para emparejar la ventana con el icono en KDE.
### Fixed
- Scroll horizontal en tablas: ahora aparece correctamente cuando las columnas exceden el ancho visible de la ventana.
### Internal
- Refactorización del parser: arquitectura modular con registro de parseadores de bloques.
- Carga segura del icono con `subsample` a ~64px (ventana) y ~28px (toolbar), protegida con `try/except tk.TclError`.
- Eliminada llamada inexistente `wm class` que rompía el arranque en Tk 8.6; reemplazada por `iconname("lightmd")`.
- Separación del parser Markdown a `src/lightmd/parser.py` para testeo sin Tkinter.
