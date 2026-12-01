# Rediseño visual Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Dar a toda la app el aspecto de las tres capturas de referencia y reestructurar Inicio, Lección y Práctica como en ellas, sin cambiar comportamiento.

**Architecture:** Solo `ui/`. Primero el sistema visual en variables y clases base de `ui/src/styles.css`; después cada pantalla. La página del plan pasa a ser una ruta padre que conserva el estado, con dos vistas hijas (lección y práctica).

**Tech Stack:** React 19, TypeScript, react-router 7 (hash router), CSS propio con variables, i18next (es/en), vitest + Testing Library, Monaco, sonner, pnpm.

**Spec:** `docs/superpowers/specs/2026-11-30-rediseno-visual-design.md` y sus capturas en `docs/superpowers/specs/assets/rediseno/{1-inicio,2-leccion,3-practica}.jpg`. Léelas antes de cada tarea: son la fuente de verdad del aspecto.

## Global Constraints

- Rama `rediseno-visual`, creada desde `hito-3-practicar`. Nunca `git push`.
- No se toca nada fuera de `ui/` y `docs/` (ni Rust, ni `src-tauri`, salvo que una fuente exija `font-src 'self'` en la CSP).
- La app no carga nada de internet: fuentes empaquetadas.
- Reglas de UI vigentes: la ventana no se desplaza (zonas `data-scroll-root`), sin `position: sticky`, `ConfirmButton` en vez de `window.confirm`, menús con `RowMenu`, nunca lanzar dos veces trabajo de IA de pago.
- Todo color y medida sale de variables de `:root`; ningún componente lleva colores a mano. Tema oscuro y claro, siguiendo `prefers-color-scheme`.
- Se conservan roles, `aria-*` y nombres accesibles. Contraste AA para texto en ambos temas. Foco visible.
- Textos nuevos en `ui/src/i18n/es.json` y `en.json`; los existentes se reutilizan.
- Los tests de comportamiento no se relajan ni se borran; solo se adaptan los que comprueban estructura que cambia.
- Cada tarea termina con `pnpm -C ui test`, `pnpm -C ui lint` y `pnpm -C ui build` en verde (el build incluye la comprobación de que Monaco no entra en la carga inicial).
- No dejar procesos corriendo (`vite`, `vite preview`, navegadores). No lanzar la app real ni tocar `~/.local/share/language-asist-learn`, `~/language-asist-learn` ni el llavero.
- Mensajes de commit en español, estilo `feat(ui): …` / `refactor(ui): …`.

## Review Focus

1. Salir de Lección a Práctica y volver mientras hay una propuesta de ejercicios o una generación de sección en curso: no se lanza una segunda, y el estado en curso se sigue viendo. (Tarea 3 y 5)
2. Práctica abierta por URL con `s` inexistente, sin `s`, o de una sección sin contenido o generándose: redirige a la lección, no pantalla en blanco. (Tarea 5)
3. Títulos largos (tecnología, sección, ejercicio, repo) en tarjetas y filas-píldora: se parten o se cortan con elipsis sin desbordar la tarjeta ni empujar botones fuera. (Tareas 2, 4, 5; se revisa en 8)
4. Ventana estrecha (≈700 px): las rejillas pasan a una columna, el panel "Tu progreso" baja, nada exige scroll horizontal. (Tarea 8)
5. Tema claro: ninguna superficie se queda con colores del oscuro (bloques de código, Monaco, toasts, menús flotantes). (Tareas 1, 7, 8)

---

### Task 1: Sistema visual base

**Files:**
- Modify: `ui/package.json` (dependencias `@fontsource-variable/roboto-mono`, `@fontsource-variable/noto-sans`)
- Modify: `ui/src/main.tsx` (importar las fuentes, solo subconjunto latino)
- Modify: `ui/src/styles.css` (variables y secciones "Marco de la app", "Formularios", "Botones", "Mensajes", "Paneles", barra de progreso, chips, bloques de código)
- Modify: `ui/src/components/ExerciseStatusChip.tsx` (`DifficultyChip` con clase por dificultad)
- Test: `ui/src/components/PracticeBlock.test.tsx` o test nuevo junto a `ExerciseStatusChip`

**Interfaces — Produces (las usan todas las tareas siguientes):**

Variables en `:root` (oscuro / claro), manteniendo los nombres actuales y añadiendo:

| Variable | Oscuro | Claro |
|---|---|---|
| `--color-bg` | `#1b1b1b` | `#f4f4f2` |
| `--color-surface` | `#2f2f2f` | `#ffffff` |
| `--color-sunken` (nueva) | `#1b1b1b` | `#ececea` |
| `--color-text` | `#ffffff` | `#1b1b1b` |
| `--color-text-muted` | `#b0b0b0` | `#5b5b5b` |
| `--color-accent` / `--color-accent-text` | `#6aa0f5` / `#10131a` | `#2f6fdb` / `#ffffff` |
| `--color-green`, `--color-yellow`, `--color-red` (nuevas) | `#2fc95f`, `#ffdd55`, `#ff6565` | oscurecidos lo justo para AA con su texto |
| `--color-on-status` (nueva; texto sobre los tres anteriores) | `#10131a` | el que dé AA |
| `--color-code-bg` | `#03003a` | fondo claro |
| `--font-sans` | `'Noto Sans Variable', …actual` | igual |
| `--font-mono` | `'Roboto Mono Variable', …actual` | igual |
| `--font-display` (nueva) | `var(--font-mono)` | igual |
| `--radius` | `10px` | igual |
| `--radius-card` (nueva) | `12px` | igual |
| `--control-height` | `2.5rem` (sin cambio) | igual |
| `--button-height-lg` (nueva) | `3rem` | igual |
| `--content-width` | `48rem` (formularios) | igual |
| `--content-width-wide` (nueva) | `72rem` | igual |

`--color-border` se conserva para los pocos divisores que queden. `--color-success/warning/error` pasan a apuntar a verde/amarillo/rojo o a un tono de texto legible sobre superficie, según se usen como texto o como relleno.

Clases:
- `.card`: superficie sin borde, `--radius-card`, relleno `var(--space-8)`. `.card--compact`: relleno `var(--space-6)`. `.panel` adopta el mismo aspecto que `.card`.
- `.card-grid`: rejilla `repeat(auto-fill, minmax(18rem, 1fr))`, hueco `var(--space-5)`.
- Botones: `button`/`.button` = secundario (fondo superficie, o `--color-sunken` dentro de `.card`/`.panel`), sin borde, mono negrita; `.button--primary`; `.button--quiet` (como secundario con texto `--color-text-muted`); `.button--danger`; `.button--large` (alto `--button-height-lg`, relleno horizontal `var(--space-8)`).
- `.chip`: píldora totalmente redondeada, relleno sólido, mono negrita 0.8 rem, texto `--color-on-status`. Variantes: `.chip--easy` y `.chip--passed`/`.chip--ready`/`.chip--granted` verde; `.chip--medium`/`.chip--preparing` amarillo; `.chip--hard`/`.chip--failed` rojo; `.chip--recommended` acento; `.chip--neutral`/`.chip--outlined`/`.chip--reviewOnly` fondo `--color-sunken` con texto `--color-text-muted`.
- `.progress`: 8 px de alto, radio total, pista `--color-sunken`, relleno acento.
- `.eyebrow`: mono, 0.875 rem, color acento, negrita.
- `h1`–`h3`, `.app-header__name`: `--font-display`. `h1` 2 rem; título de tarjeta (`.card > h2`, `.card > h3`) 1.25 rem.
- Campos (`input`, `select`, `textarea`): fondo `--color-sunken`, sin borde visible, anillo de foco `--color-focus`.
- Cabecera `.app-header`: sin línea inferior; enlace "Ajustes" en texto secundario. `.app-main` con margen lateral 64 px (24 px bajo 800 px de ancho).

- [ ] **Step 1: Crear la rama.** `git switch -c rediseno-visual` desde `hito-3-practicar`.
- [ ] **Step 2: Test que falla** para la dificultad: `DifficultyChip` con `difficulty="hard"` tiene clase `chip--hard` (y `easy`→`chip--easy`, `medium`→`chip--medium`).
- [ ] **Step 3: Ejecutarlo y verlo fallar.** `pnpm -C ui test ExerciseStatusChip`
- [ ] **Step 4: Instalar las fuentes** (`pnpm -C ui add @fontsource-variable/roboto-mono @fontsource-variable/noto-sans`) e importarlas en `main.tsx` antes de `styles.css`. Si el paquete trae varios subconjuntos, importar solo el latino (`…/wght.css` del subconjunto latino o equivalente) para no engordar el paquete.
- [ ] **Step 5: Aplicar la tabla de variables y las clases** de arriba en `styles.css`, y la clase por dificultad en `DifficultyChip`. Quitar bordes de paneles y campos; dejar los divisores estructurales.
- [ ] **Step 6: Verificar.** `pnpm -C ui test && pnpm -C ui lint && pnpm -C ui build`. En `ui/dist` debe haber ficheros `.woff2` y ninguna URL remota: `grep -rE "https?://(fonts|cdn)" ui/dist` no devuelve nada.
- [ ] **Step 7: Commit** `feat(ui): sistema visual nuevo (colores, tipografías, tarjetas, botones y píldoras)`.

---

### Task 2: Inicio

**Files:**
- Modify: `ui/src/pages/Home.tsx`, `ui/src/pages/Home.test.tsx`
- Modify: `ui/src/styles.css` (sección "Listas de Inicio" → "Inicio")
- Modify: `ui/src/i18n/es.json`, `en.json`

**Interfaces:** Consumes `.card`, `.card-grid`, `.chip--granted`, `.chip--neutral`, `.button--large`, `.progress` (Task 1).

Textos nuevos (es / en):
- `home.greeting.continue`: "¿Seguimos?" / "Shall we continue?"
- `home.greeting.start`: "Empecemos" / "Let's get started"
- `home.subtitle`: "Retoma donde lo dejaste o empieza algo nuevo." / "Pick up where you left off or start something new."
- `home.learnings.summary`: "{{done}} de {{total}} secciones · {{percent}}%" / "{{done}} of {{total}} sections · {{percent}}%"
- `home.learnings.continue`: "Continuar" / "Continue"; `home.learnings.review`: "Repasar" / "Review"; `home.learnings.open`: "Abrir" / "Open"
- `home.newLearning` pasa a "+ Nuevo aprendizaje" / "+ New learning".

- [ ] **Step 1: Tests que fallan** en `Home.test.tsx`:
  - con aprendizajes, el `h1` es "¿Seguimos?"; sin ninguno, "Empecemos" y hay una tarjeta vacía con el texto `home.learnings.empty` y un enlace a `/new`.
  - un aprendizaje 2/9 muestra "2 de 9 secciones · 22%", una barra con `aria-valuenow=2` y `aria-valuemax=9`, y un enlace "Continuar" a `/learnings/<id>`.
  - un aprendizaje 9/9 muestra el enlace "Repasar"; uno con 0 secciones no tiene `progressbar` y el enlace dice "Abrir".
  - la tarjeta "Repos conectados" lista cada repo como enlace a `/repos/<id>` con "Con permiso" o "Sin permiso"; sin repos no existe la tarjeta.
  - ya no hay enlace a `/settings` en el cuerpo de la página (sigue el de la cabecera y el del aviso de API key).
- [ ] **Step 2: Verlos fallar.** `pnpm -C ui test Home`
- [ ] **Step 3: Implementar** según la sección "Inicio" del spec: `h1`, subtítulo, botón principal grande, `h2` "Mis aprendizajes", `.card-grid` con una `<li>` tarjeta por aprendizaje y la tarjeta de repos al final. El porcentaje se redondea al entero más cercano. Títulos largos se parten con `overflow-wrap: anywhere`. El aviso de API key y los errores quedan entre el botón y la rejilla.
- [ ] **Step 4: Verificar** `pnpm -C ui test && pnpm -C ui lint && pnpm -C ui build`.
- [ ] **Step 5: Commit** `feat(ui): Inicio en tarjetas con el progreso de cada aprendizaje`.

---

### Task 3: La página del plan como ruta padre con estado compartido

Refactor sin cambio visible: prepara las dos vistas.

**Files:**
- Create: `ui/src/pages/learning/PlanContext.ts`
- Create: `ui/src/pages/learning/LessonView.tsx`
- Create: `ui/src/pages/learning/useToggleDone.ts`
- Modify: `ui/src/pages/LearningPage.tsx`, `ui/src/App.tsx` (rutas), `ui/src/components/SectionContent.tsx`
- Test: `ui/src/pages/LearningPage.test.tsx`, `ui/src/pages/learning/useToggleDone.test.tsx`

**Interfaces — Produces:**

```ts
// PlanContext.ts
export interface PlanContextValue {
  detail: LearningDetail
  setDetail(detail: LearningDetail): void
  /** Vuelve a leer el plan. */
  reload(onSettled?: () => void): void
  /** Sección elegida por `?s=`, o la de por defecto; `undefined` si el plan no tiene secciones. */
  selected: Section | undefined
  /** `?s=` nombra una sección que existe (la práctica lo exige; la lección no). */
  selectedIsExplicit: boolean
  next: Section | undefined
  /** Cambia `?s=` sustituyendo la entrada del historial, en la vista actual. */
  select(sectionId: string): void
  /** Se explora, se regenera el plan o se relee tras explorar. */
  planLocked: boolean
  regenerating: boolean
  generation: SectionGeneration
  isProposing(sectionId: string): boolean
  setProposing(sectionId: string, active: boolean): void
}
export const PlanContext: React.Context<PlanContextValue | null>
export function usePlan(): PlanContextValue // lanza si no hay proveedor
```

```ts
// useToggleDone.ts
export function useToggleDone(
  section: Section,
  onChange: (detail: LearningDetail) => void,
): { toggle(): void; busy: boolean; error: unknown }
```

Rutas en `App.tsx`:

```ts
{ path: 'learnings/:learningId', element: <LearningPage />, children: [
  { index: true, element: <LessonView /> },
  // Task 5 añade { path: 'practice', element: <PracticeView /> }
] }
```

`LearningPage`/`LoadedLearning` conserva carga, `regenerating`, exploración, `useSectionGeneration`, el conjunto `proposing` con su sondeo y la zona `data-scroll-root`; pinta `SectionList`, la cabecera (progreso de exploración, "regenerando", errores), `<Outlet />` dentro de `PlanContext.Provider`, y debajo `PlanActions` y el pie de uso. `LessonView` pinta `SectionContent`, `PracticeBlock` (hasta la Task 5) y `OrphanExercises`. `SectionContent` usa `useToggleDone` en lugar de su `toggleDone` local.

- [ ] **Step 1: Test que falla** de `useToggleDone`: `toggle()` llama a `api.setSectionDone(section.id, !section.done)`, `busy` es `true` hasta que resuelve, llama a `onChange` con el detalle devuelto; si rechaza, `error` lleva el error y `onChange` no se llama.
- [ ] **Step 2: Verlo fallar**, implementar `useToggleDone`, verlo pasar.
- [ ] **Step 3: Mover el estado** a la estructura de arriba. Los tests existentes de `LearningPage.test.tsx` deben pasar sin cambiar sus aserciones (solo, si hace falta, la forma de montar las rutas en el test).
- [ ] **Step 4: Verificar** `pnpm -C ui test && pnpm -C ui lint && pnpm -C ui build`.
- [ ] **Step 5: Commit** `refactor(ui): la página del plan comparte su estado con vistas hijas`.

---

### Task 4: Vista de lección

**Files:**
- Create: `ui/src/components/readingMinutes.ts`, `ui/src/components/readingMinutes.test.ts`
- Modify: `ui/src/components/SectionList.tsx`, `SectionList.test.tsx`
- Modify: `ui/src/components/SectionContent.tsx` (+ su test si existe; si no, en `LearningPage.test.tsx`)
- Modify: `ui/src/pages/LearningPage.tsx` (pie), `ui/src/components/PlanActions.tsx` si hace falta para la línea tenue
- Modify: `ui/src/styles.css` (sección "Página del plan"), `ui/src/i18n/*.json`

**Interfaces:**
- Consumes: `usePlan()` (Task 3), clases de Task 1.
- Produces: `readingMinutes(markdown: string): number` — palabras del texto sin contar los bloques de código cercados (``` … ``` y ~~~ … ~~~), a 200 por minuto, `Math.ceil`, mínimo 1.
- `SectionList` recibe además `title: string` (tecnología) y `repoName: string | null`.
- `SectionContent` recibe además `practicePath: string | null` (enlace "Ir a la práctica"; `null` lo oculta).

Textos nuevos: `learning.section.positionWithTime`: "Sección {{position}} de {{total}} · {{minutes}} min" / "Section {{position}} of {{total}} · {{minutes}} min"; `learning.section.goPractice`: "Ir a la práctica" / "Go to practice".

- [ ] **Step 1: Tests que fallan** de `readingMinutes`: `''` → 1; 200 palabras → 1; 201 → 2; 450 palabras más un bloque cercado de 1000 palabras → 3.
- [ ] **Step 2: Tests que fallan** de estructura:
  - `SectionList`: el título de la tarjeta es la tecnología; hay una `progressbar` con hechas/total; cada fila muestra "N · Título"; la fila hecha tiene clase `section-list__item--done` y conserva el nombre accesible "hecha" (texto solo para lector de pantalla o `aria-label`); la elegida sigue con `aria-current="true"`; el contador "1/3" y el menú de opciones siguen presentes.
  - `SectionContent`: con contenido de 450 palabras el antetítulo es "Sección 3 de 9 · 3 min"; sin contenido, "Sección 3 de 9"; el título de sección es un `h1`; "Ir a la práctica" es un enlace a `practicePath` y no existe si `practicePath` es `null`, si no hay contenido o mientras se genera.
- [ ] **Step 3: Verlos fallar.**
- [ ] **Step 4: Implementar** según "Lección" del spec. La tecnología deja de ser el `h1` de la columna derecha (pasa a la tarjeta lateral); el título de sección es el `h1`, y `CONTENT_HEADING_OFFSET` baja a 1 para que el Markdown empiece en `h2`. El menú de tres puntos se ve con hover, foco dentro de la fila, o en la fila elegida (con CSS; sigue en el DOM y accesible por teclado). Orden de acciones al pie: "Ir a la práctica" (principal, grande), "Marcar como hecha/pendiente" (secundario, grande), "Regenerar sección" (tenue), "Siguiente sección" (secundario). `LessonView` pasa `practicePath = /learnings/<id>/practice?s=<sección>`. El pie de la página: uso de IA a la izquierda, acciones del plan a la derecha, en texto 0.875 rem secundario.
- [ ] **Step 5: Verificar** `pnpm -C ui test && pnpm -C ui lint && pnpm -C ui build`.
- [ ] **Step 6: Commit** `feat(ui): lección con índice en tarjeta, antetítulo con minutos y acciones al pie`.

---

### Task 5: Vista de práctica

**Files:**
- Create: `ui/src/pages/learning/PracticeView.tsx`, `PracticeView.test.tsx`
- Create: `ui/src/pages/learning/recommended.ts`, `recommended.test.ts`
- Delete: `ui/src/components/PracticeBlock.tsx` y su test, tras mover sus casos a `PracticeView.test.tsx`
- Modify: `ui/src/App.tsx` (ruta `practice`), `ui/src/pages/learning/LessonView.tsx` (ya no pinta la práctica), `ui/src/pages/ExercisePage.tsx` y su test (enlace de vuelta)
- Modify: `ui/src/styles.css` (sección "Práctica y ejercicios"), `ui/src/i18n/*.json`

**Interfaces:**
- Consumes: `usePlan()`, `useToggleDone` (Task 3); `DifficultyChip`, `ExerciseStatusChip`, `DockerGate`; `api.proposeExercises(sectionId)`.
- Produces: `recommendedExercise(exercises: Exercise[]): Exercise | undefined` — el de menor `position` cuyo `status !== 'passed'`.

Textos nuevos: `practice.pageTitle`: "Práctica · {{section}}" / "Practice · {{section}}"; `practice.pageSubtitle`: "Elige un ejercicio. Empieza por el recomendado." / "Pick an exercise. Start with the recommended one."; `practice.recommended`: "Recomendado" / "Recommended"; `practice.others`: "Otros ejercicios" / "Other exercises" (título de la rejilla; el botón de pedir más reutiliza `practice.more`); `practice.progress.title`: "Tu progreso" / "Your progress"; `practice.progress.count`: "{{done}} de {{total}}" / "{{done}} of {{total}}"; `practice.backToLesson`: "Volver a la lección" / "Back to the lesson".

- [ ] **Step 1: Tests que fallan** de `recommendedExercise`: lista vacía → `undefined`; todos superados → `undefined`; `[passed(1), ready(2), outlined(3)]` → el de posición 2; no depende del orden de entrada.
- [ ] **Step 2: Tests que fallan** de `PracticeView` (montada bajo `LearningPage` con el cliente falso):
  - `h1` "Práctica · <título de sección>" y enlace "Volver a la lección" a `/learnings/<id>?s=<sección>`.
  - con ejercicios: el recomendado lleva la píldora "Recomendado" y enlaza a `/exercises/<id>`; el resto está bajo "Otros ejercicios"; con todos superados no hay "Recomendado".
  - sin ejercicios: se ve `practice.intro` y el botón "Practicar"; pulsarlo llama una vez a `api.proposeExercises`, queda deshabilitado con `aria-busy` y al terminar se relee el plan.
  - **Review Focus 1:** con una propuesta en curso, navegar a la lección y volver a la práctica no llama otra vez a `proposeExercises` y el botón sigue ocupado. Igual si `detail.proposingSectionIds` incluye la sección.
  - con `planLocked`, los botones de proponer están deshabilitados.
  - panel "Tu progreso": "3 de 9", `progressbar`, "Siguiente sección" enlaza a `/learnings/<id>?s=<siguiente>` y no existe en la última sección; "Marcar como hecha" llama a `setSectionDone`.
  - **Review Focus 2:** sin `s`, con `s` inexistente, con sección sin contenido o con su generación en curso → redirección a `/learnings/<id>` (conservando `s` si la sección existe).
  - todos los casos que cubría `PracticeBlock.test.tsx` (aviso de Docker, nota de un ejercicio fallido, error al proponer) siguen cubiertos aquí.
  - `ExercisePage`: el enlace de vuelta de un ejercicio con sección es `/learnings/<plan>/practice?s=<sección>`; sin sección, `/learnings/<plan>`.
- [ ] **Step 3: Verlos fallar.**
- [ ] **Step 4: Implementar** según "Práctica" del spec: dos columnas (ejercicios / panel de 22 rem), tarjeta grande del recomendado (título, objetivo, dificultad, "Recomendado", estado), rejilla de tarjetas pequeñas en las que toda la tarjeta es el enlace, panel "Tu progreso" con "Siguiente sección" (principal), "Marcar como hecha/pendiente" (secundario) y "Otros ejercicios" (`.button--quiet`, la acción de proponer más). El estado `proposing` vive en el contexto del plan, no en esta vista.
- [ ] **Step 5: Verificar** `pnpm -C ui test && pnpm -C ui lint && pnpm -C ui build`.
- [ ] **Step 6: Commit** `feat(ui): la práctica de una sección es una pantalla propia`.

---

### Task 6: Onboarding, nuevo aprendizaje, repo, ajustes y piezas comunes

**Files:**
- Modify: `ui/src/styles.css` (secciones "Onboarding y ajustes", "Progreso de operaciones", "Markdown generado", "Panel de permiso", "Confirmación en la página", "Página del repo", "Menú flotante de fila", "Docker", mensajes y diálogos)
- Modify, solo si hace falta una clase: `ui/src/pages/{Onboarding,NewLearning,RepoPage,Settings}.tsx`, `ui/src/components/{TechnologyList,PermissionPanel,RepoPermission,OperationProgress,RowMenu,ConfirmButton,AiNoticeDialog,ErrorMessage,ScrollToTop,DockerGate,ExercisesSettings,OrphanExercises}.tsx`
- Modify: `ui/src/App.tsx` solo si los toasts necesitan clases propias

**Interfaces:** Consumes las clases y variables de Task 1. No produce nada para otras tareas.

- [ ] **Step 1: Recorrer cada sección de CSS listada** y llevarla al sistema nuevo: bloques como tarjetas sin borde; filtros de tipo de tecnología como píldoras seleccionables (la activa en acento); píldoras de permiso y de tipo con las variantes de `.chip`; menús flotantes y diálogos como superficie con `--radius-card` y sombra suave; avisos de error/advertencia como tarjeta con una banda o tinte del color de estado y texto legible (AA) en ambos temas; progreso de operaciones con la barra nueva; bloques de código Markdown sobre `--color-code-bg` con radio 10 px y, si llevan nombre de archivo, este encima en texto secundario; toasts de sonner con `--font-sans`, radio y superficies de la app (por variables CSS de sonner o clases en `toastOptions`).
- [ ] **Step 2: Buscar restos.** `grep -nE "#[0-9a-fA-F]{3,8}\b" ui/src/styles.css` solo devuelve líneas dentro de los bloques de variables de `:root`; `grep -n "1px solid" ui/src/styles.css` solo devuelve divisores estructurales justificados (tablas, árbol de archivos, divisores del editor).
- [ ] **Step 3: Verificar** `pnpm -C ui test && pnpm -C ui lint && pnpm -C ui build`. Ningún test cambia sus aserciones en esta tarea.
- [ ] **Step 4: Commit** `feat(ui): el resto de pantallas y las piezas comunes siguen el sistema visual nuevo`.

---

### Task 7: Pantalla del ejercicio y tema de Monaco

**Files:**
- Modify: `ui/src/styles.css` (secciones "Editor de código", "Pantalla del ejercicio")
- Modify: `ui/src/components/monaco.ts`, `monaco.test.ts`, `ui/src/components/CodeEditor.tsx`
- Modify, solo si hace falta una clase: `ui/src/pages/{ExercisePage,ExercisePreparation,ExerciseWorkbench}.tsx`, `ui/src/components/{FileTree,EditorTabs,OutputPanel,AttemptView,TutorChat,ReviewPanel,ExerciseMenu}.tsx`

**Interfaces — Produces:** en `monaco.ts`, `themeFor(dark: boolean): 'lal-dark' | 'lal-light'` y el registro de ambos temas con `monaco.editor.defineTheme` al cargar Monaco. Los colores se leen de las variables CSS (`--color-code-bg`, `--color-text`, `--color-syntax-*`) con `getComputedStyle(document.documentElement)` en el momento de definir el tema, y se redefinen cuando cambia `prefers-color-scheme`.

- [ ] **Step 1: Tests que fallan** en `monaco.test.ts`: `themeFor(true)` es `'lal-dark'` y `themeFor(false)` es `'lal-light'`; al inicializar se llama a `defineTheme` con ambos nombres; el fondo del editor (`colors['editor.background']`) del tema oscuro es el valor de `--color-code-bg` puesto en el documento del test.
- [ ] **Step 2: Verlos fallar**, implementar, verlos pasar. `CodeEditor` usa `themeFor` y cambia de tema al cambiar el del sistema, como hoy.
- [ ] **Step 3: Estilos de la pantalla:** explorador, editor y panel derecho como tres tarjetas separadas por hueco de `var(--space-4)`, sin líneas entre ellas; pestañas del editor y del panel derecho con la activa en acento (texto y subrayado o relleno); salida de "Ejecutar"/"Comprobar" sobre `--color-code-bg` en mono; chat de pistas con burbujas de superficie hundida; botones de acción ("Ejecutar", "Comprobar") con las clases nuevas; pantalla de preparación con sus etapas en tarjeta y la barra nueva. Fuente de Monaco: `Roboto Mono Variable`.
- [ ] **Step 4: Verificar** `pnpm -C ui test && pnpm -C ui lint && pnpm -C ui build` (la comprobación de bundle debe seguir pasando).
- [ ] **Step 5: Commit** `feat(ui): pantalla del ejercicio en tarjetas y editor con los colores de la app`.

---

### Task 8: Pasada visual, documentación y paquetes

**Files:**
- Modify: lo que la pasada destape en `ui/src/styles.css` y componentes
- Create: `docs/superpowers/plans/2026-12-01-rediseno-visual-pendientes.md`
- Modify: `README.md` si describe pantallas que han cambiado

- [ ] **Step 1: Ver la app en un navegador** con el cliente falso (`ui/src/api/fakeClient.ts`), sin lanzar Tauri: una entrada temporal sin commitear que monte `<App />` con `FakeClient` y datos que se parezcan a las capturas (dos planes 2/9 y 3/9, un repo con permiso, una sección con un bloque de código, tres ejercicios fácil/media/difícil). Capturar a 1264×790 en oscuro: Inicio, Lección y Práctica, y compararlas con las de referencia lado a lado.
- [ ] **Step 2: Corregir las diferencias** de proporción, espaciado, tamaño de letra y color que se vean, y volver a capturar.
- [ ] **Step 3: Recorrer el resto** en oscuro y en claro: onboarding, nuevo aprendizaje (lista de tecnologías con filtros y paginación), repo, ajustes, preparación de ejercicio, ejercicio con editor, un menú flotante abierto, una confirmación, un error, un toast. Comprobar además **Review Focus 3, 4 y 5:** títulos de 80 caracteres en plan, sección y ejercicio; ventana a 700 px de ancho; tema claro sin restos oscuros. Corregir lo que falle.
- [ ] **Step 4: Borrar la entrada temporal** y cerrar servidor y navegador. `git status` no muestra ficheros sin seguimiento; `pgrep -fa vite` no devuelve nada.
- [ ] **Step 5: Escribir los pendientes**: lista de comprobaciones manuales para el usuario en la app empaquetada (fuentes cargadas en WebKitGTK, Monaco con el tema nuevo, tema claro del sistema, las tres pantallas frente a las capturas) y los detalles menores que queden.
- [ ] **Step 6: Verificar y empaquetar.** `pnpm -C ui test && pnpm -C ui lint && pnpm -C ui build`, y `pnpm -C ui tauri build` para regenerar `.deb` y AppImage.
- [ ] **Step 7: Commit** `fix(ui): ajustes de la pasada visual` y `docs: pendientes del rediseño visual`.
