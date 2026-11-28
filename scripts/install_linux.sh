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

info "Comprobando requisitos de compilación Rust..."

command -v cargo >/dev/null 2>&1 || {
    error "No se encontró 'cargo' (toolchain de Rust)."
    echo "  Instala Rust desde https://rustup.rs o con tu gestor de paquetes (rust / rustup)."
    exit 1
}

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"

# Limpiar entorno virtual heredado de versiones <= 0.5.0 si existe
if [ -d "$BASE/venv" ]; then
    info "Eliminando entorno virtual Python heredado ($BASE/venv)..."
    rm -rf "$BASE/venv"
fi

info "Compilando binario nativo de LightMD (release, optimizado para esta CPU)..."
(cd "$PROJECT_DIR" && RUSTFLAGS="-C target-cpu=native" cargo build --release)

BUILT_BIN="$PROJECT_DIR/target/release/lightmd"
if [ ! -f "$BUILT_BIN" ]; then
    error "No se encontró el binario compilado en $BUILT_BIN."
    exit 1
fi

install -m 755 "$BUILT_BIN" "$BIN"
info "Binario instalado en $BIN"

SOURCE_ICON="$PROJECT_DIR/resources/lightmd.png"
if [ -f "$SOURCE_ICON" ]; then
    cp "$SOURCE_ICON" "$ICON_DIR/lightmd.png"
    ICON_NAME="lightmd"
    info "Icono copiado a $ICON_DIR/lightmd.png"
else
    ICON_NAME="text-x-markdown"
    warn "No se encontró lightmd.png. Usando icono genérico."
fi

cat > "$DESKTOP_FILE" << DESKTOP_EOF
[Desktop Entry]
Name=LightMD
Comment=Visor Markdown ultraligero en Rust
Exec=$BIN %f
Icon=$ICON_NAME
Terminal=false
Type=Application
Categories=Office;Utility;Viewer;
MimeType=text/markdown;
StartupWMClass=Lightmd
StartupNotify=true
Keywords=markdown;md;text;viewer;
DESKTOP_EOF
chmod 644 "$DESKTOP_FILE"
info "Lanzador creado: $DESKTOP_FILE"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR"
    info "Base de datos de escritorio actualizada."
else
    warn "update-desktop-database no disponible. Ignorando (sigue funcionando)."
fi

echo ""
info "¡Instalación completada! ($("$BIN" --version))"
echo "  Ejecuta:  $BIN"
echo "  O desde el menú de aplicaciones como 'LightMD'."
