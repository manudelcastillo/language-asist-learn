//! Construcción del proveedor de IA a partir de los ajustes.

use crate::ai::AiProvider;
use crate::ai::anthropic::AnthropicProvider;
use crate::ai::ollama::OllamaProvider;
use crate::ai::openai::OpenAiProvider;
use crate::secrets::SecretStore;
use crate::settings::{AiSettings, ProviderKind};
use crate::{Error, Result};

/// Crea el proveedor `settings.provider` con su URL base de los ajustes.
///
/// Anthropic y OpenAI usan `api_key` si trae algo (recortado); si no, leen la
/// key del llavero (cuenta = id del proveedor) y, si no hay, devuelven
/// [`Error::MissingApiKey`]. La key recibida nunca se guarda. Ollama no usa
/// key ni consulta el llavero.
pub fn build_provider(
    settings: &AiSettings,
    api_key: Option<&str>,
    secrets: &dyn SecretStore,
    http: reqwest::Client,
) -> Result<Box<dyn AiProvider>> {
    let kind = settings.provider;
    let transient = api_key.map(str::trim).filter(|key| !key.is_empty());
    let api_key = || match transient {
        Some(key) => Ok(key.to_owned()),
        None => secrets
            .get(kind.id())?
            .ok_or(Error::MissingApiKey { provider: kind }),
    };
    Ok(match kind {
        ProviderKind::Anthropic => Box::new(AnthropicProvider::new(
            http,
            settings.anthropic_base_url.clone(),
            api_key()?,
        )),
        ProviderKind::OpenAi => Box::new(OpenAiProvider::new(
            http,
            settings.openai_base_url.clone(),
            api_key()?,
        )),
        ProviderKind::Ollama => {
            Box::new(OllamaProvider::new(http, settings.ollama_base_url.clone()))
        }
    })
}
