# Hito 4 — Repasar: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Conceptos difíciles (a mano y sugeridos), tarjetas generadas por la IA, repaso práctico rehaciendo ejercicios y programación por cajas, con "Repaso de hoy" y "Mis conceptos".

**Architecture:** Un módulo `review` nuevo en `learn-core` (modelo, almacén SQLite, programación pura, detección por reglas, generación de tarjetas como operación del registro existente), expuesto por la fachada `App` y comandos finos de Tauri; en la UI, tipos y clientes nuevos, dos páginas y enganches en la lección, el ejercicio, Inicio y la cabecera.

**Tech Stack:** Rust (rusqlite + rusqlite_migration, `time`, `chrono` solo para la fecha local), Tauri 2, React 19 + TypeScript + react-router 7, i18next, vitest.

**Spec:** `docs/superpowers/specs/2026-12-01-hito-4-repasar-design.md` (incluida su sección "Decisiones del constructor"). La interfaz sigue `docs/guia-de-estilo.md`.

## Global Constraints

- Rama `hito-4-repasar`. Nunca `git push`. Commits en español terminados en `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Leer `CLAUDE.md` y, para cualquier cambio de UI, `docs/guia-de-estilo.md` (colores y medidas solo por variables; piezas existentes; oscuro y claro; AA; nombres accesibles; la ventana no se desplaza; textos en `es.json` y `en.json`).
- Intervalos de las cajas, en días, tras subir a la caja 1…5: **1, 3, 7, 16, 35**. Otra vez → caja 0, mañana. Bien → +1 (máx. 5). Fácil → +2 (máx. 5). Nuevo o aceptado → caja 0, hoy.
- "Hoy" = fecha local del equipo; el día cambia a medianoche.
- Detección: ≥ 2 "Comprobar" con `passed = false` (desde siempre; los de tiempo agotado o error de Docker no cuentan) **o** una pista pedida → concepto práctico **sugerido**, si no existe ya ninguno (en cualquier estado) para ese ejercicio.
- Tarjetas: 1 a 3 por concepto teórico; las escribe la IA una vez al activarse, con `max_tokens` ≈ 2000; nunca dos generaciones a la vez para un concepto; nunca al abrir una página.
- Repaso práctico = exactamente lo que hace "Restablecer archivos" (copia `_copia-<fecha>/` y archivos de partida) + guardar la hora de inicio.
- Nombre de un concepto creado solo desde texto: el texto cortado a 80 caracteres; el texto entero va en la nota.
- Nada de IA de pago sin acción del usuario; las pruebas no tocan los datos reales ni el llavero (usar `XDG_DATA_HOME` temporal); en Docker solo objetos con `lal=1`.
- Al final de cada tarea: `cargo test -p learn-core` (y `cargo test --workspace` si toca `src-tauri`), `cargo clippy --workspace --all-targets -- -D warnings`, y si toca `ui/`: `pnpm -C ui test`, `pnpm -C ui lint`, `pnpm -C ui build`.

## Review Focus

1. "Rehacer ejercicio" con un Prepare/Run/Check en curso sobre ese ejercicio → se rechaza con el mismo error que "Restablecer", sin tocar archivos ni `review_started_at`. (Task 2)
2. La IA devuelve JSON roto, tarjetas vacías o más de 3 → con roto o vacío el concepto queda sin tarjetas y la operación falla con `ai.*`; con más de 3 se guardan las 3 primeras. (Task 3)
3. Calificar un concepto borrado → `NotFound`; doble clic en un botón de calificar → una sola llamada. (Tasks 2 y 6)
4. Borrar un ejercicio con conceptos: el activo pasa a teórico sin ejercicio; los sugeridos y descartados se borran. Quitar una sección deja `section_id` nulo; borrar el plan borra sus conceptos. (Tasks 1 y 2)
5. Calificar "Otra vez" hoy → el concepto sale de la lista de hoy y vuelve mañana. (Task 1 y Task 6)

---

### Task 1: Modelo, almacén y programación por cajas

**Files:**
- Create: `crates/learn-core/src/store/migrations/0004_review.sql`
- Create: `crates/learn-core/src/review/mod.rs`, `crates/learn-core/src/review/schedule.rs`, `crates/learn-core/src/review/store.rs`
- Modify: `crates/learn-core/src/store/mod.rs` (registrar la migración), `crates/learn-core/src/lib.rs` (módulo y reexportes), `crates/learn-core/Cargo.toml` (`chrono = { version = "0.4", default-features = false, features = ["clock"] }`)

**Interfaces — Produces:**

```rust
// review/mod.rs — serde camelCase en structs, minúsculas en enums
pub enum ConceptKind { Theory, Practice }          // "theory" | "practice"
pub enum ConceptStatus { Suggested, Active, Dismissed }
pub enum ConceptSource { Manual, Auto }
pub enum SuggestionReason { FailedChecks, Hint }   // "failedChecks" | "hint"
pub enum Grade { Again, Good, Easy }
pub struct Card { pub id: Uuid, pub concept_id: Uuid, pub position: u32, pub question: String, pub answer: String }
pub struct CardInput { pub question: String, pub answer: String }
pub struct Concept {
    pub id: Uuid, pub learning_id: Uuid, pub technology: String,
    pub section_id: Option<Uuid>, pub section_title: Option<String>,
    pub exercise_id: Option<Uuid>, pub exercise_title: Option<String>,
    pub kind: ConceptKind, pub name: String, pub note: Option<String>,
    pub status: ConceptStatus, pub source: ConceptSource, pub reason: Option<SuggestionReason>,
    pub level: u8,                       // la "caja", 0..=5
    pub due_on: time::Date,              // serializa "YYYY-MM-DD"
    pub reviewed_at: Option<OffsetDateTime>, pub review_started_at: Option<OffsetDateTime>,
    pub review_count: u32, pub cards: Vec<Card>,
    pub created_at: OffsetDateTime, pub updated_at: OffsetDateTime,
}
pub struct ReviewSummary { pub due: u32, pub suggested: u32 }

// review/schedule.rs (puro)
pub const INTERVALS_DAYS: [i64; 5] = [1, 3, 7, 16, 35];
pub const MAX_LEVEL: u8 = 5;
pub fn schedule(level: u8, grade: Grade, today: time::Date) -> (u8, time::Date);
pub fn local_today() -> time::Date;   // chrono::Local → time::Date

// review/store.rs
pub struct ConceptRepo;
impl ConceptRepo {
    pub(crate) fn insert_in(conn: &Connection, new: NewConcept) -> Result<Uuid>;
    pub(crate) fn get_in(conn: &Connection, id: Uuid) -> Result<Concept>;          // NotFound
    pub(crate) fn list_in(conn: &Connection) -> Result<Vec<Concept>>;             // todos, por plan y nombre
    pub(crate) fn due_in(conn: &Connection, today: time::Date) -> Result<Vec<Concept>>; // activos, due_on <= today, por due_on y plan
    pub(crate) fn summary_in(conn: &Connection, today: time::Date) -> Result<ReviewSummary>;
    pub(crate) fn find_active_theory_in(conn: &Connection, learning_id: Uuid, name: &str) -> Result<Option<Concept>>; // sin distinguir mayúsculas
    pub(crate) fn find_for_exercise_in(conn: &Connection, exercise_id: Uuid) -> Result<Option<Concept>>;
    pub(crate) fn update_in(conn: &Connection, id: Uuid, change: ConceptChange) -> Result<()>;
    pub(crate) fn replace_cards_in(conn: &Connection, id: Uuid, cards: &[CardInput]) -> Result<()>;
    pub(crate) fn add_review_in(conn: &Connection, id: Uuid, grade: Grade, level_before: u8, level_after: u8) -> Result<()>;
    pub(crate) fn delete_in(conn: &Connection, id: Uuid) -> Result<()>;
    pub(crate) fn detach_exercise_in(conn: &Connection, exercise_id: Uuid) -> Result<()>; // Review Focus 4
}
```

`NewConcept` y `ConceptChange` los define el implementador (campos de la tabla). Tablas `concepts`, `concept_cards` y `concept_reviews` según el modelo del diseño: `learning_id` con `ON DELETE CASCADE`, `section_id` y `exercise_id` con `ON DELETE SET NULL`, tarjetas y repasos con `ON DELETE CASCADE` desde el concepto; la columna de la caja se llama `level`.

- [ ] **Step 1: Tests que fallan de `schedule`** (en `schedule.rs`): con `today = 2026-12-01`: `(0, Again)` → `(0, 2026-12-02)`; `(3, Again)` → `(0, 2026-12-02)`; `(0, Good)` → `(1, 2026-12-02)`; `(1, Good)` → `(2, 2026-12-04)`; `(4, Good)` → `(5, 2027-01-05)`; `(5, Good)` → `(5, 2027-01-05)`; `(0, Easy)` → `(2, 2026-12-04)`; `(4, Easy)` → `(5, 2027-01-05)`.
- [ ] **Step 2: Verlos fallar** (`cargo test -p learn-core review::schedule`), implementar, verlos pasar.
- [ ] **Step 3: Tests que fallan del almacén** (en `store.rs`, con un `Store` en memoria y un plan, sección y ejercicio de prueba creados con los repos existentes): insertar y leer con tarjetas; `due_in` devuelve solo activos con `due_on <= today` (un sugerido y uno de mañana no salen); `summary_in` cuenta pendientes y sugeridos; `find_active_theory_in` ignora mayúsculas; `replace_cards_in` sustituye en orden; borrar el plan borra sus conceptos; quitar la sección deja `section_id` nulo; **Review Focus 4:** `detach_exercise_in` convierte el activo en teórico sin ejercicio y borra los sugeridos y descartados de ese ejercicio.
- [ ] **Step 4: Verlos fallar, implementar migración y repo, verlos pasar.**
- [ ] **Step 5: Verificar** `cargo test -p learn-core && cargo clippy --workspace --all-targets -- -D warnings`.
- [ ] **Step 6: Commit** `feat(core): conceptos de repaso, su almacén y la programación por cajas`.

---

### Task 2: Entradas, detección y acciones del repaso en la fachada

**Files:**
- Create: `crates/learn-core/src/review/actions.rs`
- Modify: `crates/learn-core/src/app.rs` (métodos nuevos), `crates/learn-core/src/learn/practice.rs` (detección tras guardar un "Comprobar"), `crates/learn-core/src/learn/tutor.rs` (detección tras guardar la pregunta de una pista), `crates/learn-core/src/exercises.rs` (`delete_in` llama a `ConceptRepo::detach_exercise_in` en la misma transacción)

**Interfaces:**
- Consumes: todo lo de Task 1; `learn::reset_exercise` (lo que usa `App::reset_exercise`).
- Produces (fachada `App`, todos `Result<…>`):

```rust
pub fn add_section_concepts(&self, section_id: Uuid, names: Vec<String>, note: Option<String>) -> Result<Vec<Concept>>;
pub fn add_exercise_concept(&self, exercise_id: Uuid) -> Result<Concept>;
pub fn accept_concept(&self, id: Uuid) -> Result<Concept>;
pub fn dismiss_concept(&self, id: Uuid) -> Result<Concept>;
pub fn update_concept(&self, id: Uuid, name: String, note: Option<String>) -> Result<Concept>;
pub fn set_concept_cards(&self, id: Uuid, cards: Vec<CardInput>) -> Result<Concept>;
pub fn delete_concept(&self, id: Uuid) -> Result<()>;
pub fn restart_concept(&self, id: Uuid) -> Result<Concept>;
pub fn grade_concept(&self, id: Uuid, grade: Grade) -> Result<Concept>;
pub fn begin_practice_review(&self, id: Uuid) -> Result<Option<String>>; // lo que devuelve reset_exercise
pub fn concepts(&self) -> Result<Vec<Concept>>;
pub fn due_concepts(&self) -> Result<Vec<Concept>>;
pub fn review_summary(&self) -> Result<ReviewSummary>;
// en review/actions.rs, para los ganchos:
pub(crate) fn suggest_if_stuck_in(conn: &Connection, exercise_id: Uuid) -> Result<()>;
```

Reglas (del diseño): `add_section_concepts` crea teóricos activos (nombres recortados, vacíos ignorados; sin nombres y con nota → nombre = nota cortada a 80); si ya existe un teórico activo con ese nombre en el plan, no duplica y añade la nota si es distinta; devuelve los conceptos afectados; `InvalidInput` si no queda ningún nombre. `add_exercise_concept` exige ejercicio `ready` o `passed` (`InvalidInput` si no); si ya hay uno para el ejercicio, lo activa si estaba sugerido o descartado y lo devuelve. `grade_concept` aplica `schedule` con `local_today()`, suma `review_count`, guarda `reviewed_at`, limpia `review_started_at` y añade una fila de historial; solo activos (`InvalidInput` si no). `begin_practice_review` exige concepto práctico activo con ejercicio, llama a la misma función que `reset_exercise` y solo si va bien guarda `review_started_at = ahora`.

En esta tarea `add_section_concepts` y `accept_concept` **no** lanzan la generación de tarjetas (la añade Task 3).

- [ ] **Step 1: Tests que fallan** (en `review/actions.rs` o un `tests` del módulo, con la fachada sobre un `XDG_DATA_HOME` temporal como los tests existentes de `app.rs`):
  - `add_section_concepts` con `["argTypes", "ARGTYPES ", ""]` crea uno; repetir con nota nueva no duplica y guarda la nota; solo nota de 120 caracteres → nombre de 80 y nota entera; sin nombres ni nota → `InvalidInput`.
  - `add_exercise_concept` sobre un ejercicio `outlined` → `InvalidInput`; sobre uno `ready` crea práctico activo de caja 0 y hoy; repetir devuelve el mismo; sobre uno con sugerencia descartada lo activa.
  - Detección: un "Comprobar" fallido no sugiere; el segundo sí (`reason = failedChecks`); uno con tiempo agotado no cuenta; una pista sugiere (`reason = hint`); con un concepto descartado no se vuelve a sugerir.
  - `grade_concept(Again)` deja el concepto fuera de `due_concepts()` y con `due_on` = mañana (**Review Focus 5**); `grade_concept` sobre un id borrado → `NotFound` (**Review Focus 3**); sobre un sugerido → `InvalidInput`.
  - `begin_practice_review` mueve los archivos a `_copia-…`, restaura los de partida y fija `review_started_at`; **Review Focus 1:** con una operación `Check` registrada sobre el ejercicio, falla con el mismo error que `reset_exercise` y no cambia `review_started_at`.
  - Borrar el ejercicio deja el concepto activo como teórico sin ejercicio.
  - `review_summary` cuenta pendientes de hoy y sugeridos.
- [ ] **Step 2: Verlos fallar.**
- [ ] **Step 3: Implementar** `review/actions.rs`, los métodos de `App` y los ganchos: la detección se llama dentro de la misma transacción que guarda el intento de "Comprobar" con `passed = Some(false)` y la pregunta del usuario de una pista.
- [ ] **Step 4: Verificar** `cargo test -p learn-core && cargo clippy --workspace --all-targets -- -D warnings`.
- [ ] **Step 5: Commit** `feat(core): apuntar, sugerir, calificar y rehacer conceptos de repaso`.

---

### Task 3: Tarjetas generadas por la IA

**Files:**
- Create: `crates/learn-core/src/review/cards.rs`, `crates/learn-core/src/prompts/cards_system.md`, `crates/learn-core/src/prompts/cards_task.md`
- Modify: `crates/learn-core/src/ops.rs` (`OperationKind::Cards`, `OperationTarget.concept_id`), `crates/learn-core/src/prompts/mod.rs`, `crates/learn-core/src/app.rs`

**Interfaces:**
- Consumes: Task 1 y 2; el patrón de `prepare_section`/`run_section` (preparación síncrona que valida y devuelve un trabajo, ejecución asíncrona con `start_operation`) y la salida JSON con usos de `ai/json.rs`.
- Produces:

```rust
// ops.rs
OperationKind::Cards                     // "cards"; exercise_class() = None
OperationTarget { …, pub concept_id: Option<Uuid> }   // "conceptId"
// app.rs
pub fn start_concept_cards(&self, id: Uuid) -> Result<Uuid>;
```

`start_concept_cards`: concepto teórico activo (`InvalidInput` si no); IA configurada con key (el mismo error que las demás operaciones si no); una operación `Cards` en curso para ese concepto → el error de operación duplicada existente. Contexto: nombre, nota, título, objetivo y contenido de la sección si los hay, bloque del perfil, idioma de la interfaz. Respuesta JSON `{"cards":[{"question":"…","answer":"…"}]}`; descarta tarjetas con pregunta o respuesta vacías, se queda con las 3 primeras; si no queda ninguna, falla con `ai.*` sin tocar las tarjetas existentes. Guarda con `replace_cards_in` y registra el uso como las demás operaciones.

Además: `add_section_concepts` y `accept_concept` lanzan `start_concept_cards` para cada concepto teórico activo **sin tarjetas** que hayan creado o activado; si no se puede lanzar (sin IA, sin key), se ignora y el concepto queda sin tarjetas.

- [ ] **Step 1: Tests que fallan** con el proveedor de IA falso existente: respuesta válida de 2 tarjetas → guardadas en orden y operación `done`; respuesta con 4 → 3; **Review Focus 2:** JSON roto o todas vacías → operación `failed` con kind `ai.*` y el concepto sin tarjetas; dos `start_concept_cards` seguidos para el mismo concepto → el segundo falla sin crear operación; para dos conceptos distintos → dos operaciones; sobre un práctico → `InvalidInput`; `add_section_concepts` con IA configurada lanza una operación `Cards` por concepto nuevo y, sin key, devuelve los conceptos igualmente.
- [ ] **Step 2: Verlos fallar, implementar, verlos pasar.**
- [ ] **Step 3: Verificar** `cargo test -p learn-core && cargo clippy --workspace --all-targets -- -D warnings`.
- [ ] **Step 4: Commit** `feat(core): tarjetas de repaso escritas por la IA`.

---

### Task 4: Comandos de Tauri y cliente de la UI

**Files:**
- Modify: `src-tauri/src/commands.rs`, `src-tauri/src/main.rs` (registro)
- Modify: `ui/src/api/types.ts`, `ui/src/api/client.ts` (interfaz `ApiClient`), `ui/src/api/tauriClient.ts`, `ui/src/api/fakeClient.ts` (+ su test), `ui/src/api/tauriClient.test.ts`
- Modify: `ui/src/operations.ts` si el tipo de operación enumera los kinds (añadir `'cards'` y `conceptId` en el objetivo)

**Interfaces — Produces (UI):**

```ts
export type ConceptKind = 'theory' | 'practice'
export type ConceptStatus = 'suggested' | 'active' | 'dismissed'
export type Grade = 'again' | 'good' | 'easy'
export interface Card { id: string; conceptId: string; position: number; question: string; answer: string }
export interface CardInput { question: string; answer: string }
export interface Concept { id; learningId; technology; sectionId: string | null; sectionTitle: string | null;
  exerciseId: string | null; exerciseTitle: string | null; kind: ConceptKind; name: string; note: string | null;
  status: ConceptStatus; source: 'manual' | 'auto'; reason: 'failedChecks' | 'hint' | null;
  level: number; dueOn: string; reviewedAt: string | null; reviewStartedAt: string | null;
  reviewCount: number; cards: Card[]; createdAt: string; updatedAt: string }
export interface ReviewSummary { due: number; suggested: number }
// ApiClient
addSectionConcepts(sectionId: string, names: string[], note: string | null): Promise<Concept[]>
addExerciseConcept(exerciseId: string): Promise<Concept>
acceptConcept(id: string): Promise<Concept>
dismissConcept(id: string): Promise<Concept>
updateConcept(id: string, name: string, note: string | null): Promise<Concept>
setConceptCards(id: string, cards: CardInput[]): Promise<Concept>
deleteConcept(id: string): Promise<void>
restartConcept(id: string): Promise<Concept>
gradeConcept(id: string, grade: Grade): Promise<Concept>
beginPracticeReview(id: string): Promise<string | null>
listConcepts(): Promise<Concept[]>
dueConcepts(): Promise<Concept[]>
reviewSummary(): Promise<ReviewSummary>
startConceptCards(id: string): Promise<string>
```

Comandos de Tauri con los mismos nombres en snake_case (`add_section_concepts`, …), finos, sobre los métodos de Task 2 y 3. El cliente falso replica las reglas de Task 1–2 en memoria (cajas con los mismos intervalos, deduplicación, sugerencias al fallar dos "Comprobar" o pedir pista en sus ejercicios falsos) y, para las tarjetas, crea 2 tarjetas fijas y marca la operación `cards` como terminada.

- [ ] **Step 1: Tests que fallan:** en `tauriClient.test.ts`, cada método llama a su comando con los argumentos en camelCase que espera Tauri; en `fakeClient.test.ts`, deduplicación, calificar con los intervalos de los Global Constraints, `dueConcepts` sin los de mañana, sugerencia tras dos "Comprobar" fallidos.
- [ ] **Step 2: Verlos fallar, implementar, verlos pasar.**
- [ ] **Step 3: Verificar** `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && pnpm -C ui test && pnpm -C ui lint && pnpm -C ui build`.
- [ ] **Step 4: Commit** `feat: comandos y cliente del repaso`.

---

### Task 5: "Me cuesta" en la lección y en el ejercicio

**Files:**
- Create: `ui/src/components/StruggleButton.tsx` (+ test)
- Modify: `ui/src/components/SectionContent.tsx`, `ui/src/components/ExerciseMenu.tsx` (+ tests afectados), `ui/src/styles.css`, `ui/src/i18n/es.json`, `ui/src/i18n/en.json`

**Interfaces:**
- Consumes: `addSectionConcepts`, `addExerciseConcept`, `listConcepts` (Task 4).
- Produces: `<StruggleButton section={section} />`; evento de la app para refrescar contadores: una función `notifyReviewChanged()` en `ui/src/components/reviewEvents.ts` que dispara un `CustomEvent('lal:review-changed')` en `window`, y `useReviewChanged(callback)` para escucharlo (los usan Task 6, 7 y 8).

Textos: botón "Me cuesta" / "I'm struggling"; título del panel "¿Qué te cuesta?" / "What's hard for you?"; campo "¿Qué no te queda claro? (opcional)" / "What isn't clear? (optional)"; "Añadir a mis repasos" / "Add to my reviews"; aviso "Añadido a tus repasos" / "Added to your reviews"; en el menú del ejercicio "Me cuesta" y, si ya existe activo, "Ya está en tus repasos" / "Already in your reviews" (deshabilitado).

- [ ] **Step 1: Tests que fallan:** el botón (`.button--quiet`) solo aparece con contenido generado y sin generación en curso; abre un panel flotante con una píldora seleccionable (`aria-pressed`) por concepto clave de la sección; "Añadir" está deshabilitado sin píldoras ni texto; con dos píldoras y nota llama una vez a `addSectionConcepts(sectionId, [a, b], nota)`, cierra, avisa y llama a `notifyReviewChanged`; con solo texto llama con `[]` y la nota; Escape cierra sin llamar. En el menú del ejercicio: con ejercicio `ready` la entrada llama a `addExerciseConcept`; con `outlined` no aparece; si `listConcepts` ya tiene uno activo para el ejercicio, sale deshabilitada con "Ya está en tus repasos".
- [ ] **Step 2: Verlos fallar, implementar, verlos pasar.** El panel usa `@floating-ui/react` como `RowMenu` (foco atrapado, Escape, clic fuera). Las píldoras usan `.chip` con estado seleccionado en acento.
- [ ] **Step 3: Verificar** `pnpm -C ui test && pnpm -C ui lint && pnpm -C ui build`.
- [ ] **Step 4: Commit** `feat(ui): "Me cuesta" en la lección y en el ejercicio`.

---

### Task 6: Repaso de hoy y modo repaso del ejercicio

**Files:**
- Create: `ui/src/pages/ReviewPage.tsx` (+ test), `ui/src/components/ReviewCard.tsx`, `ui/src/components/ReviewGradeButtons.tsx`, `ui/src/components/PracticeReviewBanner.tsx` (+ tests)
- Modify: `ui/src/App.tsx` (ruta `repaso`), `ui/src/pages/ExercisePage.tsx` (lee `?repaso=` y pinta el aviso), `ui/src/styles.css`, i18n

**Interfaces:**
- Consumes: `dueConcepts`, `gradeConcept`, `beginPracticeReview`, `startConceptCards`, `listConcepts`, `notifyReviewChanged` (Tasks 4–5); `ConfirmButton`, `ProgressBar`, `Markdown`, `OperationProgress`, `useOperation`.
- Produces: rutas `/repaso` y `/exercises/:id?repaso=<conceptId>`; `<ReviewGradeButtons concept onGraded busy? passed? />` (Otra vez / Bien / Fácil con "mañana", "en N días" calculado con los intervalos; solo usa los botones, no calcula la programación).

Textos (es / en): "Repaso de hoy" / "Today's review"; "{{n}} de {{total}}" ; "Mostrar respuesta" / "Show answer"; "Otra vez" / "Again"; "Bien" / "Good"; "Fácil" / "Easy"; "mañana" / "tomorrow"; "en {{n}} días" / "in {{n}} days"; "Rehacer ejercicio" / "Redo exercise"; confirmación "Se guarda lo que tienes en una copia y vuelves a los archivos de partida." / "Your files are saved to a copy and you start again from the starter files."; "Generar tarjetas" / "Generate cards"; "Saltar" / "Skip"; "Repasando «{{name}}»" / "Reviewing “{{name}}”"; "Repaso hecho por hoy" / "Done for today"; "{{n}} vuelven mañana" / "{{n}} come back tomorrow"; "No se puede rehacer ahora: {{reason}}. Califícate igualmente." / "It can't be redone right now: {{reason}}. Grade yourself anyway."; "Nada que repasar hoy" / "Nothing to review today".

- [ ] **Step 1: Tests que fallan** (cliente falso):
  - sin pendientes: "Nada que repasar hoy" y enlace a Mis conceptos.
  - teórico: muestra la pregunta de la tarjeta `review_count % cards.length`; "Mostrar respuesta" descubre la respuesta y los tres botones con "mañana", "en 3 días"… según su caja; calificar llama una vez a `gradeConcept` y pasa al siguiente (**Review Focus 3:** doble clic → una llamada); "2 de 3" y la barra avanzan; al acabar, "Repaso hecho por hoy".
  - teórico sin tarjetas: "Generar tarjetas" llama a `startConceptCards`, muestra el progreso y, al terminar la operación, la pregunta; "Saltar" pasa al siguiente sin calificar.
  - práctico: "Rehacer ejercicio" pide confirmación, llama a `beginPracticeReview` y navega a `/exercises/<id>?repaso=<conceptId>`; con el ejercicio no preparado muestra el motivo y los tres botones.
  - página del ejercicio con `?repaso=`: aviso "Repasando «…»"; ejercicio con tests: Bien/Fácil deshabilitados hasta que hay un intento `check` con `passed` y `createdAt` posterior a `reviewStartedAt`; Otra vez siempre activo; `reviewOnly`: los tres activos; calificar vuelve a `/repaso`.
  - **Review Focus 5:** tras "Otra vez" el concepto no reaparece en la misma sesión.
- [ ] **Step 2: Verlos fallar, implementar, verlos pasar.** La sesión carga `dueConcepts()` al entrar y avanza por esa lista; no vuelve a pedirla tras cada calificación.
- [ ] **Step 3: Verificar** `pnpm -C ui test && pnpm -C ui lint && pnpm -C ui build`.
- [ ] **Step 4: Commit** `feat(ui): repaso de hoy y modo repaso del ejercicio`.

---

### Task 7: Mis conceptos

**Files:**
- Create: `ui/src/pages/ConceptsPage.tsx` (+ test), `ui/src/components/ConceptEditor.tsx`
- Modify: `ui/src/App.tsx` (ruta `repaso/conceptos`), `ui/src/styles.css`, i18n

**Interfaces:**
- Consumes: `listConcepts`, `acceptConcept`, `dismissConcept`, `updateConcept`, `setConceptCards`, `deleteConcept`, `restartConcept`, `startConceptCards`, `notifyReviewChanged`; `RowMenu`, `ConfirmButton`, `ProgressBar`.
- Produces: ruta `/repaso/conceptos`.

Textos: "Mis conceptos" / "My concepts"; "Sugerencias" / "Suggestions"; motivos "Has fallado varias comprobaciones" / "You failed several checks" y "Pediste una pista" / "You asked for a hint"; "Añadir" / "Add"; "Descartar" / "Dismiss"; "Teórico" / "Theory"; "Práctico" / "Practice"; "vuelve hoy" / "due today"; "vuelve mañana" / "due tomorrow"; "vuelve en {{n}} días" / "due in {{n}} days"; "Editar" / "Edit"; "Reiniciar" / "Restart"; "Borrar" / "Delete"; "{{n}} descartados" / "{{n}} dismissed"; "Ver" / "Show".

- [ ] **Step 1: Tests que fallan:** sugerencias arriba con su motivo y Añadir/Descartar (cada uno llama a su método, refresca y notifica); activos agrupados por plan (encabezado = tecnología) con píldora de tipo, sección o ejercicio, "vuelve …" y una `ProgressBar` de caja (`done = level`, `total = 5`); menú de fila con Editar (nombre, nota y tarjetas: añadir, quitar, editar hasta 3; guardar llama a `updateConcept` y `setConceptCards`), Reiniciar y Borrar (con `ConfirmButton`); contador de descartados con "Ver" que los muestra con "Añadir".
- [ ] **Step 2: Verlos fallar, implementar, verlos pasar.**
- [ ] **Step 3: Verificar** `pnpm -C ui test && pnpm -C ui lint && pnpm -C ui build`.
- [ ] **Step 4: Commit** `feat(ui): mis conceptos`.

---

### Task 8: Inicio, cabecera, guía y pasada final

**Files:**
- Create: `ui/src/components/ReviewHomeCard.tsx` (+ test)
- Modify: `ui/src/pages/Home.tsx`, `ui/src/components/Layout.tsx` (+ tests), `ui/src/pages/StyleGuide.tsx`, `docs/guia-de-estilo.md` (piezas nuevas reutilizables: panel "Me cuesta", botones de calificación), `README.md` (sección del repaso), i18n
- Create: `docs/superpowers/plans/2026-12-01-hito-4-pendientes.md`

**Interfaces:**
- Consumes: `reviewSummary`, `useReviewChanged` (Tasks 4–5).

Textos: cabecera "Repaso" / "Review" con la cifra de pendientes como píldora (`aria-label` "Repaso, {{n}} pendientes" / "Review, {{n}} due"); tarjeta de Inicio "Repaso de hoy" / "Today's review", "{{count}} conceptos para repasar" (plural i18next), "Repasar" / "Review", "{{count}} sugerencias" con enlace a Mis conceptos.

- [ ] **Step 1: Tests que fallan:** la cabecera muestra "Repaso" siempre (con perfil) y la píldora solo con pendientes; la cifra se vuelve a pedir al navegar y al recibir `lal:review-changed`; en Inicio la tarjeta aparece encima de "Mis aprendizajes" solo con pendientes o sugerencias, con "Repasar" principal enlazado a `/repaso`.
- [ ] **Step 2: Verlos fallar, implementar, verlos pasar.** Añadir a la muestra de `StyleGuide.tsx` los botones de calificación y una tarjeta de repaso.
- [ ] **Step 3: Pasada visual** con el cliente falso en un navegador (Inicio con tarjeta de repaso, panel "Me cuesta", repaso teórico con respuesta descubierta, aviso de repaso en el ejercicio, Mis conceptos), oscuro y claro, a 1264×790 y 700 px; corregir lo que no siga la guía. Sin dejar servidores ni ficheros temporales.
- [ ] **Step 4: Escribir los pendientes** (comprobaciones manuales en la app empaquetada y menores) y la sección del README.
- [ ] **Step 5: Verificar** `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && pnpm -C ui test && pnpm -C ui lint && pnpm -C ui build`.
- [ ] **Step 6: Commit** `feat(ui): repaso en Inicio y en la cabecera` y `docs: pendientes del hito 4`.
