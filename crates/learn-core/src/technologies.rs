//! Tecnologías y conceptos de un repo: las que propone la detección con IA y
//! las palabras clave que añade el usuario, con su decisión sobre cada una.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, Row};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::ai::AiError;
use crate::lenient;
use crate::store::Store;
use crate::{Error, Result};

/// Rutas de evidencia que se guardan como mucho por tecnología.
pub const MAX_EVIDENCE: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TechKind {
    Language,
    Framework,
    Tool,
    Concept,
    /// Framework o módulo propio del repo.
    Internal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    High,
    Doubt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TechOrigin {
    Ai,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TechStatus {
    Proposed,
    Confirmed,
    Discarded,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Technology {
    pub id: Uuid,
    pub repo_id: Uuid,
    pub name: String,
    pub kind: TechKind,
    pub reason: String,
    /// Rutas del repo que la delatan.
    pub evidence: Vec<String>,
    pub confidence: Confidence,
    /// Pregunta para el usuario cuando la confianza es `Doubt`.
    pub question: Option<String>,
    pub origin: TechOrigin,
    pub status: TechStatus,
}

/// Una entrada de la respuesta de la detección. Un tipo o una confianza
/// desconocidos caen a `Concept` y `Doubt`; los campos que faltan, a vacío.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DetectedTechnology {
    pub name: String,
    #[serde(default = "concept", deserialize_with = "kind_or_concept")]
    pub kind: TechKind,
    #[serde(default)]
    pub reason: String,
    #[serde(default, deserialize_with = "evidence_or_empty")]
    pub evidence: Vec<String>,
    #[serde(default = "doubt", deserialize_with = "confidence_or_doubt")]
    pub confidence: Confidence,
    #[serde(default, deserialize_with = "question_or_none")]
    pub question: Option<String>,
}

fn concept() -> TechKind {
    TechKind::Concept
}

fn doubt() -> Confidence {
    Confidence::Doubt
}

fn kind_or_concept<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<TechKind, D::Error> {
    lenient::or_else(d, concept)
}

fn confidence_or_doubt<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Confidence, D::Error> {
    lenient::or_else(d, doubt)
}

fn evidence_or_empty<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<String>, D::Error> {
    lenient::or_else(d, Vec::new)
}

fn question_or_none<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<String>, D::Error> {
    lenient::or_else(d, || None)
}

/// Clave con la que se casan los nombres: recortada, en minúsculas y con
/// los espacios internos reducidos a uno.
pub fn name_key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Esquema de la entrada de `finish` en la detección.
pub fn detection_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["technologies"],
        "properties": {
            "technologies": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["name", "kind", "reason", "evidence", "confidence", "question"],
                    "properties": {
                        "name": {
                            "type": "string",
                            "description": "Canonical name, e.g. \"WebSocket\", \"Tauri\"."
                        },
                        "kind": {
                            "type": "string",
                            "enum": ["language", "framework", "tool", "concept", "internal"],
                            "description": "`internal`: a framework or module of this repository itself."
                        },
                        "reason": {
                            "type": "string",
                            "description": "One sentence on how the repository uses it."
                        },
                        "evidence": {
                            "type": "array",
                            "items": {"type": "string"},
                            "maxItems": MAX_EVIDENCE,
                            "description": "Repository paths that show it."
                        },
                        "confidence": {"type": "string", "enum": ["high", "doubt"]},
                        "question": {
                            "type": ["string", "null"],
                            "description": "Only for `doubt`: a short yes/no question for the user. Otherwise null."
                        }
                    }
                }
            }
        }
    })
}

/// Las entradas del resultado de la detección. Las que no se pueden leer
/// (sin nombre, por ejemplo) se descartan; si falta la lista, la respuesta
/// no vale.
pub(crate) fn parse_detection(result: &Value) -> Result<Vec<DetectedTechnology>> {
    let entries = result
        .get("technologies")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            AiError::InvalidResponse("la detección no devolvió la lista de tecnologías".into())
        })?;
    Ok(entries
        .iter()
        .filter_map(|entry| serde_json::from_value(entry.clone()).ok())
        .collect())
}

pub struct TechRepo;

const COLUMNS: &str =
    "id, repo_id, name, kind, reason, evidence, confidence, question, origin, status";

fn now() -> Result<String> {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|e| Error::InvalidInput(e.to_string()))
}

/// El texto con que se guarda un valor de enum (el mismo que en el IPC).
fn db_value(value: impl Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(s)) => s,
        other => unreachable!("los enums de tecnologías se serializan como texto: {other:?}"),
    }
}

/// Un enum guardado; un valor desconocido cae a `fallback`.
fn db_enum<T: DeserializeOwned>(raw: String, fallback: T) -> T {
    serde_json::from_value(Value::String(raw)).unwrap_or(fallback)
}

fn from_row(r: &Row) -> rusqlite::Result<Technology> {
    let unreadable = |index: usize, msg: String| {
        rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, msg.into())
    };
    let uuid = |index: usize| -> rusqlite::Result<Uuid> {
        let raw: String = r.get(index)?;
        Uuid::parse_str(&raw).map_err(|e| unreadable(index, format!("id ilegible ({raw}): {e}")))
    };
    let evidence: String = r.get(5)?;
    Ok(Technology {
        id: uuid(0)?,
        repo_id: uuid(1)?,
        name: r.get(2)?,
        kind: db_enum(r.get(3)?, TechKind::Concept),
        reason: r.get(4)?,
        // Perder la evidencia no oculta nada al usuario: cae a vacía.
        evidence: serde_json::from_str(&evidence).unwrap_or_default(),
        confidence: db_enum(r.get(6)?, Confidence::Doubt),
        question: r.get(7)?,
        origin: db_enum(r.get(8)?, TechOrigin::Ai),
        status: db_enum(r.get(9)?, TechStatus::Proposed),
    })
}

fn optional<T>(r: rusqlite::Result<T>) -> rusqlite::Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}

fn to_json(evidence: &[String]) -> Result<String> {
    serde_json::to_string(evidence)
        .map_err(|e| Error::InvalidInput(format!("evidencia no serializable: {e}")))
}

/// Una entrada detectada ya limpia, lista para guardar.
struct Clean {
    name: String,
    key: String,
    kind: TechKind,
    reason: String,
    evidence: String,
    confidence: Confidence,
    question: Option<String>,
}

/// Quita las entradas sin nombre y las repetidas (gana la primera), recorta
/// la evidencia y trata una pregunta vacía como ausente.
fn clean(detected: Vec<DetectedTechnology>) -> Result<Vec<Clean>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for mut d in detected {
        let name = d.name.trim();
        let key = name_key(name);
        if key.is_empty() || !seen.insert(key.clone()) {
            continue;
        }
        d.evidence.truncate(MAX_EVIDENCE);
        out.push(Clean {
            name: name.to_owned(),
            key,
            kind: d.kind,
            reason: d.reason,
            evidence: to_json(&d.evidence)?,
            confidence: d.confidence,
            question: d
                .question
                .map(|q| q.trim().to_owned())
                .filter(|q| !q.is_empty()),
        });
    }
    Ok(out)
}

impl TechRepo {
    /// Las tecnologías del repo, en orden de alta.
    pub fn list(store: &Store, repo_id: Uuid) -> Result<Vec<Technology>> {
        store.with_conn(|conn| Self::list_in(conn, repo_id))
    }

    fn list_in(conn: &Connection, repo_id: Uuid) -> rusqlite::Result<Vec<Technology>> {
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM technologies WHERE repo_id = ?1 ORDER BY created_at, rowid"
        ))?;
        stmt.query_map([repo_id.to_string()], from_row)?.collect()
    }

    pub fn get(store: &Store, id: Uuid) -> Result<Technology> {
        store
            .with_conn(|conn| {
                optional(conn.query_row(
                    &format!("SELECT {COLUMNS} FROM technologies WHERE id = ?1"),
                    [id.to_string()],
                    from_row,
                ))
            })?
            .ok_or_else(|| Error::NotFound(format!("tecnología {id}")))
    }

    /// Añade una palabra clave del usuario (confirmada). Si el repo ya tiene
    /// una entrada con el mismo nombre normalizado, la confirma y la devuelve.
    pub fn add_keyword(store: &Store, repo_id: Uuid, name: String) -> Result<Technology> {
        let name = name.trim();
        let key = name_key(name);
        if key.is_empty() {
            return Err(Error::InvalidInput("la palabra clave está vacía".into()));
        }
        let ts = now()?;
        let id = store.with_tx(|conn| {
            let repo_exists = optional(conn.query_row(
                "SELECT 1 FROM repos WHERE id = ?1",
                [repo_id.to_string()],
                |_| Ok(()),
            ))?
            .is_some();
            if !repo_exists {
                return Err(Error::NotFound(format!("repositorio {repo_id}")));
            }
            let existing: Option<String> = optional(conn.query_row(
                "SELECT id FROM technologies WHERE repo_id = ?1 AND name_key = ?2",
                (repo_id.to_string(), &key),
                |r| r.get(0),
            ))?;
            if let Some(id) = existing {
                conn.execute(
                    "UPDATE technologies SET status = ?1, updated_at = ?2 WHERE id = ?3",
                    (db_value(TechStatus::Confirmed), &ts, &id),
                )?;
                return Ok(id);
            }
            let id = Uuid::new_v4().to_string();
            conn.execute(
                "INSERT INTO technologies(id, repo_id, name, name_key, kind, reason, evidence,
                     confidence, question, origin, status, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, '', '[]', ?6, NULL, ?7, ?8, ?9, ?9)",
                (
                    &id,
                    repo_id.to_string(),
                    name,
                    &key,
                    db_value(TechKind::Concept),
                    db_value(Confidence::High),
                    db_value(TechOrigin::User),
                    db_value(TechStatus::Confirmed),
                    &ts,
                ),
            )?;
            Ok(id)
        })?;
        let id = Uuid::parse_str(&id)
            .map_err(|e| Error::Db(format!("id de tecnología ilegible ({id}): {e}")))?;
        Self::get(store, id)
    }

    pub fn set_status(store: &Store, id: Uuid, status: TechStatus) -> Result<Technology> {
        let ts = now()?;
        let changed = store.with_conn(|conn| {
            conn.execute(
                "UPDATE technologies SET status = ?1, updated_at = ?2 WHERE id = ?3",
                (db_value(status), &ts, id.to_string()),
            )
        })?;
        if changed == 0 {
            return Err(Error::NotFound(format!("tecnología {id}")));
        }
        Self::get(store, id)
    }

    /// Confirma la tecnología al empezar un plan de ella (si estaba propuesta
    /// o descartada). `NotFound` si no existe.
    pub(crate) fn confirm_in(conn: &Connection, id: Uuid) -> Result<()> {
        let exists = optional(conn.query_row(
            "SELECT 1 FROM technologies WHERE id = ?1",
            [id.to_string()],
            |_| Ok(()),
        ))?
        .is_some();
        if !exists {
            return Err(Error::NotFound(format!("tecnología {id}")));
        }
        let confirmed = db_value(TechStatus::Confirmed);
        conn.execute(
            "UPDATE technologies SET status = ?1, updated_at = ?2 WHERE id = ?3 AND status <> ?1",
            (&confirmed, now()?, id.to_string()),
        )?;
        Ok(())
    }

    /// Fusiona el resultado de una detección con lo guardado y devuelve la
    /// lista resultante. Todo o nada.
    pub fn merge_detected(
        store: &Store,
        repo_id: Uuid,
        detected: Vec<DetectedTechnology>,
    ) -> Result<Vec<Technology>> {
        store.with_tx(|conn| {
            Self::merge_detected_in(conn, repo_id, detected)?;
            Ok(Self::list_in(conn, repo_id)?)
        })
    }

    /// Casa por nombre normalizado. Una existente actualiza tipo, motivo,
    /// evidencia, confianza y pregunta, y conserva nombre, origen y estado
    /// (la decisión del usuario). Una nueva entra como propuesta de la IA.
    /// Las propuestas de la IA sin decidir que ya no se detectan y no tienen
    /// plan se borran.
    pub(crate) fn merge_detected_in(
        conn: &Connection,
        repo_id: Uuid,
        detected: Vec<DetectedTechnology>,
    ) -> Result<()> {
        let detected = clean(detected)?;
        let ts = now()?;
        let repo = repo_id.to_string();
        let existing: HashMap<String, String> = {
            let mut stmt =
                conn.prepare("SELECT name_key, id FROM technologies WHERE repo_id = ?1")?;
            stmt.query_map([&repo], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?
        };
        for d in &detected {
            match existing.get(&d.key) {
                Some(id) => {
                    conn.execute(
                        "UPDATE technologies SET kind = ?1, reason = ?2, evidence = ?3,
                             confidence = ?4, question = ?5, updated_at = ?6
                         WHERE id = ?7",
                        (
                            db_value(d.kind),
                            &d.reason,
                            &d.evidence,
                            db_value(d.confidence),
                            &d.question,
                            &ts,
                            id,
                        ),
                    )?;
                }
                None => {
                    conn.execute(
                        "INSERT INTO technologies(id, repo_id, name, name_key, kind, reason,
                             evidence, confidence, question, origin, status, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
                        (
                            Uuid::new_v4().to_string(),
                            &repo,
                            &d.name,
                            &d.key,
                            db_value(d.kind),
                            &d.reason,
                            &d.evidence,
                            db_value(d.confidence),
                            &d.question,
                            db_value(TechOrigin::Ai),
                            db_value(TechStatus::Proposed),
                            &ts,
                        ),
                    )?;
                }
            }
        }
        let detected_keys: HashSet<&str> = detected.iter().map(|d| d.key.as_str()).collect();
        let mut delete = conn.prepare(
            "DELETE FROM technologies
             WHERE id = ?1 AND origin = ?2 AND status = ?3
               AND NOT EXISTS (SELECT 1 FROM learnings WHERE technology_id = technologies.id)",
        )?;
        for (key, id) in &existing {
            if !detected_keys.contains(key.as_str()) {
                delete.execute((id, db_value(TechOrigin::Ai), db_value(TechStatus::Proposed)))?;
            }
        }
        Ok(())
    }
}
