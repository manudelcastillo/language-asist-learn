use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::lenient;
use crate::repos::{TooBroad, too_broad};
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
        match self.workspace_dir.as_deref().map(str::trim) {
            None | Some("") => home_dir().join("language-asist-learn"),
            Some(value) => expand_home(value),
        }
    }

    /// Los ajustes listos para guardar: una carpeta de trabajo en blanco
    /// pasa a `None`; si no, se valida y se crea (ver
    /// [`validate_workspace_dir`]).
    ///
    /// Si la carpeta no cambia respecto a `stored` (los ajustes guardados)
    /// no se vuelve a validar ni a crear: guardar otro ajuste no debe
    /// recrear una carpeta que el usuario borró.
    pub(crate) fn validated(
        mut self,
        stored: &AppSettings,
        data_dir: Option<&Path>,
    ) -> Result<AppSettings> {
        let trimmed = |s: &AppSettings| {
            s.workspace_dir
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_owned)
        };
        let value = trimmed(&self);
        if let Some(value) = &value
            && value.as_str() != trimmed(stored).as_deref().unwrap_or_default()
        {
            validate_workspace_dir(value, data_dir)?;
        }
        self.workspace_dir = value;
        Ok(self)
    }

    pub fn effective_content_language(&self) -> UiLanguage {
        self.content_language.unwrap_or(self.ui_language)
    }
}

fn home_dir() -> PathBuf {
    directories::BaseDirs::new()
        .map(|dirs| dirs.home_dir().to_path_buf())
        .unwrap_or_default()
}

/// `~` y `~/…` en la carpeta personal; lo demás, tal cual.
fn expand_home(value: &str) -> PathBuf {
    if value == "~" {
        return home_dir();
    }
    match value.strip_prefix("~/") {
        Some(rest) => home_dir().join(rest),
        None => PathBuf::from(value),
    }
}

/// `path` con su parte existente más larga resuelta (enlaces incluidos) y
/// el resto añadido tal cual.
fn resolve_existing_prefix(path: &Path) -> Result<PathBuf> {
    let mut missing = Vec::new();
    let mut current = path;
    loop {
        match current.canonicalize() {
            Ok(real) => {
                return Ok(missing.iter().rev().fold(real, |acc, part| acc.join(part)));
            }
            Err(_) => match (current.parent(), current.file_name()) {
                (Some(parent), Some(name)) => {
                    missing.push(name.to_owned());
                    current = parent;
                }
                _ => {
                    return Err(Error::InvalidInput(format!(
                        "carpeta de trabajo no válida: {}",
                        path.display()
                    )));
                }
            },
        }
    }
}

/// Comprueba la carpeta de trabajo que escribe el usuario y la crea si no
/// existe: tras expandir `~` debe ser absoluta y sin `..`, no ser la raíz
/// ni la carpeta personal en sí, y no estar dentro de la carpeta de datos
/// de la app (`data_dir`), donde viven las soluciones y los tests ocultos.
pub(crate) fn validate_workspace_dir(value: &str, data_dir: Option<&Path>) -> Result<()> {
    let path = expand_home(value);
    let invalid = |reason: &str| {
        Error::InvalidInput(format!("carpeta de trabajo no válida ({value}): {reason}"))
    };
    if !path.is_absolute() {
        return Err(invalid("escribe una ruta absoluta o que empiece por «~/»"));
    }
    if path.components().any(|c| c == Component::ParentDir) {
        return Err(invalid("no puede contener «..»"));
    }
    let resolved = resolve_existing_prefix(&path)?;
    match too_broad(&resolved) {
        Some(TooBroad::Root) => {
            return Err(invalid(
                "es la raíz del sistema de archivos; elige una subcarpeta",
            ));
        }
        Some(TooBroad::Home) => {
            return Err(invalid(
                "es la carpeta personal entera; elige una subcarpeta",
            ));
        }
        None => {}
    }
    if let Some(data_dir) = data_dir {
        let data_dir = data_dir
            .canonicalize()
            .unwrap_or_else(|_| data_dir.to_path_buf());
        if resolved.starts_with(&data_dir) {
            return Err(invalid("está dentro de la carpeta de datos de la app"));
        }
    }
    std::fs::create_dir_all(&path).map_err(|e| invalid(&format!("no se puede crear: {e}")))?;
    if !path.is_dir() {
        return Err(invalid("no es una carpeta"));
    }
    Ok(())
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
