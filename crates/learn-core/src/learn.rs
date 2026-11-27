//! Casos de uso de "Aprender" que combinan permiso del repo, acceso
//! confinado, exploración con IA, registro de operaciones y persistencia.
//! La fachada [`crate::App`] solo reparte sus piezas a estas funciones.

use std::future::Future;
use std::path::Path;

use serde_json::Value;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::ai::factory::build_provider;
use crate::ai::json::complete_json;
use crate::ai::{AiProvider, ChatMessage, ChatRequest, Role, Usage};
use crate::explore::{ExploreError, ExploreLimits, ExploreOutcome, explore};
use crate::learnings::{
    LearningDetail, LearningRepo, PlanDraft, SectionDraft, StartLearning, StartedLearning,
    focused_schema, parse_focused, parse_plan, plan_output_schema,
};
use crate::ops::{Operation, OperationKind, OperationStatus, OperationTarget, Operations};
use crate::profile::ProfileRepo;
use crate::prompts;
use crate::repo_fs::RepoFs;
use crate::repos::{Repo, RepoRepo};
use crate::secrets::SecretStore;
use crate::settings::{SettingsRepo, UiLanguage};
use crate::store::Store;
use crate::technologies::{TechRepo, detection_schema, parse_detection};
use crate::usage::{UsageScope, record_usage};
use crate::{Error, Result};

/// Nombre de la operación de detección en `file_reads` y `ai_usage`.
const DETECT: &str = "detect";
/// Nombre del plan directo (sin explorar el repo) en `ai_usage`.
const PLAN: &str = "plan";
/// Nombre de la exploración enfocada en `file_reads` y `ai_usage`.
const EXPLORE: &str = "explore";

/// Lo que se usa en el bloque de perfil si el usuario aún no tiene perfil.
const NO_PROFILE: &str = "(no profile yet)";

/// Lo necesario para pedir algo a la IA con los ajustes vigentes.
pub(crate) struct AiContext {
    provider: Box<dyn AiProvider>,
    model: String,
    /// Idioma de contenido efectivo.
    lang: UiLanguage,
    /// Bloque de perfil del aprendiz para los prompts.
    profile: String,
}

/// Comprueba el modelo, el proveedor y su key, y lee el idioma y el perfil.
fn ai_context(
    store: &Store,
    secrets: &dyn SecretStore,
    http: reqwest::Client,
) -> Result<AiContext> {
    let settings = SettingsRepo::load(store)?;
    let model = settings.ai.effective_model().ok_or_else(|| {
        Error::InvalidInput("no hay modelo configurado: elige uno en los ajustes".into())
    })?;
    let provider = build_provider(&settings.ai, None, secrets, http)?;
    let lang = settings.effective_content_language();
    let profile = ProfileRepo::current(store)?
        .map(|p| p.to_prompt_block(lang))
        .unwrap_or_else(|| NO_PROFILE.to_owned());
    Ok(AiContext {
        provider,
        model,
        lang,
        profile,
    })
}

/// Una detección comprobada y lista para lanzar.
pub(crate) struct Detection {
    repo_id: Uuid,
    ai: AiContext,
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
    let repo = readable_repo(store, repo_id)?;
    let fs = RepoFs::new(Path::new(&repo.path), &repo.exclusions)?;
    let outcome = explore(
        job.ai.provider.as_ref(),
        &fs,
        &job.ai.model,
        &job.system,
        &job.task,
        detection_schema(),
        ExploreLimits::for_provider(job.ai.provider.kind()),
        cancel,
        &|progress| operations.progress(op_id, progress),
    )
    .await?;
    operations.add_usage(op_id, outcome.usage);
    let detected = parse_detection(&outcome.result)?;
    store.with_tx(|conn| {
        not_cancelled(cancel)?;
        TechRepo::merge_detected_in(conn, repo_id, detected)?;
        RepoRepo::log_reads_in(conn, repo_id, DETECT, &outcome.files_read)?;
        let scope = UsageScope {
            repo_id: Some(repo_id),
            learning_id: None,
        };
        record_usage(conn, DETECT, &job.ai.model, scope, outcome.usage)
    })
}

/// Vuelve a leer el repo y exige su permiso. Las tareas lo llaman al
/// empezar: el permiso pudo retirarse (o el repo borrarse) entre la
/// comprobación previa y el registro de la operación, sin nada que cancelar.
fn readable_repo(store: &Store, repo_id: Uuid) -> Result<Repo> {
    let repo = RepoRepo::get(store, repo_id)?;
    require_permission(&repo)?;
    Ok(repo)
}

/// `Cancelled` si se pidió cancelar. Se llama dentro de la transacción que
/// guarda el resultado, para no guardar nada de una operación cancelada.
fn not_cancelled(cancel: &CancellationToken) -> Result<()> {
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    Ok(())
}

/// Espera a `fut` salvo que se cancele antes.
async fn cancellable<T>(
    cancel: &CancellationToken,
    fut: impl Future<Output = Result<T>>,
) -> Result<T> {
    tokio::select! {
        _ = cancel.cancelled() => Err(Error::Cancelled),
        result = fut => result,
    }
}

/// Pide cancelar todas las operaciones en curso del repo.
pub(crate) fn cancel_repo_operations(operations: &Operations, repo_id: Uuid) {
    cancel_running(operations, |op| op.repo_id == Some(repo_id));
}

/// Pide cancelar todas las operaciones en curso del plan.
pub(crate) fn cancel_learning_operations(operations: &Operations, learning_id: Uuid) {
    cancel_running(operations, |op| op.learning_id == Some(learning_id));
}

fn cancel_running(operations: &Operations, matches: impl Fn(&Operation) -> bool) {
    for op in operations.list() {
        if op.status == OperationStatus::Running && matches(&op) {
            // Solo falla si la operación ya no existe: nada que cancelar.
            let _ = operations.cancel(op.id);
        }
    }
}

/// Cómo empezar el plan que pide [`StartLearning`].
pub(crate) enum PlanStart {
    /// Ya hay plan, o una exploración en curso que lo creará.
    Ready(StartedLearning),
    /// Plan directo: la llamada espera a la IA.
    Direct(DirectPlan),
    /// Exploración enfocada en una tecnología de un repo con permiso.
    Focused(FocusedPlan),
}

/// Un plan directo listo para pedir: de una palabra clave, o de una
/// tecnología de un repo sin permiso vigente.
pub(crate) struct DirectPlan {
    ai: AiContext,
    technology: String,
    technology_id: Option<Uuid>,
    repo_id: Option<Uuid>,
}

/// Una exploración enfocada comprobada y lista para lanzar.
pub(crate) struct FocusedPlan {
    ai: AiContext,
    technology: String,
    technology_id: Uuid,
    repo_id: Uuid,
}

impl FocusedPlan {
    pub(crate) fn technology_id(&self) -> Uuid {
        self.technology_id
    }

    /// El objetivo de su operación `Explore`: el repo y la tecnología (el
    /// plan aún no existe).
    pub(crate) fn target(&self) -> OperationTarget {
        OperationTarget {
            repo_id: Some(self.repo_id),
            technology_id: Some(self.technology_id),
            ..OperationTarget::default()
        }
    }
}

/// Decide cómo empezar el plan. Exactamente uno de `technology_id` y
/// `keyword` (`InvalidInput` si no). Una tecnología con plan lo devuelve, y
/// una con exploración en curso devuelve esa operación, sin pedir nada a la
/// IA. Los fallos previos (tecnología, modelo, key) salen aquí.
pub(crate) fn prepare_learning(
    store: &Store,
    secrets: &dyn SecretStore,
    http: reqwest::Client,
    operations: &Operations,
    req: StartLearning,
) -> Result<PlanStart> {
    match (req.technology_id, req.keyword) {
        (None, Some(keyword)) => {
            let keyword = keyword.trim();
            if keyword.is_empty() {
                return Err(Error::InvalidInput("la palabra clave está vacía".into()));
            }
            Ok(PlanStart::Direct(DirectPlan {
                ai: ai_context(store, secrets, http)?,
                technology: keyword.to_owned(),
                technology_id: None,
                repo_id: None,
            }))
        }
        (Some(technology_id), None) => {
            let tech = TechRepo::get(store, technology_id)?;
            if let Some(learning) = LearningRepo::find_by_technology(store, technology_id)? {
                return Ok(PlanStart::Ready(StartedLearning {
                    learning_id: Some(learning.id),
                    operation_id: None,
                }));
            }
            if let Some(op) =
                operations.running_for_technology(OperationKind::Explore, technology_id)
            {
                return Ok(PlanStart::Ready(StartedLearning {
                    learning_id: None,
                    operation_id: Some(op),
                }));
            }
            let ai = ai_context(store, secrets, http)?;
            let repo = RepoRepo::get(store, tech.repo_id)?;
            if repo.permission_granted_at.is_some() {
                Ok(PlanStart::Focused(FocusedPlan {
                    ai,
                    technology: tech.name,
                    technology_id,
                    repo_id: repo.id,
                }))
            } else {
                Ok(PlanStart::Direct(DirectPlan {
                    ai,
                    technology: tech.name,
                    technology_id: Some(technology_id),
                    repo_id: Some(repo.id),
                }))
            }
        }
        _ => Err(Error::InvalidInput(
            "indica una tecnología o una palabra clave (solo una)".into(),
        )),
    }
}

/// Pide un plan directo de `technology` en `lang`, con las notas del repo si
/// las hay.
async fn request_plan(
    ai: &AiContext,
    lang: UiLanguage,
    technology: &str,
    repo_notes: Option<&str>,
) -> Result<(PlanDraft, Usage)> {
    let req = ChatRequest {
        model: ai.model.clone(),
        system: Some(prompts::plan_system(&ai.profile, lang)),
        messages: vec![ChatMessage {
            role: Role::User,
            content: prompts::plan_task(technology, repo_notes),
        }],
        max_tokens: None,
        json_schema: Some(plan_output_schema()),
    };
    let (value, usage): (Value, Usage) = complete_json(ai.provider.as_ref(), req).await?;
    Ok((parse_plan(&value)?, usage))
}

/// Un plan nuevo listo para guardar, con sus lecturas y su uso.
struct NewPlan<'a> {
    technology: &'a str,
    technology_id: Option<Uuid>,
    repo_id: Option<Uuid>,
    lang: UiLanguage,
    notes: Option<&'a str>,
    draft: &'a [SectionDraft],
    operation: &'a str,
    model: &'a str,
    usage: Usage,
    files_read: &'a [String],
}

/// Guarda un plan nuevo y todo lo que lo acompaña en una sola transacción,
/// salvo que se haya cancelado: confirma la tecnología, registra las
/// lecturas (con `operation`) y el uso. Devuelve el id del plan.
fn save_new_plan(store: &Store, cancel: Option<&CancellationToken>, plan: NewPlan) -> Result<Uuid> {
    store.with_tx(|conn| {
        if let Some(cancel) = cancel {
            not_cancelled(cancel)?;
        }
        if let Some(technology_id) = plan.technology_id {
            TechRepo::confirm_in(conn, technology_id)?;
        }
        let id = LearningRepo::create_in(
            conn,
            plan.technology,
            plan.technology_id,
            plan.repo_id,
            plan.lang,
            plan.notes,
            plan.draft,
        )?;
        if let Some(repo_id) = plan.repo_id {
            RepoRepo::log_reads_in(conn, repo_id, plan.operation, plan.files_read)?;
        }
        let scope = UsageScope {
            repo_id: plan.repo_id,
            learning_id: Some(id),
        };
        record_usage(conn, plan.operation, plan.model, scope, plan.usage)?;
        Ok(id)
    })
}

/// Crea un plan directo: espera a la IA y lo guarda. Si la IA falla no se
/// guarda nada.
pub(crate) async fn create_direct_plan(store: &Store, job: DirectPlan) -> Result<Uuid> {
    let (draft, usage) = request_plan(&job.ai, job.ai.lang, &job.technology, None).await?;
    save_new_plan(
        store,
        None,
        NewPlan {
            technology: &job.technology,
            technology_id: job.technology_id,
            repo_id: job.repo_id,
            lang: job.ai.lang,
            notes: None,
            draft: &draft.sections,
            operation: PLAN,
            model: &job.ai.model,
            usage,
            files_read: &[],
        },
    )
}

/// Explora el repo enfocándose en `technology` y devuelve lo que entregue
/// el modelo.
#[allow(clippy::too_many_arguments)]
async fn explore_focused(
    ai: &AiContext,
    lang: UiLanguage,
    repo: &Repo,
    fs: &RepoFs,
    technology: &str,
    operations: &Operations,
    op_id: Uuid,
    cancel: &CancellationToken,
) -> std::result::Result<ExploreOutcome, ExploreError> {
    explore(
        ai.provider.as_ref(),
        fs,
        &ai.model,
        &prompts::explore_system(&ai.profile, lang),
        &prompts::explore_task(technology, &repo.name),
        focused_schema(),
        ExploreLimits::for_provider(ai.provider.kind()),
        cancel,
        &|progress| operations.progress(op_id, progress),
    )
    .await
}

/// La tarea de la exploración enfocada `op_id`: vuelve a leer el repo y su
/// permiso, explora, y si no se ha cancelado guarda en una sola transacción
/// el plan con sus notas, las lecturas y el uso; después asocia el plan a la
/// operación. Si el modelo no admite herramientas, cae al plan directo sin
/// notas. Ante cualquier error o cancelación no guarda nada.
pub(crate) async fn run_focused_plan(
    store: &Store,
    operations: &Operations,
    op_id: Uuid,
    cancel: &CancellationToken,
    job: FocusedPlan,
) -> Result<()> {
    let repo = readable_repo(store, job.repo_id)?;
    let fs = RepoFs::new(Path::new(&repo.path), &repo.exclusions)?;
    let lang = job.ai.lang;
    let outcome = explore_focused(
        &job.ai,
        lang,
        &repo,
        &fs,
        &job.technology,
        operations,
        op_id,
        cancel,
    )
    .await;
    let plan = NewPlan {
        technology: &job.technology,
        technology_id: Some(job.technology_id),
        repo_id: Some(repo.id),
        lang,
        notes: None,
        draft: &[],
        operation: EXPLORE,
        model: &job.ai.model,
        usage: Usage::default(),
        files_read: &[],
    };
    let id = match outcome {
        Ok(outcome) => {
            operations.add_usage(op_id, outcome.usage);
            let focused = parse_focused(&outcome.result)?;
            let plan = NewPlan {
                notes: Some(&focused.notes),
                draft: &focused.sections,
                usage: outcome.usage,
                files_read: &outcome.files_read,
                ..plan
            };
            save_new_plan(store, Some(cancel), plan)?
        }
        Err(ExploreError::ToolsUnsupported) => {
            let (draft, usage) =
                cancellable(cancel, request_plan(&job.ai, lang, &job.technology, None)).await?;
            operations.add_usage(op_id, usage);
            let plan = NewPlan {
                draft: &draft.sections,
                operation: PLAN,
                usage,
                ..plan
            };
            save_new_plan(store, Some(cancel), plan)?
        }
        Err(err) => return Err(err.into()),
    };
    operations.set_learning(op_id, id);
    Ok(())
}

/// Una reexploración comprobada y lista para lanzar.
pub(crate) struct Reexploration {
    ai: AiContext,
    learning_id: Uuid,
    technology: String,
    lang: UiLanguage,
    repo_id: Uuid,
}

impl Reexploration {
    /// El objetivo de su operación `Explore`: el repo y el plan.
    pub(crate) fn target(&self) -> OperationTarget {
        OperationTarget {
            repo_id: Some(self.repo_id),
            learning_id: Some(self.learning_id),
            ..OperationTarget::default()
        }
    }
}

/// Comprueba que el plan es de un repo con permiso vigente, y el modelo y
/// la key, antes de crear la operación.
pub(crate) fn prepare_reexploration(
    store: &Store,
    secrets: &dyn SecretStore,
    http: reqwest::Client,
    learning_id: Uuid,
) -> Result<Reexploration> {
    let learning = LearningRepo::get(store, learning_id)?;
    let repo_id = learning.repo_id.ok_or_else(|| {
        Error::InvalidInput("el plan no es de un repositorio: no se puede explorar".into())
    })?;
    readable_repo(store, repo_id)?;
    Ok(Reexploration {
        ai: ai_context(store, secrets, http)?,
        learning_id,
        technology: learning.technology,
        lang: learning.language,
        repo_id,
    })
}

/// La tarea de la reexploración `op_id`: como la exploración enfocada, pero
/// sustituye las notas y las secciones del plan existente. Lo anterior se
/// conserva hasta que la nueva exploración se guarda; si falla o se cancela
/// no cambia nada.
pub(crate) async fn run_reexploration(
    store: &Store,
    operations: &Operations,
    op_id: Uuid,
    cancel: &CancellationToken,
    job: Reexploration,
) -> Result<()> {
    let repo = readable_repo(store, job.repo_id)?;
    let fs = RepoFs::new(Path::new(&repo.path), &repo.exclusions)?;
    let outcome = explore_focused(
        &job.ai,
        job.lang,
        &repo,
        &fs,
        &job.technology,
        operations,
        op_id,
        cancel,
    )
    .await?;
    operations.add_usage(op_id, outcome.usage);
    let focused = parse_focused(&outcome.result)?;
    store.with_tx(|conn| {
        not_cancelled(cancel)?;
        LearningRepo::set_repo_notes_in(conn, job.learning_id, &focused.notes)?;
        LearningRepo::replace_sections_in(conn, job.learning_id, &focused.sections)?;
        RepoRepo::log_reads_in(conn, repo.id, EXPLORE, &outcome.files_read)?;
        let scope = UsageScope {
            repo_id: Some(repo.id),
            learning_id: Some(job.learning_id),
        };
        record_usage(conn, EXPLORE, &job.ai.model, scope, outcome.usage)
    })
}

/// Pide un plan directo nuevo para el plan existente (con sus notas del
/// repo, si las tiene, y en su idioma) y sustituye sus secciones. Se niega
/// mientras el plan tenga una exploración o una sección en curso; si la IA
/// falla, las secciones anteriores se conservan.
pub(crate) async fn regenerate_plan(
    store: &Store,
    secrets: &dyn SecretStore,
    http: reqwest::Client,
    operations: &Operations,
    learning_id: Uuid,
) -> Result<LearningDetail> {
    let learning = LearningRepo::get(store, learning_id)?;
    let busy = operations.list().iter().any(|op| {
        op.learning_id == Some(learning_id)
            && op.status == OperationStatus::Running
            && matches!(op.kind, OperationKind::Explore | OperationKind::Section)
    });
    if busy {
        return Err(Error::InvalidInput(
            "el plan tiene una operación en curso: espera a que termine o cancélala".into(),
        ));
    }
    let notes = LearningRepo::repo_notes(store, learning_id)?;
    let ai = ai_context(store, secrets, http)?;
    let (draft, usage) = request_plan(
        &ai,
        learning.language,
        &learning.technology,
        notes.as_deref(),
    )
    .await?;
    store.with_tx(|conn| {
        LearningRepo::replace_sections_in(conn, learning_id, &draft.sections)?;
        let scope = UsageScope {
            repo_id: learning.repo_id,
            learning_id: Some(learning_id),
        };
        record_usage(conn, PLAN, &ai.model, scope, usage)
    })?;
    LearningRepo::detail(store, learning_id)
}
