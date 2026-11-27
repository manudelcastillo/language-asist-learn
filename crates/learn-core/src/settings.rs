use serde::{Deserialize, Serialize};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::store::Store;
use crate::{Error, Result};

const SETTINGS_KEY: &str = "app";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Anthropic,
    #[serde(rename = "openai")]
    OpenAi,
    Ollama,
}

impl ProviderKind {
    pub fn id(&self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "anthropic",
            ProviderKind::OpenAi => "openai",
            ProviderKind::Ollama => "ollama",
        }
    }

    pub fn default_model(&self) -> Option<&'static str> {
        match self {
            ProviderKind::Anthropic => Some("claude-opus-5-5"),
            ProviderKind::OpenAi | ProviderKind::Ollama => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiLanguage {
    Es,
    En,
}

impl UiLanguage {
    pub fn from_locale(tag: &str) -> UiLanguage {
        if tag.starts_with("es") {
            UiLanguage::Es
        } else {
            UiLanguage::En
        }
    }
}

impl Default for UiLanguage {
    fn default() -> Self {
        UiLanguage::from_locale(&sys_locale::get_locale().unwrap_or_default())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AiSettings {
    pub provider: ProviderKind,
    pub model: Option<String>,
    pub anthropic_base_url: String,
    pub openai_base_url: String,
    pub ollama_base_url: String,
}

impl Default for AiSettings {
    fn default() -> Self {
        AiSettings {
            provider: ProviderKind::Anthropic,
            model: None,
            anthropic_base_url: "https://api.anthropic.com".into(),
            openai_base_url: "https://api.openai.com/v1".into(),
            ollama_base_url: "http://localhost:11434".into(),
        }
    }
}

impl AiSettings {
    pub fn effective_model(&self) -> Option<String> {
        self.model
            .clone()
            .or_else(|| self.provider.default_model().map(str::to_owned))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    pub ui_language: UiLanguage,
    pub content_language: Option<UiLanguage>,
    pub ai: AiSettings,
}

impl AppSettings {
    pub fn effective_content_language(&self) -> UiLanguage {
        self.content_language.unwrap_or(self.ui_language)
    }
}

pub struct SettingsRepo;

impl SettingsRepo {
    pub fn load(store: &Store) -> Result<AppSettings> {
        let raw: Option<String> = store.with_conn(|conn| {
            match conn.query_row(
                "SELECT value FROM settings WHERE key = ?1",
                [SETTINGS_KEY],
                |row| row.get(0),
            ) {
                Ok(v) => Ok(Some(v)),
                Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
                Err(e) => Err(e),
            }
        })?;
        match raw {
            None => Ok(AppSettings::default()),
            Some(json) => serde_json::from_str(&json)
                .map_err(|e| Error::InvalidInput(format!("ajustes corruptos: {e}"))),
        }
    }

    pub fn save(store: &Store, s: &AppSettings) -> Result<()> {
        let json = serde_json::to_string(s)
            .map_err(|e| Error::InvalidInput(format!("ajustes no serializables: {e}")))?;
        let now = OffsetDateTime::now_utc()
            .format(&Rfc3339)
            .map_err(|e| Error::InvalidInput(e.to_string()))?;
        store.with_conn(|conn| {
            conn.execute(
                "INSERT INTO settings(key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                (SETTINGS_KEY, &json, &now),
            )?;
            Ok(())
        })
    }
}
