#!/usr/bin/env bash
# Comprueba las dependencias de desarrollo. No instala nada: solo informa.
set -u

missing=0
APT_PKGS="libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev pkg-config"

ok()   { printf '  [ok]    %s\n' "$1"; }
fail() { printf '  [falta] %s\n          -> %s\n' "$1" "$2"; missing=1; }
warn() { printf '  [aviso] %s\n          -> %s\n' "$1" "$2"; }

echo "Comprobando dependencias..."

if command -v cargo >/dev/null 2>&1; then ok "cargo ($(cargo --version))"
else fail "cargo" "instala Rust con rustup: https://rustup.rs"; fi

if command -v node >/dev/null 2>&1; then
  node_major=$(node -p 'process.versions.node.split(".")[0]')
  if [ "$node_major" -ge 22 ]; then ok "node ($(node --version))"
  else fail "node >= 22 (tienes $(node --version))" "actualiza Node con tu gestor preferido (fnm, nvm, volta...)"; fi
else fail "node >= 22" "instala Node con tu gestor preferido (fnm, nvm, volta...)"; fi

if command -v pnpm >/dev/null 2>&1; then ok "pnpm ($(pnpm --version))"
else fail "pnpm" "corepack enable"; fi

if command -v pkg-config >/dev/null 2>&1; then
  ok "pkg-config"
  if pkg-config --exists webkit2gtk-4.1 libsoup-3.0 javascriptcoregtk-4.1; then
    ok "webkit2gtk-4.1, libsoup-3.0, javascriptcoregtk-4.1"
  else
    fail "webkit2gtk-4.1 / libsoup-3.0 / javascriptcoregtk-4.1" "sudo apt install $APT_PKGS"
  fi
else fail "pkg-config" "sudo apt install $APT_PKGS"; fi

if command -v docker >/dev/null 2>&1; then ok "docker"
else warn "docker (opcional)" "https://docs.docker.com/engine/install/"; fi

if [ "$missing" -ne 0 ]; then
  echo "Faltan dependencias. Instálalas y vuelve a ejecutar este script."
  exit 1
fi
echo "Todo listo."
