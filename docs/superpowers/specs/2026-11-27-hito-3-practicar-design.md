# Hito 3 (Practicar): diseño

Fecha: 2026-11-27
Estado: borrador pendiente de aprobación
Amplía: `2026-11-26-language-asist-learn-design.md` (secciones 5.5 y 5.6) y `2026-11-27-hito-2-aprender-design.md`. Donde difieran, manda este documento.

## 1. Intención

Que el usuario practique lo que acaba de leer. En cada sección de un plan puede pedir ejercicios; cada uno es un mini-proyecto real, con archivos en una carpeta suya, que edita en la app (o en su editor), ejecuta en Docker y comprueba contra unos tests. La IA da pistas cuando se atasca y revisa la solución al terminar.

## 2. Objetivos, no-objetivos y anti-objetivos

**Objetivos**
- Botón "Practicar" en cada sección con contenido: propone 3 ejercicios de dificultad creciente sobre esa sección.
- Cada ejercicio se prepara al abrirlo: la IA lo monta entero y la app lo verifica en Docker antes de enseñarlo.
- Los archivos del ejercicio viven en una carpeta visible del usuario, con sus extensiones reales.
- Pantalla de ejercicio: enunciado, explorador de archivos, editor (Monaco) con pestañas, salida, y chat con la IA para pistas.
- "Ejecutar" (el programa) y "Comprobar" (los tests ocultos), ambos en Docker.
- Revisión de la solución por la IA: corrección, estilo propio de la tecnología y comparación con los lenguajes que el usuario domina.
- Docker es obligatorio: si falta o no se puede usar, la app explica qué hacer.
- Ejercicios "solo revisión" para lo que no se puede ejecutar en un contenedor sin red.

**No-objetivos**
- Ejercicios sobre el código real del repo o con el repo montado (enfoque descartado; ver 4.1).
- Terminal interactiva, depurador, o ejercicios con varios contenedores o servicios (bases de datos, colas).
- Conceptos difíciles y repaso (hito 4). Este hito solo deja guardado lo que el hito 4 necesitará: intentos, pistas pedidas y resultados.
- Windows y macOS.

**Anti-objetivos**
- Ejecutar código (del usuario o generado por la IA) fuera de un contenedor, o con red durante la ejecución.
- Un contenedor que pueda leer o escribir fuera de la carpeta del ejercicio.
- Enseñar un ejercicio que no se puede resolver (tests rotos) como si fuera válido.
- Que la IA dé la solución completa cuando se le pide una pista.
- Perder el trabajo del usuario: nada sobrescribe sus archivos sin que lo pida.

## 3. Restricciones

- Las de los hitos 1 y 2 siguen vigentes (lógica en `learn-core` sin Tauri, UI por `ApiClient`, es/en, operaciones en segundo plano con progreso y cancelación, uso registrado por operación).
- Docker Engine accesible por su socket. Se habla con él por su API (crate `bollard`), sin invocar el comando `docker`.
- La IA solo elige la imagen base de una lista cerrada de imágenes oficiales; no escribe Dockerfiles para el entorno.
- La instalación de dependencias tiene red. La ejecución del código y de los tests, no.

## 4. Enfoques considerados

### 4.1 Relación de los ejercicios con el repo

| Enfoque | A favor | En contra |
|---|---|---|
| **A. Mini-proyectos independientes que imitan al repo** (*elegido por el usuario*) | Siempre se pueden ejecutar y comprobar; rápidos; no tocan el repo | Se practica sobre código parecido, no el real |
| B. Ejercicios sobre una copia del repo | Código real | Hay que arrancar el proyecto entero en Docker: lento y a menudo imposible (registros privados) |
| C. Independientes por defecto y repo montado para frameworks propios | Cubre frameworks internos | Dos caminos; el segundo falla a menudo |

Los enunciados citan archivos reales del repo como referencia, usando las notas guardadas del plan. No se vuelve a leer el repo.

### 4.2 Cómo se crean ejercicios ejecutables

| Enfoque | A favor | En contra |
|---|---|---|
| **A. La IA monta cada ejercicio y la app lo verifica en Docker** (*elegido por el usuario*) | Sirve para cualquier tecnología | Más lento y más tokens si hay que corregir |
| B. Catálogo de entornos preparados | Rápido y fiable | Solo lo que esté en el catálogo |
| C. Catálogo cuando encaja, generación libre si no | Lo mejor de ambos | Dos sistemas desde el principio |

## 5. Diseño

### 5.1 Flujo

```
Sección con contenido
  → "Practicar" → la IA propone 3 ejercicios (título, objetivo, dificultad)   [una llamada, barata]
  → abrir un ejercicio → se prepara (operación en segundo plano):
        1. la IA genera el ejercicio completo
        2. se descarga la imagen base si falta
        3. se instalan dependencias (con red) → entorno preparado
        4. verificación: la solución de referencia pasa los tests; el código de partida no
        5. si algo falla → se devuelve el error a la IA y se repite (hasta 2 correcciones)
  → ejercicio listo: editar · Ejecutar · Comprobar · Pista · Revisión
```

### 5.2 Qué entrega la IA para un ejercicio

Respuesta estructurada con:
- `statement`: enunciado en Markdown (qué hacer, criterios de aceptación, referencias a archivos del repo si hay notas).
- `kind`: `tested` o `reviewOnly` (con el motivo si es `reviewOnly`).
- `image`: imagen base, de la lista permitida (5.5).
- `workdir` (por defecto `/work`), `installCommand` (puede faltar), `testCommand` (obligatorio si `tested`), `runCommand` (opcional: habilita "Ejecutar").
- `starterFiles`: archivos de partida (ruta relativa y contenido). Son los que ve y edita el usuario.
- `testFiles`: tests ocultos (ruta relativa y contenido).
- `solutionFiles`: los archivos de partida que cambian en la solución de referencia.
- `timeoutSeconds` para los tests (por defecto 120, máximo 300).

Límites: como mucho 30 archivos por lista y 200 KB en total; rutas relativas, sin `..` ni rutas absolutas; ningún archivo de test puede coincidir con uno de partida.

### 5.3 Verificación

Un ejercicio `tested` solo pasa a "listo" si, en el entorno preparado:
1. con `starterFiles` + `solutionFiles` + `testFiles`, `testCommand` termina con código 0;
2. con `starterFiles` + `testFiles` (sin la solución), `testCommand` termina con código distinto de 0.

Si falla la instalación, 1 o 2, se envía a la IA el comando, el código de salida y el final de la salida (hasta 8 KB), y devuelve el ejercicio corregido. Como mucho 2 correcciones. Si sigue sin verificarse, el ejercicio queda como "no se pudo preparar", con el motivo, y el usuario puede reintentar (genera uno nuevo) o descartarlo.

Un ejercicio `reviewOnly` no se verifica: se guarda con su motivo y la pantalla lo indica.

### 5.4 Dónde se guarda cada cosa

- **Carpeta de trabajo del usuario** (visible). Por defecto `~/language-asist-learn/`, cambiable en Ajustes. Cambiarla no mueve lo ya creado.
  ```
  <carpeta>/<plan>/<NN-sección>/<NN-ejercicio>/
      README.md          enunciado
      …archivos de partida…
  ```
  Los nombres se derivan del título (minúsculas, sin acentos, guiones) con el número delante. Si la carpeta ya existe, se añade un sufijo.
- **Datos internos de la app** (`~/.local/share/language-asist-learn/exercises/<id>/`): tests ocultos y solución de referencia. No se muestran en el explorador ni se copian a la carpeta del usuario, salvo la solución cuando el usuario pide verla.
- **SQLite**: ejercicios (sección, posición, título, objetivo, dificultad, estado, tipo, imagen, comandos, ruta de la carpeta, fechas), intentos (tipo `run`/`check`, resultado, código de salida, salida recortada, fecha), mensajes del chat de pistas, revisiones.

### 5.5 Ejecución en Docker

- **Entorno preparado por ejercicio**: se crea un contenedor de la imagen base, se copian dentro los archivos de partida, se ejecuta `installCommand` con red y el resultado se guarda como imagen local `lal-exercise-<id>`. Así las dependencias quedan dentro de la imagen y las ejecuciones no necesitan red.
- **Cada ejecución** ("Ejecutar", "Comprobar", verificación): contenedor nuevo de esa imagen, **sin red**; se copian dentro los archivos actuales del usuario (y los tests ocultos al comprobar); se ejecuta el comando; se recoge la salida; se destruye el contenedor. No se monta ninguna carpeta del equipo: los archivos entran copiados, así que el contenedor no puede tocar el disco del usuario.
- **Límites por contenedor**: 2 CPU, 2 GB de memoria, 512 procesos, sin privilegios, todas las capacidades retiradas, `no-new-privileges`. Instalación: 10 minutos. Tests: `timeoutSeconds`. "Ejecutar": 60 s. Salida guardada: hasta 200 KB (se conserva el final).
- **Imágenes permitidas** (oficiales, con etiqueta explícita; nunca `latest`): `node`, `python`, `rust`, `golang`, `eclipse-temurin`, `maven`, `gradle`, `ruby`, `php`, `gcc`, `elixir`, `denoland/deno`, `oven/bun`, `mcr.microsoft.com/dotnet/sdk`, `swift`, `debian`, `alpine`. Una imagen fuera de la lista invalida el ejercicio (cuenta como fallo de verificación y se pide corrección).
- **Qué se copia al contenedor**: los archivos de la carpeta del ejercicio, salvo `_solucion/`, las copias `_copia-*/` y lo que pese más de 1 MB. Al comprobar, los tests ocultos se copian después y mandan: si el usuario creó un archivo en la misma ruta que un test oculto, dentro del contenedor se usa el test oculto, su archivo en disco no se toca y la salida lo avisa.
- **"Reconstruir entorno"**: repite la instalación con los archivos actuales del usuario (por si cambió dependencias).
- **Limpieza**: al borrar un ejercicio o un plan se borran sus datos internos (tests, solución, intentos, chat) y su imagen `lal-exercise-…`. **La carpeta del usuario nunca se borra**: la confirmación dice dónde queda. Si después se crea otro ejercicio con el mismo nombre, se le añade un sufijo. En Ajustes, un apartado muestra el espacio que ocupan y permite borrarlas todas (se reconstruyen al volver a abrir el ejercicio).
- **Cancelar** una preparación, ejecución o comprobación detiene y destruye su contenedor.

### 5.6 Comprobación de Docker

Al entrar en la pantalla de un ejercicio, al pulsar "Practicar" y en Ajustes, la app comprueba Docker y distingue:
- **No instalado** (no hay socket): instrucciones de instalación según la distribución detectada (`/etc/os-release`), con el comando para copiar.
- **Instalado pero parado**: comando para arrancar el servicio.
- **Sin permiso** (el socket rechaza al usuario): comando para añadirse al grupo `docker` y aviso de que hay que cerrar sesión.
- **Listo**: versión del motor.

Cada caso tiene "Volver a comprobar". Sin Docker listo se puede leer el enunciado y editar, pero "Practicar" (preparar), "Ejecutar" y "Comprobar" están deshabilitados y dicen por qué. La app no instala nada ni pide la contraseña.

### 5.7 Pantalla del ejercicio

```
┌ Ejercicio 2 de 3 · Escribe una story CSF para un botón ─────────────────────┐
│ Archivos        │ Button.stories.ts ×  Button.ts ×          │ Enunciado │ Chat│
│ ▾ src           │ ┌──────────────────────────────────────┐ │ ## Qué…   │     │
│   Button.ts     │ │ (Monaco)                             │ │ …         │     │
│   Button.stor…  │ │                                      │ │           │     │
│ package.json    │ └──────────────────────────────────────┘ │           │     │
│ README.md       │ Salida ─────────────────────────────────  │           │     │
│ [+ archivo]     │ ✗ Los tests no pasan · 4,1 s             │           │     │
│                 │ [Ejecutar] [Comprobar] [Pedir revisión]  │           │     │
└─────────────────┴───────────────────────────────────────────┴─────────────────┘
```

- **Explorador**: árbol de la carpeta del ejercicio; crear, renombrar y borrar archivos y carpetas (con confirmación al borrar). Todo confinado a esa carpeta.
- **Editor**: Monaco con pestañas, resaltado por extensión, guardado automático al dejar de escribir y con Ctrl+S. Si un archivo abierto cambia en disco desde fuera, se recarga si no hay cambios sin guardar, o se pregunta si los hay.
- **Salida**: salida del último "Ejecutar" o "Comprobar", con el veredicto, duración e historial de intentos. El veredicto es solo pasa / no pasa, según el código de salida del comando de test; el detalle de qué tests fallan es el texto que imprime la propia herramienta de tests.
- **Enunciado**: el enunciado guardado en la base de datos, renderizado. El `README.md` de la carpeta es una copia para quien abra el ejercicio fuera de la app; si el usuario lo edita o lo borra, la app no cambia (y "Restablecer archivos" lo vuelve a escribir).
- **Chat de pistas**: conversación con la IA sobre este ejercicio, en streaming. La IA ve el enunciado, los archivos actuales del usuario y la última salida. Da pistas graduadas (primero orientación, luego más concretas) y no escribe la solución completa. El historial se guarda.
- **Otras acciones**: "Ver solución" (con confirmación; la copia a una subcarpeta `_solucion/` y lo anota), "Restablecer archivos" (con confirmación; vuelve al código de partida guardando antes una copia en `_copia-<fecha>/`), "Reconstruir entorno", "Abrir carpeta" (en el gestor de archivos del sistema).
- **Pedir revisión**: disponible siempre, destacada cuando los tests pasan. La IA devuelve un informe en Markdown: si es correcto más allá de los tests, qué haría alguien con experiencia en esa tecnología, y cómo se compara con lo que el usuario haría en su lenguaje fuerte. Se guarda con el ejercicio.

### 5.8 En la página del plan

- Bajo el contenido de la sección, un bloque "Práctica": sin ejercicios muestra "Practicar"; con ejercicios, la lista con título, dificultad y estado (por preparar, preparando, listo, superado, solo revisión, no se pudo preparar) y un enlace a cada uno.
- "Otros ejercicios" propone 3 nuevos sin borrar los anteriores.
- En el índice de secciones, junto a la marca de hecha, "2/3" ejercicios superados cuando los hay.
- **Regenerar el plan, volver a explorar o quitar una sección no borra ejercicios.** Un ejercicio pertenece al plan y, mientras exista, a su sección. Si la sección desaparece, el ejercicio pasa a un bloque "Ejercicios de secciones anteriores" al final del plan, desde donde se puede seguir abriendo o borrar. La confirmación de esas acciones avisa de cuántos ejercicios quedarán sin sección.
- Un ejercicio cuenta como superado cuando "Comprobar" pasa (o, en `reviewOnly`, cuando el usuario lo marca tras una revisión).

### 5.9 IA: operaciones nuevas y su uso

`exercises` (proponer 3), `exercise` (montar uno, incluidas correcciones), `hint` (cada respuesta del chat), `review`. Todas registran su uso y suman al total del plan. Proponer y montar usan la tecnología, el perfil, la sección (título, objetivo, conceptos y contenido) y las notas del repo si existen.

## 6. Decisiones del usuario

- Docker obligatorio; si falta, la app indica cómo instalarlo.
- Los ejercicios son archivos reales, con su extensión, en una carpeta del usuario.
- Ejercicios por sección y bajo demanda.
- Mini-proyectos independientes que imitan al repo (4.1 A).
- La IA monta cada ejercicio y la app lo verifica en Docker (4.2 A).

## 7. Decisiones de Claude (revisables)

- Carpeta por defecto `~/language-asist-learn/`, con la estructura de 5.4.
- Tests y solución fuera de la carpeta visible.
- 3 ejercicios por tanda; se proponen juntos y cada uno se monta al abrirlo.
- Los archivos entran al contenedor copiados, sin montar carpetas del equipo; las dependencias quedan en una imagen local por ejercicio.
- Lista de imágenes permitidas y límites de 5.5.
- Hasta 2 correcciones automáticas; después, "no se pudo preparar".
- La app no instala Docker ni pide contraseñas.
- Ejercicios `reviewOnly` cuando no se pueden ejecutar sin red.
- Chat de pistas que no da la solución; "Ver solución" es una acción aparte y explícita.
- Guardado automático; "Restablecer" hace copia antes.
- Sin terminal interactiva ni servicios auxiliares en este hito.
- El veredicto de "Comprobar" es pasa / no pasa por código de salida; no se cuentan tests.
- La app nunca borra la carpeta del usuario, ni al borrar un ejercicio o un plan.
- Los ejercicios sobreviven a regenerar el plan o quitar su sección, como "ejercicios de secciones anteriores".
- El enunciado que manda es el guardado; `README.md` es una copia.
- Un archivo del usuario en la ruta de un test oculto no se usa al comprobar, pero tampoco se toca.
- El código que el usuario escribe en un ejercicio se envía a la IA al pedir pista o revisión (es código del ejercicio, no del repo); la pantalla lo indica la primera vez.

## 8. Lo que queda al constructor

- Texto de los prompts y esquemas JSON.
- Cómo empaquetar Monaco en local y con qué lenguajes, respetando la política de seguridad de contenido (sus workers).
- Detalle de la API de Docker (crear, copiar archivos, ejecutar, guardar imagen, progreso de descarga).
- Detección de cambios en disco (al recuperar el foco o con vigilancia de archivos).
- Maquetación exacta de los paneles y su comportamiento en ventanas estrechas.
- División en tareas y si se entrega en uno o dos planes (núcleo y ejecución; interfaz).
