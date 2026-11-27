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
/// Anthropic y OpenAI leen la API key del llavero (cuenta = id del
/// proveedor) y, si no hay, devuelven [`Error::MissingApiKey`]. Ollama no
/// usa key ni consulta el llavero.
pub fn build_provider(
    settings: &AiSettings,
    secrets: &dyn SecretStore,
    http: reqwest::Client,
) -> Result<Box<dyn AiProvider>> {
    let kind = settings.provider;
    let api_key = || {
        secrets
            .get(kind.id())?
            .ok_or(Error::MissingApiKey { provider: kind })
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
