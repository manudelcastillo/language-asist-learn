//! Casos de uso de "Aprender" que combinan permiso del repo, acceso
//! confinado, exploración con IA, registro de operaciones y persistencia.
//! La fachada [`crate::App`] solo reparte sus piezas a estas funciones.

use std::path::Path;

use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::ai::AiProvider;
use crate::ai::factory::build_provider;
use crate::explore::{ExploreLimits, explore};
use crate::ops::{OperationStatus, Operations};
use crate::profile::ProfileRepo;
use crate::prompts;
use crate::repo_fs::RepoFs;
use crate::repos::{Repo, RepoRepo};
use crate::secrets::SecretStore;
use crate::settings::SettingsRepo;
use crate::store::Store;
use crate::technologies::{TechRepo, detection_schema, parse_detection};
use crate::usage::{UsageScope, record_usage};
use crate::{Error, Result};

/// Nombre de la operación de detección en `file_reads` y `ai_usage`.
const DETECT: &str = "detect";

/// Lo que se usa en el bloque de perfil si el usuario aún no tiene perfil.
const NO_PROFILE: &str = "(no profile yet)";

/// Una detección comprobada y lista para lanzar.
pub(crate) struct Detection {
    repo_id: Uuid,
    provider: Box<dyn AiProvider>,
    model: String,
    system: String,
    task: String,
}

/// Falla con `InvalidInput` si el repo no tiene permiso de lectura vigente.
pub(crate) fn require_permission(repo: &Repo) -> Result<()> {
    if repo.permission_granted_at.is_none() {
        return Err(Error::InvalidInput(format!(
            "sin permiso para leer el repositorio {}",
            repo.name
        )));
    }
    Ok(())
}

/// Comprueba todo lo que puede fallar antes de crear la operación (repo,
/// permiso, modelo, proveedor y su key) y prepara los prompts.
pub(crate) fn prepare_detection(
    store: &Store,
    secrets: &dyn SecretStore,
    http: reqwest::Client,
    repo_id: Uuid,
) -> Result<Detection> {
    let repo = RepoRepo::get(store, repo_id)?;
    require_permission(&repo)?;
    let settings = SettingsRepo::load(store)?;
    let model = settings.ai.effective_model().ok_or_else(|| {
        Error::InvalidInput("no hay modelo configurado: elige uno en los ajustes".into())
    })?;
    let provider = build_provider(&settings.ai, None, secrets, http)?;
    let lang = settings.effective_content_language();
    let profile = ProfileRepo::current(store)?
        .map(|p| p.to_prompt_block(lang))
        .unwrap_or_else(|| NO_PROFILE.to_owned());
    Ok(Detection {
        system: prompts::detect_system(&profile, lang),
        task: prompts::detect_task(&repo.name),
        repo_id,
        provider,
        model,
    })
}

/// La tarea de la operación `op_id`: vuelve a leer el repo y su permiso
/// (pudo retirarse o borrarse entre la comprobación previa y el registro de
/// la operación, sin nada que cancelar), explora el repo, y si no se ha
/// cancelado, guarda en una sola transacción las tecnologías, las lecturas y
/// el uso. Ante cualquier error o cancelación no guarda nada, así que la
/// lista anterior queda intacta.
///
/// `RepoFs` es síncrono y se llama dentro de la exploración: esta tarea debe
/// correr en el runtime multihilo (como las de `App::spawn_operation` en la
/// app), donde una búsqueda lenta ocupa un solo hilo de trabajo.
pub(crate) async fn run_detection(
    store: &Store,
    operations: &Operations,
    op_id: Uuid,
    cancel: &CancellationToken,
    job: Detection,
) -> Result<()> {
    let repo_id = job.repo_id;
    let repo = RepoRepo::get(store, repo_id)?;
    require_permission(&repo)?;
    let fs = RepoFs::new(Path::new(&repo.path), &repo.exclusions)?;
    let outcome = explore(
        job.provider.as_ref(),
        &fs,
        &job.model,
        &job.system,
        &job.task,
        detection_schema(),
        ExploreLimits::for_provider(job.provider.kind()),
        cancel,
        &|progress| operations.progress(op_id, progress),
    )
    .await?;
    operations.add_usage(op_id, outcome.usage);
    let detected = parse_detection(&outcome.result)?;
    store.with_tx(|conn| {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        TechRepo::merge_detected_in(conn, repo_id, detected)?;
        RepoRepo::log_reads_in(conn, repo_id, DETECT, &outcome.files_read)?;
        let scope = UsageScope {
            repo_id: Some(repo_id),
            learning_id: None,
        };
        record_usage(conn, DETECT, &job.model, scope, outcome.usage)
    })
}

/// Pide cancelar todas las operaciones en curso del repo.
pub(crate) fn cancel_repo_operations(operations: &Operations, repo_id: Uuid) {
    for op in operations.list() {
        if op.repo_id == Some(repo_id) && op.status == OperationStatus::Running {
            // Solo falla si la operación ya no existe: nada que cancelar.
            let _ = operations.cancel(op.id);
        }
    }
}
