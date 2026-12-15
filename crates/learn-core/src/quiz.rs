//! Práctica con preguntas de decisión: rondas guardadas por sección, sus
//! intentos y las sugerencias a Repasar de lo que se falla.

use rusqlite::{Connection, Row, params};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::learnings::{count_at, now, unreadable, uuid_at};
use crate::review::{
    Concept, ConceptKind, ConceptRepo, ConceptSource, ConceptStatus, NewConcept, SuggestionReason,
    local_today, parse_time, same_name, serialize_time,
};
use crate::store::Store;
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizOption {
    pub text: String,
    pub why: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizQuestion {
    pub id: Uuid,
    pub position: u32,
    pub prompt: String,
    pub concept: String,
    pub options: Vec<QuizOption>,
    pub best: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizAttempt {
    pub id: Uuid,
    pub round_id: Uuid,
    pub answers: Vec<u32>,
    pub correct: u32,
    pub total: u32,
    #[serde(serialize_with = "serialize_time")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizRound {
    pub id: Uuid,
    pub section_id: Uuid,
    pub position: u32,
    pub questions: Vec<QuizQuestion>,
    pub last_attempt: Option<QuizAttempt>,
    #[serde(serialize_with = "serialize_time")]
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuizResult {
    pub attempt: QuizAttempt,
    pub suggested: Vec<Concept>,
}

/// Una pregunta ya validada, por guardar.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))] // lo usa la propuesta de rondas (tarea 3); quitar al usarlo
pub(crate) struct QuestionDraft {
    pub prompt: String,
    pub concept: String,
    pub options: Vec<QuizOption>,
    pub best: u32,
}

pub struct QuizRepo;

fn json_at<T: serde::de::DeserializeOwned>(r: &Row, index: usize) -> rusqlite::Result<T> {
    let raw: String = r.get(index)?;
    serde_json::from_str(&raw).map_err(|e| unreadable(index, format!("JSON ilegible: {e}")))
}

fn time_at(r: &Row, index: usize) -> rusqlite::Result<OffsetDateTime> {
    let raw: String = r.get(index)?;
    parse_time(&raw).ok_or_else(|| unreadable(index, format!("fecha ilegible ({raw})")))
}

fn attempt_from_row(r: &Row) -> rusqlite::Result<QuizAttempt> {
    Ok(QuizAttempt {
        id: uuid_at(r, 0)?,
        round_id: uuid_at(r, 1)?,
        answers: json_at(r, 2)?,
        correct: count_at(r, 3)?,
        total: count_at(r, 4)?,
        created_at: time_at(r, 5)?,
    })
}

const ATTEMPT_COLUMNS: &str = "id, round_id, answers, correct, total, created_at";

fn questions_in(conn: &Connection, round_id: Uuid) -> Result<Vec<QuizQuestion>> {
    let mut stmt = conn.prepare(
        "SELECT id, position, prompt, concept, options, best FROM quiz_questions
         WHERE round_id = ?1 ORDER BY position",
    )?;
    let rows = stmt.query_map([round_id.to_string()], |r| {
        Ok(QuizQuestion {
            id: uuid_at(r, 0)?,
            position: count_at(r, 1)?,
            prompt: r.get(2)?,
            concept: r.get(3)?,
            options: json_at(r, 4)?,
            best: count_at(r, 5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn last_attempt_in(conn: &Connection, round_id: Uuid) -> Result<Option<QuizAttempt>> {
    let sql = format!(
        "SELECT {ATTEMPT_COLUMNS} FROM quiz_attempts WHERE round_id = ?1
         ORDER BY created_at DESC, rowid DESC LIMIT 1"
    );
    match conn.query_row(&sql, [round_id.to_string()], attempt_from_row) {
        Ok(a) => Ok(Some(a)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

impl QuizRepo {
    #[cfg_attr(not(test), allow(dead_code))] // lo usa la propuesta de rondas (tarea 3); quitar al usarlo
    pub(crate) fn add_round(
        store: &Store,
        section_id: Uuid,
        drafts: Vec<QuestionDraft>,
    ) -> Result<QuizRound> {
        let id = Uuid::new_v4();
        store.with_tx(|conn| {
            Self::require_section(conn, section_id)?;
            let ts = now()?;
            conn.execute(
                "INSERT INTO quiz_rounds(id, section_id, position, created_at)
                 VALUES (?1, ?2, (SELECT COALESCE(MAX(position), 0) + 1
                                  FROM quiz_rounds WHERE section_id = ?2), ?3)",
                params![id.to_string(), section_id.to_string(), ts],
            )?;
            for (i, d) in drafts.iter().enumerate() {
                conn.execute(
                    "INSERT INTO quiz_questions(id, round_id, position, prompt, concept, options, best)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        Uuid::new_v4().to_string(),
                        id.to_string(),
                        i as i64 + 1,
                        d.prompt,
                        d.concept,
                        serde_json::to_string(&d.options)
                            .map_err(|e| Error::Internal(e.to_string()))?,
                        d.best,
                    ],
                )?;
            }
            Self::round_in(conn, id)
        })
    }

    /// Las rondas de la sección, la más reciente primero.
    pub fn rounds(store: &Store, section_id: Uuid) -> Result<Vec<QuizRound>> {
        store.with_tx(|conn| {
            Self::require_section(conn, section_id)?;
            let mut stmt = conn.prepare(
                "SELECT id FROM quiz_rounds WHERE section_id = ?1 ORDER BY position DESC",
            )?;
            let ids: Vec<Uuid> = stmt
                .query_map([section_id.to_string()], |r| uuid_at(r, 0))?
                .collect::<rusqlite::Result<_>>()?;
            ids.into_iter().map(|id| Self::round_in(conn, id)).collect()
        })
    }

    /// Corrige la ronda, guarda el intento y sugiere a Repasar el concepto
    /// de cada pregunta fallada (una vez por concepto).
    pub fn finish(store: &Store, round_id: Uuid, answers: Vec<u32>) -> Result<QuizResult> {
        store.with_tx(|conn| {
            let round = Self::round_in(conn, round_id)?;
            let questions = &round.questions;
            if answers.len() != questions.len()
                || answers
                    .iter()
                    .zip(questions)
                    .any(|(a, q)| *a as usize >= q.options.len())
            {
                return Err(Error::InvalidInput(
                    "las respuestas no encajan con las preguntas de la ronda".into(),
                ));
            }
            let failed: Vec<&str> = answers
                .iter()
                .zip(questions)
                .filter(|(a, q)| **a != q.best)
                .map(|(_, q)| q.concept.as_str())
                .collect();
            let attempt_id = Uuid::new_v4();
            let ts = now()?;
            let total = u32::try_from(questions.len()).unwrap_or(u32::MAX);
            let correct = total - u32::try_from(failed.len()).unwrap_or(u32::MAX);
            conn.execute(
                "INSERT INTO quiz_attempts(id, round_id, answers, correct, total, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    attempt_id.to_string(),
                    round_id.to_string(),
                    serde_json::to_string(&answers).map_err(|e| Error::Internal(e.to_string()))?,
                    correct,
                    total,
                    ts
                ],
            )?;
            let attempt = conn.query_row(
                &format!("SELECT {ATTEMPT_COLUMNS} FROM quiz_attempts WHERE id = ?1"),
                [attempt_id.to_string()],
                attempt_from_row,
            )?;
            let suggested = suggest_best_effort(conn, round.section_id, &failed)
                .into_iter()
                .map(|id| ConceptRepo::get_in(conn, id))
                .collect::<Result<Vec<_>>>()?;
            Ok(QuizResult { attempt, suggested })
        })
    }

    fn require_section(conn: &Connection, section_id: Uuid) -> Result<()> {
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sections WHERE id = ?1",
            [section_id.to_string()],
            |r| r.get(0),
        )?;
        if n == 0 {
            return Err(Error::NotFound(format!("sección {section_id}")));
        }
        Ok(())
    }

    fn round_in(conn: &Connection, id: Uuid) -> Result<QuizRound> {
        let (section_id, position, created_at) = conn
            .query_row(
                "SELECT section_id, position, created_at FROM quiz_rounds WHERE id = ?1",
                [id.to_string()],
                |r| Ok((uuid_at(r, 0)?, count_at(r, 1)?, time_at(r, 2)?)),
            )
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => {
                    Error::NotFound(format!("ronda de preguntas {id}"))
                }
                e => e.into(),
            })?;
        Ok(QuizRound {
            id,
            section_id,
            position,
            questions: questions_in(conn, id)?,
            last_attempt: last_attempt_in(conn, id)?,
            created_at,
        })
    }
}

/// Un fallo al sugerir nunca estropea el intento: va en un savepoint, y si
/// falla se avisa por la salida de error y no se sugiere nada.
fn suggest_best_effort(conn: &Connection, section_id: Uuid, failed: &[&str]) -> Vec<Uuid> {
    if failed.is_empty() || conn.execute_batch("SAVEPOINT suggest_quiz").is_err() {
        return Vec::new();
    }
    match suggest_in(conn, section_id, failed) {
        Ok(ids) => {
            let _ = conn.execute_batch("RELEASE suggest_quiz");
            ids
        }
        Err(err) => {
            eprintln!(
                "language-asist-learn: no se pudo sugerir el repaso de la sección {section_id}: {err}"
            );
            let _ = conn.execute_batch("ROLLBACK TO suggest_quiz; RELEASE suggest_quiz");
            Vec::new()
        }
    }
}

fn suggest_in(conn: &Connection, section_id: Uuid, failed: &[&str]) -> Result<Vec<Uuid>> {
    let learning_id: String = conn.query_row(
        "SELECT learning_id FROM sections WHERE id = ?1",
        [section_id.to_string()],
        |r| r.get(0),
    )?;
    let learning_id = Uuid::parse_str(&learning_id).map_err(|e| Error::Internal(e.to_string()))?;
    let mut names: Vec<String> = conn
        .prepare("SELECT name FROM concepts WHERE learning_id = ?1")?
        .query_map([learning_id.to_string()], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut created = Vec::new();
    for concept in failed {
        let name = concept.trim();
        if name.is_empty() || names.iter().any(|n| same_name(n, name)) {
            continue;
        }
        created.push(ConceptRepo::insert_in(
            conn,
            NewConcept {
                learning_id,
                section_id: Some(section_id),
                exercise_id: None,
                kind: ConceptKind::Theory,
                name: name.to_string(),
                note: None,
                status: ConceptStatus::Suggested,
                source: ConceptSource::Auto,
                reason: Some(SuggestionReason::Quiz),
                due_on: local_today(),
            },
        )?);
        names.push(name.to_string());
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::learnings::{LearningRepo, SectionDraft};
    use crate::settings::UiLanguage;

    fn plan(store: &Store, sections: usize) -> (Uuid, Vec<Uuid>) {
        let drafts: Vec<_> = (0..sections)
            .map(|i| SectionDraft {
                title: format!("S{i}"),
                goal: String::new(),
                concepts: Vec::new(),
            })
            .collect();
        let learning =
            LearningRepo::create(store, "Rust", None, None, UiLanguage::Es, None, &drafts).unwrap();
        let detail = LearningRepo::detail(store, learning.id).unwrap();
        (learning.id, detail.sections.iter().map(|s| s.id).collect())
    }

    fn draft(concept: &str, best: u32) -> QuestionDraft {
        QuestionDraft {
            prompt: "¿Qué haces?".into(),
            concept: concept.into(),
            options: (0..3)
                .map(|i| QuizOption {
                    text: format!("op{i}"),
                    why: format!("porque{i}"),
                })
                .collect(),
            best,
        }
    }

    fn round(store: &Store, section: Uuid, concepts: &[&str]) -> QuizRound {
        let drafts = concepts
            .iter()
            .enumerate()
            .map(|(i, c)| draft(c, i as u32))
            .collect();
        QuizRepo::add_round(store, section, drafts).unwrap()
    }

    fn attempts(store: &Store) -> i64 {
        store
            .with_conn(|c| c.query_row("SELECT COUNT(*) FROM quiz_attempts", [], |r| r.get(0)))
            .unwrap()
    }

    #[test]
    fn add_round_and_list_newest_first() {
        let store = Store::open_in_memory().unwrap();
        let (_, s) = plan(&store, 1);
        round(&store, s[0], &["A"]);
        round(&store, s[0], &["A", "B"]);
        let rounds = QuizRepo::rounds(&store, s[0]).unwrap();
        assert_eq!(rounds[0].position, 2);
        assert_eq!(rounds[1].position, 1);
        assert_eq!(rounds[0].questions.len(), 2);
        assert_eq!(rounds[0].questions[1].position, 2);
        assert_eq!(rounds[0].questions[1].concept, "B");
        assert!(rounds[0].last_attempt.is_none());
    }

    #[test]
    fn finish_counts_correct_and_saves_attempt() {
        let store = Store::open_in_memory().unwrap();
        let (_, s) = plan(&store, 1);
        let r = round(&store, s[0], &["A", "B", "C"]);
        let result = QuizRepo::finish(&store, r.id, vec![0, 2, 2]).unwrap();
        assert_eq!((result.attempt.correct, result.attempt.total), (2, 3));
        let rounds = QuizRepo::rounds(&store, s[0]).unwrap();
        assert_eq!(rounds[0].last_attempt, Some(result.attempt));
    }

    #[test]
    fn finish_rejects_bad_answers() {
        let store = Store::open_in_memory().unwrap();
        let (_, s) = plan(&store, 1);
        let r = round(&store, s[0], &["A", "B", "C"]);
        for answers in [vec![0, 1], vec![0, 1, 9]] {
            assert!(matches!(
                QuizRepo::finish(&store, r.id, answers),
                Err(Error::InvalidInput(_))
            ));
        }
        assert_eq!(attempts(&store), 0);
        assert!(matches!(
            QuizRepo::finish(&store, Uuid::new_v4(), vec![]),
            Err(Error::NotFound(_))
        ));
    }

    #[test]
    fn failed_questions_suggest_one_theory_concept_each() {
        let store = Store::open_in_memory().unwrap();
        let (_, s) = plan(&store, 1);
        let r = round(&store, s[0], &["Caché", "caché ", "Índices"]);
        let result = QuizRepo::finish(&store, r.id, vec![2, 2, 0]).unwrap();
        assert_eq!(result.suggested.len(), 2);
        for c in &result.suggested {
            assert_eq!(c.kind, ConceptKind::Theory);
            assert_eq!(c.status, ConceptStatus::Suggested);
            assert_eq!(c.source, ConceptSource::Auto);
            assert_eq!(c.reason, Some(SuggestionReason::Quiz));
            assert_eq!(c.section_id, Some(s[0]));
            assert_eq!(c.due_on, local_today());
        }
        assert_eq!(result.suggested[0].name, "Caché");
    }

    #[test]
    fn no_suggestion_when_concept_exists() {
        let store = Store::open_in_memory().unwrap();
        let (learning_id, s) = plan(&store, 1);
        store
            .with_tx(|c| {
                ConceptRepo::insert_in(
                    c,
                    NewConcept {
                        learning_id,
                        section_id: None,
                        exercise_id: None,
                        kind: ConceptKind::Practice,
                        name: "Caché".into(),
                        note: None,
                        status: ConceptStatus::Dismissed,
                        source: ConceptSource::Auto,
                        reason: None,
                        due_on: local_today(),
                    },
                )
            })
            .unwrap();
        let r = round(&store, s[0], &["caché", "B"]);
        assert_eq!(
            QuizRepo::finish(&store, r.id, vec![2, 1])
                .unwrap()
                .suggested
                .len(),
            0
        );
        assert_eq!(
            QuizRepo::finish(&store, r.id, vec![0, 1])
                .unwrap()
                .suggested
                .len(),
            0
        );
    }

    #[test]
    fn deleting_section_deletes_rounds() {
        let store = Store::open_in_memory().unwrap();
        let (_, s) = plan(&store, 2);
        round(&store, s[0], &["A"]);
        LearningRepo::remove_section(&store, s[0]).unwrap();
        assert!(matches!(
            QuizRepo::rounds(&store, s[0]),
            Err(Error::NotFound(_))
        ));
        let rows: i64 = store
            .with_conn(|c| c.query_row("SELECT COUNT(*) FROM quiz_questions", [], |r| r.get(0)))
            .unwrap();
        assert_eq!(rows, 0);
    }
}
