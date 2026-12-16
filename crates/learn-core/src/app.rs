//! Fachada `App`: la API pública del núcleo. La capa de comandos de Tauri
//! solo delega en sus métodos.

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::Arc;

use futures::FutureExt;
use serde::{Deserialize, Serialize};
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use crate::ai::factory::build_provider;
use crate::ai::{AiProvider, ModelInfo, http_clients};
use crate::exercise_fs::{FileContent, FileNode, at_path};
use crate::exercises::{Exercise, ExerciseDetail, ExerciseRepo};
use crate::learn::{self, PlanStart, Regenerations};
use crate::learnings::{
    Direction, Learning, LearningDetail, LearningRepo, StartLearning, StartedLearning,
};
use crate::ops::{EventSink, NullSink, Operation, OperationKind, OperationTarget, Operations};
use crate::paths::AppPaths;
use crate::profile::{LearnerProfile, LearnerProfileInput, ProfileRepo};
use crate::quiz::{QuizRepo, QuizResult, QuizRound};
use crate::repos::{FileRead, Repo, RepoRepo};
use crate::review::{
    CardInput, Concept, ConceptKind, ConceptRepo, ConceptStatus, Grade, ReviewSummary, local_today,
};
use crate::review::{actions, cards};
use crate::runner::{ContainerRuntime, DockerReport, DockerRuntime, ImagesUsage};
use crate::secrets::SecretStore;
use crate::settings::{AiSettings, AppSettings, ProviderKind, SettingsRepo};
use crate::store::Store;
use crate::technologies::{TechRepo, TechStatus, Technology};
use crate::{Error, Result};
use uuid::Uuid;

/// Resultado de probar la conexión con el proveedor activo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionReport {
    /// El modelo efectivo de los ajustes está en la lista del proveedor.
    pub model_found: bool,
    pub models_count: usize,
}

/// Barata de clonar: todas las copias comparten el mismo estado, así que se
/// puede mover una copia a una tarea en segundo plano.
#[derive(Clone)]
pub struct App {
    inner: Arc<AppInner>,
}

struct AppInner {
    store: Store,
    secrets: Arc<dyn SecretStore>,
    http: crate::ai::HttpClients,
    operations: Operations,
    /// Planes con una regeneración esperando a la IA.
    regenerations: Regenerations,
    /// Tecnologías con un plan directo esperando a la IA (un segundo inicio
    /// pagaría otra petición para descartarla).
    direct_plans: Regenerations,
    /// Secciones con una propuesta de ejercicios esperando a la IA.
    proposals: learn::Proposals,
    /// Secciones con una propuesta de ronda de preguntas esperando a la IA.
    quiz_proposals: learn::Proposals,
    /// Motor de contenedores (Docker, o un doble en los tests).
    runtime: Arc<dyn ContainerRuntime>,
    /// `None` si el sistema no da una carpeta de datos: las operaciones de
    /// ejercicios fallan entonces (nunca se cae a una carpeta temporal).
    paths: Option<AppPaths>,
    /// Cuánto espera un borrado a que terminen las operaciones canceladas
    /// del ejercicio o del plan antes de quitar lo que dejan.
    delete_wait: std::sync::Mutex<std::time::Duration>,
    /// Gancho de los tests antes de guardar una preparación.
    #[cfg(any(test, feature = "test-util"))]
    prepare_commit_hook: std::sync::Mutex<Option<learn::CommitHook>>,
}

/// Error de las operaciones que necesitan la carpeta de datos cuando no la hay.
fn no_data_dir() -> Error {
    Error::Io("no se pudo determinar la carpeta de datos de la app".into())
}

impl App {
    /// `App` sin destino de eventos (se descartan).
    pub fn new(store: Store, secrets: Arc<dyn SecretStore>) -> App {
        App::with_events(store, secrets, Arc::new(NullSink))
    }

    /// `App` que emite los eventos de las operaciones a `sink`.
    pub fn with_events(
        store: Store,
        secrets: Arc<dyn SecretStore>,
        sink: Arc<dyn EventSink>,
    ) -> App {
        // `for_user` solo falla si el sistema no da un directorio de datos;
        // entonces la app funciona sin las operaciones de ejercicios, que
        // fallan con un error claro. Nunca se usa una carpeta temporal
        // compartida: ahí irían los tests ocultos y las soluciones.
        App::build(
            store,
            secrets,
            sink,
            Arc::new(DockerRuntime::connect()),
            AppPaths::for_user().ok(),
        )
    }

    /// `App` con el motor de contenedores y las rutas de datos dados (los
    /// tests usan un doble y una carpeta temporal; la app, las rutas con las
    /// que abrió la base).
    pub fn with_runtime(
        store: Store,
        secrets: Arc<dyn SecretStore>,
        sink: Arc<dyn EventSink>,
        runtime: Arc<dyn ContainerRuntime>,
        paths: AppPaths,
    ) -> App {
        App::build(store, secrets, sink, runtime, Some(paths))
    }

    fn build(
        store: Store,
        secrets: Arc<dyn SecretStore>,
        sink: Arc<dyn EventSink>,
        runtime: Arc<dyn ContainerRuntime>,
        paths: Option<AppPaths>,
    ) -> App {
        App {
            inner: Arc::new(AppInner {
                store,
                secrets,
                http: http_clients(),
                operations: Operations::new(sink),
                regenerations: Regenerations::default(),
                direct_plans: Regenerations::default(),
                proposals: learn::Proposals::exercises(),
                quiz_proposals: learn::Proposals::quiz(),
                runtime,
                paths,
                delete_wait: std::sync::Mutex::new(learn::DELETE_WAIT),
                #[cfg(any(test, feature = "test-util"))]
                prepare_commit_hook: std::sync::Mutex::new(None),
            }),
        }
    }

    pub(crate) fn runtime(&self) -> &Arc<dyn ContainerRuntime> {
        &self.inner.runtime
    }

    /// Solo tests: `hook(id de la operación)` se llama en cada preparación
    /// justo antes de la transacción final, con la carpeta del usuario ya
    /// escrita.
    #[cfg(any(test, feature = "test-util"))]
    pub fn set_prepare_commit_hook(&self, hook: impl Fn(Uuid) + Send + Sync + 'static) {
        *self.inner.prepare_commit_hook.lock().unwrap() = Some(Arc::new(hook));
    }

    /// Solo tests: cambia la espera de los borrados (10 s por defecto).
    #[cfg(any(test, feature = "test-util"))]
    pub fn set_delete_wait(&self, wait: std::time::Duration) {
        *self.inner.delete_wait.lock().unwrap() = wait;
    }

    fn delete_wait(&self) -> std::time::Duration {
        *self
            .inner
            .delete_wait
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// Las rutas de datos; `Error::Io` si el sistema no dio carpeta de datos.
    pub(crate) fn paths(&self) -> Result<&AppPaths> {
        self.inner.paths.as_ref().ok_or_else(no_data_dir)
    }

    /// Operaciones en curso y las terminadas hace menos de 10 minutos.
    pub fn operations(&self) -> Vec<Operation> {
        self.inner.operations.list()
    }

    pub fn cancel_operation(&self, id: Uuid) -> Result<()> {
        self.inner.operations.cancel(id)
    }

    /// Registra una operación y lanza su tarea (`task(id, token)`) en el
    /// runtime de tokio actual. Comprueba el runtime antes de registrar: fuera
    /// de él devuelve `Error::Internal` y no queda ninguna operación colgada
    /// en `Running`. Es el camino de todos los `start_*`.
    pub(crate) fn start_operation<F>(
        &self,
        kind: OperationKind,
        target: OperationTarget,
        task: impl FnOnce(Uuid, CancellationToken) -> F,
    ) -> Result<Uuid>
    where
        F: Future<Output = Result<()>> + Send + 'static,
    {
        let runtime = Handle::try_current().map_err(|_| {
            Error::Internal(
                "las operaciones en segundo plano deben lanzarse dentro del runtime de tokio"
                    .into(),
            )
        })?;
        let (id, cancel) = self.inner.operations.start_target(kind, target)?;
        self.spawn_operation(&runtime, id, task(id, cancel));
        Ok(id)
    }

    /// Ejecuta `fut` en `runtime` y termina la operación `id` con su
    /// resultado. Si `fut` entra en pánico, la operación acaba `Failed`
    /// (nunca se queda `Running`).
    pub(crate) fn spawn_operation<F>(
        &self,
        runtime: &Handle,
        id: Uuid,
        fut: F,
    ) -> tokio::task::JoinHandle<()>
    where
        F: Future<Output = Result<()>> + Send + 'static,
    {
        let app = self.clone();
        runtime.spawn(async move {
            let result = AssertUnwindSafe(fut)
                .catch_unwind()
                .await
                .unwrap_or_else(|panic| Err(Error::Internal(panic_message(panic.as_ref()))));
            app.inner.operations.finish(id, result);
        })
    }

    pub fn settings(&self) -> Result<AppSettings> {
        SettingsRepo::load(&self.inner.store)
    }

    /// Guarda los ajustes. Una carpeta de trabajo en blanco se guarda como
    /// `None` (la de por defecto); si no, tras expandir `~` debe ser absoluta,
    /// no ser la raíz, la carpeta personal en sí ni estar dentro de la
    /// carpeta de datos de la app, y existir o poder crearse (se crea). Si no
    /// vale es `InvalidInput` y no se guarda nada. Solo se valida (y se
    /// crea) si cambia respecto a la guardada. Los ejercicios ya preparados
    /// conservan su carpeta.
    pub fn save_settings(&self, settings: AppSettings) -> Result<()> {
        let data_dir = self.inner.paths.as_ref().map(|p| p.data_dir.as_path());
        let stored = SettingsRepo::load(&self.inner.store)?;
        SettingsRepo::save(&self.inner.store, &settings.validated(&stored, data_dir)?)
    }

    pub fn profile(&self) -> Result<Option<LearnerProfile>> {
        ProfileRepo::current(&self.inner.store)
    }

    pub fn save_profile(&self, input: LearnerProfileInput) -> Result<LearnerProfile> {
        ProfileRepo::save(&self.inner.store, input)
    }

    /// Guarda la key (recortada) en el llavero. Ollama no usa key.
    pub fn set_api_key(&self, kind: ProviderKind, key: String) -> Result<()> {
        if kind == ProviderKind::Ollama {
            return Err(Error::InvalidInput("Ollama no usa API key".into()));
        }
        let key = key.trim();
        if key.is_empty() {
            return Err(Error::InvalidInput("la API key está vacía".into()));
        }
        self.inner.secrets.set(kind.id(), key)
    }

    pub fn has_api_key(&self, kind: ProviderKind) -> Result<bool> {
        if kind == ProviderKind::Ollama {
            return Ok(false);
        }
        Ok(self.inner.secrets.get(kind.id())?.is_some())
    }

    pub fn delete_api_key(&self, kind: ProviderKind) -> Result<()> {
        if kind == ProviderKind::Ollama {
            return Ok(());
        }
        self.inner.secrets.delete(kind.id())
    }

    /// Modelos del proveedor descrito por `ai` (los valores del formulario,
    /// aún sin guardar). `api_key`, si trae algo, se usa sin guardarla; si
    /// no, se lee la key del llavero. No modifica nada.
    pub async fn list_models(
        &self,
        ai: AiSettings,
        api_key: Option<String>,
    ) -> Result<Vec<ModelInfo>> {
        let provider = self.provider(&ai, api_key.as_deref())?;
        Ok(provider.list_models().await?)
    }

    /// Lista los modelos del proveedor descrito por `ai` y comprueba si está
    /// el modelo efectivo. No gasta tokens ni guarda nada; `api_key` se trata
    /// igual que en [`App::list_models`].
    pub async fn test_connection(
        &self,
        ai: AiSettings,
        api_key: Option<String>,
    ) -> Result<ConnectionReport> {
        let provider = self.provider(&ai, api_key.as_deref())?;
        let models = provider.list_models().await?;
        let model = ai.effective_model();
        Ok(ConnectionReport {
            model_found: model.is_some_and(|m| models.iter().any(|info| info.id == m)),
            models_count: models.len(),
        })
    }

    pub fn add_repo(&self, path: String) -> Result<Repo> {
        RepoRepo::add(&self.inner.store, Path::new(&path))
    }

    pub fn repos(&self) -> Result<Vec<Repo>> {
        RepoRepo::list(&self.inner.store)
    }

    pub fn repo(&self, id: Uuid) -> Result<Repo> {
        RepoRepo::get(&self.inner.store, id)
    }

    /// Borra el repo con sus tecnologías y lecturas (sus planes se quedan,
    /// sin repo) y después cancela sus operaciones en curso: una tarea que
    /// vuelva a leer el repo al arrancar ya no lo encuentra.
    pub fn remove_repo(&self, id: Uuid) -> Result<()> {
        RepoRepo::remove(&self.inner.store, id)?;
        learn::cancel_repo_operations(&self.inner.operations, id);
        Ok(())
    }

    pub fn grant_repo_permission(&self, id: Uuid) -> Result<Repo> {
        RepoRepo::grant_permission(&self.inner.store, id)
    }

    /// Retira el permiso y cancela las operaciones en curso del repo.
    pub fn revoke_repo_permission(&self, id: Uuid) -> Result<Repo> {
        let repo = RepoRepo::revoke_permission(&self.inner.store, id)?;
        learn::cancel_repo_operations(&self.inner.operations, id);
        Ok(repo)
    }

    /// Guarda las exclusiones del usuario; un patrón no válido es
    /// `InvalidInput` y no se guarda nada.
    pub fn set_repo_exclusions(&self, id: Uuid, exclusions: Vec<String>) -> Result<Repo> {
        RepoRepo::set_exclusions(&self.inner.store, id, exclusions)
    }

    pub fn repo_reads(&self, id: Uuid) -> Result<Vec<FileRead>> {
        RepoRepo::reads(&self.inner.store, id)
    }

    pub fn technologies(&self, repo_id: Uuid) -> Result<Vec<Technology>> {
        TechRepo::list(&self.inner.store, repo_id)
    }

    pub fn add_keyword(&self, repo_id: Uuid, name: String) -> Result<Technology> {
        TechRepo::add_keyword(&self.inner.store, repo_id, name)
    }

    pub fn set_technology_status(&self, id: Uuid, status: TechStatus) -> Result<Technology> {
        TechRepo::set_status(&self.inner.store, id, status)
    }

    /// Lanza la detección de tecnologías del repo en segundo plano y devuelve
    /// el id de la operación. Los fallos previos (repo, permiso, modelo, key)
    /// salen aquí, sin crear la operación.
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo), es decir,
    /// desde un comando asíncrono de Tauri; fuera de él devuelve
    /// `Error::Internal` sin registrar nada.
    pub fn start_detection(&self, repo_id: Uuid) -> Result<Uuid> {
        let inner = &self.inner;
        let job = learn::prepare_detection(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            repo_id,
        )?;
        let app = self.clone();
        let target = OperationTarget {
            repo_id: Some(repo_id),
            ..OperationTarget::default()
        };
        self.start_operation(
            OperationKind::Detect,
            target,
            move |id, cancel| async move {
                let inner = &app.inner;
                learn::run_detection(&inner.store, &inner.operations, id, &cancel, job).await
            },
        )
    }

    /// Empieza un plan de una tecnología del repo o de una palabra clave
    /// (exactamente una de las dos):
    /// - una tecnología que ya tiene plan devuelve ese plan, y una con
    ///   exploración en curso devuelve esa operación, sin pedir nada a la IA;
    /// - una palabra clave, o una tecnología de un repo sin permiso vigente,
    ///   crea un plan directo: espera a la IA y devuelve el plan;
    /// - una tecnología de un repo con permiso lanza una exploración enfocada
    ///   (operación `Explore`) y devuelve su id; el plan llega con la
    ///   operación terminada (`learningId`).
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo).
    pub async fn start_learning(&self, req: StartLearning) -> Result<StartedLearning> {
        let inner = &self.inner;
        let start = learn::prepare_learning(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            &inner.operations,
            req,
        )?;
        match start {
            PlanStart::Ready(started) => Ok(started),
            PlanStart::Direct(job) => Ok(StartedLearning {
                learning_id: Some(
                    learn::create_direct_plan(&inner.store, &inner.direct_plans, job).await?,
                ),
                operation_id: None,
            }),
            PlanStart::Focused(job) => {
                let technology_id = job.technology_id();
                let target = job.target();
                let app = self.clone();
                let started = self.start_operation(
                    OperationKind::Explore,
                    target,
                    move |id, cancel| async move {
                        let inner = &app.inner;
                        learn::run_focused_plan(&inner.store, &inner.operations, id, &cancel, job)
                            .await
                    },
                );
                // Otra llamada pudo registrar la misma exploración después de
                // la comprobación: se devuelve esa.
                let operation_id = match started {
                    Ok(id) => id,
                    Err(err) => inner
                        .operations
                        .running_for_technology(OperationKind::Explore, technology_id)
                        .ok_or(err)?,
                };
                Ok(StartedLearning {
                    learning_id: None,
                    operation_id: Some(operation_id),
                })
            }
        }
    }

    /// Los planes, del de actividad más reciente al más antiguo.
    pub fn learnings(&self) -> Result<Vec<Learning>> {
        LearningRepo::list(&self.inner.store)
    }

    /// El plan con sus secciones, ejercicios, uso y las secciones que
    /// esperan una propuesta de ejercicios.
    pub fn learning(&self, id: Uuid) -> Result<LearningDetail> {
        self.with_proposing(LearningRepo::detail(&self.inner.store, id))
    }

    /// Rellena `proposing_section_ids` y `quiz_proposing_section_ids`, que no está en la base de datos.
    fn with_proposing(&self, detail: Result<LearningDetail>) -> Result<LearningDetail> {
        let mut detail = detail?;
        detail.proposing_section_ids = self.inner.proposals.sections_of(detail.learning.id);
        detail.quiz_proposing_section_ids =
            self.inner.quiz_proposals.sections_of(detail.learning.id);
        Ok(detail)
    }

    /// Borra el plan con sus secciones y sus ejercicios: cancela sus
    /// operaciones en curso, borra las filas y después las carpetas internas
    /// y las imágenes de entorno de sus ejercicios (sin Docker, sigue
    /// adelante). Las carpetas de trabajo del usuario no se tocan.
    pub async fn delete_learning(&self, id: Uuid) -> Result<()> {
        let inner = &self.inner;
        learn::delete_learning(
            &inner.store,
            &inner.operations,
            self.runtime().as_ref(),
            inner.paths.as_ref(),
            id,
            self.delete_wait(),
        )
        .await
    }

    pub fn set_section_done(&self, section_id: Uuid, done: bool) -> Result<LearningDetail> {
        self.with_proposing(LearningRepo::set_section_done(
            &self.inner.store,
            section_id,
            done,
        ))
    }

    pub fn set_section_code_exercises(&self, section_id: Uuid, on: bool) -> Result<LearningDetail> {
        self.with_proposing(LearningRepo::set_section_code_exercises(
            &self.inner.store,
            section_id,
            on,
        ))
    }

    pub fn move_section(&self, section_id: Uuid, direction: Direction) -> Result<LearningDetail> {
        self.with_proposing(LearningRepo::move_section(
            &self.inner.store,
            section_id,
            direction,
        ))
    }

    /// Quita la sección (sus ejercicios se quedan, sin sección); quitar la
    /// última que queda es `InvalidInput`.
    pub fn remove_section(&self, section_id: Uuid) -> Result<LearningDetail> {
        self.with_proposing(LearningRepo::remove_section(&self.inner.store, section_id))
    }

    /// Pide un plan directo nuevo (con las notas del repo guardadas, si las
    /// hay, sin volver a explorar) y sustituye las secciones. Espera a la IA;
    /// si falla, las secciones anteriores se conservan, y los ejercicios se
    /// quedan siempre (sin sección si la suya desaparece). Se niega
    /// (`InvalidInput`) si el plan tiene una exploración, una sección, otra
    /// regeneración o una operación de ejercicio en curso; mientras espera,
    /// el plan no admite exploraciones, secciones ni preparar ejercicios.
    pub async fn regenerate_plan(&self, learning_id: Uuid) -> Result<LearningDetail> {
        let inner = &self.inner;
        let detail = learn::regenerate_plan(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            &inner.operations,
            &inner.regenerations,
            learning_id,
        )
        .await;
        self.with_proposing(detail)
    }

    /// Pide a la IA tres ejercicios de dificultad creciente para la sección
    /// (que debe tener contenido) y los guarda a continuación de los que ya
    /// tenga. Espera a la IA, sin operación en segundo plano. Se niega
    /// (`InvalidInput`) sin contenido, o si el plan se está regenerando o
    /// explorando. Si la IA no devuelve ningún ejercicio utilizable es
    /// `InvalidResponse`; si devuelve más de tres, se guardan los tres primeros.
    pub async fn propose_exercises(&self, section_id: Uuid) -> Result<Vec<Exercise>> {
        let inner = &self.inner;
        learn::propose_exercises(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            &inner.operations,
            &inner.regenerations,
            &inner.proposals,
            section_id,
        )
        .await
    }

    /// Pide a la IA una ronda de cinco preguntas de decisión sobre la sección
    /// (que debe tener contenido) y la guarda como la ronda más reciente.
    /// Espera a la IA, sin operación en segundo plano. Se niega
    /// (`InvalidInput`) sin contenido, si el plan se está regenerando o
    /// explorando, o si ya se prepara una ronda para la sección. Las preguntas
    /// mal formadas se descartan; si no queda ninguna válida es
    /// `InvalidResponse` y no se guarda nada.
    pub async fn propose_quiz(&self, section_id: Uuid) -> Result<QuizRound> {
        let inner = &self.inner;
        learn::propose_quiz(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            &inner.operations,
            &inner.regenerations,
            &inner.quiz_proposals,
            section_id,
        )
        .await
    }

    /// Genera (o vuelve a generar) el contenido de la sección en una
    /// operación `Section` en segundo plano y devuelve su id. Cada fragmento
    /// llega como evento `SectionDelta`; el contenido completo se guarda al
    /// terminar bien, y hasta entonces se conserva el anterior (si falla o se
    /// cancela, no cambia nada). Los fallos previos (sección, modelo, key)
    /// salen aquí sin crear la operación; con el plan explorándose o
    /// regenerándose, o con otra generación de la misma sección en curso, es
    /// `InvalidInput`.
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo), es decir,
    /// desde un comando asíncrono de Tauri; fuera de él devuelve
    /// `Error::Internal` sin registrar nada.
    pub fn start_section(&self, section_id: Uuid) -> Result<Uuid> {
        let inner = &self.inner;
        let job = learn::prepare_section(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            &inner.operations,
            &inner.regenerations,
            section_id,
        )?;
        let target = job.target();
        let app = self.clone();
        self.start_operation(
            OperationKind::Section,
            target,
            move |id, cancel| async move {
                let inner = &app.inner;
                learn::run_section(&inner.store, &inner.operations, id, &cancel, job).await
            },
        )
    }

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
            self.paths()?,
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
            self.paths()?,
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
            self.paths()?,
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
        learn::with_exercise_files(&self.inner.store, self.paths()?, id, action)
    }

    /// "Ver solución": copia la solución de referencia a `_solucion/` en la
    /// carpeta del ejercicio y lo marca. Exige un ejercicio preparado con
    /// solución; repetirlo vuelve a copiarla.
    pub fn reveal_solution(&self, id: Uuid) -> Result<Exercise> {
        learn::reveal_solution(&self.inner.store, self.paths()?, id)
    }

    /// "Restablecer archivos": mueve lo del usuario a `_copia-<fecha>/`,
    /// vuelve a poner el código de partida y devuelve el nombre de la copia.
    /// Si la carpeta ya no está (el usuario la movió o la borró), la vuelve a
    /// crear con el código de partida y devuelve `None`. `InvalidInput`
    /// mientras el ejercicio se prepara, se ejecuta o se comprueba.
    pub fn reset_exercise(&self, id: Uuid) -> Result<Option<String>> {
        learn::reset_exercise(&self.inner.store, &self.inner.operations, self.paths()?, id)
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
            inner.paths.as_ref(),
            id,
            self.delete_wait(),
        )
        .await
    }

    /// "Me cuesta" en una lección: un concepto teórico activo, para hoy, por
    /// cada nombre (sin espacios alrededor; vacíos y repetidos fuera), con la
    /// nota. Sin nombres, el nombre es la nota cortada a 80 caracteres; sin
    /// nombres ni nota, `InvalidInput`. Un teórico activo del plan con el
    /// mismo nombre (sin distinguir mayúsculas) no se duplica: gana la nota
    /// si es nueva. Devuelve los conceptos afectados.
    ///
    /// Lanza [`App::start_concept_cards`] para cada concepto creado; si no
    /// se puede (sin IA, sin key, fuera del runtime de tokio), se ignora y
    /// el concepto queda sin tarjetas.
    pub fn add_section_concepts(
        &self,
        section_id: Uuid,
        names: Vec<String>,
        note: Option<String>,
    ) -> Result<Vec<Concept>> {
        let (concepts, created) =
            actions::add_section_concepts(&self.inner.store, section_id, names, note)?;
        for concept in &concepts {
            if created.contains(&concept.id) {
                self.launch_cards(concept);
            }
        }
        Ok(concepts)
    }

    /// Lanza las tarjetas de un concepto que acaba de crearse o activarse,
    /// si es teórico, está activo y no tiene ninguna. Si no se puede lanzar
    /// se ignora: el concepto queda sin tarjetas y se ofrece generarlas.
    fn launch_cards(&self, concept: &Concept) {
        if concept.kind == ConceptKind::Theory
            && concept.status == ConceptStatus::Active
            && concept.cards.is_empty()
        {
            let _ = self.start_concept_cards(concept.id);
        }
    }

    /// Tarjetas de un concepto teórico activo (`InvalidInput` si no lo es)
    /// escritas por la IA, en una operación `Cards` en segundo plano; con
    /// otra en curso para el mismo concepto, `InvalidInput`. Sin modelo o
    /// key falla como las demás operaciones, sin crear la operación. Las
    /// tarjetas que tuviera solo se sustituyen si la IA escribe al menos una
    /// válida.
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo); fuera de
    /// él devuelve `Error::Internal` sin registrar nada.
    pub fn start_concept_cards(&self, id: Uuid) -> Result<Uuid> {
        let inner = &self.inner;
        let job =
            cards::prepare_cards(&inner.store, inner.secrets.as_ref(), inner.http.clone(), id)?;
        let target = job.target();
        let app = self.clone();
        self.start_operation(OperationKind::Cards, target, move |id, cancel| async move {
            let inner = &app.inner;
            cards::run_cards(&inner.store, &inner.operations, id, &cancel, job).await
        })
    }

    /// "Me cuesta" en un ejercicio preparado (`InvalidInput` si no): un
    /// concepto práctico activo para hoy. Si ya tiene uno, lo activa si
    /// estaba sugerido o descartado y lo devuelve.
    pub fn add_exercise_concept(&self, exercise_id: Uuid) -> Result<Concept> {
        actions::add_exercise_concept(&self.inner.store, exercise_id)
    }

    /// Acepta una sugerencia o recupera un descartado: activo, caja 0, hoy.
    /// Si así se activa un teórico sin tarjetas, lanza sus tarjetas como
    /// [`App::add_section_concepts`].
    pub fn accept_concept(&self, id: Uuid) -> Result<Concept> {
        let (concept, activated) = actions::accept_concept(&self.inner.store, id)?;
        if activated {
            self.launch_cards(&concept);
        }
        Ok(concept)
    }

    /// Descarta una sugerencia (no se vuelve a sugerir). Un activo no se
    /// descarta: `InvalidInput`.
    pub fn dismiss_concept(&self, id: Uuid) -> Result<Concept> {
        actions::dismiss_concept(&self.inner.store, id)
    }

    /// Cambia el nombre (no vacío) y la nota (vacía la quita).
    pub fn update_concept(&self, id: Uuid, name: String, note: Option<String>) -> Result<Concept> {
        actions::update_concept(&self.inner.store, id, name, note)
    }

    /// Sustituye las tarjetas de un concepto teórico (como mucho 3, con
    /// pregunta y respuesta).
    /// La edición a mano gana: cancela la generación de tarjetas en curso
    /// del concepto, que acaba `Cancelled` sin tocar lo guardado.
    pub fn set_concept_cards(&self, id: Uuid, cards: Vec<CardInput>) -> Result<Concept> {
        let operations = &self.inner.operations;
        actions::set_concept_cards(&self.inner.store, id, cards, || {
            learn::cancel_concept_operations(operations, id)
        })
    }

    /// Borra el concepto con sus tarjetas y su historial, tras cancelar la
    /// generación de tarjetas en curso, si la hay.
    pub fn delete_concept(&self, id: Uuid) -> Result<()> {
        learn::cancel_concept_operations(&self.inner.operations, id);
        actions::delete_concept(&self.inner.store, id)
    }

    /// Vuelve a empezar un concepto activo: caja 0, para hoy.
    pub fn restart_concept(&self, id: Uuid) -> Result<Concept> {
        actions::restart_concept(&self.inner.store, id)
    }

    /// Califica el repaso de un concepto activo (`InvalidInput` si no lo
    /// está): nueva caja y fecha desde hoy (fecha local), historial y fin
    /// del repaso práctico en curso.
    pub fn grade_concept(&self, id: Uuid, grade: Grade) -> Result<Concept> {
        actions::grade_concept(&self.inner.store, id, grade)
    }

    /// "Rehacer ejercicio" de un concepto práctico activo: exactamente
    /// [`App::reset_exercise`] sobre su ejercicio (mismos errores) y, si va
    /// bien, guarda la hora de inicio del repaso. Devuelve lo mismo que
    /// `reset_exercise`.
    pub fn begin_practice_review(&self, id: Uuid) -> Result<Option<String>> {
        let inner = &self.inner;
        let paths = self.paths()?;
        actions::begin_practice_review(&inner.store, id, |exercise_id| {
            learn::reset_exercise(&inner.store, &inner.operations, paths, exercise_id)
        })
    }

    /// Las rondas de preguntas de la sección, la más reciente primero.
    pub fn quiz_rounds(&self, section_id: Uuid) -> Result<Vec<QuizRound>> {
        QuizRepo::rounds(&self.inner.store, section_id)
    }

    /// Corrige una ronda con una respuesta por pregunta, guarda el intento y
    /// sugiere a Repasar el concepto de cada pregunta fallada.
    pub fn finish_quiz(&self, round_id: Uuid, answers: Vec<u32>) -> Result<QuizResult> {
        QuizRepo::finish(&self.inner.store, round_id, answers)
    }

    /// Todos los conceptos (también sugeridos y descartados), por plan y
    /// nombre.
    pub fn concepts(&self) -> Result<Vec<Concept>> {
        self.inner.store.with_tx(ConceptRepo::list_in)
    }

    /// Los activos que tocan hoy (fecha local) o antes, por fecha y plan.
    pub fn due_concepts(&self) -> Result<Vec<Concept>> {
        let today = local_today();
        self.inner
            .store
            .with_tx(|conn| ConceptRepo::due_in(conn, today))
    }

    /// Cuántos tocan hoy y cuántas sugerencias esperan.
    pub fn review_summary(&self) -> Result<ReviewSummary> {
        let today = local_today();
        self.inner
            .store
            .with_tx(|conn| ConceptRepo::summary_in(conn, today))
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

    /// Pide cancelar todas las operaciones en curso (al cerrar la app). No
    /// espera a que terminen.
    pub fn cancel_all_operations(&self) {
        learn::cancel_all_operations(&self.inner.operations);
    }

    /// Al cerrar la app: cancela todas las operaciones, espera un poco a que
    /// limpien lo suyo y elimina los contenedores que queden. Nunca tarda
    /// más de `max_wait` (con Docker colgado, se rinde) y devuelve cuántos
    /// contenedores eliminó el barrido (0 si no llegó a terminar o no hay
    /// Docker).
    pub async fn shutdown(&self, max_wait: std::time::Duration) -> u32 {
        let deadline = tokio::time::Instant::now() + max_wait;
        self.cancel_all_operations();
        // Las tareas canceladas quitan sus contenedores; se les da hasta la
        // mitad del tiempo antes de barrer.
        let settle = tokio::time::Instant::now() + max_wait / 2;
        while tokio::time::Instant::now() < settle
            && self
                .operations()
                .iter()
                .any(|op| op.status == crate::ops::OperationStatus::Running)
        {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        tokio::time::timeout_at(deadline, self.sweep_containers())
            .await
            .unwrap_or(0)
    }

    /// Vuelve a explorar el repo del plan (exige permiso vigente) en una
    /// operación `Explore` que, al terminar, sustituye las notas y las
    /// secciones (los ejercicios se quedan, sin sección). Devuelve el id de
    /// la operación. Con una regeneración del plan o una operación de un
    /// ejercicio suyo en curso es `InvalidInput`.
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo); fuera de
    /// él devuelve `Error::Internal` sin registrar nada.
    pub fn reexplore_learning(&self, learning_id: Uuid) -> Result<Uuid> {
        let inner = &self.inner;
        inner.regenerations.require_idle(learning_id)?;
        learn::require_no_exercise_operation(&inner.operations, learning_id)?;
        let job = learn::prepare_reexploration(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            learning_id,
        )?;
        let target = job.target();
        let app = self.clone();
        self.start_operation(
            OperationKind::Explore,
            target,
            move |id, cancel| async move {
                let inner = &app.inner;
                learn::run_reexploration(&inner.store, &inner.operations, id, &cancel, job).await
            },
        )
    }

    fn provider(&self, ai: &AiSettings, api_key: Option<&str>) -> Result<Box<dyn AiProvider>> {
        build_provider(
            ai,
            api_key,
            self.inner.secrets.as_ref(),
            self.inner.http.clone(),
        )
    }
}

/// Texto del pánico de una tarea, si es una cadena.
fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    let detail = panic
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned());
    match detail {
        Some(detail) => format!("la tarea terminó de forma inesperada: {detail}"),
        None => "la tarea terminó de forma inesperada".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::{OperationKind, OperationStatus};
    use crate::secrets::MemorySecretStore;

    fn app() -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("app.db")).unwrap();
        let app = App::new(store, Arc::new(MemorySecretStore::default()));
        (dir, app)
    }

    fn start(app: &App) -> Uuid {
        let (id, _) = app
            .inner
            .operations
            .start(OperationKind::Detect, Some(Uuid::new_v4()), None, None)
            .unwrap();
        id
    }

    fn status(app: &App, id: Uuid) -> OperationStatus {
        app.inner.operations.get(id).unwrap().status
    }

    #[test]
    fn start_operation_outside_runtime_registers_nothing() {
        let (_dir, app) = app();
        let result = app.start_operation(
            OperationKind::Detect,
            OperationTarget::default(),
            |_, _| async { Ok(()) },
        );
        assert!(matches!(result, Err(Error::Internal(_))), "{result:?}");
        assert!(app.operations().is_empty());
    }

    /// Sin carpeta de datos no hay ruta de reserva: los datos de los
    /// ejercicios (tests ocultos, soluciones) nunca van a una carpeta
    /// temporal compartida.
    #[test]
    fn missing_data_dir_is_a_clear_io_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("app.db")).unwrap();
        let app = App::build(
            store,
            Arc::new(MemorySecretStore::default()),
            Arc::new(NullSink),
            Arc::new(crate::runner::FakeRuntime::new()),
            None,
        );
        let err = app.paths().unwrap_err();
        assert!(matches!(err, Error::Io(_)), "{err:?}");
        assert!(
            err.to_string()
                .contains("no se pudo determinar la carpeta de datos de la app"),
            "{err}"
        );
    }

    #[tokio::test]
    async fn start_exercise_without_data_dir_fails_before_anything() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("app.db")).unwrap();
        let runtime = Arc::new(crate::runner::FakeRuntime::new());
        let app = App::build(
            store,
            Arc::new(MemorySecretStore::default()),
            Arc::new(NullSink),
            runtime.clone(),
            None,
        );
        let err = app.start_exercise(Uuid::new_v4()).await.unwrap_err();
        assert!(matches!(err, Error::Io(_)), "{err:?}");
        assert!(app.operations().is_empty());
        assert!(runtime.calls().is_empty());
    }

    #[tokio::test]
    async fn start_operation_runs_the_task() {
        let (_dir, app) = app();
        let (tx, rx) = tokio::sync::oneshot::channel();
        let id = app
            .start_operation(
                OperationKind::Detect,
                OperationTarget::default(),
                move |id, _| async move {
                    tx.send(id).unwrap();
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(rx.await.unwrap(), id);
    }

    #[tokio::test]
    async fn spawned_operation_success_is_done() {
        let (_dir, app) = app();
        let id = start(&app);
        app.spawn_operation(&Handle::current(), id, async { Ok(()) })
            .await
            .unwrap();
        assert_eq!(status(&app, id), OperationStatus::Done);
    }

    #[tokio::test]
    async fn spawned_operation_error_is_failed() {
        let (_dir, app) = app();
        let id = start(&app);
        app.spawn_operation(&Handle::current(), id, async {
            Err(Error::Ai(crate::ai::AiError::Auth))
        })
        .await
        .unwrap();
        let op = app.inner.operations.get(id).unwrap();
        assert_eq!(op.status, OperationStatus::Failed);
        assert_eq!(op.error.unwrap().kind, "ai.auth");
    }

    #[tokio::test]
    async fn spawned_operation_panic_is_failed() {
        let (_dir, app) = app();
        let id = start(&app);
        app.spawn_operation(&Handle::current(), id, async {
            if true {
                panic!("boom");
            }
            Ok(())
        })
        .await
        .unwrap();
        let op = app.inner.operations.get(id).unwrap();
        assert_eq!(op.status, OperationStatus::Failed);
        let error = op.error.unwrap();
        assert_eq!(error.kind, "internal");
        assert!(error.message.contains("boom"), "{}", error.message);
    }

    /// Cuando la cancelación llega a la tarea, el repo ya está borrado: una
    /// tarea que lo vuelva a leer al despertar ve `NotFound`. La tarea espera
    /// en un hilo propio, sin ceder, para despertar en cuanto se cancela.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn remove_repo_deletes_before_cancelling() {
        let (dir, app) = app();
        let repo = app
            .add_repo(dir.path().to_string_lossy().into_owned())
            .unwrap();
        let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
        let (seen_tx, seen_rx) = tokio::sync::oneshot::channel();
        let task_app = app.clone();
        let target = OperationTarget {
            repo_id: Some(repo.id),
            ..OperationTarget::default()
        };
        app.start_operation(
            OperationKind::Explore,
            target,
            move |_, cancel| async move {
                let seen = tokio::task::spawn_blocking(move || {
                    // Con un tope: si la cancelación no llega, el test falla
                    // en vez de colgarse.
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
                    ready_tx.send(()).unwrap();
                    while !cancel.is_cancelled() {
                        assert!(
                            std::time::Instant::now() < deadline,
                            "la cancelación no llegó a tiempo"
                        );
                        std::hint::spin_loop();
                    }
                    RepoRepo::get(&task_app.inner.store, repo.id)
                })
                .await
                .unwrap();
                seen_tx.send(seen.map(|_| ())).unwrap();
                Err(Error::Cancelled)
            },
        )
        .unwrap();
        ready_rx.await.unwrap();

        app.remove_repo(repo.id).unwrap();

        let seen = seen_rx.await.unwrap();
        assert!(matches!(seen, Err(Error::NotFound(_))), "{seen:?}");
    }

    #[tokio::test]
    async fn cancel_operation_reaches_running_task() {
        let (_dir, app) = app();
        let (id, token) = app
            .inner
            .operations
            .start(OperationKind::Explore, Some(Uuid::new_v4()), None, None)
            .unwrap();
        let handle = app.spawn_operation(&Handle::current(), id, async move {
            token.cancelled().await;
            Err(Error::Cancelled)
        });
        assert_eq!(app.operations()[0].status, OperationStatus::Running);
        app.cancel_operation(id).unwrap();
        handle.await.unwrap();
        assert_eq!(status(&app, id), OperationStatus::Cancelled);
    }
}
