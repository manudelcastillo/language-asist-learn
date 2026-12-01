//! Practicar un ejercicio preparado: "Ejecutar" el código del usuario,
//! "Comprobar" con los tests ocultos y reconstruir su entorno. Cada una es
//! una operación en segundo plano, cancelable, sobre el motor de
//! contenedores.
//!
//! Un intento se guarda aunque el comando falle o agote el tiempo, en una
//! transacción con la comprobación de cancelación dentro: una operación
//! cancelada no guarda nada.

use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::time::Duration;

use futures::FutureExt;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::not_cancelled;
use super::prepare::INSTALL_TIMEOUT;
use crate::exercise_fs::{CheckFiles, ExerciseFiles, RunFile};
use crate::exercises::{
    AttemptKind, Exercise, ExerciseEnv, ExerciseKind, ExerciseRepo, ExerciseStatus, NewAttempt,
};
use crate::learnings::LearningRepo;
use crate::ops::{OperationKind, OperationStage, OperationTarget, Operations};
use crate::paths::AppPaths;
use crate::review::actions::suggest_if_stuck_best_effort;
use crate::runner::{
    BuildEnv, ContainerRuntime, DockerStatus, ENV_IMAGE_PREFIX, RunOutput, RunRequest, RunnerError,
};
use crate::settings::UiLanguage;
use crate::store::Store;
use crate::{Error, Result};

/// Tiempo de "Ejecutar".
const RUN_TIMEOUT: Duration = Duration::from_secs(60);
const NOT_PREPARED: &str = "el ejercicio aún no está preparado";
const REVIEW_ONLY: &str = "este ejercicio es solo de revisión: no tiene tests ni entorno";
const NO_RUN_COMMAND: &str = "este ejercicio no tiene un comando para ejecutar";
const NO_TEST_COMMAND: &str = "este ejercicio no tiene un comando de tests";
const ENV_NOT_READY: &str = "el entorno del ejercicio no está listo: reconstrúyelo";
const IMAGE_MISSING: &str =
    "la imagen del entorno del ejercicio ya no existe: reconstruye el entorno";
const INSTALL_FAILED: &str = "la instalación de dependencias falló; revisa la salida";

/// Qué se hace con el ejercicio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Practice {
    /// "Ejecutar": el comando del ejercicio con los archivos del usuario.
    Run,
    /// "Comprobar": los tests ocultos sobre los archivos del usuario.
    Check,
    /// Rehacer la imagen de entorno con los archivos actuales.
    Rebuild,
}

/// Una acción de práctica comprobada y lista para lanzar.
pub(crate) struct PracticeJob {
    practice: Practice,
    exercise_id: Uuid,
    learning_id: Uuid,
    /// Carpeta interna del ejercicio (tests ocultos, solución, partida).
    internal_dir: PathBuf,
}

impl PracticeJob {
    /// La reconstrucción es una operación `Prepare`; las otras tienen la
    /// suya. Las tres se excluyen sobre un mismo ejercicio.
    pub(crate) fn kind(&self) -> OperationKind {
        match self.practice {
            Practice::Run => OperationKind::Run,
            Practice::Check => OperationKind::Check,
            Practice::Rebuild => OperationKind::Prepare,
        }
    }

    /// El ejercicio y su plan (borrar el plan la cancela).
    pub(crate) fn target(&self) -> OperationTarget {
        OperationTarget {
            learning_id: Some(self.learning_id),
            exercise_id: Some(self.exercise_id),
            ..OperationTarget::default()
        }
    }
}

/// Lo que exige `practice` del ejercicio; devuelve su entorno.
fn require_practicable(
    store: &Store,
    exercise: &Exercise,
    practice: Practice,
) -> Result<ExerciseEnv> {
    if !matches!(
        exercise.status,
        ExerciseStatus::Ready | ExerciseStatus::Passed
    ) {
        return Err(Error::InvalidInput(NOT_PREPARED.into()));
    }
    if exercise.kind != Some(ExerciseKind::Tested) {
        let message = match practice {
            Practice::Run => NO_RUN_COMMAND,
            Practice::Check | Practice::Rebuild => REVIEW_ONLY,
        };
        return Err(Error::InvalidInput(message.into()));
    }
    let env = ExerciseRepo::env(store, exercise.id)?;
    // Un comando en blanco "pasaría": el contenedor saldría con 0.
    let blank = |command: &Option<String>| command.as_deref().is_none_or(|c| c.trim().is_empty());
    if practice == Practice::Run && blank(&env.run_command) {
        return Err(Error::InvalidInput(NO_RUN_COMMAND.into()));
    }
    if practice == Practice::Check && blank(&env.test_command) {
        return Err(Error::InvalidInput(NO_TEST_COMMAND.into()));
    }
    if practice != Practice::Rebuild && !exercise.env_ready {
        return Err(Error::InvalidInput(ENV_NOT_READY.into()));
    }
    Ok(env)
}

/// Comprueba, antes de crear la operación, el ejercicio (existe, está
/// preparado y admite `practice`) y que Docker esté listo.
pub(crate) async fn prepare_practice(
    store: &Store,
    runtime: &dyn ContainerRuntime,
    paths: &AppPaths,
    exercise_id: Uuid,
    practice: Practice,
) -> Result<PracticeJob> {
    let exercise = ExerciseRepo::get(store, exercise_id)?;
    require_practicable(store, &exercise, practice)?;
    match runtime.status().await {
        DockerStatus::Ready { .. } => {}
        status => return Err(RunnerError::Unavailable(status).into()),
    }
    Ok(PracticeJob {
        practice,
        exercise_id,
        learning_id: exercise.learning_id,
        internal_dir: paths.exercise_data_dir(exercise_id),
    })
}

/// La tarea de la operación `op_id`. Vuelve a leer el ejercicio y su
/// entorno (pudieron cambiar entretanto), toma los archivos de la carpeta
/// del usuario (que nunca se crea de nuevo si ya no está) y hace lo que
/// pide `job`.
///
/// Una reconstrucción, al acabar de cualquier modo (también bien, o con un
/// pánico), vuelve a mirar si el ejercicio existe: si se borró mientras
/// tanto, quita la imagen de entorno, que su `commit` pudo dejar después de
/// la limpieza del borrado. "Ejecutar" y "Comprobar" no crean imágenes (sus
/// contenedores se eliminan siempre), así que no dejan nada.
pub(crate) async fn run_practice(
    store: &Store,
    operations: &Operations,
    runtime: &dyn ContainerRuntime,
    op_id: Uuid,
    cancel: &CancellationToken,
    job: PracticeJob,
) -> Result<()> {
    let rebuild = job.practice == Practice::Rebuild;
    let exercise_id = job.exercise_id;
    let outcome = AssertUnwindSafe(practise(store, operations, runtime, op_id, cancel, job))
        .catch_unwind()
        .await;
    if rebuild
        && matches!(
            ExerciseRepo::get(store, exercise_id),
            Err(Error::NotFound(_))
        )
    {
        // Si falla, lo recoge el siguiente borrado de imágenes de Ajustes.
        let _ = runtime
            .remove_image(&format!("{ENV_IMAGE_PREFIX}{exercise_id}"))
            .await;
    }
    match outcome {
        Ok(result) => result,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

async fn practise(
    store: &Store,
    operations: &Operations,
    runtime: &dyn ContainerRuntime,
    op_id: Uuid,
    cancel: &CancellationToken,
    job: PracticeJob,
) -> Result<()> {
    let exercise = ExerciseRepo::get(store, job.exercise_id)?;
    let env = require_practicable(store, &exercise, job.practice)?;
    let workspace = exercise
        .workspace_path
        .clone()
        .ok_or_else(|| Error::InvalidInput(NOT_PREPARED.into()))?;
    // Si el usuario movió o borró la carpeta: `NotFound` con su ruta.
    let files = ExerciseFiles::new(PathBuf::from(workspace), job.internal_dir.clone())?;
    let session = Session {
        store,
        operations,
        runtime,
        op_id,
        cancel,
        exercise_id: job.exercise_id,
        tag: format!("{ENV_IMAGE_PREFIX}{}", job.exercise_id),
        env,
    };
    match job.practice {
        Practice::Run => session.run_code(&files).await,
        Practice::Check => {
            let lang = LearningRepo::get(store, exercise.learning_id)?.language;
            session.check(&files, lang).await
        }
        Practice::Rebuild => session.rebuild(&files).await,
    }
}

/// Una acción de práctica en curso.
struct Session<'a> {
    store: &'a Store,
    operations: &'a Operations,
    runtime: &'a dyn ContainerRuntime,
    op_id: Uuid,
    cancel: &'a CancellationToken,
    exercise_id: Uuid,
    /// Etiqueta de la imagen de entorno.
    tag: String,
    env: ExerciseEnv,
}

impl Session<'_> {
    fn set_stage(&self, stage: OperationStage, percent: Option<u8>) {
        self.operations.set_stage(self.op_id, stage, percent);
    }

    async fn run_code(&self, files: &ExerciseFiles) -> Result<()> {
        self.set_stage(OperationStage::Running, None);
        let files = files.run_files()?;
        let command = self.env.run_command.clone().unwrap_or_default();
        let output = self.run_in_env(files, command, RUN_TIMEOUT).await?;
        self.save_attempt(AttemptKind::Run, None, output)
    }

    async fn check(&self, files: &ExerciseFiles, lang: UiLanguage) -> Result<()> {
        self.set_stage(OperationStage::Running, None);
        let CheckFiles { files, shadowed } = files.check_files()?;
        let command = self.env.test_command.clone().unwrap_or_default();
        let timeout = Duration::from_secs(u64::from(self.env.timeout_seconds));
        let mut output = self.run_in_env(files, command, timeout).await?;
        let passed = output.exit_code == Some(0) && !output.timed_out;
        if !shadowed.is_empty() {
            output.output = format!("{}\n{}", shadowed_notice(&shadowed, lang), output.output);
        }
        self.save_attempt(AttemptKind::Check, Some(passed), output)
    }

    /// Rehace la imagen con los archivos actuales del usuario y los tests
    /// ocultos encima (nunca la solución). Si la instalación falla, el
    /// motor conserva la imagen anterior y la salida se guarda como un
    /// intento `Run` fallido.
    async fn rebuild(&self, files: &ExerciseFiles) -> Result<()> {
        // Antes de descargar nada: una carpeta demasiado grande falla ya.
        let files = files.check_files()?.files;
        self.set_stage(OperationStage::PullingImage, None);
        let (operations, op_id) = (self.operations, self.op_id);
        self.runtime
            .ensure_image(&self.env.image, self.cancel, &|progress| {
                operations.set_stage(op_id, OperationStage::PullingImage, progress.percent);
            })
            .await?;
        self.set_stage(OperationStage::Installing, None);
        let built = self
            .runtime
            .build_env(
                BuildEnv {
                    base_image: self.env.image.clone(),
                    tag: self.tag.clone(),
                    workdir: self.env.workdir.clone(),
                    files,
                    install_command: self.env.install_command.clone(),
                    timeout: INSTALL_TIMEOUT,
                },
                self.cancel,
            )
            .await?;
        if built.exit_code == Some(0) && !built.timed_out {
            return self.store.with_tx(|conn| {
                not_cancelled(self.cancel)?;
                ExerciseRepo::set_env_ready_in(conn, self.exercise_id, true)
            });
        }
        self.save_attempt(AttemptKind::Run, Some(false), built)?;
        Err(Error::InvalidInput(INSTALL_FAILED.into()))
    }

    /// Ejecuta `command` en la imagen de entorno. Si la imagen ya no existe
    /// (p. ej. se limpió en Ajustes), el entorno deja de estar listo y el
    /// error pide reconstruirlo.
    async fn run_in_env(
        &self,
        files: Vec<RunFile>,
        command: String,
        timeout: Duration,
    ) -> Result<RunOutput> {
        let req = RunRequest {
            image: self.tag.clone(),
            workdir: self.env.workdir.clone(),
            files,
            command,
            timeout,
        };
        match self.runtime.run(req, self.cancel).await {
            Ok(output) => Ok(output),
            Err(RunnerError::ImageNotFound(_)) => {
                ExerciseRepo::set_env_ready(self.store, self.exercise_id, false)?;
                Err(Error::InvalidInput(IMAGE_MISSING.into()))
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Guarda el intento (y, si es un "Comprobar" que pasa, el ejercicio
    /// como superado) salvo que se haya cancelado. Un "Comprobar" con los
    /// tests en rojo puede, en la misma transacción, sugerir el ejercicio
    /// para repasar.
    fn save_attempt(&self, kind: AttemptKind, passed: Option<bool>, out: RunOutput) -> Result<()> {
        let failed_check = kind == AttemptKind::Check && passed == Some(false) && !out.timed_out;
        let attempt = NewAttempt {
            kind,
            passed,
            exit_code: out.exit_code,
            timed_out: out.timed_out,
            duration_ms: out.duration_ms,
            output: out.output,
        };
        self.store.with_tx(|conn| {
            not_cancelled(self.cancel)?;
            ExerciseRepo::add_attempt_in(conn, self.exercise_id, attempt)?;
            if failed_check {
                suggest_if_stuck_best_effort(conn, self.exercise_id);
            }
            Ok(())
        })
    }
}

/// Primera línea de la salida de "Comprobar" cuando los tests ocultos
/// tapan archivos del usuario, en el idioma del plan.
fn shadowed_notice(shadowed: &[String], lang: UiLanguage) -> String {
    let list = shadowed.join(", ");
    match lang {
        UiLanguage::Es => format!(
            "Aviso: los tests ocultos sustituyen a estos archivos tuyos (en tu carpeta no cambia nada): {list}"
        ),
        UiLanguage::En => format!(
            "Note: the hidden tests replace these files of yours (nothing changes in your folder): {list}"
        ),
    }
}
