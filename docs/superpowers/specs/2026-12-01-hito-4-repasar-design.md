# Hito 4 — Repasar

Fecha: 2026-12-01. Estado: pendiente de aprobación.

Parte del diseño general `2026-11-26-language-asist-learn-design.md` (§5.7). Se apoya en lo construido en los hitos 2 (planes y secciones) y 3 (ejercicios en Docker). La interfaz sigue `docs/guia-de-estilo.md`.

## Intención

Aprender una tecnología deja cosas que no terminan de entrar. El usuario quiere tenerlas apuntadas y que la app se las vuelva a poner delante a su debido tiempo, sin tener que acordarse él, hasta que se le queden. Es el cierre del ciclo aprender → practicar → repasar.

## Lo que decidió el usuario

- **Entradas:** "me cuesta" a mano y detección automática; las automáticas se muestran como sugerencia y se pueden descartar (diseño general).
- **Repaso mixto:** tarjetas de pregunta y respuesta para lo teórico; para lo práctico, **rehacer un ejercicio que ya existe desde sus archivos de partida** (opción C). Ni ejercicios nuevos en Docker en cada repaso (A) ni retos cortos corregidos por la IA (B), "por ahora".
- **Programación:** **cajas fijas** (opción A): cada acierto sube el concepto de caja y vuelve más tarde; un fallo lo devuelve al principio. Tres respuestas: "Otra vez", "Bien", "Fácil".

## Propuestas mías que el usuario no ha discutido (aceptó con "ok" la línea general)

- Qué es un concepto: el nombre de uno de los conceptos clave de la sección o un texto propio, con una nota opcional.
- Detección automática por reglas, sin IA.
- Tarjetas escritas por la IA una vez, al añadir el concepto, editables.
- Ejercicios sin tests: el usuario se califica.

## Objetivos

- Apuntar un concepto difícil en un clic desde una lección o un ejercicio.
- Que la app proponga sola los ejercicios donde el usuario se ha atascado.
- Una sesión diaria "Repaso de hoy" con lo que toca, una cosa cada vez.
- Ver y gestionar todos los conceptos: aceptar o descartar sugerencias, editar, borrar, ver cuándo vuelve cada uno.

## Fuera de alcance

- Ejercicios nuevos generados para cada repaso (A) y retos cortos corregidos por la IA (B).
- SM-2, FSRS u otro algoritmo adaptativo.
- Avisos del sistema o recordatorios fuera de la app.
- Actualizar el perfil o la "memoria propia" con los conceptos difíciles (hito 5).
- Estadísticas o gráficas de repaso; importar o exportar a Anki.

## Lo que no puede pasar

- Gastar IA sin que el usuario lo pida: las tarjetas se generan solo al añadir un concepto teórico por una acción suya (o al pulsar "Generar tarjetas"), nunca dos veces a la vez para el mismo concepto, nunca al abrir una página.
- Perder el trabajo del usuario: empezar un repaso práctico guarda siempre sus archivos en `_copia-<fecha>/`, exactamente como "Restablecer archivos".
- Agobiar: las sugerencias automáticas no entran solas en el repaso; quedan esperando a que el usuario las acepte.

## Enfoques considerados

Repaso práctico (lo decidió el usuario):

1. **Rehacer el ejercicio existente (elegido).** Gratis, sin esperas, corrección automática con los tests ocultos que ya existen. A cambio, el usuario puede recordar la solución.
2. Ejercicio nuevo en Docker en cada repaso: el más fiel, pero el coste de preparar un ejercicio por cada repaso.
3. Reto corto corregido por la IA: barato, pero sin ejecutar código.

Programación (lo decidió el usuario):

1. **Cajas fijas (elegido).** Transparente ("vuelve en 7 días") y suficiente para decenas de conceptos.
2. SM-2: algo más fino, pide puntuar de 0 a 5.
3. FSRS: el más preciso con muchos repasos, opaco y con una dependencia más.

## Modelo

### Concepto

| Campo | Notas |
|---|---|
| `id` | UUID |
| `learning_id` | plan al que pertenece; se borra con él |
| `section_id` | opcional; si se quita la sección, queda en nulo |
| `exercise_id` | opcional; si se borra el ejercicio, queda en nulo |
| `kind` | `theory` o `practice` |
| `name` | texto corto (un concepto clave de la sección o lo que escriba el usuario) |
| `note` | opcional: la duda con sus palabras |
| `status` | `suggested`, `active` o `dismissed` |
| `source` | `manual` o `auto` |
| `box` | 0 a 5 (0 = nuevo o reiniciado) |
| `due_on` | fecha local (sin hora) del próximo repaso; solo cuenta si `status = active` |
| `reviewed_at` | último repaso |
| `created_at`, `updated_at` | |

Un concepto práctico siempre nace con `exercise_id`. Si su ejercicio desaparece, el concepto pasa a teórico (conserva nombre y nota) y la próxima vez que toque se ofrece "Generar tarjetas".

Los descartados (`dismissed`) se conservan para no volver a sugerir lo mismo; no aparecen en ninguna lista salvo un contador en la página de conceptos.

### Tarjeta

`id`, `concept_id` (se borra con el concepto), `position`, `question` y `answer` (Markdown). Un concepto teórico tiene de 1 a 3.

### Repaso (historial)

`id`, `concept_id`, `grade` (`again`, `good`, `easy`), `box_before`, `box_after`, `created_at`. Sirve para mostrar "último repaso" y para depurar; no se usa para programar.

Todo va en una migración nueva, `0004_review.sql`.

## Programación por cajas

Intervalos tras subir a la caja *n* (1 a 5): **1, 3, 7, 16 y 35 días**.

- Concepto nuevo o aceptado: `box = 0`, `due_on = hoy`.
- **Otra vez:** `box = 0`, `due_on = mañana`.
- **Bien:** `box = min(box + 1, 5)`, `due_on = hoy + intervalo[box]`.
- **Fácil:** `box = min(box + 2, 5)`, `due_on = hoy + intervalo[box]`.

"Hoy" es la fecha local del equipo. Un concepto entra en "Repaso de hoy" si está activo y `due_on <= hoy`; lo atrasado no se acumula de ninguna otra forma (sigue en la lista hasta que se repasa). La lógica vive en una función pura del core, con tests de cada caso.

## Entradas

### "Me cuesta" en una lección

En las acciones al pie de la lección (`SectionContent`), un botón tenue **"Me cuesta"** (solo con contenido generado). Abre un panel flotante (como `RowMenu`, con `@floating-ui/react`) con:

- los conceptos clave de la sección como píldoras seleccionables (varias);
- un campo opcional "¿Qué no te queda claro?";
- "Añadir a mis repasos" (deshabilitado si no hay ninguna píldora marcada ni texto).

Cada píldora marcada crea un concepto teórico activo con ese nombre y la nota. Si solo hay texto, crea uno con el texto como nombre (cortado a 80 caracteres; el texto completo va en la nota). Un concepto que ya existe activo en el mismo plan con el mismo nombre (sin distinguir mayúsculas) no se duplica: se le añade la nota si es nueva.

Tras añadirlos se generan sus tarjetas (ver abajo) y un aviso confirma "Añadido a tus repasos".

### "Me cuesta" en un ejercicio

En el menú del ejercicio (`ExerciseMenu`), la entrada **"Me cuesta"** crea un concepto práctico activo enlazado al ejercicio, con el título del ejercicio como nombre. Solo se ofrece si el ejercicio está preparado (`ready` o `passed`). Si ya existe uno para ese ejercicio, la entrada dice "Ya está en tus repasos" y no hace nada; si estaba sugerido o descartado, lo activa.

### Detección automática

Sin IA, en el core, al guardar el resultado de un "Comprobar" o una petición de pista:

- el ejercicio acumula **2 o más "Comprobar" fallidos**, o
- se ha pedido **una pista**,

y no existe ya un concepto para ese ejercicio (en cualquier estado): se crea uno práctico **sugerido** (`source = auto`). Si el ejercicio se supera después, la sugerencia sigue ahí: el usuario decide.

## Tarjetas

Al activarse un concepto teórico sin tarjetas, el core lanza una operación en segundo plano (`kind = cards`, en el registro de operaciones existente, con su progreso y su uso de IA) que pide a la IA de 1 a 3 tarjetas en JSON:

- contexto: nombre y nota del concepto, título, objetivo y contenido de la sección si existe, perfil del alumno e idioma de la interfaz;
- prompts versionados `cards_system.md` y `cards_task.md`, como los demás;
- salida validada (pregunta y respuesta no vacías, respuesta en Markdown, como mucho 3); `max_tokens` del orden de 2 000.

Una sola generación a la vez por concepto. Si la IA no está configurada o falla, el concepto queda activo sin tarjetas y lo dice; en el repaso y en su ficha se ofrece "Generar tarjetas". El usuario puede editar, añadir o quitar tarjetas a mano.

## Repaso de hoy (`/repaso`)

Una sesión con los conceptos que tocan, ordenados por `due_on` y después por plan. Una cosa cada vez, con "3 de 7" y barra de progreso arriba.

**Teórico.** Muestra la pregunta de una tarjeta (rota por `position` según el número de repasos del concepto). "Mostrar respuesta" la descubre y aparecen **Otra vez / Bien / Fácil**, cada uno con lo que significa ("mañana", "en 3 días"…). Sin tarjetas: "Generar tarjetas" o "Saltar".

**Práctico.** Muestra el ejercicio (título, objetivo, plan) y **"Rehacer ejercicio"**, que:

1. pide confirmación ("Se guarda lo que tienes en una copia y vuelves a los archivos de partida");
2. hace exactamente lo que hace "Restablecer archivos";
3. abre la página del ejercicio en modo repaso (`/exercises/:id?repaso=<conceptId>`).

En modo repaso la página del ejercicio lleva arriba un aviso "Repasando «nombre»" con los botones de calificación:

- ejercicio con tests: tras un "Comprobar" superado se resaltan **Bien / Fácil**; **Otra vez** está siempre disponible ("no me ha salido");
- ejercicio solo de revisión: las tres desde el principio.

Calificar vuelve a `/repaso`, al siguiente. Salir sin calificar deja el concepto pendiente.

Al terminar: "Repaso hecho por hoy" y cuántos vuelven mañana.

## Mis conceptos (`/repaso/conceptos`)

- **Sugerencias** arriba, si las hay: nombre, ejercicio, por qué se sugiere ("2 comprobaciones fallidas", "pediste una pista"), **Añadir** y **Descartar**.
- **Activos**, agrupados por plan: nombre, píldora teórico o práctico, sección o ejercicio, "vuelve hoy / mañana / en 5 días", caja como barra de 5 pasos. Menú de fila: editar (nombre, nota, tarjetas), reiniciar (caja 0, hoy), borrar (con confirmación).
- Contador de descartados con "Ver" para recuperarlos.

## Inicio y navegación

- En la cabecera, junto a Ajustes, un enlace **"Repaso"** con el número de pendientes de hoy si los hay.
- En Inicio, encima de "Mis aprendizajes", una tarjeta **"Repaso de hoy"**: "N conceptos para repasar" y el botón principal "Repasar"; si hay sugerencias, "N sugerencias" con enlace a Mis conceptos. Sin pendientes ni sugerencias, la tarjeta no se muestra.

## Interfaces

- **Core (`learn-core`):** módulo `review` (modelo, almacén, programación por cajas pura, detección automática) y su prompt de tarjetas; operaciones nuevas en la fachada `App` (añadir desde lección, añadir desde ejercicio, listar de hoy, listar todos, aceptar, descartar, editar, borrar, reiniciar, calificar, generar tarjetas, editar tarjetas). La detección se engancha donde hoy se guardan los "Comprobar" y las pistas.
- **Tauri:** comandos finos para lo anterior; el progreso de `cards` por el evento de operaciones que ya existe.
- **UI:** tipos y cliente (Tauri y falso), páginas `/repaso` y `/repaso/conceptos`, el panel "Me cuesta", la entrada del menú del ejercicio, el modo repaso de la página del ejercicio, la tarjeta de Inicio y el enlace de la cabecera. Textos en es y en.

## Verificación

- Tests del core: cada regla de cajas, la detección (umbral de fallos, pista, sin duplicados, descartados no vuelven), deduplicación de "Me cuesta", paso de práctico a teórico al borrar el ejercicio, la generación de tarjetas con IA falsa (éxito, fallo, salida inválida, no dos a la vez).
- Tests de la UI con el cliente falso: el panel "Me cuesta", la sesión de repaso (teórico y práctico), calificar, sugerencias, la tarjeta de Inicio.
- Prueba manual del usuario en la app empaquetada.

## Decisiones del constructor tras la revisión del diseño

- **Umbral de la detección:** cuenta todos los "Comprobar" del ejercicio con resultado de tests fallido (`passed = false`), desde siempre; los que acaban por tiempo o por un error de Docker no cuentan. Una pista basta. Un concepto descartado no se vuelve a sugerir nunca.
- **"Superado" en un repaso práctico:** al pulsar "Rehacer ejercicio" se guarda en el concepto la hora de inicio del repaso; cuenta solo un "Comprobar" superado posterior a esa hora. Restablecer no cambia el estado del ejercicio.
- **Si no se puede rehacer** (ejercicio no preparado o fallido, Docker no disponible): el repaso lo dice y ofrece calificarse igualmente con los tres botones. Si falta el entorno, la página del ejercicio ofrece prepararlo como hoy. El concepto no cambia de tipo.
- **Tarjetas en paralelo:** el objetivo de una operación gana un `concept_id`; una operación `cards` por concepto, varias a la vez si "Me cuesta" crea varios conceptos, nunca dos para el mismo.
- **"Hoy":** fecha local del equipo (cambio de día a medianoche). La función de programación recibe la fecha como parámetro; la fachada la toma del reloj local.
- **Duplicados de "Me cuesta":** los conceptos teóricos solo existen activos (se crean a mano y se borran); la deduplicación compara con los activos del plan. La reactivación de sugeridos o descartados es solo para los prácticos.
- **Ejercicios solo de revisión:** los de tipo `reviewOnly`.
- **Contadores de la cabecera y de Inicio:** se vuelven a leer al navegar y después de añadir, aceptar, descartar o calificar; sin sondeo.

## Rama

`hito-4-repasar`, desde `main`.

## Queda a criterio del constructor

Nombres internos, la forma exacta del JSON de tarjetas, el texto de los prompts, los detalles visuales dentro de la guía de estilo, y el orden de las tareas del plan.
