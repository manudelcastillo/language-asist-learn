# Hito 1: pendientes menores

Detalles que las revisiones dejaron fuera por no bloquear. Ninguno afecta al uso normal.

## Prueba manual pendiente (nadie ha hecho clic por la app)
- Primer arranque con `~/.local/share/language-asist-learn` borrado: onboarding, guardar perfil, configurar proveedor con key real, "Probar conexión" ✓, reiniciar y llegar a Home, cambiar a inglés en Ajustes.
- `secret-tool search service language-asist-learn` muestra la key; `grep -a <key> ~/.local/share/language-asist-learn/*` no encuentra nada.
- Llavero bloqueado: debe pedir desbloqueo o mostrar el aviso, sin congelar la interfaz.
- Ollama apagado: el error sale en menos de 10 s y nombra la URL.
- Diálogo de error de arranque en Wayland nativo (solo se vio en Xwayland).
- Aspecto en WebKitGTK: modo oscuro, sección "Avanzado", selectores, campo de años con texto no numérico.

## Código
- La UI acepta una URL base sin host (`http://`); el núcleo la rechaza al usarla. Validar con `new URL()`.
- Una fila de perfil corrupta con `updated_at` futuro deja la app atrapada en el onboarding.
- Ajustes guardados con proveedor desconocido: se cae a Anthropic pero se conserva el modelo antiguo.
- `aria-invalid` del campo de años no se limpia al corregir; el ✓ de conexión no se limpia al editar proveedor, URL o modelo.
- El detalle "reintenta en N s" de `ai.rateLimited` ya no se muestra.
- El diálogo de arranque nombra `~/.local/share/...` aunque `XDG_DATA_HOME` apunte a otro sitio, y solo está en español.
- JSON tolerante (hito 2 lo usará): valla de código en una sola línea; llaves en la prosa posterior.
- Ollama: ignora `error` en respuestas 200 y no reenvía `max_tokens` (`num_predict`).
- `retry-after` solo se lee en segundos enteros.
- `COMMANDS` no detecta un desajuste con `generate_handler!`.
- `DEFAULT_MODEL` duplicado entre la UI y el núcleo; helpers de test dentro de `fakeClient.ts`.
- Node 22.19 obliga a fijar jsdom ^29 y react-router ^7; con Node ≥ 22.22 se pueden subir.
- Aviso de oxlint en `ui/src/pages/Home.tsx:20`.
