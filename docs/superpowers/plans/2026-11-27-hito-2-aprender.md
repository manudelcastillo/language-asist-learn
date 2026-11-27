# Hito 2 (Aprender): plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** El usuario añade un repo local, da permiso, la IA lo explora con herramientas de solo lectura y propone tecnologías; el usuario elige una (o escribe una palabra clave sin repo) y obtiene un plan por secciones cuyo contenido se genera en streaming, adaptado a su perfil y con ejemplos del repo.

**Architecture:** Todo lo nuevo vive en `learn-core`: acceso al repo confinado y con exclusiones (`repo_fs`), llamadas a herramientas en los tres proveedores, un bucle de agente con topes (`explore`), un registro de operaciones en segundo plano que emite eventos, y los repositorios de datos. `src-tauri` añade comandos de una línea y un puente de eventos hacia la webview. La UI sigue hablando solo a través de `ApiClient`, que gana un método de suscripción a eventos.

**Tech Stack:** Lo del hito 1, más: `ignore` y `globset` (recorrido con `.gitignore` y patrones), `regex`, `tokio` (rt, sync, macros) y `tokio-util` (`CancellationToken`) en el núcleo; `tauri-plugin-dialog` (selector de carpeta) en `src-tauri`; `react-markdown`, `remark-gfm` y `rehype-highlight` en la UI.

**Spec:** `docs/superpowers/specs/2026-11-27-hito-2-aprender-design.md` (amplía `2026-11-26-language-asist-learn-design.md`).

## Global Constraints

- Siguen vigentes las del hito 1: lógica en `crates/learn-core` sin Tauri; comandos de `src-tauri` de una línea; `invoke` y `listen` solo en `ui/src/api/tauriClient.ts`; structs camelCase y enums en minúsculas en el IPC; textos en es y en con las mismas claves; IDs UUID v4 y fechas RFC 3339 UTC; API keys solo en el llavero.
- El repo se abre siempre en **solo lectura**. Ninguna función de `repo_fs` escribe.
- Toda ruta pedida por la IA se resuelve contra la raíz canónica del repo. Se rechaza lo que quede fuera (`..`, rutas absolutas, enlaces simbólicos que apunten fuera) y lo excluido. El rechazo se devuelve a la IA como resultado de herramienta con error; no rompe el bucle.
- Ninguna lectura del repo sin permiso vigente (`permission_granted_at` no nulo) para ese repo.
- Exclusiones por defecto, siempre activas además de las del usuario: lo que ignora git y la carpeta `.git`; `.env`, `.env.*`, `*.pem`, `*.key`, `id_rsa*`, `*.p12`, `*.pfx`, `*.keystore`, `credentials*.json`, `secrets.*`; binarios; archivos de más de 256 KB.
- Topes de lectura: `read_file` devuelve como mucho 400 líneas o 32 KB por llamada; `search`, 50 coincidencias.
- Topes por exploración: 30 pasos de herramienta, 200 KB leídos y 400 000 tokens de entrada equivalentes (entrada normal + una décima parte de los leídos de caché). Ollama: 15 pasos y 60 KB, y `num_ctx` 32 768. Al llegar a un tope se pide la respuesta final.
- El historial de una exploración no se recorta ni se reescribe; con Anthropic se usa la caché de prompts.
- Herramientas de exploración: `list_dir`, `read_file`, `search` y `finish` (la respuesta final estructurada es la entrada de `finish`). `tool_choice` siempre automático: los modelos actuales de Anthropic rechazan forzar herramienta.
- Anthropic: el contenido del turno del asistente se reenvía tal cual llegó (incluidos los bloques de razonamiento) cuando lleva llamadas a herramientas.
- Un plan = una tecnología o palabra clave. Entre 5 y 12 secciones.
- Las operaciones largas (detección, exploración, plan, sección) corren en segundo plano, siguen al cambiar de pantalla y se pueden cancelar. Lo cancelado o fallido se descarta y lo anterior se conserva.
- Cada operación de IA guarda su uso (modelo, tokens de entrada, de caché y de salida).

## Review Focus

1. **Escape de la raíz por enlace simbólico o ruta rara:** un enlace dentro del repo que apunta a `/etc/passwd` o a `~/.ssh`, o rutas como `a/../../x`, `/abs`, `./.env`. Se espera un error de herramienta y ninguna lectura. Tests en Task 2.
2. **Secretos que se cuelan por otra herramienta:** `.env` no se puede leer, pero `search` tampoco debe devolver líneas suyas ni `list_dir` su contenido. Tests en Task 2.
3. **Modelo que no usa herramientas o las usa mal:** responde texto sin llamar a nada, llama a una herramienta inexistente, o manda argumentos que no son JSON válido. Se espera aviso de "sin soporte de herramientas" en el primer caso y un resultado de error devuelto al modelo en los otros, sin romper el bucle. Tests en Task 6.
4. **Exploración que no termina:** el modelo nunca llama a `finish`. Se espera que el tope corte, se pida la respuesta final una vez y, si tampoco llega, la operación falle con un error claro. Tests en Task 6.
5. **Cancelar o cerrar a mitad de una generación:** el contenido previo de la sección sigue intacto y no queda una operación "en curso" huérfana al reiniciar la app. Tests en Tasks 7 y 10.

---

## Estructura de ficheros

```
crates/learn-core/src/store/migrations/0002_learn.sql
crates/learn-core/src/repos.rs          Repo, RepoRepo, DEFAULT_EXCLUSIONS, lecturas (file_reads)
crates/learn-core/src/repo_fs.rs        RepoFs: list_dir, read_file, search (confinado y con exclusiones)
crates/learn-core/src/ai/tools.rs       ToolSpec, ToolCall, ToolResult, AgentMessage, ToolRequest, ToolResponse
crates/learn-core/src/ai/{anthropic,openai,ollama}.rs   + complete_with_tools
crates/learn-core/src/explore.rs        bucle de agente, límites, ExploreOutcome
crates/learn-core/src/ops.rs            Operations (registro), Operation, AppEvent, EventSink
crates/learn-core/src/technologies.rs   Technology, TechRepo, fusión al volver a detectar
crates/learn-core/src/learnings.rs      Learning, Section, LearningRepo, uso (ai_usage)
crates/learn-core/src/prompts/          textos de prompts (include_str!) y esquemas JSON
crates/learn-core/src/learn.rs          casos de uso: detectar, crear plan, generar sección
crates/learn-core/src/app.rs            fachada: métodos nuevos
src-tauri/src/{commands.rs,events.rs,main.rs}
ui/src/api/{types.ts,client.ts,tauriClient.ts,fakeClient.ts}
ui/src/operations.ts                    estado de operaciones a partir de eventos
ui/src/components/{Markdown,OperationProgress,TechnologyList,SectionList}.tsx
ui/src/pages/{Home,NewLearning,RepoPage,LearningPage}.tsx
```

---

### Task 1: Migración y repos

**Files:**
- Create: `crates/learn-core/src/store/migrations/0002_learn.sql`, `crates/learn-core/src/repos.rs`
- Modify: `crates/learn-core/src/store/mod.rs` (registrar la migración), `lib.rs`
- Test: `crates/learn-core/tests/repos.rs`, `tests/store.rs`

**Interfaces:**
- Produces:
  - Tablas (todas con `id TEXT PRIMARY KEY`):
    - `repos(path TEXT UNIQUE, name, permission_granted_at NULL, exclusions TEXT, created_at, updated_at)`
    - `technologies(repo_id → repos ON DELETE CASCADE, name, name_key, kind, reason, evidence TEXT, confidence, question NULL, origin, status, created_at, updated_at, UNIQUE(repo_id, name_key))`
    - `learnings(technology, technology_id NULL → technologies ON DELETE SET NULL, repo_id NULL → repos ON DELETE SET NULL, language, repo_notes NULL, created_at, updated_at)`
    - `sections(learning_id → learnings ON DELETE CASCADE, position INTEGER, title, goal, concepts TEXT, content NULL, done INTEGER, created_at, updated_at)`
    - `file_reads(repo_id → repos ON DELETE CASCADE, path, operation, read_at)`
    - `ai_usage(learning_id NULL, repo_id NULL, operation, model, input_tokens, cached_input_tokens, output_tokens, created_at)`
  - `pub const DEFAULT_EXCLUSIONS: &[&str]` con los patrones de Global Constraints (sin los de git, binarios ni tamaño, que no son patrones).
  - `Repo { id: Uuid, path: String, name: String, permission_granted_at: Option<String>, exclusions: Vec<String>, updated_at: String }` (camelCase). `exclusions` son solo las del usuario.
  - `RepoRepo::add(store, path: &Path) -> Result<Repo>`: exige que sea un directorio existente (`InvalidInput` si no); guarda la ruta canónica; `name` = último componente; si la ruta ya existe devuelve ese repo.
  - `RepoRepo::{get(store, id) -> Result<Repo>` (`NotFound`), `list(store) -> Result<Vec<Repo>>` (por `updated_at` desc), `remove(store, id)`, `grant_permission(store, id) -> Result<Repo>`, `revoke_permission(store, id) -> Result<Repo>`, `set_exclusions(store, id, Vec<String>) -> Result<Repo>` (recorta espacios y descarta vacíos y duplicados)`}`.
  - `FileRead { path: String, operation: String, read_at: String }`; `RepoRepo::log_reads(store, repo_id, operation: &str, paths: &[String])`; `RepoRepo::reads(store, repo_id) -> Result<Vec<FileRead>>` (más recientes primero).

- [ ] **Step 1: Tests.** `migration_0002_creates_tables` (en `tests/store.rs`); `add_rejects_missing_dir`; `add_twice_returns_same_repo`; `add_stores_canonical_path` (añadir `tmp/a/../a` da la misma fila que `tmp/a`); `grant_then_revoke_permission`; `set_exclusions_trims_and_dedups`; `remove_cascades_technologies_and_reads_but_keeps_learnings` (inserta filas a mano; tras `remove`, el plan sigue con `repo_id` nulo); `log_reads_then_list`.
- [ ] **Step 2:** `cargo test -p learn-core --test repos --test store` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** tests y `cargo clippy --workspace --all-targets -- -D warnings` limpios.
- [ ] **Step 5: Commit** `feat(core): repos como fuente y migración del hito 2`.

### Task 2: Acceso al repo confinado (`RepoFs`)

**Files:**
- Create: `crates/learn-core/src/repo_fs.rs`
- Test: `crates/learn-core/tests/repo_fs.rs`

**Interfaces:**
- Consumes: `DEFAULT_EXCLUSIONS` (Task 1).
- Produces:
  - Constantes `MAX_FILE_BYTES = 256 * 1024`, `READ_MAX_LINES = 400`, `READ_MAX_BYTES = 32 * 1024`, `SEARCH_MAX_HITS = 50`, `SEARCH_LINE_MAX_CHARS = 200`.
  - `RepoFs::new(root: &Path, user_exclusions: &[String]) -> Result<RepoFs>` (canonicaliza la raíz).
  - `enum FsToolError { OutsideRoot, Excluded, NotFound, NotAFile, NotADirectory, Binary, TooLarge, InvalidRange }` con `Display` en inglés (es texto para el modelo).
  - `list_dir(&self, rel: &str) -> Result<Vec<DirEntry>, FsToolError>`, con `DirEntry { name, kind: EntryKind (File | Dir), size: Option<u64>, excluded: bool }`, ordenado por nombre. `""` y `"."` son la raíz. `.git` no aparece.
  - `read_file(&self, rel: &str, start_line: Option<u32>, end_line: Option<u32>) -> Result<FileSlice, FsToolError>`, con `FileSlice { path, start_line, end_line, total_lines, text, truncated }`. Líneas desde 1. Sin rango, empieza en la 1. Corta en lo que llegue antes: 400 líneas o 32 KB (sin partir una línea ni un carácter).
  - `search(&self, pattern: &str, path_glob: Option<&str>) -> Result<Vec<SearchHit>, FsToolError>`, con `SearchHit { path, line, text }`. `pattern` es una expresión regular; si no compila, se busca como texto literal. Recorre solo archivos legibles (no excluidos, no binarios, dentro del tamaño). Orden estable por ruta y línea.
  - `is_readable(&self, rel: &str) -> bool`.
  - Binario = contiene un byte NUL en los primeros 8 KB.
  - Las rutas que devuelven todas las funciones son relativas a la raíz, con `/`.

- [ ] **Step 1: Tests** (repo de prueba en `tempfile` con `.gitignore`, `.env`, subcarpetas, un binario, un archivo de 300 KB y enlaces simbólicos).
  - **(Review Focus 1)** `read_rejects_parent_escape` (`../x`, `a/../../x`), `read_rejects_absolute_path`, `read_rejects_symlink_pointing_outside` (enlace a un archivo fuera de la raíz → `OutsideRoot`), `list_rejects_symlinked_dir_outside`, `symlink_inside_root_is_allowed`.
  - **(Review Focus 2)** `read_rejects_env_and_key_files` (`.env`, `.env.local`, `conf/server.pem`, `./.env` → `Excluded`), `search_never_returns_excluded_files` (un secreto solo presente en `.env` y en un archivo ignorado por git no aparece), `list_marks_excluded_without_hiding` (`.env` sale con `excluded: true`).
  - `gitignored_file_is_excluded`, `nested_gitignore_is_respected`, `user_exclusion_pattern_applies` (`docs/**`), `no_gitignore_dir_works` (carpeta que no es repo git).
  - `binary_file_is_rejected`, `large_file_is_rejected`.
  - `read_range_and_caps`: archivo de 1 000 líneas; sin rango da líneas 1-400 y `truncated`; rango 990-1 200 da 990-1 000; rango 5-2 → `InvalidRange`.
  - `read_cap_does_not_split_utf8`.
  - `search_caps_at_50_hits`, `search_invalid_regex_falls_back_to_literal` (`foo(`), `search_path_glob_filters` (`**/*.rs`), `search_truncates_long_lines`.
- [ ] **Step 2:** `cargo test -p learn-core --test repo_fs` falla.
- [ ] **Step 3: Implementar.** Confinamiento: canonicalizar la ruta pedida y comprobar que empieza por la raíz canónica, antes de abrir nada.
- [ ] **Step 4:** tests y clippy limpios.
- [ ] **Step 5: Commit** `feat(core): acceso de solo lectura al repo, confinado y con exclusiones`.

### Task 3: Tipos de herramientas y proveedor Anthropic

**Files:**
- Create: `crates/learn-core/src/ai/tools.rs`
- Modify: `crates/learn-core/src/ai/{mod.rs,anthropic.rs,json.rs}`, `crates/learn-core/src/error.rs`
- Test: `crates/learn-core/tests/ai_anthropic.rs`, unit en `tools.rs`

**Interfaces:**
- Produces:
  - `ToolSpec { name: String, description: String, input_schema: serde_json::Value }`
  - `ToolCall { id: String, name: String, input: serde_json::Value }`
  - `ToolResult { call_id: String, name: String, content: String, is_error: bool }`
  - `enum AgentMessage { User(String), Assistant { text: String, tool_calls: Vec<ToolCall>, raw: Option<serde_json::Value> }, ToolResults(Vec<ToolResult>) }`. `raw` es el contenido del turno tal como lo devolvió el proveedor, para reenviarlo sin tocar.
  - `ToolRequest { model: String, system: Option<String>, messages: Vec<AgentMessage>, tools: Vec<ToolSpec>, max_tokens: Option<u32>, context_tokens: Option<u32> }`
  - `ToolResponse { text: String, tool_calls: Vec<ToolCall>, raw: Option<serde_json::Value>, usage: Usage }` y `fn into_message(self) -> AgentMessage`.
  - `Usage` gana `cached_input_tokens: u64` (`#[serde(default)]`, suma en `Add`) y `fn equivalent_input(&self) -> u64` = `input_tokens + cached_input_tokens / 10`.
  - `AiProvider::complete_with_tools(&self, req: ToolRequest) -> Result<ToolResponse, AiError>` (método obligatorio; en este task OpenAI y Ollama lo implementan devolviendo `AiError::ToolsUnsupported`, y los tasks 4 y 5 lo sustituyen).
  - `AiError::ToolsUnsupported` (kind `ai.toolsUnsupported`).
  - Anthropic:
    - Cuerpo: `tools: [{name, description, input_schema}]`, sin `tool_choice`, `cache_control: {"type": "ephemeral"}` en el nivel superior, `max_tokens` 16 000 por defecto, `.timeout(REQUEST_TIMEOUT)`.
    - `User(text)` → mensaje `user`. `Assistant` → mensaje `assistant` con `raw` si existe; si no, bloques `text` (si no está vacío) y `tool_use {id, name, input}`. `ToolResults` → un único mensaje `user` con un bloque `tool_result {tool_use_id, content, is_error}` por resultado, en el mismo orden.
    - Respuesta: `text` = concatenación de bloques `text`; `tool_calls` de los bloques `tool_use`; `raw` = el array `content` completo; `stop_reason: "refusal"` → `Refusal`.
    - Uso: `input_tokens` = `usage.input_tokens + usage.cache_creation_input_tokens`; `cached_input_tokens` = `usage.cache_read_input_tokens` (ausentes = 0). Se aplica también a `complete` y `stream`.

- [ ] **Step 1: Tests.**
  - Unit: `usage_equivalent_input` (1 000 + 5 000 de caché → 1 500); `usage_add_sums_cached`; `into_message_keeps_raw`.
  - `tools_request_body_shape`: el cuerpo lleva `tools` con `input_schema`, `cache_control`, y no lleva `tool_choice` ni `thinking`.
  - `tools_response_parses_calls_and_raw`: respuesta con bloques `thinking`, `text` y dos `tool_use` → dos `ToolCall`, texto, y `raw` igual al array recibido.
  - `assistant_turn_is_replayed_verbatim`: al enviar un `Assistant` con `raw`, el mensaje del cuerpo tiene ese `content` byte a byte (incluido el bloque `thinking`).
  - `tool_results_go_in_one_user_message`: dos resultados → un mensaje `user` con dos bloques `tool_result`, uno con `is_error: true`.
  - `usage_counts_cache_tokens`.
  - `tools_refusal_is_refusal`; `tools_401_is_auth`.
  - `error_kind_tools_unsupported` (`"ai.toolsUnsupported"`).
- [ ] **Step 2:** `cargo test -p learn-core` falla.
- [ ] **Step 3: Implementar.** Antes de escribir el cuerpo de Anthropic, consulta el skill `claude-api` (uso de herramientas y caché de prompts por HTTP) y sigue lo que diga si difiere de este task; anota la diferencia en el informe.
- [ ] **Step 4:** tests y clippy limpios.
- [ ] **Step 5: Commit** `feat(core): llamadas a herramientas en el contrato de IA y en Anthropic`.

### Task 4: Herramientas en el proveedor OpenAI

**Files:**
- Modify: `crates/learn-core/src/ai/openai.rs`
- Test: `crates/learn-core/tests/ai_openai.rs`

**Interfaces:**
- Consumes: tipos de Task 3.
- Produces: `OpenAiProvider::complete_with_tools`.
  - Cuerpo: `tools: [{type: "function", function: {name, description, parameters}}]`, sin `tool_choice`, `max_completion_tokens` si hay `max_tokens`, `.timeout(REQUEST_TIMEOUT)`.
  - `User` → `{role: "user"}`. `Assistant` → `{role: "assistant", content, tool_calls: [{id, type: "function", function: {name, arguments: <JSON como cadena>}}]}` (sin `tool_calls` si está vacío). `ToolResults` → un mensaje `{role: "tool", tool_call_id, content}` por resultado; `is_error` se refleja anteponiendo `ERROR: ` al contenido.
  - Respuesta: `text` de `message.content` (nulo = vacío); `tool_calls` de `message.tool_calls`. Si `arguments` no es JSON válido, `input` = `{"_invalid_arguments": "<cadena cruda>"}` (el bucle lo devolverá al modelo como error). `message.refusal` no nulo → `Refusal`.
  - Uso: `cached_input_tokens` = `usage.prompt_tokens_details.cached_tokens` (0 si falta) e `input_tokens` = `prompt_tokens` menos esa cifra. También en `complete` y `stream`.
  - Sin soporte: respuesta 400 o 404 cuyo cuerpo menciona `tool` (p. ej. "does not support tools", "tools is not supported") → `AiError::ToolsUnsupported`.

- [ ] **Step 1: Tests.** `tools_request_body_shape`; `tools_response_parses_calls`; `invalid_arguments_are_wrapped`; `tool_results_one_message_each_and_error_prefix`; `assistant_without_calls_omits_tool_calls`; `usage_splits_cached_tokens`; `http_400_about_tools_is_tools_unsupported`; `http_400_other_stays_http`.
- [ ] **Step 2:** `cargo test -p learn-core --test ai_openai` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** tests y clippy limpios.
- [ ] **Step 5: Commit** `feat(core): llamadas a herramientas en el proveedor OpenAI`.

### Task 5: Herramientas en el proveedor Ollama

**Files:**
- Modify: `crates/learn-core/src/ai/ollama.rs`
- Test: `crates/learn-core/tests/ai_ollama.rs`

**Interfaces:**
- Consumes: tipos de Task 3.
- Produces: `OllamaProvider::complete_with_tools`.
  - Cuerpo de `/api/chat`: `stream: false`, `tools` con la misma forma que OpenAI, y `options: {num_ctx: <context_tokens>}` cuando `context_tokens` trae valor. `.timeout(REQUEST_TIMEOUT)`.
  - `Assistant` → `{role: "assistant", content, tool_calls: [{function: {name, arguments: <objeto>}}]}`. `ToolResults` → un mensaje `{role: "tool", tool_name, content}` por resultado, con el prefijo `ERROR: ` si `is_error`.
  - Respuesta: `tool_calls` de `message.tool_calls` (los `arguments` ya son un objeto). Ollama no da id: se genera `call_<n>` por posición.
  - Sin soporte: respuesta 400 cuyo `error` contiene `does not support tools` → `AiError::ToolsUnsupported`.
  - Además, `complete` y `stream` reenvían `max_tokens` como `options.num_predict` (pendiente del hito 1) y `complete` trata un campo `error` en una respuesta 200 como `InvalidResponse`.

- [ ] **Step 1: Tests.** `tools_request_sets_num_ctx`; `tools_response_generates_ids`; `tool_results_use_tool_name`; `does_not_support_tools_is_tools_unsupported`; `max_tokens_becomes_num_predict`; `complete_error_field_on_200_is_invalid_response`.
- [ ] **Step 2:** `cargo test -p learn-core --test ai_ollama` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** tests y clippy limpios.
- [ ] **Step 5: Commit** `feat(core): llamadas a herramientas en el proveedor Ollama`.

### Task 6: Bucle de exploración

**Files:**
- Create: `crates/learn-core/src/explore.rs`
- Test: `crates/learn-core/tests/explore.rs`

**Interfaces:**
- Consumes: `RepoFs` (Task 2), `AiProvider::complete_with_tools` (Task 3), `tokio_util::sync::CancellationToken`.
- Produces:
  - `ExploreLimits { max_steps: u32, max_bytes: u64, max_input_tokens: u64, context_tokens: Option<u32> }`, con `ExploreLimits::for_provider(kind: ProviderKind)`: 30 / 200 KB / 400 000 / `None`; Ollama 15 / 60 KB / 400 000 / `Some(32_768)`.
  - `ExploreProgress { steps: u32, max_steps: u32, bytes_read: u64, max_bytes: u64, activity: Option<String> }` (camelCase). `activity` es una frase corta en inglés neutro del tipo `read_file src/main.rs` (la UI la muestra tal cual junto a su propio texto traducido).
  - `ExploreOutcome { result: serde_json::Value, usage: Usage, files_read: Vec<String> }` (`files_read` sin duplicados, en orden de primera lectura; cuentan los archivos de `read_file` y los de las coincidencias de `search`).
  - `enum ExploreError { ToolsUnsupported, Cancelled, NoResult, Ai(AiError) }`.
  - `async fn explore(provider: &dyn AiProvider, fs: &RepoFs, model: &str, system: &str, task: &str, result_schema: serde_json::Value, limits: ExploreLimits, cancel: &CancellationToken, on_progress: &(dyn Fn(ExploreProgress) + Send + Sync)) -> Result<ExploreOutcome, ExploreError>`.
  - `fn tool_specs(result_schema: &serde_json::Value) -> Vec<ToolSpec>`: `list_dir {path}`, `read_file {path, start_line?, end_line?}`, `search {pattern, path_glob?}` y `finish` con `input_schema = result_schema`.
- Algoritmo (lo que los tests no determinan):
  1. Mensajes iniciales: `[User(task)]`. En cada vuelta se llama a `complete_with_tools`, se acumula el uso y se añade `resp.into_message()`.
  2. Si hay una llamada a `finish`, su `input` es el resultado y se termina (se ignoran otras llamadas del mismo turno).
  3. Si no hay llamadas: se intenta `parse_json_lenient` sobre el texto; si vale, es el resultado. Si no vale y aún no se ha ejecutado ninguna herramienta, `ToolsUnsupported`. Si ya se habían ejecutado herramientas, se añade un `User` pidiendo que llame a `finish` (una sola vez); a la segunda, `NoResult`.
  4. Si hay llamadas: se ejecuta cada una contra `RepoFs` y se añade un `ToolResults` con todos los resultados en el mismo orden. Cada llamada ejecutada cuenta un paso. Herramienta desconocida, argumentos que no cumplen (incluido `_invalid_arguments`) o `FsToolError` → resultado con `is_error: true` y el mensaje; el bucle sigue.
  5. Los resultados se devuelven como JSON compacto. Los bytes leídos suman el tamaño del texto devuelto por `read_file` y `search`.
  6. Tras cada turno, si se alcanzó algún tope (`steps`, `bytes_read` o `usage.equivalent_input()`), el siguiente `ToolRequest` solo ofrece `finish` y lleva un `User` que lo explica. Si esa respuesta no trae `finish` ni JSON válido, `NoResult`.
  7. `cancel` se comprueba antes de cada llamada al proveedor y antes de cada herramienta → `Cancelled`.
  8. `ToolRequest.context_tokens = limits.context_tokens`; `max_tokens` 16 000.

- [ ] **Step 1: Tests** (con un `ScriptedToolProvider` de test, que devuelve respuestas preparadas y guarda las peticiones, y un repo en `tempfile`).
  - `happy_path_reads_then_finishes`: guion `list_dir` → `read_file` → `finish({...})`. Resultado correcto, `files_read == ["src/main.rs"]`, uso sumado, y se llamó a `on_progress` con `steps` 1 y 2.
  - `tool_results_keep_order_and_ids`: dos llamadas en un turno → un `ToolResults` con los dos `call_id` en orden.
  - **(Review Focus 3)** `text_only_first_turn_is_tools_unsupported`; `plain_json_answer_is_accepted` (primer turno con JSON válido y sin herramientas → resultado); `unknown_tool_returns_error_result_and_continues`; `invalid_arguments_return_error_result_and_continues`; `fs_error_is_returned_to_model` (pide `.env` → resultado `is_error` que contiene `Excluded`, y el bucle sigue).
  - **(Review Focus 4)** `step_cap_forces_finish_only_request`: con `max_steps: 2`, la tercera petición solo ofrece `finish`; `never_finishing_is_no_result`; `byte_cap_forces_finish`; `token_cap_forces_finish` (uso preparado por encima del tope).
  - `nudge_once_when_text_after_tools`: texto sin `finish` tras usar herramientas → un `User` de aviso; segunda vez → `NoResult`.
  - `cancel_before_call_is_cancelled`.
  - `provider_tools_unsupported_maps_to_explore_error`; `provider_error_is_ai`.
  - `search_hits_count_as_files_read`.
  - `ollama_limits`: `for_provider(Ollama)` = 15 pasos, 60 KB, `context_tokens: Some(32_768)`.
- [ ] **Step 2:** `cargo test -p learn-core --test explore` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** tests y clippy limpios.
- [ ] **Step 5: Commit** `feat(core): bucle de exploración del repo con herramientas y topes`.

### Task 7: Registro de operaciones y eventos

**Files:**
- Create: `crates/learn-core/src/ops.rs`
- Modify: `crates/learn-core/src/app.rs`, `lib.rs`, `Cargo.toml`
- Test: `crates/learn-core/tests/ops.rs`

**Interfaces:**
- Consumes: `ExploreProgress` (Task 6), `Usage`.
- Produces:
  - `enum OperationKind { Detect, Explore, Section }` y `enum OperationStatus { Running, Done, Failed, Cancelled }` (minúsculas).
  - `Operation { id: Uuid, kind: OperationKind, repo_id: Option<Uuid>, learning_id: Option<Uuid>, section_id: Option<Uuid>, status: OperationStatus, progress: Option<ExploreProgress>, error: Option<OperationError { kind: String, message: String }>, usage: Usage }` (camelCase).
  - `enum AppEvent { Operation(Operation), SectionDelta { operation_id: Uuid, section_id: Uuid, delta: String } }`, serializado como `{"type": "operation", ...}` / `{"type": "sectionDelta", ...}`.
  - `trait EventSink: Send + Sync { fn emit(&self, event: AppEvent); }` y `NullSink`.
  - `Operations::new(sink: Arc<dyn EventSink>)`, con:
    - `start(&self, kind, repo_id, learning_id, section_id) -> Result<(Uuid, CancellationToken)>`: `InvalidInput` si ya hay una operación `Running` con el mismo `kind` y el mismo objetivo (mismos tres ids). Emite el evento.
    - `progress(&self, id, ExploreProgress)`, `add_usage(&self, id, Usage)`, `finish(&self, id, Result<(), Error>)` (`Done`, o `Failed` con `kind` y `message` de `Error`; `Cancelled` si el error es de cancelación), `section_delta(&self, id, section_id, &str)`, `set_learning(&self, id, learning_id: Uuid)` (para la exploración que crea el plan al terminar). Todos emiten.
    - `cancel(&self, id) -> Result<()>` (dispara el token; `NotFound` si no existe).
    - `get(&self, id) -> Option<Operation>`, `list(&self) -> Vec<Operation>` (en curso y las terminadas de los últimos 10 minutos).
  - `Error::Cancelled` (kind `cancelled`).
  - `App` pasa a ser clonable y barata de clonar (`Arc` interno) para poder lanzar tareas con `tokio::spawn`. `App::new(store, secrets)` sigue existiendo (usa `NullSink`) y se añade `App::with_events(store, secrets, sink: Arc<dyn EventSink>)`. Métodos nuevos: `operations(&self) -> Vec<Operation>`, `cancel_operation(&self, id: Uuid) -> Result<()>`.
  - El registro vive solo en memoria: al reiniciar la app no queda ninguna operación en curso.

- [ ] **Step 1: Tests** (con un `RecordingSink` de test).
  - `start_emits_running_operation`; `progress_and_usage_update_and_emit`; `finish_ok_is_done`; `finish_err_is_failed_with_kind` (un `Error::Ai(AiError::Auth)` → `error.kind == "ai.auth"`); `finish_cancelled_is_cancelled`.
  - `duplicate_running_target_is_rejected`; `same_target_allowed_after_finish`.
  - `cancel_triggers_token`; `cancel_unknown_is_not_found`.
  - `section_delta_event_shape`: JSON `{"type":"sectionDelta","operationId":…,"sectionId":…,"delta":"ho"}`.
  - `operation_event_shape`: claves camelCase y `type: "operation"`.
  - **(Review Focus 5)** `registry_starts_empty`: un `Operations` nuevo no lista nada.
  - `app_is_clone_send_sync` (comprobación en compilación).
- [ ] **Step 2:** `cargo test -p learn-core --test ops` falla.
- [ ] **Step 3: Implementar.** Añade `tokio` (features `rt`, `sync`, `macros`) y `tokio-util` como dependencias.
- [ ] **Step 4:** `cargo test -p learn-core` (los tests del hito 1 siguen en verde) y clippy limpios.
- [ ] **Step 5: Commit** `feat(core): registro de operaciones en segundo plano y eventos`.

### Task 8: Tecnologías y detección

**Files:**
- Create: `crates/learn-core/src/technologies.rs`, `crates/learn-core/src/learn.rs`, `crates/learn-core/src/prompts/{mod.rs,detect_system.md,detect_task.md}`
- Modify: `crates/learn-core/src/app.rs`, `lib.rs`
- Test: `crates/learn-core/tests/technologies.rs`, `tests/detect.rs`

**Interfaces:**
- Consumes: Tasks 1, 2, 6 y 7; `build_provider`, `LearnerProfile::to_prompt_block`, `AppSettings::effective_content_language`.
- Produces:
  - `enum TechKind { Language, Framework, Tool, Concept, Internal }`, `enum Confidence { High, Doubt }`, `enum TechOrigin { Ai, User }`, `enum TechStatus { Proposed, Confirmed, Discarded }` (minúsculas; valores desconocidos al leer → `Concept`, `Doubt`, `Ai`, `Proposed`).
  - `Technology { id, repo_id, name, kind, reason, evidence: Vec<String>, confidence, question: Option<String>, origin, status }` (camelCase).
  - `fn name_key(name: &str) -> String`: recorta, pasa a minúsculas y colapsa espacios internos.
  - `DetectedTechnology { name, kind, reason, evidence, confidence, question }` y `fn detection_schema() -> serde_json::Value` (objeto `{technologies: [...]}`, con `additionalProperties: false`).
  - `TechRepo::{list(store, repo_id), get(store, id), add_keyword(store, repo_id, name) -> Result<Technology>` (origen `User`, estado `Confirmed`, tipo `Concept`; nombre vacío → `InvalidInput`; si ya existe por `name_key`, la devuelve pasándola a `Confirmed`)`, set_status(store, id, TechStatus) -> Result<Technology>, merge_detected(store, repo_id, Vec<DetectedTechnology>) -> Result<Vec<Technology>>}`.
  - Reglas de `merge_detected`: casa por `name_key`. Existente → actualiza `kind`, `reason`, `evidence`, `confidence` y `question`, y conserva `status` y `origin`. Nueva → `Proposed`, origen `Ai`. Se eliminan las de origen `Ai` y estado `Proposed` que ya no vienen y no tienen plan (`learnings.technology_id`). Una duda resuelta (estado distinto de `Proposed`) no vuelve a `Proposed`.
  - `App::add_repo(path: String) -> Result<Repo>`, `repos() -> Result<Vec<Repo>>`, `repo(id) -> Result<Repo>`, `remove_repo(id)`, `grant_repo_permission(id) -> Result<Repo>`, `revoke_repo_permission(id) -> Result<Repo>`, `set_repo_exclusions(id, Vec<String>) -> Result<Repo>`, `repo_reads(id) -> Result<Vec<FileRead>>`, `technologies(repo_id) -> Result<Vec<Technology>>`, `add_keyword(repo_id, name) -> Result<Technology>`, `set_technology_status(id, TechStatus) -> Result<Technology>`.
  - `App::start_detection(repo_id) -> Result<Uuid>` (id de operación). Síncrono hasta lanzar la tarea: exige permiso vigente (`InvalidInput` "sin permiso" si no), construye el proveedor con los ajustes guardados (errores de key salen aquí, antes de crear la operación) y registra la operación `Detect`. La tarea: `RepoFs::new` → `explore` con el prompt de detección → `merge_detected` → `log_reads(operation "detect")` → guarda el uso en `ai_usage` → `finish`. `ExploreError::ToolsUnsupported` → la operación falla con `Error::Ai(AiError::ToolsUnsupported)`.
  - Prompts en ficheros `.md` incluidos con `include_str!`. El de sistema lleva el bloque de perfil y pide responder en el idioma de contenido; el de tarea pide detectar lenguajes, frameworks, herramientas, conceptos y módulos internos, marcar como `doubt` lo incierto con una pregunta para el usuario, y terminar llamando a `finish`.

- [ ] **Step 1: Tests.**
  - `name_key_normalizes` (`"  Web   Socket "` → `"web socket"`).
  - `add_keyword_creates_confirmed_user_entry`; `add_keyword_blank_is_invalid`; `add_keyword_existing_confirms_it`.
  - `merge_inserts_new_as_proposed`; `merge_keeps_user_decisions` (descartada sigue descartada, con motivo actualizado); `merge_removes_stale_ai_proposals`; `merge_keeps_stale_with_learning`; `merge_keeps_user_keywords`; `merge_matches_case_insensitively` (`"tauri"` y `"Tauri"` son la misma).
  - `unknown_enum_values_fall_back`.
  - `detection_schema_is_strict` (`additionalProperties: false` en los dos niveles).
  - `start_detection_requires_permission`.
  - `start_detection_without_key_fails_before_creating_operation`.
  - `detection_end_to_end` (wiremock de Anthropic con el guion `list_dir` → `finish`): tras esperar a que la operación termine, hay tecnologías guardadas, una fila en `file_reads` por archivo leído, una fila en `ai_usage` con `operation = "detect"`, y los eventos recibidos acaban en `Done`.
  - `detection_tools_unsupported_fails_operation` (el modelo responde texto) → operación `Failed` con `error.kind == "ai.toolsUnsupported"`, y la lista de tecnologías queda como estaba.
  - `detection_cancel_keeps_previous_technologies`.
- [ ] **Step 2:** `cargo test -p learn-core --test technologies --test detect` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** tests y clippy limpios.
- [ ] **Step 5: Commit** `feat(core): tecnologías del repo y detección con IA`.

### Task 9: Planes y secciones

**Files:**
- Create: `crates/learn-core/src/learnings.rs`, `crates/learn-core/src/prompts/{plan_system.md,plan_task.md,explore_system.md,explore_task.md}`
- Modify: `crates/learn-core/src/learn.rs`, `app.rs`, `lib.rs`
- Test: `crates/learn-core/tests/learnings.rs`, `tests/plan.rs`

**Interfaces:**
- Consumes: Tasks 1, 6, 7 y 8; `complete_json`.
- Produces:
  - `Section { id, learning_id, position: u32, title, goal, concepts: Vec<String>, content: Option<String>, done: bool }` (camelCase).
  - `Learning { id, technology, technology_id: Option<Uuid>, repo_id: Option<Uuid>, repo_name: Option<String>, language: UiLanguage, has_repo_notes: bool, sections_total: u32, sections_done: u32, updated_at }`.
  - `LearningDetail { learning: Learning (aplanado), sections: Vec<Section>, usage: Usage }` (`usage` = suma de `ai_usage` del plan).
  - `PlanDraft { sections: Vec<SectionDraft { title, goal, concepts }> }` y `fn plan_schema() -> Value` (estricto; `minItems` 5 y `maxItems` 12).
  - `FocusedResult { notes: String, sections: Vec<SectionDraft> }` y `fn focused_schema() -> Value`.
  - `LearningRepo::{create(store, technology, technology_id, repo_id, language, repo_notes, sections) -> Result<Learning>, list(store), detail(store, id), find_by_technology(store, technology_id) -> Result<Option<Learning>>, delete(store, id), set_section_done(store, section_id, bool), move_section(store, section_id, Direction (Up | Down))` (intercambia posiciones; en un extremo no hace nada)`, remove_section(store, section_id)` (recoloca posiciones 1..n; quitar la última sección que queda → `InvalidInput`)`, replace_sections(store, learning_id, sections)` (borra las anteriores y su contenido)`, set_repo_notes(store, learning_id, notes), set_section_content(store, section_id, content), log_usage(store, learning_id, repo_id, operation, model, Usage)}`.
  - Un plan con menos de 5 secciones recibidas de la IA es `AiError::InvalidResponse`; con más de 12 se queda con las 12 primeras.
  - `App::start_learning(req: StartLearning { technology_id: Option<Uuid>, keyword: Option<String> }) -> Result<StartedLearning { learning_id: Option<Uuid>, operation_id: Option<Uuid> }>`:
    - Exactamente uno de los dos campos (`InvalidInput` si no).
    - `technology_id` con plan existente → devuelve ese `learning_id`, sin operación.
    - **Palabra clave, o tecnología de un repo sin permiso vigente:** plan directo con `complete_json` (prompt de plan + perfil); se crea el plan y se devuelve su `learning_id` sin operación (la llamada espera la respuesta de la IA).
    - **Tecnología de un repo con permiso:** se registra una operación `Explore`; la tarea hace la exploración enfocada, crea el plan con notas y secciones, y registra lecturas (`operation "explore"`) y uso. Devuelve `operation_id`; el `learning_id` llega en el evento final (la operación lleva `learning_id` al terminar).
    - `ToolsUnsupported` en la exploración enfocada → la tarea cae al plan directo sin notas y la operación termina `Done`.
  - `App::learnings() -> Result<Vec<Learning>>`, `learning(id) -> Result<LearningDetail>`, `delete_learning(id)`, `set_section_done(section_id, bool) -> Result<LearningDetail>`, `move_section(section_id, Direction) -> Result<LearningDetail>`, `remove_section(section_id) -> Result<LearningDetail>`.
  - `App::regenerate_plan(learning_id) -> Result<LearningDetail>`: nuevo plan directo usando las notas guardadas si existen; sustituye las secciones.
  - `App::reexplore_learning(learning_id) -> Result<Uuid>`: exige plan con repo y permiso vigente; operación `Explore` que actualiza las notas y sustituye las secciones.
  - El idioma del plan es `effective_content_language()` en el momento de crearlo.

- [ ] **Step 1: Tests.**
  - `create_and_detail_roundtrip`; `list_reports_progress` (2 de 5 hechas); `find_by_technology`.
  - `move_section_swaps_and_ignores_edges`; `remove_section_renumbers`; `remove_last_section_is_invalid`; `replace_sections_drops_content`.
  - `delete_cascades_sections`; `usage_sums_in_detail`.
  - `plan_schema_bounds`.
  - `start_learning_requires_exactly_one_target`.
  - `keyword_plan_is_created_directly` (wiremock): `learning_id` presente, sin operación, 5 secciones, idioma del ajuste, sin notas.
  - `plan_with_four_sections_is_invalid_response`; `plan_with_fifteen_sections_is_cut_to_twelve`.
  - `existing_plan_is_returned_without_ai_call` (el mock exige 0 peticiones).
  - `repo_technology_runs_focused_exploration` (guion `read_file` → `finish({notes, sections})`): la operación termina `Done` con `learning_id`, el plan tiene `has_repo_notes`, hay lecturas con `operation "explore"` y uso registrado.
  - `revoked_permission_falls_back_to_direct_plan` (no se lee ningún archivo).
  - `focused_tools_unsupported_falls_back_to_direct_plan`.
  - `regenerate_plan_reuses_notes_without_exploring` (el cuerpo de la petición contiene el texto de las notas; ninguna lectura nueva).
  - `reexplore_requires_permission`.
- [ ] **Step 2:** `cargo test -p learn-core --test learnings --test plan` falla.
- [ ] **Step 3: Implementar.** Los prompts piden: plan progresivo de 5 a 12 secciones para alguien con ese perfil; en el caso con repo, notas en Markdown con rutas y líneas y fragmentos citados de lo que se usa de esa tecnología en el repo.
- [ ] **Step 4:** tests y clippy limpios.
- [ ] **Step 5: Commit** `feat(core): planes de estudio por tecnología y sus secciones`.

### Task 10: Generación de secciones en streaming

**Files:**
- Create: `crates/learn-core/src/prompts/{section_system.md,section_task.md}`
- Modify: `crates/learn-core/src/learn.rs`, `app.rs`
- Test: `crates/learn-core/tests/section.rs`

**Interfaces:**
- Consumes: Tasks 7 y 9; `AiProvider::stream`.
- Produces:
  - `App::start_section(section_id: Uuid) -> Result<Uuid>`: registra una operación `Section` (con `learning_id` y `section_id`). La tarea llama a `stream`, emite un `SectionDelta` por cada trozo, y al terminar guarda el contenido completo, registra el uso (`operation "section"`) y termina `Done`.
  - Sirve tanto para generar por primera vez como para regenerar: el contenido anterior solo se sustituye cuando el nuevo ha terminado bien.
  - El prompt de sistema lleva: bloque de perfil, idioma del plan, la instrucción de usar analogías con los lenguajes que el usuario domina y, si hay notas, la de citar ejemplos del repo con su ruta. El de tarea lleva: tecnología, la lista completa de secciones (título y objetivo, marcando la actual), y las notas del repo si existen. Pide Markdown, sin repetir lo de secciones anteriores ni adelantar las siguientes.
  - `max_tokens` del stream: 16 000.

- [ ] **Step 1: Tests** (wiremock con cuerpo SSE de Anthropic).
  - `section_stream_emits_deltas_and_saves_content`: los eventos `SectionDelta` concatenados son el contenido guardado; operación `Done`; uso registrado.
  - `prompt_includes_profile_plan_and_notes`: el cuerpo de la petición contiene el nombre de un lenguaje del perfil, los títulos de todas las secciones y un fragmento de las notas.
  - `prompt_without_repo_has_no_notes_block`.
  - **(Review Focus 5)** `failed_stream_keeps_previous_content`: sección con contenido previo y un stream que falla a medias (evento `error`) → operación `Failed` y el contenido sigue siendo el anterior.
  - **(Review Focus 5)** `cancelled_stream_keeps_previous_content`.
  - `second_start_while_running_is_rejected`.
  - `unknown_section_is_not_found`.
- [ ] **Step 2:** `cargo test -p learn-core --test section` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test -p learn-core` y clippy limpios.
- [ ] **Step 5: Commit** `feat(core): contenido de sección generado en streaming`.

### Task 11: Comandos Tauri, eventos y selector de carpeta

**Files:**
- Create: `src-tauri/src/events.rs`
- Modify: `src-tauri/src/{commands.rs,main.rs}`, `src-tauri/Cargo.toml`, `src-tauri/capabilities/default.json`
- Test: `src-tauri/src/commands.rs` (unit)

**Interfaces:**
- Consumes: fachada `App` (Tasks 7 a 10).
- Produces:
  - `TauriSink` (implementa `EventSink`): emite cada `AppEvent` a la webview con el nombre de evento `app-event`.
  - `main.rs` crea la app con `App::with_events(...)`. El `AppHandle` no existe hasta `setup`, así que el sink guarda el handle en un `OnceLock` que se rellena en `setup`; antes de eso, los eventos se descartan.
  - Comandos nuevos (todos delegan en una línea): `add_repo(path)`, `list_repos`, `get_repo(id)`, `remove_repo(id)`, `grant_repo_permission(id)`, `revoke_repo_permission(id)`, `set_repo_exclusions(id, exclusions)`, `repo_reads(id)`, `default_exclusions` (devuelve `DEFAULT_EXCLUSIONS`), `list_technologies(repo_id)`, `add_keyword(repo_id, name)`, `set_technology_status(id, status)`, `start_detection(repo_id)`, `start_learning(req)`, `list_learnings`, `get_learning(id)`, `delete_learning(id)`, `set_section_done(section_id, done)`, `move_section(section_id, direction)`, `remove_section(section_id)`, `regenerate_plan(learning_id)`, `reexplore_learning(learning_id)`, `start_section(section_id)`, `list_operations`, `cancel_operation(id)`.
  - `pick_folder() -> Option<String>`: abre el selector nativo de carpetas con `tauri-plugin-dialog` (única excepción a "una línea"). Capacidad mínima necesaria en `capabilities/default.json`.
  - `COMMANDS` actualizado con todos los nombres.

- [ ] **Step 1: Test.** `all_commands_registered` con la lista completa (los 9 del hito 1 más los 26 nuevos); `app_event_name_is_stable` (`"app-event"`).
- [ ] **Step 2: Implementar.**
- [ ] **Step 3: Verificar.** `cargo test --workspace`, clippy limpio, `cargo build -p language-asist-learn` sin avisos. Arranque de 20 s con `XDG_DATA_HOME` temporal sin fallo. Revisión manual: `generate_handler!` coincide con `COMMANDS`.
- [ ] **Step 4: Commit** `feat(tauri): comandos y eventos del hito 2`.

### Task 12: Base de la UI: tipos, cliente, eventos y operaciones

**Files:**
- Create: `ui/src/operations.ts`, `ui/src/components/{Markdown,OperationProgress}.tsx`
- Modify: `ui/src/api/{types.ts,client.ts,tauriClient.ts,fakeClient.ts}`, `ui/src/App.tsx`, `ui/src/i18n/{es,en}.json`, `ui/src/styles.css`, `ui/package.json`
- Test: `ui/src/api/fakeClient.test.ts`, `ui/src/api/tauriClient.test.ts`, `ui/src/operations.test.tsx`, `ui/src/components/{Markdown,OperationProgress}.test.tsx`; `crates/learn-core/tests/ipc_contract.rs`

**Interfaces:**
- Consumes: comandos y evento `app-event` de Task 11. Los tipos reflejan exactamente los structs de Rust (léelos en `repos.rs`, `technologies.rs`, `learnings.rs`, `ops.rs`, `explore.rs`).
- Produces:
  - Tipos TS: `Repo`, `FileRead`, `Technology`, `TechKind`, `Confidence`, `TechOrigin`, `TechStatus`, `Learning`, `LearningDetail`, `Section`, `Direction`, `StartLearning`, `StartedLearning`, `Operation`, `OperationKind`, `OperationStatus`, `ExploreProgress`, `AppEvent`; `Usage` gana `cachedInputTokens`.
  - `ApiClient` gana un método por comando nuevo (mismo nombre en camelCase), más `subscribe(listener: (event: AppEvent) => void): () => void` y `pickFolder(): Promise<string | null>`.
  - `TauriClient.subscribe` usa `listen('app-event', …)` de `@tauri-apps/api/event`.
  - `FakeClient`: estado en memoria coherente con el núcleo, `emit(event)` para simular eventos, y ayudas para tests: `seedRepo`, `seedTechnologies`, `seedLearning`, `completeOperation(id, …)`. `startDetection`, `startLearning` con repo y `startSection` crean una operación `running` y no la terminan solas; el test la avanza con `emit`.
  - `ERROR_KINDS` y los textos `errors.*` ganan `cancelled` y `ai.toolsUnsupported` (este explica que el modelo no admite herramientas y qué hacer).
  - `ui/src/operations.ts`: `<OperationsProvider>` (se suscribe a `subscribe`, carga `listOperations()` al montar y mantiene un mapa por id y el texto acumulado por `sectionId` a partir de `SectionDelta`) y los hooks `useOperation(match: { kind, repoId?, learningId?, sectionId? }): Operation | undefined` (la más reciente que coincide) y `useSectionStream(sectionId): string`. Montado en `App` dentro del estado de app.
  - `<OperationProgress operation onCancel>`: actividad, "N/M pasos · X KB leídos", botón Cancelar; en `failed` muestra `ErrorMessage`.
  - `<Markdown source>`: `react-markdown` con `remark-gfm` y `rehype-highlight`; los enlaces no navegan dentro de la webview (se muestran como texto con su URL); sin HTML crudo.
  - Estilos base para Markdown (títulos, listas, tablas, bloques de código con desplazamiento horizontal, cita) y para la barra de progreso, reutilizando las variables existentes. La hoja de estilos de resaltado va empaquetada en local (sin CDN).
  - El test de contrato IPC de Rust se amplía con `Repo`, `Technology`, `Learning`, `LearningDetail`, `Section`, `Operation`, los dos `AppEvent` y `Usage`.

- [ ] **Step 1: Tests.**
  - `fakeClient`: flujo `seedRepo` → `grantRepoPermission` → `startDetection` devuelve id y `listOperations` la muestra `running`; `emit` de un evento `operation` con `done` la actualiza.
  - `tauriClient`: cada método nuevo invoca su comando con los argumentos esperados (tabla); `subscribe` registra `listen('app-event')` y su función de retorno cancela la escucha.
  - `operations`: un evento `operation` actualiza `useOperation`; tres `sectionDelta` se concatenan en `useSectionStream`; al llegar la operación `done` de esa sección el texto acumulado se limpia; al desmontar se cancela la suscripción.
  - `OperationProgress`: muestra "9/30" y "84 KB"; Cancelar llama a `onCancel`; con `failed` y `ai.toolsUnsupported` muestra su texto traducido.
  - `Markdown`: renderiza un bloque de código con su clase de lenguaje; una tabla GFM; un `<script>` en el texto no se convierte en elemento; un enlace no produce un `<a href>` navegable.
  - Claves i18n idénticas en es y en.
- [ ] **Step 2:** `pnpm -C ui test` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `pnpm -C ui test`, `pnpm -C ui build` y `cargo test -p learn-core --test ipc_contract` limpios, sin avisos.
- [ ] **Step 5: Commit** `feat(ui): cliente, eventos y operaciones del hito 2`.

### Task 13: Inicio y "Nuevo aprendizaje"

**Files:**
- Create: `ui/src/pages/NewLearning.tsx`, `ui/src/components/PermissionPanel.tsx`
- Modify: `ui/src/pages/Home.tsx`, `ui/src/App.tsx` (rutas), `ui/src/i18n/{es,en}.json`, `ui/src/styles.css`
- Test: `ui/src/pages/{Home,NewLearning}.test.tsx`, `ui/src/components/PermissionPanel.test.tsx`

**Interfaces:**
- Consumes: Task 12.
- Produces:
  - Rutas: `/new`, `/repos/:repoId`, `/learnings/:learningId` (las dos últimas apuntan a páginas provisionales con un título hasta los tasks 14 y 15).
  - `Home`: lista "Mis aprendizajes" (tecnología, nombre del repo si lo hay, "hechas/total" y barra de progreso; cada fila enlaza a su plan), lista "Repos" (nombre y enlace a su página), botón "Nuevo aprendizaje" → `/new`. Estados vacíos con texto. Se conserva el aviso de "Configura la IA".
  - `NewLearning`: dos opciones.
    - **Desde un repo local:** "Elegir carpeta…" llama a `pickFolder()`; con una ruta, `addRepo(path)` y muestra `PermissionPanel`. Si el repo ya tenía permiso, va directo a `/repos/:id`.
    - **Una tecnología:** campo de texto y "Crear plan" → `startLearning({ keyword })` → navega a `/learnings/:id`. Mientras espera, el botón está deshabilitado y se indica que se está generando el plan. Palabra vacía → error en cliente.
  - `<PermissionPanel repo onGranted onCancel>`: texto del permiso con el proveedor y modelo activos (indica "modelo local" con Ollama), la ruta, la lista de exclusiones por defecto (de `defaultExclusions()`), las del usuario con añadir y quitar, y los botones "Cancelar" y "Permitir y explorar". Este último guarda las exclusiones (`setRepoExclusions`), da el permiso (`grantRepoPermission`), lanza `startDetection` y llama a `onGranted` (que navega a la página del repo). "Cancelar" no da permiso; el repo queda añadido sin permiso.
  - Errores con `ErrorMessage`; confirmaciones con toasts de `sonner`.

- [ ] **Step 1: Tests.**
  - `Home`: sin datos muestra los estados vacíos; con datos muestra "3/8" y el nombre del repo; "Nuevo aprendizaje" lleva a `/new`.
  - `NewLearning`: palabra vacía muestra error y no llama a `startLearning`; con "docker" llama a `startLearning({ keyword: 'docker' })` y navega al plan; `pickFolder` que devuelve `null` no hace nada; con ruta llama a `addRepo` y muestra el panel de permiso; repo con permiso previo navega directo.
  - `PermissionPanel`: muestra la ruta y las exclusiones por defecto; añadir `docs/**` y permitir llama, en este orden, a `setRepoExclusions`, `grantRepoPermission` y `startDetection`; "Cancelar" no llama a ninguna de las tres; con Ollama aparece el texto de modelo local; si `startDetection` falla con `missingApiKey` se muestra el error y el permiso ya dado se mantiene.
- [ ] **Step 2:** `pnpm -C ui test` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `pnpm -C ui test` y `pnpm -C ui build` limpios.
- [ ] **Step 5: Commit** `feat(ui): inicio con aprendizajes y alta de repo o palabra clave`.

### Task 14: Página del repo

**Files:**
- Create: `ui/src/pages/RepoPage.tsx`, `ui/src/components/TechnologyList.tsx`
- Modify: `ui/src/App.tsx`, `ui/src/i18n/{es,en}.json`, `ui/src/styles.css`
- Test: `ui/src/pages/RepoPage.test.tsx`, `ui/src/components/TechnologyList.test.tsx`

**Interfaces:**
- Consumes: Tasks 12 y 13 (`PermissionPanel`).
- Produces `RepoPage` (`/repos/:repoId`):
  - Cabecera con nombre y ruta.
  - Sin permiso: muestra `PermissionPanel`.
  - Con una operación `detect` en curso para el repo (`useOperation`): `OperationProgress` con Cancelar (`cancelOperation`). Al terminar `done`, recarga las tecnologías. Si falla con `ai.toolsUnsupported`, muestra el aviso explicando que puede añadir palabras clave a mano.
  - `<TechnologyList>`: tres grupos.
    - **Tecnologías** (confianza alta o estado confirmado, no descartadas): nombre, tipo, motivo, evidencia (rutas) y botones "Aprender" y "Descartar".
    - **Dudas** (confianza `doubt` y estado `proposed`): la pregunta con "Sí" (`confirmed`) y "No" (`discarded`).
    - **Descartadas**, plegadas, con "Recuperar" (`confirmed`).
  - "Aprender" → `startLearning({ technologyId })`. Si devuelve `learningId`, navega al plan. Si devuelve `operationId`, muestra el progreso de esa operación `explore` en la fila y navega al plan cuando termina `done` (el `learningId` viene en la operación).
  - Añadir palabra clave (`addKeyword`), "Volver a detectar" (`startDetection`, deshabilitado sin permiso o con una detección en curso).
  - Sección plegable "Archivos leídos (N)" con ruta, operación y fecha (`repoReads`).
  - Permiso: fecha en que se dio, exclusiones del usuario editables y botones "Revocar permiso" o "Dar permiso". "Quitar repo" con confirmación (avisa de que los planes se conservan).

- [ ] **Step 1: Tests.**
  - `TechnologyList`: reparte entradas en los tres grupos; "Sí" en una duda llama a `setTechnologyStatus(id, 'confirmed')`; "Descartar" a `'discarded'`; "Recuperar" a `'confirmed'`.
  - `RepoPage` sin permiso muestra el panel de permiso y no la lista.
  - Con detección en curso muestra el progreso; al emitir `done` se vuelve a pedir `listTechnologies`.
  - Detección fallida con `ai.toolsUnsupported` muestra el aviso y deja añadir palabras clave.
  - "Aprender" con `learningId` navega a `/learnings/:id`; con `operationId` muestra progreso y navega al emitir `done` con `learningId`.
  - Añadir palabra clave vacía no llama a `addKeyword`; con texto, la entrada aparece.
  - "Volver a detectar" deshabilitado sin permiso.
  - "Revocar permiso" llama a `revokeRepoPermission` y deja de ofrecer "Volver a detectar".
  - "Quitar repo" pide confirmación y navega a Inicio.
  - La lista de archivos leídos muestra el número y las rutas.
- [ ] **Step 2:** `pnpm -C ui test` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `pnpm -C ui test` y `pnpm -C ui build` limpios.
- [ ] **Step 5: Commit** `feat(ui): página del repo con tecnologías, dudas y permiso`.

### Task 15: Página del plan

**Files:**
- Create: `ui/src/pages/LearningPage.tsx`, `ui/src/components/SectionList.tsx`
- Modify: `ui/src/App.tsx`, `ui/src/i18n/{es,en}.json`, `ui/src/styles.css`
- Test: `ui/src/pages/LearningPage.test.tsx`, `ui/src/components/SectionList.test.tsx`

**Interfaces:**
- Consumes: Task 12 (`Markdown`, `useOperation`, `useSectionStream`).
- Produces `LearningPage` (`/learnings/:learningId`, con la sección elegida en `?s=<sectionId>`):
  - Dos columnas (una sola en ventanas estrechas): a la izquierda `<SectionList>`; a la derecha la sección elegida.
  - `<SectionList>`: secciones numeradas con marca de hecha, la elegida resaltada, y "hechas/total" al pie. Por sección, un menú con "Subir", "Bajar" y "Quitar" (quitar pide confirmación; deshabilitado si solo queda una).
  - Sección elegida: título y objetivo. Al elegir una sección **sin contenido y sin operación en curso**, se llama a `startSection` automáticamente (una sola vez por sección y montaje). Mientras se genera, se muestra el texto de `useSectionStream` renderizado con `Markdown` y un indicador con Cancelar. Al terminar `done`, se recarga el detalle y se muestra el contenido guardado. Si falla, `ErrorMessage` y botón "Reintentar".
  - Botones: "Marcar como hecha" / "Marcar como pendiente" y "Regenerar" (pide confirmación; mientras se regenera sigue viéndose el contenido anterior hasta que termina).
  - Pie con uso: tokens del plan (entrada + salida) y, si acaba de terminar una generación de esa sección, los de esa operación.
  - Menú del plan: "Regenerar plan" (confirmación; avisa de que borra el contenido), "Volver a explorar" (solo si el plan tiene repo; deshabilitado sin permiso, con explicación), "Borrar plan" (confirmación; navega a Inicio).
  - Al entrar sin `?s`, se elige la primera sección no hecha.

- [ ] **Step 1: Tests.**
  - `SectionList`: marca las hechas, resalta la elegida, muestra "2/8"; "Subir" llama a `moveSection(id, 'up')`; "Quitar" pide confirmación; con una sola sección, "Quitar" está deshabilitado.
  - Al entrar sin `?s` se elige la primera no hecha.
  - Sección sin contenido llama a `startSection` una vez (aunque el componente se vuelva a renderizar); con contenido no la llama.
  - Los `sectionDelta` emitidos se ven en pantalla mientras la operación está `running`; al emitir `done` se pide `getLearning` y se muestra el contenido guardado.
  - Operación `failed` muestra el error y "Reintentar" vuelve a llamar a `startSection`.
  - "Regenerar" confirmado llama a `startSection` y el contenido anterior sigue visible hasta `done`.
  - "Marcar como hecha" llama a `setSectionDone(id, true)` y actualiza el contador.
  - "Regenerar plan" confirmado llama a `regeneratePlan`; "Volver a explorar" no aparece en un plan sin repo; "Borrar plan" confirmado llama a `deleteLearning` y navega a Inicio.
  - El pie muestra los tokens del plan.
- [ ] **Step 2:** `pnpm -C ui test` falla.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `pnpm -C ui test` y `pnpm -C ui build` limpios, sin avisos de `act`.
- [ ] **Step 5: Commit** `feat(ui): página del plan con secciones y contenido en streaming`.

### Task 16: Verificación de extremo a extremo

**Files:**
- Modify: `README.md`, `docs/superpowers/plans/2026-11-27-hito-1-pendientes.md` (o un fichero nuevo de pendientes del hito 2)

- [ ] **Step 1:** `cargo fmt --all --check`, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `pnpm -C ui test`, `pnpm -C ui build`: todo en verde.
- [ ] **Step 2:** Arranque de 20 s con `XDG_DATA_HOME` temporal, sin fallo. Comprobar que la CSP de producción no bloquea el resaltado de código (sin estilos ni scripts remotos).
- [ ] **Step 3:** `pnpm -C ui tauri build --bundles deb,appimage`.
- [ ] **Step 4:** README: flujo del hito 2, qué se envía a la IA y cuándo, exclusiones por defecto y topes. Lista "Pendiente de prueba manual": añadir este mismo repo, permitir, ver la detección en vivo, resolver una duda, "Aprender" una tecnología, abrir dos secciones, regenerar una, cancelar otra a medias, crear un plan por palabra clave, revocar el permiso, y revisar los archivos leídos.
- [ ] **Step 5: Commit** `docs: README y pendientes del hito 2`.
