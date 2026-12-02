#!/usr/bin/env bash
set -euo pipefail

RED='\033[0;31m'; GREEN='\033[0;32m'; YELLOW='\033[1;33m'; NC='\033[0m'
info()  { echo -e "${GREEN}[INFO]${NC} $*"; }
warn()  { echo -e "${YELLOW}[WARN]${NC} $*"; }
error() { echo -e "${RED}[ERROR]${NC} $*" >&2; }

BASE="$HOME/.local/share/lightmd"
APP_DIR="$HOME/.local/share/applications"
ICON_FILE="$HOME/.local/share/icons/hicolor/256x256/apps/lightmd.png"
DESKTOP_FILE="$APP_DIR/lightmd.desktop"
# A-28 / FR-022: punto de entrada en el PATH creado por install_linux.sh.
BIN_LINK="$HOME/.local/bin/lightmd"

info "Desinstalando LightMD..."

[ ! -d "$BASE" ] && [ ! -f "$DESKTOP_FILE" ] && [ ! -f "$ICON_FILE" ] \
    && [ ! -L "$BIN_LINK" ] && [ ! -e "$BIN_LINK" ] && {
    info "No se encontró ninguna instalación de LightMD. Nada que hacer."
    exit 0
}

if [ -d "$BASE" ]; then
    rm -rf "$BASE"
    info "Eliminado: $BASE"
fi

if [ -f "$DESKTOP_FILE" ]; then
    rm -f "$DESKTOP_FILE"
    info "Eliminado: $DESKTOP_FILE"
fi

if [ -f "$ICON_FILE" ]; then
    rm -f "$ICON_FILE"
    info "Eliminado: $ICON_FILE"
fi

# A-28 / FR-022: sólo se borra el enlace si apunta a nuestra instalación o si
# es el launcher Python heredado de v0.5.0; cualquier otro fichero se conserva.
if [ -L "$BIN_LINK" ]; then
    LINK_TARGET="$(readlink "$BIN_LINK")"
    if [ ! -e "$BIN_LINK" ] || [[ "$LINK_TARGET" == "$BASE"/* ]]; then
        rm -f "$BIN_LINK"
        info "Eliminado: $BIN_LINK"
    else
        warn "Se conserva $BIN_LINK (apunta a $LINK_TARGET, otra instalación)."
    fi
elif [ -e "$BIN_LINK" ] && grep -q "lightmd\.cli" "$BIN_LINK" 2>/dev/null; then
    rm -f "$BIN_LINK"
    info "Eliminado launcher Python heredado de v0.5.0: $BIN_LINK"
elif [ -e "$BIN_LINK" ]; then
    warn "Se conserva $BIN_LINK: no es un launcher de LightMD."
fi

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR"
    info "Base de datos de escritorio actualizada."
fi

info "LightMD ha sido desinstalado."
