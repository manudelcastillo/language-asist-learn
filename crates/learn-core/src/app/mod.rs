//! Fachada `App`: la API pública del núcleo. La capa de comandos de Tauri
//! solo delega en sus métodos.

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use futures::FutureExt;
use serde::{Deserialize, Serialize};
use tokio::runtime::Handle;
use tokio_util::sync::CancellationToken;

use crate::ai::http_clients;
use crate::learn::{self, Regenerations};
use crate::ops::{EventSink, Operation, OperationKind, OperationTarget, Operations};
use crate::paths::AppPaths;
use crate::runner::ContainerRuntime;
use crate::secrets::SecretStore;
use crate::store::Store;
use crate::{Error, Result};
use uuid::Uuid;

mod exercises;
mod plans;
mod repos;
mod review;
mod settings;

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
    paths: AppPaths,
    /// Cuánto espera un borrado a que terminen las operaciones canceladas
    /// del ejercicio o del plan antes de quitar lo que dejan.
    delete_wait: std::sync::Mutex<std::time::Duration>,
    /// Gancho de los tests antes de guardar una preparación.
    #[cfg(any(test, feature = "test-util"))]
    prepare_commit_hook: std::sync::Mutex<Option<learn::CommitHook>>,
}

impl App {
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

    pub(crate) fn paths(&self) -> &AppPaths {
        &self.inner.paths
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
    use crate::ops::{NullSink, OperationKind, OperationStatus};
    use crate::repos::RepoRepo;
    use crate::secrets::MemorySecretStore;

    fn app() -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("app.db")).unwrap();
        let app = App::with_runtime(
            store,
            Arc::new(MemorySecretStore::default()),
            Arc::new(NullSink),
            Arc::new(crate::runner::FakeRuntime::new()),
            AppPaths::at(dir.path().to_path_buf()),
        );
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
