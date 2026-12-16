//! Detección de tecnologías de un repo como operación en segundo plano.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use learn_core::ops::{AppEvent, EventSink, Operation, OperationStatus};
use learn_core::profile::{KnownLanguage, LearnerProfileInput, Level};
use learn_core::repos::{Repo, RepoRepo};
use learn_core::secrets::{MemorySecretStore, SecretStore};
use learn_core::settings::{AiSettings, AppSettings, ProviderKind, UiLanguage};
use learn_core::store::Store;
use learn_core::technologies::{
    Confidence, DetectedTechnology, TechKind, TechOrigin, TechRepo, TechStatus, Technology,
};
use learn_core::{App, Error};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const DB_FILE: &str = "app.db";
const MODEL: &str = "claude-opus-5-5";

/// Sumidero que reenvía cada evento al test.
struct ChannelSink(UnboundedSender<AppEvent>);

impl EventSink for ChannelSink {
    fn emit(&self, event: AppEvent) {
        let _ = self.0.send(event);
    }
}

struct Harness {
    dir: TempDir,
    _repo_dir: TempDir,
    server: MockServer,
    app: App,
    events: UnboundedReceiver<AppEvent>,
    repo: Repo,
}

impl Harness {
    /// Una segunda conexión a la misma base de datos que usa la app.
    fn store(&self) -> Store {
        Store::open(&self.dir.path().join(DB_FILE)).unwrap()
    }

    fn technologies(&self) -> Vec<Technology> {
        self.app.technologies(self.repo.id).unwrap()
    }

    /// Espera a que la operación `id` termine y devuelve su estado final y
    /// todos los eventos de operación recibidos para ella.
    async fn finished(&mut self, id: Uuid) -> (Operation, Vec<Operation>) {
        let mut seen = Vec::new();
        let wait = async {
            loop {
                match self.events.recv().await.expect("canal de eventos cerrado") {
                    AppEvent::Operation(op) if op.id == id => {
                        let done = op.status != OperationStatus::Running;
                        seen.push(op.clone());
                        if done {
                            return op;
                        }
                    }
                    _ => {}
                }
            }
        };
        let op = tokio::time::timeout(Duration::from_secs(10), wait)
            .await
            .expect("la operación no terminó a tiempo");
        (op, seen)
    }
}

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn settings(server: &MockServer) -> AppSettings {
    AppSettings {
        ui_language: UiLanguage::En,
        content_language: Some(UiLanguage::Es),
        ai: AiSettings {
            anthropic_base_url: server.uri(),
            ..AiSettings::default()
        },
        workspace_dir: None,
    }
}

/// App con un repo con permiso, la key de Anthropic guardada y un perfil.
async fn harness() -> Harness {
    harness_with_key(true).await
}

async fn harness_with_key(with_key: bool) -> Harness {
    let server = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let secrets = Arc::new(MemorySecretStore::default());
    if with_key {
        secrets.set("anthropic", "sk-ant-test").unwrap();
    }
    let (tx, events) = unbounded_channel();
    let store = Store::open(&dir.path().join(DB_FILE)).unwrap();
    let app = App::with_runtime(
        store,
        secrets,
        Arc::new(ChannelSink(tx)),
        Arc::new(learn_core::runner::FakeRuntime::new()),
        learn_core::paths::AppPaths::at(dir.path().to_path_buf()),
    );
    app.save_settings(settings(&server)).unwrap();
    app.save_profile(LearnerProfileInput {
        known_languages: vec![KnownLanguage {
            name: "Python".into(),
            level: Level::Advanced,
        }],
        notes: "MARCADOR-PERFIL".into(),
        ..Default::default()
    })
    .unwrap();

    let repo_dir = tempfile::Builder::new()
        .prefix("demo-repo")
        .tempdir()
        .unwrap();
    write(
        repo_dir.path(),
        "Cargo.toml",
        "[package]\nname = \"demo\"\n\n[dependencies]\ntauri = \"2\"\n",
    );
    write(repo_dir.path(), "src/main.rs", "fn main() {}\n");
    let repo = app
        .add_repo(repo_dir.path().to_string_lossy().into_owned())
        .unwrap();
    let repo = app.grant_repo_permission(repo.id).unwrap();
    Harness {
        dir,
        _repo_dir: repo_dir,
        server,
        app,
        events,
        repo,
    }
}

fn anthropic_turn(content: Value, stop_reason: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "content": content,
        "stop_reason": stop_reason,
        "usage": {"input_tokens": 100, "cache_read_input_tokens": 20, "output_tokens": 10}
    }))
}

fn tool_turn(id: &str, name: &str, input: Value) -> ResponseTemplate {
    anthropic_turn(
        json!([{"type": "tool_use", "id": id, "name": name, "input": input}]),
        "tool_use",
    )
}

fn finish_turn(technologies: Value) -> ResponseTemplate {
    tool_turn("toolu_f", "finish", json!({ "technologies": technologies }))
}

/// Monta las respuestas del modelo, una por petición y en orden.
async fn script(server: &MockServer, turns: Vec<ResponseTemplate>) {
    for turn in turns {
        Mock::given(method("POST"))
            .and(path("/v1/messages"))
            .respond_with(turn)
            .up_to_n_times(1)
            .mount(server)
            .await;
    }
}

/// Deja guardada una propuesta de la IA, que una detección que acabe bien
/// sin volver a detectarla borraría.
fn seed_proposal(h: &Harness) -> Vec<Technology> {
    TechRepo::merge_detected(
        &h.store(),
        h.repo.id,
        vec![DetectedTechnology {
            name: "Vue".into(),
            kind: TechKind::Framework,
            reason: "package.json".into(),
            evidence: vec!["package.json".into()],
            confidence: Confidence::High,
            question: None,
        }],
    )
    .unwrap()
}

/// Espera a que el modelo haya recibido la primera petición: a partir de
/// ahí, cancelar ya no lo frena la exploración sino el paso de guardar.
async fn wait_for_request(server: &MockServer) {
    let wait = async {
        while server.received_requests().await.unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), wait)
        .await
        .expect("el modelo no recibió ninguna petición");
}

fn count(store: &Store, sql: &str) -> i64 {
    store
        .with_conn(|c| c.query_row(sql, [], |r| r.get(0)))
        .unwrap()
}

fn assert_no_operations(app: &App) {
    assert!(app.operations().is_empty(), "{:?}", app.operations());
}

#[tokio::test(flavor = "multi_thread")]
async fn detection_end_to_end() {
    let mut h = harness().await;
    script(
        &h.server,
        vec![
            tool_turn("toolu_1", "list_dir", json!({"path": "."})),
            tool_turn("toolu_2", "read_file", json!({"path": "Cargo.toml"})),
            finish_turn(json!([
                {
                    "name": "Tauri", "kind": "framework", "reason": "Dependencia en Cargo.toml",
                    "evidence": ["Cargo.toml"], "confidence": "high", "question": null
                },
                {
                    "name": "WebGL", "kind": "concept", "reason": "Shaders",
                    "evidence": [], "confidence": "doubt",
                    "question": "¿Quieres aprender WebGL?"
                },
                {
                    "name": "  ", "kind": "tool", "reason": "sin nombre",
                    "evidence": [], "confidence": "high", "question": null
                }
            ])),
        ],
    )
    .await;

    let id = h.app.start_detection(h.repo.id).unwrap();
    let (op, events) = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    assert_eq!(op.repo_id, Some(h.repo.id));
    assert_eq!(op.usage.input_tokens, 300);
    assert_eq!(op.usage.cached_input_tokens, 60);
    assert_eq!(op.usage.output_tokens, 30);
    assert!(
        events.iter().any(|e| e.progress.is_some()),
        "no hubo eventos de progreso"
    );
    assert_eq!(events.last().unwrap().status, OperationStatus::Done);

    let techs = h.technologies();
    assert_eq!(techs.len(), 2, "{techs:?}");
    let tauri = &techs[0];
    assert_eq!(tauri.name, "Tauri");
    assert_eq!(tauri.kind, TechKind::Framework);
    assert_eq!(tauri.evidence, ["Cargo.toml"]);
    assert_eq!(tauri.origin, TechOrigin::Ai);
    assert_eq!(tauri.status, TechStatus::Proposed);
    let webgl = &techs[1];
    assert_eq!(webgl.confidence, Confidence::Doubt);
    assert_eq!(webgl.question.as_deref(), Some("¿Quieres aprender WebGL?"));

    let reads = h.app.repo_reads(h.repo.id).unwrap();
    assert_eq!(reads.len(), 1, "{reads:?}");
    assert_eq!(reads[0].path, "Cargo.toml");
    assert_eq!(reads[0].operation, "detect");

    let store = h.store();
    assert_eq!(count(&store, "SELECT COUNT(*) FROM ai_usage"), 1);
    let owner: (String, Option<String>, Option<String>, String) = store
        .with_conn(|c| {
            c.query_row(
                "SELECT operation, repo_id, learning_id, model FROM ai_usage",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
        })
        .unwrap();
    assert_eq!(
        owner,
        (
            "detect".into(),
            Some(h.repo.id.to_string()),
            None,
            MODEL.into()
        )
    );
    let tokens: (i64, i64, i64) = store
        .with_conn(|c| {
            c.query_row(
                "SELECT input_tokens, cached_input_tokens, output_tokens FROM ai_usage",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
        })
        .unwrap();
    assert_eq!(tokens, (300, 60, 30));

    // Los prompts llevan el perfil, el idioma de contenido y el repo.
    let requests = h.server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);
    let body: Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(body["model"], MODEL);
    let system = body["system"].to_string();
    assert!(system.contains("MARCADOR-PERFIL"), "{system}");
    assert!(system.contains("Spanish"), "{system}");
    assert!(!system.contains("{{"), "{system}");
    let task = body["messages"][0].to_string();
    assert!(task.contains(&h.repo.name), "{task}");
    assert!(task.contains("finish"), "{task}");
    assert!(!task.contains("{{"), "{task}");
    let finish = body["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "finish")
        .expect("falta la herramienta finish");
    assert_eq!(finish["input_schema"]["additionalProperties"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn redetection_keeps_user_decisions() {
    let mut h = harness().await;
    let seeded = seed_proposal(&h);
    h.app
        .set_technology_status(seeded[0].id, TechStatus::Discarded)
        .unwrap();
    let docker = h.app.add_keyword(h.repo.id, "docker".into()).unwrap();
    script(&h.server, vec![finish_turn(json!([]))]).await;

    let id = h.app.start_detection(h.repo.id).unwrap();
    assert_eq!(h.finished(id).await.0.status, OperationStatus::Done);

    let techs = h.technologies();
    assert_eq!(techs.len(), 2, "{techs:?}");
    assert_eq!(techs[0].status, TechStatus::Discarded);
    assert_eq!(techs[1], docker);
}

#[tokio::test(flavor = "multi_thread")]
async fn detection_tools_unsupported_fails_operation() {
    let mut h = harness().await;
    let before = seed_proposal(&h);
    script(
        &h.server,
        vec![
            anthropic_turn(
                json!([{"type": "text", "text": "No puedo usar herramientas."}]),
                "end_turn",
            ),
            anthropic_turn(
                json!([{"type": "text", "text": "Sigo sin poder."}]),
                "end_turn",
            ),
        ],
    )
    .await;

    let id = h.app.start_detection(h.repo.id).unwrap();
    let (op, _) = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(op.error.unwrap().kind, "ai.toolsUnsupported");
    assert_eq!(h.server.received_requests().await.unwrap().len(), 2);
    assert_eq!(h.technologies(), before);
    let store = h.store();
    // El uso de los dos turnos se registra aunque falle.
    assert_eq!(usage_totals(&store), [("detect".into(), 200, 40, 20)]);
    assert_eq!(count(&store, "SELECT COUNT(*) FROM file_reads"), 0);
}

/// `(operation, input, cached, output)` de cada fila de uso.
fn usage_totals(store: &Store) -> Vec<(String, i64, i64, i64)> {
    store
        .with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT operation, input_tokens, cached_input_tokens, output_tokens
                 FROM ai_usage ORDER BY rowid",
            )?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect()
        })
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelled_detection_records_usage_so_far() {
    let mut h = harness().await;
    let before = seed_proposal(&h);
    script(
        &h.server,
        vec![
            tool_turn("toolu_1", "list_dir", json!({})),
            finish_turn(json!([])).set_delay(Duration::from_secs(5)),
        ],
    )
    .await;

    let id = h.app.start_detection(h.repo.id).unwrap();
    while h.server.received_requests().await.unwrap().len() < 2 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    h.app.cancel_operation(id).unwrap();
    let (op, _) = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Cancelled);
    assert_eq!(h.technologies(), before);
    let store = h.store();
    assert_eq!(usage_totals(&store), [("detect".into(), 100, 20, 10)]);
    assert_eq!(count(&store, "SELECT COUNT(*) FROM file_reads"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn detection_without_technologies_list_fails() {
    let mut h = harness().await;
    let before = seed_proposal(&h);
    script(
        &h.server,
        vec![tool_turn("toolu_f", "finish", json!({"otra": 1}))],
    )
    .await;

    let id = h.app.start_detection(h.repo.id).unwrap();
    let (op, _) = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(op.error.unwrap().kind, "ai.invalidResponse");
    assert_eq!(h.technologies(), before);
    assert_eq!(usage_totals(&h.store()), [("detect".into(), 100, 20, 10)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn detection_cancel_keeps_previous_technologies() {
    let mut h = harness().await;
    let before = seed_proposal(&h);
    // Acabaría bien, y sin Vue: si se guardara, Vue desaparecería.
    script(
        &h.server,
        vec![finish_turn(json!([])).set_delay(Duration::from_millis(300))],
    )
    .await;

    let id = h.app.start_detection(h.repo.id).unwrap();
    wait_for_request(&h.server).await;
    h.app.cancel_operation(id).unwrap();
    let (op, _) = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Cancelled);
    assert_eq!(h.technologies(), before);
    let store = h.store();
    assert_eq!(count(&store, "SELECT COUNT(*) FROM ai_usage"), 0);
    assert_eq!(count(&store, "SELECT COUNT(*) FROM file_reads"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn start_detection_requires_permission() {
    let h = harness().await;
    h.app.revoke_repo_permission(h.repo.id).unwrap();
    match h.app.start_detection(h.repo.id) {
        Err(Error::InvalidInput(msg)) => assert!(msg.contains("sin permiso"), "{msg}"),
        other => panic!("inesperado: {other:?}"),
    }
    assert_no_operations(&h.app);
    assert!(h.server.received_requests().await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn start_detection_unknown_repo_is_not_found() {
    let h = harness().await;
    assert!(matches!(
        h.app.start_detection(Uuid::new_v4()),
        Err(Error::NotFound(_))
    ));
    assert_no_operations(&h.app);
}

#[tokio::test(flavor = "multi_thread")]
async fn start_detection_without_key_fails_before_creating_operation() {
    let h = harness_with_key(false).await;
    assert!(matches!(
        h.app.start_detection(h.repo.id),
        Err(Error::MissingApiKey {
            provider: ProviderKind::Anthropic
        })
    ));
    assert_no_operations(&h.app);
}

#[tokio::test(flavor = "multi_thread")]
async fn start_detection_without_model_fails_before_creating_operation() {
    let h = harness().await;
    let mut settings = settings(&h.server);
    settings.ai.provider = ProviderKind::Ollama;
    settings.ai.model = None;
    h.app.save_settings(settings).unwrap();
    match h.app.start_detection(h.repo.id) {
        Err(Error::InvalidInput(msg)) => assert!(msg.contains("modelo"), "{msg}"),
        other => panic!("inesperado: {other:?}"),
    }
    assert_no_operations(&h.app);
}

#[tokio::test(flavor = "multi_thread")]
async fn revoking_permission_cancels_running_detection() {
    let mut h = harness().await;
    let before = seed_proposal(&h);
    script(
        &h.server,
        vec![finish_turn(json!([])).set_delay(Duration::from_millis(300))],
    )
    .await;

    let id = h.app.start_detection(h.repo.id).unwrap();
    wait_for_request(&h.server).await;
    let repo = h.app.revoke_repo_permission(h.repo.id).unwrap();
    assert_eq!(repo.permission_granted_at, None);
    let (op, _) = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Cancelled);
    assert_eq!(h.technologies(), before);
    match h.app.start_detection(h.repo.id) {
        Err(Error::InvalidInput(msg)) => assert!(msg.contains("sin permiso"), "{msg}"),
        other => panic!("inesperado: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_repo_cancels_running_detection() {
    let mut h = harness().await;
    script(
        &h.server,
        vec![finish_turn(json!([])).set_delay(Duration::from_millis(300))],
    )
    .await;

    let id = h.app.start_detection(h.repo.id).unwrap();
    wait_for_request(&h.server).await;
    h.app.remove_repo(h.repo.id).unwrap();
    let (op, _) = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Cancelled);
    assert!(h.app.repos().unwrap().is_empty());
    assert!(matches!(h.app.repo(h.repo.id), Err(Error::NotFound(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn set_repo_exclusions_rejects_invalid_glob() {
    let h = harness().await;
    match h.app.set_repo_exclusions(h.repo.id, vec!["[".into()]) {
        Err(Error::InvalidInput(msg)) => assert!(msg.contains('['), "{msg}"),
        other => panic!("inesperado: {other:?}"),
    }
    let repo = h
        .app
        .set_repo_exclusions(h.repo.id, vec!["docs".into()])
        .unwrap();
    assert_eq!(repo.exclusions, ["docs"]);
    assert_eq!(h.app.repo(h.repo.id).unwrap().exclusions, ["docs"]);
}

/// Un permiso retirado (o un repo borrado) entre `start_detection` y el
/// arranque de la tarea, sin pasar por la app (como cuando la cancelación
/// llega antes de registrar la operación). En el runtime de un hilo la
/// tarea no corre hasta que el test cede, así que el orden es fijo.
async fn change_before_task_runs(change: impl FnOnce(&Store, Uuid)) -> (Harness, Operation) {
    let mut h = harness().await;
    script(&h.server, vec![finish_turn(json!([]))]).await;
    let id = h.app.start_detection(h.repo.id).unwrap();
    change(&h.store(), h.repo.id);
    let (op, _) = h.finished(id).await;
    (h, op)
}

#[tokio::test]
async fn permission_revoked_before_task_runs_reads_nothing() {
    let (h, op) = change_before_task_runs(|store, id| {
        RepoRepo::revoke_permission(store, id).unwrap();
    })
    .await;

    assert_eq!(op.status, OperationStatus::Failed);
    let error = op.error.unwrap();
    assert_eq!(error.kind, "invalidInput");
    assert!(error.message.contains("sin permiso"), "{}", error.message);
    assert!(h.server.received_requests().await.unwrap().is_empty());
    assert_eq!(count(&h.store(), "SELECT COUNT(*) FROM file_reads"), 0);
}

#[tokio::test]
async fn repo_removed_before_task_runs_fails_not_found() {
    let (h, op) = change_before_task_runs(|store, id| {
        RepoRepo::remove(store, id).unwrap();
    })
    .await;

    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(op.error.unwrap().kind, "notFound");
    assert!(h.server.received_requests().await.unwrap().is_empty());
}

#[test]
fn start_detection_outside_runtime_is_internal_and_registers_nothing() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let h = runtime.block_on(harness());
    match h.app.start_detection(h.repo.id) {
        Err(Error::Internal(msg)) => assert!(msg.contains("runtime"), "{msg}"),
        other => panic!("inesperado: {other:?}"),
    }
    assert_no_operations(&h.app);
}
