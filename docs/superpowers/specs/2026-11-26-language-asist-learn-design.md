# language-asist-learn — Diseño

Fecha: 2026-11-26
Estado: aprobado

## 1. Intención

Herramienta abierta a cualquier programador para **aprender un lenguaje, una tecnología o el framework interno de un proyecto** de forma personalizada y asistida por IA. La personalización se basa en lo que el usuario ya sabe: la IA explica lo nuevo mediante similitudes con lenguajes y patrones que el usuario domina ("esto es como los `traits` de Rust, pero...").

El usuario trae su propia API de IA (BYOK). La primera versión es una **app de escritorio para Linux**; web, Windows y macOS vendrán después y la arquitectura debe dejarlo fácil.

## 2. Objetivos, no-objetivos y anti-objetivos

**Objetivos (v1)**
- Elegir una fuente de aprendizaje: un **repo local** (p. ej. un framework interno) o una **tecnología por nombre** (p. ej. "Go", "Docker").
- Construir un **perfil de aprendiz** del usuario y usarlo en cada interacción con la IA.
- Generar un **plan de estudio por secciones** a partir de la fuente y del perfil.
- Cada sección: explicación, ejemplos y **ejercicios** resueltos en un editor con explorador de archivos.
- **Conceptos difíciles**: lista que se alimenta manual y automáticamente, con repaso mixto (tarjetas + mini-ejercicios).
- Ejecución de ejercicios aislada en **Docker**.

**No-objetivos (v1)**
- Versión web, login con Google, sincronización entre dispositivos (llegan con la web).
- Windows y macOS (no se bloquean, pero no se prueban ni empaquetan).
- Contribuir al repo estudiado: los ejercicios nunca modifican ese repo.
- Leer automáticamente la memoria de ChatGPT/Claude (no hay API); solo importación pegando texto.

**Anti-objetivos (sería un fracaso aunque funcione)**
- Contenido genérico que ignore el perfil del usuario: si las explicaciones son las mismas para todos, el producto no tiene sentido.
- Ejecutar código generado o del usuario fuera del aislamiento, o tocar el repo estudiado.
- Guardar la API key en texto plano.
- Enviar a la IA código de los repos del usuario sin que lo haya permitido explícitamente.

## 3. Restricciones

- Núcleo en **Rust**, empaquetado con **Tauri 2**.
- Interfaz en **React** (TypeScript) con **Monaco** como editor (decisión del usuario).
- Linux primero (WebKitGTK como webview).
- Datos locales; sin backend propio en v1.
- Docker es requisito para ejecutar ejercicios; si no está instalado, el resto de la app funciona y se avisa claramente.

## 4. Enfoques considerados

| Enfoque | A favor | En contra |
|---|---|---|
| **A. Tauri 2 (Rust + React)** — *elegido* | Rust; binario ligero; la UI se reutiliza en la futura web; la lógica pesada en Rust podrá ser el servidor de la web | Dos lenguajes; peculiaridades de WebKitGTK |
| B. Electron + TypeScript | Un solo lenguaje; ecosistema enorme; Monaco perfecto | Pesado; renuncia a Rust |
| C. Rust nativo (egui/Iced/GPUI) | Todo Rust, muy rápido | Sin editor de código maduro; nada reutilizable en web; mucho más trabajo |

Se eligió **A** porque cumple las dos condiciones del usuario: Rust y escritorio ahora con web más adelante sin rehacer la UI.

## 5. Diseño

### 5.1 Arquitectura

```
┌──────────────── App Tauri ────────────────┐
│ UI React + Monaco (webview)               │
│   ↕ comandos/eventos Tauri (IPC tipado)   │
│ Núcleo Rust (crate `core` independiente)  │
│   ├─ profile   perfil de aprendiz         │
│   ├─ sources   repos locales / tecnología │
│   ├─ ai        proveedores LLM + prompts  │
│   ├─ plan      plan, secciones, ejercicios│
│   ├─ runner    Docker (ejecución/tests)   │
│   ├─ review    conceptos difíciles + SRS  │
│   └─ store     SQLite + ficheros          │
└───────────────────────────────────────────┘
```

La lógica vive en un crate `core` **sin dependencia de Tauri**, de modo que el futuro servidor web pueda reutilizarlo. La capa Tauri solo expone comandos. Igualmente, la UI habla con el núcleo a través de una interfaz de cliente propia (no llamadas `invoke` dispersas) para poder cambiarla por HTTP en la web.

### 5.2 Perfil de aprendiz

Se compone de cuatro fuentes y es **visible y editable** por el usuario:

1. **Onboarding**: al primer arranque, breve cuestionario/texto libre (lenguajes que domina, años, tipo de proyectos, cómo prefiere aprender).
2. **Escaneo de repos propios** (opt-in): el usuario elige carpetas; la app detecta repos git donde hay commits con su `user.email`/`user.name` de `git config` (permitiendo añadir alias de email). Extrae estadísticas de lenguajes y una muestra de ficheros escritos por él; la IA resume patrones ("TypeScript + React con hooks, Python async"). Solo se envía a la IA lo que el usuario confirma.
3. **Importar memoria de otra IA**: pegar texto exportado; la IA extrae lo relevante para programar.
4. **Memoria propia**: se actualiza con el uso (ejercicios fallados, conceptos difíciles, analogías que funcionaron/no funcionaron, valoradas por el usuario).

El perfil se resume en un bloque compacto que se incluye en cada prompt.

### 5.3 Fuentes de aprendizaje

- **Repo local**: el usuario elige la carpeta. La app indexa estructura, README/docs, manifiestos (Cargo.toml, package.json...), API pública y ejemplos/tests. Se envía a la IA un resumen y fragmentos seleccionados, no el repo entero. El repo **solo se lee**.
- **Tecnología por nombre**: el usuario escribe "Go", "Docker", "Elixir/Phoenix"... y el plan se basa en conocimiento de la IA.

### 5.4 Plan de estudio

- La IA genera un plan de secciones ordenadas (objetivo, conceptos, prerrequisitos) adaptado al perfil. El usuario puede reordenar, quitar o pedir regenerar secciones.
- Cada sección se genera bajo demanda (para ahorrar llamadas): explicación con analogías, ejemplos ejecutables y 2-4 ejercicios.
- Progreso por sección y por ejercicio.

### 5.5 Ejercicios y espacio de trabajo

- Cada ejercicio crea un **proyecto de práctica** en el directorio de datos de la app (no en el repo estudiado). Si la fuente es un repo, el proyecto lo usa como dependencia (ruta local montada en solo lectura) cuando sea posible.
- UI: explorador de archivos + Monaco con pestañas + panel de salida/tests + panel de chat con la IA contextual al ejercicio (pistas graduadas, no la solución de entrada).
- **Comprobación**: la IA genera el enunciado, ficheros iniciales y **tests ocultos**. Al pulsar "Comprobar", se ejecutan en Docker. Después la IA revisa la solución (corrección + idiomaticidad + comparación con cómo lo haría el usuario en su lenguaje fuerte).

### 5.6 Runner (Docker)

- Una imagen por lenguaje/stack (catálogo de imágenes oficiales; para repos, la IA propone imagen y comandos de build/test que el usuario puede ver y editar).
- Contenedores efímeros, sin red por defecto, límites de CPU/memoria/tiempo, proyecto montado y repo fuente en solo lectura.
- Comunicación desde Rust vía API de Docker (crate `bollard`). Compatible con Podman vía socket.

### 5.7 Conceptos difíciles y repaso

- **Entradas**: botón "me cuesta" en cualquier explicación/ejercicio, o detección automática de la IA (fallos repetidos sobre el mismo concepto, peticiones de pista). Las automáticas se muestran y el usuario puede descartarlas.
- Cada concepto se clasifica como **teórico** (→ tarjeta pregunta/respuesta) o **práctico** (→ mini-ejercicio regenerado por la IA en cada repaso, ejecutado en Docker).
- **Programación del repaso** con algoritmo de repetición espaciada (FSRS o SM-2). Vista "Repaso de hoy".

### 5.8 IA

- Proveedores en v1: **Anthropic, OpenAI y Ollama** (local), tras un trait común (chat con streaming + salida estructurada JSON).
- API keys en el **llavero del sistema** (crate `keyring` → Secret Service en Linux).
- Prompts versionados en ficheros del repo; respuestas estructuradas validadas con esquema.
- Indicador de uso/coste estimado por sesión.

### 5.9 Almacenamiento

- **SQLite** local (perfil, fuentes, planes, secciones, ejercicios, intentos, conceptos, repasos, ajustes) con migraciones.
- Ficheros de ejercicios en el directorio de datos XDG (`~/.local/share/<app>/`).
- El esquema se diseña pensando en sincronizar más adelante (IDs UUID, marcas de tiempo `updated_at`).

### 5.10 Pantallas principales

```
┌ Inicio ─────────────────────────────┐
│ Mis aprendizajes   [+ Nuevo]        │
│  ▸ Framework X (repo)   62% ▓▓▓░░   │
│  ▸ Go                   20% ▓░░░░   │
│ Repaso de hoy: 5 conceptos [Empezar]│
└─────────────────────────────────────┘
┌ Aprendizaje ────────────────────────────────────┐
│ Plan        │ Sección 3: Middlewares            │
│ ✓ 1 Intro   │ explicación + analogías + ejemplos│
│ ✓ 2 Router  │ [Me cuesta]                       │
│ ▸ 3 Middlew.│ Ejercicios: 3.1 ✓  3.2 ▸  3.3     │
└─────────────────────────────────────────────────┘
┌ Ejercicio ──────────────────────────────────────┐
│ Archivos │ Monaco (pestañas)        │ Chat IA   │
│ src/     │                          │ pistas    │
│  main.go │                          │           │
│          ├──────────────────────────┤           │
│          │ Salida / tests [Comprobar]│          │
└─────────────────────────────────────────────────┘
```

Más: Perfil (ver/editar), Conceptos difíciles (lista + repaso), Ajustes (proveedor IA, modelo, keys, Docker).

## 5.11 Hitos (orden aprobado por el usuario)

1. **Base**: app Tauri, ajustes, API key en llavero, 3 proveedores IA, SQLite, onboarding con perfil manual.
2. **Aprender**: fuente (repo local / tecnología), plan por secciones, explicaciones con analogías. Primer hito usable.
3. **Practicar**: Monaco + explorador, ejercicios con tests ocultos en Docker, revisión IA.
4. **Repasar**: conceptos difíciles (manual + automático), tarjetas, mini-ejercicios, repetición espaciada.
5. ~~**Personalización avanzada**: escaneo de repos propios vía usuario git, importación de memoria de otra IA.~~ Descartado por el usuario (2026-12-16): no aporta a la app.

## 6. Decisiones tomadas por el usuario

- Producto abierto, BYOK.
- Escritorio primero (Linux); web después.
- Personalización basada en perfil + repos propios vía usuario git + memoria importada + memoria propia.
- Ejercicios aparte del repo estudiado; el objetivo es aprender a *usar* el framework.
- Repaso mixto (tarjetas + mini-ejercicios); conceptos entran manual o automáticamente.
- Tauri 2, React (con Vite, como SPA), Monaco.
- Se valoró Astro y se descartó para la app: es multipágina y orientado a contenido, así que al navegar se perdería el estado de Monaco y del chat. Se usará **Astro para la web pública** (landing y documentación) cuando llegue la versión web.

## 7. Decisiones de Claude (revisables)

- Sin login en v1; datos en SQLite local.
- Keys en el llavero del sistema.
- Proveedores Anthropic, OpenAI, Ollama.
- Docker con `bollard`, contenedores sin red, solo lectura sobre el repo fuente.
- Tests ocultos generados por IA + revisión de idiomaticidad.
- Repetición espaciada con FSRS/SM-2.
- Interpretación de "seleccionar una herramienta (docker o algo así)" como fuente "tecnología por nombre".
- **Dependencias en Docker**: dos fases. *Instalar* (con red, una vez por proyecto de práctica, caché en un volumen de la app) y *ejecutar/tests* (sin red). El repo fuente se referencia como dependencia por ruta (`path` en Cargo, `file:` en npm, `replace` en Go...). No se montan credenciales del host en v1. Si el build falla, se muestra el error y la IA propone una configuración (imagen/comandos) que el usuario acepta o edita. Si no hay forma, los ejercicios de esa fuente pasan a modo "sin ejecución" (solo revisión por IA) y se avisa.
- **Consentimiento de envío a la IA**: una aprobación por repo (fuente estudiada o repo propio escaneado), con vista previa de las categorías y ficheros que se enviarán la primera vez. Se guarda en BD y se puede revocar. Ollama sigue el mismo flujo, marcado como "local".
- **Ollama es best-effort**: los prompts están pensados para Anthropic/OpenAI. Con modelos locales se reintenta y repara el JSON, pero no se garantiza la misma calidad.
- **Idioma**: la interfaz se puede traducir desde el principio (i18n en React, con español e inglés). El contenido generado sigue un ajuste de idioma, que por defecto es el de la interfaz.
- **Ejercicios resolubles**: antes de mostrar un ejercicio, la IA genera una solución de referencia y se valida en Docker contra los tests ocultos. Si falla, se regenera (máximo 2 intentos). Además, hay un botón "Ejercicio roto" que lo regenera.
- **Preparación para web**: además del crate `core` independiente de Tauri, `runner` y `sources` se definen como traits. Así la web podrá usar otra implementación (servidor de ejecución, subida de repos) sin tocar el resto.

## 8. Lo que queda al constructor

- Gestor de estado y estilos en React, librería de componentes.
- Esquema SQLite concreto y crate (sqlx/rusqlite).
- Formato exacto de prompts y esquemas JSON.
- Estrategia de selección de fragmentos de repos grandes.
- Empaquetado Linux (AppImage/deb/Flatpak).
