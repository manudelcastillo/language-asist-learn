# language-asist-learn

App de escritorio (Tauri 2 + React) para aprender lenguajes de programación, tecnologías
y frameworks internos con ayuda de IA, partiendo de los lenguajes que ya dominas. Guarda tu
perfil de aprendizaje en local y se conecta al proveedor de IA que elijas (Anthropic,
OpenAI o Ollama, este último en modo best-effort). La interfaz está en español e inglés
y por defecto sigue el idioma del sistema.

## Qué hace (hitos 2 y 3)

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

## Practicar (hito 3)

El hito 3 añade ejercicios: mini-proyectos generados por la IA, verificados y ejecutados en
Docker, con editor en la app, tutor y revisión.

1. En una sección con contenido pulsa "Ir a la práctica" y, en la pantalla de práctica,
   "Practicar": la IA propone tres ejercicios (fácil, media y difícil). La práctica
   recomienda el primero sin superar y muestra tu progreso en el plan.
2. Abre uno y pulsa "Preparar ejercicio". La app genera los archivos y lo construye y verifica
   en Docker (con la solución, los tests pasan; sin ella, fallan). Si falla, lo corrige hasta
   2 veces; después queda como fallido.
3. Edita el código en la app (Monaco) o en tu propio editor: es una carpeta normal.
4. "Ejecutar" lanza el programa y "Comprobar" pasa los tests ocultos; el veredicto es solo
   pasa / no pasa por código de salida.
5. Puedes pedir pistas al tutor, ver la solución, restablecer los archivos (antes se guarda
   una copia en `_copia-<fecha>/`; si moviste o borraste la carpeta, la vuelve a crear con
   el código de partida) y pedir una revisión del código. Hay ejercicios "solo revisión",
   sin tests ni entorno: no se ejecutan; se pide la revisión y se marcan como superados a
   mano.

Los ejercicios sobreviven a regenerar el plan, volver a explorar o quitar su sección.

La app es de una sola instancia: abrirla otra vez enfoca la ventana que ya está abierta. Al
cerrarla se cancelan las operaciones en curso y se eliminan sus contenedores (espera como
mucho unos 5 s si Docker no responde).

## Repasar (hito 4)

El hito 4 cierra el ciclo aprender → practicar → repasar: apuntas lo que no termina de
entrar y la app te lo vuelve a poner delante a su debido tiempo.

1. **"Me cuesta" en una lección:** marca uno o varios conceptos clave de la sección y,
   si quieres, escribe qué no te queda claro. Cada concepto marcado (o tu texto, si solo
   escribes) se apunta como concepto teórico, y la IA le escribe de 1 a 3 tarjetas de
   pregunta y respuesta, una sola vez y en segundo plano.
2. **"Me cuesta" en un ejercicio** (menú "Más", con el ejercicio preparado): lo apunta
   como concepto práctico.
3. **Sugerencias:** sin IA, la app sugiere los ejercicios en los que te has atascado (2
   "Comprobar" con tests fallidos, o una pista pedida). No entran solas en el repaso: las
   aceptas o las descartas en "Mis conceptos".
4. **Repaso de hoy** (`Repaso` en la cabecera, con la cifra de pendientes, y la tarjeta de
   Inicio): un concepto cada vez. Los teóricos muestran la pregunta y, al descubrir la
   respuesta, te calificas con **Otra vez**, **Bien** o **Fácil**. Los prácticos se rehacen
   desde los archivos de partida: "Rehacer ejercicio" hace exactamente lo que
   "Restablecer archivos" (guarda tu código en `_copia-<fecha>/`) y abre el ejercicio con
   un aviso de repaso; con tests, Bien y Fácil se habilitan tras un "Comprobar" superado.
5. **Mis conceptos** (`/repaso/conceptos`): sugerencias, conceptos activos por plan con
   cuándo vuelven y su caja, y los descartados para recuperarlos. Puedes editar el nombre,
   la nota y las tarjetas, reiniciar o borrar.

La programación usa cajas fijas: un concepto nuevo empieza en la caja 0 y toca hoy;
**Bien** lo sube una caja y **Fácil** dos (como mucho la 5); tras subir a la caja 1 a 5
vuelve a los 1, 3, 7, 16 o 35 días. **Otra vez** lo devuelve a la caja 0 para mañana. "Hoy"
es la fecha local del equipo.

## Docker

Los ejercicios necesitan Docker (Engine) instalado, en marcha y accesible para tu usuario
(grupo `docker`). La app lo usa por su API, nunca ejecuta el comando `docker`. Si falta,
está parado o no tienes permiso, las pantallas de ejercicios lo avisan y ofrecen los
comandos de ayuda para tu distribución; el resto de la app sigue funcionando.

## Aislamiento

- No se monta ninguna carpeta del equipo en los contenedores: los archivos entran copiados
  y la salida se lee por la API. No se copian `_solucion/`, `_copia-*/` ni archivos de más
  de 1 MB.
- Tampoco se copian las carpetas de dependencias y de compilación, a cualquier profundidad:
  `node_modules`, `target`, `.venv`, `venv`, `__pycache__`, `.gradle`, `build`, `dist`,
  `.next`, `.turbo`, `.cache`, `.pytest_cache`, `.mypy_cache` y `vendor/bundle` (la imagen
  del entorno ya tiene las dependencias). El explorador las muestra plegadas y atenuadas
  ("no se copia al contenedor"), y no se envían al tutor. Si haces `npm install` en tu
  equipo, no afecta a "Comprobar".
- Nombres prohibidos en la carpeta del ejercicio, a cualquier profundidad y sin distinguir
  mayúsculas: `.git`, `.envrc`, `.husky`, `.vscode`, `.idea` y `.devcontainer` (tus
  herramientas podrían ejecutar lo que contengan al abrir la carpeta). La IA no puede
  generarlos y el editor de la app no los crea.
- Sin red al ejecutar código o tests. Solo la instalación de dependencias tiene red.
- Por contenedor: 2 CPU, 2 GB de memoria, 512 procesos, sin privilegios, sin capacidades
  y con `no-new-privileges`.
- Tiempos: instalación 600 s; tests 120 s por defecto (300 como máximo); "Ejecutar" 60 s. Se
  conservan los últimos 200 KB de salida.
- Imágenes base solo de una lista fija, con etiqueta explícita distinta de `latest`: `node`,
  `python`, `rust`, `golang`, `eclipse-temurin`, `maven`, `gradle`, `ruby`, `php`, `gcc`,
  `elixir`, `denoland/deno`, `oven/bun`, `mcr.microsoft.com/dotnet/sdk`, `swift`, `debian`,
  `alpine` (`ALLOWED_IMAGES` en `crates/learn-core/src/exercise_spec.rs`).
- Todo lo que crea la app lleva la etiqueta `lal=1`.
- Un ejercicio tiene como mucho 20 archivos por lista y 80 KB en total.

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

Ejercicios:

- Para proponer y construir ejercicios se envía la sección y el plan.
- Para las pistas y la revisión se envían el código del ejercicio y la última salida. Los
  tests ocultos nunca se envían para las pistas.

Repaso:

- Las tarjetas de un concepto teórico se piden solo al apuntarlo con "Me cuesta", al
  aceptarlo o al pulsar "Generar tarjetas": nunca al abrir una página ni dos a la vez para
  el mismo concepto. Se envían el nombre y la nota del concepto, el plan y, si existe, la
  sección (título, objetivo y contenido), con un máximo de unos 2 000 tokens de salida.
- Las sugerencias y la programación de los repasos no usan IA.

## Requisitos

- Rust (stable) y Node ≥ 22 con pnpm.
- Librerías de sistema de Tauri (webkit2gtk-4.1, etc.). Compruébalo con
  `bash scripts/check-deps.sh`; no instala nada, solo indica qué falta.
- Un llavero con Secret Service (gnome-keyring, KWallet, ...) para guardar las API keys.
  Sin llavero la app devuelve un error; no hay alternativa en texto plano.
- Docker: necesario para los ejercicios (ver más abajo); el resto de la app funciona sin él.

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

Los tests que usan el Docker real están marcados `#[ignore]` y se ejecutan a mano (usan
`alpine:3.20`, etiquetan todo con `lal=1` y no dejan nada atrás; el de llavero necesita un
llavero desbloqueado):

```sh
cargo test -p learn-core -- --ignored --test-threads=1
```

## Empaquetado

```sh
pnpm -C ui tauri build --bundles deb,appimage
```

Los paquetes quedan en `target/release/bundle/deb/` y `target/release/bundle/appimage/`.

Para lanzar el AppImage con su nombre e icono en el dock (GNOME en Wayland solo los toma de un
lanzador `.desktop`), instala un lanzador de usuario que apunta a él:

```bash
scripts/instalar-lanzador.sh            # o con la ruta de otro AppImage
scripts/instalar-lanzador.sh --quitar
```

## Dónde se guardan los datos

- Base de datos SQLite: `~/.local/share/language-asist-learn/app.db` (repos, permisos,
  tecnologías, planes, secciones, archivos leídos, uso de IA y los conceptos de repaso con
  sus tarjetas e historial). Los tests y las pruebas de
  arranque usan un `XDG_DATA_HOME` temporal.
- Tus ejercicios: `~/language-asist-learn/<plan>/<NN-sección>/<NN-ejercicio>/` (la carpeta
  raíz se cambia en Ajustes). Es tuya: la app nunca la borra; solo la toca en tus ediciones
  y en "Restablecer archivos".
- Tests ocultos, solución y copia del código de partida: en
  `~/.local/share/language-asist-learn/exercises/<id>/`.
- Una imagen local `lal-exercise-<id>` por ejercicio (dependencias ya instaladas), que se
  puede eliminar en Ajustes; después se vuelve a crear con "Reconstruir entorno" en el
  menú "Más" del ejercicio.
- API keys: solo en el llavero del sistema, servicio `language-asist-learn` y cuenta
  igual al id del proveedor. Nunca en SQLite, ficheros ni logs.

## Estructura

- `crates/learn-core`: núcleo en Rust (`learn_core`), sin dependencias de Tauri: acceso
  confinado al repo (`repo_fs`), exploración con herramientas (`explore`), planes y secciones,
  ejercicios (`exercises`, `exercise_spec`, `exercise_fs`), ejecución en Docker (`runner`) y
  repaso (`review`: conceptos, cajas, sugerencias y tarjetas).
- `src-tauri`: app Tauri; traduce comandos a llamadas del núcleo.
- `ui`: interfaz React + Vite + TypeScript.
- `scripts`: utilidades (`check-deps.sh`).

## Documentación

- Diseño: [docs/superpowers/specs/2026-11-26-language-asist-learn-design.md](docs/superpowers/specs/2026-11-26-language-asist-learn-design.md)
- Diseño del hito 2: [docs/superpowers/specs/2026-11-27-hito-2-aprender-design.md](docs/superpowers/specs/2026-11-27-hito-2-aprender-design.md)
- Plan del hito 1: [docs/superpowers/plans/2026-11-26-hito-1-base.md](docs/superpowers/plans/2026-11-26-hito-1-base.md)
- Plan del hito 2: [docs/superpowers/plans/2026-11-27-hito-2-aprender.md](docs/superpowers/plans/2026-11-27-hito-2-aprender.md)
- Diseño del hito 3: [docs/superpowers/specs/2026-11-27-hito-3-practicar-design.md](docs/superpowers/specs/2026-11-27-hito-3-practicar-design.md)
- Plan del hito 3: [docs/superpowers/plans/2026-11-27-hito-3-practicar.md](docs/superpowers/plans/2026-11-27-hito-3-practicar.md)
- Pendientes del hito 3: [docs/superpowers/plans/2026-11-27-hito-3-pendientes.md](docs/superpowers/plans/2026-11-27-hito-3-pendientes.md)
- Pendientes del hito 2: [docs/superpowers/plans/2026-11-27-hito-2-pendientes.md](docs/superpowers/plans/2026-11-27-hito-2-pendientes.md)
- Diseño del hito 4: [docs/superpowers/specs/2026-12-01-hito-4-repasar-design.md](docs/superpowers/specs/2026-12-01-hito-4-repasar-design.md)
- Plan del hito 4: [docs/superpowers/plans/2026-12-01-hito-4-repasar.md](docs/superpowers/plans/2026-12-01-hito-4-repasar.md)
- Pendientes del hito 4: [docs/superpowers/plans/2026-12-01-hito-4-pendientes.md](docs/superpowers/plans/2026-12-01-hito-4-pendientes.md)
