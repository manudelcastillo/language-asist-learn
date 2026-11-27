# Hito 2: pendientes

## Pendiente de prueba manual

Nadie ha hecho clic por la app. Usa un `XDG_DATA_HOME` temporal si no quieres tocar tus datos
reales, y una API key real del proveedor que quieras probar.

- [ ] Añadir este mismo repo (`language-asist-learn`) desde la pantalla de repos.
- [ ] Antes de permitir, comprobar que no se puede explorar y que la página lo explica.
- [ ] Conceder el permiso y ver la detección en vivo: progreso, pasos y archivos leídos.
- [ ] Al terminar, ver tecnologías y dudas en la página del repo.
- [ ] Resolver una duda y comprobar que se refleja.
- [ ] Pulsar "Aprender" en una tecnología y ver el plan con entre 5 y 12 secciones.
- [ ] Abrir dos secciones: el contenido se genera en streaming y queda guardado.
- [ ] Regenerar una sección: lo anterior se conserva si falla o se cancela.
- [ ] Cancelar otra sección a mitad de la generación y comprobar que se descarta.
- [ ] Cambiar de pantalla durante una generación y volver: sigue en marcha.
- [ ] Crear un plan por palabra clave, sin repo.
- [ ] Revocar el permiso del repo y comprobar que las tecnologías siguen siendo aprendibles
      sin nueva exploración.
- [ ] Revisar el registro de archivos leídos en la página del repo: no aparece nada excluido
      (`.env`, claves, `.git`, binarios, archivos de más de 256 KB).
- [ ] Con un modelo de Ollama sin soporte de herramientas (si hay alguno): la exploración
      avisa y se ofrecen planes solo por palabra clave.
- [ ] Ver la página del plan con la ventana estrecha: el layout no se rompe.
- [ ] Instalar el `.deb` o ejecutar el AppImage y repetir un flujo corto.
- [ ] Dejar que una detección llegue al tope de 30 pasos y comprobar que termina limpia.
- [ ] Tras unos cuantos turnos con Anthropic, comprobar que `cachedInputTokens` no es cero.
- [ ] Cronometrar el último turno de una exploración larga.
- [ ] Diálogo de carpeta: elegir una, cancelarlo y elegir a través de un enlace simbólico.
- [ ] Reiniciar la app mientras se genera una sección y comprobar el estado al volver.

## Pendientes de código

- `RepoRepo::add` hace select e insert por separado: dos altas simultáneas de la misma ruta pueden chocar.
- No hay test del orden de la lista de repos.
- `search` recorre todo el repo sin tope de trabajo.
- Las rutas en sistemas de archivos sin distinción de mayúsculas (macOS, Windows) no están probadas.
- Un comentario del proveedor de Anthropic dice que el turno se reenvía "byte a byte", y solo es igual en valor.
- `wire_messages` está duplicado entre OpenAI y Ollama.
- `RepoFs` es síncrono dentro del bucle async: una búsqueda lenta ocupa un hilo de trabajo.
- `list_dir` describe todas las entradas antes de cortar a 500.
- El test de `.gitignore` ilegible se salta cuando se ejecuta como root.
- La exploración puede mandar dos mensajes `user` seguidos; los proveedores lo toleran.
- Los eventos de operación no llevan un número de secuencia.
- Una tarea abortada deja su operación en `Running`.
- `Error::kind` es `pub` y bastaría con `pub(crate)`.
- Falta un test de reentrada del sumidero de eventos.
- Cancelar justo durante el commit marca como cancelada una operación cuyos datos ya se guardaron.
- La pregunta de una duda resuelta puede reaparecer si la tecnología vuelve a proponerse.
- Si se retira el permiso entre preparar y arrancar una exploración enfocada, falla en vez de caer al plan directo.
- Al regenerar un plan, el bloque de perfil usa el idioma vigente y no el del plan.
- La comprobación de "exploración en curso" no es atómica con el registro de la sección.
- `find_by_technology` se llama dentro de `with_tx` sin necesidad.
- El uso de un plan directo que falla al validarse (`complete_json`) no se registra.
- Un modelo que corta siempre su salida solo se detiene por el tope de tokens de entrada.
- En la UI de tests, `cancelOperation` del cliente falso termina la operación al instante.
- `OperationProgress` no vuelve a habilitar "Cancelar" si cancelar falla (las páginas muestran el error).
- El autoenlace de `www.` sale duplicado en el Markdown.
- Faltan tests de enlaces `javascript:` en el Markdown.
- `detectError` no se limpia al cambiar de repo.
- `RepoPage.tsx` tiene 286 líneas; conviene extraer el formulario de palabra clave.
- Si el evento de una operación nunca llega, el estado `pending` no se limpia.
- Si la recarga tras explorar falla, el plan se desbloquea con el plan antiguo en pantalla.
- Con la máquina cargada, algunos tests de UI (`LearningPage`, `Onboarding`) fallan de vez en cuando: comprueban justo tras un clic síncrono sin esperar a la navegación.
