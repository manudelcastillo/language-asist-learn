//! Lo que hace el usuario con sus conceptos de repaso (apuntarlos, aceptar
//! o descartar sugerencias, editarlos, calificarlos, rehacer un ejercicio)
//! y la detección automática de los ejercicios donde se ha atascado. La
//! fachada [`crate::App`] solo delega aquí.

use rusqlite::{Connection, OptionalExtension};
use uuid::Uuid;

use super::{
    CardInput, Concept, ConceptChange, ConceptKind, ConceptRepo, ConceptSource, ConceptStatus,
    Grade, MAX_CARDS, NewConcept, SuggestionReason, local_today, parse_time, same_name, schedule,
};
use crate::exercises::{ExerciseRepo, ExerciseStatus};
use crate::learnings::{count_at, now};
use crate::store::Store;
use crate::{Error, Result};

/// Longitud del nombre de un concepto creado solo desde el texto.
const NAME_FROM_NOTE_CHARS: usize = 80;
/// "Comprobar" fallidos que hacen sugerir un ejercicio.
const FAILED_CHECKS_TO_SUGGEST: u32 = 2;

const NO_NAME: &str = "elige al menos un concepto o escribe qué no te queda claro";
const NOT_PREPARED: &str = "el ejercicio aún no está preparado";
const NOT_ACTIVE: &str = "el concepto no está en tus repasos";
const NOT_SUGGESTED: &str = "el concepto no es una sugerencia";
const NOT_PRACTICE: &str = "el concepto no tiene un ejercicio que rehacer";
const PRACTICE_CARDS: &str = "un concepto práctico no tiene tarjetas";
const TOO_MANY_CARDS: &str = "un concepto tiene como mucho 3 tarjetas";
const EMPTY_CARD: &str = "cada tarjeta necesita pregunta y respuesta";

/// El texto sin espacios alrededor; vacío es `None`.
fn clean(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

fn section_learning_in(conn: &Connection, section_id: Uuid) -> Result<Uuid> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT learning_id FROM sections WHERE id = ?1",
            [section_id.to_string()],
            |r| r.get(0),
        )
        .optional()?;
    let raw = raw.ok_or_else(|| Error::NotFound(format!("sección {section_id}")))?;
    Uuid::parse_str(&raw).map_err(|e| Error::Db(format!("id ilegible ({raw}): {e}")))
}

/// "Me cuesta" en una lección: un concepto teórico activo por nombre (sin
/// espacios alrededor; los vacíos y los repetidos sin distinguir mayúsculas
/// se ignoran), cada uno con la nota. Sin nombres, el nombre es la nota
/// cortada a 80 caracteres. Si el plan ya tiene uno activo con ese nombre,
/// no se duplica: se le añade la nota si es nueva. Devuelve los conceptos
/// afectados, en el orden dado, y los ids de los que se han creado.
pub(crate) fn add_section_concepts(
    store: &Store,
    section_id: Uuid,
    names: Vec<String>,
    note: Option<String>,
) -> Result<(Vec<Concept>, Vec<Uuid>)> {
    let note = clean(note);
    let mut unique: Vec<String> = Vec::new();
    for name in names {
        let name = name.trim();
        if !name.is_empty() && !unique.iter().any(|u| same_name(u, name)) {
            unique.push(name.to_owned());
        }
    }
    if unique.is_empty() {
        let Some(note) = &note else {
            return Err(Error::InvalidInput(NO_NAME.into()));
        };
        let cut: String = note.chars().take(NAME_FROM_NOTE_CHARS).collect();
        unique.push(cut.trim_end().to_owned());
    }
    store.with_tx(|conn| {
        let learning_id = section_learning_in(conn, section_id)?;
        let mut ids = Vec::with_capacity(unique.len());
        let mut created = Vec::new();
        for name in unique {
            let id = match ConceptRepo::find_active_theory_in(conn, learning_id, &name)? {
                Some(existing) => {
                    if let Some(note) = merged_note(existing.note, note.as_deref()) {
                        let change = ConceptChange {
                            note: Some(Some(note)),
                            ..Default::default()
                        };
                        ConceptRepo::update_in(conn, existing.id, change)?;
                    }
                    existing.id
                }
                None => {
                    let id = ConceptRepo::insert_in(
                        conn,
                        NewConcept {
                            learning_id,
                            section_id: Some(section_id),
                            exercise_id: None,
                            kind: ConceptKind::Theory,
                            name,
                            note: note.clone(),
                            status: ConceptStatus::Active,
                            source: ConceptSource::Manual,
                            reason: None,
                            due_on: local_today(),
                        },
                    )?;
                    created.push(id);
                    id
                }
            };
            ids.push(id);
        }
        let concepts = ids
            .into_iter()
            .map(|id| ConceptRepo::get_in(conn, id))
            .collect::<Result<Vec<_>>>()?;
        Ok((concepts, created))
    })
}

/// La nota que queda al añadir `new` a `current`; `None` si no cambia.
fn merged_note(current: Option<String>, new: Option<&str>) -> Option<String> {
    let new = new?;
    match current {
        None => Some(new.to_owned()),
        Some(current) if current == new => None,
        Some(current) => Some(format!("{current}\n\n{new}")),
    }
}

/// "Me cuesta" en un ejercicio preparado: un concepto práctico activo con
/// su título. Si ya hay uno para el ejercicio, lo activa si estaba
/// sugerido o descartado y lo devuelve.
pub(crate) fn add_exercise_concept(store: &Store, exercise_id: Uuid) -> Result<Concept> {
    store.with_tx(|conn| {
        let exercise = ExerciseRepo::get_in(conn, exercise_id)?;
        if !matches!(
            exercise.status,
            ExerciseStatus::Ready | ExerciseStatus::Passed
        ) {
            return Err(Error::InvalidInput(NOT_PREPARED.into()));
        }
        let id = match ConceptRepo::find_for_exercise_in(conn, exercise_id)? {
            Some(existing) => {
                if existing.status != ConceptStatus::Active {
                    activate_in(conn, existing.id)?;
                }
                existing.id
            }
            None => ConceptRepo::insert_in(
                conn,
                NewConcept {
                    learning_id: exercise.learning_id,
                    section_id: exercise.section_id,
                    exercise_id: Some(exercise_id),
                    kind: ConceptKind::Practice,
                    name: exercise.title,
                    note: None,
                    status: ConceptStatus::Active,
                    source: ConceptSource::Manual,
                    reason: None,
                    due_on: local_today(),
                },
            )?,
        };
        ConceptRepo::get_in(conn, id)
    })
}

/// Activo, en la caja 0 y para hoy.
fn activate_in(conn: &Connection, id: Uuid) -> Result<()> {
    ConceptRepo::update_in(
        conn,
        id,
        ConceptChange {
            status: Some(ConceptStatus::Active),
            level: Some(0),
            due_on: Some(local_today()),
            ..Default::default()
        },
    )
}

/// Acepta una sugerencia (o recupera un descartado): pasa a tus repasos
/// para hoy. Si ya estaba activo no cambia nada. Devuelve el concepto y si
/// se ha activado ahora.
pub(crate) fn accept_concept(store: &Store, id: Uuid) -> Result<(Concept, bool)> {
    store.with_tx(|conn| {
        let activated = ConceptRepo::get_in(conn, id)?.status != ConceptStatus::Active;
        if activated {
            activate_in(conn, id)?;
        }
        Ok((ConceptRepo::get_in(conn, id)?, activated))
    })
}

/// Descarta una sugerencia: se conserva para no volver a sugerirla. Si ya
/// estaba descartada no cambia nada; un activo no se descarta (se borra).
pub(crate) fn dismiss_concept(store: &Store, id: Uuid) -> Result<Concept> {
    store.with_tx(|conn| {
        match ConceptRepo::get_in(conn, id)?.status {
            ConceptStatus::Suggested => {
                let change = ConceptChange {
                    status: Some(ConceptStatus::Dismissed),
                    ..Default::default()
                };
                ConceptRepo::update_in(conn, id, change)?;
            }
            ConceptStatus::Dismissed => {}
            ConceptStatus::Active => return Err(Error::InvalidInput(NOT_SUGGESTED.into())),
        }
        ConceptRepo::get_in(conn, id)
    })
}

/// Cambia el nombre (no vacío) y la nota (vacía la quita).
pub(crate) fn update_concept(
    store: &Store,
    id: Uuid,
    name: String,
    note: Option<String>,
) -> Result<Concept> {
    store.with_tx(|conn| {
        let change = ConceptChange {
            name: Some(name),
            note: Some(clean(note)),
            ..Default::default()
        };
        ConceptRepo::update_in(conn, id, change)?;
        ConceptRepo::get_in(conn, id)
    })
}

/// Sustituye las tarjetas de un concepto teórico: como mucho 3, cada una
/// con pregunta y respuesta (sin espacios alrededor). Sin ninguna, el
/// repaso ofrece generarlas. `before_write` se llama una vez comprobado
/// todo, justo antes de guardar (la fachada cancela ahí la generación en
/// curso: la edición a mano gana).
pub(crate) fn set_concept_cards(
    store: &Store,
    id: Uuid,
    cards: Vec<CardInput>,
    before_write: impl FnOnce(),
) -> Result<Concept> {
    if cards.len() > MAX_CARDS {
        return Err(Error::InvalidInput(TOO_MANY_CARDS.into()));
    }
    let cards = cards
        .into_iter()
        .map(|card| {
            let question = card.question.trim().to_owned();
            let answer = card.answer.trim().to_owned();
            if question.is_empty() || answer.is_empty() {
                return Err(Error::InvalidInput(EMPTY_CARD.into()));
            }
            Ok(CardInput { question, answer })
        })
        .collect::<Result<Vec<_>>>()?;
    store.with_tx(|conn| {
        if ConceptRepo::get_in(conn, id)?.kind == ConceptKind::Practice {
            return Err(Error::InvalidInput(PRACTICE_CARDS.into()));
        }
        before_write();
        ConceptRepo::replace_cards_in(conn, id, &cards)?;
        ConceptRepo::get_in(conn, id)
    })
}

pub(crate) fn delete_concept(store: &Store, id: Uuid) -> Result<()> {
    store.with_tx(|conn| ConceptRepo::delete_in(conn, id))
}

/// El concepto, si está activo; si no, `InvalidInput`.
fn active_in(conn: &Connection, id: Uuid) -> Result<Concept> {
    let concept = ConceptRepo::get_in(conn, id)?;
    if concept.status != ConceptStatus::Active {
        return Err(Error::InvalidInput(NOT_ACTIVE.into()));
    }
    Ok(concept)
}

/// Vuelve a empezar un concepto activo: caja 0, para hoy.
pub(crate) fn restart_concept(store: &Store, id: Uuid) -> Result<Concept> {
    store.with_tx(|conn| {
        active_in(conn, id)?;
        let change = ConceptChange {
            level: Some(0),
            due_on: Some(local_today()),
            review_started_at: Some(None),
            ..Default::default()
        };
        ConceptRepo::update_in(conn, id, change)?;
        ConceptRepo::get_in(conn, id)
    })
}

/// Califica un repaso de un concepto activo: nueva caja y fecha según la
/// programación por cajas desde hoy, una fila de historial y fin del
/// repaso práctico en curso, si lo había.
pub(crate) fn grade_concept(store: &Store, id: Uuid, grade: Grade) -> Result<Concept> {
    store.with_tx(|conn| {
        let concept = active_in(conn, id)?;
        let (level, due_on) = schedule(concept.level, grade, local_today());
        let change = ConceptChange {
            level: Some(level),
            due_on: Some(due_on),
            review_started_at: Some(None),
            ..Default::default()
        };
        ConceptRepo::update_in(conn, id, change)?;
        ConceptRepo::add_review_in(conn, id, grade, concept.level, level)?;
        ConceptRepo::get_in(conn, id)
    })
}

/// "Rehacer ejercicio" de un concepto práctico activo: `reset` hace con su
/// ejercicio exactamente lo que hace "Restablecer archivos"; solo si va
/// bien se guarda la hora de inicio del repaso. Devuelve lo que devuelve
/// `reset` (el nombre de la copia).
pub(crate) fn begin_practice_review(
    store: &Store,
    id: Uuid,
    reset: impl FnOnce(Uuid) -> Result<Option<String>>,
) -> Result<Option<String>> {
    let concept = store.with_tx(|conn| active_in(conn, id))?;
    let exercise_id = match (concept.kind, concept.exercise_id) {
        (ConceptKind::Practice, Some(exercise_id)) => exercise_id,
        _ => return Err(Error::InvalidInput(NOT_PRACTICE.into())),
    };
    let backup = reset(exercise_id)?;
    // Con la misma precisión que la hora de los intentos.
    let started =
        parse_time(&now()?).ok_or_else(|| Error::Internal("hora actual ilegible".into()))?;
    store.with_tx(|conn| {
        let change = ConceptChange {
            review_started_at: Some(Some(started)),
            ..Default::default()
        };
        ConceptRepo::update_in(conn, id, change)
    })?;
    Ok(backup)
}

/// Detección automática, en la transacción que guarda un "Comprobar"
/// fallido o la pregunta de una pista: si el ejercicio acumula 2 o más
/// "Comprobar" con los tests en rojo (los de tiempo agotado no cuentan) o
/// se ha pedido alguna pista, y no tiene ya un concepto (en cualquier
/// estado), se sugiere uno práctico.
pub(crate) fn suggest_if_stuck_in(conn: &Connection, exercise_id: Uuid) -> Result<()> {
    if ConceptRepo::find_for_exercise_in(conn, exercise_id)?.is_some() {
        return Ok(());
    }
    let (failed_checks, hints) = conn.query_row(
        "SELECT
            (SELECT COUNT(*) FROM exercise_attempts
             WHERE exercise_id = ?1 AND kind = 'check' AND passed = 0 AND timed_out = 0),
            (SELECT COUNT(*) FROM exercise_messages
             WHERE exercise_id = ?1 AND role = 'user')",
        [exercise_id.to_string()],
        |r| Ok((count_at(r, 0)?, count_at(r, 1)?)),
    )?;
    let reason = if failed_checks >= FAILED_CHECKS_TO_SUGGEST {
        SuggestionReason::FailedChecks
    } else if hints > 0 {
        SuggestionReason::Hint
    } else {
        return Ok(());
    };
    let exercise = ExerciseRepo::get_in(conn, exercise_id)?;
    ConceptRepo::insert_in(
        conn,
        NewConcept {
            learning_id: exercise.learning_id,
            section_id: exercise.section_id,
            exercise_id: Some(exercise_id),
            kind: ConceptKind::Practice,
            name: exercise.title,
            note: None,
            status: ConceptStatus::Suggested,
            source: ConceptSource::Auto,
            reason: Some(reason),
            due_on: local_today(),
        },
    )?;
    Ok(())
}

/// Como `suggest_if_stuck_in`, pero un fallo de la detección nunca estropea
/// lo que se está guardando: va dentro de un savepoint (sigue en la misma
/// transacción cuando funciona), si falla se deshace solo la detección, se
/// avisa por la salida de error y la transacción continúa.
pub(crate) fn suggest_if_stuck_best_effort(conn: &Connection, exercise_id: Uuid) {
    if conn.execute_batch("SAVEPOINT suggest_stuck").is_err() {
        return;
    }
    match suggest_if_stuck_in(conn, exercise_id) {
        Ok(()) => {
            let _ = conn.execute_batch("RELEASE suggest_stuck");
        }
        Err(err) => {
            eprintln!(
                "language-asist-learn: no se pudo sugerir el repaso del ejercicio {exercise_id}: {err}"
            );
            let _ = conn.execute_batch("ROLLBACK TO suggest_stuck; RELEASE suggest_stuck");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exercises::{AttemptKind, Difficulty, MessageRole, NewAttempt, OutlineDraft};
    use crate::learnings::{LearningRepo, SectionDraft};
    use crate::settings::UiLanguage;

    fn exercise(store: &Store) -> Uuid {
        let learning = LearningRepo::create(
            store,
            "Rust",
            None,
            None,
            UiLanguage::Es,
            None,
            &[SectionDraft {
                title: "S".into(),
                goal: String::new(),
                concepts: Vec::new(),
            }],
        )
        .unwrap();
        ExerciseRepo::add_outlines(
            store,
            learning.id,
            None,
            vec![OutlineDraft {
                title: "Préstamos".into(),
                goal: "g".into(),
                difficulty: Difficulty::Easy,
            }],
        )
        .unwrap()[0]
            .id
    }

    fn attempt(store: &Store, id: Uuid, kind: AttemptKind, passed: Option<bool>, timed_out: bool) {
        let attempt = NewAttempt {
            kind,
            passed,
            exit_code: None,
            timed_out,
            duration_ms: 1,
            output: String::new(),
        };
        ExerciseRepo::add_attempt(store, id, attempt).unwrap();
    }

    fn suggested(store: &Store, id: Uuid) -> Option<Concept> {
        store
            .with_tx(|c| {
                suggest_if_stuck_in(c, id)?;
                ConceptRepo::find_for_exercise_in(c, id)
            })
            .unwrap()
    }

    /// Si la detección falla (aquí, sin la tabla de conceptos), lo demás de la
    /// transacción se guarda igualmente.
    #[test]
    fn a_failing_detection_does_not_break_the_transaction() {
        let store = Store::open_in_memory().unwrap();
        let id = exercise(&store);
        store
            .with_conn(|c| {
                c.execute_batch("PRAGMA foreign_keys = OFF; DROP TABLE concepts;")?;
                Ok(())
            })
            .unwrap();
        store
            .with_tx(|c| {
                suggest_if_stuck_best_effort(c, id);
                ExerciseRepo::add_message_in(c, id, MessageRole::User, "pista")
            })
            .unwrap();
        let messages = store
            .with_conn(|c| {
                c.query_row("SELECT COUNT(*) FROM exercise_messages", [], |r| {
                    r.get::<_, i64>(0)
                })
            })
            .unwrap();
        assert_eq!(messages, 1);
    }

    #[test]
    fn only_failed_checks_count() {
        let store = Store::open_in_memory().unwrap();
        let id = exercise(&store);
        assert!(suggested(&store, id).is_none());
        attempt(&store, id, AttemptKind::Check, Some(false), false);
        attempt(&store, id, AttemptKind::Check, Some(false), true);
        attempt(&store, id, AttemptKind::Check, Some(true), false);
        attempt(&store, id, AttemptKind::Run, Some(false), false);
        attempt(&store, id, AttemptKind::Run, None, false);
        assert!(suggested(&store, id).is_none());
        attempt(&store, id, AttemptKind::Check, Some(false), false);
        let concept = suggested(&store, id).unwrap();
        assert_eq!(concept.reason, Some(SuggestionReason::FailedChecks));
        assert_eq!(concept.status, ConceptStatus::Suggested);
        assert_eq!(concept.source, ConceptSource::Auto);
        assert_eq!(concept.due_on, local_today());
    }

    #[test]
    fn a_hint_suggests_and_nothing_duplicates() {
        let store = Store::open_in_memory().unwrap();
        let id = exercise(&store);
        ExerciseRepo::add_message(&store, id, MessageRole::Assistant, "hola").unwrap();
        assert!(suggested(&store, id).is_none());
        ExerciseRepo::add_message(&store, id, MessageRole::User, "¿?").unwrap();
        let first = suggested(&store, id).unwrap();
        assert_eq!(first.reason, Some(SuggestionReason::Hint));
        attempt(&store, id, AttemptKind::Check, Some(false), false);
        attempt(&store, id, AttemptKind::Check, Some(false), false);
        let again = suggested(&store, id).unwrap();
        assert_eq!(again.id, first.id);
        assert_eq!(again.reason, Some(SuggestionReason::Hint));
    }

    #[test]
    fn merged_note_appends_only_new_text() {
        assert_eq!(merged_note(None, None), None);
        assert_eq!(merged_note(Some("a".into()), None), None);
        assert_eq!(merged_note(None, Some("b")), Some("b".into()));
        assert_eq!(merged_note(Some("b".into()), Some("b")), None);
        assert_eq!(
            merged_note(Some("a".into()), Some("b")),
            Some("a\n\nb".into())
        );
    }
}
