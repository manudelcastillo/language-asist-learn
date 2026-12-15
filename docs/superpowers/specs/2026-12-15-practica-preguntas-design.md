# Práctica con preguntas de decisión — diseño

## Por qué

Con la IA escribiendo el código, practicar escribiéndolo a mano ya no se
parece a cómo se trabaja. Lo realista es saber responder bien cuando la IA
pregunta cómo resolver algo técnico ("¿dónde guardarías este estado?",
"¿qué estrategia de caché usarías?"). La práctica de cada sección pasa a ser,
por defecto, una **ronda de preguntas en tarjetas**. Los ejercicios de código
actuales no se quitan: quedan detrás de un interruptor por sección.

## Objetivos

- Por defecto, la práctica de una sección es una ronda de 5 preguntas de
  decisión técnica sobre la sección, cada una con 3 a 5 opciones y una mejor.
- Interruptor por sección "Ejercicios de código", apagado por defecto. Encendido,
  la práctica es exactamente la de ahora (propuesta, tarjetas de ejercicio,
  Docker).
- Al responder se marca la mejor opción y cada opción explica en una línea
  por qué sí o por qué no. Al final, "N de M".
- Las rondas se guardan y se pueden repetir; otra ronda nueva es otro gasto
  de IA que solo se lanza al pedirlo.
- Las preguntas falladas sugieren su concepto en Repasar.

## No objetivos

- No se cambia nada de los ejercicios de código ni de su página.
- No se guarda el progreso a mitad de ronda: si sales antes de terminar,
  la ronda vuelve a empezar.
- Sin cronómetro, sin rachas, sin puntuación global del plan.
- No se marca la sección como hecha automáticamente al acabar una ronda.

## Anti-objetivos

- Que la IA se lance sola (al abrir la práctica, al cambiar el interruptor o
  al acabar una ronda). Solo con el botón.
- Pedir Docker para las preguntas.
- Perder ejercicios de código ya creados al apagar el interruptor.

## Enfoques considerados

1. **Ronda guardada en base de datos, generada al pulsar (elegido).** Igual
   que "proponer ejercicios": la llamada espera a la IA sin operación en
   segundo plano, con la misma guarda contra pedirla dos veces. Las rondas y
   los intentos se guardan; repetir es gratis.
2. **Ronda efímera solo en memoria de la UI.** Menos código, pero cada
   repetición cuesta IA y se pierde al salir. Contradice "guardadas y
   repetibles".
3. **Reutilizar las tarjetas de Repasar (pregunta/respuesta).** No tienen
   opciones ni explicación por opción; forzarlas mezclaría dos cosas
   distintas.

## Cómo funciona

### Datos (migración `0005_quiz.sql`)

- `sections.code_exercises INTEGER NOT NULL DEFAULT 0`: el interruptor. La
  migración lo enciende en las secciones que ya tienen algún ejercicio, para
  que nadie pierda de vista lo que ya tenía; las demás y las nuevas empiezan
  en preguntas. *(Decisión del diseño.)*
- `quiz_rounds(id, section_id → sections ON DELETE CASCADE, position, created_at)`.
- `quiz_questions(id, round_id → quiz_rounds ON DELETE CASCADE, position,
  prompt, concept, options, best)`: `options` es JSON
  `[{ "text": …, "why": … }]` (3 a 5), `best` el índice de la mejor,
  `concept` el nombre corto de lo que se evalúa (para Repasar).
- `quiz_attempts(id, round_id → quiz_rounds ON DELETE CASCADE, answers,
  correct, total, created_at)`: `answers` es JSON con el índice elegido por
  pregunta. Se guarda solo al terminar la ronda.

### Núcleo (`learn-core`)

- `set_section_code_exercises(section_id, bool) -> Section` (sin IA).
- `propose_quiz(section_id) -> QuizRound`: como `propose_exercises`:
  requiere contenido en la sección, plan sin regenerar ni explorar
  (`require_plan_idle`), una guarda por sección (no se pide dos veces a la
  vez), uso registrado en `ai_usage` con su nombre (`quiz`), prompts nuevos
  `quiz_system.md` / `quiz_task.md` en el idioma del plan, salida JSON con
  esquema. Validación: se descartan preguntas sin texto, con menos de 3 o más
  de 5 opciones, con opciones o explicaciones vacías o con `best` fuera de
  rango; se guardan las 5 primeras válidas; ninguna válida es
  `InvalidResponse`. El prompt pide escenarios de decisión realistas sobre
  el contenido de la sección, no preguntas de memoria, y que la mejor opción
  no sea siempre la misma posición (además se barajan al guardar).
- `quiz_rounds(section_id) -> Vec<QuizRound>` con sus preguntas y su último
  intento (para mostrar "4 de 5" en la lista).
- `finish_quiz(round_id, answers: Vec<u32>) -> QuizAttempt`: valida que haya
  una respuesta por pregunta y dentro de rango (si no, `InvalidInput`),
  calcula aciertos, guarda el intento y, en la misma transacción y sin
  romperla si falla (como `suggest_if_stuck_best_effort`), sugiere para cada
  pregunta fallada un concepto **teórico** de la sección con el nombre de su
  `concept`, estado sugerido, origen automático y motivo nuevo
  `SuggestionReason::Quiz`. No se duplica: si el plan ya tiene un concepto
  con el mismo nombre (`same_name`, cualquier estado, también descartado),
  no se crea otro.
- `LearningDetail` incluye `codeExercises` en cada sección.
- La guarda de `propose_quiz` es independiente de la de ejercicios (se
  pueden pedir ambas a la vez); en la UI, `isProposing` distingue el tipo.
- Varias preguntas falladas con el mismo `concept` sugieren un solo concepto;
  cuenta cualquier concepto del plan con ese nombre, teórico o práctico.
  `finish_quiz` devuelve también los conceptos sugeridos, para la línea que
  lleva a Repasar. Al aceptar la sugerencia se lanzan sus tarjetas como con
  cualquier teórico (ya ocurre en `accept_concept`).
- Regenerar el plan borra las rondas en cascada con sus secciones;
  regenerar solo el contenido de una sección las conserva.

### Tauri

Comandos finos: `set_section_code_exercises`, `propose_quiz` (async),
`quiz_rounds`, `finish_quiz`.

### Interfaz

En la vista de práctica (`PracticeView`):

- Cabecera: además del título y "volver a la lección", un interruptor
  "Ejercicios de código" (accesible, `role="switch"`). Al cambiarlo se guarda
  y la vista cambia sin lanzar nada.
- **Encendido:** lo de ahora, sin cambios.
- **Apagado (por defecto):**
  - Sin rondas: tarjeta con una frase de qué es y el botón "Empezar ronda"
    (sin `DockerGate`). Mientras espera, botón ocupado como en "Practicar".
  - Con rondas: al entrar se muestra la más reciente. Si nunca se ha
    terminado, se juega desde la pregunta 1; si ya tiene intento, se ve su
    resultado con "Repetir esta ronda" y "Nueva ronda". *(Decisión del
    diseño.)* La ronda se juega en una tarjeta grande, una
    pregunta cada vez, con "Pregunta 2 de 5" y una `ProgressBar`. Las opciones
    son botones de una lista; al elegir se bloquean, la mejor se marca en
    verde, la elegida si es otra en rojo, y debajo de cada opción aparece su
    "por qué". Luego "Siguiente" (o "Ver resultado" en la última).
  - Resultado: "4 de 5", las preguntas falladas con su concepto, y si se
    sugirió algo, una línea que lleva a Repasar. Botones "Repetir esta ronda"
    y "Nueva ronda" (este gasta IA).
  - Debajo, la lista de rondas anteriores (fecha y último resultado), cada
    una se puede volver a hacer.
- El panel lateral "Tu progreso" se mantiene igual; su botón "Otros
  ejercicios" pasa a "Nueva ronda" en modo preguntas.
- Textos en `es.json` y `en.json`; estilos con las variables de
  `styles.css` y las piezas existentes (`.card`, botones, `.chip`,
  `ProgressBar`), siguiendo `docs/guia-de-estilo.md`. La tarjeta de
  pregunta se añade a la guía y a `#/estilo`.
- `fakeClient` con datos de ejemplo para las pruebas.

## Lo que queda al constructor

- Nombres concretos de tipos y componentes, y reparto en archivos.
- Si `quiz_rounds` va dentro de `LearningDetail` o en una llamada aparte
  (preferible aparte, para no engordar el detalle del plan).
- Redacción exacta de los prompts, siguiendo el estilo de `exercise_outline_*`.
