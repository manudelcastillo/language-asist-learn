use crate::ai::AiError;
use crate::explore::{ExploreError, ExploreErrorKind};
use crate::runner::RunnerError;
use crate::settings::ProviderKind;
use serde::ser::{Serialize, SerializeStruct, Serializer};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("error de base de datos: {0}")]
    Db(String),
    #[error("error de E/S: {0}")]
    Io(String),
    #[error("no encontrado: {0}")]
    NotFound(String),
    #[error("entrada no válida: {0}")]
    InvalidInput(String),
    #[error("almacén de secretos no disponible: {0}")]
    SecretStoreUnavailable(String),
    #[error("falta la API key de {}", provider.id())]
    MissingApiKey { provider: ProviderKind },
    #[error(transparent)]
    Ai(#[from] AiError),
    #[error("operación cancelada")]
    Cancelled,
    #[error("Docker no está disponible: {0}")]
    DockerUnavailable(String),
    #[error("error de Docker: {0}")]
    Docker(String),
    /// La IA no logró un ejercicio que pase la verificación tras las
    /// correcciones; el mensaje es la nota que se guarda en el ejercicio.
    #[error("{0}")]
    ExerciseUnverifiable(String),
    /// Fallo inesperado del propio núcleo (p. ej. una tarea que entró en pánico).
    #[error("error interno: {0}")]
    Internal(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e.to_string())
    }
}

impl From<rusqlite_migration::Error> for Error {
    fn from(e: rusqlite_migration::Error) -> Self {
        Error::Db(e.to_string())
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

impl From<ExploreError> for Error {
    fn from(e: ExploreError) -> Self {
        match e.kind {
            ExploreErrorKind::Cancelled => Error::Cancelled,
            ExploreErrorKind::ToolsUnsupported => Error::Ai(AiError::ToolsUnsupported),
            ExploreErrorKind::NoResult => Error::Ai(AiError::InvalidResponse(
                "la exploración terminó sin resultado".into(),
            )),
            ExploreErrorKind::Ai(e) => Error::Ai(e),
        }
    }
}

impl From<RunnerError> for Error {
    fn from(e: RunnerError) -> Self {
        match e {
            RunnerError::Unavailable(status) => Error::DockerUnavailable(status.to_string()),
            RunnerError::ImageNotFound(_) => Error::Docker(e.to_string()),
            RunnerError::Cancelled => Error::Cancelled,
            RunnerError::Docker(message) => Error::Docker(message),
        }
    }
}

impl Error {
    /// Identificador estable del tipo de error para la UI (camelCase).
    pub fn kind(&self) -> String {
        let kind = match self {
            Error::Db(_) => "db",
            Error::Io(_) => "io",
            Error::NotFound(_) => "notFound",
            Error::InvalidInput(_) => "invalidInput",
            Error::SecretStoreUnavailable(_) => "secretStoreUnavailable",
            Error::MissingApiKey { .. } => "missingApiKey",
            Error::Cancelled => "cancelled",
            Error::DockerUnavailable(_) => "dockerUnavailable",
            Error::Docker(_) => "docker",
            Error::ExerciseUnverifiable(_) => "exerciseUnverifiable",
            Error::Internal(_) => "internal",
            Error::Ai(ai) => return format!("ai.{}", ai.kind()),
        };
        kind.to_owned()
    }
}

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("Error", 2)?;
        state.serialize_field("kind", &self.kind())?;
        state.serialize_field("message", &self.to_string())?;
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn error_serializes_kind_and_message() {
        let value = serde_json::to_value(Error::NotFound("perfil".into())).unwrap();
        assert_eq!(
            value,
            json!({"kind": "notFound", "message": "no encontrado: perfil"})
        );
    }

    #[test]
    fn error_kind_for_ai_auth() {
        let value = serde_json::to_value(Error::from(AiError::Auth)).unwrap();
        assert_eq!(value["kind"], "ai.auth");
    }

    #[test]
    fn error_kind_for_every_ai_variant() {
        let cases = [
            (AiError::Auth, "ai.auth"),
            (
                AiError::RateLimited {
                    retry_after_secs: None,
                },
                "ai.rateLimited",
            ),
            (AiError::Network("x".into()), "ai.network"),
            (AiError::Timeout, "ai.timeout"),
            (AiError::Refusal, "ai.refusal"),
            (AiError::InvalidResponse("x".into()), "ai.invalidResponse"),
            (
                AiError::Http {
                    status: 500,
                    body: String::new(),
                },
                "ai.http",
            ),
            (AiError::ToolsUnsupported, "ai.toolsUnsupported"),
        ];
        for (ai, kind) in cases {
            assert_eq!(serde_json::to_value(Error::from(ai)).unwrap()["kind"], kind);
        }
    }

    #[test]
    fn cancelled_kind_and_message() {
        let value = serde_json::to_value(Error::Cancelled).unwrap();
        assert_eq!(
            value,
            json!({"kind": "cancelled", "message": "operación cancelada"})
        );
    }

    #[test]
    fn internal_kind() {
        let value = serde_json::to_value(Error::Internal("x".into())).unwrap();
        assert_eq!(
            value,
            json!({"kind": "internal", "message": "error interno: x"})
        );
    }

    #[test]
    fn explore_errors_map_to_errors() {
        let err = |kind| ExploreError {
            kind,
            usage: crate::ai::Usage::default(),
        };
        assert!(matches!(
            Error::from(err(ExploreErrorKind::Cancelled)),
            Error::Cancelled
        ));
        assert!(matches!(
            Error::from(err(ExploreErrorKind::ToolsUnsupported)),
            Error::Ai(AiError::ToolsUnsupported)
        ));
        match Error::from(err(ExploreErrorKind::NoResult)) {
            Error::Ai(AiError::InvalidResponse(msg)) => {
                assert_eq!(msg, "la exploración terminó sin resultado")
            }
            other => panic!("inesperado: {other:?}"),
        }
        assert!(matches!(
            Error::from(err(ExploreErrorKind::Ai(AiError::Timeout))),
            Error::Ai(AiError::Timeout)
        ));
    }

    #[test]
    fn error_kind_tools_unsupported() {
        let value = serde_json::to_value(Error::from(AiError::ToolsUnsupported)).unwrap();
        assert_eq!(value["kind"], "ai.toolsUnsupported");
    }
}
