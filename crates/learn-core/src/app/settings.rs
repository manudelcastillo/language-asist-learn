//! Ajustes, perfil, llavero y conexión con el proveedor.

use crate::ai::factory::build_provider;
use crate::ai::{AiProvider, ModelInfo};
use crate::profile::{LearnerProfile, LearnerProfileInput, ProfileRepo};
use crate::settings::{AiSettings, AppSettings, ProviderKind, SettingsRepo};
use crate::{Error, Result};

use super::{App, ConnectionReport};

impl App {
    pub fn settings(&self) -> Result<AppSettings> {
        SettingsRepo::load(&self.inner.store)
    }

    /// Guarda los ajustes. Una carpeta de trabajo en blanco se guarda como
    /// `None` (la de por defecto); si no, tras expandir `~` debe ser absoluta,
    /// no ser la raíz, la carpeta personal en sí ni estar dentro de la
    /// carpeta de datos de la app, y existir o poder crearse (se crea). Si no
    /// vale es `InvalidInput` y no se guarda nada. Solo se valida (y se
    /// crea) si cambia respecto a la guardada. Los ejercicios ya preparados
    /// conservan su carpeta.
    pub fn save_settings(&self, settings: AppSettings) -> Result<()> {
        let data_dir = &self.inner.paths.data_dir;
        let stored = SettingsRepo::load(&self.inner.store)?;
        SettingsRepo::save(&self.inner.store, &settings.validated(&stored, data_dir)?)
    }

    pub fn profile(&self) -> Result<Option<LearnerProfile>> {
        ProfileRepo::current(&self.inner.store)
    }

    pub fn save_profile(&self, input: LearnerProfileInput) -> Result<LearnerProfile> {
        ProfileRepo::save(&self.inner.store, input)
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
        self.inner.secrets.set(kind.id(), key)
    }

    pub fn has_api_key(&self, kind: ProviderKind) -> Result<bool> {
        if kind == ProviderKind::Ollama {
            return Ok(false);
        }
        Ok(self.inner.secrets.get(kind.id())?.is_some())
    }

    pub fn delete_api_key(&self, kind: ProviderKind) -> Result<()> {
        if kind == ProviderKind::Ollama {
            return Ok(());
        }
        self.inner.secrets.delete(kind.id())
    }

    /// Modelos del proveedor descrito por `ai` (los valores del formulario,
    /// aún sin guardar). `api_key`, si trae algo, se usa sin guardarla; si
    /// no, se lee la key del llavero. No modifica nada.
    pub async fn list_models(
        &self,
        ai: AiSettings,
        api_key: Option<String>,
    ) -> Result<Vec<ModelInfo>> {
        let provider = self.provider(&ai, api_key.as_deref())?;
        Ok(provider.list_models().await?)
    }

    /// Lista los modelos del proveedor descrito por `ai` y comprueba si está
    /// el modelo efectivo. No gasta tokens ni guarda nada; `api_key` se trata
    /// igual que en [`App::list_models`].
    pub async fn test_connection(
        &self,
        ai: AiSettings,
        api_key: Option<String>,
    ) -> Result<ConnectionReport> {
        let provider = self.provider(&ai, api_key.as_deref())?;
        let models = provider.list_models().await?;
        let model = ai.effective_model();
        Ok(ConnectionReport {
            model_found: model.is_some_and(|m| models.iter().any(|info| info.id == m)),
            models_count: models.len(),
        })
    }

    fn provider(&self, ai: &AiSettings, api_key: Option<&str>) -> Result<Box<dyn AiProvider>> {
        build_provider(
            ai,
            api_key,
            self.inner.secrets.as_ref(),
            self.inner.http.clone(),
        )
    }
}
