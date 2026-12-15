//! Planes de estudio ("aprendizajes") y sus secciones: tipos, esquemas de la
//! respuesta de la IA y persistencia.
//!
//! Un plan es de una tecnología del repo o de una palabra clave suelta, y
//! tiene entre 5 y 12 secciones cuando lo crea la IA (después el usuario
//! puede quitar secciones, pero nunca la última).

use rusqlite::{Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::ai::{AiError, Usage};
use crate::exercises::{Exercise, ExerciseRepo};
use crate::settings::UiLanguage;
use crate::store::Store;
use crate::usage::{UsageScope, record_usage};
use crate::{Error, Result};

/// Secciones que debe proponer la IA como mínimo.
pub const MIN_SECTIONS: usize = 5;
/// Secciones que se conservan como mucho de una propuesta de la IA.
pub const MAX_SECTIONS: usize = 12;
/// Conceptos que se conservan como mucho por sección.
pub const MAX_CONCEPTS: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub id: Uuid,
    pub learning_id: Uuid,
    /// 1..n dentro del plan.
    pub position: u32,
    pub title: String,
    pub goal: String,
    pub concepts: Vec<String>,
    /// Markdown generado; `None` hasta que se genera.
    pub content: Option<String>,
    pub done: bool,
    /// Interruptor "Ejercicios de código" de la práctica de la sección.
    pub code_exercises: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Learning {
    pub id: Uuid,
    /// Nombre de la tecnología o la palabra clave tal como se escribió.
    pub technology: String,
    pub technology_id: Option<Uuid>,
    pub repo_id: Option<Uuid>,
    /// `None` si el plan no es de un repo o el repo se ha quitado.
    pub repo_name: Option<String>,
    pub language: UiLanguage,
    pub has_repo_notes: bool,
    pub sections_total: u32,
    pub sections_done: u32,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LearningDetail {
    #[serde(flatten)]
    pub learning: Learning,
    pub sections: Vec<Section>,
    /// Todos los ejercicios del plan: por sección y posición; los que no
    /// tienen sección (se quitó o se regeneró el plan), al final.
    pub exercises: Vec<Exercise>,
    /// Suma del uso de IA guardado para el plan.
    pub usage: Usage,
    /// Secciones con una propuesta de ejercicios esperando a la IA (en este
    /// proceso; no se guarda).
    pub proposing_section_ids: Vec<Uuid>,
    /// Secciones con una ronda de preguntas esperando a la IA (en este
    /// proceso; no se guarda).
    pub quiz_proposing_section_ids: Vec<Uuid>,
}

/// Una sección propuesta por la IA, aún sin guardar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionDraft {
    pub title: String,
    #[serde(default)]
    pub goal: String,
    #[serde(default)]
    pub concepts: Vec<String>,
}

/// Respuesta de la IA a la petición de un plan directo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanDraft {
    pub sections: Vec<SectionDraft>,
}

/// Resultado de la exploración enfocada: notas en Markdown sobre cómo usa el
/// repo la tecnología, y el plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FocusedResult {
    pub notes: String,
    pub sections: Vec<SectionDraft>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Up,
    Down,
}

/// Petición de `App::start_learning`: exactamente uno de los dos campos.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartLearning {
    pub technology_id: Option<Uuid>,
    pub keyword: Option<String>,
}

/// Lo que devuelve `App::start_learning`: el plan, si ya está, o la
/// operación que lo creará (el plan llega en su evento final).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartedLearning {
    pub learning_id: Option<Uuid>,
    pub operation_id: Option<Uuid>,
}

fn sections_schema() -> Value {
    json!({
        "type": "array",
        "minItems": MIN_SECTIONS,
        "maxItems": MAX_SECTIONS,
        "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["title", "goal", "concepts"],
            "properties": {
                "title": {"type": "string", "description": "Short section title."},
                "goal": {
                    "type": "string",
                    "description": "One sentence: what the learner will be able to do after it."
                },
                "concepts": {
                    "type": "array",
                    "items": {"type": "string"},
                    "description": "2 to 6 key concepts covered."
                }
            }
        }
    })
}

/// Esquema estricto de un plan directo.
pub fn plan_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["sections"],
        "properties": {"sections": sections_schema()}
    })
}

/// Esquema de la entrada de `finish` en la exploración enfocada.
pub fn focused_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["notes", "sections"],
        "properties": {
            "notes": {
                "type": "string",
                "description": "Markdown notes on how this repository uses the technology."
            },
            "sections": sections_schema()
        }
    })
}

/// [`plan_schema`] sin `minItems` ni `maxItems`, para la salida estructurada
/// de los proveedores (Anthropic no admite esos límites en los arrays). Los
/// límites se comprueban al leer la respuesta.
pub(crate) fn plan_output_schema() -> Value {
    let mut schema = plan_schema();
    if let Some(sections) = schema["properties"]["sections"].as_object_mut() {
        sections.remove("minItems");
        sections.remove("maxItems");
    }
    schema
}

/// Limpia las secciones propuestas por la IA: recorta textos, descarta las
/// que no tienen título y los conceptos vacíos, y limita los conceptos. Con
/// menos de 5 secciones la respuesta no vale; de más de 12 se quedan las 12
/// primeras.
fn clean_sections(entries: &[Value]) -> Result<Vec<SectionDraft>> {
    let mut sections: Vec<SectionDraft> = entries
        .iter()
        .filter_map(|entry| serde_json::from_value::<SectionDraft>(entry.clone()).ok())
        .filter_map(|draft| {
            let title = draft.title.trim();
            (!title.is_empty()).then(|| SectionDraft {
                title: title.to_owned(),
                goal: draft.goal.trim().to_owned(),
                concepts: draft
                    .concepts
                    .iter()
                    .map(|c| c.trim())
                    .filter(|c| !c.is_empty())
                    .take(MAX_CONCEPTS)
                    .map(str::to_owned)
                    .collect(),
            })
        })
        .collect();
    if sections.len() < MIN_SECTIONS {
        return Err(AiError::InvalidResponse(format!(
            "el plan tiene {} secciones válidas y necesita al menos {MIN_SECTIONS}",
            sections.len()
        ))
        .into());
    }
    sections.truncate(MAX_SECTIONS);
    Ok(sections)
}

fn section_entries<'a>(result: &'a Value, what: &str) -> Result<&'a Vec<Value>> {
    result
        .get("sections")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AiError::InvalidResponse(format!("{what} no trae la lista de secciones")).into()
        })
}

/// Lee la respuesta de un plan directo.
pub(crate) fn parse_plan(result: &Value) -> Result<PlanDraft> {
    let sections = clean_sections(section_entries(result, "el plan")?)?;
    Ok(PlanDraft { sections })
}

/// Lee el resultado de la exploración enfocada. Unas notas ausentes o vacías
/// quedan como texto vacío.
pub(crate) fn parse_focused(result: &Value) -> Result<FocusedResult> {
    let sections = clean_sections(section_entries(result, "la exploración")?)?;
    let notes = result
        .get("notes")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned();
    Ok(FocusedResult { notes, sections })
}

pub struct LearningRepo;

/// Marca de tiempo RFC 3339 UTC con microsegundos de ancho fijo, para que
/// ordenar por texto sea ordenar por tiempo.
pub(crate) fn now() -> Result<String> {
    let t = OffsetDateTime::now_utc();
    if !(0..=9999).contains(&t.year()) {
        return Err(Error::Internal(format!("año fuera de rango: {}", t.year())));
    }
    Ok(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:06}Z",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
        t.microsecond()
    ))
}

pub(crate) fn unreadable(index: usize, msg: String) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, msg.into())
}

pub(crate) fn uuid_at(r: &Row, index: usize) -> rusqlite::Result<Uuid> {
    let raw: String = r.get(index)?;
    Uuid::parse_str(&raw).map_err(|e| unreadable(index, format!("id ilegible ({raw}): {e}")))
}

pub(crate) fn opt_uuid_at(r: &Row, index: usize) -> rusqlite::Result<Option<Uuid>> {
    let raw: Option<String> = r.get(index)?;
    raw.map(|raw| {
        Uuid::parse_str(&raw).map_err(|e| unreadable(index, format!("id ilegible ({raw}): {e}")))
    })
    .transpose()
}

pub(crate) fn count_at(r: &Row, index: usize) -> rusqlite::Result<u32> {
    let n: i64 = r.get(index)?;
    Ok(u32::try_from(n).unwrap_or(u32::MAX))
}

const LEARNING_SELECT: &str = "SELECT l.id, l.technology, l.technology_id, l.repo_id, r.name,
        l.language, COALESCE(l.repo_notes, '') <> '',
        (SELECT COUNT(*) FROM sections s WHERE s.learning_id = l.id),
        (SELECT COUNT(*) FROM sections s WHERE s.learning_id = l.id AND s.done = 1),
        l.updated_at
     FROM learnings l LEFT JOIN repos r ON r.id = l.repo_id";

fn learning_from_row(r: &Row) -> rusqlite::Result<Learning> {
    let language: String = r.get(5)?;
    Ok(Learning {
        id: uuid_at(r, 0)?,
        technology: r.get(1)?,
        technology_id: opt_uuid_at(r, 2)?,
        repo_id: opt_uuid_at(r, 3)?,
        repo_name: r.get(4)?,
        // Un idioma desconocido (de otra versión) cae al inglés.
        language: serde_json::from_value(Value::String(language)).unwrap_or(UiLanguage::En),
        has_repo_notes: r.get(6)?,
        sections_total: count_at(r, 7)?,
        sections_done: count_at(r, 8)?,
        updated_at: r.get(9)?,
    })
}

const SECTION_COLUMNS: &str =
    "id, learning_id, position, title, goal, concepts, content, done, code_exercises";

fn section_from_row(r: &Row) -> rusqlite::Result<Section> {
    let concepts: String = r.get(5)?;
    Ok(Section {
        id: uuid_at(r, 0)?,
        learning_id: uuid_at(r, 1)?,
        position: count_at(r, 2)?,
        title: r.get(3)?,
        goal: r.get(4)?,
        // Perder los conceptos no oculta nada importante: caen a vacíos.
        concepts: serde_json::from_str(&concepts).unwrap_or_default(),
        content: r.get(6)?,
        done: r.get(7)?,
        code_exercises: r.get(8)?,
    })
}

fn not_found_learning(id: Uuid) -> Error {
    Error::NotFound(format!("plan {id}"))
}

fn not_found_section(id: Uuid) -> Error {
    Error::NotFound(format!("sección {id}"))
}

/// Las notas que se guardan: recortadas, y vacías como ausentes.
fn clean_notes(notes: Option<&str>) -> Option<&str> {
    notes.map(str::trim).filter(|n| !n.is_empty())
}

impl LearningRepo {
    /// Crea el plan con sus secciones (al menos una) y lo devuelve.
    pub fn create(
        store: &Store,
        technology: &str,
        technology_id: Option<Uuid>,
        repo_id: Option<Uuid>,
        language: UiLanguage,
        repo_notes: Option<&str>,
        sections: &[SectionDraft],
    ) -> Result<Learning> {
        store.with_tx(|conn| {
            let id = Self::create_in(
                conn,
                technology,
                technology_id,
                repo_id,
                language,
                repo_notes,
                sections,
            )?;
            Self::get_in(conn, id)
        })
    }

    /// [`LearningRepo::create`] sobre una conexión dada (dentro de una
    /// transacción); devuelve el id del plan.
    pub(crate) fn create_in(
        conn: &Connection,
        technology: &str,
        technology_id: Option<Uuid>,
        repo_id: Option<Uuid>,
        language: UiLanguage,
        repo_notes: Option<&str>,
        sections: &[SectionDraft],
    ) -> Result<Uuid> {
        let technology = technology.trim();
        if technology.is_empty() {
            return Err(Error::InvalidInput("el plan no tiene tecnología".into()));
        }
        let id = Uuid::new_v4();
        let ts = now()?;
        let language = match language {
            UiLanguage::Es => "es",
            UiLanguage::En => "en",
        };
        conn.execute(
            "INSERT INTO learnings(id, technology, technology_id, repo_id, language, repo_notes,
                 created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            (
                id.to_string(),
                technology,
                technology_id.map(|t| t.to_string()),
                repo_id.map(|r| r.to_string()),
                language,
                clean_notes(repo_notes),
                &ts,
            ),
        )?;
        Self::insert_sections(conn, id, sections, &ts)?;
        Ok(id)
    }

    fn insert_sections(
        conn: &Connection,
        learning_id: Uuid,
        sections: &[SectionDraft],
        ts: &str,
    ) -> Result<()> {
        if sections.is_empty() {
            return Err(Error::InvalidInput(
                "el plan necesita al menos una sección".into(),
            ));
        }
        let mut stmt = conn.prepare(
            "INSERT INTO sections(id, learning_id, position, title, goal, concepts, content,
                 done, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, 0, ?7, ?7)",
        )?;
        for (index, section) in sections.iter().enumerate() {
            let concepts = serde_json::to_string(&section.concepts)
                .map_err(|e| Error::Internal(format!("conceptos no serializables: {e}")))?;
            stmt.execute((
                Uuid::new_v4().to_string(),
                learning_id.to_string(),
                i64::try_from(index + 1).unwrap_or(i64::MAX),
                &section.title,
                &section.goal,
                concepts,
                ts,
            ))?;
        }
        Ok(())
    }

    /// Los planes, del de actividad más reciente al más antiguo.
    pub fn list(store: &Store) -> Result<Vec<Learning>> {
        store.with_conn(|conn| {
            let mut stmt = conn.prepare(&format!(
                "{LEARNING_SELECT} ORDER BY l.updated_at DESC, l.rowid DESC"
            ))?;
            stmt.query_map([], learning_from_row)?.collect()
        })
    }

    pub fn get(store: &Store, id: Uuid) -> Result<Learning> {
        store.with_tx(|conn| Self::get_in(conn, id))
    }

    pub(crate) fn get_in(conn: &Connection, id: Uuid) -> Result<Learning> {
        conn.query_row(
            &format!("{LEARNING_SELECT} WHERE l.id = ?1"),
            [id.to_string()],
            learning_from_row,
        )
        .optional()?
        .ok_or_else(|| not_found_learning(id))
    }

    /// El plan con sus secciones en orden y la suma de su uso de IA.
    pub fn detail(store: &Store, id: Uuid) -> Result<LearningDetail> {
        store.with_tx(|conn| Self::detail_in(conn, id))
    }

    fn detail_in(conn: &Connection, id: Uuid) -> Result<LearningDetail> {
        let learning = Self::get_in(conn, id)?;
        let sections = {
            let mut stmt = conn.prepare(&format!(
                "SELECT {SECTION_COLUMNS} FROM sections WHERE learning_id = ?1 ORDER BY position"
            ))?;
            stmt.query_map([id.to_string()], section_from_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        let usage = conn.query_row(
            "SELECT COALESCE(SUM(input_tokens), 0), COALESCE(SUM(cached_input_tokens), 0),
                 COALESCE(SUM(output_tokens), 0)
             FROM ai_usage WHERE learning_id = ?1",
            [id.to_string()],
            |r| {
                let tokens = |i: usize| -> rusqlite::Result<u64> {
                    Ok(u64::try_from(r.get::<_, i64>(i)?).unwrap_or(0))
                };
                Ok(Usage {
                    input_tokens: tokens(0)?,
                    cached_input_tokens: tokens(1)?,
                    output_tokens: tokens(2)?,
                })
            },
        )?;
        let exercises = ExerciseRepo::list_for_learning_in(conn, id)?;
        Ok(LearningDetail {
            learning,
            sections,
            exercises,
            usage,
            proposing_section_ids: Vec::new(),
            quiz_proposing_section_ids: Vec::new(),
        })
    }

    /// Las notas del repo guardadas en el plan.
    pub(crate) fn repo_notes(store: &Store, id: Uuid) -> Result<Option<String>> {
        store
            .with_conn(|conn| {
                conn.query_row(
                    "SELECT repo_notes FROM learnings WHERE id = ?1",
                    [id.to_string()],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()
            })?
            .ok_or_else(|| not_found_learning(id))
    }

    pub fn find_by_technology(store: &Store, technology_id: Uuid) -> Result<Option<Learning>> {
        store.with_tx(|conn| Self::find_by_technology_in(conn, technology_id))
    }

    /// [`LearningRepo::find_by_technology`] sobre una conexión dada (dentro
    /// de una transacción).
    pub(crate) fn find_by_technology_in(
        conn: &Connection,
        technology_id: Uuid,
    ) -> Result<Option<Learning>> {
        Ok(conn
            .query_row(
                &format!("{LEARNING_SELECT} WHERE l.technology_id = ?1 ORDER BY l.rowid LIMIT 1"),
                [technology_id.to_string()],
                learning_from_row,
            )
            .optional()?)
    }

    /// Borra el plan con sus secciones y sus ejercicios. Su uso de IA se
    /// conserva.
    pub fn delete(store: &Store, id: Uuid) -> Result<()> {
        store.with_tx(|conn| Self::delete_in(conn, id))
    }

    pub(crate) fn delete_in(conn: &Connection, id: Uuid) -> Result<()> {
        let changed = conn.execute("DELETE FROM learnings WHERE id = ?1", [id.to_string()])?;
        if changed == 0 {
            return Err(not_found_learning(id));
        }
        Ok(())
    }

    /// Ejecuta `change` sobre la sección (su plan y su posición) en una
    /// transacción y devuelve el detalle del plan.
    fn with_section(
        store: &Store,
        section_id: Uuid,
        change: impl FnOnce(&Connection, Uuid, u32) -> Result<()>,
    ) -> Result<LearningDetail> {
        store.with_tx(|conn| {
            let (learning_id, position) = conn
                .query_row(
                    "SELECT learning_id, position FROM sections WHERE id = ?1",
                    [section_id.to_string()],
                    |r| Ok((uuid_at(r, 0)?, count_at(r, 1)?)),
                )
                .optional()?
                .ok_or_else(|| not_found_section(section_id))?;
            change(conn, learning_id, position)?;
            Self::detail_in(conn, learning_id)
        })
    }

    /// Marca la actividad del plan (para ordenar la lista).
    fn touch(conn: &Connection, learning_id: Uuid, ts: &str) -> Result<()> {
        conn.execute(
            "UPDATE learnings SET updated_at = ?1 WHERE id = ?2",
            (ts, learning_id.to_string()),
        )?;
        Ok(())
    }

    pub fn set_section_done(store: &Store, section_id: Uuid, done: bool) -> Result<LearningDetail> {
        Self::with_section(store, section_id, |conn, learning_id, _| {
            let ts = now()?;
            conn.execute(
                "UPDATE sections SET done = ?1, updated_at = ?2 WHERE id = ?3",
                (done, &ts, section_id.to_string()),
            )?;
            Self::touch(conn, learning_id, &ts)
        })
    }

    pub fn set_section_code_exercises(
        store: &Store,
        section_id: Uuid,
        on: bool,
    ) -> Result<LearningDetail> {
        Self::with_section(store, section_id, |conn, learning_id, _| {
            let ts = now()?;
            conn.execute(
                "UPDATE sections SET code_exercises = ?1, updated_at = ?2 WHERE id = ?3",
                (on, &ts, section_id.to_string()),
            )?;
            Self::touch(conn, learning_id, &ts)
        })
    }

    /// Intercambia la sección con la anterior o la siguiente; en un extremo
    /// no hace nada.
    pub fn move_section(
        store: &Store,
        section_id: Uuid,
        direction: Direction,
    ) -> Result<LearningDetail> {
        Self::with_section(store, section_id, |conn, learning_id, position| {
            let target = match direction {
                Direction::Up => position.checked_sub(1),
                Direction::Down => position.checked_add(1),
            };
            let Some(target) = target else {
                return Ok(());
            };
            let neighbour: Option<String> = conn
                .query_row(
                    "SELECT id FROM sections WHERE learning_id = ?1 AND position = ?2",
                    (learning_id.to_string(), target),
                    |r| r.get(0),
                )
                .optional()?;
            let Some(neighbour) = neighbour else {
                return Ok(());
            };
            let ts = now()?;
            conn.execute(
                "UPDATE sections SET position = ?1, updated_at = ?2 WHERE id = ?3",
                (position, &ts, &neighbour),
            )?;
            conn.execute(
                "UPDATE sections SET position = ?1, updated_at = ?2 WHERE id = ?3",
                (target, &ts, section_id.to_string()),
            )?;
            Self::touch(conn, learning_id, &ts)
        })
    }

    /// Quita la sección y recoloca las demás en 1..n. Quitar la única que
    /// queda es `InvalidInput`.
    pub fn remove_section(store: &Store, section_id: Uuid) -> Result<LearningDetail> {
        Self::with_section(store, section_id, |conn, learning_id, position| {
            let total: i64 = conn.query_row(
                "SELECT COUNT(*) FROM sections WHERE learning_id = ?1",
                [learning_id.to_string()],
                |r| r.get(0),
            )?;
            if total <= 1 {
                return Err(Error::InvalidInput(
                    "no se puede quitar la última sección del plan".into(),
                ));
            }
            let ts = now()?;
            conn.execute(
                "DELETE FROM sections WHERE id = ?1",
                [section_id.to_string()],
            )?;
            conn.execute(
                "UPDATE sections SET position = position - 1, updated_at = ?1
                 WHERE learning_id = ?2 AND position > ?3",
                (&ts, learning_id.to_string(), position),
            )?;
            Self::touch(conn, learning_id, &ts)
        })
    }

    /// Sustituye todas las secciones (y su contenido) por `sections`.
    pub fn replace_sections(
        store: &Store,
        learning_id: Uuid,
        sections: &[SectionDraft],
    ) -> Result<LearningDetail> {
        store.with_tx(|conn| {
            Self::replace_sections_in(conn, learning_id, sections)?;
            Self::detail_in(conn, learning_id)
        })
    }

    pub(crate) fn replace_sections_in(
        conn: &Connection,
        learning_id: Uuid,
        sections: &[SectionDraft],
    ) -> Result<()> {
        Self::require_in(conn, learning_id)?;
        let ts = now()?;
        conn.execute(
            "DELETE FROM sections WHERE learning_id = ?1",
            [learning_id.to_string()],
        )?;
        Self::insert_sections(conn, learning_id, sections, &ts)?;
        Self::touch(conn, learning_id, &ts)
    }

    pub fn set_repo_notes(store: &Store, learning_id: Uuid, notes: &str) -> Result<LearningDetail> {
        store.with_tx(|conn| {
            Self::set_repo_notes_in(conn, learning_id, notes)?;
            Self::detail_in(conn, learning_id)
        })
    }

    pub(crate) fn set_repo_notes_in(
        conn: &Connection,
        learning_id: Uuid,
        notes: &str,
    ) -> Result<()> {
        let changed = conn.execute(
            "UPDATE learnings SET repo_notes = ?1, updated_at = ?2 WHERE id = ?3",
            (clean_notes(Some(notes)), now()?, learning_id.to_string()),
        )?;
        if changed == 0 {
            return Err(not_found_learning(learning_id));
        }
        Ok(())
    }

    pub fn set_section_content(store: &Store, section_id: Uuid, content: &str) -> Result<()> {
        store.with_tx(|conn| Self::set_section_content_in(conn, section_id, content))
    }

    /// [`LearningRepo::set_section_content`] sobre una conexión dada (dentro
    /// de una transacción): guarda el contenido y marca la actividad de la
    /// sección y del plan. `NotFound` si la sección no existe.
    pub(crate) fn set_section_content_in(
        conn: &Connection,
        section_id: Uuid,
        content: &str,
    ) -> Result<()> {
        let learning_id = conn
            .query_row(
                "SELECT learning_id FROM sections WHERE id = ?1",
                [section_id.to_string()],
                |r| uuid_at(r, 0),
            )
            .optional()?
            .ok_or_else(|| not_found_section(section_id))?;
        let ts = now()?;
        conn.execute(
            "UPDATE sections SET content = ?1, updated_at = ?2 WHERE id = ?3",
            (content, &ts, section_id.to_string()),
        )?;
        Self::touch(conn, learning_id, &ts)
    }

    /// Una sección suelta.
    pub fn section(store: &Store, section_id: Uuid) -> Result<Section> {
        store
            .with_conn(|conn| {
                conn.query_row(
                    &format!("SELECT {SECTION_COLUMNS} FROM sections WHERE id = ?1"),
                    [section_id.to_string()],
                    section_from_row,
                )
                .optional()
            })?
            .ok_or_else(|| not_found_section(section_id))
    }

    /// Guarda una fila de uso del plan (`operation` es `"plan"`, `"explore"`…).
    pub fn log_usage(
        store: &Store,
        learning_id: Uuid,
        repo_id: Option<Uuid>,
        operation: &str,
        model: &str,
        usage: Usage,
    ) -> Result<()> {
        store.with_tx(|conn| {
            let scope = UsageScope {
                learning_id: Some(learning_id),
                repo_id,
            };
            record_usage(conn, operation, model, scope, usage)
        })
    }

    /// Falla con `NotFound` si el plan no existe.
    pub(crate) fn require_in(conn: &Connection, learning_id: Uuid) -> Result<()> {
        conn.query_row(
            "SELECT 1 FROM learnings WHERE id = ?1",
            [learning_id.to_string()],
            |_| Ok(()),
        )
        .optional()?
        .ok_or_else(|| not_found_learning(learning_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(n: usize) -> Vec<Value> {
        (1..=n)
            .map(|i| json!({"title": format!(" T{i} "), "goal": " g ", "concepts": [" a ", ""]}))
            .collect()
    }

    #[test]
    fn clean_sections_trims_and_drops_untitled_before_counting() {
        let mut list = entries(5);
        list.push(json!({"title": "   ", "goal": "x", "concepts": []}));
        list.push(json!({"goal": "sin título"}));
        let sections = clean_sections(&list).unwrap();
        assert_eq!(sections.len(), 5);
        assert_eq!(sections[0].title, "T1");
        assert_eq!(sections[0].goal, "g");
        assert_eq!(sections[0].concepts, ["a"]);

        let mut short = entries(4);
        short.push(json!({"title": " ", "goal": "", "concepts": []}));
        let err = clean_sections(&short).unwrap_err();
        assert!(
            matches!(err, Error::Ai(AiError::InvalidResponse(_))),
            "{err:?}"
        );
    }

    #[test]
    fn clean_sections_caps_concepts() {
        let mut list = entries(5);
        list[0]["concepts"] = json!((0..20).map(|i| format!("c{i}")).collect::<Vec<_>>());
        assert_eq!(
            clean_sections(&list).unwrap()[0].concepts.len(),
            MAX_CONCEPTS
        );
    }

    #[test]
    fn parse_focused_requires_sections_and_trims_notes() {
        let result = json!({"notes": "  # Notas \n", "sections": entries(5)});
        let focused = parse_focused(&result).unwrap();
        assert_eq!(focused.notes, "# Notas");
        assert_eq!(focused.sections.len(), 5);
        assert!(parse_focused(&json!({"notes": "x"})).is_err());
        assert!(parse_plan(&json!({"otra": 1})).is_err());
    }

    #[test]
    fn output_schema_has_no_item_bounds() {
        let schema = plan_output_schema();
        let text = schema.to_string();
        assert!(
            !text.contains("minItems") && !text.contains("maxItems"),
            "{text}"
        );
        assert_eq!(
            schema["properties"]["sections"]["items"],
            plan_schema()["properties"]["sections"]["items"]
        );
    }

    #[test]
    fn timestamps_have_fixed_width() {
        let ts = now().unwrap();
        assert_eq!(ts.len(), "2026-11-27T10:00:00.000000Z".len(), "{ts}");
        let bytes = ts.as_bytes();
        for (i, sep) in [
            (4, b'-'),
            (7, b'-'),
            (10, b'T'),
            (13, b':'),
            (16, b':'),
            (19, b'.'),
            (26, b'Z'),
        ] {
            assert_eq!(bytes[i], sep, "{ts}");
        }
    }
}
