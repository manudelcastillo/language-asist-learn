#![allow(clippy::field_reassign_with_default)]

use learn_core::settings::{AppSettings, ProviderKind, SettingsRepo, UiLanguage};
use learn_core::store::Store;

#[test]
fn load_returns_default_when_empty() {
    let store = Store::open_in_memory().unwrap();
    assert_eq!(SettingsRepo::load(&store).unwrap(), AppSettings::default());
}

#[test]
fn save_then_load_roundtrip() {
    let store = Store::open_in_memory().unwrap();
    let mut s = AppSettings::default();
    s.ui_language = UiLanguage::En;
    s.content_language = Some(UiLanguage::Es);
    s.ai.provider = ProviderKind::OpenAi;
    s.ai.model = Some("gpt-x".into());
    s.ai.openai_base_url = "http://example.test/v1".into();
    SettingsRepo::save(&store, &s).unwrap();
    assert_eq!(SettingsRepo::load(&store).unwrap(), s);
    // guardar de nuevo sobrescribe la fila
    s.ai.model = None;
    SettingsRepo::save(&store, &s).unwrap();
    assert_eq!(SettingsRepo::load(&store).unwrap(), s);
}

#[test]
fn from_locale() {
    for tag in ["es-ES", "es", "es_MX.UTF-8"] {
        assert_eq!(UiLanguage::from_locale(tag), UiLanguage::Es, "{tag}");
    }
    for tag in ["en-US", "fr-FR", ""] {
        assert_eq!(UiLanguage::from_locale(tag), UiLanguage::En, "{tag}");
    }
}

#[test]
fn effective_model_falls_back_to_provider_default() {
    let mut s = AppSettings::default();
    s.ai.provider = ProviderKind::Anthropic;
    s.ai.model = None;
    assert_eq!(s.ai.effective_model(), Some("claude-opus-5-5".to_string()));
    s.ai.provider = ProviderKind::Ollama;
    assert_eq!(s.ai.effective_model(), None);
    s.ai.model = Some("llama3".into());
    assert_eq!(s.ai.effective_model(), Some("llama3".to_string()));
}

#[test]
fn content_language_follows_ui_when_none() {
    let mut s = AppSettings::default();
    s.ui_language = UiLanguage::En;
    s.content_language = None;
    assert_eq!(s.effective_content_language(), UiLanguage::En);
    s.content_language = Some(UiLanguage::Es);
    assert_eq!(s.effective_content_language(), UiLanguage::Es);
}

#[test]
fn load_tolerates_unknown_and_missing_fields() {
    let store = Store::open_in_memory().unwrap();
    store
        .with_conn(|c| {
            c.execute(
                "INSERT INTO settings(key, value, updated_at) VALUES ('app', ?1, '2026-01-01T00:00:00Z')",
                [r#"{"uiLanguage":"es","futureField":1,"ai":{"provider":"ollama"}}"#],
            )
        })
        .unwrap();
    let s = SettingsRepo::load(&store).unwrap();
    assert_eq!(s.ui_language, UiLanguage::Es);
    assert_eq!(s.ai.provider, ProviderKind::Ollama);
    assert_eq!(s.ai.ollama_base_url, "http://localhost:11434");
}

fn store_with_settings_json(json: &str) -> Store {
    let store = Store::open_in_memory().unwrap();
    store
        .with_conn(|c| {
            c.execute(
                "INSERT INTO settings(key, value, updated_at) VALUES ('app', ?1, '2026-01-01T00:00:00Z')",
                [json],
            )
        })
        .unwrap();
    store
}

#[test]
fn load_returns_default_when_json_is_corrupt() {
    let store = store_with_settings_json("{esto no es json");
    assert_eq!(SettingsRepo::load(&store).unwrap(), AppSettings::default());
    // Guardar encima sigue funcionando.
    let mut s = AppSettings::default();
    s.ai.model = Some("m".into());
    SettingsRepo::save(&store, &s).unwrap();
    assert_eq!(SettingsRepo::load(&store).unwrap(), s);
}

#[test]
fn load_tolerates_unknown_enum_values() {
    let store = store_with_settings_json(
        r#"{"uiLanguage":"fr","contentLanguage":"de","ai":{"provider":"gemini","model":"g-1","openaiBaseUrl":"http://x.test/v1"}}"#,
    );
    let s = SettingsRepo::load(&store).unwrap();
    assert_eq!(s.ui_language, UiLanguage::default());
    assert_eq!(s.content_language, None);
    assert_eq!(s.ai.provider, ProviderKind::Anthropic);
    // El resto del documento se conserva.
    assert_eq!(s.ai.model.as_deref(), Some("g-1"));
    assert_eq!(s.ai.openai_base_url, "http://x.test/v1");
}

#[test]
fn known_enum_values_still_deserialize() {
    let store = store_with_settings_json(
        r#"{"uiLanguage":"en","contentLanguage":"es","ai":{"provider":"openai"}}"#,
    );
    let s = SettingsRepo::load(&store).unwrap();
    assert_eq!(s.ui_language, UiLanguage::En);
    assert_eq!(s.content_language, Some(UiLanguage::Es));
    assert_eq!(s.ai.provider, ProviderKind::OpenAi);
    let store = store_with_settings_json(r#"{"contentLanguage":null}"#);
    assert_eq!(SettingsRepo::load(&store).unwrap().content_language, None);
}

#[test]
fn effective_workspace_dir_default_and_tilde() {
    let home = directories::BaseDirs::new()
        .unwrap()
        .home_dir()
        .to_path_buf();
    let mut s = AppSettings::default();
    assert_eq!(
        s.effective_workspace_dir(),
        home.join("language-asist-learn")
    );
    s.workspace_dir = Some("  ".into());
    assert_eq!(
        s.effective_workspace_dir(),
        home.join("language-asist-learn")
    );
    s.workspace_dir = Some("~/estudio/rust".into());
    assert_eq!(s.effective_workspace_dir(), home.join("estudio/rust"));
    s.workspace_dir = Some("/opt/ejercicios".into());
    assert_eq!(
        s.effective_workspace_dir(),
        std::path::PathBuf::from("/opt/ejercicios")
    );
}

#[test]
fn settings_without_workspace_dir_still_load() {
    let store = Store::open_in_memory().unwrap();
    store
        .with_conn(|c| {
            c.execute(
                "INSERT INTO settings(key, value, updated_at) VALUES ('app', ?1, 'x')",
                [r#"{"uiLanguage":"en","ai":{"provider":"ollama"}}"#],
            )
        })
        .unwrap();
    let s = SettingsRepo::load(&store).unwrap();
    assert_eq!(s.ui_language, UiLanguage::En);
    assert_eq!(s.ai.provider, ProviderKind::Ollama);
    assert_eq!(s.workspace_dir, None);
}
