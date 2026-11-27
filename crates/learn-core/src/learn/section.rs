//! Contenido de una sección del plan, generado en streaming.

use futures::StreamExt;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::{Regenerations, cancellable, configured_provider, not_cancelled, profile_block};
use crate::ai::{AiError, AiProvider, ChatMessage, ChatRequest, Role, StreamEvent, Usage};
use crate::learnings::LearningRepo;
use crate::ops::{OperationKind, OperationStatus, OperationTarget, Operations};
use crate::prompts;
use crate::secrets::SecretStore;
use crate::settings::SettingsRepo;
use crate::store::Store;
use crate::usage::{UsageScope, record_usage};
use crate::{Error, Result};

/// Nombre de la generación de una sección en `ai_usage`.
const SECTION: &str = "section";

/// Tope de tokens de salida de una sección.
const SECTION_MAX_TOKENS: u32 = 16_000;

/// Una generación de sección comprobada y lista para lanzar.
pub(crate) struct SectionJob {
    provider: Box<dyn AiProvider>,
    model: String,
    learning_id: Uuid,
    section_id: Uuid,
}

impl SectionJob {
    /// El objetivo de su operación `Section`: el plan y la sección.
    pub(crate) fn target(&self) -> OperationTarget {
        OperationTarget {
            learning_id: Some(self.learning_id),
            section_id: Some(self.section_id),
            ..OperationTarget::default()
        }
    }
}

/// Comprueba la sección, que su plan no se esté regenerando ni explorando, y
/// el modelo y la key, antes de crear la operación.
pub(crate) fn prepare_section(
    store: &Store,
    secrets: &dyn SecretStore,
    http: crate::ai::HttpClients,
    operations: &Operations,
    regenerations: &Regenerations,
    section_id: Uuid,
) -> Result<SectionJob> {
    let section = LearningRepo::section(store, section_id)?;
    let learning_id = section.learning_id;
    regenerations.require_idle(learning_id)?;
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
    let settings = SettingsRepo::load(store)?;
    let (provider, model) = configured_provider(&settings, secrets, http)?;
    Ok(SectionJob {
        provider,
        model,
        learning_id,
        section_id,
    })
}

/// La tarea de la operación `op_id`: vuelve a leer el plan y la sección
/// (pudieron borrarse; entonces falla con `NotFound` sin escribir nada), pide
/// el contenido en streaming emitiendo un `SectionDelta` por fragmento, y si
/// no se ha cancelado guarda en una sola transacción el contenido completo y
/// el uso. El contenido anterior solo se sustituye si el nuevo termina bien;
/// ante un error, una cancelación o una sección borrada no cambia nada.
///
/// El prompt usa el idioma del plan (no el ajuste vigente), su lista de
/// secciones tal como está al empezar (títulos y objetivos, sin contenido) y
/// sus notas del repo; sin perfil guardado se genera sin el bloque de perfil.
pub(crate) async fn run_section(
    store: &Store,
    operations: &Operations,
    op_id: Uuid,
    cancel: &CancellationToken,
    job: SectionJob,
) -> Result<()> {
    let detail = LearningRepo::detail(store, job.learning_id)?;
    let learning = &detail.learning;
    let current = detail
        .sections
        .iter()
        .position(|s| s.id == job.section_id)
        .ok_or_else(|| Error::NotFound(format!("sección {}", job.section_id)))?;
    let notes = LearningRepo::repo_notes(store, learning.id)?.filter(|n| !n.trim().is_empty());
    let profile = profile_block(store, learning.language)?;
    let req = ChatRequest {
        model: job.model.clone(),
        system: Some(prompts::section_system(
            profile.as_deref(),
            learning.language,
            notes.is_some(),
        )),
        messages: vec![ChatMessage {
            role: Role::User,
            content: prompts::section_task(
                &learning.technology,
                &detail.sections,
                current,
                notes.as_deref(),
            ),
        }],
        max_tokens: Some(SECTION_MAX_TOKENS),
        json_schema: None,
    };
    let (content, usage) = stream_content(
        job.provider.as_ref(),
        req,
        operations,
        op_id,
        job.section_id,
        cancel,
    )
    .await?;
    operations.add_usage(op_id, usage);
    let content = content.trim_end();
    if content.is_empty() {
        return Err(AiError::InvalidResponse("la sección generada está vacía".into()).into());
    }
    store.with_tx(|conn| {
        not_cancelled(cancel)?;
        LearningRepo::set_section_content_in(conn, job.section_id, content)?;
        let scope = UsageScope {
            repo_id: learning.repo_id,
            learning_id: Some(learning.id),
        };
        record_usage(conn, SECTION, &job.model, scope, usage)
    })
}

/// Pide `req` en streaming y devuelve el texto completo y el uso. Emite un
/// `SectionDelta` por fragmento según llega. Entre fragmentos atiende la
/// cancelación: deja de leer (soltar el stream cierra la respuesta HTTP) y
/// devuelve `Cancelled`.
async fn stream_content(
    provider: &dyn AiProvider,
    req: ChatRequest,
    operations: &Operations,
    op_id: Uuid,
    section_id: Uuid,
    cancel: &CancellationToken,
) -> Result<(String, Usage)> {
    let mut stream = cancellable(cancel, async { Ok(provider.stream(req).await?) }).await?;
    let mut content = String::new();
    loop {
        let item = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(Error::Cancelled),
            item = stream.next() => item,
        };
        match item {
            Some(Ok(StreamEvent::TextDelta(delta))) => {
                operations.section_delta(op_id, section_id, &delta);
                content.push_str(&delta);
            }
            Some(Ok(StreamEvent::Done(usage))) => return Ok((content, usage)),
            Some(Err(err)) => return Err(err.into()),
            None => {
                return Err(AiError::InvalidResponse("el stream terminó sin cerrar".into()).into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use async_trait::async_trait;
    use futures::stream::{self, BoxStream};

    use super::*;
    use crate::ai::{ChatResponse, ModelInfo, ToolRequest, ToolResponse};
    use crate::learnings::SectionDraft;
    use crate::ops::{AppEvent, EventSink};
    use crate::settings::{ProviderKind, UiLanguage};

    /// Marca su bandera al destruirse.
    struct DropFlag(Arc<AtomicBool>);

    impl Drop for DropFlag {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    /// Proveedor cuyo stream da un fragmento y después se queda esperando
    /// para siempre; avisa cuando se suelta el stream.
    struct StallingProvider {
        dropped: Arc<AtomicBool>,
    }

    #[async_trait]
    impl AiProvider for StallingProvider {
        fn kind(&self) -> ProviderKind {
            ProviderKind::Anthropic
        }

        async fn list_models(&self) -> std::result::Result<Vec<ModelInfo>, AiError> {
            unimplemented!()
        }

        async fn complete(&self, _req: ChatRequest) -> std::result::Result<ChatResponse, AiError> {
            unimplemented!()
        }

        async fn stream(
            &self,
            _req: ChatRequest,
        ) -> std::result::Result<
            BoxStream<'static, std::result::Result<StreamEvent, AiError>>,
            AiError,
        > {
            let flag = DropFlag(self.dropped.clone());
            Ok(stream::iter([Ok(StreamEvent::TextDelta("parte".into()))])
                .chain(stream::pending())
                .map(move |item| {
                    let _keep = &flag;
                    item
                })
                .boxed())
        }

        async fn complete_with_tools(
            &self,
            _req: ToolRequest,
        ) -> std::result::Result<ToolResponse, AiError> {
            unimplemented!()
        }
    }

    #[derive(Default)]
    struct Deltas(Mutex<Vec<String>>);

    impl EventSink for Deltas {
        fn emit(&self, event: AppEvent) {
            if let AppEvent::SectionDelta { delta, .. } = event {
                self.0.lock().unwrap().push(delta);
            }
        }
    }

    /// Cancelar entre dos fragmentos corta la lectura sin esperar al
    /// siguiente, suelta el stream y no guarda nada.
    #[tokio::test]
    async fn cancel_between_items_stops_reading_and_saves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("app.db")).unwrap();
        let drafts = [SectionDraft {
            title: "T".into(),
            goal: "G".into(),
            concepts: vec![],
        }];
        let learning =
            LearningRepo::create(&store, "Tauri", None, None, UiLanguage::Es, None, &drafts)
                .unwrap();
        let section = LearningRepo::detail(&store, learning.id).unwrap().sections[0].id;
        LearningRepo::set_section_content(&store, section, "previo").unwrap();
        let sink = Arc::new(Deltas::default());
        let operations = Operations::new(sink.clone());
        let (op_id, cancel) = operations
            .start(
                OperationKind::Section,
                None,
                Some(learning.id),
                Some(section),
            )
            .unwrap();
        let dropped = Arc::new(AtomicBool::new(false));
        let job = SectionJob {
            provider: Box::new(StallingProvider {
                dropped: dropped.clone(),
            }),
            model: "m".into(),
            learning_id: learning.id,
            section_id: section,
        };

        let cancel_after_first_delta = async {
            while sink.0.lock().unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            cancel.cancel();
        };
        let (result, ()) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(
                run_section(&store, &operations, op_id, &cancel, job),
                cancel_after_first_delta
            )
        })
        .await
        .expect("la tarea no atendió la cancelación");

        assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
        assert!(dropped.load(Ordering::SeqCst), "el stream sigue vivo");
        assert_eq!(*sink.0.lock().unwrap(), ["parte"]);
        let content = LearningRepo::section(&store, section).unwrap().content;
        assert_eq!(content.as_deref(), Some("previo"));
    }
}
