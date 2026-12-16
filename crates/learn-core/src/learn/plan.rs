//! Planes de estudio: plan directo, exploración enfocada en una tecnología
//! del repo, reexploración y regeneración.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use serde_json::Value;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::{
    AiContext, ai_context, cancellable, not_cancelled, readable_repo, record_usage_separately,
};
use crate::ai::json::complete_json;
use crate::ai::{ChatMessage, ChatRequest, Role, Usage};
use crate::explore::{ExploreError, ExploreErrorKind, ExploreLimits, ExploreOutcome, explore};
use crate::learnings::{
    LearningDetail, LearningRepo, PlanDraft, SectionDraft, StartLearning, StartedLearning,
    focused_schema, parse_focused, parse_plan, plan_output_schema,
};
use crate::ops::{OperationKind, OperationTarget, Operations};
use crate::prompts;
use crate::repo_fs::RepoFs;
use crate::repos::{Repo, RepoRepo};
use crate::secrets::SecretStore;
use crate::settings::UiLanguage;
use crate::store::Store;
use crate::technologies::TechRepo;
use crate::usage::{UsageScope, record_usage};
use crate::{Error, Result};

/// Nombre del plan directo (sin explorar el repo) en `ai_usage`.
const PLAN: &str = "plan";
/// Nombre de la exploración enfocada en `file_reads` y `ai_usage`.
const EXPLORE: &str = "explore";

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
    http: crate::ai::HttpClients,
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
/// las hay. Si la respuesta no sirve (el JSON no se puede leer en ninguno de
/// los dos intentos, o no es un plan), registra aparte los tokens gastados
/// en `scope`: no habrá transacción que los guarde.
async fn request_plan(
    store: &Store,
    scope: UsageScope,
    ai: &AiContext,
    lang: UiLanguage,
    technology: &str,
    repo_notes: Option<&str>,
) -> Result<(PlanDraft, Usage)> {
    let req = ChatRequest {
        model: ai.model.clone(),
        system: Some(prompts::plan_system(
            &ai.profile,
            lang,
            repo_notes.is_some(),
        )),
        messages: vec![ChatMessage {
            role: Role::User,
            content: prompts::plan_task(technology, repo_notes),
        }],
        max_tokens: None,
        json_schema: Some(plan_output_schema()),
    };
    let (value, usage): (Value, Usage) =
        complete_json(ai.provider.as_ref(), req)
            .await
            .map_err(|failure| {
                record_usage_separately(store, PLAN, &ai.model, scope, failure.usage);
                failure.error
            })?;
    parse_plan(&value)
        .map(|draft| (draft, usage))
        .inspect_err(|_| record_usage_separately(store, PLAN, &ai.model, scope, usage))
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
    /// Uso de una exploración fallida antes de este plan (se registra como
    /// `explore`); cero si no la hubo.
    explore_attempt: Usage,
    files_read: &'a [String],
}

/// Guarda un plan nuevo y todo lo que lo acompaña en una sola transacción,
/// salvo que se haya cancelado: confirma la tecnología, registra las
/// lecturas (con `operation`) y el uso. Devuelve el id del plan. Si no se
/// guarda, registra aparte solo el uso (sin plan al que asociarlo).
///
/// Si la tecnología ya tiene plan (otra llamada lo guardó mientras esta
/// esperaba a la IA), no crea otro: descarta el nuevo, registra las lecturas
/// y el uso en el existente y devuelve su id.
fn save_new_plan(store: &Store, cancel: Option<&CancellationToken>, plan: NewPlan) -> Result<Uuid> {
    let lost = UsageScope {
        repo_id: plan.repo_id,
        learning_id: None,
    };
    let lost_usage = [
        (EXPLORE, plan.explore_attempt),
        (plan.operation, plan.usage),
    ];
    store
        .with_tx(|conn| {
            if let Some(cancel) = cancel {
                not_cancelled(cancel)?;
            }
            let existing = match plan.technology_id {
                Some(technology_id) => {
                    TechRepo::confirm_in(conn, technology_id)?;
                    LearningRepo::find_by_technology_in(conn, technology_id)?
                }
                None => None,
            };
            let id = match existing {
                Some(learning) => learning.id,
                None => LearningRepo::create_in(
                    conn,
                    plan.technology,
                    plan.technology_id,
                    plan.repo_id,
                    plan.lang,
                    plan.notes,
                    plan.draft,
                )?,
            };
            if let Some(repo_id) = plan.repo_id {
                RepoRepo::log_reads_in(conn, repo_id, plan.operation, plan.files_read)?;
            }
            let scope = UsageScope {
                repo_id: plan.repo_id,
                learning_id: Some(id),
            };
            if plan.explore_attempt != Usage::default() {
                record_usage(conn, EXPLORE, plan.model, scope, plan.explore_attempt)?;
            }
            record_usage(conn, plan.operation, plan.model, scope, plan.usage)?;
            Ok(id)
        })
        .inspect_err(|_| {
            for (operation, usage) in lost_usage {
                record_usage_separately(store, operation, plan.model, lost, usage);
            }
        })
}

/// Crea un plan directo: espera a la IA y lo guarda. Si la IA falla no se
/// guarda nada. Una tecnología con otro plan directo esperando a la IA es
/// `InvalidInput` (no se paga una segunda petición), y una que ya tiene plan
/// lo devuelve sin pedir nada.
pub(crate) async fn create_direct_plan(
    store: &Store,
    direct_plans: &Regenerations,
    job: DirectPlan,
) -> Result<Uuid> {
    let _guard = match job.technology_id {
        Some(technology_id) => {
            let guard = direct_plans.begin(technology_id).map_err(|_| {
                Error::InvalidInput(
                    "ya se está creando el plan de esta tecnología: espera a que termine".into(),
                )
            })?;
            // Otro inicio pudo guardarlo tras la comprobación de `prepare_learning`.
            if let Some(learning) = LearningRepo::find_by_technology(store, technology_id)? {
                return Ok(learning.id);
            }
            Some(guard)
        }
        None => None,
    };
    let scope = UsageScope {
        repo_id: job.repo_id,
        learning_id: None,
    };
    let (draft, usage) =
        request_plan(store, scope, &job.ai, job.ai.lang, &job.technology, None).await?;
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
            explore_attempt: Usage::default(),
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
/// notas (y registra también el uso del intento). Ante cualquier error o
/// cancelación solo guarda el uso gastado.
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
    let lost_scope = UsageScope {
        repo_id: Some(repo.id),
        learning_id: None,
    };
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
        explore_attempt: Usage::default(),
        files_read: &[],
    };
    let id = match outcome {
        Ok(outcome) => {
            operations.add_usage(op_id, outcome.usage);
            let plan = NewPlan {
                usage: outcome.usage,
                files_read: &outcome.files_read,
                ..plan
            };
            match parse_focused(&outcome.result) {
                Ok(focused) => save_new_plan(
                    store,
                    Some(cancel),
                    NewPlan {
                        notes: Some(&focused.notes),
                        draft: &focused.sections,
                        ..plan
                    },
                )?,
                Err(err) => {
                    record_usage_separately(store, EXPLORE, plan.model, lost_scope, outcome.usage);
                    return Err(err);
                }
            }
        }
        Err(ExploreError {
            kind: ExploreErrorKind::ToolsUnsupported,
            usage: attempt,
        }) => {
            operations.add_usage(op_id, attempt);
            let planned = cancellable(
                cancel,
                request_plan(store, lost_scope, &job.ai, lang, &job.technology, None),
            )
            .await;
            let (draft, usage) = planned.inspect_err(|_| {
                record_usage_separately(store, EXPLORE, plan.model, lost_scope, attempt)
            })?;
            operations.add_usage(op_id, usage);
            let plan = NewPlan {
                draft: &draft.sections,
                operation: PLAN,
                usage,
                explore_attempt: attempt,
                ..plan
            };
            save_new_plan(store, Some(cancel), plan)?
        }
        Err(err) => {
            operations.add_usage(op_id, err.usage);
            record_usage_separately(store, EXPLORE, plan.model, lost_scope, err.usage);
            return Err(err.into());
        }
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
    http: crate::ai::HttpClients,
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
/// no cambia nada salvo el uso gastado, que se registra.
pub(crate) async fn run_reexploration(
    store: &Store,
    operations: &Operations,
    op_id: Uuid,
    cancel: &CancellationToken,
    job: Reexploration,
) -> Result<()> {
    let repo = readable_repo(store, job.repo_id)?;
    let fs = RepoFs::new(Path::new(&repo.path), &repo.exclusions)?;
    let scope = UsageScope {
        repo_id: Some(repo.id),
        learning_id: Some(job.learning_id),
    };
    let model = &job.ai.model;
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
    .await;
    let outcome = match outcome {
        Ok(outcome) => outcome,
        Err(err) => {
            operations.add_usage(op_id, err.usage);
            record_usage_separately(store, EXPLORE, model, scope, err.usage);
            return Err(err.into());
        }
    };
    operations.add_usage(op_id, outcome.usage);
    parse_focused(&outcome.result)
        .and_then(|focused| {
            store.with_tx(|conn| {
                not_cancelled(cancel)?;
                LearningRepo::set_repo_notes_in(conn, job.learning_id, &focused.notes)?;
                LearningRepo::replace_sections_in(conn, job.learning_id, &focused.sections)?;
                RepoRepo::log_reads_in(conn, repo.id, EXPLORE, &outcome.files_read)?;
                record_usage(conn, EXPLORE, model, scope, outcome.usage)
            })
        })
        .inspect_err(|_| record_usage_separately(store, EXPLORE, model, scope, outcome.usage))
}

/// Los planes con una regeneración esperando a la IA. Vive en el estado de
/// la app porque la regeneración no es una operación registrada: así
/// `start_section` y `reexplore_learning` pueden negarse mientras dura.
#[derive(Default)]
pub(crate) struct Regenerations {
    learnings: Mutex<HashSet<Uuid>>,
}

impl Regenerations {
    /// Marca el plan como en regeneración hasta que se suelte la guarda
    /// (también si la regeneración falla, vuelve antes o entra en pánico).
    /// `InvalidInput` si ya había otra en curso para el plan.
    pub(crate) fn begin(&self, learning_id: Uuid) -> Result<RegenerationGuard<'_>> {
        if !self.lock().insert(learning_id) {
            return Err(busy_learning());
        }
        Ok(RegenerationGuard {
            regenerations: self,
            learning_id,
        })
    }

    /// `InvalidInput` si el plan tiene una regeneración en curso.
    pub(crate) fn require_idle(&self, learning_id: Uuid) -> Result<()> {
        if self.lock().contains(&learning_id) {
            return Err(Error::InvalidInput(
                "se está regenerando el plan: espera a que termine".into(),
            ));
        }
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, HashSet<Uuid>> {
        // Cada cambio es una inserción o un borrado: un pánico no lo deja a medias.
        self.learnings.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Suelta la marca de [`Regenerations::begin`] al destruirse.
pub(crate) struct RegenerationGuard<'a> {
    regenerations: &'a Regenerations,
    learning_id: Uuid,
}

impl Drop for RegenerationGuard<'_> {
    fn drop(&mut self) {
        self.regenerations.lock().remove(&self.learning_id);
    }
}

fn busy_learning() -> Error {
    Error::InvalidInput(
        "el plan tiene una operación en curso: espera a que termine o cancélala".into(),
    )
}

/// `InvalidInput` si el plan tiene una exploración o una sección en curso.
fn require_no_operation(operations: &Operations, learning_id: Uuid) -> Result<()> {
    let busy = operations
        .running_for_learning(learning_id)
        .iter()
        .any(|op| matches!(op.kind, OperationKind::Explore | OperationKind::Section));
    if busy {
        return Err(busy_learning());
    }
    Ok(())
}

/// `InvalidInput` si algún ejercicio del plan tiene una operación en curso
/// (preparar, ejecutar, comprobar, pista o revisión): ni se regenera ni se
/// vuelve a explorar el plan mientras tanto.
pub(crate) fn require_no_exercise_operation(
    operations: &Operations,
    learning_id: Uuid,
) -> Result<()> {
    let busy = operations
        .running_for_learning(learning_id)
        .iter()
        .any(|op| op.kind.is_exercise());
    if busy {
        return Err(Error::InvalidInput(
            "un ejercicio del plan tiene una operación en curso: espera a que termine o cancélala"
                .into(),
        ));
    }
    Ok(())
}

/// Pide un plan directo nuevo para el plan existente (con sus notas del
/// repo, si las tiene, y en su idioma) y sustituye sus secciones. Se niega
/// mientras el plan tenga una exploración, una sección u otra regeneración
/// en curso, o un ejercicio suyo con una operación en curso, y marca el plan
/// mientras espera a la IA para que no empiecen.
/// Si aun así empezó una exploración o una sección (pasó su comprobación
/// justo antes), al confirmar descarta el plan nuevo y devuelve
/// `InvalidInput`, registrando solo el uso. Si la IA falla, las secciones
/// anteriores se conservan.
pub(crate) async fn regenerate_plan(
    store: &Store,
    secrets: &dyn SecretStore,
    http: crate::ai::HttpClients,
    operations: &Operations,
    regenerations: &Regenerations,
    learning_id: Uuid,
) -> Result<LearningDetail> {
    let learning = LearningRepo::get(store, learning_id)?;
    let _regenerating = regenerations.begin(learning_id)?;
    require_no_operation(operations, learning_id)?;
    require_no_exercise_operation(operations, learning_id)?;
    let notes = LearningRepo::repo_notes(store, learning_id)?;
    let ai = ai_context(store, secrets, http)?;
    let scope = UsageScope {
        repo_id: learning.repo_id,
        learning_id: Some(learning_id),
    };
    let (draft, usage) = request_plan(
        store,
        scope,
        &ai,
        learning.language,
        &learning.technology,
        notes.as_deref(),
    )
    .await?;
    let replaced = store.with_tx(|conn| {
        let idle = require_no_operation(operations, learning_id);
        if idle.is_ok() {
            LearningRepo::replace_sections_in(conn, learning_id, &draft.sections)?;
        }
        record_usage(conn, PLAN, &ai.model, scope, usage)?;
        Ok(idle)
    })?;
    replaced?;
    LearningRepo::detail(store, learning_id)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use serde_json::json;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::ops::NullSink;
    use crate::secrets::MemorySecretStore;
    use crate::settings::{AiSettings, AppSettings, SettingsRepo};

    fn drafts(n: usize) -> Vec<SectionDraft> {
        (1..=n)
            .map(|i| SectionDraft {
                title: format!("Sección {i}"),
                goal: format!("Objetivo {i}"),
                concepts: vec![],
            })
            .collect()
    }

    #[test]
    fn regeneration_mark_is_released_even_on_panic() {
        let regenerations = Regenerations::default();
        let id = Uuid::new_v4();
        let guard = regenerations.begin(id).unwrap();
        assert!(regenerations.begin(id).is_err());
        assert!(regenerations.require_idle(id).is_err());
        assert!(regenerations.require_idle(Uuid::new_v4()).is_ok());
        drop(guard);
        assert!(regenerations.require_idle(id).is_ok());

        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = regenerations.begin(id).unwrap();
            panic!("fallo durante la regeneración");
        }));
        assert!(panicked.is_err());
        assert!(regenerations.require_idle(id).is_ok());
    }

    /// Una exploración que empieza mientras la regeneración espera a la IA
    /// (pasó la comprobación previa antes de que esta empezara) hace que la
    /// regeneración descarte su plan al confirmar.
    #[tokio::test(flavor = "multi_thread")]
    async fn regenerate_discards_plan_if_operation_started_meanwhile() {
        let server = MockServer::start().await;
        let sections = json!(
            (1..=7)
                .map(|i| json!({"title": format!("Nueva {i}"), "goal": "g", "concepts": []}))
                .collect::<Vec<_>>()
        );
        Mock::given(method("POST"))
            .and(path("/v1/messages"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({
                        "content": [{"type": "text", "text": json!({"sections": sections}).to_string()}],
                        "stop_reason": "end_turn",
                        "usage": {"input_tokens": 10, "output_tokens": 5},
                    }))
                    .set_delay(Duration::from_millis(300)),
            )
            .mount(&server)
            .await;
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("app.db")).unwrap();
        SettingsRepo::save(
            &store,
            &AppSettings {
                ai: AiSettings {
                    anthropic_base_url: server.uri(),
                    ..AiSettings::default()
                },
                ..AppSettings::default()
            },
        )
        .unwrap();
        let secrets = MemorySecretStore::default();
        secrets.set("anthropic", "sk-ant-test").unwrap();
        let operations = Operations::new(Arc::new(NullSink));
        let regenerations = Regenerations::default();
        let learning = LearningRepo::create(
            &store,
            "Tauri",
            None,
            None,
            UiLanguage::Es,
            None,
            &drafts(5),
        )
        .unwrap();
        let before = LearningRepo::detail(&store, learning.id).unwrap().sections;

        let explore_meanwhile = async {
            while server.received_requests().await.unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            operations
                .start(OperationKind::Explore, None, Some(learning.id), None)
                .unwrap()
        };
        let (result, _) = tokio::join!(
            regenerate_plan(
                &store,
                &secrets,
                crate::ai::http_clients(),
                &operations,
                &regenerations,
                learning.id
            ),
            explore_meanwhile,
        );

        assert!(matches!(result, Err(Error::InvalidInput(_))), "{result:?}");
        assert_eq!(
            LearningRepo::detail(&store, learning.id).unwrap().sections,
            before
        );
    }
}
