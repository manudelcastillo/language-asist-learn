use crate::ai::AiError;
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

impl Error {
    /// Identificador estable del tipo de error para la UI (camelCase).
    fn kind(&self) -> String {
        let kind = match self {
            Error::Db(_) => "db",
            Error::Io(_) => "io",
            Error::NotFound(_) => "notFound",
            Error::InvalidInput(_) => "invalidInput",
            Error::SecretStoreUnavailable(_) => "secretStoreUnavailable",
            Error::MissingApiKey { .. } => "missingApiKey",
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
    fn error_kind_tools_unsupported() {
        let value = serde_json::to_value(Error::from(AiError::ToolsUnsupported)).unwrap();
        assert_eq!(value["kind"], "ai.toolsUnsupported");
    }
}
