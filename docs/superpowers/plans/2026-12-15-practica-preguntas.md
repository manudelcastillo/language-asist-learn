# Práctica con preguntas de decisión — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** La práctica de cada sección pasa a ser, por defecto, una ronda de 5 preguntas de decisión técnica (3–5 opciones, una mejor, con el porqué de cada una); los ejercicios de código actuales quedan tras un interruptor por sección.

**Architecture:** En `learn-core`, un interruptor en `sections`, tablas de rondas/preguntas/intentos y una propuesta de ronda que copia el patrón de `propose_exercises` (espera a la IA, sin operación en segundo plano, guarda por sección). Al terminar una ronda se guardan los aciertos y se sugieren conceptos teóricos en Repasar. Cuatro comandos Tauri finos. En la UI, `PracticeView` elige entre la práctica de código actual y la nueva práctica con preguntas.

**Tech Stack:** Rust (rusqlite + rusqlite_migration, serde_json, uuid), Tauri 2, React 19 + TS, i18next, vitest.

**Spec:** `docs/superpowers/specs/2026-12-15-practica-preguntas-design.md`

## Global Constraints

- Respuestas al usuario, comentarios y commits en español; commits terminan con `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Nunca `git push`.
- Rama `practica-preguntas` (sale de `hito-4-repasar`).
- Interfaz: leer `docs/guia-de-estilo.md` antes; colores y medidas solo con variables de `ui/src/styles.css`; tema claro y oscuro; AA; foco visible; textos en `es.json` y `en.json`; sin `position: sticky`; pieza nueva reutilizable → guía + `ui/src/pages/StyleGuide.tsx`.
- La IA de pago solo se lanza con el botón ("Empezar ronda" / "Nueva ronda"); nunca al abrir la vista, al cambiar el interruptor ni al acabar una ronda. Nunca dos a la vez para la misma sección.
- Preguntas: 5 por ronda como mucho, 3 a 5 opciones cada una, exactamente una mejor (`best`).
- Las preguntas no piden Docker; los ejercicios de código siguen igual que hoy.
- Pruebas sin tocar datos reales del usuario (`XDG_DATA_HOME` temporal).
- Comprobaciones: `cargo test -p learn-core`, `cargo clippy --workspace --all-targets -- -D warnings`, `pnpm -C ui test`, `pnpm -C ui lint`, `pnpm -C ui build`.

## Review Focus

1. Sección ya con ejercicios de código antes de actualizar → tras la migración su interruptor está encendido y se ven sus ejercicios (test en Tarea 1).
2. La IA devuelve preguntas mal formadas (2 o 6 opciones, `best` fuera de rango, porqué vacío) → se descartan esas y se guardan las válidas; ninguna válida → `InvalidResponse` sin guardar ronda (test en Tarea 3).
3. Terminar una ronda con respuestas de longitud distinta al número de preguntas o índices fuera de rango → `InvalidInput`, sin intento guardado (test en Tarea 2).
4. Varias preguntas falladas del mismo concepto, o concepto ya existente (incluso descartado, o práctico) con ese nombre → una sola sugerencia / ninguna (test en Tarea 2).
5. Pulsar "Nueva ronda" dos veces o salir y volver mientras se genera → no se pide otra (`InvalidInput` en el core; botón ocupado en la UI gracias a `quizProposingSectionIds`) (tests en Tareas 3 y 6).

---

### Task 1: Interruptor "Ejercicios de código" por sección

**Files:**
- Create: `crates/learn-core/src/store/migrations/0005_quiz.sql`
- Modify: `crates/learn-core/src/store/mod.rs` (registrar migración), `crates/learn-core/src/learnings.rs` (campo, columnas, `set_section_code_exercises`), `crates/learn-core/src/app.rs`
- Test: en `learnings.rs` / `store/mod.rs` (módulos `tests` existentes)

**Interfaces:**
- Produces: `Section.code_exercises: bool` (serde `codeExercises`); `LearningRepo::set_section_code_exercises(store, section_id: Uuid, on: bool) -> Result<LearningDetail>`; `App::set_section_code_exercises(&self, section_id: Uuid, on: bool) -> Result<LearningDetail>` (envuelto con `with_proposing`, como `set_section_done`). Tablas `quiz_rounds`, `quiz_questions`, `quiz_attempts` (las usa la Tarea 2).

- [ ] **Step 1: Tests que fallan**
  - `migration_turns_code_exercises_on_for_sections_with_exercises`: base migrada hasta 0004 con dos secciones, una con un ejercicio; tras migrar a 0005, `code_exercises` = 1 solo en esa. (Usa `rusqlite_migration` `to_version(4)` y luego `to_latest`, siguiendo cómo prueba `store/mod.rs` las migraciones; si no hay patrón, hazlo con `Migrations::to_version`.)
  - `set_section_code_exercises_toggles_and_new_sections_start_off`: sección nueva → `false`; tras `set(.., true)` el detalle la trae `true`; `false` la apaga; sección inexistente → `Error::NotFound`.
- [ ] **Step 2:** `cargo test -p learn-core code_exercises` → FAIL.
- [ ] **Step 3: Migración `0005_quiz.sql`**

```sql
ALTER TABLE sections ADD COLUMN code_exercises INTEGER NOT NULL DEFAULT 0;
-- Quien ya tenía ejercicios de código los sigue viendo.
UPDATE sections SET code_exercises = 1
    WHERE EXISTS (SELECT 1 FROM exercises e WHERE e.section_id = sections.id);

CREATE TABLE quiz_rounds (
    id TEXT PRIMARY KEY,
    section_id TEXT NOT NULL REFERENCES sections(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_quiz_rounds_section_id ON quiz_rounds(section_id);

CREATE TABLE quiz_questions (
    id TEXT PRIMARY KEY,
    round_id TEXT NOT NULL REFERENCES quiz_rounds(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    prompt TEXT NOT NULL,
    concept TEXT NOT NULL,
    options TEXT NOT NULL, -- JSON [{"text": …, "why": …}]
    best INTEGER NOT NULL
);
CREATE INDEX idx_quiz_questions_round_id ON quiz_questions(round_id);

CREATE TABLE quiz_attempts (
    id TEXT PRIMARY KEY,
    round_id TEXT NOT NULL REFERENCES quiz_rounds(id) ON DELETE CASCADE,
    answers TEXT NOT NULL, -- JSON [índice elegido por pregunta]
    correct INTEGER NOT NULL,
    total INTEGER NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_quiz_attempts_round_id ON quiz_attempts(round_id);
```

- [ ] **Step 4:** Añadir `code_exercises` a `SECTION_COLUMNS` / `section_from_row` / `Section`; `set_section_code_exercises` con `UPDATE … updated_at` y `touch`, devolviendo `detail_in` (como `set_section_done`).
- [ ] **Step 5:** `cargo test -p learn-core` → PASS (incluidos los tests existentes que construyen `Section`).
- [ ] **Step 6: Commit** `feat(core): interruptor de ejercicios de código por sección`

### Task 2: Rondas guardadas, intentos y sugerencias a Repasar

**Files:**
- Create: `crates/learn-core/src/quiz.rs` (tipos + `QuizRepo`)
- Modify: `crates/learn-core/src/lib.rs` (módulo y `pub use`), `crates/learn-core/src/review/mod.rs` (`SuggestionReason::Quiz`), `crates/learn-core/src/app.rs`

**Interfaces:**
- Consumes: tablas de la Tarea 1; `ConceptRepo::insert_in`, `NewConcept`, `same_name`, `local_today` de `review`.
- Produces (todos `Serialize` camelCase, `pub`):
  - `QuizOption { text: String, why: String }` (también `Deserialize`)
  - `QuizQuestion { id: Uuid, position: u32, prompt: String, concept: String, options: Vec<QuizOption>, best: u32 }`
  - `QuizAttempt { id: Uuid, round_id: Uuid, answers: Vec<u32>, correct: u32, total: u32, created_at: OffsetDateTime }` (fecha RFC 3339 como en `review`)
  - `QuizRound { id: Uuid, section_id: Uuid, position: u32, questions: Vec<QuizQuestion>, last_attempt: Option<QuizAttempt>, created_at: OffsetDateTime }`
  - `QuizResult { attempt: QuizAttempt, suggested: Vec<Concept> }`
  - `pub(crate) struct QuestionDraft { prompt, concept, options: Vec<QuizOption>, best: u32 }`
  - `QuizRepo::add_round(store, section_id: Uuid, drafts: Vec<QuestionDraft>) -> Result<QuizRound>` (posición = máx+1 de la sección)
  - `QuizRepo::rounds(store, section_id: Uuid) -> Result<Vec<QuizRound>>` — más reciente primero; `last_attempt` = el intento más reciente. Sección inexistente → `NotFound`.
  - `QuizRepo::finish(store, round_id: Uuid, answers: Vec<u32>) -> Result<QuizResult>`
  - `App::quiz_rounds(section_id)`, `App::finish_quiz(round_id, answers)` (delegan).
  - `SuggestionReason::Quiz` → serde `"quiz"`.

- [ ] **Step 1: Tests que fallan** (en `quiz.rs`, con `Store::open_in_memory` y un plan con una sección como en `review/actions.rs`):
  - `add_round_and_list_newest_first`: dos rondas → `rounds()[0].position == 2`, preguntas en orden, `last_attempt == None`.
  - `finish_counts_correct_and_saves_attempt`: 3 preguntas, `best` = [0,1,2], respuestas [0,2,2] → `correct == 2`, `total == 3`; `rounds()[0].last_attempt` es ese intento.
  - `finish_rejects_bad_answers`: respuestas de longitud 2 para 3 preguntas → `InvalidInput`; índice 9 → `InvalidInput`; sin intento guardado. Ronda inexistente → `NotFound`.
  - `failed_questions_suggest_one_theory_concept_each`: falladas con concepts "Caché", "caché ", "Índices" → `suggested.len() == 2`, cada uno `kind Theory`, `status Suggested`, `source Auto`, `reason Some(Quiz)`, `section_id` de la ronda, `due_on == local_today()`.
  - `no_suggestion_when_concept_exists`: el plan ya tiene un concepto práctico "Caché" descartado → fallar "caché" no sugiere nada; acertar todas no sugiere nada.
  - `deleting_section_deletes_rounds`: `remove_section` → `rounds` de esa sección da `NotFound` y no quedan filas en `quiz_questions`.
- [ ] **Step 2:** `cargo test -p learn-core quiz` → FAIL.
- [ ] **Step 3:** Implementar `quiz.rs`. `finish` en una transacción: valida, inserta el intento y luego sugiere en un `SAVEPOINT` best-effort (como `suggest_if_stuck_best_effort`: si falla, se registra con `eprintln!` y el intento se guarda igual). El nombre del concepto sugerido es `concept.trim()`; se compara con `same_name` contra todos los conceptos del plan.
- [ ] **Step 4:** Añadir `"quiz"` donde la UI traduce el motivo (`review.concepts.reason.quiz` en la Tarea 5, no aquí). `cargo test -p learn-core` → PASS; `cargo clippy …` limpio.
- [ ] **Step 5: Commit** `feat(core): rondas de preguntas con intentos y sugerencias de repaso`

### Task 3: Proponer una ronda con la IA

**Files:**
- Create: `crates/learn-core/src/learn/quiz.rs`, `crates/learn-core/src/prompts/quiz_system.md`, `crates/learn-core/src/prompts/quiz_task.md`
- Modify: `crates/learn-core/src/prompts/mod.rs`, `crates/learn-core/src/learn/mod.rs`, `crates/learn-core/src/learn/exercises.rs` (`Proposals` con mensaje propio), `crates/learn-core/src/learnings.rs` (`LearningDetail.quiz_proposing_section_ids`), `crates/learn-core/src/app.rs`

**Interfaces:**
- Consumes: `QuestionDraft`, `QuizRepo::add_round` (Tarea 2); `ai_context`, `require_plan_idle`, `record_usage_separately`, `complete_json`.
- Produces:
  - `App::propose_quiz(&self, section_id: Uuid) -> Result<QuizRound>` (async).
  - `LearningDetail.quiz_proposing_section_ids: Vec<Uuid>` (serde `quizProposingSectionIds`), rellenado en `with_proposing` desde la segunda instancia de `Proposals`.
  - `Proposals` gana el mensaje de "ocupado" como dato: `Proposals::exercises()` y `Proposals::quiz()` (el de preguntas: "ya se está preparando una ronda de preguntas para esta sección: espera a que termine"). `App` tiene `proposals` y `quiz_proposals`.
  - `ai_usage` con nombre `"quiz"`.

- [ ] **Step 1: Tests que fallan** (en `learn/quiz.rs`, sin IA real, sobre `parse_questions(&Value) -> Result<Vec<QuestionDraft>>` y `shuffle_options(draft, offset: usize) -> QuestionDraft`):
  - `parse_keeps_valid_questions_and_caps_at_five`: 7 válidas → 5.
  - `parse_drops_malformed`: una con 2 opciones, una con 6, una con `best` 4 sobre 3 opciones, una con `why` vacío, una sin `concept`, y una válida → 1. Textos recortados.
  - `parse_without_valid_questions_is_invalid_response`: lista vacía o sin `questions` → `Error::Ai(AiError::InvalidResponse(_))` (usa la variante que ya devuelve `parse_outlines`).
  - `shuffle_keeps_best_pointing_to_same_text`: opciones A,B,C con `best` 0, `offset` 2 → la opción en `best` sigue siendo "A".
  - `propose_quiz_refuses_without_content` y `propose_quiz_refuses_while_another_is_running` (si `propose_exercises` tiene tests con proveedor falso, imítalos; si no, prueba la guarda con `Proposals::quiz().begin` dos veces → la segunda `InvalidInput` con el mensaje de preguntas).
- [ ] **Step 2:** `cargo test -p learn-core learn::quiz` → FAIL.
- [ ] **Step 3: Prompts.** `quiz_system.md` (en inglés, como los demás, con `{{profile}}` y `{{language}}`): el modelo actúa como un asistente de IA que, antes de implementar algo, plantea al desarrollador decisiones técnicas; cada pregunta es un escenario realista sobre el contenido de la sección ("You are adding X to …; how would you …?"), no una pregunta de memoria; 3 a 5 opciones plausibles, una claramente mejor en ese contexto; `why` de una frase por opción explicando por qué es o no la mejor; `concept` de 1 a 4 palabras con lo que se evalúa; responder en `{{language}}`. `quiz_task.md` con `{{technology}}`, título, objetivo, conceptos y contenido de la sección, y los `prompt` de las rondas anteriores de la sección para no repetirlas; pide exactamente 5 preguntas. Esquema JSON (sin límites de ítems, como `outline_output_schema`):
  `{"questions":[{"prompt":str,"concept":str,"options":[{"text":str,"why":str}],"best":int}]}`.
- [ ] **Step 4:** `learn::quiz::propose_quiz(store, secrets, http, operations, regenerations, proposals, section_id) -> Result<QuizRound>`: mismo esqueleto y mismas comprobaciones que `propose_exercises` (sección con contenido → si no `InvalidInput` "la sección aún no tiene contenido: genéralo antes de pedir preguntas"; `require_plan_idle`; guarda; uso registrado también si falla); cada borrador pasa por `shuffle_options` con un `offset` aleatorio (`Uuid::new_v4().as_u128() as usize % options.len()`, sin dependencias nuevas). Añadir `App::propose_quiz` con la doc al estilo de `propose_exercises`.
- [ ] **Step 5:** `cargo test -p learn-core` y clippy → PASS.
- [ ] **Step 6: Commit** `feat(core): proponer rondas de preguntas con la IA`

### Task 4: Comandos Tauri

**Files:**
- Modify: `src-tauri/src/commands.rs` (comandos + las dos listas de nombres), `src-tauri/src/main.rs` (`generate_handler!`)

**Interfaces:**
- Produces comandos: `set_section_code_exercises(section_id: Uuid, on: bool) -> LearningDetail`, `propose_quiz(section_id: Uuid) -> QuizRound` (**async**), `quiz_rounds(section_id: Uuid) -> Vec<QuizRound>`, `finish_quiz(round_id: Uuid, answers: Vec<u32>) -> QuizResult`. Argumentos en JS: `sectionId`, `on`, `roundId`, `answers`.

- [ ] **Step 1:** Añadir los cuatro comandos como los vecinos (`propose_exercises`, `set_section_done`) y sus nombres en ambas listas de `commands.rs`.
- [ ] **Step 2:** `cargo test --workspace` y `cargo clippy --workspace --all-targets -- -D warnings` → PASS (el test que compara las listas con `generate_handler!` debe seguir verde).
- [ ] **Step 3: Commit** `feat(tauri): comandos de la práctica con preguntas`

### Task 5: Cliente de la API en la UI

**Files:**
- Modify: `ui/src/api/types.ts`, `ui/src/api/client.ts`, `ui/src/api/tauriClient.ts`, `ui/src/api/fakeClient.ts`, `ui/src/i18n/es.json`, `ui/src/i18n/en.json`
- Test: `ui/src/api/tauriClient.test.ts`, `ui/src/api/fakeClient.test.ts`

**Interfaces:**
- Produces (TS, reflejo de Rust): `Section.codeExercises: boolean`; `LearningDetail.quizProposingSectionIds: string[]`; `QuizOption`, `QuizQuestion`, `QuizAttempt` (`createdAt: string`), `QuizRound` (`lastAttempt: QuizAttempt | null`), `QuizResult`; `Concept.reason` añade `'quiz'`.
- `ApiClient`: `setSectionCodeExercises(sectionId: string, on: boolean): Promise<LearningDetail>`, `proposeQuiz(sectionId: string): Promise<QuizRound>`, `quizRounds(sectionId: string): Promise<QuizRound[]>`, `finishQuiz(roundId: string, answers: number[]): Promise<QuizResult>`.
- `fakeClient`: guarda rondas en memoria; `proposeQuiz` crea una ronda de 5 preguntas de ejemplo (3, 4 y 5 opciones) y respeta `this.check('proposeQuiz')`; `finishQuiz` cuenta aciertos, valida como el core (lanza `AppError` `invalidInput`) y sugiere conceptos teóricos con `reason: 'quiz'` sin duplicar por nombre; las secciones del fake nuevas empiezan con `codeExercises: false`. Expone `quizProposingSectionIds` para los tests como ya hace con `proposingSectionIds`.

- [ ] **Step 1: Tests que fallan:** en `tauriClient.test.ts`, cada método invoca su comando con los argumentos camelCase de la Tarea 4; en `fakeClient.test.ts`, `finishQuiz` con respuestas de longitud incorrecta rechaza, y fallar dos preguntas del mismo concepto sugiere uno.
- [ ] **Step 2:** `pnpm -C ui test api` → FAIL.
- [ ] **Step 3:** Implementar. i18n: `review.concepts.reason.quiz` = "Fallaste una pregunta de práctica" / "You missed a practice question".
- [ ] **Step 4:** `pnpm -C ui test` y `pnpm -C ui lint` → PASS (arregla los fixtures que construyen `Section`/`LearningDetail` a mano).
- [ ] **Step 5: Commit** `feat(ui): cliente de la práctica con preguntas`

### Task 6: Interruptor en la práctica y modo preguntas

**Files:**
- Modify: `ui/src/pages/learning/PracticeView.tsx`, `ui/src/pages/learning/PlanContext.ts`, `ui/src/pages/LearningPage.tsx`, `ui/src/i18n/es.json`, `ui/src/i18n/en.json`, `ui/src/styles.css`
- Create: `ui/src/pages/learning/QuizPractice.tsx`
- Test: `ui/src/pages/learning/PracticeView.test.tsx`, `ui/src/pages/learning/QuizPractice.test.tsx`

**Interfaces:**
- Consumes: API de la Tarea 5; `QuizRoundPlayer` de la Tarea 7 (en esta tarea `QuizPractice` puede renderizar la ronda activa con un marcador simple que la Tarea 7 sustituye, o se hacen 6 y 7 en orden sin commit intermedio roto).
- Produces: `PlanContext` gana `isProposingQuiz(sectionId: string): boolean` y `setProposingQuiz(sectionId: string, active: boolean): void` (mismo patrón que `isProposing`, con su propio conjunto y `detail.quizProposingSectionIds`).

Comportamiento:
- Cabecera de la práctica: interruptor "Ejercicios de código" (`<button role="switch" aria-checked>` o `<input type="checkbox" role="switch">`, el que ya use la app si hay alguno; si no, botón con `role="switch"`). Al pulsarlo llama a `setSectionCodeExercises` y `setDetail` con el resultado; mientras guarda, deshabilitado; si falla, `ErrorMessage`. No lanza IA.
- `section.codeExercises === true` → la práctica actual sin cambios (extraer el cuerpo actual a `CodePractice` dentro del mismo archivo si hace falta). Subtítulo actual.
- `false` → `QuizPractice` con subtítulo "Responde como si la IA te preguntara cómo resolverlo." / "Answer as if the AI were asking how you'd solve it." y el mismo panel lateral "Tu progreso", con "Nueva ronda" en lugar de "Pedir más ejercicios" (solo si ya hay rondas).
- `QuizPractice`: carga `quizRounds(section.id)` al montar (estado de carga y error con `ErrorMessage`). Sin rondas: tarjeta con "Practica decidiendo: la IA te plantea preguntas sobre esta sección, como cuando te pregunta cómo hacer algo." y botón principal "Empezar ronda". Con rondas: la más reciente es la activa; si `lastAttempt === null` se juega, si no se ve su resultado. Debajo, "Rondas anteriores": lista de las demás con "Ronda N", fecha (`formatDateTime`) y "4 de 5" o "Sin terminar", cada una con botón "Repetir".
- Proponer: como `propose()` de hoy pero con `proposeQuiz` y `isProposingQuiz/setProposingQuiz`; mientras espera, botón ocupado "Preparando preguntas…"; al terminar, toast "Ronda preparada" y la nueva ronda pasa a ser la activa (se juega). Sin `DockerGate`.

- [ ] **Step 1: Tests que fallan:**
  - `PracticeView`: sección con `codeExercises: true` muestra lo de hoy (ajusta los tests existentes para que sus secciones lo tengan); con `false` muestra "Empezar ronda" y no consulta Docker; pulsar el interruptor llama a `setSectionCodeExercises(id, true)` y pasa a la vista de ejercicios sin llamar a `proposeExercises` ni `proposeQuiz`.
  - `QuizPractice`: sin rondas → "Empezar ronda" llama a `proposeQuiz` una vez aunque se pulse dos veces; con la sección en `quizProposingSectionIds` el botón sale ocupado; con una ronda terminada muestra su resultado y "Repetir esta ronda"; abrir la vista no llama a `proposeQuiz`.
- [ ] **Step 2:** `pnpm -C ui test learning` → FAIL.
- [ ] **Step 3:** Implementar.
- [ ] **Step 4:** `pnpm -C ui test`, `pnpm -C ui lint` → PASS.
- [ ] **Step 5: Commit** `feat(ui): práctica con preguntas por defecto e interruptor de ejercicios de código`

### Task 7: Jugar una ronda y ver el resultado

**Files:**
- Create: `ui/src/components/QuizRoundPlayer.tsx`, `ui/src/components/QuizRoundPlayer.test.tsx`
- Modify: `ui/src/pages/learning/QuizPractice.tsx`, `ui/src/styles.css`, `ui/src/i18n/es.json`, `ui/src/i18n/en.json`, `docs/guia-de-estilo.md`, `ui/src/pages/StyleGuide.tsx`

**Interfaces:**
- Consumes: `QuizRound`, `QuizResult`, `api.finishQuiz` (Tarea 5).
- Produces: `QuizRoundPlayer({ round, onFinished }: { round: QuizRound; onFinished(result: QuizResult): void })` — juega la ronda desde la pregunta 1 y llama a `finishQuiz` al final; `QuizResultView({ round, result | attempt, onRepeat, onNew, proposing })` en el mismo archivo.

Comportamiento:
- Tarjeta grande (`.card`) con "Pregunta 2 de 5" y `ProgressBar`; el enunciado con `Markdown` (puede traer código); las opciones como lista de botones (`<ol>` de `<button>`), con `InlineCode` para el código entre comillas invertidas. Al elegir: todas se bloquean; la mejor lleva `--color-green` (banda/borde + icono ✓ con texto accesible "Mejor opción"), la elegida si es otra `--color-red` (icono ✗, "Tu respuesta"), el resto atenuado; bajo cada opción aparece su `why`. El foco pasa al botón "Siguiente" / "Ver resultado". Teclado: los botones son navegables con Tab; sin atajos nuevos.
- Al terminar: llama a `finishQuiz(round.id, answers)`; si falla, `ErrorMessage` con "Reintentar" (no se pierde lo respondido). Resultado: "4 de 5" grande, lista de las falladas (enunciado corto + concepto como `chip`), y si `suggested.length > 0`, "Te hemos sugerido repasar N conceptos" con enlace a la página de Repasar (la ruta que ya usa `ReviewHomeCard`); emite el evento de `reviewEvents.ts` que ya refresca el contador de la cabecera. Botones "Repetir esta ronda" (vuelve a jugar sin IA) y "Nueva ronda" (IA, el mismo `propose` de la Tarea 6, ocupado mientras espera).
- Estilos nuevos con variables existentes (`--color-green/red`, `--color-on-status`, `--radius`, `--accent-band-width`, `--space-*`); claro y oscuro; AA.
- Guía de estilo: sección "Tarjeta de pregunta" (estados: sin responder, mejor, elegida errónea, atenuada) y muestra en `StyleGuide.tsx` con una ronda de ejemplo.

- [ ] **Step 1: Tests que fallan** (`QuizRoundPlayer.test.tsx` con `fakeClient`):
  - `marks_best_and_wrong_and_shows_every_why`: elegir una opción incorrecta → la mejor tiene el nombre accesible con "Mejor opción", la elegida "Tu respuesta", se ven los 3–5 `why`, las opciones quedan deshabilitadas.
  - `finishes_with_answers_in_order`: responder 5 preguntas → `finishQuiz` llamado una vez con los índices elegidos en orden; se ve "4 de 5" (o lo que toque).
  - `finish_error_keeps_answers_and_retries`: `finishQuiz` falla una vez → error visible; "Reintentar" lo vuelve a llamar con las mismas respuestas.
  - `repeat_plays_again_without_ai`: "Repetir esta ronda" vuelve a la pregunta 1 sin llamar a `proposeQuiz`.
  - `suggestions_link_to_review`: con sugerencias, se ve el enlace a Repasar.
- [ ] **Step 2:** `pnpm -C ui test Quiz` → FAIL.
- [ ] **Step 3:** Implementar y enlazar en `QuizPractice`.
- [ ] **Step 4:** `pnpm -C ui test`, `pnpm -C ui lint`, `pnpm -C ui build` → PASS (Monaco sigue fuera de la carga inicial).
- [ ] **Step 5: Commit** `feat(ui): jugar rondas de preguntas y ver el resultado`

### Task 8: Comprobación final y paquete

- [ ] **Step 1:** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `pnpm -C ui test`, `pnpm -C ui lint`, `pnpm -C ui build` → todo verde.
- [ ] **Step 2:** Vista previa visual de la tarjeta de pregunta (CSS real, tema oscuro y claro) para comprobar colores, contraste y que nada se sale del panel.
- [ ] **Step 3:** `pnpm -C ui tauri build` → AppImage/deb regenerados. No lanzar IA.
- [ ] **Step 4:** Añadir a `docs/superpowers/plans/2026-12-01-hito-4-pendientes.md` (o a un archivo de pendientes nuevo) lo que quede fuera.
