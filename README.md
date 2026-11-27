# language-asist-learn

App de escritorio (Tauri 2 + React) para aprender idiomas con ayuda de IA.

## Estructura

- `crates/learn-core`: núcleo en Rust (`learn_core`), sin dependencias de Tauri.
- `src-tauri`: app Tauri (crate `language-asist-learn`), expone el núcleo a la UI.
- `ui`: interfaz React + Vite + TypeScript.

## Requisitos

Rust, Node ≥ 22, pnpm y las librerías de sistema de Tauri (webkit2gtk-4.1, etc.).
Compruébalos con:

```sh
bash scripts/check-deps.sh
```

El script no instala nada; si falta algo, muestra el comando para instalarlo.

## Arrancar

```sh
pnpm -C ui install
pnpm -C ui tauri dev
```

`tauri dev` arranca el servidor de Vite en http://localhost:5173 y abre la ventana de la app.
La CLI de Tauri es la dependencia `@tauri-apps/cli` de `ui/`; no hace falta `cargo install tauri-cli`.

## Tests y build

```sh
cargo test -p learn-core
pnpm -C ui test --run
pnpm -C ui build
cargo build -p language-asist-learn
```
