//! Fachada `App`: la API pública del núcleo. La capa de comandos de Tauri
//! solo delega en sus métodos.

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::Arc;

use futures::FutureExt;
use serde::{Deserialize, Serialize};

use crate::ai::factory::build_provider;
use crate::ai::{AiProvider, ModelInfo, http_client};
use crate::learn;
use crate::ops::{EventSink, NullSink, Operation, OperationKind, Operations};
use crate::profile::{LearnerProfile, LearnerProfileInput, ProfileRepo};
use crate::repos::{FileRead, Repo, RepoRepo};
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
    http: reqwest::Client,
    operations: Operations,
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
        App {
            inner: Arc::new(AppInner {
                store,
                secrets,
                http: http_client(),
                operations: Operations::new(sink),
            }),
        }
    }

    /// Operaciones en curso y las terminadas hace menos de 10 minutos.
    pub fn operations(&self) -> Vec<Operation> {
        self.inner.operations.list()
    }

    pub fn cancel_operation(&self, id: Uuid) -> Result<()> {
        self.inner.operations.cancel(id)
    }

    /// Ejecuta `fut` en el runtime de tokio actual y termina la operación `id`
    /// con su resultado. Si `fut` entra en pánico, la operación acaba
    /// `Failed` (nunca se queda `Running`). Debe llamarse dentro de un
    /// runtime de tokio.
    pub(crate) fn spawn_operation<F>(&self, id: Uuid, fut: F) -> tokio::task::JoinHandle<()>
    where
        F: Future<Output = Result<()>> + Send + 'static,
    {
        let app = self.clone();
        tokio::spawn(async move {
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

    pub fn save_settings(&self, settings: AppSettings) -> Result<()> {
        SettingsRepo::save(&self.inner.store, &settings)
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

    /// Cancela las operaciones en curso del repo y lo borra con sus
    /// tecnologías y lecturas.
    pub fn remove_repo(&self, id: Uuid) -> Result<()> {
        learn::cancel_repo_operations(&self.inner.operations, id);
        RepoRepo::remove(&self.inner.store, id)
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
    /// salen aquí, sin crear la operación. Debe llamarse dentro de un runtime
    /// de tokio multihilo.
    pub fn start_detection(&self, repo_id: Uuid) -> Result<Uuid> {
        let inner = &self.inner;
        let job = learn::prepare_detection(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            repo_id,
        )?;
        let (id, cancel) =
            inner
                .operations
                .start(OperationKind::Detect, Some(repo_id), None, None)?;
        let app = self.clone();
        self.spawn_operation(id, async move {
            let inner = &app.inner;
            learn::run_detection(&inner.store, &inner.operations, id, &cancel, job).await
        });
        Ok(id)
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

    #[tokio::test]
    async fn spawned_operation_success_is_done() {
        let (_dir, app) = app();
        let id = start(&app);
        app.spawn_operation(id, async { Ok(()) }).await.unwrap();
        assert_eq!(status(&app, id), OperationStatus::Done);
    }

    #[tokio::test]
    async fn spawned_operation_error_is_failed() {
        let (_dir, app) = app();
        let id = start(&app);
        app.spawn_operation(id, async { Err(Error::Ai(crate::ai::AiError::Auth)) })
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
        app.spawn_operation(id, async {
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

    #[tokio::test]
    async fn cancel_operation_reaches_running_task() {
        let (_dir, app) = app();
        let (id, token) = app
            .inner
            .operations
            .start(OperationKind::Explore, Some(Uuid::new_v4()), None, None)
            .unwrap();
        let handle = app.spawn_operation(id, async move {
            token.cancelled().await;
            Err(Error::Cancelled)
        });
        assert_eq!(app.operations()[0].status, OperationStatus::Running);
        app.cancel_operation(id).unwrap();
        handle.await.unwrap();
        assert_eq!(status(&app, id), OperationStatus::Cancelled);
    }
}
