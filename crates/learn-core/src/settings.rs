use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::lenient;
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
    /// Un proveedor desconocido (de una versión más nueva) cae al por defecto.
    #[serde(deserialize_with = "provider_or_default")]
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

fn provider_or_default<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<ProviderKind, D::Error> {
    lenient::or_else(d, || AiSettings::default().provider)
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
    /// Un idioma desconocido cae al del sistema.
    #[serde(deserialize_with = "ui_language_or_default")]
    pub ui_language: UiLanguage,
    /// Un idioma desconocido cae a `None` (sigue a la interfaz).
    #[serde(deserialize_with = "content_language_or_none")]
    pub content_language: Option<UiLanguage>,
    pub ai: AiSettings,
    /// Carpeta donde se crean los archivos de los ejercicios; `None` o vacía
    /// usa la de por defecto.
    pub workspace_dir: Option<String>,
}

fn ui_language_or_default<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<UiLanguage, D::Error> {
    lenient::or_else(d, UiLanguage::default)
}

fn content_language_or_none<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<UiLanguage>, D::Error> {
    lenient::or_else(d, || None)
}

impl AppSettings {
    /// La carpeta de trabajo: `~/language-asist-learn` si no hay valor, con
    /// `~/` expandido a la carpeta personal. No toca el disco.
    pub fn effective_workspace_dir(&self) -> PathBuf {
        let home = || {
            directories::BaseDirs::new()
                .map(|dirs| dirs.home_dir().to_path_buf())
                .unwrap_or_default()
        };
        match self.workspace_dir.as_deref().map(str::trim) {
            None | Some("") => home().join("language-asist-learn"),
            Some(value) => match value.strip_prefix("~/") {
                Some(rest) => home().join(rest),
                None => PathBuf::from(value),
            },
        }
    }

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
        let Some(json) = raw else {
            return Ok(AppSettings::default());
        };
        // Unos ajustes ilegibles no deben impedir arrancar: se usan los de
        // por defecto y el siguiente guardado los sobrescribe.
        Ok(serde_json::from_str(&json).unwrap_or_else(|e| {
            eprintln!("language-asist-learn: ajustes ilegibles, se usan los de por defecto: {e}");
            AppSettings::default()
        }))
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
