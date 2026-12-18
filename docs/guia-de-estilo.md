# Guía de estilo de LIA

LIA (**L**earn a**I** **A**ssist) es una app de escritorio para aprender una tecnología con ayuda de la IA. Esta guía fija su identidad visual para que todo lo que se añada siga la misma línea.

Tres fuentes, cada una con su papel:

| Qué | Dónde | Para qué |
|---|---|---|
| Las reglas | este documento | qué usar, cuándo y por qué |
| Los valores | `ui/src/styles.css` (bloque `:root` y su versión oscura) | la única fuente de colores, medidas y tipos |
| La muestra | la app en desarrollo, `Ajustes → Guía de estilo` (`#/estilo`) | las piezas reales pintadas, para comparar |

Si este documento y `styles.css` no coinciden, manda `styles.css` y se corrige el documento en el mismo cambio.

Las capturas de las que salió el diseño están en `docs/superpowers/specs/assets/rediseno/`.

---

## 1. Marca

**Nombre.** `LIA`, siempre en mayúsculas, en la tipografía monoespaciada y en negrita. La línea de apoyo, cuando haga falta, es "Learn · AI · Assist". El nombre técnico `language-asist-learn` sigue en el paquete, las carpetas de datos (`~/.local/share/language-asist-learn`, `~/language-asist-learn`), el llavero y las etiquetas de Docker: no se cambia, para no dejar huérfanos los datos de nadie.

**Símbolo.** Un prompt `>` en azul de acento y un cursor `_` en verde: escribir código (el prompt) y avanzar (el verde de "hecho").

- Icono de la app: `docs/marca/icono.svg`, el símbolo sobre un cuadrado oscuro de esquinas redondeadas. Los PNG/ICO/ICNS de `src-tauri/icons/` se generan desde él con `pnpm -C ui tauri icon ../docs/marca/icono.svg` (y se borran después las carpetas `android/` e `ios/` que crea).
- En la interfaz: el componente `BrandMark` (sin fondo, con los colores del tema), a la izquierda del nombre en la cabecera.
- No se deforma, no se rota, no se cambian sus dos colores ni se pone sobre fondos de color: solo sobre el fondo de la app o sobre su cuadrado oscuro.

---

## 2. Principios

1. **Oscuro y tranquilo.** El tema oscuro es el de referencia; el claro es su equivalente (la app sigue al sistema). Poco color: el color significa algo.
2. **Superficies, no líneas.** Las zonas se separan por el contraste de fondo (página → tarjeta → hundido), no por bordes. Las líneas solo para estructura que lo pide: tablas, guías del árbol de archivos, divisores del editor.
3. **Mono para la estructura, sans para leer; pesos contenidos.** Títulos a 600, botones y píldoras a 500: la jerarquía la dan el tamaño y el color, no la negrita. Títulos, botones, píldoras, antetítulos y código en Roboto Mono; el texto corrido en Noto Sans.
4. **Una acción principal por zona.** Un solo botón azul por tarjeta o panel; el resto, secundario o tenue.
5. **Nada se mueve sin motivo.** La ventana no se desplaza; solo transiciones cortas de color, opacidad o giro.

---

## 3. Color

Los componentes nunca llevan un color escrito a mano: siempre `var(--…)`. La única excepción son los **colores de datos** (el color de cada lenguaje de programación), que llegan al CSS por una variable en línea (`--language-bg`, `--file-color`) desde `ui/src/components/codeLanguage.ts`.

### Superficies

| Variable | Oscuro | Claro | Uso |
|---|---|---|---|
| `--color-bg` | `#1b1b1b` | `#f4f4f2` | fondo de la página |
| `--color-surface` | `#2f2f2f` | `#ffffff` | tarjetas y paneles |
| `--color-sunken` | `#1b1b1b` | `#ececea` | campos, pista de las barras, botones secundarios dentro de tarjeta |
| `--color-code-bg` | `#121212` | `#e8e8e5` | bloques de código, salida de terminal, editor |
| `--color-border` | `#3d3d3d` | `#dcdcd8` | solo divisores estructurales |

En oscuro, `--color-sunken` es igual que `--color-bg`: **lo hundido va siempre dentro de una tarjeta**. Si un bloque hundido lleva botones dentro, ponle `--button-bg: var(--color-surface)` para que no desaparezcan.

### Texto y acento

| Variable | Oscuro | Claro | Uso |
|---|---|---|---|
| `--color-text` | `#ffffff` | `#1b1b1b` | texto principal |
| `--color-text-muted` | `#b0b0b0` | `#5b5b5b` | secundario, ayuda, texto de lectura de la lección |
| `--color-accent` | `#6aa0f5` | `#2f6fdb` | botón principal, barra de progreso, elemento actual |
| `--color-accent-text` | `#10131a` | `#ffffff` | texto sobre el acento |
| `--color-link` | `#6aa0f5` | `#2459b3` | el acento como texto (enlaces, antetítulos, selección) |

### Estado

El color de estado siempre significa lo mismo:

| Color | Relleno (`--color-*`) | Significa |
|---|---|---|
| Verde | `--color-green` | hecho, superado, fácil, listo, con permiso |
| Amarillo | `--color-yellow` | dificultad media, en preparación, aviso |
| Rojo | `--color-red` | difícil, fallo, acción destructiva |
| Azul (acento) | `--color-accent` | actual, recomendado, acción principal |
| Gris (hundido) | `--color-sunken` | neutro, pendiente, sin datos |

Sobre un relleno de estado el texto va en `--color-on-status`. Como texto sobre superficie se usan `--color-success`, `--color-warning` y `--color-error`. Nunca se transmite algo **solo** con el color: va también en el texto o en el nombre accesible.

### Sintaxis

`--color-syntax-keyword`, `-string`, `-number`, `-title`, `-type`, `-comment` y `-tag`, para el resaltado de los bloques de código y para el tema de Monaco (que los lee en `ui/src/components/monaco.ts`; Monaco solo acepta `#rrggbb`).

---

## 4. Tipografía

Dos familias, empaquetadas dentro de la app (nunca de internet), solo el subconjunto latino:

- **Roboto Mono** (`--font-mono`, `--font-display`): nombre de la app, títulos, botones, píldoras, antetítulos, código, editor.
- **Noto Sans** (`--font-sans`): texto corrido, ayudas, nombres del árbol de archivos, botón tenue.

| Nivel | Tamaño | Familia | Ejemplo |
|---|---|---|---|
| Título de página (`h1`) | 2rem | mono 600 | "Inicio" |
| Título de bloque (`h2`) | 1.375rem | mono | "Mis aprendizajes" |
| Título de tarjeta (`h3`) | 1.25rem | mono | nombre de un plan |
| Entrada (`.lead`) | 1.125rem (`--font-size-lead`) | sans, secundario | subtítulo de Inicio |
| Lectura | 1.0625rem (`--font-size-reading`) | sans, secundario | contenido de la lección |
| Normal | 1rem | sans | — |
| Meta | 0.875rem | sans | "2 de 9 secciones · 22%" |
| Antetítulo (`.eyebrow`) | 0.875rem | mono 500, secundario | "Sección 3 de 9 · 10 min" |
| Pequeño | 0.8125rem | sans o mono | árbol de archivos, píldoras |
| Rótulo | 0.8125rem | sans 500, tenue, en minúsculas como el resto | "Archivos" |

---

## 5. Espacio y forma

- **Espaciado:** solo la escala `--space-1` … `--space-16` (0.25rem a 4rem). Entre bloques de una página, `--space-6`/`--space-8`; dentro de una tarjeta, `--space-3`/`--space-4`.
- **Radios:** `--radius` (10px) para controles; `--radius-card` (12px) para tarjetas y paneles; 6px para cajitas pequeñas (etiqueta de lenguaje, código en línea); `--radius-pill` para píldoras y barras.
- **Alturas:** `--control-height` (2.5rem) campos y botones normales; `--button-height-lg` (3rem) botones de acción de página; 1.5rem botones de icono en paneles densos.
- **Cabecera:** fina (3.5rem) con una línea debajo; a la izquierda las migas (`Breadcrumbs`: "LIA › React › Componentes › Práctica"), a la derecha Repaso y Ajustes. Cada página pone sus tramos con `useBreadcrumbs`; no hay enlaces "← Volver a…" sueltos.
- **Página:** el contenido ocupa todo el ancho de la ventana, dentro de un único margen lateral `--page-margin` (de 1.5rem a 3rem según el ancho) que comparten la cabecera y todo lo demás. Dos marcos:
  - **Trabajo** (plan, práctica, ejercicio; `.app-main--work`): paneles con desplazamiento propio; barra lateral de `--sidebar-width` (18rem) pegada al margen (índice del plan en la lección, "Tu progreso" en la práctica, árbol de archivos en el ejercicio) y el contenido en el resto.
  - **Documento** (Inicio, repaso, conceptos, ajustes, repo; `.app-main`): una columna a todo el ancho.
  - Las rejillas de tarjetas (`auto-fill`) ganan columnas con el ancho.
  - El texto corrido del Markdown (párrafos, listas, títulos) se queda en `--prose-width` (90ch) para leerse bien; código y tablas van a todo el ancho.
  - Ajustes reparte sus secciones en columnas de al menos 36rem (`.settings-page__panels`), sin huecos y en el mismo orden de lectura.
- **Sombras:** solo para lo que flota (menús, avisos flotantes, botón de subir): `--shadow-float`. Las tarjetas no llevan sombra.

---

## 6. Componentes

Antes de crear algo, busca si ya existe. Todos están en `ui/src/components/` o son clases de `styles.css`.

| Pieza | Cómo | Cuándo |
|---|---|---|
| Tarjeta | `.card` (`.card--compact`), o `.panel` en formularios | agrupar un bloque; sin borde ni sombra |
| Rejilla de tarjetas | `.card-grid` | listas de cosas comparables (planes, ejercicios) |
| Botón principal | `button.button--primary` | la acción principal de la zona, una sola |
| Botón secundario | `button` sin clase | el resto de acciones |
| Botón tenue | `.button--quiet` | acciones menores o caras de repetir |
| Botón de peligro | `.button--danger`, siempre con `ConfirmButton` | borrar o perder algo |
| Botón grande | `.button--large` | acciones de página (Continuar, Ir a la práctica) |
| Botón de icono | `button` con `aria-label` **y** `title`, SVG `aria-hidden` | barras de herramientas densas (explorador) |
| Menú de fila | `RowMenu` | acciones de un elemento de lista; se ve al pasar o con foco |
| Panel flotante con campos | `.struggle-panel` con `@floating-ui/react` (`useRole` `dialog`, `FloatingFocusManager`), abierto por un botón tenue (`StruggleButton`) | apuntar algo breve sin salir de la página ("Me cuesta"): título `h3`, píldoras seleccionables, un campo y una sola acción principal |
| Píldora | `.chip` + `--easy/--medium/--hard/--ready/--passed/--granted/--preparing/--failed/--recommended/--neutral` | estado o categoría corta; las de estado van con fondo neutro y un punto de su color (verde, amarillo, rojo o azul), nunca rellenas |
| Interruptor | `button.switch` con `role="switch"` y `aria-checked`, pista `.switch__track` y el texto al lado | activar o desactivar una opción que se guarda al momento ("Ejercicios de código") |
| Barra de progreso | `ProgressBar` | "N de M" hechas |
| Píldoras seleccionables | `.filter-chips` con `<button aria-pressed>`, en un `role="group"` con nombre propio | filtrar o elegir varias opciones cortas |
| Calificación | `ReviewGradeButtons` (`.review-grade__button`) | Otra vez / Bien / Fácil, cada uno con cuándo vuelve; "Bien" es el principal |
| Tarjeta de repaso | `ReviewCard` (`.review-card`) | un concepto del repaso: antetítulo con el plan, pregunta, respuesta hundida al descubrirla y calificación |
| Tarjeta de pregunta | `QuizRoundPlayer` (`.quiz-card`, `.quiz-option`) | una pregunta de decisión de la práctica, con su resultado (`QuizResultView`) |
| Migas | `Breadcrumbs` + `useBreadcrumbs` (`.breadcrumbs`, `nav` "Dónde estás") | dónde estás, en la cabecera; el último tramo con `aria-current="page"` |
| Contador en la cabecera | `.chip.chip--recommended.app-header__count` (este sí relleno de azul) con `aria-hidden`, la cifra también en el `aria-label` del enlace | pendientes junto a un enlace de la cabecera ("Repaso 3") |
| Antetítulo | `.eyebrow` | contexto encima de un título |
| Aviso | `.warning-message` (`role="note"`): superficie neutra con banda amarilla a la izquierda, sin tinte de fondo | algo a saber antes de seguir |
| Índice del plan | `SectionList`: número en mono `01`, título en 13 px y dos líneas como mucho (el entero en el tooltip), código del título con `InlineCode`, check verde de Lucide en las hechas; la elegida, un paso de fondo (`--color-sunken`) con una barra de acento de 3 px a la izquierda, nunca rellena ni en otro peso (cambiaría el salto de línea) | barra lateral de la lección y la práctica |
| Error | `ErrorMessage` | un fallo, con título y detalle |
| Confirmación | `ConfirmButton` | nunca `window.confirm` |
| Notificación | `toast` de sonner | resultado de una acción que no deja rastro en pantalla |
| Ocupado | `.spinner` en el sitio del icono, el mismo texto y `aria-busy`; el "Preparando…" va en `.visually-hidden` | trabajo en curso: el botón no cambia de ancho |
| Texto que alterna | `StableLabel` (todos los textos en una celda; mide como el más largo) | botones cuyo texto cambia con el estado ("Marcar como hecha" / "pendiente", "Mostrar" / "Ocultar") |
| Contenido de la IA | `Markdown` / `StreamingMarkdown` | todo texto generado; nunca HTML crudo |
| Bloque de código | lo pinta `Markdown` (`CodeBlock`) | etiqueta de lenguaje con su color y botón de copiar |
| Editor | `CodeEditor` (Monaco, carga perezosa) | editar archivos; nunca en la carga inicial |

### Panel flotante con campos

Para pedir uno o dos datos sin cambiar de página (hoy, "Me cuesta" en la lección):

- Lo abre un botón tenue con `aria-haspopup="dialog"` y `aria-expanded`; el panel es un diálogo con `aria-labelledby` a su título.
- Superficie con `--shadow-float` y `--radius-card`, como `RowMenu`; ancho `min(26rem, 100vw - 2rem)` y se recoloca para no salirse.
- El foco entra al abrir y vuelve al botón al cerrar; Escape o un clic fuera cierran sin hacer nada.
- Las píldoras sobre el panel llevan fondo hundido; si van en un grupo, el grupo tiene nombre propio (no el del diálogo).
- Una sola acción principal, deshabilitada mientras no haya nada que enviar; el error va dentro del panel y no lo cierra; el éxito cierra y se confirma con un aviso de sonner.
- El contenido se monta al abrir: cada vez empieza en blanco.

### Tarjeta de pregunta

`QuizRoundPlayer` pinta una `.card` con antetítulo "Pregunta 2 de 5", `ProgressBar`, el enunciado (`Markdown`, un paso más grande que las opciones) y las opciones en un `<ol>` de `<button>` (`InlineCode` para el código entre comillas invertidas, con fondo `--color-surface`). Cada botón es una cajita hundida que al pasar el ratón se tiñe de azul (`--option-hover-mix`); su porqué va debajo, fuera del fondo, con el hueco reservado desde el principio para que nada salte al responder. Cuatro estados:

- **Sin responder:** cajita hundida; el porqué, invisible.
- **Mejor:** banda `--color-green` a la izquierda, icono ✓ y texto accesible "Mejor opción".
- **Elegida errónea:** banda `--color-red`, icono ✗ y texto accesible "Tu respuesta".
- **Atenuada:** el resto, con el texto en `--color-text-muted` (no opacidad, por contraste).

Al elegir se bloquean todas, aparece el porqué bajo cada una y el foco pasa a "Siguiente" / "Ver resultado". Cada opción lleva su letra (A, B, C…) en un círculo; al responder, el de la mejor pasa a ✓ en verde y el de la elegida errónea a ✗ en rojo. El color nunca va solo: el signo y un texto oculto ("Mejor opción", "Tu respuesta") lo repiten. El texto largo salta de línea dentro de la opción. El resultado (`QuizResultView`) lleva "N de M" grande, las falladas con su concepto como `.chip` y, si las hay, el enlace a Repasar.

---

## 7. Iconos

- Un solo juego: **Lucide** (`lucide-react`). Nada de caracteres sueltos como icono (`⋯`, `×`, `▸`, `✓`).
- 16 px y trazo 1,5 (18 px en el botón flotante de subir; trazo 2 solo en marcas de estado pequeñas como el check del índice).
- **En botones**, con `ICON` de `ui/src/components/icon.ts`:
  - Icono y texto en las acciones de verbo claro que se repiten: Ejecutar (`Play`), Comprobar (`FlaskConical`), Pedir revisión (`MessageSquareText`), Marcar como hecha (`Check` / `Undo2`), añadir (`Plus`), regenerar (`RefreshCw`), borrar (`Trash2`), elegir carpeta (`FolderOpen`). En las de avanzar (Siguiente, Continuar, Practicar) la flecha (`ArrowRight`) va detrás del texto.
  - Solo icono, con `aria-label` y `title`, cuando es una convención universal: el engranaje de Ajustes en la cabecera y quitar una fila (`X`, clase `.button--icon`).
  - Sin icono: guardar, confirmar, los menús y los textos largos.
- Un cambio de estado no mueve nada: ni peso de letra, ni borde, ni texto de otro largo en el mismo botón. Un botón que puede quedar ocupado lleva icono, para que el spinner (16 px) ocupe su sitio.
- Los desplegables (`<summary>`) llevan el chevron de Lucide como máscara CSS, que gira al abrir.
- Siempre `aria-hidden="true"`: el nombre lo lleva el botón (`aria-label`) o el texto de al lado.
- Llevan el color del texto que los rodea; solo llevan color propio cuando es un dato (el color del lenguaje de un archivo).

---

## 8. Maquetación

- La ventana nunca se desplaza: se desplazan las zonas marcadas con `data-scroll-root`. Nada de `position: sticky`.
- Por debajo de 800px de ancho, las columnas pasan una debajo de otra y nada exige scroll horizontal.
- Los títulos largos se parten (`overflow-wrap: anywhere`) o se cortan con elipsis; nunca empujan botones fuera de su tarjeta.
- Las medidas de maquetación nuevas van como variable en `:root`.

---

## 9. Interacción

- **Pasar el ratón:** los botones con fondo se tiñen del color del texto (`--button-hover-mix`); lo que no tiene fondo recibe `--color-hover`. Un botón transparente no debe heredar el tinte general: anúlalo con un selector más específico.
- **Foco:** siempre visible, con el anillo `--color-focus`.
- **Deshabilitado:** atenuado y sin tinte. Mientras se genera algo de pago, el botón que lo lanzaría queda deshabilitado con "Generando…".
- **Confirmación de una acción breve** (copiar): el icono cambia y se tiñe de verde 2 segundos, y se anuncia con `role="status"`.
- **Transiciones:** 0.1–0.15s, solo de color, opacidad o giro.

---

## 10. Textos

- Todo texto de la interfaz pasa por i18n, en `ui/src/i18n/es.json` y `en.json` (también los avisos de sonner). La única excepción es la muestra de desarrollo.
- Se habla de tú, en frases cortas, sin signos de exclamación.
- Los botones empiezan por verbo ("Pedir más ejercicios", "Ir a la práctica").
- Lo que está en curso termina en "…" ("Preparando…").
- Los errores dicen qué pasó y qué hacer, sin culpar.

---

## 11. Accesibilidad

- Contraste AA del texto en los dos temas (4.5:1; 3:1 para texto grande). Compruébalo al añadir un color.
- Cada control con nombre accesible; los iconos y decoraciones, ocultos (`aria-hidden`).
- Los cambios que no se ven en el foco se anuncian (`role="status"` o `alert`).
- Se conservan los roles y `aria-*` existentes al reestilar.

---

## 12. Antes de dar por terminado un cambio de interfaz

- [ ] Usa piezas y variables existentes; lo nuevo, como variable o clase compartida.
- [ ] Sin colores ni medidas a mano en componentes.
- [ ] Se ve bien en oscuro y en claro, y a 700px de ancho.
- [ ] Una sola acción principal por zona.
- [ ] Nombres accesibles, foco visible, contraste AA.
- [ ] Textos en es y en.
- [ ] Si es una pieza nueva reutilizable, añadida a esta guía y a la muestra (`ui/src/pages/StyleGuide.tsx`).
- [ ] `pnpm -C ui test`, `pnpm -C ui lint` y `pnpm -C ui build` en verde.
