# language-asist-learn

App de escritorio (Tauri 2 + React) para aprender lenguajes de programación, tecnologías
y frameworks internos con ayuda de IA, partiendo de los lenguajes que ya dominas. Guarda tu
perfil de aprendizaje en local y se conecta al proveedor de IA que elijas (Anthropic,
OpenAI o Ollama, este último en modo best-effort). La interfaz está en español e inglés
y por defecto sigue el idioma del sistema. Este repositorio contiene el hito 1 (base):
perfil, configuración de IA, Home y Ajustes.

## Requisitos

- Rust (stable) y Node ≥ 22 con pnpm.
- Librerías de sistema de Tauri (webkit2gtk-4.1, etc.). Compruébalo con
  `bash scripts/check-deps.sh`; no instala nada, solo indica qué falta.
- Un llavero con Secret Service (gnome-keyring, KWallet, ...) para guardar las API keys.
  Sin llavero la app devuelve un error; no hay alternativa en texto plano.
- Docker: opcional, solo para hitos posteriores.

## Desarrollo

```sh
pnpm -C ui install
pnpm -C ui tauri dev
```

La CLI de Tauri es la dependencia `@tauri-apps/cli` de `ui/`; no hace falta `cargo-tauri`.

## Tests

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
pnpm -C ui test
pnpm -C ui build
```

## Empaquetado

```sh
pnpm -C ui tauri build --bundles deb,appimage
```

Los paquetes quedan en `target/release/bundle/deb/` y `target/release/bundle/appimage/`.

## Dónde se guardan los datos

- Base de datos SQLite: `~/.local/share/language-asist-learn/app.db`.
- API keys: solo en el llavero del sistema, servicio `language-asist-learn` y cuenta
  igual al id del proveedor. Nunca en SQLite, ficheros ni logs.

## Estructura

- `crates/learn-core`: núcleo en Rust (`learn_core`), sin dependencias de Tauri.
- `src-tauri`: app Tauri; traduce comandos a llamadas del núcleo.
- `ui`: interfaz React + Vite + TypeScript.
- `scripts`: utilidades (`check-deps.sh`).

## Documentación

- Diseño: [docs/superpowers/specs/2026-11-26-language-asist-learn-design.md](docs/superpowers/specs/2026-11-26-language-asist-learn-design.md)
- Plan del hito 1: [docs/superpowers/plans/2026-11-26-hito-1-base.md](docs/superpowers/plans/2026-11-26-hito-1-base.md)
