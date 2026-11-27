//! Ciclo de vida de un ejercicio preparado: sus archivos para el editor,
//! ver la solución, restablecer y borrar; y las imágenes de entorno y el
//! estado de Docker para los ajustes.
//!
//! La carpeta del usuario nunca se borra ni se sobrescribe: solo la tocan
//! las ediciones del propio usuario, "Restablecer" (que antes hace una
//! copia) y "Ver solución" (que escribe en `_solucion/`). Borrar un
//! ejercicio quita las filas, su carpeta interna y su imagen de entorno.

use std::path::{Path, PathBuf};
use std::time::Duration;

use uuid::Uuid;

use super::{cancel_exercise_operations, cancel_learning_operations};
use crate::exercise_fs::ExerciseFiles;
use crate::exercises::{Exercise, ExerciseRepo, ExerciseStatus};
use crate::learnings::LearningRepo;
use crate::ops::{OperationKind, Operations};
use crate::paths::AppPaths;
use crate::runner::{
    ContainerRuntime, DockerReport, ENV_IMAGE_PREFIX, ImagesUsage, RunnerError, help_commands,
};
use crate::store::Store;
use crate::{Error, Result};

const NOT_PREPARED: &str = "el ejercicio aún no está preparado";
const NO_SOLUTION: &str = "este ejercicio no tiene solución de referencia";
const BUSY: &str = "el ejercicio tiene una operación en curso (preparar, ejecutar o comprobar): espera a que termine o cancélala";
/// Lo que espera como mucho un borrado a que terminen las operaciones que
/// canceló.
pub(crate) const DELETE_WAIT: Duration = Duration::from_secs(10);
/// Cada cuánto se mira si ya terminaron.
const SETTLE_POLL: Duration = Duration::from_millis(20);
/// Dónde está la descripción del sistema para sugerir comandos.
const OS_RELEASE: &str = "/etc/os-release";

fn image_tag(exercise_id: Uuid) -> String {
    format!("{ENV_IMAGE_PREFIX}{exercise_id}")
}

/// El ejercicio, si está preparado (`Ready` o `Passed`); si no,
/// `InvalidInput`.
fn prepared(store: &Store, exercise_id: Uuid) -> Result<Exercise> {
    let exercise = ExerciseRepo::get(store, exercise_id)?;
    if !matches!(
        exercise.status,
        ExerciseStatus::Ready | ExerciseStatus::Passed
    ) {
        return Err(Error::InvalidInput(NOT_PREPARED.into()));
    }
    Ok(exercise)
}

/// Los archivos de un ejercicio preparado: su carpeta de trabajo (la que
/// guarda la fila) y su carpeta interna. Si el usuario movió o borró la
/// carpeta de trabajo es `NotFound` con su ruta: nunca se vuelve a crear.
fn files_of(exercise: &Exercise, paths: &AppPaths) -> Result<ExerciseFiles> {
    let workspace = exercise
        .workspace_path
        .as_deref()
        .ok_or_else(|| Error::InvalidInput(NOT_PREPARED.into()))?;
    ExerciseFiles::new(
        PathBuf::from(workspace),
        paths.exercise_data_dir(exercise.id),
    )
}

/// Ejecuta `action` sobre los archivos del ejercicio, que debe estar
/// preparado. No pasa por el registro de operaciones: se puede editar
/// mientras corre un "Ejecutar" o un "Comprobar" (ya tomaron sus archivos).
pub(crate) fn with_exercise_files<T>(
    store: &Store,
    paths: &AppPaths,
    exercise_id: Uuid,
    action: impl FnOnce(&ExerciseFiles) -> Result<T>,
) -> Result<T> {
    let exercise = prepared(store, exercise_id)?;
    action(&files_of(&exercise, paths)?)
}

/// "Ver solución": copia la solución de referencia a `_solucion/` en la
/// carpeta del usuario (sustituyendo la de una vez anterior) y lo marca en
/// el ejercicio. Exige un ejercicio preparado con solución.
pub(crate) fn reveal_solution(
    store: &Store,
    paths: &AppPaths,
    exercise_id: Uuid,
) -> Result<Exercise> {
    let exercise = prepared(store, exercise_id)?;
    if exercise.kind.is_none() {
        return Err(Error::InvalidInput(NOT_PREPARED.into()));
    }
    let files = files_of(&exercise, paths)?;
    if files.solution_files()?.is_empty() {
        return Err(Error::InvalidInput(NO_SOLUTION.into()));
    }
    files.reveal_solution()?;
    ExerciseRepo::set_solution_revealed(store, exercise_id)?;
    ExerciseRepo::get(store, exercise_id)
}

/// "Restablecer archivos": guarda lo del usuario en `_copia-<fecha>/`,
/// vuelve a poner el código de partida y devuelve el nombre de la copia.
/// Si el usuario movió o borró la carpeta, la vuelve a crear en la ruta
/// guardada con el código de partida y devuelve `None` (no había nada que
/// copiar); es la única acción que la recrea. Se niega mientras el
/// ejercicio se prepara, se ejecuta o se comprueba.
pub(crate) fn reset_exercise(
    store: &Store,
    operations: &Operations,
    paths: &AppPaths,
    exercise_id: Uuid,
) -> Result<Option<String>> {
    let busy = operations
        .running_for_exercise(exercise_id)
        .iter()
        .any(|op| {
            matches!(
                op.kind,
                OperationKind::Prepare | OperationKind::Run | OperationKind::Check
            )
        });
    if busy {
        return Err(Error::InvalidInput(BUSY.into()));
    }
    let exercise = prepared(store, exercise_id)?;
    let workspace = exercise
        .workspace_path
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| Error::InvalidInput(NOT_PREPARED.into()))?;
    match std::fs::symlink_metadata(&workspace) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir_all(&workspace)?;
            files_of(&exercise, paths)?.restore_into_empty()?;
            Ok(None)
        }
        _ => files_of(&exercise, paths)?.reset().map(Some),
    }
}

/// Borra el ejercicio: cancela sus operaciones y espera (como mucho
/// `wait`, volviendo a cancelar las que empiecen entretanto) a que
/// terminen; borra sus filas (intentos, mensajes y revisiones incluidos) en
/// una transacción, y después su carpeta interna y su imagen de entorno. La
/// carpeta del usuario no se toca. Una operación que aún siga terminando ya
/// no puede escribir: está cancelada y las filas no existen (`NotFound`);
/// una preparación o una reconstrucción quita lo que haya creado.
pub(crate) async fn delete_exercise(
    store: &Store,
    operations: &Operations,
    runtime: &dyn ContainerRuntime,
    paths: Option<&AppPaths>,
    exercise_id: Uuid,
    wait: Duration,
) -> Result<()> {
    ExerciseRepo::get(store, exercise_id)?;
    cancel_exercise_operations(operations, exercise_id);
    settle(wait, || {
        cancel_exercise_operations(operations, exercise_id);
        operations.running_for_exercise(exercise_id).is_empty()
    })
    .await;
    ExerciseRepo::delete(store, exercise_id)?;
    remove_leftovers(runtime, paths, &[exercise_id]).await
}

/// Borra el plan como [`delete_exercise`] borra cada uno de sus ejercicios:
/// cancela sus operaciones, borra en una transacción el plan con sus
/// secciones y ejercicios, y después las carpetas internas y las imágenes.
/// Las carpetas de los usuarios no se tocan.
pub(crate) async fn delete_learning(
    store: &Store,
    operations: &Operations,
    runtime: &dyn ContainerRuntime,
    paths: Option<&AppPaths>,
    learning_id: Uuid,
    wait: Duration,
) -> Result<()> {
    LearningRepo::get(store, learning_id)?;
    cancel_learning_operations(operations, learning_id);
    settle(wait, || {
        cancel_learning_operations(operations, learning_id);
        operations.running_for_learning(learning_id).is_empty()
    })
    .await;
    let exercises = store.with_tx(|conn| {
        let ids: Vec<Uuid> = ExerciseRepo::list_for_learning_in(conn, learning_id)?
            .into_iter()
            .map(|e| e.id)
            .collect();
        LearningRepo::delete_in(conn, learning_id)?;
        Ok(ids)
    })?;
    remove_leftovers(runtime, paths, &exercises).await
}

/// Espera, como mucho `wait`, a que `done()` sea cierto, mirándolo cada
/// poco.
async fn settle(wait: Duration, done: impl Fn() -> bool) {
    let deadline = tokio::time::Instant::now() + wait;
    while !done() && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(SETTLE_POLL).await;
    }
}

/// Quita las carpetas internas y las imágenes de entorno de ejercicios ya
/// borrados. Sin Docker se sigue adelante (y no se insiste con los demás);
/// otro fallo de Docker se anota y se sigue. Un fallo al borrar una carpeta
/// interna se devuelve, después de intentarlo todo.
async fn remove_leftovers(
    runtime: &dyn ContainerRuntime,
    paths: Option<&AppPaths>,
    exercises: &[Uuid],
) -> Result<()> {
    let mut failure = None;
    if let Some(paths) = paths {
        for id in exercises {
            if let Err(err) = remove_dir_quietly(&paths.exercise_data_dir(*id)) {
                eprintln!(
                    "language-asist-learn: no se pudo borrar la carpeta interna del ejercicio {id}: {err}"
                );
                failure.get_or_insert(err);
            }
        }
    }
    for id in exercises {
        let tag = image_tag(*id);
        match runtime.remove_image(&tag).await {
            Ok(()) => {}
            Err(RunnerError::Unavailable(_)) => break,
            Err(err) => {
                eprintln!("language-asist-learn: no se pudo borrar la imagen {tag}: {err}");
            }
        }
    }
    failure.map_or(Ok(()), Err)
}

/// Borra `dir` entera; que no exista (o que otra tarea la borre a la vez)
/// no es un error.
fn remove_dir_quietly(dir: &Path) -> Result<()> {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(_) if !dir.exists() => Ok(()),
        Err(err) => Err(Error::Io(format!("{}: {err}", dir.display()))),
    }
}

/// El estado de Docker con los comandos que lo arreglan en esta
/// distribución. Nunca falla.
pub(crate) async fn docker_status(runtime: &dyn ContainerRuntime) -> DockerReport {
    let status = runtime.status().await;
    let os_release = std::fs::read_to_string(OS_RELEASE).unwrap_or_default();
    let commands = help_commands(&status, &os_release);
    DockerReport { status, commands }
}

/// Cuántas imágenes de entorno hay y cuánto ocupan; sin Docker, ninguna.
pub(crate) async fn env_images_usage(runtime: &dyn ContainerRuntime) -> ImagesUsage {
    let Ok(images) = runtime.env_images().await else {
        return ImagesUsage::default();
    };
    ImagesUsage {
        count: u32::try_from(images.len()).unwrap_or(u32::MAX),
        bytes: images.iter().map(|i| i.own_bytes).sum(),
    }
}

/// Borra todas las imágenes de entorno y deja sin entorno listo los
/// ejercicios cuya imagen se borró (el usuario lo reconstruye con
/// "Reconstruir entorno").
/// Devuelve cuántas se borraron. Sin Docker (no se pueden ni listar), o si
/// no se pudo borrar ninguna de las que había, es un error
/// (`DockerUnavailable` si Docker dejó de responder).
pub(crate) async fn remove_env_images(
    store: &Store,
    runtime: &dyn ContainerRuntime,
) -> Result<u32> {
    let images = runtime.env_images().await?;
    let mut removed = Vec::new();
    let mut failure = None;
    for image in images {
        match runtime.remove_image(&image.tag).await {
            Ok(()) => removed.push(image.tag),
            Err(err) => {
                eprintln!(
                    "language-asist-learn: no se pudo borrar la imagen {}: {err}",
                    image.tag
                );
                let unavailable = matches!(err, RunnerError::Unavailable(_));
                failure.get_or_insert(err);
                if unavailable {
                    break;
                }
            }
        }
    }
    let exercises: Vec<Uuid> = removed
        .iter()
        .filter_map(|tag| tag.strip_prefix(ENV_IMAGE_PREFIX))
        .filter_map(|id| Uuid::parse_str(id).ok())
        .collect();
    ExerciseRepo::clear_env_ready(store, &exercises)?;
    match failure {
        Some(err) if removed.is_empty() => Err(err.into()),
        _ => Ok(u32::try_from(removed.len()).unwrap_or(u32::MAX)),
    }
}
