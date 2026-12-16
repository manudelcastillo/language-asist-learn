use std::path::{Path, PathBuf};
use std::sync::Arc;

use learn_core::ai::factory::build_provider;
use learn_core::ai::{AiError, http_clients};
use learn_core::profile::{KnownLanguage, LearnerProfileInput, Level};
use learn_core::secrets::{FailingSecretStore, MemorySecretStore, SecretStore};
use learn_core::settings::{AiSettings, AppSettings, ProviderKind};
use learn_core::store::Store;
use learn_core::{App, ConnectionReport, Error};
use serde_json::json;
use tempfile::TempDir;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const DB_FILE: &str = "app.db";

fn open_store(dir: &TempDir) -> Store {
    Store::open(&dir.path().join(DB_FILE)).unwrap()
}

/// `App` con un `Store` en fichero temporal y un llavero en memoria accesible
/// desde el test.
fn app_with_memory_secrets() -> (TempDir, Arc<MemorySecretStore>, App) {
    let dir = tempfile::tempdir().unwrap();
    let secrets = Arc::new(MemorySecretStore::default());
    let app = App::with_runtime(
        open_store(&dir),
        secrets.clone(),
        Arc::new(learn_core::ops::NullSink),
        Arc::new(learn_core::runner::FakeRuntime::new()),
        learn_core::paths::AppPaths::at(dir.path().to_path_buf()),
    );
    (dir, secrets, app)
}

fn profile_input() -> LearnerProfileInput {
    LearnerProfileInput {
        known_languages: vec![KnownLanguage {
            name: "Rust".into(),
            level: Level::Advanced,
        }],
        years_experience: Some(5),
        notes: "MARCADOR-PERFIL".into(),
        ..Default::default()
    }
}

fn settings_with_anthropic_base(base: String) -> AppSettings {
    AppSettings {
        ai: AiSettings {
            anthropic_base_url: base,
            ..AiSettings::default()
        },
        ..AppSettings::default()
    }
}

async fn mount_anthropic_models(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(header("x-api-key", "sk-ant-test"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [
                {"type": "model", "id": "claude-opus-5-5", "display_name": "Claude Opus 5.5"},
                {"type": "model", "id": "claude-otro"}
            ],
            "has_more": false
        })))
        .mount(server)
        .await;
}

#[test]
fn app_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<App>();
}

#[test]
fn async_methods_return_send_futures() {
    fn assert_send<T: Send>(_: T) {}
    let (_dir, _secrets, app) = app_with_memory_secrets();
    assert_send(app.list_models(AiSettings::default(), None));
    assert_send(app.test_connection(AiSettings::default(), None));
}

#[test]
fn build_provider_without_key_is_missing_api_key() {
    let secrets = MemorySecretStore::default();
    for kind in [ProviderKind::Anthropic, ProviderKind::OpenAi] {
        let settings = AiSettings {
            provider: kind,
            ..AiSettings::default()
        };
        match build_provider(&settings, None, &secrets, http_clients()) {
            Err(Error::MissingApiKey { provider }) => assert_eq!(provider, kind),
            Err(other) => panic!("inesperado para {kind:?}: {other:?}"),
            Ok(_) => panic!("{kind:?} sin key no debería construirse"),
        }
    }
}

#[test]
fn build_provider_with_key_uses_requested_kind() {
    let secrets = MemorySecretStore::default();
    secrets.set("openai", "sk-1").unwrap();
    let settings = AiSettings {
        provider: ProviderKind::OpenAi,
        ..AiSettings::default()
    };
    let provider = build_provider(&settings, None, &secrets, http_clients()).unwrap();
    assert_eq!(provider.kind(), ProviderKind::OpenAi);
}

#[test]
fn ollama_needs_no_key() {
    let settings = AiSettings {
        provider: ProviderKind::Ollama,
        ..AiSettings::default()
    };
    // Ni siquiera consulta el llavero: funciona aunque no esté disponible.
    let provider = build_provider(&settings, None, &FailingSecretStore, http_clients()).unwrap();
    assert_eq!(provider.kind(), ProviderKind::Ollama);
}

#[test]
fn set_api_key_trims_and_rejects_empty() {
    let (_dir, secrets, app) = app_with_memory_secrets();

    app.set_api_key(ProviderKind::Anthropic, "  sk-ant-1 \n".into())
        .unwrap();
    assert_eq!(
        secrets.get("anthropic").unwrap().as_deref(),
        Some("sk-ant-1")
    );

    for blank in ["", "   \t\n"] {
        assert!(matches!(
            app.set_api_key(ProviderKind::OpenAi, blank.into()),
            Err(Error::InvalidInput(_))
        ));
    }
    assert_eq!(secrets.get("openai").unwrap(), None);

    assert!(matches!(
        app.set_api_key(ProviderKind::Ollama, "algo".into()),
        Err(Error::InvalidInput(_))
    ));
    assert_eq!(secrets.get("ollama").unwrap(), None);
}

#[test]
fn has_and_delete_api_key() {
    let (_dir, _secrets, app) = app_with_memory_secrets();
    assert!(!app.has_api_key(ProviderKind::Anthropic).unwrap());
    app.set_api_key(ProviderKind::Anthropic, "sk-ant-1".into())
        .unwrap();
    assert!(app.has_api_key(ProviderKind::Anthropic).unwrap());
    assert!(!app.has_api_key(ProviderKind::OpenAi).unwrap());
    app.delete_api_key(ProviderKind::Anthropic).unwrap();
    assert!(!app.has_api_key(ProviderKind::Anthropic).unwrap());
    // Borrar lo que no existe también es Ok.
    app.delete_api_key(ProviderKind::Anthropic).unwrap();
}

#[test]
fn ollama_has_no_api_key_even_without_secret_store() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::with_runtime(
        open_store(&dir),
        Arc::new(FailingSecretStore),
        Arc::new(learn_core::ops::NullSink),
        Arc::new(learn_core::runner::FakeRuntime::new()),
        learn_core::paths::AppPaths::at(dir.path().to_path_buf()),
    );
    assert!(!app.has_api_key(ProviderKind::Ollama).unwrap());
    app.delete_api_key(ProviderKind::Ollama).unwrap();
}

#[test]
fn settings_and_profile_roundtrip() {
    let (_dir, _secrets, app) = app_with_memory_secrets();
    assert_eq!(app.settings().unwrap(), AppSettings::default());
    assert_eq!(app.profile().unwrap(), None);

    let settings = settings_with_anthropic_base("http://localhost:1".into());
    app.save_settings(settings.clone()).unwrap();
    assert_eq!(app.settings().unwrap(), settings);

    let saved = app.save_profile(profile_input()).unwrap();
    assert_eq!(app.profile().unwrap(), Some(saved));
}

#[tokio::test]
async fn test_connection_reports_model_found() {
    let server = MockServer::start().await;
    mount_anthropic_models(&server).await;
    let (_dir, _secrets, app) = app_with_memory_secrets();
    app.set_api_key(ProviderKind::Anthropic, "sk-ant-test".into())
        .unwrap();

    let report = app
        .test_connection(settings_with_anthropic_base(server.uri()).ai, None)
        .await
        .unwrap();

    assert_eq!(
        report,
        ConnectionReport {
            model_found: true,
            models_count: 2
        }
    );
}

#[tokio::test]
async fn test_connection_reports_model_not_found() {
    let server = MockServer::start().await;
    mount_anthropic_models(&server).await;
    let (_dir, _secrets, app) = app_with_memory_secrets();
    let mut settings = settings_with_anthropic_base(server.uri());
    settings.ai.model = Some("claude-inexistente".into());
    app.set_api_key(ProviderKind::Anthropic, "sk-ant-test".into())
        .unwrap();

    let report = app.test_connection(settings.ai, None).await.unwrap();

    assert!(!report.model_found);
    assert_eq!(report.models_count, 2);
}

#[tokio::test]
async fn test_connection_without_key_is_missing_api_key() {
    let (_dir, _secrets, app) = app_with_memory_secrets();
    assert!(matches!(
        app.test_connection(AiSettings::default(), None).await,
        Err(Error::MissingApiKey {
            provider: ProviderKind::Anthropic
        })
    ));
}

#[tokio::test]
async fn test_connection_auth_error_propagates() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "type": "error",
            "error": {"type": "authentication_error", "message": "invalid x-api-key"}
        })))
        .mount(&server)
        .await;
    let (_dir, _secrets, app) = app_with_memory_secrets();
    app.set_api_key(ProviderKind::Anthropic, "sk-ant-malo".into())
        .unwrap();

    assert!(matches!(
        app.test_connection(settings_with_anthropic_base(server.uri()).ai, None)
            .await,
        Err(Error::Ai(AiError::Auth))
    ));
}

#[tokio::test]
async fn list_models_uses_given_settings_not_saved_ones() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "models": [{"name": "mistral:7b"}]
        })))
        .expect(1)
        .mount(&server)
        .await;
    let (_dir, _secrets, app) = app_with_memory_secrets();
    // Lo guardado es Anthropic con las URLs por defecto; se piden los modelos
    // de Ollama con una URL que solo está en el formulario.
    let ai = AiSettings {
        provider: ProviderKind::Ollama,
        ollama_base_url: server.uri(),
        ..AiSettings::default()
    };

    let models = app.list_models(ai, None).await.unwrap();

    assert_eq!(models.len(), 1);
    assert_eq!(models[0].id, "mistral:7b");
    assert_eq!(app.settings().unwrap(), AppSettings::default());
}

#[tokio::test]
async fn transient_key_is_used_and_never_stored() {
    let server = MockServer::start().await;
    mount_anthropic_models(&server).await;
    let (_dir, secrets, app) = app_with_memory_secrets();
    let saved = settings_with_anthropic_base("http://guardado.invalid".into());
    app.save_settings(saved.clone()).unwrap();
    let form = settings_with_anthropic_base(server.uri()).ai;

    let models = app
        .list_models(form.clone(), Some("  sk-ant-test \n".into()))
        .await
        .unwrap();
    let report = app
        .test_connection(form, Some("sk-ant-test".into()))
        .await
        .unwrap();

    assert_eq!(models.len(), 2);
    assert_eq!(
        report,
        ConnectionReport {
            model_found: true,
            models_count: 2
        }
    );
    assert_eq!(secrets.get("anthropic").unwrap(), None);
    assert_eq!(app.settings().unwrap(), saved);
}

#[tokio::test]
async fn transient_key_does_not_touch_the_secret_store() {
    let server = MockServer::start().await;
    mount_anthropic_models(&server).await;
    let dir = tempfile::tempdir().unwrap();
    // Con el llavero caído, una key escrita en el formulario basta.
    let app = App::with_runtime(
        open_store(&dir),
        Arc::new(FailingSecretStore),
        Arc::new(learn_core::ops::NullSink),
        Arc::new(learn_core::runner::FakeRuntime::new()),
        learn_core::paths::AppPaths::at(dir.path().to_path_buf()),
    );
    let form = settings_with_anthropic_base(server.uri()).ai;

    let report = app
        .test_connection(form, Some("sk-ant-test".into()))
        .await
        .unwrap();

    assert_eq!(report.models_count, 2);
}

#[tokio::test]
async fn blank_transient_key_falls_back_to_keyring() {
    let server = MockServer::start().await;
    mount_anthropic_models(&server).await;
    let (_dir, _secrets, app) = app_with_memory_secrets();
    app.set_api_key(ProviderKind::Anthropic, "sk-ant-test".into())
        .unwrap();
    let form = settings_with_anthropic_base(server.uri()).ai;

    let report = app
        .test_connection(form.clone(), Some("   ".into()))
        .await
        .unwrap();
    assert_eq!(report.models_count, 2);

    app.delete_api_key(ProviderKind::Anthropic).unwrap();
    assert!(matches!(
        app.list_models(form, Some(String::new())).await,
        Err(Error::MissingApiKey {
            provider: ProviderKind::Anthropic
        })
    ));
}

#[tokio::test]
async fn keyring_failure_surfaces_from_test_connection_without_transient_key() {
    let dir = tempfile::tempdir().unwrap();
    let app = App::with_runtime(
        open_store(&dir),
        Arc::new(FailingSecretStore),
        Arc::new(learn_core::ops::NullSink),
        Arc::new(learn_core::runner::FakeRuntime::new()),
        learn_core::paths::AppPaths::at(dir.path().to_path_buf()),
    );

    assert!(matches!(
        app.test_connection(AiSettings::default(), None).await,
        Err(Error::SecretStoreUnavailable(_))
    ));
}

#[test]
fn connection_report_serializes_camel_case() {
    let report = ConnectionReport {
        model_found: true,
        models_count: 3,
    };
    assert_eq!(
        serde_json::to_value(report).unwrap(),
        json!({"modelFound": true, "modelsCount": 3})
    );
}

/// Bytes del fichero de la base de datos y de sus ficheros `-wal` y `-shm`
/// si existen.
fn db_bytes(db: &Path) -> Vec<u8> {
    let mut bytes = std::fs::read(db).unwrap();
    for suffix in ["-wal", "-shm"] {
        let mut sibling = db.as_os_str().to_owned();
        sibling.push(suffix);
        let sibling = PathBuf::from(sibling);
        if sibling.exists() {
            bytes.extend(std::fs::read(sibling).unwrap());
        }
    }
    bytes
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// Review Focus 2: la API key nunca llega a SQLite.
#[test]
fn api_key_never_written_to_db() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join(DB_FILE);
    let app = App::with_runtime(
        open_store(&dir),
        Arc::new(MemorySecretStore::default()),
        Arc::new(learn_core::ops::NullSink),
        Arc::new(learn_core::runner::FakeRuntime::new()),
        learn_core::paths::AppPaths::at(dir.path().to_path_buf()),
    );

    app.set_api_key(ProviderKind::Anthropic, "sk-ant-SECRET123".into())
        .unwrap();
    app.save_settings(settings_with_anthropic_base("http://localhost:1".into()))
        .unwrap();
    app.save_profile(profile_input()).unwrap();

    // Con la base de datos abierta (lo escrito puede estar aún solo en el WAL)…
    let open_bytes = db_bytes(&db);
    // …el test lee de verdad lo guardado: el perfil sí está en disco.
    assert!(contains(&open_bytes, b"MARCADOR-PERFIL"));
    assert!(!contains(&open_bytes, b"SECRET123"));

    // …y después de cerrarla (checkpoint del WAL al fichero principal).
    drop(app);
    let closed_bytes = db_bytes(&db);
    assert!(contains(&closed_bytes, b"MARCADOR-PERFIL"));
    assert!(!contains(&closed_bytes, b"SECRET123"));
}

/// Review Focus 1: sin llavero, las operaciones de keys fallan con un error
/// claro y no hay alternativa en texto plano; el resto de la app sigue.
#[test]
fn secret_store_unavailable_surfaces_error() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join(DB_FILE);
    let app = App::with_runtime(
        open_store(&dir),
        Arc::new(FailingSecretStore),
        Arc::new(learn_core::ops::NullSink),
        Arc::new(learn_core::runner::FakeRuntime::new()),
        learn_core::paths::AppPaths::at(dir.path().to_path_buf()),
    );

    assert!(matches!(
        app.set_api_key(ProviderKind::Anthropic, "sk-ant-SECRET123".into()),
        Err(Error::SecretStoreUnavailable(_))
    ));
    assert!(matches!(
        app.has_api_key(ProviderKind::Anthropic),
        Err(Error::SecretStoreUnavailable(_))
    ));
    assert!(matches!(
        app.delete_api_key(ProviderKind::OpenAi),
        Err(Error::SecretStoreUnavailable(_))
    ));

    let saved = app.save_profile(profile_input()).unwrap();
    assert_eq!(app.profile().unwrap(), Some(saved));
    app.save_settings(AppSettings::default()).unwrap();

    // La key rechazada no se ha guardado en otro sitio.
    drop(app);
    assert!(!contains(&db_bytes(&db), b"SECRET123"));
}

#[test]
fn build_provider_rejects_base_url_without_http_scheme() {
    let secrets = MemorySecretStore::default();
    secrets.set("anthropic", "sk").unwrap();
    secrets.set("openai", "sk").unwrap();
    let bad = [
        "localhost:11434",
        "ftp://x.test",
        "api.openai.com/v1",
        "",
        "file:///etc",
    ];
    for kind in [
        ProviderKind::Anthropic,
        ProviderKind::OpenAi,
        ProviderKind::Ollama,
    ] {
        for url in bad {
            let settings = AiSettings {
                provider: kind,
                anthropic_base_url: url.into(),
                openai_base_url: url.into(),
                ollama_base_url: url.into(),
                ..AiSettings::default()
            };
            match build_provider(&settings, None, &secrets, http_clients()) {
                Err(Error::InvalidInput(msg)) => assert!(msg.contains("http"), "{msg}"),
                Err(other) => panic!("inesperado para {kind:?} {url:?}: {other:?}"),
                Ok(_) => panic!("{kind:?} con {url:?} no debería construirse"),
            }
        }
    }
}

#[test]
fn build_provider_accepts_http_and_https_base_urls() {
    let secrets = MemorySecretStore::default();
    secrets.set("openai", "sk").unwrap();
    for url in [
        "http://localhost:8080/v1",
        "https://llm.example/v1",
        "HTTPS://LLM.EXAMPLE",
    ] {
        let settings = AiSettings {
            provider: ProviderKind::OpenAi,
            openai_base_url: url.into(),
            ..AiSettings::default()
        };
        assert!(
            build_provider(&settings, None, &secrets, http_clients()).is_ok(),
            "{url}"
        );
    }
}
