# LIA (language-asist-learn)

App de escritorio (Tauri 2 + React) para aprender una tecnología con ayuda de la IA. El nombre visible es **LIA**; el técnico (`language-asist-learn`) sigue en paquetes, carpetas de datos, llavero y etiquetas de Docker, y no se cambia.

- Responde al usuario en español. Comentarios de código y mensajes de commit, en español.
- Estructura: `crates/learn-core` (lógica, sin Tauri), `src-tauri` (comandos finos), `ui/` (React 19, TypeScript, Vite). Diseños y planes en `docs/superpowers/`.
- Comprobaciones de la interfaz: `pnpm -C ui test`, `pnpm -C ui lint`, `pnpm -C ui build` (incluye que Monaco no entre en la carga inicial). Paquetes: `pnpm -C ui tauri build`.

## Interfaz

**Antes de tocar cualquier cosa visual, lee `docs/guia-de-estilo.md`** y síguela. Lo esencial:

- Colores y medidas solo con las variables de `ui/src/styles.css`; nunca a mano en componentes.
- Reutiliza las piezas existentes (`.card`, botones, `.chip`, `ProgressBar`, `RowMenu`, `ConfirmButton`, `Markdown`…) antes de crear otras.
- Tema oscuro y claro; contraste AA; foco visible; nombres accesibles; textos en `es.json` y `en.json`.
- La ventana no se desplaza (zonas `data-scroll-root`), sin `position: sticky`.
- Una pieza nueva reutilizable se añade a la guía y a la muestra de desarrollo (`ui/src/pages/StyleGuide.tsx`, en `#/estilo`).

## Cuidado

- Remoto `origin` en GitHub (privado). Solo `git push` cuando el usuario lo pida; nunca `--force` sin que lo pida.
- Las pruebas y lanzamientos no tocan los datos reales del usuario (`~/.local/share/language-asist-learn`, `~/language-asist-learn`, el llavero del sistema): usa un `XDG_DATA_HOME` temporal.
- En Docker solo se tocan objetos con la etiqueta `lal=1`.
- El trabajo de IA de pago (explorar, generar, proponer, preparar) nunca se lanza dos veces ni se lanza solo sin que el usuario lo pida.
