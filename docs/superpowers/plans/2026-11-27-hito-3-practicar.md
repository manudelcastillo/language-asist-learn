# Hito 3 (Practicar): plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** En cada sección de un plan el usuario pide ejercicios; cada uno es un mini-proyecto con archivos reales en una carpeta suya, que la IA monta y la app verifica en Docker, y que el usuario edita (Monaco), ejecuta, comprueba contra tests ocultos, y sobre el que pide pistas y revisión.

**Architecture:** Tres piezas nuevas en `learn-core`: los archivos del ejercicio (`exercise_fs`, confinado y con escritura), la ejecución en contenedores detrás de un trait (`runner`, con implementación `bollard` y un doble para tests) y los casos de uso (`learn/exercises.rs`) que corren como operaciones en segundo plano del registro existente. `src-tauri` añade comandos de una línea. La UI añade un bloque "Práctica" en la página del plan y una pantalla de ejercicio con explorador, editor, salida y chat.

**Tech Stack:** Lo de los hitos 1 y 2, más `bollard` (API de Docker) y `tar` en el núcleo; `tauri-plugin-opener` en `src-tauri`; `monaco-editor` (empaquetado en local) en la UI.

**Spec:** `docs/superpowers/specs/2026-11-27-hito-3-practicar-design.md` (amplía los diseños de los hitos 1 y 2).

## Global Constraints

- Siguen vigentes las de los hitos 1 y 2: lógica en `crates/learn-core` sin Tauri; comandos de una línea y `async`; `invoke`/`listen` solo en `ui/src/api/tauriClient.ts`; structs camelCase y enums en minúsculas en el IPC; es y en con las mismas claves; IDs UUID v4 y fechas RFC 3339 UTC; operaciones largas en segundo plano por `App::start_operation`, cancelables, que no persisten nada si fallan o se cancelan; uso de IA registrado por operación; nada se carga de la red en la UI (CSP).
- Docker se usa por su API (`bollard`), nunca invocando el comando `docker`.
- Ningún contenedor monta carpetas del equipo: los archivos entran copiados (tar) y la salida se lee por la API.
- Ejecución de código y tests **sin red** (`network_mode: none`). Solo la instalación de dependencias tiene red.
- Límites por contenedor: 2 CPU, 2 GB de memoria (sin swap adicional), 512 procesos, sin privilegios, todas las capacidades retiradas, `no-new-privileges`. Tiempos: instalación 600 s; tests `timeoutSeconds` (120 por defecto, 300 máximo); "Ejecutar" 60 s. Salida conservada: los últimos 200 KB.
- Todo contenedor e imagen creados por la app llevan la etiqueta `lal=1`; las imágenes de entorno se llaman `lal-exercise-<id>`.
- Imagen base solo de esta lista, con etiqueta explícita distinta de `latest`: `node`, `python`, `rust`, `golang`, `eclipse-temurin`, `maven`, `gradle`, `ruby`, `php`, `gcc`, `elixir`, `denoland/deno`, `oven/bun`, `mcr.microsoft.com/dotnet/sdk`, `swift`, `debian`, `alpine`.
- Especificación de un ejercicio: como mucho 30 archivos por lista y 200 KB en total; rutas relativas con `/`, sin `..`, sin rutas absolutas ni componentes vacíos; ningún archivo de test coincide con uno de partida.
- Verificación de un ejercicio `tested`: con la solución, `testCommand` sale con 0; sin ella, con distinto de 0. Hasta 2 correcciones; después, estado `failed`.
- Carpeta de trabajo por defecto `~/language-asist-learn/`; estructura `<plan>/<NN-sección>/<NN-ejercicio>/`. Tests ocultos, solución y copia del código de partida en `~/.local/share/language-asist-learn/exercises/<id>/`.
- **La app nunca borra ni sobrescribe la carpeta de trabajo del usuario** salvo en las acciones explícitas "Restablecer archivos" (que antes hace copia en `_copia-<fecha>/`) y las de edición del propio usuario.
- Al contenedor no se copian `_solucion/`, `_copia-*/` ni archivos de más de 1 MB.
- El veredicto de "Comprobar" es pasa / no pasa por código de salida.
- Los ejercicios sobreviven a regenerar el plan, volver a explorar o quitar su sección (`section_id` pasa a nulo).

## Review Focus

1. **Escape de la carpeta del ejercicio al escribir.** Rutas dadas por la IA o por la UI como `../../.bashrc`, `/etc/x`, `a//b`, o un enlace simbólico dentro de la carpeta que apunta fuera (crear, escribir, renombrar o borrar a través de él). Se espera error y ningún cambio fuera de la carpeta. Tests en Task 2.
2. **Aislamiento real del contenedor.** Un comando que intenta salir a la red falla; uno que agota memoria o lanza procesos sin fin es detenido; uno que no termina se corta al tiempo límite; en todos los casos el contenedor desaparece. Tests contra Docker real en Task 3.
3. **Especificación hostil o basura de la IA.** Imagen fuera de la lista (`evil/img:1`, `node`, `node:latest`), 500 archivos, un archivo de 5 MB, test con la misma ruta que un archivo de partida, comando vacío. Se espera rechazo antes de ejecutar nada y petición de corrección. Tests en Tasks 4 y 6.
4. **Pérdida de trabajo del usuario.** Preparar un ejercicio cuya carpeta ya existe no la pisa (sufijo); "Restablecer" deja copia; borrar el ejercicio o el plan no toca la carpeta; un archivo abierto que cambia en disco con cambios sin guardar pregunta antes de recargar. Tests en Tasks 2, 9 y 14.
5. **Contenedores e imágenes huérfanos.** Cancelar a mitad, un fallo o cerrar la app no dejan contenedores `lal=1` vivos; borrar un ejercicio borra su imagen. Tests en Tasks 3, 7 y 9.

---

## Estructura de ficheros

```
crates/learn-core/src/store/migrations/0003_exercises.sql
crates/learn-core/src/exercises.rs        tipos y ExerciseRepo (ejercicios, intentos, mensajes, revisiones)
crates/learn-core/src/exercise_fs.rs      carpeta del ejercicio: nombres, árbol, leer/escribir confinado, copias
crates/learn-core/src/exercise_spec.rs    ExerciseSpec (lo que entrega la IA), validación, lista de imágenes
crates/learn-core/src/runner/mod.rs       trait ContainerRuntime, tipos, DockerStatus y ayuda de instalación
crates/learn-core/src/runner/docker.rs    implementación con bollard
crates/learn-core/src/runner/fake.rs      doble para tests (feature test-util)
crates/learn-core/src/learn/exercises.rs  proponer, preparar y verificar, ejecutar, comprobar
crates/learn-core/src/learn/tutor.rs      pistas y revisión (streaming)
crates/learn-core/src/prompts/exercise_*.md, hint_*.md, review_*.md
src-tauri/src/commands.rs                 comandos nuevos
ui/src/api/*                              tipos, cliente, fake
ui/src/components/{DockerGate,PracticeBlock,CodeEditor,FileTree,OutputPanel,TutorChat}.tsx
ui/src/pages/ExercisePage.tsx
```

---

### Task 1: Migración y datos de ejercicios

**Files:**
- Create: `crates/learn-core/src/store/migrations/0003_exercises.sql`, `crates/learn-core/src/exercises.rs`
- Modify: `store/mod.rs`, `lib.rs`, `settings.rs`, `paths.rs`
- Test: `crates/learn-core/tests/exercises.rs`, `tests/settings.rs`, `tests/store.rs`

**Interfaces:**
- Produces:
  - Tablas:
    - `exercises(id, learning_id → learnings ON DELETE CASCADE, section_id NULL → sections ON DELETE SET NULL, position INTEGER, title, goal, difficulty, status, kind NULL, note NULL, statement NULL, image NULL, workdir NULL, install_command NULL, test_command NULL, run_command NULL, timeout_seconds INTEGER NULL, workspace_path NULL, env_ready INTEGER NOT NULL DEFAULT 0, solution_revealed INTEGER NOT NULL DEFAULT 0, created_at, updated_at)`
    - `exercise_attempts(id, exercise_id → exercises ON DELETE CASCADE, kind, passed INTEGER NULL, exit_code INTEGER NULL, timed_out INTEGER NOT NULL, duration_ms INTEGER NOT NULL, output TEXT NOT NULL, created_at)`
    - `exercise_messages(id, exercise_id → exercises ON DELETE CASCADE, role, content, created_at)`
    - `exercise_reviews(id, exercise_id → exercises ON DELETE CASCADE, content, created_at)`
  - `enum Difficulty { Easy, Medium, Hard }`, `enum ExerciseStatus { Outlined, Ready, Passed, Failed }`, `enum ExerciseKind { Tested, ReviewOnly }`, `enum AttemptKind { Run, Check }`, `enum MessageRole { User, Assistant }` (minúsculas; `ReviewOnly` → `"reviewOnly"`; desconocidos → `Medium`, `Outlined`, `Tested`).
  - `Exercise { id, learning_id, section_id: Option<Uuid>, position: u32, title, goal, difficulty, status, kind: Option<ExerciseKind>, note: Option<String>, statement: Option<String>, can_run: bool (hay `run_command`), workspace_path: Option<String>, env_ready: bool, solution_revealed: bool, updated_at }` (camelCase).
  - `ExerciseEnv { image, workdir, install_command: Option<String>, test_command: Option<String>, run_command: Option<String>, timeout_seconds: u32 }` (interno, no va al IPC).
  - `Attempt { id, kind, passed: Option<bool>, exit_code: Option<i64>, timed_out: bool, duration_ms: u64, output: String, created_at }`, `ChatMessage { id, role, content, created_at }`, `Review { id, content, created_at }`.
  - `ExerciseDetail { exercise (aplanado), attempts: Vec<Attempt> (los 20 últimos, recientes primero), messages: Vec<ChatMessage> (por fecha), review: Option<Review> (la última) }`.
  - `OutlineDraft { title, goal, difficulty }`.
  - `ExerciseRepo::{add_outlines(store, learning_id, section_id, Vec<OutlineDraft>) -> Result<Vec<Exercise>>` (posiciones a continuación de las que ya tenga esa sección)`, get, detail, env(store, id) -> Result<ExerciseEnv>` (`InvalidInput` si aún no está preparado)`, list_for_learning(store, learning_id) -> Result<Vec<Exercise>>` (por sección y posición; sin sección al final)`, set_prepared(tx, id, PreparedExercise { kind, note, statement, env, workspace_path }) ` (estado `Ready`, `env_ready` según el tipo)`, set_failed(store, id, note), set_status(store, id, ExerciseStatus), set_env_ready(store, id, bool), set_solution_revealed(store, id), add_attempt(store, exercise_id, NewAttempt) -> Result<Attempt>` (un `Check` que pasa pone el estado en `Passed`)`, add_message, add_review, delete(store, id)}`.
  - `AppSettings.workspace_dir: Option<String>` (`#[serde(default)]`) y `fn effective_workspace_dir(&self) -> PathBuf` (`~/language-asist-learn` si no hay valor; `~` se expande).
  - `AppPaths::exercise_data_dir(&self, exercise_id: Uuid) -> PathBuf` (`<data_dir>/exercises/<id>`).

- [ ] **Step 1: Tests.** `migration_0003_creates_tables`; `add_outlines_numbers_after_existing`; `detail_roundtrip_with_attempts_messages_review` (21 intentos → devuelve 20, el más reciente primero); `passing_check_marks_passed`; `failing_check_keeps_ready`; `run_attempt_never_changes_status`; `env_before_prepared_is_invalid_input`; `deleting_section_keeps_exercise_without_section` (borra la fila de `sections` → `section_id` nulo); `deleting_learning_cascades`; `list_for_learning_orders_orphans_last`; `unknown_enum_values_fall_back`; `effective_workspace_dir_default_and_tilde`; `settings_without_workspace_dir_still_load`.
- [ ] **Step 2:** `cargo test -p learn-core --test exercises --test settings --test store` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test -p learn-core`, clippy y fmt limpios.
- [ ] **Step 5: Commit** `feat(core): datos de ejercicios y migración del hito 3`.

### Task 2: Archivos del ejercicio (`exercise_fs`)

**Files:**
- Create: `crates/learn-core/src/exercise_fs.rs`
- Test: `crates/learn-core/tests/exercise_fs.rs`

**Interfaces:**
- Produces:
  - Constantes `MAX_EDIT_BYTES = 1024 * 1024`, `SOLUTION_DIR = "_solucion"`, `BACKUP_PREFIX = "_copia-"`.
  - `fn slug(text: &str) -> String`: minúsculas, sin acentos, lo que no sea `[a-z0-9]` → `-`, sin guiones repetidos ni en los extremos, 60 caracteres como mucho; vacío → `"ejercicio"`.
  - `fn exercise_dir(root: &Path, plan: &str, section_position: u32, section_title: &str, exercise_position: u32, exercise_title: &str) -> PathBuf` → `<root>/<slug(plan)>/<NN>-<slug(sección)>/<NN>-<slug(ejercicio)>` (NN con dos cifras; sin sección, `00-sin-seccion`).
  - `fn create_unique_dir(wanted: &Path) -> Result<PathBuf>`: crea la carpeta; si ya existe, prueba `-2`, `-3`… Nunca reutiliza una existente.
  - `FileSpec { path: String, content: String }`.
  - `ExerciseFiles::new(workspace: PathBuf, internal: PathBuf)` (rutas ya existentes; `workspace` canonicalizada).
  - `init(&self, statement: &str, starter: &[FileSpec], tests: &[FileSpec], solution: &[FileSpec]) -> Result<()>`: escribe `README.md` y los archivos de partida en `workspace`; y en `internal`, `starter/`, `tests/` y `solution/`.
  - `tree(&self) -> Result<Vec<FileNode { path, kind: NodeKind (File | Dir), size: Option<u64> }>>` (recursivo, ordenado, sin seguir enlaces; como mucho 2 000 nodos).
  - `read(&self, rel: &str) -> Result<FileContent { path, text, modified_at }, FsError>`, `write(&self, rel, text: &str) -> Result<FileContent, FsError>` (crea carpetas intermedias), `create_dir(&self, rel)`, `rename(&self, from, to)` (no pisa un destino existente), `delete(&self, rel)` (archivo o carpeta entera).
  - `enum FsError { OutsideWorkspace, NotFound, AlreadyExists, NotAFile, Binary, TooLarge, InvalidPath }` → `Error::InvalidInput`/`NotFound` con mensaje claro.
  - `run_files(&self) -> Result<Vec<RunFile { path, bytes }>>`: los archivos de `workspace` salvo `_solucion/`, `_copia-*/` y los de más de 1 MB.
  - `check_files(&self) -> Result<CheckFiles { files: Vec<RunFile>, shadowed: Vec<String> }>`: `run_files` con los tests ocultos encima; `shadowed` son las rutas del usuario que coinciden con un test.
  - `verify_files(&self, with_solution: bool) -> Result<Vec<RunFile>>`: `internal/starter` (+ `internal/solution` encima si procede) + `internal/tests`.
  - `reset(&self) -> Result<String>`: mueve el contenido actual de `workspace` (salvo `_solucion/` y copias anteriores) a `_copia-<AAAAMMDD-HHMMSS>/`, restaura `README.md` y el código de partida, y devuelve el nombre de la copia.
  - `reveal_solution(&self) -> Result<()>`: copia `internal/solution` a `workspace/_solucion/`.
  - `remove_internal(&self) -> Result<()>`: borra solo `internal`.
- Confinamiento, como en `repo_fs` pero con escritura: rechazo léxico de absolutas, `..` y componentes vacíos; después se resuelve el **padre** existente más profundo y debe quedar dentro de `workspace`; no se escribe, renombra ni borra a través de un enlace simbólico (ni como destino ni como componente intermedio).

- [ ] **Step 1: Tests.**
  - `slug_examples` (`"Anatomía de una story (CSF)"` → `anatomia-de-una-story-csf`; `"¿¡!?"` → `ejercicio`; 200 caracteres → 60, sin guion final).
  - `exercise_dir_layout`; `exercise_dir_without_section`.
  - **(Review Focus 4)** `create_unique_dir_never_reuses` (existente con un archivo dentro → se crea `-2` y el archivo sigue intacto).
  - `init_writes_workspace_and_internal`; `tree_lists_nested_sorted`.
  - `write_then_read_roundtrip`; `write_creates_parent_dirs`; `read_binary_is_rejected`; `read_over_1mb_is_rejected`; `rename_does_not_overwrite`; `delete_dir_recursive`.
  - **(Review Focus 1)** `write_rejects_parent_escape` (`../x`, `a/../../x`, `/abs`, `a//b`, `""`); `write_through_symlinked_dir_is_rejected` (enlace `out -> /tmp/fuera`, escribir `out/x`: error y nada creado fuera); `write_to_symlink_file_is_rejected`; `rename_to_outside_is_rejected`; `delete_symlink_removes_link_not_target`; `tree_does_not_follow_symlinks`.
  - `run_files_skip_solution_backups_and_big_files`.
  - `check_files_tests_win_and_report_shadowed`.
  - `verify_files_with_and_without_solution`.
  - **(Review Focus 4)** `reset_backs_up_then_restores` (el trabajo del usuario está entero en `_copia-…/` y el código de partida vuelve); `reset_twice_keeps_both_backups`; `reveal_solution_copies_without_touching_user_files`; `remove_internal_leaves_workspace`.
- [ ] **Step 2:** `cargo test -p learn-core --test exercise_fs` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** tests, clippy y fmt limpios.
- [ ] **Step 5: Commit** `feat(core): carpeta del ejercicio con escritura confinada y copias`.

### Task 3: Ejecución en contenedores

**Files:**
- Create: `crates/learn-core/src/runner/{mod.rs,docker.rs,fake.rs}`
- Test: unit en `runner/mod.rs`; `crates/learn-core/tests/runner_docker.rs` (`#[ignore]`, contra Docker real)

**Interfaces:**
- Produces (en `runner/mod.rs`):
  - `enum DockerStatus { NotInstalled, NotRunning, PermissionDenied, Ready { version: String } }`, serializado `{"state": "notInstalled" | "notRunning" | "permissionDenied" | "ready", "version"?}`.
  - `DockerReport { status (aplanado), commands: Vec<String> }` y `fn help_commands(status: &DockerStatus, os_release: &str) -> Vec<String>`:
    - `NotInstalled`: según `ID`/`ID_LIKE` — debian/ubuntu `sudo apt install -y docker.io`; fedora/rhel `sudo dnf install -y docker`; arch `sudo pacman -S --needed docker`; suse `sudo zypper install -y docker`; otro: lista vacía (la UI enlaza a la guía oficial como texto). Siempre seguido de `sudo systemctl enable --now docker` y `sudo usermod -aG docker $USER`.
    - `NotRunning`: `sudo systemctl enable --now docker`.
    - `PermissionDenied`: `sudo usermod -aG docker $USER`.
    - `Ready`: vacío.
  - `Limits { cpus: f64, memory_bytes: u64, pids: i64 }` con `Limits::default()` = 2 / 2 GB / 512.
  - `RunFile { path: String, bytes: Vec<u8> }` (el de Task 2; se define aquí y `exercise_fs` lo usa).
  - `BuildEnv { base_image, tag, workdir, files: Vec<RunFile>, install_command: Option<String>, timeout: Duration }`.
  - `RunRequest { image, workdir, files: Vec<RunFile>, command: String, timeout: Duration }`.
  - `RunOutput { exit_code: Option<i64>, output: String, duration_ms: u64, timed_out: bool }` (`output` = stdout y stderr mezclados, últimos 200 KB).
  - `enum RunnerError { Unavailable(DockerStatus), ImageNotFound(String), Cancelled, Docker(String) }` → `Error` (nuevos kinds `dockerUnavailable` y `docker`).
  - `PullProgress { image: String, percent: Option<u8> }`.
  - `#[async_trait] trait ContainerRuntime: Send + Sync`:
    - `async fn status(&self) -> DockerStatus`
    - `async fn ensure_image(&self, image: &str, cancel: &CancellationToken, on_progress: &(dyn Fn(PullProgress) + Send + Sync)) -> Result<(), RunnerError>`
    - `async fn build_env(&self, req: BuildEnv, cancel: &CancellationToken) -> Result<RunOutput, RunnerError>`: contenedor de `base_image` **con red**, copia `files` a `workdir`, ejecuta `install_command` (si hay) con `sh -c`; si sale con 0 (o no hay comando) guarda el contenedor como imagen `tag` con etiqueta `lal=1`. Devuelve la salida; con código distinto de 0 no crea imagen.
    - `async fn run(&self, req: RunRequest, cancel: &CancellationToken) -> Result<RunOutput, RunnerError>`: contenedor de `image` **sin red**, copia `files`, ejecuta `command` con `sh -c`.
    - `async fn remove_image(&self, tag: &str) -> Result<(), RunnerError>` (inexistente = ok)
    - `async fn env_images(&self) -> Result<Vec<EnvImage { tag, size_bytes }>, RunnerError>` (las `lal-exercise-*`)
    - `async fn sweep(&self) -> Result<u32, RunnerError>`: elimina contenedores con etiqueta `lal=1` que hayan quedado; devuelve cuántos.
  - `DockerRuntime::connect() -> DockerRuntime` (socket local por defecto, respetando `DOCKER_HOST`; no falla al construir: el estado se averigua en `status`).
  - `FakeRuntime` (feature `test-util`): guion de resultados por orden de llamada, registro de las peticiones recibidas, estado configurable.
- Reglas de la implementación real: todo contenedor se crea con los límites de Global Constraints, `lal=1`, y se elimina siempre al terminar (éxito, error, tiempo agotado o cancelación), con eliminación forzada. Al agotar el tiempo: `timed_out: true`, `exit_code: None`. Los archivos se suben como un tar en memoria.

- [ ] **Step 1: Tests unitarios.** `help_commands_by_distro` (os-release de Ubuntu, Fedora, Arch, openSUSE y uno desconocido); `help_for_not_running_and_permission`; `docker_status_json_shape`; `limits_default`; `fake_runtime_records_requests_in_order`.
- [ ] **Step 2: Tests contra Docker real** (`#[ignore]`; usan `alpine:3.20`; cada test limpia lo suyo).
  - `status_is_ready`; `ensure_image_pulls_alpine`.
  - `run_echo_captures_output_and_exit_code`; `run_sees_uploaded_files` (`cat` de un archivo subido); `run_nonzero_exit_code`.
  - **(Review Focus 2)** `run_has_no_network` (`wget -T 3 -q -O- http://1.1.1.1` sale con código distinto de 0); `run_times_out_and_container_is_gone` (`sleep 30` con 2 s → `timed_out`, y no queda contenedor `lal=1`); `memory_hog_is_killed` (reserva más de 2 GB → no sale con 0); `fork_bomb_is_contained` (no cuelga el test; termina en menos de 30 s).
  - **(Review Focus 5)** `cancel_removes_container`; `sweep_removes_leftovers` (crea a mano un contenedor `lal=1` parado y otro en marcha).
  - `build_env_commits_image_and_run_uses_it` (instala creando un archivo en `/opt/marca`; un `run` posterior lo ve; `env_images` la lista; `remove_image` la quita).
  - `build_env_failed_install_creates_no_image`.
  - `build_env_has_network`: `wget -q -O- http://example.com` (si la máquina no tiene red, el test lo detecta antes y se salta con un mensaje).
  - `output_is_capped_to_last_200kb`.
- [ ] **Step 3:** los unitarios fallan; `cargo test -p learn-core --test runner_docker -- --ignored` falla.
- [ ] **Step 4: Implementar.**
- [ ] **Step 5:** `cargo test -p learn-core`, y los de Docker con `-- --ignored`, en verde; clippy y fmt limpios. Anota en el informe la salida de los tests de Docker.
- [ ] **Step 6: Commit** `feat(core): ejecución aislada en contenedores con bollard`.

### Task 4: Especificación del ejercicio y propuesta de ejercicios

**Files:**
- Create: `crates/learn-core/src/exercise_spec.rs`, `crates/learn-core/src/learn/exercises.rs`, `crates/learn-core/src/prompts/exercise_outline_{system,task}.md`
- Modify: `learn/mod.rs`, `app.rs`, `lib.rs`
- Test: unit en `exercise_spec.rs`; `crates/learn-core/tests/exercise_outline.rs`

**Interfaces:**
- Consumes: Tasks 1 y 2 (`FileSpec`), `complete_json`, `AiContext`.
- Produces:
  - `pub const ALLOWED_IMAGES: &[&str]` (los repositorios de Global Constraints) y `fn validate_image(image: &str) -> Result<(), String>`: forma `repositorio:etiqueta`, repositorio exactamente uno de la lista, etiqueta no vacía, distinta de `latest`, solo `[A-Za-z0-9_.-]`; sin registro alternativo ni digest.
  - `ExerciseSpec { statement, kind: ExerciseKind, review_only_reason: Option<String>, image: Option<String>, workdir: Option<String>, install_command: Option<String>, test_command: Option<String>, run_command: Option<String>, timeout_seconds: Option<u32>, starter_files: Vec<FileSpec>, test_files: Vec<FileSpec>, solution_files: Vec<FileSpec> }` (camelCase) y `fn exercise_schema() -> Value`.
  - `fn validate_spec(spec: &ExerciseSpec) -> Result<(), Vec<String>>` (todos los problemas, en frases que se le pueden devolver a la IA):
    - enunciado no vacío; al menos un archivo de partida;
    - listas de 30 archivos como mucho y 200 KB en total;
    - rutas válidas (Global Constraints), sin duplicados dentro de una lista, y que no empiecen por `_solucion/` ni `_copia-`;
    - ningún test coincide con un archivo de partida; cada archivo de solución coincide con uno de partida o es nuevo, pero no con un test;
    - `tested`: imagen válida, `testCommand` no vacío, al menos un test y al menos un archivo de solución; `timeoutSeconds` entre 1 y 300;
    - `reviewOnly`: motivo no vacío; se ignoran imagen y comandos.
  - `fn env_from_spec(spec: &ExerciseSpec) -> ExerciseEnv` (`workdir` `/work` por defecto, que debe ser absoluta; tiempo 120 por defecto).
  - `fn outline_schema() -> Value` (exactamente 3 ejercicios: `title`, `goal`, `difficulty`).
  - `App::propose_exercises(section_id: Uuid) -> Result<Vec<Exercise>>` (async, espera a la IA): exige que la sección tenga contenido (`InvalidInput` si no); pide 3 ejercicios de dificultad creciente; los guarda con `add_outlines`; registra el uso (`operation = "exercises"`). Si la IA devuelve un número distinto de 3: menos de 1 → `InvalidResponse`; más de 3 → los 3 primeros.
  - El prompt lleva: perfil, idioma del plan, tecnología, título/objetivo/conceptos y contenido de la sección, los títulos de los ejercicios que ya tiene esa sección (para no repetir) y las notas del repo si existen. Pide ejercicios prácticos, autocontenidos, que se puedan comprobar con tests en un contenedor sin red.

- [ ] **Step 1: Tests.**
  - **(Review Focus 3)** `validate_image_cases`: válidas `node:22-alpine`, `python:3.13`, `mcr.microsoft.com/dotnet/sdk:9.0`, `denoland/deno:2.1.4`; inválidas `node`, `node:latest`, `evil/img:1`, `docker.io/library/node:22`, `node:22@sha256:abc`, `node:`, `NODE:22`, `node:22 --privileged`.
  - `valid_tested_spec_passes`; `valid_review_only_spec_passes`.
  - **(Review Focus 3)** `spec_rejects_too_many_files` (31); `spec_rejects_oversize` (un archivo de 5 MB); `spec_rejects_bad_paths` (`../x`, `/abs`, `a//b`, `_solucion/x`); `spec_rejects_test_shadowing_starter`; `spec_rejects_empty_test_command`; `spec_rejects_tested_without_tests_or_solution`; `spec_rejects_timeout_out_of_range`; `spec_rejects_relative_workdir`; `spec_reports_all_problems_at_once`.
  - `propose_requires_section_content`; `propose_saves_three_outlines` (wiremock); `propose_cuts_extra_and_rejects_empty`; `propose_twice_numbers_after_existing_and_sends_existing_titles`; `propose_records_usage`.
- [ ] **Step 2:** tests fallan.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** tests, clippy y fmt limpios.
- [ ] **Step 5: Commit** `feat(core): especificación de ejercicios y propuesta por sección`.

### Task 5: Operaciones y eventos para ejercicios

**Files:**
- Modify: `crates/learn-core/src/ops.rs`, `app.rs`, `tests/ops.rs`, `tests/ipc_contract.rs`
- Test: `crates/learn-core/tests/ops.rs`

**Interfaces:**
- Produces:
  - `OperationKind` gana `Prepare`, `Run`, `Check`, `Hint`, `Review` (minúsculas).
  - `OperationTarget` y `Operation` ganan `exercise_id: Option<Uuid>` (clave `exerciseId`).
  - `enum OperationStage { Generating, PullingImage, Installing, Verifying, Repairing, Running }` (camelCase: `pullingImage`…) y `Operation.stage: Option<OperationStage>`, `Operation.percent: Option<u8>`.
  - `Operations::set_stage(&self, id, stage: OperationStage, percent: Option<u8>)` (emite).
  - `AppEvent::TextDelta { operation_id: Uuid, delta: String }` (`{"type":"textDelta",…}`) y `Operations::text_delta(&self, id, &str)`.
  - Regla de exclusión: sobre un mismo ejercicio solo puede haber una operación en curso de entre `Prepare`, `Run` y `Check` (la segunda se rechaza con `InvalidInput`); `Hint` y `Review` solo se excluyen consigo mismas. Se expresa en `Operations::start` como una clase de exclusión por `kind`.
  - `App` gana el runtime de contenedores: `App::with_runtime(store, secrets, sink, runtime: Arc<dyn ContainerRuntime>, paths: AppPaths)`. `App::new` y `with_events` siguen existiendo y usan `DockerRuntime::connect()` y `AppPaths::for_user()`.
  - Las claves JSON existentes de `Operation` no cambian.

- [ ] **Step 1: Tests.** `new_kinds_serialize_lowercase`; `stage_and_percent_are_emitted`; `text_delta_event_shape`; `prepare_run_check_exclude_each_other_per_exercise`; `hint_does_not_block_check`; `two_hints_same_exercise_are_rejected`; `different_exercises_do_not_block`; el contrato IPC fija `exerciseId`, `stage`, `percent` y `textDelta`.
- [ ] **Step 2:** tests fallan.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test --workspace`, clippy y fmt limpios.
- [ ] **Step 5: Commit** `feat(core): operaciones y eventos de ejercicios`.

### Task 6: Preparar y verificar un ejercicio

**Files:**
- Create: `crates/learn-core/src/prompts/exercise_{system,task,repair}.md`
- Modify: `crates/learn-core/src/learn/exercises.rs`, `app.rs`
- Test: `crates/learn-core/tests/exercise_prepare.rs`

**Interfaces:**
- Consumes: Tasks 1 a 5; `FakeRuntime` en los tests.
- Produces `App::start_exercise(exercise_id: Uuid) -> Result<Uuid>` (operación `Prepare`):
  - Antes de registrar: el ejercicio existe y está en `Outlined` o `Failed` (en `Ready`/`Passed` → `InvalidInput`); hay modelo y key; `runtime.status()` es `Ready` (si no, `Error` de kind `dockerUnavailable`).
  - Tarea, con su etapa en cada paso:
    1. `Generating`: `complete_json` con el prompt del ejercicio → `ExerciseSpec`.
    2. `validate_spec`. Si falla, cuenta como un intento fallido con esos mensajes.
    3. `reviewOnly`: se salta a 7.
    4. `PullingImage`: `ensure_image` (progreso → `percent`).
    5. `Installing`: `build_env` con los archivos de partida + solución + tests (para que la instalación vea todas las dependencias) y `install_command`. Código distinto de 0 → intento fallido.
    6. `Verifying`: `run` con la solución (debe salir con 0) y `run` sin ella (debe salir distinto de 0, y no por tiempo agotado). Cualquier otra cosa → intento fallido.
    7. Guardar: crea la carpeta (`exercise_dir` + `create_unique_dir` bajo `effective_workspace_dir()`), `ExerciseFiles::init`, y en una transacción (con la comprobación de cancelación dentro) `set_prepared` y el uso.
  - Intento fallido: si quedan correcciones (máximo 2), etapa `Repairing`: se envía a la IA la especificación anterior, qué paso falló, el comando, el código de salida y los últimos 8 KB de salida, y se vuelve a 2 con la respuesta. Agotadas: se borra la imagen de entorno si se creó, `set_failed` con un motivo legible (el del último fallo) y la operación termina `Failed`.
  - Cancelación o error en cualquier punto: se borra la imagen de entorno creada en esta operación y la carpeta de trabajo si se llegó a crear en esta operación y está tal cual se escribió; el ejercicio queda como estaba.
  - Uso de todas las llamadas (incluidas las correcciones) con `operation = "exercise"`, también si falla.
  - `timeout` de `run` en la verificación = `timeout_seconds` de la especificación.
- El prompt pide: un mini-proyecto autocontenido para el objetivo dado, con las mismas herramientas y versiones que cita la sección o las notas del repo; dependencias fijadas; tests deterministas que no necesiten red ni reloj; que el código de partida compile pero no pase los tests; `reviewOnly` solo si de verdad no se puede ejecutar en un contenedor sin red; y la lista de imágenes permitidas.

- [ ] **Step 1: Tests** (wiremock para la IA, `FakeRuntime` para Docker, carpetas temporales).
  - `prepare_happy_path`: etapas emitidas en orden (`generating`, `pullingImage`, `installing`, `verifying`); ejercicio `Ready` con `env_ready`; carpeta creada con `README.md` y archivos de partida; tests y solución solo en la carpeta interna; el `FakeRuntime` recibió un `build_env` con red y dos `run` (con y sin solución); uso registrado.
  - `review_only_skips_docker` (ninguna llamada al runtime; `kind == ReviewOnly`; `env_ready` falso).
  - **(Review Focus 3)** `invalid_spec_is_repaired_without_running_anything` (primera respuesta con `image: "evil/img:1"` → ninguna llamada al runtime; segunda válida → `Ready`; la petición de corrección contiene el mensaje de validación).
  - `failed_install_triggers_repair_with_output` (la corrección lleva el comando y la salida).
  - `solution_failing_tests_triggers_repair`; `starter_passing_tests_triggers_repair`; `starter_timeout_counts_as_failure`.
  - `gives_up_after_two_repairs`: tres especificaciones malas → ejercicio `Failed` con nota, operación `Failed`, imagen de entorno eliminada (`remove_image` llamado), ninguna carpeta de trabajo creada.
  - `docker_not_ready_fails_before_registering` (kind `dockerUnavailable`, sin operación).
  - `already_ready_is_rejected`; `failed_exercise_can_be_prepared_again`.
  - `cancel_during_verification_cleans_up` (imagen eliminada, ejercicio sigue `Outlined`, sin carpeta).
  - **(Review Focus 4)** `existing_folder_is_never_reused` (ya existe la carpeta con un archivo del usuario → se crea `-2` y el archivo sigue).
  - `second_prepare_while_running_is_rejected`.
  - `repair_usage_is_summed`.
- [ ] **Step 2:** `cargo test -p learn-core --test exercise_prepare` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** tests, clippy y fmt limpios.
- [ ] **Step 5: Commit** `feat(core): preparar y verificar ejercicios en Docker`.

### Task 7: Ejecutar, comprobar y reconstruir

**Files:**
- Modify: `crates/learn-core/src/learn/exercises.rs`, `app.rs`
- Test: `crates/learn-core/tests/exercise_run.rs`

**Interfaces:**
- Consumes: Tasks 1 a 6.
- Produces:
  - `App::start_run(exercise_id) -> Result<Uuid>` (operación `Run`): exige `run_command`, `env_ready` y Docker listo. Etapa `Running`. `run` con `run_files`, 60 s. Guarda un intento `Run` (`passed: None`).
  - `App::start_check(exercise_id) -> Result<Uuid>` (operación `Check`): exige tipo `Tested`, `env_ready` y Docker listo. `run` con `check_files` y `test_command`, `timeout_seconds`. Guarda un intento `Check` con `passed = exit_code == Some(0)`. Si hay rutas `shadowed`, la salida guardada empieza con una línea de aviso que las nombra.
  - `App::start_rebuild(exercise_id) -> Result<Uuid>` (operación `Prepare`, etapas `PullingImage` e `Installing`): repite `build_env` con los archivos actuales del usuario más los tests ocultos; si la instalación falla, la imagen anterior se conserva, se guarda la salida como intento `Run` fallido y la operación termina `Failed`.
  - Si la imagen de entorno ya no existe (`RunnerError::ImageNotFound`, p. ej. tras limpiar en Ajustes): `set_env_ready(false)` y error claro que pide reconstruir.
  - Un intento se guarda aunque el comando falle o agote el tiempo; no se guarda si la operación se cancela.
  - `App::sweep_containers()` (async): llama a `runtime.sweep()`; se invoca al arrancar la app (Task 10).

- [ ] **Step 1: Tests** (`FakeRuntime`).
  - `check_pass_saves_attempt_and_marks_passed`; `check_fail_saves_output_and_keeps_ready`; `check_timeout_is_recorded_as_failed`.
  - `check_sends_user_files_plus_hidden_tests_without_solution_or_backups`.
  - `check_warns_about_shadowed_files`.
  - `run_requires_run_command`; `run_saves_attempt_without_verdict`; `run_never_marks_passed`.
  - `check_on_review_only_is_rejected`; `check_without_env_is_rejected`.
  - `missing_image_clears_env_ready_and_asks_to_rebuild`.
  - `rebuild_success_sets_env_ready`; `rebuild_failure_keeps_previous_image`.
  - **(Review Focus 5)** `cancelled_check_saves_no_attempt` (y el `FakeRuntime` vio la cancelación); `sweep_delegates_to_runtime`.
  - `run_and_check_exclude_each_other`.
  - Un test contra Docker real (`#[ignore]`): `real_check_with_shell_exercise` — ejercicio hecho a mano con `alpine:3.20`, `testCommand: "sh test.sh"`; falla con el código de partida y pasa al escribir la solución en la carpeta.
- [ ] **Step 2:** tests fallan.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** tests (y el de Docker con `-- --ignored`), clippy y fmt limpios.
- [ ] **Step 5: Commit** `feat(core): ejecutar, comprobar y reconstruir ejercicios`.

### Task 8: Pistas y revisión

**Files:**
- Create: `crates/learn-core/src/learn/tutor.rs`, `crates/learn-core/src/prompts/{hint_system,hint_task,review_system,review_task}.md`
- Modify: `learn/mod.rs`, `app.rs`
- Test: `crates/learn-core/tests/tutor.rs`

**Interfaces:**
- Consumes: Tasks 1, 2 y 5; `AiProvider::stream`.
- Produces:
  - `App::start_hint(exercise_id, message: String) -> Result<Uuid>` (operación `Hint`): mensaje no vacío (como mucho 4 000 caracteres). Guarda el mensaje del usuario al empezar. Stream con: sistema (perfil, idioma del plan, reglas de tutor), enunciado, archivos actuales del usuario (los de `run_files`, texto, hasta 60 KB en total; lo que no quepa se nombra sin contenido), la salida del último intento (últimos 4 KB) y la conversación anterior (los 20 últimos mensajes). Cada trozo → `text_delta`. Al terminar guarda la respuesta como mensaje `Assistant` y el uso (`operation = "hint"`).
  - `App::start_review(exercise_id) -> Result<Uuid>` (operación `Review`): mismo contexto más la solución de referencia y si el último `Check` pasó. Guarda una `Review` y el uso (`operation = "review"`).
  - `App::mark_exercise_passed(exercise_id) -> Result<Exercise>`: solo para `ReviewOnly` que ya tiene una revisión (`InvalidInput` si no).
  - Reglas del prompt de pistas: guiar con preguntas y pistas graduadas; señalar dónde mirar; como mucho fragmentos de 5 líneas; nunca la solución completa ni el contenido de los tests ocultos, aunque el usuario lo pida (se le remite a "Ver solución"). El de revisión: correcto más allá de los tests, qué haría alguien con experiencia en esa tecnología, comparación con el lenguaje fuerte del usuario, y 2 o 3 mejoras concretas; en Markdown.
  - Los tests ocultos **no** se envían en las pistas. En la revisión, sí.
  - Fallo o cancelación: la respuesta parcial no se guarda; en pistas, el mensaje del usuario ya guardado se conserva.
  - El contenido de los archivos del usuario va marcado como datos no fiables (misma regla que las notas del repo).

- [ ] **Step 1: Tests** (wiremock SSE).
  - `hint_streams_and_saves_both_messages`; `hint_blank_message_is_invalid`; `hint_prompt_has_statement_files_and_last_output`; `hint_prompt_never_contains_hidden_tests_or_solution`; `hint_history_is_limited_to_20`; `big_files_are_named_without_content`.
  - `failed_hint_keeps_user_message_only`; `cancelled_hint_keeps_user_message_only`.
  - `review_saves_review_and_usage`; `review_prompt_contains_solution_and_verdict`.
  - `mark_passed_requires_review_only_with_review`.
  - `hint_runs_while_check_is_running`.
- [ ] **Step 2:** tests fallan.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** tests, clippy y fmt limpios.
- [ ] **Step 5: Commit** `feat(core): pistas y revisión de ejercicios`.

### Task 9: Ciclo de vida e integración con el plan

**Files:**
- Modify: `crates/learn-core/src/{app.rs,learnings.rs,exercises.rs}`, `learn/{exercises.rs,plan.rs}`
- Test: `crates/learn-core/tests/exercise_lifecycle.rs`, `tests/ipc_contract.rs`

**Interfaces:**
- Consumes: Tasks 1 a 8.
- Produces:
  - `LearningDetail` gana `exercises: Vec<Exercise>` (todos los del plan, de `list_for_learning`).
  - Fachada de archivos, todas confinadas por `ExerciseFiles` y solo para ejercicios preparados: `exercise(id) -> ExerciseDetail`, `exercise_tree(id) -> Vec<FileNode>`, `read_exercise_file(id, path) -> FileContent`, `write_exercise_file(id, path, text) -> FileContent`, `create_exercise_dir(id, path)`, `rename_exercise_entry(id, from, to)`, `delete_exercise_entry(id, path)`.
  - `reveal_solution(id) -> Result<Exercise>` (copia y marca `solution_revealed`), `reset_exercise(id) -> Result<String>` (nombre de la copia; rechazado con una operación `Prepare`/`Run`/`Check` en curso).
  - `delete_exercise(id) -> Result<()>` (async): cancela sus operaciones, borra la imagen de entorno (si Docker no está disponible, sigue adelante), la carpeta interna y las filas. **No toca la carpeta de trabajo.**
  - `delete_learning` (ahora async): hace lo mismo para cada ejercicio del plan antes de borrar el plan.
  - `docker_status() -> DockerReport` (async; lee `/etc/os-release`), `env_images_usage() -> ImagesUsage { count: u32, bytes: u64 }` (async), `remove_env_images() -> Result<u32>` (async; pone `env_ready` a falso en todos los ejercicios).
  - Quitar una sección, regenerar el plan y volver a explorar siguen funcionando con ejercicios: quedan con `section_id` nulo. `regenerate_plan` y `reexplore_learning` se rechazan si hay una operación de ejercicio en curso en ese plan.
  - Guardar ajustes con `workspace_dir`: se valida que sea una ruta absoluta (tras expandir `~`) que exista o se pueda crear, y que no sea `/` ni la carpeta personal en sí.

- [ ] **Step 1: Tests.**
  - `learning_detail_includes_exercises`.
  - `file_facade_roundtrip`; `file_facade_rejects_unprepared_exercise`; `file_facade_rejects_escape`.
  - `reveal_solution_copies_and_marks`; `reset_returns_backup_name`; `reset_rejected_while_check_runs`.
  - **(Review Focus 4 y 5)** `delete_exercise_removes_image_and_internal_but_not_workspace`; `delete_exercise_without_docker_still_deletes`; `delete_learning_cleans_every_exercise_and_keeps_workspaces`.
  - `removing_section_orphans_exercises`; `regenerate_plan_orphans_exercises`; `regenerate_rejected_while_exercise_operation_runs`.
  - `remove_env_images_clears_env_ready`; `env_images_usage_sums`.
  - `docker_status_reports_commands`.
  - `workspace_dir_validation` (relativa, `/`, la carpeta personal → `InvalidInput`; `~/algo` se acepta y se crea).
  - Contrato IPC: `Exercise`, `ExerciseDetail`, `Attempt`, `ChatMessage`, `Review`, `FileNode`, `FileContent`, `DockerReport`, `ImagesUsage` y `LearningDetail.exercises`.
- [ ] **Step 2:** tests fallan.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test --workspace`, clippy y fmt limpios.
- [ ] **Step 5: Commit** `feat(core): ciclo de vida de los ejercicios e integración con el plan`.

### Task 10: Comandos Tauri

**Files:**
- Modify: `src-tauri/src/{commands.rs,main.rs}`, `src-tauri/Cargo.toml`, `src-tauri/capabilities/default.json`, `src-tauri/tauri.conf.json`
- Test: `src-tauri/src/commands.rs`

**Interfaces:**
- Consumes: fachada de Tasks 4 a 9.
- Produces:
  - Comandos `async` de una línea: `docker_status`, `propose_exercises(section_id)`, `start_exercise(exercise_id)`, `get_exercise(id)`, `exercise_tree(id)`, `read_exercise_file(id, path)`, `write_exercise_file(id, path, text)`, `create_exercise_dir(id, path)`, `rename_exercise_entry(id, from, to)`, `delete_exercise_entry(id, path)`, `start_run(exercise_id)`, `start_check(exercise_id)`, `start_rebuild(exercise_id)`, `start_hint(exercise_id, message)`, `start_review(exercise_id)`, `mark_exercise_passed(exercise_id)`, `reveal_solution(exercise_id)`, `reset_exercise(exercise_id)`, `delete_exercise(exercise_id)`, `env_images_usage`, `remove_env_images`.
  - `open_exercise_folder(exercise_id)`: abre la carpeta de trabajo en el gestor de archivos con `tauri-plugin-opener` desde Rust (sin permiso para la webview).
  - `pick_folder` ya existe y se reutiliza para elegir la carpeta de trabajo.
  - Al arrancar (en `setup`, sin bloquear): `app.sweep_containers()` en una tarea; si falla, se ignora.
  - CSP: `worker-src 'self' blob:` (workers de Monaco); nada remoto.
  - `COMMANDS` actualizado con todos los nombres registrados.

- [ ] **Step 1: Test.** `all_commands_registered` con la lista real.
- [ ] **Step 2: Implementar.**
- [ ] **Step 3: Verificar.** `cargo test --workspace`, clippy, fmt y `cargo build -p language-asist-learn` limpios; arranque de 20 s con `XDG_DATA_HOME` temporal.
- [ ] **Step 4: Commit** `feat(tauri): comandos del hito 3`.

### Task 11: Base de la UI: tipos, cliente, Docker y editor

**Files:**
- Create: `ui/src/components/{DockerGate,CodeEditor}.tsx`, `ui/src/components/monaco.ts`
- Modify: `ui/src/api/{types.ts,client.ts,tauriClient.ts,fakeClient.ts}`, `ui/src/operations.ts`, `ui/src/i18n/{es,en}.json`, `ui/src/styles.css`, `ui/vite.config.ts`, `ui/package.json`
- Test: `ui/src/api/{fakeClient,tauriClient}.test.ts`, `ui/src/operations.test.tsx`, `ui/src/components/{DockerGate,CodeEditor}.test.tsx`

**Interfaces:**
- Consumes: comandos de Task 10; tipos de Rust (léelos en `exercises.rs`, `exercise_fs.rs`, `runner/mod.rs`, `ops.rs`).
- Produces:
  - Tipos TS que reflejan exactamente los de Rust: `Exercise`, `ExerciseDetail`, `Attempt`, `ChatMessage`, `Review`, `FileNode`, `FileContent`, `DockerReport`, `ImagesUsage`, `OperationStage`; `Operation` gana `exerciseId`, `stage`, `percent`; `AppEvent` gana `textDelta`; `LearningDetail.exercises`; `AppSettings.workspaceDir`; los kinds `prepare`, `run`, `check`, `hint`, `review`; los errores `dockerUnavailable` y `docker`.
  - `ApiClient`: un método por comando nuevo.
  - `FakeClient`: estado coherente (ejercicios, árbol de archivos en memoria, intentos, mensajes) y ayudas `seedExercise`, `setDocker(report)`, y `completeOperation` para `prepare`, `run`, `check`, `hint` y `review`.
  - `operations.ts`: `useTextStream(operationId): string` (acumula `textDelta`; se limpia al terminar la operación), y `useOperation` admite `exerciseId`.
  - `<DockerGate>`: pide `dockerStatus()`; si está listo renderiza `children`; si no, explica el caso (`notInstalled`, `notRunning`, `permissionDenied`) con los comandos en bloques copiables (botón "Copiar"), el aviso de cerrar sesión en `permissionDenied`, y "Volver a comprobar". Variante `inline` para deshabilitar un botón y explicar por qué sin tapar la página.
  - `<CodeEditor path value onChange onSave readOnly?>`: Monaco empaquetado en local, cargado bajo demanda (import dinámico), con sus workers servidos desde el propio paquete; lenguaje por extensión; tema claro u oscuro según el sistema; Ctrl+S llama a `onSave`; cambiar `path` cambia de modelo conservando el historial de deshacer de cada archivo.
  - En los tests (jsdom) Monaco no arranca: `monaco.ts` es la única puerta al paquete, y `CodeEditor` cae a un `<textarea>` equivalente cuando no puede cargarlo; los tests usan ese camino.
  - El paquete de Monaco va en su propio trozo del build y solo se descarga al abrir un ejercicio.

- [ ] **Step 1: Tests.** `tauriClient` (tabla de comandos y argumentos nuevos); `fakeClient` (flujo `seedExercise` → `startCheck` → `completeOperation` con veredicto → `getExercise` muestra el intento y el estado `passed`); `operations` (`textDelta` se acumula por operación y se limpia al terminar; `useOperation({ kind: 'check', exerciseId })`); `DockerGate` (los cuatro estados; "Copiar" escribe el comando en el portapapeles; "Volver a comprobar" vuelve a llamar); `CodeEditor` con el camino de `<textarea>` (muestra `value`, `onChange` al escribir, Ctrl+S llama a `onSave`, `readOnly`); claves i18n idénticas.
- [ ] **Step 2:** `pnpm -C ui test` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `pnpm -C ui test`, `pnpm -C ui build` (sin avisos; comprueba que Monaco queda en su propio trozo y que nada apunta a un CDN) y `pnpm -C ui lint` limpios.
- [ ] **Step 5: Commit** `feat(ui): cliente, Docker y editor para ejercicios`.

### Task 12: Práctica en la página del plan y Ajustes

**Files:**
- Create: `ui/src/components/PracticeBlock.tsx`
- Modify: `ui/src/pages/{LearningPage.tsx,Settings.tsx}`, `ui/src/components/{SectionList,PlanActions}.tsx`, `ui/src/App.tsx` (ruta), `ui/src/i18n/{es,en}.json`, `ui/src/styles.css`
- Test: `ui/src/components/PracticeBlock.test.tsx`, `ui/src/pages/{LearningPage,Settings}.test.tsx`, `ui/src/components/SectionList.test.tsx`

**Interfaces:**
- Consumes: Task 11.
- Produces:
  - Ruta `/exercises/:exerciseId` (página provisional con un título hasta Task 13).
  - `<PracticeBlock section exercises onChange>` bajo el contenido de la sección (solo si la sección tiene contenido): sin ejercicios, botón "Practicar" (`proposeExercises`; mientras espera, deshabilitado con "Preparando ejercicios…"); con ejercicios, lista con título, objetivo, dificultad y estado (por preparar, preparando —si hay operación `prepare` en curso—, listo, superado, solo revisión, no se pudo preparar con su motivo), cada uno enlazado a su página; y "Otros ejercicios" (propone 3 más).
  - `SectionList`: junto a cada sección con ejercicios, "superados/total".
  - Al final del plan, bloque "Ejercicios de secciones anteriores" con los de `sectionId` nulo (enlace y "Borrar" con confirmación que dice que la carpeta de archivos se conserva).
  - Confirmaciones de "Regenerar plan", "Volver a explorar" y "Quitar" sección: si hay ejercicios afectados, dicen cuántos quedarán sin sección.
  - Ajustes, sección nueva "Ejercicios": carpeta de trabajo (ruta actual, "Elegir carpeta…" con `pickFolder`, "Guardar"; aviso de que no mueve lo ya creado), estado de Docker (`DockerGate` en línea) y espacio de los entornos (`envImagesUsage`: número y tamaño; "Borrar entornos" con confirmación).

- [ ] **Step 1: Tests.** `PracticeBlock`: sin contenido no aparece; "Practicar" llama a `proposeExercises` y muestra los 3; fallo → `ErrorMessage`; estados y enlaces; "preparando" con una operación `prepare` en curso; "Otros ejercicios" añade 3. `SectionList`: muestra "2/3". `LearningPage`: bloque de huérfanos y su borrado; la confirmación de "Regenerar plan" nombra los ejercicios afectados. `Settings`: guardar carpeta llama a `saveSettings` con `workspaceDir`; ruta inválida muestra el error; "Borrar entornos" confirmado llama a `removeEnvImages`; muestra tamaño formateado.
- [ ] **Step 2:** `pnpm -C ui test` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `pnpm -C ui test`, build y lint limpios.
- [ ] **Step 5: Commit** `feat(ui): práctica por sección y ajustes de ejercicios`.

### Task 13: Pantalla del ejercicio: preparación, archivos y editor

**Files:**
- Create: `ui/src/pages/ExercisePage.tsx`, `ui/src/components/FileTree.tsx`, `ui/src/pages/useExerciseFiles.ts`
- Modify: `ui/src/App.tsx`, `ui/src/components/Layout.tsx`, `ui/src/i18n/{es,en}.json`, `ui/src/styles.css`
- Test: `ui/src/pages/ExercisePage.test.tsx`, `ui/src/components/FileTree.test.tsx`

**Interfaces:**
- Consumes: Tasks 11 y 12.
- Produces `ExercisePage` (`/exercises/:exerciseId`, a todo el ancho y alto; la ventana no se desplaza: cada panel tiene su scroll):
  - Cabecera: enlace de vuelta al plan (o a Inicio si el plan ya no existe), "Ejercicio N · título", dificultad y estado.
  - **Ejercicio sin preparar** (`outlined` o `failed`): objetivo, motivo si falló, y "Preparar ejercicio" dentro de `DockerGate`. Con una operación `prepare` en curso: la etapa traducida (generando, descargando la imagen con su porcentaje, instalando dependencias, verificando, corrigiendo) y Cancelar. Al pasar de en curso a `done` se recarga y se muestra el ejercicio; si falla, el error y "Reintentar". No se prepara solo al entrar: siempre por el botón.
  - **Ejercicio preparado**: tres zonas — explorador (`FileTree`), editor con pestañas (`CodeEditor`) y panel derecho con el enunciado (`Markdown`). La zona inferior del editor queda reservada para la salida (Task 14).
  - `FileTree`: árbol plegable; seleccionar un archivo lo abre en una pestaña; crear archivo, crear carpeta, renombrar y borrar (borrar con confirmación), con el menú flotante existente; nombres validados en cliente (sin `/` al renombrar, no vacíos); las carpetas `_solucion` y `_copia-*` se muestran atenuadas.
  - `useExerciseFiles(exerciseId)`: pestañas abiertas, archivo activo, contenido y "sucio" por archivo; guardado automático 800 ms después de dejar de escribir y con Ctrl+S; al cambiar de pestaña o salir se guarda lo pendiente; indicador de "sin guardar" en la pestaña.
  - Cambios en disco: al recuperar el foco la ventana se vuelve a pedir el árbol y `readExerciseFile` de las pestañas abiertas; si `modifiedAt` cambió y no hay cambios sin guardar, se recarga; si los hay, se pregunta (conservar los míos / cargar los del disco). Un archivo abierto que ya no existe se marca como borrado.
  - Archivos binarios o de más de 1 MB: la pestaña dice que no se puede editar aquí.

- [ ] **Step 1: Tests.** Sin preparar muestra objetivo y "Preparar ejercicio" y no llama a `startExercise` al entrar; el botón llama una vez; etapas traducidas y porcentaje; al emitir `done` se recarga y aparece el árbol; fallo muestra error y "Reintentar"; con Docker no listo, el botón está deshabilitado con la explicación. Preparado: abrir un archivo lo muestra; editar y esperar 800 ms llama a `writeExerciseFile` una vez; Ctrl+S guarda ya; cambiar de pestaña guarda lo pendiente; indicador de sin guardar. `FileTree`: crear, renombrar (rechaza `a/b` y vacío) y borrar con confirmación. **(Review Focus 4)** foco con archivo cambiado en disco y sin cambios locales → se recarga; con cambios locales → pregunta, y "conservar los míos" no pierde nada. Binario → aviso.
- [ ] **Step 2:** `pnpm -C ui test` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `pnpm -C ui test`, build y lint limpios.
- [ ] **Step 5: Commit** `feat(ui): pantalla del ejercicio con explorador y editor`.

### Task 14: Pantalla del ejercicio: ejecutar, comprobar, pistas y revisión

**Files:**
- Create: `ui/src/components/{OutputPanel,TutorChat}.tsx`
- Modify: `ui/src/pages/ExercisePage.tsx`, `ui/src/i18n/{es,en}.json`, `ui/src/styles.css`
- Test: `ui/src/components/{OutputPanel,TutorChat}.test.tsx`, `ui/src/pages/ExercisePage.test.tsx`

**Interfaces:**
- Consumes: Task 13.
- Produces:
  - `OutputPanel` (bajo el editor): botones "Ejecutar" (solo si `canRun`), "Comprobar" (solo `tested`) y "Pedir revisión"; antes de lanzar cualquiera se guarda lo pendiente. Mientras corre: indicador y Cancelar; los tres botones de ejecución deshabilitados. Al terminar: veredicto (✓ pasa / ✗ no pasa / tiempo agotado / sin veredicto en "Ejecutar"), duración, y la salida en monoespaciado con scroll propio. Historial plegable de intentos anteriores. Sin entorno (`envReady` falso): aviso con "Reconstruir entorno". Todo dentro de `DockerGate` en línea.
  - Al pasar "Comprobar": toast de enhorabuena, estado "superado" y "Pedir revisión" destacado.
  - `TutorChat` (pestaña del panel derecho, junto a "Enunciado" y "Revisión"): historial, cuadro de texto (Enter envía, Mayús+Enter salto de línea), respuesta en streaming con `useTextStream` y `Markdown`, Cancelar. Atajos: "Dame una pista", "No entiendo el error". La primera vez que se va a enviar código a la IA en este equipo (preferencia local), un aviso explica que el código del ejercicio se envía al proveedor configurado y pide confirmar.
  - Pestaña "Revisión": la última revisión guardada (o un texto vacío con el botón), en streaming mientras se genera. En ejercicios `reviewOnly`, tras una revisión aparece "Marcar como superado".
  - Menú "Más": "Ver solución" (confirmación; después aparece `_solucion/` en el árbol), "Restablecer archivos" (confirmación que nombra la copia; después se recarga el árbol y las pestañas), "Reconstruir entorno", "Abrir carpeta", "Borrar ejercicio" (confirmación que dice que la carpeta se conserva; vuelve al plan).

- [ ] **Step 1: Tests.** `OutputPanel`: "Comprobar" guarda antes y llama a `startCheck`; veredictos y duración; salida larga con scroll; historial; sin `canRun` no hay "Ejecutar"; en `reviewOnly` no hay "Comprobar"; sin entorno ofrece reconstruir; botones deshabilitados mientras corre; Cancelar llama a `cancelOperation`. Página: comprobar con éxito muestra "superado" y el toast. `TutorChat`: enviar llama a `startHint` con el texto; el streaming se ve y al terminar queda en el historial; vacío no envía; el aviso de primera vez aparece una sola vez y cancelar no envía; fallo muestra el error y conserva el mensaje del usuario. Revisión: se genera, se guarda y se ve al volver; "Marcar como superado" solo en `reviewOnly` con revisión. Menú: cada acción llama a su método tras confirmar; "Restablecer" recarga; "Borrar" navega al plan.
- [ ] **Step 2:** `pnpm -C ui test` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `pnpm -C ui test`, build y lint limpios.
- [ ] **Step 5: Commit** `feat(ui): ejecutar, comprobar, pistas y revisión en el ejercicio`.

### Task 15: Verificación de extremo a extremo

**Files:**
- Modify: `README.md`; Create: `docs/superpowers/plans/2026-11-27-hito-3-pendientes.md`

- [ ] **Step 1:** `cargo fmt --all --check`, `cargo test --workspace`, `cargo test -p learn-core -- --ignored` (Docker real y llavero), `cargo clippy --workspace --all-targets -- -D warnings`, `pnpm -C ui test`, `pnpm -C ui build`, `pnpm -C ui lint`: todo en verde.
- [ ] **Step 2:** Tras los tests de Docker, comprobar que no quedan contenedores ni imágenes de prueba con la etiqueta `lal=1`.
- [ ] **Step 3:** Arranque de 20 s con `XDG_DATA_HOME` temporal. Inspección estática de `ui/dist`: Monaco y sus workers son locales; ningún origen remoto.
- [ ] **Step 4:** `pnpm -C ui tauri build --bundles deb,appimage`; arranque de 15 s del binario de release.
- [ ] **Step 5:** README: flujo del hito 3, requisito de Docker, dónde se guardan los ejercicios, qué se envía a la IA, límites de los contenedores y lista de imágenes. Fichero de pendientes con la prueba manual: "Practicar" en una sección, preparar un ejercicio (ver las etapas), editar en la app y en un editor externo, "Comprobar" fallando y pasando, pedir una pista y una revisión, "Ver solución", "Restablecer", borrar entornos en Ajustes y reconstruir, parar Docker y ver el aviso, un ejercicio "solo revisión".
- [ ] **Step 6: Commit** `docs: README y pendientes del hito 3`.
