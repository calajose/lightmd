# LightMD Viewer

Visor Markdown ultraligero y nativo construido en **Rust** con **`egui` / `eframe`**.

**Versión actual: [`v1.0.0`](https://github.com/calajose/lightmd/releases/tag/v1.0.0)**
— ver el [CHANGELOG](./CHANGELOG.md) para el detalle de cada entrega.

El **mismo código fuente** compila para Linux (Wayland y X11) y para Windows, ambos en
**64 bits**. Cada sistema produce su propio binario (no existe un ejecutable universal):
`lightmd` (Linux) y `lightmd.exe` (Windows) se generan por separado con `cargo build`.

## Por qué existe LightMD

LightMD nació de una necesidad muy concreta: **ver Markdown rápido y sin adornos**.

Al trabajar en análisis, proyectos, ideas o al registrar logs de salida se van
acumulando ficheros `.md` que **no son notas personales**:

- Son **ficheros para compartir**: se mandan tal cual, sin montar un vault detrás.
- Son **entradas para otras IA**: se copian y se pegan como contexto; a veces sólo
  quieres comprobar cómo quedan antes de pasarlos.
- Son **salidas de herramientas**: informes, resultados y logs que sólo necesitas *leer*.

Muchos de ellos vivían en **Obsidian**, pero **no siempre quería incluirlos en el
vault**: el vault es para notas personales organizadas, no para artefactos que se
comparten, se usan una vez o se descartan.

Y los visores que ya había usado hasta el momento estaban pensados como
**organizadores** (Obsidian, con su vault, sus backlinks y su grafo) o como
**editores** (escribir, no ver). Faltaba algo **lo más simple posible**: abrir y leer.

De ahí que LightMD sea un **visor**, no un organizador ni un editor:

- **Portable:** un binario autónomo sin runtime ni dependencias; el mismo código
  fuente compila para Linux (Wayland y X11) y Windows, en 64 bits.
- **Ligero:** arranque casi instantáneo y consumo mínimo de memoria.
- **Multiplataforma:** el mismo comportamiento y los mismos atajos en cualquier sistema.
- **Simple:** un fichero a la vez, sin historial, sin base de datos y sin configuración
  obligatoria.

## Funciones

- **Arranque instantáneo** y bajo consumo de memoria en un único binario nativo.
- **Soporte nativo de Wayland, X11 y Windows**: todo el documento se dibuja en un único *framebuffer* sin crear sub-ventanas X11 por tabla o bloque.
- **Apertura robusta:** archivos `.md`, `.markdown`, `.mdown`, `.mkd` y `.txt`, con la codificación detectada automáticamente (UTF-8, UTF-16 con BOM o Latin-1 como último recurso).
- Encabezados con jerarquía tipográfica, listas (ordenadas y no ordenadas), tareas (`[x]` / `[ ]`) **con sangrado jerárquico**, citas con barra lateral —las líneas `>` consecutivas se agrupan y `>>` se anida—, **frontmatter YAML inicial**, ***callouts* de Obsidian** (`> [!info]`, `> [!tip]`, `> [!important]`, `> [!warning]`) y bloques de código multilínea con **ajuste automático de línea**, botón **«Copiar»** (que conserva el texto original y los tabuladores tal cual) y cabecera limpia con el lenguaje cuando está declarado.
- Negrita con **fuente negrita real embebida** en el binario, cursiva, código en línea con pastilla de color, enlaces clicables (locales y web), imágenes y tachado.
- **Enlaces con ancla:** `informe.md#sección` o `#título` abren el documento y desplazan el scroll al encabezado correspondiente.
- **Imágenes como enlaces:** `![alt](ruta)` se muestra como `🖼 [alt]` clicable en lugar de incrustar la textura en el documento.
- **Sintaxis Markdown ampliada:** escapes con `\` para puntuación ASCII (`\*`, `\|`, `` \` ``), cercas de código `~~~` y de cuatro o más acentos graves, encabezados Setext (`Título` + `===` / `---`) y títulos opcionales en enlaces e imágenes (`[guía](doc.md "Guía de uso")`), con destinos entre `<...>` y paréntesis balanceados. El título se muestra como tooltip y no se indexa en la búsqueda.
- **Menú «Opciones»:** registra LightMD como visor por defecto de `.md` o anula el registro desde la propia aplicación, respetando las asociaciones de otros programas. En Linux pide confirmación antes de reemplazar otro visor y nunca borra el lanzador ni el icono; en Windows, si otro visor ya es el predeterminado, indica cómo elegir LightMD en Configuración.
- **Apertura por arrastre:** arrastra un archivo Markdown sobre la ventana (con el aviso «Suelta para abrir»). Si sueltas varios, se abre el primero y se avisa de los ignorados. En Wayland nativo requiere arrancar con `LIGHTMD_BACKEND=x11` (ver nota en «Uso»).
- **Apertura segura de enlaces:** los enlaces a ejecutables o scripts piden confirmación mostrando la ruta canónica («Cancelar» por defecto), solo `http`, `https` y `mailto` se abren sin confirmar y los esquemas peligrosos (`smb:`, `ms-msdt:`, …) se bloquean con aviso. Las rutas percent-encoded (`mi%20informe.md#sección`) resuelven al fichero real.
- **Recarga automática (`--watch` o menú «Opciones»):** pensada para vigilar logs y salidas de herramientas: el visor detecta el cambio en ≤ 1,5 s, conserva la posición de lectura y la búsqueda, y si estabas al final se queda al final (estilo `tail -f`). Sin persistencia: es una opción de sesión.
- **Fluidez con documentos grandes:** solo se maquetan los bloques visibles (virtualización con caché de alturas) y los ficheros de más de 1 MB se cargan en un hilo aparte, con indicador «Cargando…» y cancelación con Esc.
- **Tablas gráficas nativas**: bordes redondeados, cabecera destacada, *zebra striping*, líneas divisorias vectoriales de 1 px, alineación por columna (`:---`, `:---:`, `---:`), formato Markdown inline dentro de las celdas, ajuste multilínea y scroll horizontal por tabla.
- Modo claro y oscuro con autodetección del tema del sistema y cambio en vivo (`Ctrl+D`).
- Búsqueda rápida en el documento con resaltado y desplazamiento automático (`Ctrl+F`).
- Control de zoom (`Ctrl++`, `Ctrl+-`, `Ctrl+0`) y recarga rápida (`F5`).
- Diagnóstico integrado (`--diagnose`, `--debug` y menú **Ayuda → Diagnóstico**); `--diagnose` informa también de si el arrastre de ficheros está disponible en el backend activo.
- **CLI amable:** con varios archivos sólo se abre el primero y se avisa en `stderr`, sin alterar el código de salida.

### Sintaxis Markdown soportada (CommonMark/GFM)

Desde la **0.8.0** el parser es propio y cubre, sin dependencias externas:

| Área | Soportado |
|---|---|
| Referencias | `[texto][id]`, `[texto][]`, `[texto]` y `![alt][id]`, con definiciones `[id]: destino "título"` en cualquier punto del documento (no se muestran). Identificadores sin distinguir mayúsculas ni espacios repetidos; la primera definición gana. |
| Autolinks | `<https://…>`, `<mailto:…>`, `<correo>`, y formas planas `http://`, `https://`, `www.` (se antepone `http://`) y correos. Se recorta la puntuación final y se respetan los paréntesis balanceados. |
| Énfasis | Anidamiento hasta tres niveles (`***x***`, `**a *b* c**`), `*`/`_` con reglas de palabra de CommonMark, tachado con `~~x~~` y `~x~`. |
| Código en línea | Runs de uno o más acentos graves con cierre de la misma longitud. |
| Entidades | Nominales y numéricas conocidas (`&amp;`, `&#233;`, `&#xE9;`); las desconocidas quedan literales. |
| Párrafos | Líneas consecutivas forman un párrafo; dos espacios finales o `\` final producen salto duro. |
| Listas | Multilínea y anidadas, ordenadas con `.` o `)` respetando el número inicial, tareas `[x]`/`[ ]`. |
| Citas y *callouts* | Contienen cualquier bloque (párrafos, listas, encabezados, tablas, código), anidan con `>`/`>>` y reconocen *callouts* de Obsidian (`> [!tipo]` con título opcional o predeterminado) en tema claro y oscuro. |
| Código | Cercas `` ``` ``/`~~~` de longitud variable (con sangría de 0–3 espacios y lenguaje limpio) y bloques indentados con 4 espacios o un tabulador, con ajuste visual de línea y copia fiel. |
| Frontmatter YAML | Bloque inicial delimitado por `---` al comienzo del documento; se presenta como tarjeta compacta de metadatos sin alterar las reglas horizontales sueltas. |
| Tablas | Separador GFM obligatorio —también sin tuberías exteriores (`a \| b` sobre `--- \| ---`) y filas sin tubería como celdas de una columna—, `\|` literal, barras dentro de code spans, formato inline en celdas, alineación por el primer separador. |
| Wikilinks de Obsidian | `[[Nota]]` y `[[Nota\|alias]]` (también `[[Nota#sección]]` y `[[#ancla]]`): enlaces clicables que abren la nota dentro del visor, resueltos contra el directorio del documento (con `.md` implícito). El alias se dibuja e indexa en `Ctrl+F`; una nota inexistente avisa en la barra de estado sin modal. |
| Comentarios de Obsidian | `%%texto%%`: no se dibujan ni se indexan (como en Obsidian); el texto original permanece intacto. Un `%%` sin pareja se muestra literal. |
| Entidades HTML | Lista cerrada y documentada: además de las históricas (`&amp;`, `&#233;`, `&#xE9;`), acentos latinos precompuestos (`&aacute;`, `&ntilde;`, `&uuml;`…), comillas y guiones tipográficos (`&ldquo;`, `&mdash;`…) y separadores (`&zwj;`…). Las desconocidas quedan literales. |
| Notas al pie | `[^id]` y `[^id]: …` con párrafos de continuación, numeración por primera referencia y enlaces de ida/vuelta `↩`. |
| Resaltado | Rust, Python, JavaScript/TypeScript, JSON, TOML, YAML, shell, C/C++, HTML/CSS, SQL, Markdown y **diff/patch** (líneas añadidas en verde, eliminadas en rojo, cabeceras `@@` en gris). |
| HTML | Se muestra como texto literal: nunca se ejecuta ni se interpreta. |

**Diferencias declaradas frente a otras implementaciones:**

- El **HTML** (de bloque y en línea) es siempre texto literal y conserva su contenido; no se descarta.
- Las **listas de tareas son de solo lectura**: `[x]`/`[ ]` se dibujan como `☑`/`☐` y no pueden marcarse ni escriben el archivo.
- Un **tabulador cuenta 2 columnas** (un nivel) en listas y tareas, pero se conserva literal (4 columnas) dentro de bloques de código.
- Las **imágenes** no se incrustan: se muestran como `🖼 [alt]` clicable.
- Los **límites de seguridad** siguen vigentes: 8 MB por archivo, 500 filas de tabla dibujadas, 2.000 coincidencias de búsqueda, zoom `0,7`–`2,0`, 10.000 notas y 10.000 referencias por documento.
- Un **`---` inmediatamente bajo un párrafo** es Setext H2, no regla horizontal; suelto sigue siendo regla.
- Los **encabezados y tablas dentro de una cita** se dibujan con la sangría de la cita; las tablas anidadas conservan sus propios límites.
- Los **wikilinks de Obsidian** se resuelven **localmente**, contra el directorio del documento actual (añadiendo `.md` si falta): LightMD no mantiene un índice global de bóveda.
- Los **comentarios `%%...%%`** se ocultan sólo a nivel inline (dentro de un párrafo, celda o título); las regiones de comentario que abarcan varios bloques no se ocultan.
- La conformidad del parser frente a la especificación oficial CommonMark 0.31.2 se mide de forma reproducible con `cargo test --test commonmark_suite -- --nocapture` (≥ 90 % sobre los casos evaluados; las desviaciones declaradas se listan en la salida).

## Cambio de tecnología en 0.6.0 (Python → Rust)

A partir de la **0.6.0** LightMD se reescribe por completo en **Rust** y
**ya no es compatible con sistemas de 32 bits** (solo 64 bits). Los **binarios
publicados en las releases** son `lightmd-x86_64-linux` y
`lightmd-x86_64-windows.exe`; la arquitectura **`aarch64`** está soportada por
**compilación manual** (`cargo build --release`), sin binario publicado.

**Motivos del cambio:**

- **Estabilidad:** en versiones anteriores (Tkinter), las tablas y bloques se
  renderizaban creando widgets embebidos dentro de un `Text` de Tk. Cada uno
  se traducía en una **sub-ventana X11 real**, lo que provocaba cientos de
  ventanas hijas en Xwayland y, en equipos con gráficas Intel (i915),
  **colgones esporádicos del sistema** por GPU hang (`GPU HANG: in Xwayland`).
  En 0.6.0 todo se dibuja en un único *surface* de `eframe`: es
  **imposible** por construcción crear sub-ventanas X11 por tabla o bloque.
- **Rendimiento:** binario nativo compilado, arranque casi instantáneo y
  consumo de RAM muy inferior a un intérprete de Python + Tkinter.
- **Multiplataforma:** el mismo código compila y funciona en Linux
  (Wayland y X11) y Windows, sin dependencias de runtime.

**Última versión compatible con 32 bits:** la **[`v0.5.0`](https://github.com/calajose/lightmd/releases/tag/v0.5.0)**
en Python + Tkinter. Se mantiene disponible en ese tag para quien la necesite,
sin soporte activo.

## Requisitos de compilación

Solo se necesita el **toolchain de Rust**, que incluye `cargo` (gestor de compilación) y
`rustc` (compilador) >= 1.89. **No hace falta Python ni ningún runtime**: el resultado es
un binario autónomo.

### Linux

Arch / CachyOS:

```bash
sudo pacman -S rust
```

Debian / Ubuntu (o cualquier distro, vía rustup):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
# reinicia la sesión o ejecuta: source "$HOME/.cargo/env"
cargo --version   # debe mostrar >= 1.89
```

### Windows

1. Instala **rustup** desde <https://rustup.rs> (ejecutable `rustup-init.exe`).
2. Durante la instalación, acepta el toolchain predeterminado **MSVC**; este requiere
   también el paquete **«C++ Build Tools»** de Visual Studio (rustup te indica el enlace,
   o se instala desde el instalador de Visual Studio Community con la carga de trabajo
   *«C++ de escritorio con CMake»*). Alternativa ligera: el toolchain **GNU**
   (`rustup default stable-gnu`), que no necesita Visual Studio.
3. Verifica en *Símbolo del sistema* o PowerShell:

```bat
cargo --version
```

En Linux basta con `cargo`; en Windows son `rustup` + el toolchain (MSVC o GNU). En ambos
casos no se necesita nada más para compilar LightMD.

## Instalación en Linux

### Instalar / Actualizar

El instalador compila el binario optimizado (`cargo build --release`), lo instala en `~/.local/share/lightmd/bin/lightmd`, limpia cualquier `venv` antiguo de Python, crea un **symlink en `~/.local/bin/lightmd`** para que el comando `lightmd` funcione desde cualquier terminal y registra el lanzador en el menú de aplicaciones:

```bash
git clone https://github.com/calajose/lightmd.git
cd lightmd
bash scripts/install_linux.sh
```

### Desinstalar

```bash
bash scripts/uninstall_linux.sh
```

## Compilación manual

El binario se compila **en el sistema operativo de destino** (o por cross-compilación, ver
abajo): un `.exe` se genera compilando en Windows, y un binario Linux compilando en Linux.

### Binario para Linux

```bash
git clone https://github.com/calajose/lightmd.git
cd lightmd

# Compilación genérica (funciona en cualquier CPU x86-64)
cargo build --release

# O, recomendado: compilación nativa optimizada para la CPU de esta máquina
# (usa AVX2/etc. cuando la CPU los soporta — máximo rendimiento)
RUSTFLAGS="-C target-cpu=native" cargo build --release

# Resultado: target/release/lightmd  (64 bits, Wayland/X11)
```

`scripts/install_linux.sh` realiza esta compilación **nativa** automáticamente antes de
instalar (`RUSTFLAGS="-C target-cpu=native"`), por lo que el binario instalado siempre
está optimizado para el equipo donde se ejecuta el instalador.

### Binario para Windows

En una máquina Windows (o VM) con rustup + MSVC/GNU instalados:

```bat
git clone https://github.com/calajose/lightmd.git
cd lightmd

rem Compilar en modo release (genérico, funciona en cualquier CPU)
cargo build --release

rem Resultado: target\release\lightmd.exe  (64 bits)
```

O directamente con el **instalador de Windows** (compila con `target-cpu=native`
optimizado para tu CPU, instala en `%LOCALAPPDATA%\lightmd\bin` y crea acceso directo
en el Menú de inicio):

```powershell
git clone https://github.com/calajose/lightmd.git
cd lightmd

powershell -ExecutionPolicy Bypass -File scripts\install_windows.ps1

# Opcional: asociar .md con LightMD para tu usuario
powershell -ExecutionPolicy Bypass -File scripts\install_windows.ps1 -RegisterMd
```

Compilación nativa manual en PowerShell (optimizada para tu CPU):

```powershell
$env:RUSTFLAGS="-C target-cpu=native"; cargo build --release
```

En CMD sería: `set RUSTFLAGS=-C target-cpu=native` y después `cargo build --release`.

> **Nota:** las librerías del sistema de Windows que usa `winit`/`eframe` (user32, gdi32,
> opengl32…) ya vienen con el propio sistema; solo hace falta el toolchain de Rust.

**Desinstalar:**

```powershell
powershell -ExecutionPolicy Bypass -File scripts\uninstall_windows.ps1
```

Elimina `%LOCALAPPDATA%\lightmd`, el acceso directo del Menú de inicio y la clave
de asociación `HKCU:\Software\Classes\LightMD.Markdown` (esta última sólo se
retira si sigue apuntando a LightMD).

### Cross-compilación (opcional)

Compilar el `.exe` desde Linux es posible con `cross` (Docker) o con el target
`x86_64-pc-windows-gnu` + `mingw-w64`, pero lo más sencillo y fiable es compilar
nativamente en cada sistema. En Linux, `bash scripts/install_linux.sh` ya hace
`cargo build --release` con `target-cpu=native` e instala todo por ti.

> **Nota sobre los binarios de la release:** los que publica GitHub Actions compilan para
> la arquitectura mínima `x86-64` para que funcionen en **cualquier** CPU. Si quieres el
> binario más rápido para **tu** equipo, compila en local con
> `RUSTFLAGS="-C target-cpu=native" cargo build --release` (lo hace el instalador).

## Uso

```bash
# Abrir el visor
lightmd

# Abrir un archivo Markdown
lightmd README.md

# Mostrar la versión
lightmd --version

# Informe de diagnóstico del entorno
lightmd --diagnose

# Registrar métricas de render en ~/.local/state/lightmd/lightmd.log
lightmd --debug informe.md

# Vigilar un fichero: recarga automática al cambiarlo (logs, salidas de herramientas)
lightmd --watch informe.md
```

> **Nota sobre `---`:** una línea `---` inmediatamente debajo de un párrafo se
> interpreta como encabezado Setext de nivel 2 (CommonMark). Para una regla
> horizontal, colócala al inicio del documento, tras una línea en blanco o usa
> `- - -`.

> **Nota sobre arrastrar y soltar en Wayland:** `winit 0.30` (la versión que fija
> `eframe 0.31`) no entrega ficheros arrastrados en Wayland nativo. Para usar el
> arrastre en una sesión Wayland, arranca LightMD por X11/XWayland:
>
> ```bash
> LIGHTMD_BACKEND=x11 lightmd informe.md
> ```
>
> En X11 y Windows el arrastre funciona sin configuración. `LIGHTMD_BACKEND`
> solo elige el backend de ventanas; el resto de funciones no cambia. Si no hay
> `DISPLAY` disponible, LightMD avisa y mantiene Wayland.

## Visualización de caracteres y limitaciones conocidas

Desde la **0.8.1** LightMD dibuja con las fuentes incluidas en el propio binario
el texto latino (compuesto y descompuesto), los símbolos tipográficos y
matemáticos, las flechas, los caracteres de caja, el griego, el cirílico y los
emojis monocromos (incluida la fuente **Noto Emoji** completa, de 1512 puntos de
código, en `resources/lightmd-emoji.ttf`). Los selectores de variación como
`U+FE0F` (el de `✈️`) ya no dejan un cuadrado. La codificación se detecta
automáticamente (UTF-8 con y sin BOM, UTF-16 con y sin BOM, y Windows-1252).
Desde la **0.8.2** las secuencias de emoji compuestas (banderas, modificadores
de tono y secuencias unidas) se dibujan con una **única forma simplificada**, y
el texto original se conserva intacto para búsqueda y copia.

El fichero [`tests/fixtures/unicode.md`](./tests/fixtures/unicode.md) reúne una
sección por categoría para comprobarlo en Linux y Windows.

**Limitaciones conocidas:**

- **Math/LaTeX** (`$...$`, `$$...$$`): fuera de alcance por decisión de producto (2027-01-01); se muestra como texto literal.
- **Sintaxis no soportada:** listas de definición (`término` + `: definición`), resaltado `==mark==`, subíndice/superíndice (`H~2~O`, `x^2^`), tablas *grid* de Pandoc, notas al pie inline `^[texto]`, frontmatter TOML (`+++`) y bloques HTML tipo 7 (`<mi-widget>`). Los wikilinks se resuelven localmente (ver «Diferencias declaradas»).

- Escrituras que requieren composición compleja o escritura de derecha a
  izquierda: árabe, hebreo, escrituras índicas y tailandés.
- Emojis en color: se dibujan en monocromo.
- Codificaciones de Asia oriental anteriores a Unicode.
- **CJK** (chino, japonés y coreano): se dibuja con una fuente CJK **del
  sistema** cargada en tiempo de ejecución. Si el equipo no tiene ninguna
  instalada, esos caracteres se muestran como `◻` y el resto del documento se ve
  con normalidad.
- **Secuencias de emoji compuestas** (banderas `🇪🇸`, modificadores de tono
  `👍🏽` y secuencias unidas `👨‍👩‍👧`): se dibujan con una forma **simplificada**
  (una única bandera genérica `🏴`, el emoji base o el primer componente), de
  modo que no comunican el país de la bandera ni el tono de piel. El texto
  original se conserva para búsqueda y copia.
- **Marcas combinadas**: el acento se dibuja a continuación de su letra base, sin
  superponerse.
- Símbolos que no están en las fuentes incluidas (por ejemplo `✘`) se muestran
  con el indicador `◻`.

Ninguno de estos casos produce errores ni cierra la aplicación.

## Ejecutar tests

```bash
cargo test
```

## Licencia y documentación privada

- El código fuente se distribuye bajo la [Licencia MIT](./LICENSE).
- Las fuentes incluidas en el binario conservan su propia licencia: Open Sans
  ([SIL OFL 1.1](./resources/lightmd-bold-OFL.txt)) para la negrita y Noto Emoji
  ([SIL OFL 1.1](./resources/lightmd-emoji-OFL.txt)) para los emojis.
- La licencia se aplica exclusivamente al código fuente y a los materiales incluidos expresamente en la distribución pública del proyecto.
- Las especificaciones internas del proyecto y la documentación privada de desarrollo no se incluyen en la distribución pública y no están cubiertas por esta licencia.

