//! Persistencia de los conceptos de repaso, sus tarjetas y su historial.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter, types::Value};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{
    Card, CardInput, Concept, ConceptKind, ConceptSource, ConceptStatus, Grade, ReviewSummary,
    SuggestionReason, format_date, format_time, parse_date, parse_time, same_name,
};
use crate::learnings::{count_at, opt_uuid_at, unreadable, uuid_at};
use crate::store::{db_enum, db_value, now};
use crate::{Error, Result};

/// Un concepto por crear. Nace en la caja 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewConcept {
    pub learning_id: Uuid,
    pub section_id: Option<Uuid>,
    pub exercise_id: Option<Uuid>,
    pub kind: ConceptKind,
    pub name: String,
    pub note: Option<String>,
    pub status: ConceptStatus,
    pub source: ConceptSource,
    pub reason: Option<SuggestionReason>,
    pub due_on: Date,
}

/// Cambios sobre un concepto: lo que es `None` no se toca; en los campos
/// anulables, `Some(None)` los vacía.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConceptChange {
    pub exercise_id: Option<Option<Uuid>>,
    pub kind: Option<ConceptKind>,
    pub name: Option<String>,
    pub note: Option<Option<String>>,
    pub status: Option<ConceptStatus>,
    pub reason: Option<Option<SuggestionReason>>,
    pub level: Option<u8>,
    pub due_on: Option<Date>,
    pub review_started_at: Option<Option<OffsetDateTime>>,
}

const CONCEPT_SELECT: &str = "SELECT c.id, c.learning_id, l.technology, c.section_id, s.title,
        c.exercise_id, e.title, c.kind, c.name, c.note, c.status, c.source, c.reason, c.level,
        c.due_on, c.reviewed_at, c.review_started_at,
        (SELECT COUNT(*) FROM concept_reviews r WHERE r.concept_id = c.id),
        c.created_at, c.updated_at
     FROM concepts c
     JOIN learnings l ON l.id = c.learning_id
     LEFT JOIN sections s ON s.id = c.section_id
     LEFT JOIN exercises e ON e.id = c.exercise_id";

fn time_at(r: &Row, index: usize) -> rusqlite::Result<OffsetDateTime> {
    let raw: String = r.get(index)?;
    parse_time(&raw).ok_or_else(|| unreadable(index, format!("fecha ilegible ({raw})")))
}

fn opt_time_at(r: &Row, index: usize) -> rusqlite::Result<Option<OffsetDateTime>> {
    let raw: Option<String> = r.get(index)?;
    raw.map(|raw| {
        parse_time(&raw).ok_or_else(|| unreadable(index, format!("fecha ilegible ({raw})")))
    })
    .transpose()
}

fn concept_from_row(r: &Row) -> rusqlite::Result<Concept> {
    let due: String = r.get(14)?;
    let reason: Option<String> = r.get(12)?;
    let level: i64 = r.get(13)?;
    Ok(Concept {
        id: uuid_at(r, 0)?,
        learning_id: uuid_at(r, 1)?,
        technology: r.get(2)?,
        section_id: opt_uuid_at(r, 3)?,
        section_title: r.get(4)?,
        exercise_id: opt_uuid_at(r, 5)?,
        exercise_title: r.get(6)?,
        kind: db_enum(r.get(7)?, ConceptKind::Theory),
        name: r.get(8)?,
        note: r.get(9)?,
        status: db_enum(r.get(10)?, ConceptStatus::Active),
        source: db_enum(r.get(11)?, ConceptSource::Manual),
        reason: reason.map(|v| db_enum(v, SuggestionReason::Hint)),
        level: u8::try_from(level).expect("la tabla limita la caja a 0..=5"),
        due_on: parse_date(&due)
            .ok_or_else(|| unreadable(14, format!("fecha ilegible ({due})")))?,
        reviewed_at: opt_time_at(r, 15)?,
        review_started_at: opt_time_at(r, 16)?,
        review_count: count_at(r, 17)?,
        cards: Vec::new(),
        created_at: time_at(r, 18)?,
        updated_at: time_at(r, 19)?,
    })
}

fn not_found(id: Uuid) -> Error {
    Error::NotFound(format!("concepto {id}"))
}

/// Ejecuta la consulta y rellena las tarjetas de cada concepto, todas con
/// una sola consulta más.
fn query_concepts(conn: &Connection, sql: &str, args: Vec<Value>) -> Result<Vec<Concept>> {
    let mut stmt = conn.prepare(sql)?;
    let mut concepts = stmt
        .query_map(params_from_iter(args), concept_from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if concepts.is_empty() {
        return Ok(concepts);
    }
    // shortcut: un parámetro por concepto (SQLite admite 32766); si alguien
    // llega a tantos conceptos, pasar a una tabla temporal.
    let marks = vec!["?"; concepts.len()].join(", ");
    let mut stmt = conn.prepare(&format!(
        "SELECT concept_id, id, position, question, answer FROM concept_cards
         WHERE concept_id IN ({marks}) ORDER BY position"
    ))?;
    let ids = concepts.iter().map(|c| c.id.to_string());
    let mut cards: HashMap<Uuid, Vec<Card>> = HashMap::new();
    for card in stmt.query_map(params_from_iter(ids), |r| {
        Ok(Card {
            concept_id: uuid_at(r, 0)?,
            id: uuid_at(r, 1)?,
            position: count_at(r, 2)?,
            question: r.get(3)?,
            answer: r.get(4)?,
        })
    })? {
        let card = card?;
        cards.entry(card.concept_id).or_default().push(card);
    }
    for concept in &mut concepts {
        concept.cards = cards.remove(&concept.id).unwrap_or_default();
    }
    Ok(concepts)
}

pub struct ConceptRepo;

impl ConceptRepo {
    pub(crate) fn insert_in(conn: &Connection, new: NewConcept) -> Result<Uuid> {
        let name = new.name.trim();
        if name.is_empty() {
            return Err(Error::InvalidInput("el concepto no tiene nombre".into()));
        }
        let id = Uuid::new_v4();
        let ts = now()?;
        conn.execute(
            "INSERT INTO concepts(id, learning_id, section_id, exercise_id, kind, name, note,
                status, source, reason, level, due_on, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11, ?12, ?12)",
            params![
                id.to_string(),
                new.learning_id.to_string(),
                new.section_id.map(|s| s.to_string()),
                new.exercise_id.map(|e| e.to_string()),
                db_value(new.kind),
                name,
                new.note,
                db_value(new.status),
                db_value(new.source),
                new.reason.map(db_value),
                format_date(new.due_on),
                ts,
            ],
        )?;
        Ok(id)
    }

    pub(crate) fn get_in(conn: &Connection, id: Uuid) -> Result<Concept> {
        let sql = format!("{CONCEPT_SELECT} WHERE c.id = ?1");
        query_concepts(conn, &sql, vec![id.to_string().into()])?
            .into_iter()
            .next()
            .ok_or_else(|| not_found(id))
    }

    /// Todos los conceptos, por plan y nombre.
    pub(crate) fn list_in(conn: &Connection) -> Result<Vec<Concept>> {
        let sql =
            format!("{CONCEPT_SELECT} ORDER BY l.technology COLLATE NOCASE, c.name COLLATE NOCASE");
        query_concepts(conn, &sql, Vec::new())
    }

    /// Los activos que tocan hoy o antes, por fecha y plan.
    pub(crate) fn due_in(conn: &Connection, today: Date) -> Result<Vec<Concept>> {
        let sql = format!(
            "{CONCEPT_SELECT} WHERE c.status = 'active' AND c.due_on <= ?1
             ORDER BY c.due_on, l.technology COLLATE NOCASE, c.name COLLATE NOCASE"
        );
        query_concepts(conn, &sql, vec![format_date(today).into()])
    }

    pub(crate) fn summary_in(conn: &Connection, today: Date) -> Result<ReviewSummary> {
        let (due, suggested) = conn.query_row(
            "SELECT COALESCE(SUM(status = 'active' AND due_on <= ?1), 0),
                    COALESCE(SUM(status = 'suggested'), 0)
             FROM concepts",
            [format_date(today)],
            |r| Ok((count_at(r, 0)?, count_at(r, 1)?)),
        )?;
        Ok(ReviewSummary { due, suggested })
    }

    /// El concepto teórico activo del plan con ese nombre, sin distinguir
    /// mayúsculas (también fuera del ASCII: se compara en Rust con
    /// [`same_name`], no con `lower()` de SQLite).
    pub(crate) fn find_active_theory_in(
        conn: &Connection,
        learning_id: Uuid,
        name: &str,
    ) -> Result<Option<Concept>> {
        let sql = format!(
            "{CONCEPT_SELECT} WHERE c.learning_id = ?1 AND c.kind = 'theory'
             AND c.status = 'active' ORDER BY c.created_at, c.rowid"
        );
        let found = query_concepts(conn, &sql, vec![learning_id.to_string().into()])?;
        Ok(found.into_iter().find(|c| same_name(&c.name, name)))
    }

    /// El concepto de ese ejercicio, en cualquier estado.
    pub(crate) fn find_for_exercise_in(
        conn: &Connection,
        exercise_id: Uuid,
    ) -> Result<Option<Concept>> {
        let sql = format!("{CONCEPT_SELECT} WHERE c.exercise_id = ?1 LIMIT 1");
        let found = query_concepts(conn, &sql, vec![exercise_id.to_string().into()])?;
        Ok(found.into_iter().next())
    }

    pub(crate) fn update_in(conn: &Connection, id: Uuid, change: ConceptChange) -> Result<()> {
        let mut sets: Vec<&str> = Vec::new();
        let mut args: Vec<Value> = Vec::new();
        let mut set = |column: &'static str, value: Value| {
            sets.push(column);
            args.push(value);
        };
        let text = |s: Option<String>| s.map_or(Value::Null, Value::Text);
        if let Some(v) = change.exercise_id {
            set("exercise_id", text(v.map(|e| e.to_string())));
        }
        if let Some(v) = change.kind {
            set("kind", Value::Text(db_value(v)));
        }
        if let Some(v) = change.name {
            let name = v.trim().to_owned();
            if name.is_empty() {
                return Err(Error::InvalidInput("el concepto no tiene nombre".into()));
            }
            set("name", Value::Text(name));
        }
        if let Some(v) = change.note {
            set("note", text(v));
        }
        if let Some(v) = change.status {
            set("status", Value::Text(db_value(v)));
        }
        if let Some(v) = change.reason {
            set("reason", text(v.map(db_value)));
        }
        if let Some(v) = change.level {
            set("level", Value::Integer(i64::from(v)));
        }
        if let Some(v) = change.due_on {
            set("due_on", Value::Text(format_date(v)));
        }
        if let Some(v) = change.review_started_at {
            set("review_started_at", text(v.map(format_time)));
        }
        set("updated_at", Value::Text(now()?));
        let assignments = sets
            .iter()
            .enumerate()
            .map(|(i, column)| format!("{column} = ?{}", i + 1))
            .collect::<Vec<_>>()
            .join(", ");
        args.push(Value::Text(id.to_string()));
        let sql = format!(
            "UPDATE concepts SET {assignments} WHERE id = ?{}",
            args.len()
        );
        let changed = conn.execute(&sql, params_from_iter(args))?;
        if changed == 0 {
            return Err(not_found(id));
        }
        Ok(())
    }

    /// Sustituye las tarjetas del concepto, numeradas en el orden dado.
    pub(crate) fn replace_cards_in(conn: &Connection, id: Uuid, cards: &[CardInput]) -> Result<()> {
        let exists = conn
            .query_row(
                "SELECT 1 FROM concepts WHERE id = ?1",
                [id.to_string()],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !exists {
            return Err(not_found(id));
        }
        conn.execute(
            "DELETE FROM concept_cards WHERE concept_id = ?1",
            [id.to_string()],
        )?;
        for (position, card) in (1_i64..).zip(cards) {
            conn.execute(
                "INSERT INTO concept_cards(id, concept_id, position, question, answer)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    Uuid::new_v4().to_string(),
                    id.to_string(),
                    position,
                    card.question,
                    card.answer
                ],
            )?;
        }
        Ok(())
    }

    /// Anota un repaso en el historial y la hora del último repaso.
    pub(crate) fn add_review_in(
        conn: &Connection,
        id: Uuid,
        grade: Grade,
        level_before: u8,
        level_after: u8,
    ) -> Result<()> {
        let ts = now()?;
        let changed = conn.execute(
            "UPDATE concepts SET reviewed_at = ?1, updated_at = ?1 WHERE id = ?2",
            params![ts, id.to_string()],
        )?;
        if changed == 0 {
            return Err(not_found(id));
        }
        conn.execute(
            "INSERT INTO concept_reviews(id, concept_id, grade, level_before, level_after, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                Uuid::new_v4().to_string(),
                id.to_string(),
                db_value(grade),
                level_before,
                level_after,
                ts
            ],
        )?;
        Ok(())
    }

    pub(crate) fn delete_in(conn: &Connection, id: Uuid) -> Result<()> {
        let changed = conn.execute("DELETE FROM concepts WHERE id = ?1", [id.to_string()])?;
        if changed == 0 {
            return Err(not_found(id));
        }
        Ok(())
    }

    /// Antes de borrar un ejercicio: su concepto activo pasa a teórico sin
    /// ejercicio; los sugeridos y descartados se borran.
    pub(crate) fn detach_exercise_in(conn: &Connection, exercise_id: Uuid) -> Result<()> {
        let exercise = exercise_id.to_string();
        conn.execute(
            "DELETE FROM concepts WHERE exercise_id = ?1 AND status <> 'active'",
            [&exercise],
        )?;
        conn.execute(
            "UPDATE concepts SET kind = 'theory', exercise_id = NULL,
                review_started_at = NULL, updated_at = ?2
             WHERE exercise_id = ?1",
            params![exercise, now()?],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::exercises::{Difficulty, ExerciseRepo, OutlineDraft};
    use crate::learnings::{LearningRepo, SectionDraft};
    use crate::settings::UiLanguage;
    use crate::store::Store;

    const TODAY: Date = date!(2026 - 12 - 01);

    struct Fixture {
        store: Store,
        learning: Uuid,
        section: Uuid,
        exercise: Uuid,
    }

    fn fixture() -> Fixture {
        let store = Store::open_in_memory().unwrap();
        let drafts = vec![SectionDraft {
            title: "Ownership".into(),
            goal: String::new(),
            concepts: Vec::new(),
        }];
        let learning =
            LearningRepo::create(&store, "Rust", None, None, UiLanguage::Es, None, &drafts)
                .unwrap();
        let section = LearningRepo::detail(&store, learning.id).unwrap().sections[0].id;
        let exercise = ExerciseRepo::add_outlines(
            &store,
            learning.id,
            Some(section),
            vec![OutlineDraft {
                title: "Préstamos".into(),
                goal: "g".into(),
                difficulty: Difficulty::Easy,
            }],
        )
        .unwrap()[0]
            .id;
        Fixture {
            store,
            learning: learning.id,
            section,
            exercise,
        }
    }

    fn new_concept(f: &Fixture, name: &str, status: ConceptStatus, due_on: Date) -> NewConcept {
        NewConcept {
            learning_id: f.learning,
            section_id: Some(f.section),
            exercise_id: None,
            kind: ConceptKind::Theory,
            name: name.into(),
            note: Some("nota".into()),
            status,
            source: ConceptSource::Manual,
            reason: None,
            due_on,
        }
    }

    fn insert(f: &Fixture, name: &str, status: ConceptStatus, due_on: Date) -> Uuid {
        f.store
            .with_tx(|c| ConceptRepo::insert_in(c, new_concept(f, name, status, due_on)))
            .unwrap()
    }

    fn practice(f: &Fixture, status: ConceptStatus) -> Uuid {
        let mut new = new_concept(f, "Préstamos", status, TODAY);
        new.kind = ConceptKind::Practice;
        new.exercise_id = Some(f.exercise);
        f.store.with_tx(|c| ConceptRepo::insert_in(c, new)).unwrap()
    }

    fn cards(texts: &[&str]) -> Vec<CardInput> {
        texts
            .iter()
            .map(|t| CardInput {
                question: format!("¿{t}?"),
                answer: format!("**{t}**"),
            })
            .collect()
    }

    #[test]
    fn list_gives_each_concept_its_own_cards_in_order() {
        let f = fixture();
        let a = insert(&f, "A", ConceptStatus::Active, TODAY);
        let b = insert(&f, "B", ConceptStatus::Active, TODAY);
        insert(&f, "C", ConceptStatus::Active, TODAY);
        f.store
            .with_tx(|c| {
                ConceptRepo::replace_cards_in(c, a, &cards(&["a1", "a2"]))?;
                ConceptRepo::replace_cards_in(c, b, &cards(&["b1"]))
            })
            .unwrap();
        let list = f.store.with_tx(ConceptRepo::list_in).unwrap();
        let questions: Vec<Vec<&str>> = list
            .iter()
            .map(|c| c.cards.iter().map(|k| k.question.as_str()).collect())
            .collect();
        assert_eq!(questions, [vec!["¿a1?", "¿a2?"], vec!["¿b1?"], vec![]]);
        assert!(list[0].cards.iter().all(|k| k.concept_id == a));
    }

    #[test]
    fn inserts_and_reads_with_joins_and_cards() {
        let f = fixture();
        let id = insert(&f, "Borrowing", ConceptStatus::Active, TODAY);
        f.store
            .with_tx(|c| ConceptRepo::replace_cards_in(c, id, &cards(&["a", "b"])))
            .unwrap();
        let concept = f.store.with_tx(|c| ConceptRepo::get_in(c, id)).unwrap();
        assert_eq!(concept.technology, "Rust");
        assert_eq!(concept.section_title.as_deref(), Some("Ownership"));
        assert_eq!(concept.exercise_title, None);
        assert_eq!(concept.name, "Borrowing");
        assert_eq!(concept.note.as_deref(), Some("nota"));
        assert_eq!((concept.level, concept.due_on), (0, TODAY));
        assert_eq!(concept.review_count, 0);
        assert_eq!(concept.cards.len(), 2);
        let json = serde_json::to_value(&concept).unwrap();
        assert_eq!(json["dueOn"], "2026-12-01");
        assert_eq!(json["kind"], "theory");
        assert_eq!(json["sectionTitle"], "Ownership");
        assert!(json["createdAt"].as_str().unwrap().ends_with('Z'));
    }

    #[test]
    fn get_missing_is_not_found() {
        let f = fixture();
        let err = f
            .store
            .with_tx(|c| ConceptRepo::get_in(c, Uuid::new_v4()))
            .unwrap_err();
        assert!(matches!(err, Error::NotFound(_)));
    }

    #[test]
    fn due_returns_only_active_and_due() {
        let f = fixture();
        insert(&f, "hoy", ConceptStatus::Active, TODAY);
        insert(&f, "atrasado", ConceptStatus::Active, date!(2026 - 11 - 20));
        insert(&f, "mañana", ConceptStatus::Active, date!(2026 - 12 - 02));
        insert(&f, "sugerido", ConceptStatus::Suggested, TODAY);
        let due = f.store.with_tx(|c| ConceptRepo::due_in(c, TODAY)).unwrap();
        let names: Vec<_> = due.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["atrasado", "hoy"]);
    }

    #[test]
    fn summary_counts_due_and_suggested() {
        let f = fixture();
        insert(&f, "hoy", ConceptStatus::Active, TODAY);
        insert(&f, "mañana", ConceptStatus::Active, date!(2026 - 12 - 02));
        insert(&f, "sugerido", ConceptStatus::Suggested, TODAY);
        insert(&f, "descartado", ConceptStatus::Dismissed, TODAY);
        let summary = f
            .store
            .with_tx(|c| ConceptRepo::summary_in(c, TODAY))
            .unwrap();
        assert_eq!(
            summary,
            ReviewSummary {
                due: 1,
                suggested: 1
            }
        );
        let empty = Store::open_in_memory().unwrap();
        let summary = empty
            .with_tx(|c| ConceptRepo::summary_in(c, TODAY))
            .unwrap();
        assert_eq!(
            summary,
            ReviewSummary {
                due: 0,
                suggested: 0
            }
        );
    }

    #[test]
    fn find_active_theory_ignores_case() {
        let f = fixture();
        let id = insert(&f, "Borrow Checker", ConceptStatus::Active, TODAY);
        insert(&f, "Otro", ConceptStatus::Suggested, TODAY);
        let found = f
            .store
            .with_tx(|c| ConceptRepo::find_active_theory_in(c, f.learning, "borrow CHECKER"))
            .unwrap();
        assert_eq!(found.map(|c| c.id), Some(id));
        let none = f
            .store
            .with_tx(|c| ConceptRepo::find_active_theory_in(c, f.learning, "otro"))
            .unwrap();
        assert!(none.is_none());
    }

    #[test]
    fn find_active_theory_ignores_non_ascii_case() {
        let f = fixture();
        let id = insert(&f, "Índices", ConceptStatus::Active, TODAY);
        let found = f
            .store
            .with_tx(|c| ConceptRepo::find_active_theory_in(c, f.learning, " íNDICES "))
            .unwrap();
        assert_eq!(found.map(|c| c.id), Some(id));
    }

    #[test]
    fn find_for_exercise_in_any_status() {
        let f = fixture();
        assert!(
            f.store
                .with_tx(|c| ConceptRepo::find_for_exercise_in(c, f.exercise))
                .unwrap()
                .is_none()
        );
        let id = practice(&f, ConceptStatus::Dismissed);
        let found = f
            .store
            .with_tx(|c| ConceptRepo::find_for_exercise_in(c, f.exercise))
            .unwrap();
        assert_eq!(found.map(|c| c.id), Some(id));
    }

    #[test]
    fn replace_cards_substitutes_in_order() {
        let f = fixture();
        let id = insert(&f, "x", ConceptStatus::Active, TODAY);
        let replace = |texts: &[&str]| {
            f.store
                .with_tx(|c| ConceptRepo::replace_cards_in(c, id, &cards(texts)))
                .unwrap()
        };
        replace(&["a", "b", "c"]);
        replace(&["z", "y"]);
        let concept = f.store.with_tx(|c| ConceptRepo::get_in(c, id)).unwrap();
        let got: Vec<_> = concept
            .cards
            .iter()
            .map(|c| (c.position, c.question.as_str()))
            .collect();
        assert_eq!(got, [(1, "¿z?"), (2, "¿y?")]);
    }

    #[test]
    fn update_changes_only_given_fields() {
        let f = fixture();
        let id = insert(&f, "x", ConceptStatus::Suggested, TODAY);
        f.store
            .with_tx(|c| {
                ConceptRepo::update_in(
                    c,
                    id,
                    ConceptChange {
                        status: Some(ConceptStatus::Active),
                        level: Some(3),
                        due_on: Some(date!(2026 - 12 - 17)),
                        note: Some(None),
                        ..Default::default()
                    },
                )
            })
            .unwrap();
        let concept = f.store.with_tx(|c| ConceptRepo::get_in(c, id)).unwrap();
        assert_eq!(concept.status, ConceptStatus::Active);
        assert_eq!((concept.level, concept.due_on), (3, date!(2026 - 12 - 17)));
        assert_eq!(concept.note, None);
        assert_eq!(concept.name, "x");
        let err = f
            .store
            .with_tx(|c| ConceptRepo::update_in(c, Uuid::new_v4(), ConceptChange::default()))
            .unwrap_err();
        assert!(matches!(err, Error::NotFound(_)));
    }

    #[test]
    fn add_review_records_history() {
        let f = fixture();
        let id = insert(&f, "x", ConceptStatus::Active, TODAY);
        f.store
            .with_tx(|c| ConceptRepo::add_review_in(c, id, Grade::Good, 0, 1))
            .unwrap();
        let concept = f.store.with_tx(|c| ConceptRepo::get_in(c, id)).unwrap();
        assert_eq!(concept.review_count, 1);
        assert!(concept.reviewed_at.is_some());
    }

    #[test]
    fn deleting_the_plan_deletes_its_concepts() {
        let f = fixture();
        let id = insert(&f, "x", ConceptStatus::Active, TODAY);
        f.store
            .with_tx(|c| ConceptRepo::replace_cards_in(c, id, &cards(&["a"])))
            .unwrap();
        LearningRepo::delete(&f.store, f.learning).unwrap();
        assert!(f.store.with_tx(ConceptRepo::list_in).unwrap().is_empty());
        let cards: i64 = f
            .store
            .with_conn(|c| c.query_row("SELECT COUNT(*) FROM concept_cards", [], |r| r.get(0)))
            .unwrap();
        assert_eq!(cards, 0);
    }

    #[test]
    fn removing_the_section_clears_section_id() {
        let f = fixture();
        let id = insert(&f, "x", ConceptStatus::Active, TODAY);
        f.store
            .with_conn(|c| {
                c.execute(
                    "DELETE FROM sections WHERE id = ?1",
                    [f.section.to_string()],
                )
            })
            .unwrap();
        let concept = f.store.with_tx(|c| ConceptRepo::get_in(c, id)).unwrap();
        assert_eq!((concept.section_id, concept.section_title), (None, None));
    }

    #[test]
    fn detach_exercise_turns_active_into_theory_and_drops_the_rest() {
        let f = fixture();
        let active = practice(&f, ConceptStatus::Active);
        f.store
            .with_tx(|c| ConceptRepo::detach_exercise_in(c, f.exercise))
            .unwrap();
        let concept = f.store.with_tx(|c| ConceptRepo::get_in(c, active)).unwrap();
        assert_eq!(concept.kind, ConceptKind::Theory);
        assert_eq!(concept.exercise_id, None);
        assert_eq!(concept.name, "Préstamos");

        for status in [ConceptStatus::Suggested, ConceptStatus::Dismissed] {
            let f = fixture();
            let id = practice(&f, status);
            f.store
                .with_tx(|c| ConceptRepo::detach_exercise_in(c, f.exercise))
                .unwrap();
            let err = f.store.with_tx(|c| ConceptRepo::get_in(c, id)).unwrap_err();
            assert!(matches!(err, Error::NotFound(_)), "{status:?}");
        }
    }

    /// A nivel de tabla, sin `detach_exercise_in`: borrar el ejercicio deja
    /// el concepto con `exercise_id` nulo.
    #[test]
    fn deleting_the_exercise_row_clears_exercise_id() {
        let f = fixture();
        let id = practice(&f, ConceptStatus::Active);
        f.store
            .with_conn(|c| {
                c.execute(
                    "DELETE FROM exercises WHERE id = ?1",
                    [f.exercise.to_string()],
                )
            })
            .unwrap();
        let concept = f.store.with_tx(|c| ConceptRepo::get_in(c, id)).unwrap();
        assert_eq!((concept.exercise_id, concept.exercise_title), (None, None));
    }

    #[test]
    fn deleting_a_concept_deletes_its_history_and_cards() {
        let f = fixture();
        let id = insert(&f, "x", ConceptStatus::Active, TODAY);
        let other = insert(&f, "y", ConceptStatus::Active, TODAY);
        f.store
            .with_tx(|c| {
                ConceptRepo::replace_cards_in(c, id, &cards(&["a"]))?;
                ConceptRepo::add_review_in(c, id, Grade::Good, 0, 1)?;
                ConceptRepo::add_review_in(c, other, Grade::Again, 0, 0)
            })
            .unwrap();
        f.store.with_tx(|c| ConceptRepo::delete_in(c, id)).unwrap();
        let count = |table: &str| -> i64 {
            f.store
                .with_conn(|c| {
                    c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                })
                .unwrap()
        };
        assert_eq!(count("concept_reviews"), 1);
        assert_eq!(count("concept_cards"), 0);
    }

    #[test]
    fn one_concept_per_exercise_at_most() {
        let f = fixture();
        practice(&f, ConceptStatus::Dismissed);
        let mut again = new_concept(&f, "otro", ConceptStatus::Suggested, TODAY);
        again.kind = ConceptKind::Practice;
        again.exercise_id = Some(f.exercise);
        let err = f
            .store
            .with_tx(|c| ConceptRepo::insert_in(c, again))
            .unwrap_err();
        assert!(matches!(err, Error::Db(_)), "{err:?}");
        // Sin ejercicio no hay límite.
        insert(&f, "a", ConceptStatus::Active, TODAY);
        insert(&f, "b", ConceptStatus::Active, TODAY);
    }

    #[test]
    fn level_is_limited_to_the_boxes() {
        let f = fixture();
        let id = insert(&f, "x", ConceptStatus::Active, TODAY);
        let err = f
            .store
            .with_tx(|c| {
                ConceptRepo::update_in(
                    c,
                    id,
                    ConceptChange {
                        level: Some(6),
                        ..Default::default()
                    },
                )
            })
            .unwrap_err();
        assert!(matches!(err, Error::Db(_)), "{err:?}");
    }
}
