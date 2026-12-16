//! Casos de uso de "Aprender" que combinan permiso del repo, acceso
//! confinado, exploración con IA, registro de operaciones y persistencia.
//! La fachada [`crate::App`] solo reparte sus piezas a estas funciones.
//!
//! Aquí viven las piezas comunes; cada caso de uso tiene su módulo:
//! [`detect`] (tecnologías del repo), [`plan`] (planes de estudio),
//! [`section`] (contenido de una sección), [`exercises`] (propuesta de
//! ejercicios), [`quiz`] (propuesta de rondas de preguntas), [`prepare`] (preparación de un ejercicio), [`practice`]
//! (ejecutar, comprobar y reconstruir un ejercicio preparado), [`tutor`]
//! (pistas y revisión de un ejercicio) y [`lifecycle`] (archivos, solución,
//! restablecer y borrar un ejercicio; imágenes y estado de Docker).

mod detect;
mod exercises;
mod lifecycle;
mod plan;
mod practice;
mod prepare;
mod quiz;
mod section;
mod tutor;

use std::future::Future;

use futures::StreamExt;

use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::ai::factory::build_provider;
use crate::ai::{AiProvider, ChatRequest, StreamEvent, Usage};
use crate::ops::{Operation, OperationKind, OperationStatus, Operations};
use crate::profile::ProfileRepo;
use crate::repos::{Repo, RepoRepo};
use crate::secrets::SecretStore;
use crate::settings::{AppSettings, SettingsRepo, UiLanguage};
use crate::store::Store;
use crate::usage::{UsageScope, record_usage};
use crate::{Error, Result};

pub(crate) use detect::{prepare_detection, run_detection};
pub(crate) use exercises::{Proposals, propose_exercises};
pub(crate) use lifecycle::{
    DELETE_WAIT, delete_exercise, delete_learning, docker_status, env_images_usage,
    remove_env_images, reset_exercise, reveal_solution, with_exercise_files,
};
pub(crate) use plan::{
    PlanStart, Regenerations, create_direct_plan, prepare_learning, prepare_reexploration,
    regenerate_plan, require_no_exercise_operation, run_focused_plan, run_reexploration,
};
pub(crate) use practice::{Practice, prepare_practice, run_practice};
#[cfg(any(test, feature = "test-util"))]
pub(crate) use prepare::CommitHook;
pub(crate) use prepare::{prepare_exercise, run_prepare};
pub(crate) use quiz::propose_quiz;
pub(crate) use section::{prepare_section, run_section};
pub(crate) use tutor::{Tutoring, mark_passed, prepare_tutor, run_tutor};

/// Lo que se usa en el bloque de perfil si el usuario aún no tiene perfil.
const NO_PROFILE: &str = "(no profile yet)";

/// Lo necesario para pedir algo a la IA con los ajustes vigentes.
pub(crate) struct AiContext {
    pub(crate) provider: Box<dyn AiProvider>,
    pub(crate) model: String,
    /// Idioma de contenido efectivo.
    pub(crate) lang: UiLanguage,
    /// Bloque de perfil del aprendiz para los prompts.
    pub(crate) profile: String,
}

/// Comprueba el modelo, el proveedor y su key, y lee el idioma y el perfil.
pub(crate) fn ai_context(
    store: &Store,
    secrets: &dyn SecretStore,
    http: crate::ai::HttpClients,
) -> Result<AiContext> {
    let settings = SettingsRepo::load(store)?;
    let (provider, model) = configured_provider(&settings, secrets, http)?;
    let lang = settings.effective_content_language();
    let profile = profile_block(store, lang)?.unwrap_or_else(|| NO_PROFILE.to_owned());
    Ok(AiContext {
        provider,
        model,
        lang,
        profile,
    })
}

/// El proveedor y el modelo de los ajustes: falla si no hay modelo, o si el
/// proveedor no se puede construir (p. ej. falta su key).
fn configured_provider(
    settings: &AppSettings,
    secrets: &dyn SecretStore,
    http: crate::ai::HttpClients,
) -> Result<(Box<dyn AiProvider>, String)> {
    let model = settings.ai.effective_model().ok_or_else(|| {
        Error::InvalidInput("no hay modelo configurado: elige uno en los ajustes".into())
    })?;
    let provider = build_provider(&settings.ai, None, secrets, http)?;
    Ok((provider, model))
}

/// El bloque de perfil del aprendiz en `lang`; `None` si aún no tiene perfil.
fn profile_block(store: &Store, lang: UiLanguage) -> Result<Option<String>> {
    Ok(ProfileRepo::current(store)?.map(|p| p.to_prompt_block(lang)))
}

/// El texto de `entry[key]` recortado; vacío si falta o no es texto.
pub(crate) fn trimmed(entry: &serde_json::Value, key: &str) -> String {
    entry
        .get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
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
pub(crate) fn not_cancelled(cancel: &CancellationToken) -> Result<()> {
    if cancel.is_cancelled() {
        return Err(Error::Cancelled);
    }
    Ok(())
}

/// Registra, en una transacción propia, el uso de una llamada a la IA cuyo
/// resultado no se guarda en la misma transacción: porque la operación falló
/// o se canceló (los tokens se gastaron igualmente) o porque el resultado se
/// guarda aparte. Sin tokens no hay fila. Si falla el registro se
/// ignora: el error que importa es el de la operación.
pub(crate) fn record_usage_separately(
    store: &Store,
    operation: &str,
    model: &str,
    scope: UsageScope,
    usage: Usage,
) {
    if usage == Usage::default() {
        return;
    }
    let _ = store.with_tx(|conn| record_usage(conn, operation, model, scope, usage));
}

/// Una respuesta completa recibida en streaming.
#[derive(Debug)]
struct Streamed {
    text: String,
    usage: Usage,
    /// Se cortó por el tope de tokens de salida.
    truncated: bool,
}

/// Un stream que no llegó a terminar bien, con el uso que el proveedor
/// informó antes (cero si ninguno): quien lo recibe lo registra.
#[derive(Debug)]
struct StreamFailure {
    error: Error,
    usage: Usage,
}

impl From<StreamFailure> for Error {
    fn from(failure: StreamFailure) -> Self {
        failure.error
    }
}

/// Pide `req` en streaming y devuelve el texto completo, el uso y si se
/// cortó, llamando a `on_delta` con cada fragmento según llega. Entre
/// fragmentos atiende la cancelación: deja de leer (soltar el stream cierra
/// la respuesta HTTP) y devuelve `Cancelled`. Si falla o se cancela a
/// medias, el error lleva el uso informado hasta entonces.
async fn stream_text(
    provider: &dyn AiProvider,
    req: ChatRequest,
    cancel: &CancellationToken,
    on_delta: impl Fn(&str),
) -> std::result::Result<Streamed, StreamFailure> {
    let mut usage = Usage::default();
    let fail = |error: Error, usage: Usage| StreamFailure { error, usage };
    let mut stream = cancellable(cancel, async { Ok(provider.stream(req).await?) })
        .await
        .map_err(|e| fail(e, usage))?;
    let mut content = String::new();
    loop {
        let item = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(fail(Error::Cancelled, usage)),
            item = stream.next() => item,
        };
        match item {
            Some(Ok(StreamEvent::TextDelta(delta))) => {
                on_delta(&delta);
                content.push_str(&delta);
            }
            Some(Ok(StreamEvent::Usage(known))) => usage = known,
            Some(Ok(StreamEvent::Done { usage, truncated })) => {
                return Ok(Streamed {
                    text: content,
                    usage,
                    truncated,
                });
            }
            Some(Err(err)) => return Err(fail(err.into(), usage)),
            None => {
                let err =
                    crate::ai::AiError::InvalidResponse("el stream terminó sin cerrar".into());
                return Err(fail(err.into(), usage));
            }
        }
    }
}

/// Espera a `fut` salvo que se cancele antes. Si ambas cosas están listas a
/// la vez, gana la cancelación.
pub(crate) async fn cancellable<T>(
    cancel: &CancellationToken,
    fut: impl Future<Output = Result<T>>,
) -> Result<T> {
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(Error::Cancelled),
        result = fut => result,
    }
}

/// `InvalidInput` si el plan se está explorando.
fn require_not_exploring(operations: &Operations, learning_id: Uuid) -> Result<()> {
    let exploring = operations.list().iter().any(|op| {
        op.kind == OperationKind::Explore
            && op.status == OperationStatus::Running
            && op.learning_id == Some(learning_id)
    });
    if exploring {
        return Err(Error::InvalidInput(
            "se está explorando el repo del plan: espera a que termine".into(),
        ));
    }
    Ok(())
}

/// `InvalidInput` si el plan se está regenerando o explorando: entonces no
/// se proponen ni se preparan ejercicios suyos.
fn require_plan_idle(
    operations: &Operations,
    regenerations: &Regenerations,
    learning_id: Uuid,
) -> Result<()> {
    regenerations.require_idle(learning_id)?;
    require_not_exploring(operations, learning_id)
}

/// Pide cancelar todas las operaciones en curso del ejercicio.
pub(crate) fn cancel_exercise_operations(operations: &Operations, exercise_id: Uuid) {
    cancel_running(operations, |op| op.exercise_id == Some(exercise_id));
}

/// Pide cancelar todas las operaciones en curso del repo.
pub(crate) fn cancel_repo_operations(operations: &Operations, repo_id: Uuid) {
    cancel_running(operations, |op| op.repo_id == Some(repo_id));
}

/// Pide cancelar todas las operaciones en curso del plan.
pub(crate) fn cancel_learning_operations(operations: &Operations, learning_id: Uuid) {
    cancel_running(operations, |op| op.learning_id == Some(learning_id));
}

/// Pide cancelar las operaciones en curso del concepto de repaso.
pub(crate) fn cancel_concept_operations(operations: &Operations, concept_id: Uuid) {
    cancel_running(operations, |op| op.concept_id == Some(concept_id));
}

/// Pide cancelar todas las operaciones en curso.
pub(crate) fn cancel_all_operations(operations: &Operations) {
    cancel_running(operations, |_| true);
}

fn cancel_running(operations: &Operations, matches: impl Fn(&Operation) -> bool) {
    for op in operations.list() {
        if op.status == OperationStatus::Running && matches(&op) {
            // Solo falla si la operación ya no existe: nada que cancelar.
            let _ = operations.cancel(op.id);
        }
    }
}
