# Hito 4: pendientes

## Pendiente de prueba manual

La interfaz se ha revisado en un navegador con el cliente falso (oscuro y claro, a 1264×790
y a 700 px), pero nadie ha hecho clic por la app empaquetada. Usa un `XDG_DATA_HOME`
temporal si no quieres tocar tus datos reales, una carpeta de ejercicios de prueba
(Ajustes), una API key real y Docker en marcha.

- [ ] En una lección con contenido, "Me cuesta": marcar dos conceptos clave y escribir una
      nota. Se crean dos conceptos, el aviso "Añadido a tus repasos" sale y la cifra de
      "Repaso" en la cabecera sube.
- [ ] Las tarjetas de esos conceptos se escriben solas en segundo plano, una operación por
      concepto, con su uso de IA; nunca dos para el mismo concepto.
- [ ] "Me cuesta" solo con texto (sin píldoras): un concepto con el texto como nombre
      (cortado a 80 caracteres) y el texto entero en la nota.
- [ ] Repetir "Me cuesta" con un concepto que ya existe (otras mayúsculas o tildes, p. ej.
      "índices" / "Índices"): no se duplica; se añade la nota.
- [ ] Sin API key o con la IA caída: el concepto queda sin tarjetas y lo dice; "Generar
      tarjetas" en el repaso y en Mis conceptos.
- [ ] "Me cuesta" en el menú "Más" de un ejercicio preparado: concepto práctico; al volver
      a abrir el menú dice "Ya está en tus repasos".
- [ ] Fallar dos "Comprobar" (con tests, no por tiempo agotado) o pedir una pista en un
      ejercicio: aparece la sugerencia en Mis conceptos y en Inicio ("1 sugerencia").
      Descartarla: no vuelve a salir aunque se falle otra vez.
- [ ] Inicio: la tarjeta "Repaso de hoy" encima de "Mis aprendizajes" solo con pendientes o
      sugerencias; "Repasar" lleva a `/repaso`.
- [ ] Repaso teórico: pregunta, "Mostrar respuesta", calificar. Comprobar en Mis conceptos
      la caja y "vuelve en N días" (1, 3, 7, 16, 35).
- [ ] Repaso práctico: "Rehacer ejercicio" pide confirmación, guarda `_copia-<fecha>/` y abre
      el ejercicio con el aviso "Repasando «…»"; Bien y Fácil se habilitan solo tras un
      "Comprobar" superado; calificar vuelve al repaso.
- [ ] Un ejercicio "solo revisión" en el repaso: los tres botones desde el principio.
- [ ] Repaso práctico con Docker parado: lo dice y deja calificarse igualmente.
- [ ] Borrar el ejercicio de un concepto práctico: el concepto pasa a teórico y en el repaso
      ofrece "Generar tarjetas".
- [ ] Mis conceptos: editar nombre, nota y tarjetas; reiniciar (vuelve hoy); borrar con
      confirmación; ver y recuperar los descartados.
- [ ] Editar las tarjetas mientras se están escribiendo: al guardar se cancela la generación
      y se queda lo escrito.
- [ ] Dejar la app abierta pasada la medianoche: lo de "mañana" entra en "Repaso de hoy" al
      navegar (no hay sondeo).
- [ ] En inglés: textos de la cabecera ("Review, N due"), Inicio, repaso y Mis conceptos.

## Menores conocidos

De las revisiones de las tareas, sin arreglar:

- Core: `begin_practice_review` lee, restablece y guarda en tres pasos (si el concepto se
  borra entre medias, NotFound tras restablecer); `paths()?` antes de validar.
- Core: algunos tests usan `local_today()` y podrían fallar si cruzan la medianoche; el test
  de `local_today` es débil; `local_today` y `level` usan valores por defecto silenciosos.
- Core: `find_active_theory_in` carga todos los teóricos con tarjetas para comparar nombres;
  `delete_concept` cancela y borra en pasos separados; `cancel_running` por `concept_id` no
  filtra por tipo de operación; faltan tests de `SET NULL` de `exercise_id` y del `CASCADE`
  de los repasos.
- Cliente falso: un comentario descolocado (`concepts`/`operations`); `beginPracticeReview`
  con `failWith('resetExercise')` sin documentar; sin test del orden de `listConcepts` y
  `dueConcepts`.
- Repaso: una operación de tarjetas que nunca llega a verse deja "Generar tarjetas"
  deshabilitado.
- "Me cuesta" en la lección: cerrar el panel con la petición en curso pierde un posible
  error; faltan tests de foco y clic fuera, y del ejercicio `passed`.
- Mis conceptos: al cargar relee `listConcepts` una vez por cada teórico sin tarjetas; un
  `reload()` que falla igualmente marca la lista como fresca; sin test de relectura fallida.
- `ExercisePage.test` es intermitente (ya lo era antes del hito); aviso de `act()` ocasional
  en el repaso.
- Estilos: la regla `.markdown > :last-child` pierde contra el margen general de
  `.markdown :is(p, …)` (misma especificidad, declarada antes), así que el último párrafo de
  un Markdown conserva su margen inferior en toda la app. En la tarjeta de repaso se corrige
  localmente; falta arreglarlo en general.
- Inicio: el `+` del botón "Nuevo aprendizaje" va pegado al texto (el espacio del `span`
  se pierde); es anterior al hito.
- La confirmación de "Rehacer ejercicio" usa el estilo de peligro de `ConfirmButton`
  (rojo), aunque no se pierde nada (queda la copia).

## Práctica con preguntas (rama `practica-preguntas`)

- `QuizRepo::finish` relee los conceptos sugeridos con `ConceptRepo::get_in(...)?` fuera del bloque best-effort: si esa lectura fallara, se perdería también el intento. Muy improbable (lee filas recién insertadas en la misma transacción).
- Comentarios de documentación largos sin partir en `learn/mod.rs` y `app.rs` (`with_proposing`).
- Las opciones se rotan con un desplazamiento aleatorio, no se barajan del todo; suficiente para que la mejor no salga siempre en la misma posición.
- La lista de enunciados anteriores que se manda a la IA crece sin límite con muchas rondas en la misma sección.
- Al reabrir una ronda terminada no se muestra la línea "Ir a Repasar" (solo justo al terminar).
