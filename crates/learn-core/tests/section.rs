//! Generación del contenido de una sección en streaming, como operación en
//! segundo plano.

use std::sync::Arc;
use std::time::Duration;

use learn_core::learnings::{LearningRepo, Section, SectionDraft};
use learn_core::ops::{AppEvent, EventSink, Operation, OperationKind, OperationStatus};
use learn_core::profile::{KnownLanguage, LearnerProfileInput, Level};
use learn_core::repos::Repo;
use learn_core::secrets::{MemorySecretStore, SecretStore};
use learn_core::settings::{AiSettings, AppSettings, UiLanguage};
use learn_core::store::Store;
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

    /// Un plan del repo con notas, en `language`.
    fn repo_plan(&self, language: UiLanguage, notes: Option<&str>) -> Uuid {
        LearningRepo::create(
            &self.store(),
            "Tauri",
            None,
            Some(self.repo.id),
            language,
            notes,
            &drafts(5),
        )
        .unwrap()
        .id
    }

    /// Un plan de una palabra clave, sin repo.
    fn keyword_plan(&self) -> Uuid {
        LearningRepo::create(
            &self.store(),
            "docker",
            None,
            None,
            UiLanguage::Es,
            None,
            &drafts(5),
        )
        .unwrap()
        .id
    }

    fn sections(&self, learning_id: Uuid) -> Vec<Section> {
        self.app.learning(learning_id).unwrap().sections
    }

    async fn requests(&self) -> Vec<Value> {
        self.server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .map(|r| serde_json::from_slice(&r.body).unwrap())
            .collect()
    }

    /// Espera a que el servidor haya recibido `n` peticiones.
    async fn wait_requests(&self, n: usize) {
        let wait = async {
            while self.server.received_requests().await.unwrap().len() < n {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), wait)
            .await
            .expect("la petición no llegó a tiempo");
    }

    /// Espera a que la operación `id` termine; devuelve su estado final y los
    /// fragmentos de sección recibidos para ella, en orden.
    async fn finished(&mut self, id: Uuid) -> (Operation, Vec<(Uuid, String)>) {
        let mut deltas = Vec::new();
        let wait = async {
            loop {
                match self.events.recv().await.expect("canal de eventos cerrado") {
                    AppEvent::Operation(op)
                        if op.id == id && op.status != OperationStatus::Running =>
                    {
                        return op;
                    }
                    AppEvent::SectionDelta {
                        operation_id,
                        section_id,
                        delta,
                    } if operation_id == id => deltas.push((section_id, delta)),
                    _ => {}
                }
            }
        };
        let op = tokio::time::timeout(Duration::from_secs(10), wait)
            .await
            .expect("la operación no terminó a tiempo");
        (op, deltas)
    }
}

fn profile() -> LearnerProfileInput {
    LearnerProfileInput {
        known_languages: vec![KnownLanguage {
            name: "Kotlin".into(),
            level: Level::Advanced,
        }],
        notes: "MARCADOR-PERFIL".into(),
        ..Default::default()
    }
}

/// App con un repo con permiso, la key de Anthropic, el idioma de contenido
/// en español y, si se pide, un perfil.
async fn harness_with(profile: Option<LearnerProfileInput>) -> Harness {
    let server = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let secrets = Arc::new(MemorySecretStore::default());
    secrets.set("anthropic", "sk-ant-test").unwrap();
    let (tx, events) = unbounded_channel();
    let store = Store::open(&dir.path().join(DB_FILE)).unwrap();
    let app = App::with_runtime(
        store,
        secrets,
        Arc::new(ChannelSink(tx)),
        Arc::new(learn_core::runner::FakeRuntime::new()),
        learn_core::paths::AppPaths::at(dir.path().to_path_buf()),
    );
    app.save_settings(AppSettings {
        ui_language: UiLanguage::En,
        content_language: Some(UiLanguage::Es),
        ai: AiSettings {
            anthropic_base_url: server.uri(),
            ..AiSettings::default()
        },
        workspace_dir: None,
    })
    .unwrap();
    if let Some(profile) = profile {
        app.save_profile(profile).unwrap();
    }
    let repo_dir = tempfile::Builder::new()
        .prefix("demo-repo")
        .tempdir()
        .unwrap();
    std::fs::write(repo_dir.path().join("Cargo.toml"), "[package]\n").unwrap();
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

async fn harness() -> Harness {
    harness_with(Some(profile())).await
}

fn drafts(n: usize) -> Vec<SectionDraft> {
    (1..=n)
        .map(|i| SectionDraft {
            title: format!("Título {i}"),
            goal: format!("Objetivo {i}"),
            concepts: vec![format!("concepto {i}")],
        })
        .collect()
}

fn sse_event(name: &str, data: Value) -> String {
    format!("event: {name}\ndata: {data}\n\n")
}

/// Cuerpo SSE de Anthropic con los fragmentos de texto `deltas`; si
/// `error` trae algo, el stream acaba con un evento `error` en vez de
/// terminar bien.
fn sse_body(deltas: &[&str], error: Option<&str>) -> String {
    let mut body = sse_event(
        "message_start",
        json!({"type": "message_start", "message": {"usage":
            {"input_tokens": 300, "cache_read_input_tokens": 40, "output_tokens": 1}}}),
    );
    body += &sse_event(
        "content_block_start",
        json!({"type": "content_block_start", "index": 0,
            "content_block": {"type": "text", "text": ""}}),
    );
    for delta in deltas {
        body += &sse_event(
            "content_block_delta",
            json!({"type": "content_block_delta", "index": 0,
                "delta": {"type": "text_delta", "text": delta}}),
        );
    }
    if let Some(message) = error {
        body += &sse_event(
            "error",
            json!({"type": "error", "error": {"type": "overloaded_error", "message": message}}),
        );
        return body;
    }
    body += &sse_event(
        "content_block_stop",
        json!({"type": "content_block_stop", "index": 0}),
    );
    body += &sse_event(
        "message_delta",
        json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"},
            "usage": {"output_tokens": 70}}),
    );
    body += &sse_event("message_stop", json!({"type": "message_stop"}));
    body
}

fn sse_response(body: String) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body)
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

fn count(store: &Store, sql: &str) -> i64 {
    store
        .with_conn(|c| c.query_row(sql, [], |r| r.get(0)))
        .unwrap()
}

/// `(operation, learning_id, repo_id, model)` de cada fila de uso.
fn usage_rows(store: &Store) -> Vec<(String, Option<String>, Option<String>, String)> {
    store
        .with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT operation, learning_id, repo_id, model FROM ai_usage ORDER BY rowid",
            )?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect()
        })
        .unwrap()
}

/// El texto del prompt de sistema y del de tarea de una petición.
fn prompts(body: &Value) -> (String, String) {
    let system = match &body["system"] {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    let task = body["messages"][0]["content"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| body["messages"][0]["content"].to_string());
    (system, task)
}

#[tokio::test(flavor = "multi_thread")]
async fn section_stream_emits_deltas_and_saves_content() {
    let mut h = harness().await;
    let id = h.repo_plan(UiLanguage::Es, Some("notas"));
    let section = h.sections(id)[1].clone();
    let before = h.app.learning(id).unwrap().learning.updated_at;
    script(
        &h.server,
        vec![sse_response(sse_body(
            &["## Intro", "ducción\n\nTexto ", "con `código`.\n\n  \n"],
            None,
        ))],
    )
    .await;

    let op_id = h.app.start_section(section.id).unwrap();
    let (op, deltas) = h.finished(op_id).await;

    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    assert_eq!(op.kind, OperationKind::Section);
    assert_eq!(op.learning_id, Some(id));
    assert_eq!(op.section_id, Some(section.id));
    assert_eq!(op.usage.input_tokens, 300);
    assert_eq!(op.usage.output_tokens, 70);
    assert_eq!(deltas.len(), 3);
    assert!(deltas.iter().all(|(s, _)| *s == section.id));
    let streamed: String = deltas.iter().map(|(_, d)| d.as_str()).collect();

    let detail = h.app.learning(id).unwrap();
    let saved = detail.sections[1].content.clone().unwrap();
    assert_eq!(saved, streamed.trim_end());
    assert_eq!(saved, "## Introducción\n\nTexto con `código`.");
    assert!(
        detail
            .sections
            .iter()
            .enumerate()
            .all(|(i, s)| i == 1 || s.content.is_none())
    );
    assert!(detail.learning.updated_at > before);
    assert_eq!(detail.usage.input_tokens, 300);
    assert_eq!(detail.usage.cached_input_tokens, 40);
    assert_eq!(
        usage_rows(&h.store()),
        [(
            "section".into(),
            Some(id.to_string()),
            Some(h.repo.id.to_string()),
            MODEL.into()
        )]
    );

    let requests = h.requests().await;
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["stream"], true);
    assert_eq!(requests[0]["max_tokens"], 16000);
    assert!(requests[0].get("tools").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn regenerating_section_replaces_previous_content() {
    let mut h = harness().await;
    let id = h.keyword_plan();
    let section = h.sections(id)[0].id;
    LearningRepo::set_section_content(&h.store(), section, "contenido previo").unwrap();
    script(&h.server, vec![sse_response(sse_body(&["nuevo"], None))]).await;

    let op_id = h.app.start_section(section).unwrap();
    // Hasta que termina, sigue el contenido anterior.
    assert_eq!(
        h.sections(id)[0].content.as_deref(),
        Some("contenido previo")
    );
    let (op, _) = h.finished(op_id).await;

    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    assert_eq!(h.sections(id)[0].content.as_deref(), Some("nuevo"));
    assert_eq!(
        usage_rows(&h.store()),
        [("section".into(), Some(id.to_string()), None, MODEL.into())]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn prompt_includes_profile_plan_and_notes() {
    let mut h = harness().await;
    let id = h.repo_plan(UiLanguage::Es, Some("MARCADOR-NOTAS en `src/main.rs:1-9`"));
    let sections = h.sections(id);
    script(&h.server, vec![sse_response(sse_body(&["ok"], None))]).await;

    let op_id = h.app.start_section(sections[2].id).unwrap();
    h.finished(op_id).await;

    let requests = h.requests().await;
    let (system, task) = prompts(&requests[0]);
    assert!(system.contains("Kotlin"), "{system}");
    assert!(system.contains("MARCADOR-PERFIL"), "{system}");
    assert!(system.contains("Spanish"), "{system}");
    assert!(system.contains("analog"), "{system}");
    assert!(system.contains("cite its path"), "{system}");
    assert!(!system.contains("{{"), "{system}");
    assert!(task.contains("Tauri"), "{task}");
    for section in &sections {
        assert!(task.contains(&section.title), "{} en {task}", section.title);
        assert!(task.contains(&section.goal), "{} en {task}", section.goal);
    }
    assert!(task.contains("concepto 3"), "{task}");
    assert!(
        task.contains("MARCADOR-NOTAS en `src/main.rs:1-9`"),
        "{task}"
    );
    assert!(!task.contains("{{"), "{task}");
    // La sección actual va marcada (y solo ella).
    let marked: Vec<&str> = task.lines().filter(|l| l.contains("<- ")).collect();
    assert_eq!(marked.len(), 1, "{task}");
    assert!(marked[0].contains("Título 3"), "{task}");
}

#[tokio::test(flavor = "multi_thread")]
async fn prompt_without_repo_has_no_notes_block() {
    let mut h = harness().await;
    let id = h.keyword_plan();
    let section = h.sections(id)[0].id;
    script(&h.server, vec![sse_response(sse_body(&["ok"], None))]).await;

    let op_id = h.app.start_section(section).unwrap();
    h.finished(op_id).await;

    let (system, task) = prompts(&h.requests().await[0]);
    assert!(task.contains("docker"), "{task}");
    assert!(!task.contains("repository-notes"), "{task}");
    assert!(!system.contains("repository"), "{system}");
    assert!(!system.contains("{{") && !task.contains("{{"));
}

/// El idioma y el bloque de perfil son los del plan, no el idioma de
/// contenido vigente (español en el harness).
#[tokio::test(flavor = "multi_thread")]
async fn prompt_uses_the_plan_language() {
    let mut h = harness().await;
    let id = h.repo_plan(UiLanguage::En, None);
    let section = h.sections(id)[0].id;
    script(&h.server, vec![sse_response(sse_body(&["ok"], None))]).await;

    let op_id = h.app.start_section(section).unwrap();
    h.finished(op_id).await;

    let (system, _) = prompts(&h.requests().await[0]);
    assert!(system.contains("English"), "{system}");
    assert!(!system.contains("Spanish"), "{system}");
    assert!(
        system.contains("Known languages: Kotlin (advanced)"),
        "{system}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn without_profile_generates_without_profile_block() {
    let mut h = harness_with(None).await;
    let id = h.keyword_plan();
    let section = h.sections(id)[0].id;
    script(&h.server, vec![sse_response(sse_body(&["ok"], None))]).await;

    let op_id = h.app.start_section(section).unwrap();
    let (op, _) = h.finished(op_id).await;

    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    let (system, _) = prompts(&h.requests().await[0]);
    assert!(!system.contains("About the learner"), "{system}");
    assert!(!system.contains("{{"), "{system}");
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_stream_keeps_previous_content() {
    let mut h = harness().await;
    let id = h.repo_plan(UiLanguage::Es, None);
    let section = h.sections(id)[0].id;
    LearningRepo::set_section_content(&h.store(), section, "contenido previo").unwrap();
    let before = h.app.learning(id).unwrap();
    script(
        &h.server,
        vec![sse_response(sse_body(&["a medias"], Some("Overloaded")))],
    )
    .await;

    let op_id = h.app.start_section(section).unwrap();
    let (op, _) = h.finished(op_id).await;

    assert_eq!(op.status, OperationStatus::Failed);
    let error = op.error.unwrap();
    assert_eq!(error.kind, "ai.invalidResponse");
    assert!(error.message.contains("Overloaded"), "{}", error.message);
    assert_eq!(h.app.learning(id).unwrap().sections, before.sections);
    // Se registra la entrada que el proveedor informó antes de fallar.
    assert_eq!(
        count(
            &h.store(),
            "SELECT COUNT(*) FROM ai_usage WHERE operation = 'section' \
             AND input_tokens = 300 AND cached_input_tokens = 40"
        ),
        1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelled_stream_keeps_previous_content() {
    let mut h = harness().await;
    let id = h.repo_plan(UiLanguage::Es, None);
    let section = h.sections(id)[0].id;
    LearningRepo::set_section_content(&h.store(), section, "contenido previo").unwrap();
    let before = h.app.learning(id).unwrap();
    script(
        &h.server,
        vec![sse_response(sse_body(&["nuevo"], None)).set_delay(Duration::from_millis(300))],
    )
    .await;

    let op_id = h.app.start_section(section).unwrap();
    h.wait_requests(1).await;
    h.app.cancel_operation(op_id).unwrap();
    let (op, deltas) = h.finished(op_id).await;

    assert_eq!(op.status, OperationStatus::Cancelled);
    assert!(deltas.is_empty(), "{deltas:?}");
    assert_eq!(h.app.learning(id).unwrap(), before);
    assert_eq!(count(&h.store(), "SELECT COUNT(*) FROM ai_usage"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn empty_content_is_invalid_response() {
    let mut h = harness().await;
    let id = h.keyword_plan();
    let section = h.sections(id)[0].id;
    script(
        &h.server,
        vec![sse_response(sse_body(&["  ", "\n\n"], None))],
    )
    .await;

    let op_id = h.app.start_section(section).unwrap();
    let (op, _) = h.finished(op_id).await;

    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(op.error.unwrap().kind, "ai.invalidResponse");
    assert_eq!(h.sections(id)[0].content, None);
    assert_eq!(count(&h.store(), "SELECT COUNT(*) FROM ai_usage"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn second_start_while_running_is_rejected() {
    let h = harness().await;
    let id = h.keyword_plan();
    let sections = h.sections(id);
    script(
        &h.server,
        vec![
            sse_response(sse_body(&["uno"], None)).set_delay(Duration::from_millis(300)),
            sse_response(sse_body(&["dos"], None)),
        ],
    )
    .await;

    let first = h.app.start_section(sections[0].id).unwrap();
    let second = h.app.start_section(sections[0].id);
    assert!(matches!(second, Err(Error::InvalidInput(_))), "{second:?}");
    // Otra sección del mismo plan sí puede generarse a la vez.
    let other = h.app.start_section(sections[1].id).unwrap();

    // Pueden terminar en cualquier orden: se espera a que no quede ninguna
    // en curso.
    let wait = async {
        while h
            .app
            .operations()
            .iter()
            .any(|op| op.status == OperationStatus::Running)
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), wait)
        .await
        .expect("las operaciones no terminaron a tiempo");
    let ops = h.app.operations();
    assert_eq!(ops.len(), 2);
    for op in &ops {
        assert!([first, other].contains(&op.id));
        assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    }
    assert_eq!(h.requests().await.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_section_is_not_found() {
    let h = harness().await;
    let result = h.app.start_section(Uuid::new_v4());
    assert!(matches!(result, Err(Error::NotFound(_))), "{result:?}");
    assert!(h.app.operations().is_empty());
    assert!(h.requests().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn section_removed_while_generating_writes_nothing() {
    let mut h = harness().await;
    let id = h.keyword_plan();
    let section = h.sections(id)[0].id;
    script(
        &h.server,
        vec![sse_response(sse_body(&["texto"], None)).set_delay(Duration::from_millis(300))],
    )
    .await;

    let op_id = h.app.start_section(section).unwrap();
    h.wait_requests(1).await;
    h.app.remove_section(section).unwrap();
    let (op, _) = h.finished(op_id).await;

    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(op.error.unwrap().kind, "notFound");
    assert!(h.sections(id).iter().all(|s| s.content.is_none()));
    assert_eq!(count(&h.store(), "SELECT COUNT(*) FROM ai_usage"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn start_section_refused_while_exploring_the_plan() {
    let mut h = harness().await;
    let id = h.repo_plan(UiLanguage::Es, Some("notas"));
    let section = h.sections(id)[0].id;
    script(
        &h.server,
        vec![ResponseTemplate::new(500).set_delay(Duration::from_millis(300))],
    )
    .await;
    let explore = h.app.reexplore_learning(id).unwrap();

    let result = h.app.start_section(section);
    assert!(matches!(result, Err(Error::InvalidInput(_))), "{result:?}");
    h.finished(explore).await;
    assert!(
        h.app
            .operations()
            .iter()
            .all(|op| op.kind != OperationKind::Section)
    );
}

/// Mientras una regeneración del plan espera a la IA no puede empezar una
/// sección, y con una sección en curso no se puede regenerar.
#[tokio::test(flavor = "multi_thread")]
async fn sections_and_plan_regeneration_exclude_each_other() {
    let mut h = harness().await;
    let id = h.keyword_plan();
    let section = h.sections(id)[0].id;
    let plan = json!({"sections": (1..=5)
        .map(|i| json!({"title": format!("Nueva {i}"), "goal": "g", "concepts": []}))
        .collect::<Vec<_>>()});
    script(
        &h.server,
        vec![
            ResponseTemplate::new(200)
                .set_body_json(json!({
                    "content": [{"type": "text", "text": plan.to_string()}],
                    "stop_reason": "end_turn",
                    "usage": {"input_tokens": 1, "output_tokens": 1},
                }))
                .set_delay(Duration::from_millis(300)),
            sse_response(sse_body(&["texto"], None)).set_delay(Duration::from_millis(300)),
        ],
    )
    .await;

    let meanwhile = async {
        h.wait_requests(1).await;
        h.app.start_section(section)
    };
    let (regenerated, during) = tokio::join!(h.app.regenerate_plan(id), meanwhile);
    assert!(matches!(during, Err(Error::InvalidInput(_))), "{during:?}");
    let sections = regenerated.unwrap().sections;
    assert_eq!(sections[0].title, "Nueva 1");

    let op_id = h.app.start_section(sections[0].id).unwrap();
    let result = h.app.regenerate_plan(id).await;
    assert!(matches!(result, Err(Error::InvalidInput(_))), "{result:?}");
    let (op, _) = h.finished(op_id).await;
    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    assert_eq!(h.requests().await.len(), 2);
}
