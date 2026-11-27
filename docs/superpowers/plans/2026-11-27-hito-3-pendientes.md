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

## Pendientes de código

Se completa tras la revisión final.
