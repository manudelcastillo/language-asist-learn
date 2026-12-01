#!/usr/bin/env bash
# Instala (o actualiza) para el usuario actual un lanzador de LIA que apunta
# al AppImage del repo, con su icono. Sin él, GNOME en Wayland no sabe qué
# icono poner en el dock: lo busca en un .desktop cuyo nombre coincida con el
# app_id de la ventana (`language-asist-learn`).
#
# Uso: scripts/instalar-lanzador.sh [ruta-al-AppImage]
# Para quitarlo: scripts/instalar-lanzador.sh --quitar
set -euo pipefail

APP_ID=language-asist-learn
REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
DESKTOP="$DATA/applications/$APP_ID.desktop"
ICONS="$DATA/icons/hicolor"

refrescar() {
  command -v update-desktop-database >/dev/null && update-desktop-database -q "$DATA/applications" || true
  command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$ICONS" || true
}

if [[ "${1:-}" == "--quitar" ]]; then
  rm -f "$DESKTOP" "$ICONS"/{32x32,128x128,256x256}/apps/$APP_ID.png
  refrescar
  echo "Lanzador quitado."
  exit 0
fi

APPIMAGE="$(realpath "${1:-$REPO/target/release/bundle/appimage/${APP_ID}_0.1.0_amd64.AppImage}")"
[[ -f "$APPIMAGE" ]] || { echo "No encuentro el AppImage: $APPIMAGE (genéralo con: pnpm -C ui tauri build)" >&2; exit 1; }

install -Dm644 "$REPO/src-tauri/icons/32x32.png" "$ICONS/32x32/apps/$APP_ID.png"
install -Dm644 "$REPO/src-tauri/icons/128x128.png" "$ICONS/128x128/apps/$APP_ID.png"
install -Dm644 "$REPO/src-tauri/icons/128x128@2x.png" "$ICONS/256x256/apps/$APP_ID.png"

mkdir -p "$(dirname "$DESKTOP")"
cat > "$DESKTOP" <<DESK
[Desktop Entry]
Type=Application
Name=LIA
GenericName=Learn AI Assist
Comment=Aprende una tecnología con ayuda de la IA
Exec="$APPIMAGE"
Icon=$APP_ID
StartupWMClass=$APP_ID
Terminal=false
Categories=Development;
DESK

refrescar
echo "Lanzador instalado: $DESKTOP → $APPIMAGE"
