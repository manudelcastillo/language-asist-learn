# Rediseño visual de la app

Fecha: 2026-11-30. Estado: pendiente de aprobación.

## Intención

La app funciona pero se ve como un formulario: listas planas, bordes finos, tipografía del sistema. El usuario ha dibujado tres pantallas (Inicio, Lección, Práctica) en tema oscuro y quiere que la app se vea así, también en estructura, y que el resto de pantallas siga el mismo estilo a criterio del constructor.

Las tres capturas de referencia son la fuente de verdad del aspecto:

- `assets/rediseno/1-inicio.jpg`
- `assets/rediseno/2-leccion.jpg`
- `assets/rediseno/3-practica.jpg`

Los datos que muestran (nombres, textos, "10 min", "Recomendado") son de ejemplo: lo que sigue dice qué se muestra de verdad.

## Objetivos

- Un único lenguaje visual en toda la app, definido por variables en `ui/src/styles.css`.
- Inicio, Lección y Práctica con la estructura de las capturas.
- El resto (onboarding, nuevo aprendizaje, repo, ajustes, ejercicio con editor, diálogos, menús, avisos) con el mismo estilo.
- Tema oscuro como en las capturas y tema claro equivalente; se sigue el del sistema, como hoy.

## Fuera de alcance

- Cambios en el core de Rust, en la base de datos o en los comandos de Tauri. Es trabajo solo de `ui/`.
- Selector manual de tema, iconos nuevos, animaciones más allá de transiciones de color.
- Funciones nuevas: "regenerar ejercicios" como acción distinta de la actual, tiempo estimado guardado, nombre del usuario.

## Lo que no puede pasar

- Que cambie el comportamiento: las reglas actuales siguen (la ventana no se desplaza, zonas `data-scroll-root`, sin `position: sticky`, `ConfirmButton`, menús flotantes `RowMenu`, nunca lanzar dos veces trabajo de IA de pago, bloqueo durante generación).
- Que la app cargue algo de internet: las fuentes van empaquetadas.
- Que Monaco entre en la carga inicial (`ui/scripts/check-bundle.mjs` sigue pasando).
- Perder accesibilidad: roles, `aria-*` y nombres accesibles actuales se conservan; contraste AA de texto en ambos temas; foco visible.

## Enfoques considerados

1. **Variables nuevas + reestructurar tres pantallas, con la hoja de estilos propia (elegido).** Se cambian las variables de color, tipo, radio y tamaño; se reescriben los bloques de CSS que hagan falta; se reordenan Inicio, Lección y Práctica. Reutiliza los 578 tests y no añade dependencias salvo las fuentes.
2. **Pasar a Tailwind o a una librería de componentes.** Reescribe 2100 líneas de CSS y casi todos los componentes para llegar al mismo aspecto; mucho riesgo y nada que el usuario vea.
3. **Solo la piel, sin tocar la estructura.** Descartado: el usuario quiere las pantallas como en las capturas.

Decisión del constructor (el usuario delegó el cómo).

## Sistema visual

Valores medidos sobre las capturas; el constructor puede afinarlos ±un paso si el contraste lo pide.

**Color, tema oscuro**

| Uso | Valor |
|---|---|
| Fondo de la app | `#1b1b1b` |
| Tarjeta / superficie | `#2f2f2f` |
| Superficie hundida (botón secundario dentro de tarjeta, pista de la barra de progreso, campos) | `#1b1b1b` |
| Texto | `#ffffff` |
| Texto secundario | `#b0b0b0` |
| Acento (botón principal, barra de progreso, sección actual, enlaces) | `#6aa0f5`, texto encima `#10131a` |
| Verde (hecha, fácil, con permiso, superado) | `#2fc95f`, texto encima oscuro |
| Amarillo (media, en preparación, avisos) | `#ffdd55`, texto encima oscuro |
| Rojo (difícil, fallo, peligro) | `#ff6565`, texto encima oscuro |
| Fondo de código | `#03003a` (azul muy oscuro, como la captura 2) |

**Tema claro:** misma estructura con fondo `#f4f4f2`, tarjetas `#ffffff`, hundido `#ececea`, texto `#1b1b1b`, secundario `#5b5b5b`, acento `#2f6fdb` con texto blanco, y verde/amarillo/rojo oscurecidos lo justo para AA. El bloque de código en claro usa un fondo claro, no el azul oscuro.

**Tarjetas:** sin borde, radio 12 px, relleno de 32 px (24 px en paneles estrechos). La separación la da el contraste de fondo, no las líneas. Los bordes finos que hoy separan cosas desaparecen salvo donde hagan falta para entender la estructura (tablas, árbol de archivos, divisores del editor).

**Tipografía:** títulos (`h1`–`h3`), botones, píldoras, nombre de la app y antetítulos en monoespaciada **Roboto Mono**; texto corrido en **Noto Sans**. Se empaquetan con `@fontsource-variable/roboto-mono` y `@fontsource-variable/noto-sans` (solo subconjunto latino), importadas desde el arranque de la UI. Monaco y los bloques de código usan Roboto Mono. Tamaños: h1 de página 2 rem, título de tarjeta 1.25 rem, texto 1 rem, meta 0.875 rem.

**Botones:** altos (48 px los de acción de página; 40 px se mantiene como alto de campo y de botones en línea con campos), radio 10 px, texto en mono y negrita.
- Principal: fondo acento.
- Secundario: fondo de superficie (o hundido si está dentro de una tarjeta), sin borde.
- Tenue: como el secundario con texto secundario ("Regenerar ejercicios" en la captura 3).
- Peligro: rojo.

**Píldoras:** totalmente redondeadas, relleno sólido de color, texto mono oscuro en negrita, 0.8 rem. Sustituyen a los `chip` actuales (estado del ejercicio, dificultad, permiso del repo, tipo de tecnología).

**Barra de progreso:** 8 px de alto, redondeada, pista hundida, relleno acento.

**Marco:** cabecera sin línea inferior, con el nombre de la app en mono a la izquierda y "Ajustes" a la derecha en texto secundario; márgenes laterales generosos (64 px en ventana ancha, 24 px en estrecha). Ancho máximo de contenido 72 rem en Inicio y Práctica; formularios (onboarding, ajustes, nuevo aprendizaje) siguen en columna estrecha.

## Pantallas

### Inicio (`/`)

```
language-asist-learn                                   Ajustes

¿Seguimos?
Retoma donde lo dejaste o empieza algo nuevo.
[ + Nuevo aprendizaje ]

Mis aprendizajes
┌ Storybook ───────┐ ┌ lit ─────────────┐ ┌ Repos conectados ┐
│ mplus-bob        │ │ mplus-bob        │ │ mplus-bob  (Con   │
│ ▓▓▓░░░░░░░░░░    │ │ ▓▓▓▓░░░░░░░░░    │ │            permiso)│
│ 2 de 9 · 22%     │ │ 3 de 9 · 33%     │ │ otro-repo (Sin    │
│ [ Continuar ]    │ │ [ Continuar ]    │ │            permiso)│
└──────────────────┘ └──────────────────┘ └───────────────────┘
```

- Saludo: no hay nombre guardado en el perfil, así que el título es "¿Seguimos?" si hay aprendizajes y "Empecemos" si no hay ninguno (decisión del constructor; guardar un nombre queda fuera).
- Una tarjeta por aprendizaje en rejilla (`auto-fill`, mínimo 18 rem): tecnología, repo (o "Sin repo"), barra, "N de M secciones · X%", botón "Continuar" (principal) que lleva al plan. Con todas hechas, el botón dice "Repasar" y es secundario. Con 0 secciones (plan aún sin explorar) no hay barra y el botón dice "Abrir".
- La tarjeta "Repos conectados" es la última de la rejilla: cada repo enlaza a su página y lleva píldora verde "Con permiso" o gris "Sin permiso". Sin repos, la tarjeta no se muestra.
- El aviso de falta de API key y los errores siguen encima de la rejilla. El enlace suelto a Ajustes del pie desaparece (ya está en la cabecera).
- Sin aprendizajes: una tarjeta vacía con el texto actual y el botón "Nuevo aprendizaje".

### Lección (`/learnings/:id?s=<sección>`)

Dos columnas como hoy; cambia el contenido de cada una.

- **Tarjeta lateral:** tecnología del plan como título, barra de progreso, "N de M hechas", y las secciones como filas-píldora: hecha = fondo verde con texto oscuro; actual = fondo acento con texto oscuro y negrita; resto = sin fondo, texto secundario. Texto "N · Título". El contador de ejercicios superados ("1/3") y el menú de tres puntos se conservan a la derecha de cada fila; el menú solo se ve al pasar el ratón, con foco, o en la fila actual. El `✓` desaparece como texto pero la fila hecha conserva su nombre accesible "hecha". El repo del plan pasa bajo el título de la tarjeta.
- **Columna de contenido:** antetítulo en acento y mono "Sección N de M · X min" (minutos estimados de lectura a 200 palabras por minuto sobre el contenido generado; sin contenido, solo "Sección N de M"), título de la sección como `h1`, objetivo en texto secundario, y el contenido Markdown. Los bloques de código van en tarjeta con el nombre de archivo encima si lo hay hoy.
- **Acciones al pie del contenido:** "Ir a la práctica" (principal; solo con contenido generado y sin generación en curso) y "Marcar como hecha" / "Marcar como pendiente" (secundario, con su estado "Generando…" actual). "Siguiente sección" sigue apareciendo donde hoy.
- El bloque de práctica sale de esta página (ver abajo). Progreso de exploración, acciones del plan, ejercicios sin sección y uso de IA siguen aquí, al final de la columna: uso de IA a la izquierda y acciones del plan a la derecha en una línea tenue, como el pie de la captura 3.

### Práctica (`/learnings/:id/practice?s=<sección>`) — pantalla nueva

Contiene lo que hoy hace `PracticeBlock`, con otra disposición. Misma lógica: proponer ejercicios, aviso de Docker, bloqueo mientras se explora o regenera, propuesta en curso que sobrevive a salir y volver (incluido el sondeo de `proposingSectionIds`).

```
Práctica · Anatomía de una story
Elige un ejercicio. Empieza por el recomendado.

┌ Esqueleto mínimo de un fichero CSF ───────┐   ┌ Tu progreso ──────┐
│ Crea un export default y una story…       │   │ 3 de 9            │
│ (Fácil) (Recomendado) (Listo)             │   │ ▓▓▓▓░░░░░░        │
└───────────────────────────────────────────┘   │ [Siguiente sección]│
Otros ejercicios                                │ [Marcar como hecha]│
┌ Configurar argTypes ┐ ┌ Decorators con… ┐     │ [Otros ejercicios] │
│ (Media)             │ │ (Difícil)       │     └────────────────────┘
└─────────────────────┘ └─────────────────┘
← Volver a la lección
```

- **Recomendado:** el primer ejercicio de la sección, por posición, que no esté superado; si todos lo están, no hay recomendado y todos van en la rejilla. Tarjeta grande con título, objetivo, dificultad, píldora "Recomendado" y estado.
- **Otros ejercicios:** el resto en rejilla de tarjetas pequeñas (título, dificultad, estado; la nota de fallo si la hay). Toda la tarjeta es el enlace a `/exercises/:id`.
- **Sin ejercicios aún:** una tarjeta con el texto de introducción actual y el botón principal "Practicar" (con el aviso de Docker actual).
- **Panel "Tu progreso":** "N de M" secciones hechas del plan con su barra; "Siguiente sección" (principal; lleva a la lección de la sección siguiente; oculto en la última); "Marcar como hecha/pendiente" (secundario, misma acción que en la lección); y la acción actual de pedir más ejercicios con su etiqueta actual "Otros ejercicios" (tenue). No se inventa una acción "regenerar".
- Enlace "Volver a la lección" bajo el título. La página del ejercicio vuelve a esta pantalla, no a la lección.
- Sección sin contenido, inexistente o plan no encontrado: se redirige a la lección.
- En ventana estrecha el panel de progreso baja debajo de los ejercicios.

Decisiones del constructor tras la revisión del diseño:

- **Un solo dueño del estado.** Lección y Práctica son dos vistas hijas de una misma ruta padre `/learnings/:id`, que sigue montada al pasar de una a otra y conserva todo lo que hoy vive en `LoadedLearning` (detalle del plan, `regenerating`, exploración, generación de sección, conjunto `proposing` y su sondeo). No se duplica estado ni se vuelve a pedir nada de pago al cambiar de vista.
- **Pie común.** La línea de uso de IA y acciones del plan la pinta la ruta padre y sale en las dos vistas, como en la captura 3. El progreso de exploración y los errores del plan también. Los ejercicios sin sección solo en la vista de lección.
- **Práctica solo con contenido listo.** Si la sección no tiene contenido o se está generando, la vista de práctica redirige a la lección. "Ir a la práctica" está activo aunque haya una propuesta en curso (la práctica muestra su estado).
- **"Tu progreso" se muestra siempre,** haya o no ejercicios. "Marcar como hecha" comparte una única implementación con la lección (se extrae, no se escribe dos veces).
- **"Siguiente sección" lleva a la lección** de la sección siguiente, no a su práctica: primero se lee.
- **Minutos de lectura:** palabras del contenido sin contar los bloques de código, a 200 por minuto, redondeado hacia arriba, mínimo 1.
- **Volver desde un ejercicio:** a la práctica de su sección; un ejercicio sin sección vuelve a la lección del plan, donde se listan.

### Resto de pantallas

Mismo sistema, sin cambiar qué hay en cada una:

- **Onboarding, Nuevo aprendizaje, Repo, Ajustes:** cada bloque actual (`panel`) pasa a tarjeta sin borde; campos con fondo hundido, sin borde visible salvo foco; botones y píldoras nuevos; lista de tecnologías con sus filtros como píldoras seleccionables y paginación actual.
- **Ejercicio:** explorador, editor y panel derecho como tres superficies-tarjeta separadas por hueco en vez de por líneas; pestañas del editor y del panel derecho con la activa en acento; salida de "Ejecutar"/"Comprobar" sobre fondo de código; Monaco con un tema propio que use los colores de fondo de código y de sintaxis de la app en ambos temas.
- **Comunes:** menús flotantes, diálogos, confirmaciones, avisos de error y de advertencia, progreso de operaciones, botón de volver arriba y toasts (sonner) con las superficies, radios y tipografías nuevas.

## Restricciones técnicas

- CSP actual: `default-src 'self'`; las fuentes empaquetadas por Vite se sirven desde el propio origen, así que no hay que tocarla. Si hiciera falta `font-src`, solo `'self'`.
- Textos nuevos en `es` y `en` (i18next). Los textos que ya existen se reutilizan.
- Todo el color y las medidas salen de variables; ningún componente lleva colores a mano.
- Los tests que dependan de estructura que cambia (Inicio, índice de secciones, práctica) se reescriben para la nueva; los de comportamiento deben seguir pasando sin relajarse.

## Verificación

- `pnpm -C ui test`, `lint` y `build` (con la comprobación de bundle) en verde.
- Capturas de las tres pantallas en un navegador con el cliente falso, a 1264×790 en oscuro, comparadas a ojo con las de referencia; y una pasada por el resto de pantallas en oscuro y claro.
- Prueba manual del usuario en la app empaquetada antes de fusionar.

## Rama

El trabajo parte de `hito-3-practicar` (aún sin fusionar, a la espera de la prueba manual del usuario), en una rama nueva `rediseno-visual`, porque retoca las pantallas del hito 3.

## Queda a criterio del constructor

Espaciados exactos, estados hover/activo/deshabilitado, puntos de corte responsivos, cómo trocear el CSS, nombres de clases y componentes, y el detalle de cada pantalla no dibujada.
