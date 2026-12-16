//! Propuesta de una ronda de preguntas de decisión para una sección con contenido.

use serde_json::{Value, json};
use uuid::Uuid;

use super::{Proposals, Regenerations, ai_context, record_usage_separately, require_plan_idle};
use crate::ai::json::complete_json;
use crate::ai::{AiError, ChatMessage, ChatRequest, Role, Usage};
use crate::learnings::LearningRepo;
use crate::ops::Operations;
use crate::prompts;
use crate::quiz::{QuestionDraft, QuizOption, QuizRepo, QuizRound};
use crate::secrets::SecretStore;
use crate::store::Store;
use crate::usage::UsageScope;
use crate::{Error, Result};

/// Nombre de la propuesta de preguntas en `ai_usage`.
const QUIZ: &str = "quiz";
/// Preguntas que se guardan como mucho por ronda.
const MAX_QUESTIONS: usize = 5;
/// Opciones por pregunta (mínimo y máximo).
const OPTIONS: std::ops::RangeInclusive<usize> = 3..=5;
/// Enunciados más cortos son de relleno (la IA llegó a devolver "x").
const MIN_QUESTION_CHARS: usize = 20;

/// Esquema de la respuesta; sin límites de ítems (el número se comprueba al leer).
fn output_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["questions"],
        "properties": {
            "questions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["question", "concept", "options", "best"],
                    "properties": {
                        "question": {"type": "string", "description": "The full question shown to the learner: a concrete scenario in 1 to 3 sentences that ends with the decision to make. Never a placeholder."},
                        "concept": {"type": "string", "description": "1 to 4 words: what the question evaluates."},
                        "options": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["text", "why"],
                                "properties": {
                                    "text": {"type": "string"},
                                    "why": {"type": "string", "description": "One sentence: why it is or is not the best option."}
                                }
                            }
                        },
                        "best": {"type": "integer", "description": "Zero-based index of the best option."}
                    }
                }
            }
        }
    })
}

fn trimmed(entry: &Value, key: &str) -> String {
    entry
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// Una pregunta bien formada, o `None`: enunciado de al menos
/// [`MIN_QUESTION_CHARS`] caracteres, concepto no vacío, de 3
/// a 5 opciones con texto y porqué, y `best` dentro de rango.
fn parse_question(entry: &Value) -> Option<QuestionDraft> {
    let prompt = trimmed(entry, "question");
    let concept = trimmed(entry, "concept");
    let options: Vec<QuizOption> = entry
        .get("options")?
        .as_array()?
        .iter()
        .map(|o| QuizOption {
            text: trimmed(o, "text"),
            why: trimmed(o, "why"),
        })
        .collect();
    let best = u32::try_from(entry.get("best")?.as_u64()?).ok()?;
    let valid = prompt.chars().count() >= MIN_QUESTION_CHARS
        && !concept.is_empty()
        && OPTIONS.contains(&options.len())
        && options
            .iter()
            .all(|o| !o.text.is_empty() && !o.why.is_empty())
        && (best as usize) < options.len();
    valid.then_some(QuestionDraft {
        prompt,
        concept,
        options,
        best,
    })
}

/// Lee la respuesta de la IA: descarta las preguntas mal formadas, se queda
/// con las 5 primeras y exige al menos una.
fn parse_questions(result: &Value) -> Result<Vec<QuestionDraft>> {
    let entries = result
        .get("questions")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AiError::InvalidResponse("la propuesta no trae la lista de preguntas".into())
        })?;
    let drafts: Vec<QuestionDraft> = entries
        .iter()
        .filter_map(parse_question)
        .take(MAX_QUESTIONS)
        .collect();
    if drafts.is_empty() {
        return Err(AiError::InvalidResponse(
            "la propuesta no trae ninguna pregunta válida".into(),
        )
        .into());
    }
    Ok(drafts)
}

/// Rota las opciones `offset` posiciones para que la mejor no caiga siempre
/// donde la pone la IA; `best` sigue apuntando al mismo texto.
fn shuffle_options(mut draft: QuestionDraft, offset: usize) -> QuestionDraft {
    let len = draft.options.len();
    let offset = offset % len;
    draft.options.rotate_left(offset);
    draft.best = ((draft.best as usize + len - offset) % len) as u32;
    draft
}

/// Rondas anteriores cuyos enunciados se mandan a la IA para no repetirlos:
/// con todas, el coste de cada ronda crecería sin fin.
const PREVIOUS_ROUNDS: usize = 3;

/// Los enunciados de las [`PREVIOUS_ROUNDS`] rondas más recientes (`rounds`
/// viene de la más reciente a la más antigua).
fn previous_prompts(rounds: Vec<QuizRound>) -> Vec<String> {
    rounds
        .into_iter()
        .take(PREVIOUS_ROUNDS)
        .flat_map(|round| round.questions)
        .map(|q| q.prompt)
        .collect()
}

/// Pide a la IA una ronda de cinco preguntas de decisión para la sección y la
/// guarda como la más reciente. Espera a la IA: no es una operación en
/// segundo plano. El uso se registra también si la respuesta no sirve.
pub(crate) async fn propose_quiz(
    store: &Store,
    secrets: &dyn SecretStore,
    http: crate::ai::HttpClients,
    operations: &Operations,
    regenerations: &Regenerations,
    proposals: &Proposals,
    section_id: Uuid,
) -> Result<QuizRound> {
    let section = LearningRepo::section(store, section_id)?;
    if section
        .content
        .as_deref()
        .is_none_or(|c| c.trim().is_empty())
    {
        return Err(Error::InvalidInput(
            "la sección aún no tiene contenido: genéralo antes de pedir preguntas".into(),
        ));
    }
    let learning_id = section.learning_id;
    // Misma ventana aceptada que en la propuesta de ejercicios.
    require_plan_idle(operations, regenerations, learning_id)?;
    let _proposing = proposals.begin(section_id, learning_id)?;
    let learning = LearningRepo::get(store, learning_id)?;
    let previous = previous_prompts(QuizRepo::rounds(store, section_id)?);
    let ai = ai_context(store, secrets, http)?;

    let req = ChatRequest {
        model: ai.model.clone(),
        system: Some(prompts::quiz_system(&ai.profile, learning.language)),
        messages: vec![ChatMessage {
            role: Role::User,
            content: prompts::quiz_task(&learning.technology, &section, &previous),
        }],
        max_tokens: None,
        json_schema: Some(output_schema()),
    };
    let scope = UsageScope {
        repo_id: learning.repo_id,
        learning_id: Some(learning_id),
    };
    let (value, usage): (Value, Usage) =
        complete_json(ai.provider.as_ref(), req)
            .await
            .map_err(|failure| {
                record_usage_separately(store, QUIZ, &ai.model, scope, failure.usage);
                failure.error
            })?;
    // El uso se guarda aparte: los tokens se gastaron aunque la respuesta no
    // sirva o la sección desaparezca mientras se esperaba a la IA.
    record_usage_separately(store, QUIZ, &ai.model, scope, usage);
    let drafts = parse_questions(&value)?
        .into_iter()
        .map(|draft| {
            let offset = Uuid::new_v4().as_u128() as usize % draft.options.len();
            shuffle_options(draft, offset)
        })
        .collect();
    QuizRepo::add_round(store, section_id, drafts)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::ai::{HttpClients, HttpTimeouts};
    use crate::learnings::SectionDraft;
    use crate::ops::NullSink;
    use crate::secrets::MemorySecretStore;
    use crate::settings::UiLanguage;

    fn question(options: usize, best: i64) -> Value {
        json!({
            "question": "  ¿Qué haces con la caché?  ",
            "concept": " Ownership ",
            "options": (0..options).map(|i| json!({"text": format!(" op{i} "), "why": " porque "})).collect::<Vec<_>>(),
            "best": best,
        })
    }

    #[test]
    fn parse_keeps_valid_questions_and_caps_at_five() {
        let value = json!({"questions": (0..7).map(|_| question(3, 1)).collect::<Vec<_>>()});
        assert_eq!(parse_questions(&value).unwrap().len(), 5);
    }

    #[test]
    fn parse_drops_malformed() {
        let mut no_why = question(3, 0);
        no_why["options"][1]["why"] = json!("  ");
        let mut no_concept = question(3, 0);
        no_concept.as_object_mut().unwrap().remove("concept");
        let mut placeholder = question(3, 0);
        placeholder["question"] = json!(" x ");
        let value = json!({"questions": [
            question(2, 0), question(6, 0), question(3, 4), no_why, no_concept, placeholder,
            question(3, 2)
        ]});
        let drafts = parse_questions(&value).unwrap();
        assert_eq!(drafts.len(), 1);
        assert_eq!(drafts[0].prompt, "¿Qué haces con la caché?");
        assert_eq!(drafts[0].concept, "Ownership");
        assert_eq!(drafts[0].options[0].text, "op0");
        assert_eq!(drafts[0].best, 2);
    }

    #[test]
    fn parse_without_valid_questions_is_invalid_response() {
        for value in [
            json!({"questions": []}),
            json!({}),
            json!({"questions": [question(2, 0)]}),
        ] {
            assert!(matches!(
                parse_questions(&value),
                Err(Error::Ai(AiError::InvalidResponse(_)))
            ));
        }
    }

    #[test]
    fn shuffle_keeps_best_pointing_to_same_text() {
        let draft = parse_question(&question(3, 0)).unwrap();
        for offset in 0..6 {
            let shuffled = shuffle_options(draft.clone(), offset);
            assert_eq!(shuffled.options[shuffled.best as usize].text, "op0");
            assert_eq!(shuffled.options.len(), 3);
        }
        assert_eq!(shuffle_options(draft, 2).best, 1);
    }

    fn section(store: &Store, content: Option<&str>) -> Uuid {
        let drafts = [SectionDraft {
            title: "S".into(),
            goal: String::new(),
            concepts: Vec::new(),
        }];
        let learning =
            LearningRepo::create(store, "Rust", None, None, UiLanguage::Es, None, &drafts).unwrap();
        let id = LearningRepo::detail(store, learning.id).unwrap().sections[0].id;
        if let Some(content) = content {
            store
                .with_conn(|c| c.execute("UPDATE sections SET content = ?1", [content]))
                .unwrap();
        }
        id
    }

    async fn propose(store: &Store, proposals: &Proposals, id: Uuid) -> Result<QuizRound> {
        propose_quiz(
            store,
            &MemorySecretStore::default(),
            HttpClients::new(HttpTimeouts::default()),
            &Operations::new(Arc::new(NullSink)),
            &Regenerations::default(),
            proposals,
            id,
        )
        .await
    }

    #[test]
    fn previous_prompts_only_from_newest_rounds() {
        let store = Store::open_in_memory().unwrap();
        let id = section(&store, Some("contenido"));
        for n in 0..5 {
            let mut draft = parse_question(&question(3, 0)).unwrap();
            draft.prompt = format!("ronda {n}");
            QuizRepo::add_round(&store, id, vec![draft]).unwrap();
        }
        let prompts = previous_prompts(QuizRepo::rounds(&store, id).unwrap());
        assert_eq!(prompts, ["ronda 4", "ronda 3", "ronda 2"]);
    }

    #[tokio::test]
    async fn propose_quiz_refuses_without_content() {
        let store = Store::open_in_memory().unwrap();
        let id = section(&store, None);
        let err = propose(&store, &Proposals::quiz(), id).await.unwrap_err();
        assert!(matches!(err, Error::InvalidInput(m) if m.contains("no tiene contenido")));
    }

    #[test]
    fn propose_quiz_refuses_while_another_is_running() {
        let proposals = Proposals::quiz();
        let (section, learning) = (Uuid::new_v4(), Uuid::new_v4());
        let _first = proposals.begin(section, learning).unwrap();
        let err = proposals.begin(section, learning).err().unwrap();
        assert!(matches!(err, Error::InvalidInput(m) if m.contains("ronda de preguntas")));
    }
}
