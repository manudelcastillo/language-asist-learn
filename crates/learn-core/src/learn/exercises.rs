//! Propuesta de tres ejercicios para una sección con contenido.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use serde_json::Value;
use uuid::Uuid;

use super::{Regenerations, ai_context, record_usage_separately, require_plan_idle};
use crate::ai::json::complete_json;
use crate::ai::{AiError, ChatMessage, ChatRequest, Role, Usage};
use crate::exercise_spec::{outline_output_schema, parse_difficulty};
use crate::exercises::{Difficulty, Exercise, ExerciseRepo, OutlineDraft};
use crate::learnings::LearningRepo;
use crate::ops::Operations;
use crate::prompts;
use crate::secrets::SecretStore;
use crate::store::Store;
use crate::usage::UsageScope;
use crate::{Error, Result};

/// Nombre de la propuesta de ejercicios en `ai_usage`.
const EXERCISES: &str = "exercises";
/// Ejercicios que se guardan como mucho por propuesta.
const MAX_PROPOSED: usize = 3;

/// Secciones con una propuesta (de ejercicios o de una ronda de preguntas)
/// esperando a la IA, con su plan.
/// Evita pagar dos veces la misma propuesta (p. ej. al salir y volver a la
/// página del plan mientras se espera).
pub(crate) struct Proposals {
    sections: Mutex<HashMap<Uuid, Uuid>>,
    /// Mensaje de `InvalidInput` cuando la sección ya tiene una propuesta.
    busy: &'static str,
}

impl Proposals {
    /// Propuestas de ejercicios de código.
    pub(crate) fn exercises() -> Self {
        Self::with_busy(
            "ya se están proponiendo ejercicios para esta sección: espera a que termine",
        )
    }

    /// Propuestas de rondas de preguntas.
    pub(crate) fn quiz() -> Self {
        Self::with_busy(
            "ya se está preparando una ronda de preguntas para esta sección: espera a que termine",
        )
    }

    fn with_busy(busy: &'static str) -> Self {
        Proposals {
            sections: Mutex::default(),
            busy,
        }
    }

    /// Marca la sección hasta que se suelte la guarda (también si la
    /// propuesta falla o se abandona). `InvalidInput` si ya había una.
    pub(super) fn begin(&self, section_id: Uuid, learning_id: Uuid) -> Result<ProposalGuard<'_>> {
        let mut sections = self.lock();
        if sections.contains_key(&section_id) {
            return Err(Error::InvalidInput(self.busy.into()));
        }
        sections.insert(section_id, learning_id);
        Ok(ProposalGuard {
            proposals: self,
            section_id,
        })
    }

    /// Las secciones del plan con una propuesta en curso.
    pub(crate) fn sections_of(&self, learning_id: Uuid) -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = self
            .lock()
            .iter()
            .filter(|(_, learning)| **learning == learning_id)
            .map(|(section, _)| *section)
            .collect();
        ids.sort_unstable();
        ids
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Uuid, Uuid>> {
        // Cada cambio es una inserción o un borrado: un pánico no lo deja a medias.
        self.sections.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Suelta la marca de [`Proposals::begin`] al destruirse.
pub(super) struct ProposalGuard<'a> {
    proposals: &'a Proposals,
    section_id: Uuid,
}

impl Drop for ProposalGuard<'_> {
    fn drop(&mut self) {
        self.proposals.lock().remove(&self.section_id);
    }
}

/// Lee la respuesta de la IA: recorta títulos y metas, descarta los de título
/// vacío, se queda con los 3 primeros y exige al menos uno.
fn parse_outlines(result: &Value) -> Result<Vec<OutlineDraft>> {
    let entries = result
        .get("exercises")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AiError::InvalidResponse("la propuesta no trae la lista de ejercicios".into())
        })?;
    let text = |entry: &Value, key: &str| {
        entry
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    let drafts: Vec<OutlineDraft> = entries
        .iter()
        .filter_map(|entry| {
            let title = text(entry, "title");
            (!title.is_empty()).then(|| OutlineDraft {
                title,
                goal: text(entry, "goal"),
                difficulty: parse_difficulty(&text(entry, "difficulty"))
                    .unwrap_or(Difficulty::Medium),
            })
        })
        .take(MAX_PROPOSED)
        .collect();
    if drafts.is_empty() {
        return Err(
            AiError::InvalidResponse("la propuesta no trae ningún ejercicio".into()).into(),
        );
    }
    Ok(drafts)
}

/// Pide a la IA tres ejercicios de dificultad creciente para la sección y
/// los guarda, numerados a continuación de los que ya tenga. Espera a la IA:
/// no es una operación en segundo plano. El uso se registra también si la
/// respuesta no sirve.
pub(crate) async fn propose_exercises(
    store: &Store,
    secrets: &dyn SecretStore,
    http: crate::ai::HttpClients,
    operations: &Operations,
    regenerations: &Regenerations,
    proposals: &Proposals,
    section_id: Uuid,
) -> Result<Vec<Exercise>> {
    let section = LearningRepo::section(store, section_id)?;
    if section
        .content
        .as_deref()
        .is_none_or(|c| c.trim().is_empty())
    {
        return Err(Error::InvalidInput(
            "la sección aún no tiene contenido: genéralo antes de pedir ejercicios".into(),
        ));
    }
    let learning_id = section.learning_id;
    // Ventana aceptada: si la regeneración o la exploración empieza justo
    // después de esta comprobación, no se detecta al guardar el plan nuevo.
    // Sin daño: los esquemas quedan sin sección si la suya desaparece, o no
    // se guardan (`NotFound`) si ya no estaba.
    require_plan_idle(operations, regenerations, learning_id)?;
    let _proposing = proposals.begin(section_id, learning_id)?;
    let learning = LearningRepo::get(store, learning_id)?;
    let notes = LearningRepo::repo_notes(store, learning_id)?.filter(|n| !n.trim().is_empty());
    let existing: Vec<String> = ExerciseRepo::list_for_learning(store, learning_id)?
        .into_iter()
        .filter(|e| e.section_id == Some(section_id))
        .map(|e| e.title)
        .collect();
    let ai = ai_context(store, secrets, http)?;

    let req = ChatRequest {
        model: ai.model.clone(),
        system: Some(prompts::exercise_outline_system(
            &ai.profile,
            learning.language,
            notes.is_some(),
        )),
        messages: vec![ChatMessage {
            role: Role::User,
            content: prompts::exercise_outline_task(
                &learning.technology,
                &section,
                &existing,
                notes.as_deref(),
            ),
        }],
        max_tokens: None,
        json_schema: Some(outline_output_schema()),
    };
    let scope = UsageScope {
        repo_id: learning.repo_id,
        learning_id: Some(learning_id),
    };
    let (value, usage): (Value, Usage) =
        complete_json(ai.provider.as_ref(), req)
            .await
            .map_err(|failure| {
                record_usage_separately(store, EXERCISES, &ai.model, scope, failure.usage);
                failure.error
            })?;
    let drafts = match parse_outlines(&value) {
        Ok(drafts) => drafts,
        Err(err) => {
            record_usage_separately(store, EXERCISES, &ai.model, scope, usage);
            return Err(err);
        }
    };
    // El uso se guarda aparte: los tokens se gastaron aunque el plan o la
    // sección desaparezcan mientras se esperaba a la IA.
    record_usage_separately(store, EXERCISES, &ai.model, scope, usage);
    ExerciseRepo::add_outlines(store, learning_id, Some(section_id), drafts)
}
