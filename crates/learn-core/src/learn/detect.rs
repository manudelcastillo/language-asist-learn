//! Detección de las tecnologías de un repo.

use std::path::Path;

use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::{
    AiContext, ai_context, not_cancelled, readable_repo, record_usage_separately,
    require_permission,
};
use crate::Result;
use crate::explore::{ExploreLimits, explore};
use crate::ops::Operations;
use crate::prompts;
use crate::repo_fs::RepoFs;
use crate::repos::RepoRepo;
use crate::secrets::SecretStore;
use crate::store::Store;
use crate::technologies::{TechRepo, detection_schema, parse_detection};
use crate::usage::{UsageScope, record_usage};

/// Nombre de la operación de detección en `file_reads` y `ai_usage`.
const DETECT: &str = "detect";

/// Una detección comprobada y lista para lanzar.
pub(crate) struct Detection {
    repo_id: Uuid,
    ai: AiContext,
    system: String,
    task: String,
}

/// Comprueba todo lo que puede fallar antes de crear la operación (repo,
/// permiso, modelo, proveedor y su key) y prepara los prompts.
pub(crate) fn prepare_detection(
    store: &Store,
    secrets: &dyn SecretStore,
    http: crate::ai::HttpClients,
    repo_id: Uuid,
) -> Result<Detection> {
    let repo = RepoRepo::get(store, repo_id)?;
    require_permission(&repo)?;
    let ai = ai_context(store, secrets, http)?;
    Ok(Detection {
        system: prompts::detect_system(&ai.profile, ai.lang),
        task: prompts::detect_task(&repo.name),
        repo_id,
        ai,
    })
}

/// La tarea de la operación `op_id`: vuelve a leer el repo y su permiso
/// (pudo retirarse o borrarse entre la comprobación previa y el registro de
/// la operación, sin nada que cancelar), explora el repo, y si no se ha
/// cancelado, guarda en una sola transacción las tecnologías, las lecturas y
/// el uso. Ante cualquier error o cancelación solo guarda el uso gastado, así
/// que la lista anterior queda intacta.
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
    let repo = readable_repo(store, repo_id)?;
    let fs = RepoFs::new(Path::new(&repo.path), &repo.exclusions)?;
    let scope = UsageScope {
        repo_id: Some(repo_id),
        learning_id: None,
    };
    let model = &job.ai.model;
    let outcome = explore(
        job.ai.provider.as_ref(),
        &fs,
        model,
        &job.system,
        &job.task,
        detection_schema(),
        ExploreLimits::for_provider(job.ai.provider.kind()),
        cancel,
        &|progress| operations.progress(op_id, progress),
    )
    .await;
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(err) => {
            operations.add_usage(op_id, err.usage);
            record_usage_separately(store, DETECT, model, scope, err.usage);
            return Err(err.into());
        }
    };
    operations.add_usage(op_id, outcome.usage);
    parse_detection(&outcome.result)
        .and_then(|detected| {
            store.with_tx(|conn| {
                not_cancelled(cancel)?;
                TechRepo::merge_detected_in(conn, repo_id, detected)?;
                RepoRepo::log_reads_in(conn, repo_id, DETECT, &outcome.files_read)?;
                record_usage(conn, DETECT, model, scope, outcome.usage)
            })
        })
        .inspect_err(|_| record_usage_separately(store, DETECT, model, scope, outcome.usage))
}
