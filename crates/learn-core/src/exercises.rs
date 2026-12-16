//! Ejercicios de un plan de estudio: tipos y persistencia.
//!
//! Un ejercicio nace como esquema (título, meta y dificultad) y después se
//! prepara: enunciado, tipo y, si se puede ejecutar, el entorno. Los comandos
//! y la imagen del entorno son internos y nunca viajan a la interfaz.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::learnings::{LearningRepo, count_at, opt_uuid_at, uuid_at};
use crate::review::ConceptRepo;
use crate::store::{Store, db_enum, db_value, now};
use crate::{Error, Result};

/// Intentos que devuelve el detalle como mucho.
const DETAIL_ATTEMPTS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExerciseStatus {
    Outlined,
    Ready,
    Passed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExerciseKind {
    Tested,
    ReviewOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AttemptKind {
    Run,
    Check,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exercise {
    pub id: Uuid,
    pub learning_id: Uuid,
    pub section_id: Option<Uuid>,
    /// 1..n dentro de su sección (o de los que no tienen sección).
    pub position: u32,
    pub title: String,
    pub goal: String,
    pub difficulty: Difficulty,
    pub status: ExerciseStatus,
    pub kind: Option<ExerciseKind>,
    pub note: Option<String>,
    pub statement: Option<String>,
    /// Hay un comando para "Ejecutar".
    pub can_run: bool,
    pub workspace_path: Option<String>,
    pub env_ready: bool,
    pub solution_revealed: bool,
    pub updated_at: String,
}

/// Entorno de ejecución de un ejercicio. Interno: no va al IPC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExerciseEnv {
    pub image: String,
    pub workdir: String,
    pub install_command: Option<String>,
    pub test_command: Option<String>,
    pub run_command: Option<String>,
    pub timeout_seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub id: Uuid,
    pub kind: AttemptKind,
    pub passed: Option<bool>,
    pub exit_code: Option<i64>,
    pub timed_out: bool,
    pub duration_ms: u64,
    pub output: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: Uuid,
    pub role: MessageRole,
    pub content: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub id: Uuid,
    pub content: String,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExerciseDetail {
    #[serde(flatten)]
    pub exercise: Exercise,
    /// Los últimos, el más reciente primero.
    pub attempts: Vec<Attempt>,
    /// Por fecha.
    pub messages: Vec<ChatMessage>,
    /// La última.
    pub review: Option<Review>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineDraft {
    pub title: String,
    pub goal: String,
    pub difficulty: Difficulty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedExercise {
    pub kind: ExerciseKind,
    pub note: Option<String>,
    pub statement: String,
    /// `None` en los ejercicios solo de revisión.
    pub env: Option<ExerciseEnv>,
    pub workspace_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAttempt {
    pub kind: AttemptKind,
    pub passed: Option<bool>,
    pub exit_code: Option<i64>,
    pub timed_out: bool,
    pub duration_ms: u64,
    pub output: String,
}

const EXERCISE_COLUMNS: &str = "e.id, e.learning_id, e.section_id, e.position, e.title, e.goal,
    e.difficulty, e.status, e.kind, e.note, e.statement, COALESCE(e.run_command, '') <> '',
    e.workspace_path, e.env_ready, e.solution_revealed, e.updated_at";

fn exercise_from_row(r: &Row) -> rusqlite::Result<Exercise> {
    let kind: Option<String> = r.get(8)?;
    Ok(Exercise {
        id: uuid_at(r, 0)?,
        learning_id: uuid_at(r, 1)?,
        section_id: opt_uuid_at(r, 2)?,
        position: count_at(r, 3)?,
        title: r.get(4)?,
        goal: r.get(5)?,
        difficulty: db_enum(r.get(6)?, Difficulty::Medium),
        status: db_enum(r.get(7)?, ExerciseStatus::Outlined),
        kind: kind.map(|k| db_enum(k, ExerciseKind::Tested)),
        note: r.get(9)?,
        statement: r.get(10)?,
        can_run: r.get(11)?,
        workspace_path: r.get(12)?,
        env_ready: r.get(13)?,
        solution_revealed: r.get(14)?,
        updated_at: r.get(15)?,
    })
}

fn not_found(id: Uuid) -> Error {
    Error::NotFound(format!("ejercicio {id}"))
}

fn require_changed(changed: usize, id: Uuid) -> Result<()> {
    if changed == 0 {
        return Err(not_found(id));
    }
    Ok(())
}

pub struct ExerciseRepo;

impl ExerciseRepo {
    /// Crea los esquemas, numerados a continuación de los que ya tenga esa
    /// sección (o los que no tienen sección), y los devuelve.
    pub fn add_outlines(
        store: &Store,
        learning_id: Uuid,
        section_id: Option<Uuid>,
        drafts: Vec<OutlineDraft>,
    ) -> Result<Vec<Exercise>> {
        store.with_tx(|conn| {
            LearningRepo::require_in(conn, learning_id)?;
            if let Some(section_id) = section_id {
                let exists = conn
                    .query_row(
                        "SELECT 1 FROM sections WHERE id = ?1 AND learning_id = ?2",
                        params![section_id.to_string(), learning_id.to_string()],
                        |_| Ok(()),
                    )
                    .optional()?
                    .is_some();
                if !exists {
                    return Err(Error::NotFound(format!("sección {section_id}")));
                }
            }
            let section = section_id.map(|s| s.to_string());
            let last: i64 = conn.query_row(
                "SELECT COALESCE(MAX(position), 0) FROM exercises
                 WHERE learning_id = ?1 AND section_id IS ?2",
                params![learning_id.to_string(), section],
                |r| r.get(0),
            )?;
            let ts = now()?;
            let mut out = Vec::with_capacity(drafts.len());
            for (offset, draft) in (1_i64..).zip(&drafts) {
                let id = Uuid::new_v4();
                conn.execute(
                    "INSERT INTO exercises(id, learning_id, section_id, position, title, goal,
                        difficulty, status, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
                    params![
                        id.to_string(),
                        learning_id.to_string(),
                        section,
                        last + offset,
                        draft.title,
                        draft.goal,
                        db_value(draft.difficulty),
                        db_value(ExerciseStatus::Outlined),
                        ts,
                    ],
                )?;
                out.push(Self::get_in(conn, id)?);
            }
            Ok(out)
        })
    }

    pub fn get(store: &Store, id: Uuid) -> Result<Exercise> {
        store.with_conn(|conn| Ok(Self::get_in(conn, id)))?
    }

    pub(crate) fn get_in(conn: &Connection, id: Uuid) -> Result<Exercise> {
        conn.query_row(
            &format!("SELECT {EXERCISE_COLUMNS} FROM exercises e WHERE e.id = ?1"),
            [id.to_string()],
            exercise_from_row,
        )
        .optional()?
        .ok_or_else(|| not_found(id))
    }

    pub fn detail(store: &Store, id: Uuid) -> Result<ExerciseDetail> {
        store.with_tx(|conn| {
            let exercise = Self::get_in(conn, id)?;
            let attempts = {
                let mut stmt = conn.prepare(
                    "SELECT id, kind, passed, exit_code, timed_out, duration_ms, output, created_at
                     FROM exercise_attempts WHERE exercise_id = ?1
                     ORDER BY created_at DESC, rowid DESC LIMIT ?2",
                )?;
                stmt.query_map(params![id.to_string(), DETAIL_ATTEMPTS as i64], |r| {
                    let duration: i64 = r.get(5)?;
                    Ok(Attempt {
                        id: uuid_at(r, 0)?,
                        kind: db_enum(r.get(1)?, AttemptKind::Run),
                        passed: r.get(2)?,
                        exit_code: r.get(3)?,
                        timed_out: r.get(4)?,
                        duration_ms: u64::try_from(duration).unwrap_or(0),
                        output: r.get(6)?,
                        created_at: r.get(7)?,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?
            };
            let messages = {
                let mut stmt = conn.prepare(
                    "SELECT id, role, content, created_at FROM exercise_messages
                     WHERE exercise_id = ?1 ORDER BY created_at, rowid",
                )?;
                stmt.query_map([id.to_string()], message_from_row)?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            };
            let review = conn
                .query_row(
                    "SELECT id, content, created_at FROM exercise_reviews
                     WHERE exercise_id = ?1 ORDER BY created_at DESC, rowid DESC LIMIT 1",
                    [id.to_string()],
                    |r| {
                        Ok(Review {
                            id: uuid_at(r, 0)?,
                            content: r.get(1)?,
                            created_at: r.get(2)?,
                        })
                    },
                )
                .optional()?;
            Ok(ExerciseDetail {
                exercise,
                attempts,
                messages,
                review,
            })
        })
    }

    /// El entorno del ejercicio; `InvalidInput` si aún no está preparado (o
    /// es solo de revisión).
    pub fn env(store: &Store, id: Uuid) -> Result<ExerciseEnv> {
        let env = store.with_conn(|conn| {
            conn.query_row(
                "SELECT image, workdir, install_command, test_command, run_command, timeout_seconds
                 FROM exercises WHERE id = ?1",
                [id.to_string()],
                |r| {
                    let image: Option<String> = r.get(0)?;
                    let workdir: Option<String> = r.get(1)?;
                    let timeout: Option<i64> = r.get(5)?;
                    Ok(image.zip(workdir).map(|(image, workdir)| ExerciseEnv {
                        image,
                        workdir,
                        install_command: r.get(2).unwrap_or(None),
                        test_command: r.get(3).unwrap_or(None),
                        run_command: r.get(4).unwrap_or(None),
                        timeout_seconds: timeout.and_then(|t| u32::try_from(t).ok()).unwrap_or(120),
                    }))
                },
            )
            .optional()
        })?;
        match env {
            None => Err(not_found(id)),
            Some(None) => Err(Error::InvalidInput(format!(
                "el ejercicio {id} aún no tiene entorno"
            ))),
            Some(Some(env)) => Ok(env),
        }
    }

    /// Los ejercicios del plan: por sección y posición; los que no tienen
    /// sección, al final.
    pub fn list_for_learning(store: &Store, learning_id: Uuid) -> Result<Vec<Exercise>> {
        store.with_conn(|conn| Ok(Self::list_for_learning_in(conn, learning_id)))?
    }

    /// [`ExerciseRepo::list_for_learning`] sobre una conexión dada.
    pub(crate) fn list_for_learning_in(
        conn: &Connection,
        learning_id: Uuid,
    ) -> Result<Vec<Exercise>> {
        let mut stmt = conn.prepare(&format!(
            "SELECT {EXERCISE_COLUMNS} FROM exercises e LEFT JOIN sections s ON s.id = e.section_id
             WHERE e.learning_id = ?1
             ORDER BY s.id IS NULL, s.position, e.position, e.rowid"
        ))?;
        let exercises = stmt
            .query_map([learning_id.to_string()], exercise_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(exercises)
    }

    /// Guarda la preparación y deja el ejercicio listo. `env_ready` solo si
    /// hay entorno.
    /// Solo tests.
    #[cfg(any(test, feature = "test-util"))]
    pub fn set_prepared(store: &Store, id: Uuid, prepared: &PreparedExercise) -> Result<()> {
        store.with_tx(|conn| Self::set_prepared_in(conn, id, prepared))
    }

    /// [`ExerciseRepo::set_prepared`] dentro de una transacción.
    pub(crate) fn set_prepared_in(
        conn: &Connection,
        id: Uuid,
        prepared: &PreparedExercise,
    ) -> Result<()> {
        let env = prepared.env.as_ref();
        let changed = conn.execute(
            "UPDATE exercises SET status = ?1, kind = ?2, note = ?3, statement = ?4,
                image = ?5, workdir = ?6, install_command = ?7, test_command = ?8,
                run_command = ?9, timeout_seconds = ?10, workspace_path = ?11,
                env_ready = ?12, updated_at = ?13
             WHERE id = ?14",
            params![
                db_value(ExerciseStatus::Ready),
                db_value(prepared.kind),
                prepared.note,
                prepared.statement,
                env.map(|e| &e.image),
                env.map(|e| &e.workdir),
                env.and_then(|e| e.install_command.as_ref()),
                env.and_then(|e| e.test_command.as_ref()),
                env.and_then(|e| e.run_command.as_ref()),
                env.map(|e| i64::from(e.timeout_seconds)),
                prepared.workspace_path,
                env.is_some(),
                now()?,
                id.to_string(),
            ],
        )?;
        require_changed(changed, id)
    }

    /// Solo tests.
    #[cfg(any(test, feature = "test-util"))]
    pub fn set_failed(store: &Store, id: Uuid, note: &str) -> Result<()> {
        store.with_tx(|conn| Self::set_failed_in(conn, id, note))
    }

    pub(crate) fn set_failed_in(conn: &Connection, id: Uuid, note: &str) -> Result<()> {
        let changed = conn.execute(
            "UPDATE exercises SET status = ?1, note = ?2, updated_at = ?3 WHERE id = ?4",
            params![
                db_value(ExerciseStatus::Failed),
                note,
                now()?,
                id.to_string()
            ],
        )?;
        require_changed(changed, id)
    }

    pub fn set_status(store: &Store, id: Uuid, status: ExerciseStatus) -> Result<()> {
        store.with_tx(|conn| Self::set_status_in(conn, id, status))
    }

    pub(crate) fn set_status_in(conn: &Connection, id: Uuid, status: ExerciseStatus) -> Result<()> {
        let changed = conn.execute(
            "UPDATE exercises SET status = ?1, updated_at = ?2 WHERE id = ?3",
            params![db_value(status), now()?, id.to_string()],
        )?;
        require_changed(changed, id)
    }

    pub fn set_env_ready(store: &Store, id: Uuid, ready: bool) -> Result<()> {
        store.with_tx(|conn| Self::set_env_ready_in(conn, id, ready))
    }

    pub(crate) fn set_env_ready_in(conn: &Connection, id: Uuid, ready: bool) -> Result<()> {
        let changed = conn.execute(
            "UPDATE exercises SET env_ready = ?1, updated_at = ?2 WHERE id = ?3",
            params![ready, now()?, id.to_string()],
        )?;
        require_changed(changed, id)
    }

    /// Los ejercicios dados dejan de tener el entorno listo (se borró su
    /// imagen), en una transacción. Los que no existen se ignoran.
    pub fn clear_env_ready(store: &Store, ids: &[Uuid]) -> Result<()> {
        let ts = now()?;
        store.with_tx(|conn| {
            let mut stmt = conn.prepare(
                "UPDATE exercises SET env_ready = 0, updated_at = ?1 WHERE id = ?2 AND env_ready <> 0",
            )?;
            for id in ids {
                stmt.execute(params![ts, id.to_string()])?;
            }
            Ok(())
        })
    }

    pub fn set_solution_revealed(store: &Store, id: Uuid) -> Result<()> {
        store.with_tx(|conn| {
            let changed = conn.execute(
                "UPDATE exercises SET solution_revealed = 1, updated_at = ?1 WHERE id = ?2",
                params![now()?, id.to_string()],
            )?;
            require_changed(changed, id)
        })
    }

    /// Guarda un intento. Un "Comprobar" que pasa marca el ejercicio como
    /// superado; uno posterior que falla no lo revierte, y "Ejecutar" nunca
    /// cambia el estado.
    pub fn add_attempt(store: &Store, exercise_id: Uuid, attempt: NewAttempt) -> Result<Attempt> {
        store.with_tx(|conn| Self::add_attempt_in(conn, exercise_id, attempt))
    }

    pub(crate) fn add_attempt_in(
        conn: &Connection,
        exercise_id: Uuid,
        attempt: NewAttempt,
    ) -> Result<Attempt> {
        require_exercise(conn, exercise_id)?;
        let id = Uuid::new_v4();
        let ts = now()?;
        let duration = i64::try_from(attempt.duration_ms).unwrap_or(i64::MAX);
        conn.execute(
            "INSERT INTO exercise_attempts(id, exercise_id, kind, passed, exit_code, timed_out,
                duration_ms, output, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id.to_string(),
                exercise_id.to_string(),
                db_value(attempt.kind),
                attempt.passed,
                attempt.exit_code,
                attempt.timed_out,
                duration,
                attempt.output,
                ts,
            ],
        )?;
        // Solo se muestran los últimos: los anteriores pierden la salida (hasta
        // 200 KB cada uno) pero conservan la fila, que cuenta para sugerir conceptos.
        conn.execute(
            "UPDATE exercise_attempts SET output = '' WHERE exercise_id = ?1 AND output <> ''
               AND id NOT IN (SELECT id FROM exercise_attempts WHERE exercise_id = ?1
                              ORDER BY created_at DESC, rowid DESC LIMIT ?2)",
            params![exercise_id.to_string(), DETAIL_ATTEMPTS as i64],
        )?;
        if attempt.kind == AttemptKind::Check && attempt.passed == Some(true) {
            Self::set_status_in(conn, exercise_id, ExerciseStatus::Passed)?;
        } else {
            touch(conn, exercise_id, &ts)?;
        }
        Ok(Attempt {
            id,
            kind: attempt.kind,
            passed: attempt.passed,
            exit_code: attempt.exit_code,
            timed_out: attempt.timed_out,
            duration_ms: attempt.duration_ms,
            output: attempt.output,
            created_at: ts,
        })
    }

    pub fn add_message(
        store: &Store,
        exercise_id: Uuid,
        role: MessageRole,
        content: &str,
    ) -> Result<ChatMessage> {
        store.with_tx(|conn| Self::add_message_in(conn, exercise_id, role, content))
    }

    pub(crate) fn add_message_in(
        conn: &Connection,
        exercise_id: Uuid,
        role: MessageRole,
        content: &str,
    ) -> Result<ChatMessage> {
        require_exercise(conn, exercise_id)?;
        let id = Uuid::new_v4();
        let ts = now()?;
        conn.execute(
            "INSERT INTO exercise_messages(id, exercise_id, role, content, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                id.to_string(),
                exercise_id.to_string(),
                db_value(role),
                content,
                ts
            ],
        )?;
        touch(conn, exercise_id, &ts)?;
        Ok(ChatMessage {
            id,
            role,
            content: content.to_owned(),
            created_at: ts,
        })
    }

    /// Solo tests.
    #[cfg(any(test, feature = "test-util"))]
    pub fn add_review(store: &Store, exercise_id: Uuid, content: &str) -> Result<Review> {
        store.with_tx(|conn| Self::add_review_in(conn, exercise_id, content))
    }

    pub(crate) fn add_review_in(
        conn: &Connection,
        exercise_id: Uuid,
        content: &str,
    ) -> Result<Review> {
        require_exercise(conn, exercise_id)?;
        let id = Uuid::new_v4();
        let ts = now()?;
        conn.execute(
            "INSERT INTO exercise_reviews(id, exercise_id, content, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![id.to_string(), exercise_id.to_string(), content, ts],
        )?;
        touch(conn, exercise_id, &ts)?;
        Ok(Review {
            id,
            content: content.to_owned(),
            created_at: ts,
        })
    }

    /// Borra el ejercicio con sus intentos, mensajes y revisiones. Su
    /// concepto de repaso activo pasa a teórico; uno sugerido o descartado
    /// se borra.
    pub fn delete(store: &Store, id: Uuid) -> Result<()> {
        store.with_tx(|conn| Self::delete_in(conn, id))
    }

    pub(crate) fn delete_in(conn: &Connection, id: Uuid) -> Result<()> {
        ConceptRepo::detach_exercise_in(conn, id)?;
        let changed = conn.execute("DELETE FROM exercises WHERE id = ?1", [id.to_string()])?;
        require_changed(changed, id)
    }
}

/// `NotFound` si el ejercicio no existe: una escritura tardía de una
/// operación cuyo ejercicio se borró no es un error de la base.
fn require_exercise(conn: &Connection, id: Uuid) -> Result<()> {
    let exists = conn
        .query_row(
            "SELECT 1 FROM exercises WHERE id = ?1",
            [id.to_string()],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if !exists {
        return Err(not_found(id));
    }
    Ok(())
}

fn message_from_row(r: &Row) -> rusqlite::Result<ChatMessage> {
    Ok(ChatMessage {
        id: uuid_at(r, 0)?,
        role: db_enum(r.get(1)?, MessageRole::User),
        content: r.get(2)?,
        created_at: r.get(3)?,
    })
}

/// Marca la actividad del ejercicio.
fn touch(conn: &Connection, exercise_id: Uuid, ts: &str) -> Result<()> {
    let changed = conn.execute(
        "UPDATE exercises SET updated_at = ?1 WHERE id = ?2",
        (ts, exercise_id.to_string()),
    )?;
    require_changed(changed, exercise_id)
}
