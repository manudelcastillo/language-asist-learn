# Hito 3: pendientes

## Pendiente de prueba manual

Nadie ha hecho clic por la app. Usa un `XDG_DATA_HOME` temporal si no quieres tocar tus datos
reales, una carpeta de ejercicios de prueba (Ajustes), una API key real y Docker en marcha.

- [ ] Pulsar "Practicar" en una sección: se proponen tres ejercicios.
- [ ] Abrir uno y pulsar "Preparar ejercicio": ver las etapas (descarga de la imagen,
      generación, instalación, verificación, correcciones) con una API key real.
- [ ] Preparar un ejercicio en un stack que no sea Node (por ejemplo Python o Rust).
- [ ] Un ejercicio "solo revisión" (sin tests ni entorno): no se puede ejecutar ni
      "Comprobar"; se pide la revisión y después se marca como superado a mano.
- [ ] Editar un archivo en la app y guardar (Ctrl+S): el archivo cambia en la carpeta del
      ejercicio.
- [ ] Editar un archivo en un editor externo mientras está abierto en la app y volver a la
      app: se recarga el cambio.
- [ ] Crear un conflicto editando el mismo archivo en los dos lados: la app lo avisa y no
      pierde ninguna versión.
- [ ] Deshacer (Ctrl+Z) tras cambiar de pestaña de archivo: no se pierde el historial.
- [ ] "Ejecutar": ver la salida y comprobar que no hay red desde el código.
- [ ] "Comprobar" fallando y luego pasando (arreglando el código).
- [ ] Pedir una pista; comprobar que no revela los tests ocultos.
- [ ] Pedir una revisión del código.
- [ ] "Ver solución" y "Restablecer archivos": antes de restablecer se hace `_copia-<fecha>/`.
- [ ] "Abrir carpeta" abre la carpeta del ejercicio en el gestor de archivos.
- [ ] Maquetación de la pantalla del ejercicio con la ventana ancha y estrecha.
- [ ] En la app empaquetada (`.deb` o AppImage): Monaco carga (resaltado de sintaxis,
      Ctrl+S) y los ejercicios se ejecutan.
- [ ] Parar Docker (`sudo systemctl stop docker`) y ver el aviso de cada pantalla; repetir
      sin Docker instalado o sin permiso sobre el socket, si es posible.
- [ ] Borrar los entornos en Ajustes y reconstruir un ejercicio: vuelve a prepararse.
- [ ] Cerrar la app mientras se ejecuta una comprobación y reabrir: no quedan contenedores
      `lal=1` (`docker ps -a --filter label=lal=1`) ni el ejercicio en estado inconsistente.
- [ ] Regenerar el plan o quitar la sección: los ejercicios siguen ahí.
- [ ] Cambiar la carpeta de ejercicios en Ajustes y preparar otro: se crea en la nueva.
- [ ] Abrir la carpeta de un ejercicio de Node en VS Code y hacer `npm install` en el equipo;
      después "Comprobar", pedir una pista y mirar el explorador (`node_modules` plegada y
      atenuada, sin errores de tope).
- [ ] Cerrar la app mientras se instala un ejercicio y comprobar con
      `docker ps --filter label=lal=1` que no queda ningún contenedor.
- [ ] Preparar un ejercicio con un modelo limitado a 16 000 tokens de salida: se reintenta
      con un tope menor y termina bien.
- [ ] Preparar un ejercicio cuya imagen tiene un usuario por defecto que no es root (por
      ejemplo Deno) y ejecutarlo y comprobarlo.
- [ ] Pedir una pista justo después de cancelar otra.
- [ ] Comparar el espacio de Ajustes con `docker system df`.

## Pendientes de código

- Leer un entorno de ejercicio de la base de datos ignora los errores de sus columnas.
- Añadir un intento, un mensaje o una revisión a un ejercicio que no existe da un error de base de datos en vez de `NotFound`.
- Guardar esquemas de ejercicios no comprueba que la sección sea del plan.
- Sin carpeta personal, la carpeta de ejercicios por defecto es relativa.
- Quedan carreras de comprobar y usar en leer y renombrar archivos (documentadas en `exercise_fs`).
- Una operación que falla puede dejar carpetas vacías en la carpeta de ejercicios.
- No hay límite de disco por contenedor.
- Las imágenes con usuario por defecto que no es root no se han probado.
- Las instalaciones con `apt` no se han probado con Docker real (con `npm`, sí).
- `runner/docker.rs` pasa de 1 000 líneas.
- Cancelar mientras se pide un plan no registra el uso.
- `RecordingSink` está duplicado entre `tests/ops.rs` y `tests/common`.
- Tras salir el proceso, la salida que queda solo se lee durante 200 ms.
- Si falla listar las imágenes, el barrido descarta el recuento de contenedores que sí quitó.
- Sin tests: el tiempo agotado de "Ejecutar", un fallo genérico de Docker y cancelar "Ejecutar".
- El mensaje de una reconstrucción fallida no distingue el tiempo agotado.
- Los mensajes de usuario seguidos no se han probado contra OpenAI ni Ollama reales.
- Hay una ventana estética entre empezar una preparación y confirmar una regeneración (el ejercicio queda sin sección).
- Los tests de las guardas del plan siguen en `exercise_prepare.rs`.
- "Abrir carpeta" no se ha probado con una ventana real.
- El barrido al arrancar corre a la vez que la UI.
- Nunca se ha visto arrancar el worker del editor ni se ha probado el editor en el webview real de Tauri.
- En el editor: lecturas fuera de orden sin escritura entre medias, volver a mirar una pestaña reabierta mientras carga y volver a mirar durante un renombrado.
- `useExerciseFiles.ts` pasa de 340 líneas.
- Deshacer entre pestañas y la maquetación solo se pueden comprobar en la app real.
- `useExerciseAction` no tiene test de una operación ya terminada al montar.
- Un error antiguo reaparece tras un inicio bloqueado.
- La respuesta parpadea entre el fin de la operación y la recarga.
- Pueden abrirse dos avisos de IA a la vez.
- Al reconstruir el entorno, el chip dice "Preparando…".
- Al cerrar, la app puede tardar hasta 5 s en salir si hay operaciones en curso; si se vuelve a abrir en ese intervalo, el segundo arranque no hace nada.
- El test de la interfaz "al volver con una propuesta en curso…" depende del reloj real y puede fallar con la máquina cargada.
- Si "Restablecer archivos" recrea una carpeta borrada y luego falla al restaurar, la carpeta queda vacía.
- El aviso de "carpeta no encontrada" también sale si lo que ya no existe es el propio ejercicio.
- Un ejercicio preparado antes de esta ronda con código bajo `build/` o `dist/` dejaría de copiar esos archivos al contenedor.
- La orden de tests con `-- --ignored` incluye el test del llavero, que escribe y borra una entrada de prueba en el llavero del sistema; para evitarlo, añadir `--skip keyring_roundtrip`.
- Sin bus de sesión D-Bus, la instancia única no funciona y un segundo arranque barrería los contenedores del primero.
- En Windows y macOS habría que revisar las variantes de `.git` que esos sistemas tratan como iguales (espacios o puntos finales).
