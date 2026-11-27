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
/// key ni consulta el llavero. Una URL base que no sea `http://` o
/// `https://` es [`Error::InvalidInput`].
pub fn build_provider(
    settings: &AiSettings,
    api_key: Option<&str>,
    secrets: &dyn SecretStore,
    http: crate::ai::HttpClients,
) -> Result<Box<dyn AiProvider>> {
    let kind = settings.provider;
    let base_url = checked_base_url(match kind {
        ProviderKind::Anthropic => &settings.anthropic_base_url,
        ProviderKind::OpenAi => &settings.openai_base_url,
        ProviderKind::Ollama => &settings.ollama_base_url,
    })?;
    let transient = api_key.map(str::trim).filter(|key| !key.is_empty());
    let api_key = || match transient {
        Some(key) => Ok(key.to_owned()),
        None => secrets
            .get(kind.id())?
            .ok_or(Error::MissingApiKey { provider: kind }),
    };
    Ok(match kind {
        ProviderKind::Anthropic => Box::new(AnthropicProvider::new(http, base_url, api_key()?)),
        ProviderKind::OpenAi => Box::new(OpenAiProvider::new(http, base_url, api_key()?)),
        ProviderKind::Ollama => Box::new(OllamaProvider::new(http, base_url)),
    })
}

/// La URL base recortada, si es una URL `http` o `https` con host.
fn checked_base_url(url: &str) -> Result<String> {
    let url = url.trim();
    match reqwest::Url::parse(url) {
        Ok(parsed) if matches!(parsed.scheme(), "http" | "https") && parsed.has_host() => {
            Ok(url.to_owned())
        }
        // Sin el valor: podría llevar credenciales (`usuario:clave@…`).
        _ => Err(Error::InvalidInput(
            "la URL base debe empezar por http:// o https://".into(),
        )),
    }
}
