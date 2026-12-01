# Rediseño visual: pendientes

La pasada visual se hizo en Chromium con el cliente falso (sin Tauri), a 1264×790 y a 700 px,
en oscuro y en claro. Falta verlo en la app empaquetada, que usa WebKitGTK.

## Pendiente de prueba manual (app empaquetada)

- [ ] Fuentes: los títulos, botones y píldoras salen en Roboto Mono y el texto en Noto Sans
      (no en la monoespaciada o la sans del sistema). Si salen las del sistema, mirar la
      consola del inspector de WebKit por errores de `font-src`.
- [ ] Inicio, Lección y Práctica a 1264×790 en oscuro, junto a las capturas de
      `docs/superpowers/specs/assets/rediseno/`: márgenes de 64 px, cabecera con aire
      arriba, tarjetas de 12 px de radio, botones grandes de 52 px, barra de progreso.
- [ ] Lección: el bloque de código en tarjeta (marco gris de 12 px alrededor del azul) y el
      texto de lectura en gris claro con títulos y negritas en blanco.
- [ ] Índice de la lección: al pasar el ratón una fila pendiente se tiñe; la hecha sigue
      verde y la actual en acento. El menú de tres puntos solo aparece con el ratón, con el
      foco o en la fila actual.
- [ ] Monaco con el tema nuevo: fondo azul de código en oscuro y gris claro en claro, rosa
      para palabras clave y amarillo para cadenas en oscuro; Ctrl+S sigue guardando.
- [ ] Tema claro del sistema (cambiar el tema del escritorio con la app abierta): sin restos
      oscuros en tarjetas, campos, menús, avisos, toasts ni Monaco.
- [ ] Toasts (por ejemplo al superar un ejercicio): un solo contorno, fuente de la app y
      colores de la app en los dos temas.
- [ ] Barras de desplazamiento de WebKitGTK en la lección y la práctica: caen en el margen
      derecho de la página y no tapan el contenido.
- [ ] Pantalla del ejercicio con la ventana ancha y estrecha: márgenes estrechos (24 px),
      pestañas del editor y del panel derecho a la misma altura, con la activa subrayada en
      acento.

- [ ] Versión de webkit2gtk >= 2.40 (la rama usa `color-mix()`; con una anterior los botones
      quedarían transparentes al pasar el ratón).

## Detalles menores que quedan

- En la lección, "Regenerar" y "Siguiente sección" van detrás de los dos botones grandes y
  suelen bajar a una segunda línea. Las capturas no los muestran; se dejaron donde estaban
  (el diseño pide no mover "Siguiente sección") y alineados al centro de la fila.
- Una fila del índice con contador de ejercicios ("0/3") y menú deja menos ancho al título,
  que pasa a dos líneas antes que en la captura (que no tiene contador).
- La cabecera mide ahora unos 75 px (48 px de aire arriba, como en las capturas). En
  ventanas bajas resta sitio al contenido; en ventana estrecha baja a 24 px.
- "Volver a la lección" va bajo el subtítulo de la práctica (como pide el texto del diseño),
  no al pie de la columna (como dibuja su esquema). La captura 3 no lo muestra.
- De revisiones anteriores (T3, T7), sin tocar: `SectionContent` puede pintar dos
  `ErrorMessage` a la vez (cancelar y marcar); `defineThemes` usa un único gris `#808080`
  de reserva para fondo y texto si faltan variables; `withAlpha` no aplica alfa a `#rgb`.
- Revisión final: en la lección el índice (h2) va antes que el título de la sección (h1) en el
  orden del DOM; la rejilla de "Otros ejercicios" queda en dos columnas a 700 px;
  `SectionContent` puede pintar dos errores a la vez; el tema de Monaco usa un único color de
  reserva `#808080`.

## Tras la guía de estilo

- Un test de `ExercisePage.test.tsx` (pantalla sin preparar) falla de forma intermitente en la suite completa (2 veces en ~12 ejecuciones, casos distintos; aislado pasa siempre). Sin investigar.
- El nombre técnico `language-asist-learn` sigue como `productName` en `src-tauri/tauri.conf.json` (nombre del paquete .deb/AppImage y del lanzador del sistema). Cambiarlo a LIA es una decisión aparte: el .deb se instalaría como paquete nuevo junto al viejo.
