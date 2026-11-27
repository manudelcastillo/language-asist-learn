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
