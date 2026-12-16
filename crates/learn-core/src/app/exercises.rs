//! Ejercicios: preparación, práctica, tutoría, archivos y Docker.

use std::path::PathBuf;

use crate::exercise_fs::{FileContent, FileNode, at_path};
use crate::exercises::{Exercise, ExerciseDetail, ExerciseRepo, ExerciseStatus};
use crate::learn;
use crate::ops::OperationKind;
use crate::runner::{DockerReport, ImagesUsage};
use crate::{Error, Result};
use uuid::Uuid;

use super::App;

impl App {
    /// Prepara el ejercicio en una operación `Prepare` en segundo plano y
    /// devuelve su id: la IA construye el ejercicio, se valida, se instalan
    /// sus dependencias en Docker y se verifica que la solución pasa los tests
    /// ocultos y el código de partida no (con hasta dos correcciones). Solo
    /// entonces se crea la carpeta del ejercicio con el enunciado y el código
    /// de partida y queda `Ready`. Si se agotan las correcciones queda
    /// `Failed` con una nota; si falla de otro modo o se cancela, no cambia
    /// y no queda nada de lo creado.
    ///
    /// Los fallos previos salen aquí sin crear la operación: sin carpeta de
    /// datos (`Io`), ejercicio inexistente, ya preparado o con su plan
    /// regenerándose o explorándose (`InvalidInput`), sin modelo o key, o
    /// Docker no disponible (`DockerUnavailable`).
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo).
    pub async fn start_exercise(&self, exercise_id: Uuid) -> Result<Uuid> {
        let inner = &self.inner;
        #[allow(unused_mut)]
        let mut job = learn::prepare_exercise(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            &inner.operations,
            &inner.regenerations,
            self.runtime().as_ref(),
            self.paths(),
            exercise_id,
        )
        .await?;
        #[cfg(any(test, feature = "test-util"))]
        {
            job.before_commit = inner.prepare_commit_hook.lock().unwrap().clone();
        }
        let target = job.target();
        let app = self.clone();
        self.start_operation(
            OperationKind::Prepare,
            target,
            move |id, cancel| async move {
                let inner = &app.inner;
                learn::run_prepare(
                    &inner.store,
                    &inner.operations,
                    app.runtime().as_ref(),
                    id,
                    &cancel,
                    job,
                )
                .await
            },
        )
    }

    /// "Ejecutar": corre el comando del ejercicio con los archivos de la
    /// carpeta del usuario (sin red, 60 s) en una operación `Run` y guarda
    /// la salida como intento, sin veredicto. Exige un ejercicio preparado
    /// con comando para ejecutar y entorno listo, y Docker listo; si no, el
    /// error sale aquí sin crear la operación.
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo).
    pub async fn start_run(&self, exercise_id: Uuid) -> Result<Uuid> {
        self.start_practice(exercise_id, learn::Practice::Run).await
    }

    /// "Comprobar": corre los tests ocultos sobre los archivos del usuario
    /// en una operación `Check` y guarda el intento; pasa si salen con 0
    /// (el ejercicio queda `Passed`). Exige un ejercicio `tested` preparado
    /// con entorno listo, y Docker listo. Si la imagen de entorno ya no
    /// existe, el entorno deja de estar listo y la operación falla pidiendo
    /// reconstruirlo.
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo).
    pub async fn start_check(&self, exercise_id: Uuid) -> Result<Uuid> {
        self.start_practice(exercise_id, learn::Practice::Check)
            .await
    }

    /// Reconstruye la imagen de entorno del ejercicio con los archivos
    /// actuales del usuario y los tests ocultos, en una operación `Prepare`.
    /// Si la instalación falla, se conserva la imagen anterior, la salida
    /// queda como intento `Run` fallido y la operación termina `Failed`.
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo).
    pub async fn start_rebuild(&self, exercise_id: Uuid) -> Result<Uuid> {
        self.start_practice(exercise_id, learn::Practice::Rebuild)
            .await
    }

    async fn start_practice(&self, exercise_id: Uuid, practice: learn::Practice) -> Result<Uuid> {
        let inner = &self.inner;
        let job = learn::prepare_practice(
            &inner.store,
            self.runtime().as_ref(),
            self.paths(),
            exercise_id,
            practice,
        )
        .await?;
        let kind = job.kind();
        let target = job.target();
        let app = self.clone();
        self.start_operation(kind, target, move |id, cancel| async move {
            let inner = &app.inner;
            learn::run_practice(
                &inner.store,
                &inner.operations,
                app.runtime().as_ref(),
                id,
                &cancel,
                job,
            )
            .await
        })
    }

    /// Pide una pista: guarda el mensaje del usuario y responde en
    /// streaming, en una operación `Hint`, con el enunciado, los archivos
    /// actuales del usuario, su último intento y la conversación anterior.
    /// Nunca se envían los tests ocultos ni la solución. Al terminar guarda
    /// la respuesta; si falla o se cancela, solo queda el mensaje del
    /// usuario. Exige un ejercicio preparado, un mensaje no vacío de como
    /// mucho 4 000 caracteres y un modelo con su key; no necesita Docker.
    /// Los fallos previos salen aquí sin crear la operación.
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo).
    pub fn start_hint(&self, exercise_id: Uuid, message: String) -> Result<Uuid> {
        self.start_tutoring(exercise_id, learn::Tutoring::Hint(message))
    }

    /// Revisión de la solución del usuario en streaming, en una operación
    /// `Review`: como las pistas, más la solución de referencia y si el
    /// último "Comprobar" pasó. Guarda la revisión al terminar.
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo).
    pub fn start_review(&self, exercise_id: Uuid) -> Result<Uuid> {
        self.start_tutoring(exercise_id, learn::Tutoring::Review)
    }

    fn start_tutoring(&self, exercise_id: Uuid, tutoring: learn::Tutoring) -> Result<Uuid> {
        let inner = &self.inner;
        let job = learn::prepare_tutor(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            self.paths(),
            exercise_id,
            tutoring,
        )?;
        let kind = job.kind();
        let target = job.target();
        let app = self.clone();
        self.start_operation(kind, target, move |id, cancel| async move {
            let inner = &app.inner;
            learn::run_tutor(&inner.store, &inner.operations, id, &cancel, job).await
        })
    }

    /// Marca como superado un ejercicio solo de revisión que ya tiene una
    /// revisión (`InvalidInput` si no). Si ya lo estaba no cambia nada.
    pub fn mark_exercise_passed(&self, exercise_id: Uuid) -> Result<Exercise> {
        learn::mark_passed(&self.inner.store, exercise_id)
    }

    /// El ejercicio con sus últimos intentos, su conversación y su última
    /// revisión.
    pub fn exercise(&self, id: Uuid) -> Result<ExerciseDetail> {
        ExerciseRepo::detail(&self.inner.store, id)
    }

    /// La carpeta de trabajo del ejercicio para abrirla en el sistema.
    pub fn exercise_workspace(&self, id: Uuid) -> Result<PathBuf> {
        workspace_to_open(&ExerciseRepo::get(&self.inner.store, id)?)
    }

    /// El árbol de la carpeta del ejercicio. Los métodos de archivos solo
    /// valen para ejercicios preparados (`InvalidInput` si no), trabajan con
    /// rutas relativas confinadas a su carpeta (que nunca se vuelve a crear:
    /// si el usuario la movió es `NotFound` con su ruta) y se pueden usar
    /// mientras corre un "Ejecutar" o un "Comprobar".
    pub fn exercise_tree(&self, id: Uuid) -> Result<Vec<FileNode>> {
        self.with_files(id, |files| files.tree())
    }

    pub fn read_exercise_file(&self, id: Uuid, path: String) -> Result<FileContent> {
        self.with_files(id, |files| files.read(&path).map_err(|e| at_path(&path, e)))
    }

    /// Guarda un archivo de texto (como mucho 1 MB), creando las carpetas
    /// que falten.
    pub fn write_exercise_file(&self, id: Uuid, path: String, text: String) -> Result<FileContent> {
        self.with_files(id, |files| {
            files.write(&path, &text).map_err(|e| at_path(&path, e))
        })
    }

    pub fn create_exercise_dir(&self, id: Uuid, path: String) -> Result<()> {
        self.with_files(id, |files| {
            files.create_dir(&path).map_err(|e| at_path(&path, e))
        })
    }

    /// Mueve un archivo o carpeta; el destino no debe existir.
    pub fn rename_exercise_entry(&self, id: Uuid, from: String, to: String) -> Result<()> {
        self.with_files(id, |files| {
            files
                .rename(&from, &to)
                .map_err(|e| at_path(&format!("{from} → {to}"), e))
        })
    }

    /// Borra un archivo o una carpeta entera dentro de la del ejercicio.
    pub fn delete_exercise_entry(&self, id: Uuid, path: String) -> Result<()> {
        self.with_files(id, |files| {
            files.delete(&path).map_err(|e| at_path(&path, e))
        })
    }

    fn with_files<T>(
        &self,
        id: Uuid,
        action: impl FnOnce(&crate::exercise_fs::ExerciseFiles) -> Result<T>,
    ) -> Result<T> {
        learn::with_exercise_files(&self.inner.store, self.paths(), id, action)
    }

    /// "Ver solución": copia la solución de referencia a `_solucion/` en la
    /// carpeta del ejercicio y lo marca. Exige un ejercicio preparado con
    /// solución; repetirlo vuelve a copiarla.
    pub fn reveal_solution(&self, id: Uuid) -> Result<Exercise> {
        learn::reveal_solution(&self.inner.store, self.paths(), id)
    }

    /// "Restablecer archivos": mueve lo del usuario a `_copia-<fecha>/`,
    /// vuelve a poner el código de partida y devuelve el nombre de la copia.
    /// Si la carpeta ya no está (el usuario la movió o la borró), la vuelve a
    /// crear con el código de partida y devuelve `None`. `InvalidInput`
    /// mientras el ejercicio se prepara, se ejecuta o se comprueba.
    pub fn reset_exercise(&self, id: Uuid) -> Result<Option<String>> {
        learn::reset_exercise(&self.inner.store, &self.inner.operations, self.paths(), id)
    }

    /// Borra el ejercicio: cancela sus operaciones, borra sus filas y
    /// después su carpeta interna y su imagen de entorno (sin Docker, sigue
    /// adelante). La carpeta de trabajo del usuario no se toca.
    pub async fn delete_exercise(&self, id: Uuid) -> Result<()> {
        let inner = &self.inner;
        learn::delete_exercise(
            &inner.store,
            &inner.operations,
            self.runtime().as_ref(),
            &inner.paths,
            id,
            self.delete_wait(),
        )
        .await
    }

    /// El estado de Docker y los comandos que lo arreglan en esta
    /// distribución. Nunca falla.
    pub async fn docker_status(&self) -> DockerReport {
        learn::docker_status(self.runtime().as_ref()).await
    }

    /// Cuántas imágenes de entorno hay y cuánto ocupan; sin Docker, ninguna.
    pub async fn env_images_usage(&self) -> ImagesUsage {
        learn::env_images_usage(self.runtime().as_ref()).await
    }

    /// Borra todas las imágenes de entorno (los ejercicios quedan con el
    /// entorno por reconstruir) y devuelve cuántas. Sin Docker es
    /// `DockerUnavailable`.
    pub async fn remove_env_images(&self) -> Result<u32> {
        learn::remove_env_images(&self.inner.store, self.runtime().as_ref()).await
    }

    /// Elimina los contenedores de la app que hayan quedado (y sus imágenes
    /// sin etiqueta) y devuelve cuántos contenedores. Se llama al arrancar;
    /// sin Docker no hay nada que limpiar: devuelve 0, nunca un error.
    pub async fn sweep_containers(&self) -> u32 {
        self.runtime().sweep().await.unwrap_or(0)
    }
}

/// La carpeta de trabajo de un ejercicio preparado, tal como la guarda su
/// fila. `InvalidInput` si no está preparado; `NotFound` (con la ruta) si el
/// usuario la movió o la borró: nunca se vuelve a crear.
fn workspace_to_open(exercise: &Exercise) -> Result<PathBuf> {
    let prepared = matches!(
        exercise.status,
        ExerciseStatus::Ready | ExerciseStatus::Passed
    );
    let workspace = exercise
        .workspace_path
        .as_deref()
        .filter(|_| prepared)
        .ok_or_else(|| Error::InvalidInput("El ejercicio aún no está preparado.".into()))?;
    let path = PathBuf::from(workspace);
    if !path.is_dir() {
        return Err(Error::NotFound(workspace.to_owned()));
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exercise_row(status: ExerciseStatus, workspace: Option<String>) -> Exercise {
        use crate::exercises::Difficulty;
        Exercise {
            id: Uuid::new_v4(),
            learning_id: Uuid::new_v4(),
            section_id: None,
            position: 1,
            title: "t".into(),
            goal: "g".into(),
            difficulty: Difficulty::Easy,
            status,
            kind: None,
            note: None,
            statement: None,
            can_run: false,
            workspace_path: workspace,
            env_ready: false,
            solution_revealed: false,
            updated_at: "2026-01-01T00:00:00Z".into(),
        }
    }

    #[test]
    fn open_folder_rejects_unprepared_exercises() {
        let dir = tempfile::tempdir().unwrap();
        let path = Some(dir.path().to_string_lossy().into_owned());
        for status in [ExerciseStatus::Outlined, ExerciseStatus::Failed] {
            let err = workspace_to_open(&exercise_row(status, path.clone())).unwrap_err();
            assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
        }
        let err = workspace_to_open(&exercise_row(ExerciseStatus::Ready, None)).unwrap_err();
        assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    }

    #[test]
    fn open_folder_needs_the_folder_to_exist() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("movida");
        let row = exercise_row(
            ExerciseStatus::Ready,
            Some(missing.to_string_lossy().into_owned()),
        );
        assert!(matches!(workspace_to_open(&row), Err(Error::NotFound(p)) if p.contains("movida")));

        let row = exercise_row(
            ExerciseStatus::Passed,
            Some(dir.path().to_string_lossy().into_owned()),
        );
        assert_eq!(workspace_to_open(&row).unwrap(), dir.path());
    }
}
