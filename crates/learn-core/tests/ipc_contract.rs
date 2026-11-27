//! Contrato del IPC con la UI: nombres exactos de las claves JSON que espera
//! `ui/src/api/types.ts`. Si este test falla, hay que cambiar también la UI.

use learn_core::ConnectionReport;
use learn_core::ai::{ModelInfo, Usage};
use learn_core::profile::{KnownLanguage, LearnerProfile, LearnerProfileInput, Level};
use learn_core::settings::{AiSettings, AppSettings, ProviderKind, UiLanguage};
use serde_json::json;
use uuid::Uuid;

#[test]
fn app_settings_keys_match_ui_types() {
    let settings = AppSettings {
        ui_language: UiLanguage::Es,
        content_language: Some(UiLanguage::En),
        ai: AiSettings {
            provider: ProviderKind::OpenAi,
            model: Some("gpt-x".into()),
            anthropic_base_url: "https://a.test".into(),
            openai_base_url: "https://o.test/v1".into(),
            ollama_base_url: "http://l.test:11434".into(),
        },
    };
    assert_eq!(
        serde_json::to_value(&settings).unwrap(),
        json!({
            "uiLanguage": "es",
            "contentLanguage": "en",
            "ai": {
                "provider": "openai",
                "model": "gpt-x",
                "anthropicBaseUrl": "https://a.test",
                "openaiBaseUrl": "https://o.test/v1",
                "ollamaBaseUrl": "http://l.test:11434"
            }
        })
    );
    let unset = AppSettings {
        content_language: None,
        ai: AiSettings {
            model: None,
            ..AiSettings::default()
        },
        ..AppSettings::default()
    };
    let value = serde_json::to_value(&unset).unwrap();
    assert_eq!(value["contentLanguage"], json!(null));
    assert_eq!(value["ai"]["model"], json!(null));
    for (kind, id) in [
        (ProviderKind::Anthropic, "anthropic"),
        (ProviderKind::OpenAi, "openai"),
        (ProviderKind::Ollama, "ollama"),
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(id));
    }
}

#[test]
fn learner_profile_keys_match_ui_types() {
    let id = Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap();
    let profile = LearnerProfile {
        id,
        data: LearnerProfileInput {
            known_languages: vec![KnownLanguage {
                name: "Rust".into(),
                level: Level::Expert,
            }],
            years_experience: Some(9),
            project_kinds: "pk".into(),
            learning_preferences: "lp".into(),
            notes: "n".into(),
        },
        updated_at: "2026-01-01T00:00:00Z".into(),
    };
    // La entrada va aplanada junto a `id` y `updatedAt`.
    assert_eq!(
        serde_json::to_value(&profile).unwrap(),
        json!({
            "id": "11111111-1111-4111-8111-111111111111",
            "knownLanguages": [{"name": "Rust", "level": "expert"}],
            "yearsExperience": 9,
            "projectKinds": "pk",
            "learningPreferences": "lp",
            "notes": "n",
            "updatedAt": "2026-01-01T00:00:00Z"
        })
    );
    for (level, id) in [
        (Level::Beginner, "beginner"),
        (Level::Intermediate, "intermediate"),
        (Level::Advanced, "advanced"),
        (Level::Expert, "expert"),
    ] {
        assert_eq!(serde_json::to_value(level).unwrap(), json!(id));
    }
}

#[test]
fn connection_report_and_model_info_keys_match_ui_types() {
    let report = ConnectionReport {
        model_found: false,
        models_count: 4,
    };
    assert_eq!(
        serde_json::to_value(report).unwrap(),
        json!({"modelFound": false, "modelsCount": 4})
    );
    let models = vec![
        ModelInfo {
            id: "m-1".into(),
            display_name: Some("Modelo 1".into()),
        },
        ModelInfo {
            id: "m-2".into(),
            display_name: None,
        },
    ];
    assert_eq!(
        serde_json::to_value(&models).unwrap(),
        json!([
            {"id": "m-1", "displayName": "Modelo 1"},
            {"id": "m-2", "displayName": null}
        ])
    );
}

#[test]
fn usage_keys_match_ui_types() {
    let usage = Usage {
        input_tokens: 1,
        cached_input_tokens: 2,
        output_tokens: 3,
    };
    assert_eq!(
        serde_json::to_value(usage).unwrap(),
        json!({"inputTokens": 1, "cachedInputTokens": 2, "outputTokens": 3})
    );
    // Los usos guardados antes de existir la caché siguen leyéndose.
    let old: Usage = serde_json::from_value(json!({"inputTokens": 4, "outputTokens": 5})).unwrap();
    assert_eq!(
        old,
        Usage {
            input_tokens: 4,
            cached_input_tokens: 0,
            output_tokens: 5,
        }
    );
}
