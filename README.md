# LightMD Viewer

Visor Markdown ultraligero y nativo construido en **Rust** con **`egui` / `eframe`**.

**Versión actual: [`v0.6.1`](https://github.com/calajose/lightmd/releases/tag/v0.6.1)**
— ver el [CHANGELOG](./CHANGELOG.md) para el detalle de cada entrega.

El **mismo código fuente** compila para Linux (Wayland y X11) y para Windows, ambos en
**64 bits**. Cada sistema produce su propio binario (no existe un ejecutable universal):
`lightmd` (Linux) y `lightmd.exe` (Windows) se generan por separado con `cargo build`.

## Cambio de tecnología en 0.6.0 (Python → Rust)

A partir de la **0.6.0** LightMD se reescribe por completo en **Rust** y
**ya no es compatible con sistemas de 32 bits** (solo 64 bits: `x86_64` y
`aarch64`).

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

## Funciones

- **Arranque instantáneo** y bajo consumo de memoria en un único binario nativo.
- **Soporte nativo de Wayland, X11 y Windows**: todo el documento se dibuja en un único *framebuffer* sin crear sub-ventanas X11 por tabla o bloque.
- Apertura de archivos `.md`, `.markdown`, `.mdown`, `.mkd` y `.txt`.
- Encabezados con jerarquía tipográfica, listas (ordenadas y no ordenadas), tareas (`[x]` / `[ ]`), citas con barra lateral y bloques de código con botón **«Copiar»**.
- Negrita, cursiva, código en línea con pastilla de color, enlaces clicables (locales y web), imágenes y tachado.
- **Tablas gráficas nativas**: bordes redondeados, cabecera destacada, *zebra striping*, líneas divisorias vectoriales de 1 px, alineación por columna (`:---`, `:---:`, `---:`), formato Markdown inline dentro de las celdas, ajuste multilínea y scroll horizontal por tabla.
- Modo claro y oscuro con autodetección del tema del sistema y cambio en vivo (`Ctrl+D`).
- Búsqueda rápida en el documento con resaltado y desplazamiento automático (`Ctrl+F`).
- Control de zoom (`Ctrl++`, `Ctrl+-`, `Ctrl+0`) y recarga rápida (`F5`).
- Diagnóstico integrado (`--diagnose`, `--debug` y menú **Ayuda → Diagnóstico**).

## Requisitos de compilación

Solo se necesita el **toolchain de Rust**, que incluye `cargo` (gestor de compilación) y
`rustc` (compilador) >= 1.80. **No hace falta Python ni ningún runtime**: el resultado es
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
cargo --version   # debe mostrar >= 1.80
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
```

## Ejecutar tests

```bash
cargo test
```

## Licencia y documentación privada

- El código fuente se distribuye bajo la [Licencia MIT](./LICENSE).
- La licencia se aplica exclusivamente al código fuente y a los materiales incluidos expresamente en la distribución pública del proyecto.
- Las especificaciones internas del proyecto y la documentación privada de desarrollo no se incluyen en la distribución pública y no están cubiertas por esta licencia.

