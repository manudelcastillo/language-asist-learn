# Hito 2 (Aprender): diseño

Fecha: 2026-11-27
Estado: aprobado
Amplía: `2026-11-26-language-asist-learn-design.md` (secciones 5.3, 5.4 y 5.8). Donde difieran, manda este documento.

## 1. Intención

Que la app sirva ya para aprender. El usuario apunta a un repo local, la IA lo explora y propone las tecnologías y conceptos que contiene, el usuario elige una y obtiene un plan de estudio por secciones, con explicaciones adaptadas a su perfil y ejemplos sacados de ese repo. También puede aprender una tecnología escribiendo solo su nombre, sin repo.

Es el primer hito con valor de uso. Los ejercicios llegan en el hito 3.

## 2. Objetivos, no-objetivos y anti-objetivos

**Objetivos**
- Añadir un repo local como fuente y dar permiso para que la IA lo lea.
- Detección: la IA explora el repo y propone una lista de tecnologías y conceptos, cada uno con el motivo y los archivos que lo delatan. Lo que no tenga claro lo marca como duda para que el usuario lo confirme.
- El usuario ajusta la lista: descarta, confirma dudas y añade palabras clave propias ("docker", "webgl", "websocket"…).
- **Un plan = una tecnología o palabra clave.** Cada plan tiene su progreso.
- Crear un plan desde una tecnología de un repo (con ejemplos del repo) o desde una palabra clave suelta (solo con lo que la IA ya sabe).
- Plan por secciones; el contenido de cada sección se genera al abrirla, en streaming, con analogías a los lenguajes del perfil.
- Marcar secciones como hechas, regenerar una sección, reordenar y quitar secciones.
- Ver qué archivos ha leído la IA y cuánto ha gastado cada operación.

**No-objetivos (llegan en hitos posteriores)**
- Ejercicios, editor y Docker (hito 3).
- Botón "me cuesta", conceptos difíciles y repaso (hito 4).
- Escaneo de los repos propios para el perfil, memoria importada y valoración de analogías (hito 5).
- Repos remotos (clonar desde una URL): solo carpetas locales.
- Varias tecnologías en un mismo plan.

**Anti-objetivos**
- Que la IA lea un archivo sin que el usuario haya dado permiso para ese repo, o un archivo excluido.
- Que la IA pueda leer fuera de la carpeta del repo, o modificar algo.
- Explicaciones genéricas que ignoren el perfil o, habiendo repo, que no usen su código.
- Un gasto sin límite: una exploración que no para.

## 3. Restricciones

- Las del hito 1 siguen vigentes: lógica en `learn-core` sin Tauri, UI solo a través de `ApiClient`, keys solo en el llavero, es/en.
- Proveedores: Anthropic, OpenAI-compatible y Ollama. La exploración necesita que el modelo soporte llamadas a herramientas.
- El repo se abre siempre en **solo lectura**.

## 4. Enfoques considerados (cómo llega el código del repo a la IA)

| Enfoque | A favor | En contra |
|---|---|---|
| A. Selección en dos pasos: la IA ve el mapa del repo y pide una lista de archivos, que el usuario aprueba | Se sabe de antemano qué se envía; coste predecible; funciona con cualquier modelo | Una sola oportunidad de elegir archivos: plan más pobre si elige mal |
| **B. La IA explora el repo con herramientas de solo lectura** (*elegido por el usuario*) | Es la que mejor entiende un framework interno | El permiso no puede ser archivo a archivo; coste variable; peor con modelos locales |
| C. Búsqueda local por palabras clave, sin IA | Simple y barata | No sirve para frameworks internos |

Se eligió **B**. Sus tres inconvenientes se tratan así: permiso por repo con exclusiones y registro de lo leído (5.2), topes de pasos y de bytes (5.3), y aviso con alternativa cuando el modelo no soporta herramientas (5.3).

## 5. Diseño

### 5.1 Flujo

```
Con repo                                   Sin repo
────────                                   ────────
Añadir repo (carpeta)                      Escribir palabra clave
  → permiso + exclusiones                    │
  → exploración de detección                 │
  → lista de tecnologías (ajustable)         │
  → "Aprender" en una                        │
      → exploración enfocada                 │
      → notas del repo                       │
      ↓                                      ↓
                 Plan por secciones
                   → abrir sección: contenido generado (streaming)
                   → marcar hecha / regenerar / reordenar / quitar
```

### 5.2 Permiso y exclusiones

- Al añadir un repo, antes de cualquier llamada a la IA, la app muestra una pantalla de permiso: "La IA podrá leer los archivos de esta carpeta, excepto los excluidos. No puede modificar nada".
- **Excluidos por defecto** (el usuario puede ver la lista y añadir rutas o patrones):
  - lo que ignora git (`.gitignore`) y la carpeta `.git`;
  - archivos de secretos habituales: `.env`, `.env.*`, `*.pem`, `*.key`, `id_rsa*`, `*.p12`, `*.pfx`, `*.keystore`, `credentials*.json`, `secrets.*`;
  - binarios y archivos de más de 256 KB.
- El permiso se guarda por repo con sus exclusiones y la fecha. Se puede revocar desde la pantalla del repo; al revocarlo no se borra lo ya generado, pero no se hacen más lecturas.
- Con Ollama el flujo es el mismo, indicando que el modelo es local.
- **Registro de lecturas**: cada archivo que la IA lee queda apuntado (ruta, operación, cuándo) y el usuario puede consultarlo en la pantalla del repo.

### 5.3 Exploración (bucle de agente)

Nuevo módulo en el núcleo. La IA recibe tres herramientas de solo lectura y las usa en bucle hasta dar su respuesta final:

| Herramienta | Entrada | Devuelve |
|---|---|---|
| `list_dir` | ruta relativa | entradas con tipo y tamaño; las excluidas aparecen marcadas como excluidas, sin contenido |
| `read_file` | ruta relativa, línea inicial y final opcionales | texto, como mucho 400 líneas o 32 KB por llamada |
| `search` | texto o expresión regular, patrón de rutas opcional | hasta 50 coincidencias (ruta, línea, texto de la línea) |

Reglas:
- Toda ruta se resuelve contra la raíz del repo; se rechaza lo que salga de ella (`..`, rutas absolutas, enlaces simbólicos que apunten fuera) y lo excluido. El rechazo se devuelve a la IA como resultado de error, no rompe el bucle.
- **Topes por exploración**: 30 pasos de herramienta, 200 KB leídos y 400 000 tokens de entrada acumulados (en un bucle de herramientas la conversación entera se reenvía en cada paso, así que los tokens son el coste real). Al llegar a cualquiera de los tres, se pide a la IA que responda con lo que tenga.
- **Coste del reenvío**: no se recortan ni reescriben mensajes anteriores de la conversación. Reescribirlos invalidaría la caché de prompts (que abarata el reenvío a una décima parte) y, en los modelos actuales de Anthropic, los bloques de razonamiento ligados al historial. El tope de tokens cuenta los de entrada normales más una décima parte de los leídos de caché, que es lo que cuestan.
- **Ollama**: topes más bajos (15 pasos, 60 KB) y se fija `num_ctx` a 32 768, porque su contexto por defecto es pequeño y recorta en silencio.
- El usuario puede cancelar una exploración en curso.
- La interfaz muestra la actividad en vivo ("leyendo `src/router.rs`…").
- El trait de proveedor se amplía con llamadas a herramientas para los tres proveedores.
- **Modelo sin soporte de herramientas** (habitual en modelos locales): se detecta al intentar la primera exploración (el proveedor rechaza las herramientas, o el modelo responde sin usarlas ni dar la respuesta estructurada). La app avisa y ofrece seguir sin explorar:
  - el repo se guarda igualmente, con el permiso dado;
  - su lista de tecnologías solo contiene las palabras clave que añada el usuario;
  - los planes creados así quedan ligados al repo pero sin notas, y se generan solo con el conocimiento del modelo;
  - si más adelante el usuario cambia a un modelo con herramientas, "Volver a detectar" y "Volver a explorar" funcionan sobre ese repo.
- **Trabajo en segundo plano**: exploraciones y generación de secciones siguen aunque el usuario cambie de pantalla, y su resultado se guarda. El núcleo lleva un registro de operaciones en curso (estado, progreso, cancelar). Al volver a la pantalla se ve el progreso o el resultado. Si una operación se cancela o falla, su resultado parcial se descarta y lo que hubiera antes se conserva.

Hay dos exploraciones distintas:

1. **Detección** (al añadir el repo): objetivo "qué tecnologías y conceptos hay aquí". Respuesta estructurada: lista de `{nombre, tipo (lenguaje | framework | herramienta | concepto | interno), motivo, archivos de evidencia, confianza (alta | duda), pregunta opcional}`. El tipo `interno` es para frameworks o módulos propios del repo.
2. **Enfocada** (al pulsar "Aprender"): objetivo "cómo se usa X en este repo". Produce las **notas del repo** para esa tecnología (resumen en Markdown con referencias a archivo y líneas, y fragmentos clave citados) y el plan de secciones.

Las notas se guardan con el plan. Las secciones se generan después a partir de ellas, sin volver a explorar: así el coste de explorar se paga una vez por plan.

### 5.4 Lista de tecnologías

- Se guarda con el repo. Cada entrada muestra nombre, tipo, motivo y evidencia.
- Las de confianza `duda` aparecen aparte con su pregunta ("Veo shaders GLSL, ¿quieres aprender WebGL?") y botones Sí / No.
- El usuario puede descartar entradas y añadir palabras clave propias, que se guardan como entradas del repo de origen "usuario".
- "Volver a detectar" repite la exploración y conserva las entradas añadidas a mano y los planes ya creados. Las entradas se casan por nombre normalizado (minúsculas, sin espacios sobrantes): si una ya existía, se mantiene la decisión del usuario (confirmada o descartada) y solo se actualizan motivo y evidencia. Las que ya no se detectan y no tienen plan ni decisión del usuario se eliminan.
- Cada entrada tiene "Aprender", que crea su plan. Si ya existe un plan para esa tecnología en ese repo, lleva a él.

### 5.5 Plan y secciones

- Un plan tiene: tecnología, repo de origen (opcional), idioma del contenido en el momento de crearlo, notas del repo (si hay) y entre 5 y 12 secciones ordenadas.
- Cada sección tiene título, objetivo y conceptos que cubre. El contenido empieza vacío.
- **Al abrir una sección sin contenido** se genera en streaming, en Markdown, a partir de: el bloque de perfil, la tecnología, el plan completo (para no repetir ni adelantar), el objetivo de la sección y las notas del repo. Debe incluir analogías con los lenguajes que el usuario domina y, si hay repo, ejemplos citados de él con su ruta.
- Acciones por sección: marcar como hecha (o deshacer), regenerar contenido, subir, bajar y quitar.
- Acciones del plan:
  - **Regenerar el plan**: rehace las secciones a partir de las notas guardadas, sin volver a explorar. Pide confirmación porque borra el contenido generado.
  - **Volver a explorar** (solo planes con repo): repite la exploración enfocada y actualiza las notas. Necesita permiso vigente.
  - **Borrar el plan**.
- **Repo con el permiso revocado**: no se hacen lecturas. "Aprender" crea el plan sin exploración, avisándolo; los planes existentes siguen funcionando con sus notas guardadas. El permiso se puede volver a dar, y las exclusiones se pueden editar en cualquier momento (afectan a las lecturas futuras).
- Progreso del plan = secciones hechas / total.
- Plan sin repo (palabra clave): igual, sin exploración ni notas.

### 5.6 Uso y coste

- Cada operación de IA (detección, exploración enfocada, plan, sección) guarda los tokens de entrada y salida y el modelo.
- La interfaz muestra los tokens de la última operación y el acumulado del plan. No se convierte a dinero en este hito: los precios cambian por proveedor y modelo.

### 5.7 Datos (SQLite, migración nueva)

- `repos`: id, ruta, nombre, permiso (fecha o nulo), exclusiones (JSON), fechas.
- `technologies`: id, repo_id, nombre, tipo, motivo, evidencia (JSON), confianza, pregunta, origen (`ia` | `usuario`), estado (`propuesta` | `confirmada` | `descartada`).
- `learnings` (planes): id, tecnología (texto), technology_id (opcional; enlaza con la entrada del repo y es lo que decide si "ya existe un plan"), repo_id (opcional), idioma, notas del repo (Markdown), fechas.
- `sections`: id, learning_id, posición, título, objetivo, conceptos (JSON), contenido (Markdown, opcional), hecha (bool), fechas.
- `file_reads`: id, repo_id, ruta, operación, fecha.
- `ai_usage`: id, learning_id (opcional), repo_id (opcional), operación, modelo, tokens de entrada, tokens de salida, fecha.

IDs UUID y `updated_at`, como en el hito 1.

### 5.8 Pantallas

```
┌ Inicio ──────────────────────────────────────┐
│ Mis aprendizajes        [+ Nuevo aprendizaje]│
│  ▸ Tauri · repo mi-app            3/8  ▓▓░░░ │
│  ▸ WebSocket                      0/6  ░░░░░ │
│ Repos                                        │
│  ▸ mi-app   12 tecnologías detectadas        │
└──────────────────────────────────────────────┘

┌ Nuevo aprendizaje ───────────────────────────┐
│ ( ) Desde un repo local   [Elegir carpeta…]  │
│ ( ) Una tecnología:  [ docker            ]   │
└──────────────────────────────────────────────┘

┌ Permiso · mi-app ────────────────────────────┐
│ La IA (Anthropic, claude-opus-5-5) podrá leer│
│ los archivos de /home/…/mi-app. No modifica. │
│ Excluidos: .gitignore, .env*, *.pem, >256 KB │
│ [+ Añadir exclusión]                         │
│              [Cancelar] [Permitir y explorar]│
└──────────────────────────────────────────────┘

┌ Repo · mi-app ───────────────────────────────┐
│ Explorando… leyendo src-tauri/src/main.rs    │
│ 9/30 pasos · 84 KB leídos        [Cancelar]  │
├──────────────────────────────────────────────┤
│ Tecnologías                [Volver a detectar]│
│  Tauri      framework  "tauri.conf.json…"    │
│                         [Aprender] [Descartar]│
│  WebSocket  concepto   "usa tokio-tungstenite"│
│ Dudas                                        │
│  ¿WebGL? "Veo shaders GLSL en assets/" [Sí][No]│
│ Añadir palabra clave: [            ] [Añadir]│
│ Archivos leídos (23) · Permiso [Revocar]     │
└──────────────────────────────────────────────┘

┌ Plan · Tauri (mi-app) ───────────────────────┐
│ Secciones      │ 3. Comandos e IPC           │
│ ✓ 1 Qué es     │ [contenido en Markdown,     │
│ ✓ 2 Estructura │  con analogías y ejemplos   │
│ ▸ 3 Comandos   │  de src-tauri/src/…]        │
│   4 Estado     │                             │
│   5 Permisos   │ [Marcar hecha] [Regenerar]  │
│ 2/8 hechas     │ 3.2k tokens · plan: 41k     │
└──────────────────────────────────────────────┘
```

## 6. Decisiones del usuario

- La IA detecta las tecnologías del repo y pregunta las dudas; el usuario ajusta con palabras clave.
- Un plan por tecnología o palabra clave.
- El plan usa el código del repo como material, pidiendo permiso.
- La IA explora el repo por su cuenta con herramientas (enfoque B).

## 7. Decisiones de Claude (revisables)

- Permiso **por repo con exclusiones**, no archivo a archivo: con el enfoque B no se sabe de antemano qué leerá. Se compensa con exclusiones por defecto y registro de lecturas.
- Lista de exclusiones por defecto de 5.2.
- Topes: 30 pasos, 200 KB y 400 000 tokens de entrada por exploración (Ollama: 15 pasos y 60 KB); 400 líneas o 32 KB por lectura; 50 resultados por búsqueda.
- El historial de una exploración no se recorta: se confía en la caché de prompts y en el tope de tokens (los leídos de caché cuentan una décima parte).
- Las operaciones siguen en segundo plano al cambiar de pantalla; lo cancelado o fallido se descarta.
- "Regenerar el plan" reutiliza las notas; "Volver a explorar" es una acción aparte.
- Con el permiso revocado se pueden seguir creando planes, sin exploración.
- "Volver a detectar" respeta las decisiones previas del usuario, casando por nombre.
- Dos exploraciones (detección y enfocada) y notas del repo guardadas, para no explorar en cada sección.
- Contenido de sección generado al abrirla, no todo al crear el plan.
- Modelo sin herramientas: aviso y modo sin exploración.
- Uso mostrado en tokens, sin convertir a dinero.
- "Volver a detectar" conserva entradas manuales y planes.
- Solo carpetas locales; no hace falta que sean repos git (si no lo son, no hay `.gitignore` que aplicar).
- El idioma del plan queda fijado al crearlo.

## 8. Lo que queda al constructor

- Texto de los prompts y esquemas JSON de las respuestas estructuradas.
- Forma exacta de la ampliación del trait de proveedor para herramientas en cada API.
- Librerías para recorrer el repo respetando `.gitignore`, para buscar y para renderizar Markdown con resaltado de código.
- Cómo se transmite el progreso y el streaming del núcleo a la interfaz (eventos o canales de Tauri).
- División en tareas y orden.
