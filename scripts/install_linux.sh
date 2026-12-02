#!/usr/bin/env bash
set -euo pipefail

RED='\033[0;31m'; GREEN='\033[0;32m'; YELLOW='\033[1;33m'; NC='\033[0m'
info()  { echo -e "${GREEN}[INFO]${NC} $*"; }
warn()  { echo -e "${YELLOW}[WARN]${NC} $*"; }
error() { echo -e "${RED}[ERROR]${NC} $*" >&2; }

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"

BASE="$HOME/.local/share/lightmd"
BIN_DIR="$BASE/bin"
BIN="$BIN_DIR/lightmd"
APP_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/256x256/apps"
DESKTOP_FILE="$APP_DIR/lightmd.desktop"
# A-28: punto de entrada en el PATH. `~/.local/bin` va antes que cualquier otra
# ruta, así que aquí sólo puede vivir el binario Rust (nunca el launcher Python).
BIN_LINK_DIR="$HOME/.local/bin"
BIN_LINK="$BIN_LINK_DIR/lightmd"

info "Comprobando requisitos de compilación Rust..."

command -v cargo >/dev/null 2>&1 || {
    error "No se encontró 'cargo' (toolchain de Rust)."
    echo "  Instala Rust desde https://rustup.rs o con tu gestor de paquetes (rust / rustup)."
    exit 1
}

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"

info "Compilando binario nativo de LightMD (release, optimizado para esta CPU)..."
(cd "$PROJECT_DIR" && RUSTFLAGS="-C target-cpu=native" cargo build --release)

BUILT_BIN="$PROJECT_DIR/target/release/lightmd"
if [ ! -f "$BUILT_BIN" ]; then
    error "No se encontró el binario compilado en $BUILT_BIN."
    exit 1
fi

# A-16 / D-07: el venv heredado de las versiones <= 0.5.0 sólo se elimina
# cuando la compilación ha terminado con éxito (antes se borraba antes de
# compilar, sin poder deshacerlo si el build fallaba).
if [ -d "$BASE/venv" ]; then
    info "Eliminando entorno virtual Python heredado ($BASE/venv)..."
    rm -rf "$BASE/venv"
fi

install -m 755 "$BUILT_BIN" "$BIN"
info "Binario instalado en $BIN"

# A-28 / FR-022: garantizar que `lightmd` en el PATH es el binario Rust.
# Se respeta cualquier fichero que no reconozcamos como launcher propio
# (principio V: no se pisa lo que no es nuestro).
mkdir -p "$BIN_LINK_DIR"
if [ -L "$BIN_LINK" ]; then
    ln -sfn "$BIN" "$BIN_LINK"
    info "Symlink de PATH actualizado: $BIN_LINK -> $BIN"
elif [ -e "$BIN_LINK" ]; then
    if grep -q "lightmd\.cli" "$BIN_LINK" 2>/dev/null; then
        rm -f "$BIN_LINK"
        ln -s "$BIN" "$BIN_LINK"
        info "Eliminado launcher Python heredado de v0.5.0; symlink creado: $BIN_LINK"
    else
        warn "Existe $BIN_LINK que no es un launcher de LightMD; se conserva intacto."
    fi
else
    ln -s "$BIN" "$BIN_LINK"
    info "Symlink de PATH creado: $BIN_LINK -> $BIN"
fi

SOURCE_ICON="$PROJECT_DIR/resources/lightmd.png"
if [ -f "$SOURCE_ICON" ]; then
    cp "$SOURCE_ICON" "$ICON_DIR/lightmd.png"
    ICON_NAME="lightmd"
    info "Icono copiado a $ICON_DIR/lightmd.png"
else
    ICON_NAME="text-x-markdown"
    warn "No se encontró lightmd.png. Usando icono genérico."
fi

# A-16 / D-07: `resources/lightmd.desktop` es la plantilla única; este script
# sólo la instancia con la ruta absoluta del binario y el icono elegido.
TEMPLATE="$PROJECT_DIR/resources/lightmd.desktop"
if [ ! -f "$TEMPLATE" ]; then
    error "Falta la plantilla de escritorio: $TEMPLATE"
    exit 1
fi
sed -e "s|^Exec=.*|Exec=$BIN %f|" \
    -e "s|^Icon=.*|Icon=$ICON_NAME|" \
    "$TEMPLATE" > "$DESKTOP_FILE"
chmod 644 "$DESKTOP_FILE"
info "Lanzador creado desde resources/lightmd.desktop: $DESKTOP_FILE"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR"
    info "Base de datos de escritorio actualizada."
else
    warn "update-desktop-database no disponible. Ignorando (sigue funcionando)."
fi

echo ""
info "¡Instalación completada! ($("$BIN" --version))"
echo "  Ejecuta:  lightmd   (vía $BIN_LINK)"
echo "        o:  $BIN"
echo "  O desde el menú de aplicaciones como 'LightMD'."
