//! Registro del uso de cada operación de IA en la tabla `ai_usage`.

use rusqlite::Connection;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::ai::Usage;
use crate::{Error, Result};

/// A qué pertenece un uso: el repo, el aprendizaje, o ambos.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct UsageScope {
    pub repo_id: Option<Uuid>,
    pub learning_id: Option<Uuid>,
}

/// Guarda una fila de uso (`operation` es `"detect"`, `"explore"`…).
pub(crate) fn record_usage(
    conn: &Connection,
    operation: &str,
    model: &str,
    scope: UsageScope,
    usage: Usage,
) -> Result<()> {
    let ts = OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|e| Error::InvalidInput(e.to_string()))?;
    let tokens = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
    conn.execute(
        "INSERT INTO ai_usage(id, learning_id, repo_id, operation, model, input_tokens,
             cached_input_tokens, output_tokens, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        (
            Uuid::new_v4().to_string(),
            scope.learning_id.map(|id| id.to_string()),
            scope.repo_id.map(|id| id.to_string()),
            operation,
            model,
            tokens(usage.input_tokens),
            tokens(usage.cached_input_tokens),
            tokens(usage.output_tokens),
            &ts,
        ),
    )?;
    Ok(())
}
