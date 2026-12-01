//! Tarjetas de un concepto teórico escritas por la IA, como operación
//! `Cards` en segundo plano: [`prepare_cards`] lo comprueba todo antes de
//! crear la operación y [`run_cards`] pide las tarjetas y las guarda.

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::{CardInput, ConceptKind, ConceptRepo, ConceptStatus, MAX_CARDS};
use crate::ai::json::complete_json;
use crate::ai::{AiError, ChatMessage, ChatRequest, Role};
use crate::learn::{AiContext, ai_context, cancellable, not_cancelled, record_usage_separately};
use crate::learnings::LearningRepo;
use crate::ops::{OperationTarget, Operations};
use crate::prompts;
use crate::secrets::SecretStore;
use crate::store::Store;
use crate::usage::UsageScope;
use crate::{Error, Result};

/// Nombre de la generación de tarjetas en `ai_usage`.
const CARDS: &str = "cards";

/// Tope de tokens de salida: de una a tres tarjetas cortas.
const CARDS_MAX_TOKENS: u32 = 2_000;

const NOT_ACTIVE_THEORY: &str = "solo un concepto teórico de tus repasos tiene tarjetas";

/// Una generación de tarjetas comprobada y lista para lanzar.
pub(crate) struct CardsJob {
    ai: AiContext,
    learning_id: Uuid,
    concept_id: Uuid,
}

impl CardsJob {
    /// El objetivo de su operación `Cards`: el plan y el concepto. Con el
    /// plan, borrarlo cancela la operación.
    pub(crate) fn target(&self) -> OperationTarget {
        OperationTarget {
            learning_id: Some(self.learning_id),
            concept_id: Some(self.concept_id),
            ..OperationTarget::default()
        }
    }
}

/// Comprueba que el concepto es teórico y está activo (`InvalidInput` si
/// no), y el modelo y la key, antes de crear la operación.
pub(crate) fn prepare_cards(
    store: &Store,
    secrets: &dyn SecretStore,
    http: crate::ai::HttpClients,
    concept_id: Uuid,
) -> Result<CardsJob> {
    let concept = store.with_tx(|conn| ConceptRepo::get_in(conn, concept_id))?;
    if concept.kind != ConceptKind::Theory || concept.status != ConceptStatus::Active {
        return Err(Error::InvalidInput(NOT_ACTIVE_THEORY.into()));
    }
    let ai = ai_context(store, secrets, http)?;
    Ok(CardsJob {
        ai,
        learning_id: concept.learning_id,
        concept_id,
    })
}

/// Esquema de la respuesta, sin límites de número (no todos los
/// proveedores los admiten: se comprueba al leer).
fn cards_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["cards"],
        "properties": {
            "cards": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["question", "answer"],
                    "properties": {
                        "question": {"type": "string"},
                        "answer": {"type": "string", "description": "Markdown."}
                    }
                }
            }
        }
    })
}

/// Lee la respuesta: recorta pregunta y respuesta, descarta las tarjetas
/// con alguna vacía, se queda con las 3 primeras y exige al menos una.
fn parse_cards(result: &Value) -> Result<Vec<CardInput>> {
    let entries = result
        .get("cards")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AiError::InvalidResponse("la respuesta no trae la lista de tarjetas".into())
        })?;
    let text = |entry: &Value, key: &str| {
        entry
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let cards: Vec<CardInput> = entries
        .iter()
        .filter_map(|entry| {
            let question = text(entry, "question");
            let answer = text(entry, "answer");
            (!question.is_empty() && !answer.is_empty()).then_some(CardInput { question, answer })
        })
        .take(MAX_CARDS)
        .collect();
    if cards.is_empty() {
        return Err(AiError::InvalidResponse("la IA no escribió ninguna tarjeta".into()).into());
    }
    Ok(cards)
}

/// La tarea de la operación `op_id`: vuelve a leer el concepto (pudo
/// borrarse: `NotFound`), pide las tarjetas con su nombre, su nota y su
/// sección (título, objetivo y contenido) si las hay, y si no se ha
/// cancelado sustituye las tarjetas del concepto. Ante un fallo, una
/// respuesta sin ninguna tarjeta válida o una cancelación, las tarjetas
/// que tuviera no cambian. El uso se registra aparte, también si falla:
/// los tokens se gastaron aunque el concepto desaparezca mientras tanto.
pub(crate) async fn run_cards(
    store: &Store,
    operations: &Operations,
    op_id: Uuid,
    cancel: &CancellationToken,
    job: CardsJob,
) -> Result<()> {
    let concept = store.with_tx(|conn| ConceptRepo::get_in(conn, job.concept_id))?;
    let learning = LearningRepo::get(store, concept.learning_id)?;
    // La sección pudo quitarse del plan: entonces se escribe sin ella.
    let section = concept
        .section_id
        .and_then(|id| LearningRepo::section(store, id).ok());
    let ai = &job.ai;
    let req = ChatRequest {
        model: ai.model.clone(),
        system: Some(prompts::cards_system(&ai.profile, ai.lang)),
        messages: vec![ChatMessage {
            role: Role::User,
            content: prompts::cards_task(
                &learning.technology,
                &concept.name,
                concept.note.as_deref(),
                section.as_ref(),
            ),
        }],
        max_tokens: Some(CARDS_MAX_TOKENS),
        json_schema: Some(cards_schema()),
    };
    let scope = UsageScope {
        repo_id: learning.repo_id,
        learning_id: Some(learning.id),
    };
    let answer = cancellable(cancel, async {
        Ok(complete_json::<Value>(ai.provider.as_ref(), req).await)
    })
    .await?;
    let (value, usage) = match answer {
        Ok(answer) => answer,
        Err(failure) => {
            operations.add_usage(op_id, failure.usage);
            record_usage_separately(store, CARDS, &ai.model, scope, failure.usage);
            return Err(failure.into());
        }
    };
    operations.add_usage(op_id, usage);
    record_usage_separately(store, CARDS, &ai.model, scope, usage);
    let cards = parse_cards(&value)?;
    store.with_tx(|conn| {
        not_cancelled(cancel)?;
        ConceptRepo::replace_cards_in(conn, job.concept_id, &cards)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cards_trims_filters_and_cuts() {
        let value = json!({"cards": [
            {"question": " q1 ", "answer": " a1 "},
            {"question": "q2"},
            {"question": "q3", "answer": "a3"},
            {"question": "q4", "answer": "a4"},
            {"question": "q5", "answer": "a5"},
        ]});
        let cards = parse_cards(&value).unwrap();
        let got: Vec<_> = cards
            .iter()
            .map(|c| (c.question.as_str(), c.answer.as_str()))
            .collect();
        assert_eq!(got, [("q1", "a1"), ("q3", "a3"), ("q4", "a4")]);
    }

    #[test]
    fn parse_cards_needs_at_least_one() {
        for value in [
            json!({}),
            json!({"cards": "no"}),
            json!({"cards": []}),
            json!({"cards": [{"question": " ", "answer": "a"}]}),
        ] {
            let err = parse_cards(&value).unwrap_err();
            assert!(err.kind().starts_with("ai."), "{value}: {err:?}");
        }
    }
}
