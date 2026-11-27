# language-asist-learn

App de escritorio (Tauri 2 + React) para aprender lenguajes de programación, tecnologías
y frameworks internos con ayuda de IA, partiendo de los lenguajes que ya dominas. Guarda tu
perfil de aprendizaje en local y se conecta al proveedor de IA que elijas (Anthropic,
OpenAI o Ollama, este último en modo best-effort). La interfaz está en español e inglés
y por defecto sigue el idioma del sistema.

## Qué hace (hito 2)

El hito 1 dejó la base: perfil, configuración de IA, Home y Ajustes. El hito 2 añade el
aprendizaje:

1. Añade un repositorio local. Se abre siempre en solo lectura.
2. Concede el permiso para ese repositorio.
3. La IA lo explora y detecta tecnologías y dudas, en segundo plano y con progreso en vivo.
4. En la página del repo ves las tecnologías y las dudas; resuelves las dudas.
5. Pulsa "Aprender" en una tecnología: se crea un plan con entre 5 y 12 secciones.
6. El contenido de cada sección se genera, en streaming, al abrirla; puedes regenerarla o
   cancelarla.

También puedes crear un plan a partir de una palabra clave, sin repositorio. Las operaciones
largas siguen al cambiar de pantalla y se pueden cancelar; lo cancelado o fallido se
descarta y se conserva lo anterior.

## Qué se envía a la IA y cuándo

- Antes de dar el permiso, no se envía nada de un repositorio al proveedor de IA.
- Con el permiso concedido, el modelo puede leer cualquier archivo no excluido de esa carpeta
  mediante herramientas de solo lectura (`list_dir`, `read_file`, `search`), confinadas a la
  carpeta: se rechazan `..`, rutas absolutas y enlaces simbólicos que apunten fuera. El
  contenido que lee viaja al proveedor que hayas configurado.
- Exclusiones por defecto, siempre activas además de las tuyas: lo que ignora git, la carpeta
  `.git`, `.env`, `.env.*`, `*.pem`, `*.key`, `id_rsa*`, `id_ed25519*`, `id_ecdsa*`,
  `id_dsa*`, `*.p12`, `*.pfx`, `*.keystore`, `credentials*.json`, `secrets.*`, `*.kdbx`,
  `.netrc`, `.npmrc`, `.pypirc`, los archivos binarios y los de más de 256 KB.
- No se puede añadir como repositorio la raíz del sistema de archivos ni tu carpeta personal
  entera (sus subcarpetas, sí).
- Topes por exploración: 30 pasos de herramienta, 200 KB leídos y 400 000 tokens de entrada
  equivalentes. Con Ollama: 15 pasos y 60 KB. Al llegar a un tope se pide la respuesta final.
- Cada archivo leído queda registrado y es visible en la página del repo.
- El permiso se puede revocar cuando quieras; las tecnologías ya detectadas siguen siendo
  aprendibles, pero no se vuelve a explorar el repo.
- Los modelos sin soporte de herramientas no pueden explorar; en ese caso se ofrecen planes
  solo por palabra clave.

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
cargo fmt --all --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
pnpm -C ui test
pnpm -C ui lint
pnpm -C ui build
```

## Empaquetado

```sh
pnpm -C ui tauri build --bundles deb,appimage
```

Los paquetes quedan en `target/release/bundle/deb/` y `target/release/bundle/appimage/`.

## Dónde se guardan los datos

- Base de datos SQLite: `~/.local/share/language-asist-learn/app.db` (repos, permisos,
  tecnologías, planes, secciones, archivos leídos y uso de IA). Los tests y las pruebas de
  arranque usan un `XDG_DATA_HOME` temporal.
- API keys: solo en el llavero del sistema, servicio `language-asist-learn` y cuenta
  igual al id del proveedor. Nunca en SQLite, ficheros ni logs.

## Estructura

- `crates/learn-core`: núcleo en Rust (`learn_core`), sin dependencias de Tauri: acceso
  confinado al repo (`repo_fs`), exploración con herramientas (`explore`), planes y secciones.
- `src-tauri`: app Tauri; traduce comandos a llamadas del núcleo.
- `ui`: interfaz React + Vite + TypeScript.
- `scripts`: utilidades (`check-deps.sh`).

## Documentación

- Diseño: [docs/superpowers/specs/2026-11-26-language-asist-learn-design.md](docs/superpowers/specs/2026-11-26-language-asist-learn-design.md)
- Diseño del hito 2: [docs/superpowers/specs/2026-11-27-hito-2-aprender-design.md](docs/superpowers/specs/2026-11-27-hito-2-aprender-design.md)
- Plan del hito 1: [docs/superpowers/plans/2026-11-26-hito-1-base.md](docs/superpowers/plans/2026-11-26-hito-1-base.md)
- Plan del hito 2: [docs/superpowers/plans/2026-11-27-hito-2-aprender.md](docs/superpowers/plans/2026-11-27-hito-2-aprender.md)
- Pendientes del hito 2: [docs/superpowers/plans/2026-11-27-hito-2-pendientes.md](docs/superpowers/plans/2026-11-27-hito-2-pendientes.md)
