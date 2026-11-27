//! Fachada `App`: la API pública del núcleo. La capa de comandos de Tauri
//! solo delega en sus métodos.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::ai::factory::build_provider;
use crate::ai::{AiProvider, ModelInfo, http_client};
use crate::profile::{LearnerProfile, LearnerProfileInput, ProfileRepo};
use crate::secrets::SecretStore;
use crate::settings::{AiSettings, AppSettings, ProviderKind, SettingsRepo};
use crate::store::Store;
use crate::{Error, Result};

/// Resultado de probar la conexión con el proveedor activo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionReport {
    /// El modelo efectivo de los ajustes está en la lista del proveedor.
    pub model_found: bool,
    pub models_count: usize,
}

pub struct App {
    store: Store,
    secrets: Arc<dyn SecretStore>,
    http: reqwest::Client,
}

impl App {
    pub fn new(store: Store, secrets: Arc<dyn SecretStore>) -> App {
        App {
            store,
            secrets,
            http: http_client(),
        }
    }

    pub fn settings(&self) -> Result<AppSettings> {
        SettingsRepo::load(&self.store)
    }

    pub fn save_settings(&self, settings: AppSettings) -> Result<()> {
        SettingsRepo::save(&self.store, &settings)
    }

    pub fn profile(&self) -> Result<Option<LearnerProfile>> {
        ProfileRepo::current(&self.store)
    }

    pub fn save_profile(&self, input: LearnerProfileInput) -> Result<LearnerProfile> {
        ProfileRepo::save(&self.store, input)
    }

    /// Guarda la key (recortada) en el llavero. Ollama no usa key.
    pub fn set_api_key(&self, kind: ProviderKind, key: String) -> Result<()> {
        if kind == ProviderKind::Ollama {
            return Err(Error::InvalidInput("Ollama no usa API key".into()));
        }
        let key = key.trim();
        if key.is_empty() {
            return Err(Error::InvalidInput("la API key está vacía".into()));
        }
        self.secrets.set(kind.id(), key)
    }

    pub fn has_api_key(&self, kind: ProviderKind) -> Result<bool> {
        if kind == ProviderKind::Ollama {
            return Ok(false);
        }
        Ok(self.secrets.get(kind.id())?.is_some())
    }

    pub fn delete_api_key(&self, kind: ProviderKind) -> Result<()> {
        if kind == ProviderKind::Ollama {
            return Ok(());
        }
        self.secrets.delete(kind.id())
    }

    /// Modelos de `kind` con las URLs base guardadas, aunque `kind` no sea
    /// aún el proveedor guardado (la pantalla de ajustes lo usa antes).
    pub async fn list_models(&self, kind: ProviderKind) -> Result<Vec<ModelInfo>> {
        let settings = AiSettings {
            provider: kind,
            ..self.settings()?.ai
        };
        let provider = self.provider(&settings)?;
        Ok(provider.list_models().await?)
    }

    /// Lista los modelos del proveedor activo y comprueba si está el modelo
    /// efectivo. No gasta tokens.
    pub async fn test_connection(&self) -> Result<ConnectionReport> {
        let settings = self.settings()?.ai;
        let provider = self.provider(&settings)?;
        let models = provider.list_models().await?;
        let model = settings.effective_model();
        Ok(ConnectionReport {
            model_found: model.is_some_and(|m| models.iter().any(|info| info.id == m)),
            models_count: models.len(),
        })
    }

    fn provider(&self, settings: &AiSettings) -> Result<Box<dyn AiProvider>> {
        build_provider(settings, self.secrets.as_ref(), self.http.clone())
    }
}
