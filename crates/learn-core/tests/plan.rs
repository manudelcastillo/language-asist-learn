//! Creación y gestión de planes de estudio: plan directo, exploración
//! enfocada en una tecnología del repo, regeneración y reexploración.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use learn_core::ai::AiError;
use learn_core::exercises::{Difficulty, ExerciseRepo, OutlineDraft};
use learn_core::learnings::{LearningRepo, SectionDraft, StartLearning, StartedLearning};
use learn_core::ops::{AppEvent, EventSink, Operation, OperationKind, OperationStatus};
use learn_core::profile::{KnownLanguage, LearnerProfileInput, Level};
use learn_core::repos::{Repo, RepoRepo};
use learn_core::secrets::{MemorySecretStore, SecretStore};
use learn_core::settings::{AiSettings, AppSettings, UiLanguage};
use learn_core::store::Store;
use learn_core::technologies::{
    Confidence, DetectedTechnology, TechKind, TechRepo, TechStatus, Technology,
};
use learn_core::{App, Error};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const DB_FILE: &str = "app.db";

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

    /// Una tecnología propuesta por la IA en el repo.
    fn proposed(&self, name: &str) -> Technology {
        TechRepo::merge_detected(
            &self.store(),
            self.repo.id,
            vec![DetectedTechnology {
                name: name.into(),
                kind: TechKind::Framework,
                reason: "Cargo.toml".into(),
                evidence: vec!["Cargo.toml".into()],
                confidence: Confidence::High,
                question: None,
            }],
        )
        .unwrap()
        .into_iter()
        .find(|t| t.name == name)
        .unwrap()
    }

    /// Un plan ya guardado del repo, con notas.
    fn repo_plan(&self, notes: Option<&str>) -> Uuid {
        LearningRepo::create(
            &self.store(),
            "Tauri",
            None,
            Some(self.repo.id),
            UiLanguage::Es,
            notes,
            &drafts(5),
        )
        .unwrap()
        .id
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

    /// Espera a que la operación `id` termine y devuelve su estado final.
    async fn finished(&mut self, id: Uuid) -> Operation {
        let wait = async {
            loop {
                match self.events.recv().await.expect("canal de eventos cerrado") {
                    AppEvent::Operation(op)
                        if op.id == id && op.status != OperationStatus::Running =>
                    {
                        return op;
                    }
                    _ => {}
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(10), wait)
            .await
            .expect("la operación no terminó a tiempo")
    }
}

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// App con un repo con permiso, la key de Anthropic, un perfil y el idioma
/// de contenido en español.
async fn harness() -> Harness {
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

fn drafts(n: usize) -> Vec<SectionDraft> {
    (1..=n)
        .map(|i| SectionDraft {
            title: format!("Sección {i}"),
            goal: format!("Objetivo {i}"),
            concepts: vec![format!("concepto {i}")],
        })
        .collect()
}

fn sections_json(n: usize, prefix: &str) -> Value {
    Value::Array(
        (1..=n)
            .map(|i| {
                json!({
                    "title": format!("  {prefix} {i}  "),
                    "goal": format!("Objetivo {i}"),
                    "concepts": ["a", "b"],
                })
            })
            .collect(),
    )
}

fn usage() -> Value {
    json!({"input_tokens": 100, "cache_read_input_tokens": 20, "output_tokens": 10})
}

/// Respuesta de texto de Anthropic (plan directo).
fn plan_turn(sections: usize) -> ResponseTemplate {
    let text = json!({ "sections": sections_json(sections, "Plan") }).to_string();
    ResponseTemplate::new(200).set_body_json(json!({
        "content": [{"type": "text", "text": text}],
        "stop_reason": "end_turn",
        "usage": usage(),
    }))
}

fn tool_turn(id: &str, name: &str, input: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "content": [{"type": "tool_use", "id": id, "name": name, "input": input}],
        "stop_reason": "tool_use",
        "usage": usage(),
    }))
}

fn finish_turn(notes: &str, sections: usize) -> ResponseTemplate {
    tool_turn(
        "toolu_f",
        "finish",
        json!({ "notes": notes, "sections": sections_json(sections, "Explorada") }),
    )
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

fn keyword(text: &str) -> StartLearning {
    StartLearning {
        technology_id: None,
        keyword: Some(text.into()),
    }
}

fn technology(id: Uuid) -> StartLearning {
    StartLearning {
        technology_id: Some(id),
        keyword: None,
    }
}

fn count(store: &Store, sql: &str) -> i64 {
    store
        .with_conn(|c| c.query_row(sql, [], |r| r.get(0)))
        .unwrap()
}

/// `(operation, learning_id, repo_id)` de cada fila de uso.
fn usage_rows(store: &Store) -> Vec<(String, Option<String>, Option<String>)> {
    store
        .with_conn(|c| {
            let mut stmt =
                c.prepare("SELECT operation, learning_id, repo_id FROM ai_usage ORDER BY rowid")?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect()
        })
        .unwrap()
}

fn notes(store: &Store, id: Uuid) -> Option<String> {
    store
        .with_conn(|c| {
            c.query_row(
                "SELECT repo_notes FROM learnings WHERE id = ?1",
                [id.to_string()],
                |r| r.get(0),
            )
        })
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn start_learning_requires_exactly_one_target() {
    let h = harness().await;
    for req in [
        StartLearning {
            technology_id: None,
            keyword: None,
        },
        StartLearning {
            technology_id: Some(Uuid::new_v4()),
            keyword: Some("docker".into()),
        },
        keyword("   "),
    ] {
        let result = h.app.start_learning(req).await;
        assert!(matches!(result, Err(Error::InvalidInput(_))), "{result:?}");
    }
    assert!(h.requests().await.is_empty());
    assert!(h.app.operations().is_empty());
    assert!(h.app.learnings().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn keyword_plan_is_created_directly() {
    let h = harness().await;
    script(&h.server, vec![plan_turn(5)]).await;

    let started = h.app.start_learning(keyword("  docker ")).await.unwrap();
    assert_eq!(started.operation_id, None);
    let id = started.learning_id.unwrap();
    assert!(h.app.operations().is_empty());

    let detail = h.app.learning(id).unwrap();
    assert_eq!(detail.learning.technology, "docker");
    assert_eq!(detail.learning.technology_id, None);
    assert_eq!(detail.learning.repo_id, None);
    assert_eq!(detail.learning.language, UiLanguage::Es);
    assert!(!detail.learning.has_repo_notes);
    assert_eq!(detail.sections.len(), 5);
    assert_eq!(detail.sections[0].title, "Plan 1");
    assert_eq!(detail.sections[0].concepts, ["a", "b"]);
    assert_eq!(detail.usage.input_tokens, 100);
    assert_eq!(
        h.app.learnings().unwrap(),
        std::slice::from_ref(&detail.learning)
    );

    let store = h.store();
    assert_eq!(
        usage_rows(&store),
        [("plan".into(), Some(id.to_string()), None)]
    );
    assert_eq!(count(&store, "SELECT COUNT(*) FROM file_reads"), 0);

    // El prompt lleva el perfil, el idioma y la tecnología; el esquema que
    // se envía no lleva límites de elementos (Anthropic no los admite).
    let requests = h.requests().await;
    assert_eq!(requests.len(), 1);
    let body = &requests[0];
    let system = body["system"].to_string();
    assert!(system.contains("MARCADOR-PERFIL"), "{system}");
    assert!(system.contains("Spanish"), "{system}");
    assert!(!system.contains("{{"), "{system}");
    let task = body["messages"][0]["content"].to_string();
    assert!(task.contains("docker"), "{task}");
    assert!(!task.contains("{{"), "{task}");
    let schema = &body["output_config"]["format"]["schema"];
    assert_eq!(schema["additionalProperties"], false);
    assert!(
        !schema.to_string().contains("minItems") && !schema.to_string().contains("maxItems"),
        "{schema}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn keyword_plans_are_not_deduplicated() {
    let h = harness().await;
    script(&h.server, vec![plan_turn(5), plan_turn(5)]).await;
    let first = h.app.start_learning(keyword("docker")).await.unwrap();
    let second = h.app.start_learning(keyword("docker")).await.unwrap();
    assert_ne!(first.learning_id, second.learning_id);
    assert_eq!(h.app.learnings().unwrap().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn plan_with_four_sections_is_invalid_response() {
    let h = harness().await;
    script(&h.server, vec![plan_turn(4)]).await;
    let result = h.app.start_learning(keyword("docker")).await;
    assert!(
        matches!(result, Err(Error::Ai(AiError::InvalidResponse(_)))),
        "{result:?}"
    );
    assert!(h.app.learnings().unwrap().is_empty());
    // Un plan inservible también gastó tokens.
    assert_eq!(usage_rows(&h.store()), [("plan".into(), None, None)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn plan_with_fifteen_sections_is_cut_to_twelve() {
    let h = harness().await;
    script(&h.server, vec![plan_turn(15)]).await;
    let started = h.app.start_learning(keyword("docker")).await.unwrap();
    let detail = h.app.learning(started.learning_id.unwrap()).unwrap();
    assert_eq!(detail.sections.len(), 12);
    assert_eq!(detail.sections[11].title, "Plan 12");
}

#[tokio::test(flavor = "multi_thread")]
async fn existing_plan_is_returned_without_ai_call() {
    let h = harness().await;
    let tech = h.proposed("Tauri");
    let existing = LearningRepo::create(
        &h.store(),
        "Tauri",
        Some(tech.id),
        Some(h.repo.id),
        UiLanguage::Es,
        None,
        &drafts(5),
    )
    .unwrap();

    let started = h.app.start_learning(technology(tech.id)).await.unwrap();
    assert_eq!(
        started,
        StartedLearning {
            learning_id: Some(existing.id),
            operation_id: None,
        }
    );
    assert!(h.requests().await.is_empty());
    assert!(h.app.operations().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_technology_is_not_found() {
    let h = harness().await;
    let result = h.app.start_learning(technology(Uuid::new_v4())).await;
    assert!(matches!(result, Err(Error::NotFound(_))), "{result:?}");
    assert!(h.app.operations().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn repo_technology_runs_focused_exploration() {
    let mut h = harness().await;
    let tech = h.proposed("Tauri");
    script(
        &h.server,
        vec![
            tool_turn("toolu_1", "read_file", json!({"path": "Cargo.toml"})),
            finish_turn("## Tauri en este repo\n`Cargo.toml` (1-5)", 6),
        ],
    )
    .await;

    let started = h.app.start_learning(technology(tech.id)).await.unwrap();
    assert_eq!(started.learning_id, None);
    let op_id = started.operation_id.unwrap();
    let op = h.finished(op_id).await;

    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    assert_eq!(op.kind, OperationKind::Explore);
    assert_eq!(op.repo_id, Some(h.repo.id));
    assert_eq!(op.technology_id, Some(tech.id));
    let id = op.learning_id.expect("la operación no lleva el plan");
    assert_eq!(op.usage.input_tokens, 200);

    let detail = h.app.learning(id).unwrap();
    assert_eq!(detail.learning.technology, "Tauri");
    assert_eq!(detail.learning.technology_id, Some(tech.id));
    assert_eq!(detail.learning.repo_id, Some(h.repo.id));
    assert_eq!(
        detail.learning.repo_name.as_deref(),
        Some(h.repo.name.as_str())
    );
    assert_eq!(detail.learning.language, UiLanguage::Es);
    assert!(detail.learning.has_repo_notes);
    assert_eq!(detail.sections.len(), 6);
    assert_eq!(detail.sections[0].title, "Explorada 1");
    assert_eq!(detail.usage.input_tokens, 200);
    let store = h.store();
    assert_eq!(
        notes(&store, id).as_deref(),
        Some("## Tauri en este repo\n`Cargo.toml` (1-5)")
    );

    let reads = h.app.repo_reads(h.repo.id).unwrap();
    assert_eq!(reads.len(), 1, "{reads:?}");
    assert_eq!(
        (reads[0].path.as_str(), reads[0].operation.as_str()),
        ("Cargo.toml", "explore")
    );
    assert_eq!(
        usage_rows(&store),
        [(
            "explore".into(),
            Some(id.to_string()),
            Some(h.repo.id.to_string())
        )]
    );
    assert_eq!(
        TechRepo::get(&store, tech.id).unwrap().status,
        TechStatus::Confirmed
    );

    // El prompt de la exploración enfocada nombra la tecnología y el repo.
    let requests = h.requests().await;
    let body = &requests[0];
    let task = body["messages"][0].to_string();
    assert!(
        task.contains("Tauri") && task.contains(&h.repo.name),
        "{task}"
    );
    assert!(!task.contains("{{"), "{task}");
    assert!(body["system"].to_string().contains("MARCADOR-PERFIL"));

    // Ya hay plan: volver a empezar lo devuelve sin pedir nada.
    let again = h.app.start_learning(technology(tech.id)).await.unwrap();
    assert_eq!(again.learning_id, Some(id));
    assert_eq!(h.requests().await.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn second_start_while_exploring_returns_running_operation() {
    let mut h = harness().await;
    let tech = h.proposed("Tauri");
    script(
        &h.server,
        vec![finish_turn("notas", 5).set_delay(Duration::from_millis(300))],
    )
    .await;

    let first = h.app.start_learning(technology(tech.id)).await.unwrap();
    let second = h.app.start_learning(technology(tech.id)).await.unwrap();
    assert_eq!(second, first);
    let op = h.finished(first.operation_id.unwrap()).await;
    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    assert_eq!(h.app.learnings().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelled_exploration_creates_no_plan() {
    let mut h = harness().await;
    let tech = h.proposed("Tauri");
    script(
        &h.server,
        vec![finish_turn("notas", 5).set_delay(Duration::from_millis(300))],
    )
    .await;

    let started = h.app.start_learning(technology(tech.id)).await.unwrap();
    let op_id = started.operation_id.unwrap();
    while h.server.received_requests().await.unwrap().is_empty() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    h.app.cancel_operation(op_id).unwrap();
    let op = h.finished(op_id).await;

    assert_eq!(op.status, OperationStatus::Cancelled);
    assert_eq!(op.learning_id, None);
    assert!(h.app.learnings().unwrap().is_empty());
    let store = h.store();
    assert_eq!(count(&store, "SELECT COUNT(*) FROM ai_usage"), 0);
    assert_eq!(count(&store, "SELECT COUNT(*) FROM file_reads"), 0);
    assert_eq!(
        TechRepo::get(&store, tech.id).unwrap().status,
        TechStatus::Proposed
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn revoked_permission_falls_back_to_direct_plan() {
    let h = harness().await;
    let tech = h.proposed("Tauri");
    h.app
        .set_technology_status(tech.id, TechStatus::Discarded)
        .unwrap();
    h.app.revoke_repo_permission(h.repo.id).unwrap();
    script(&h.server, vec![plan_turn(5)]).await;

    let started = h.app.start_learning(technology(tech.id)).await.unwrap();
    assert_eq!(started.operation_id, None);
    let id = started.learning_id.unwrap();
    assert!(h.app.operations().is_empty());

    let detail = h.app.learning(id).unwrap();
    assert_eq!(detail.learning.technology, "Tauri");
    assert_eq!(detail.learning.technology_id, Some(tech.id));
    assert_eq!(detail.learning.repo_id, Some(h.repo.id));
    assert!(!detail.learning.has_repo_notes);
    assert_eq!(detail.sections.len(), 5);
    let store = h.store();
    assert_eq!(count(&store, "SELECT COUNT(*) FROM file_reads"), 0);
    assert_eq!(
        usage_rows(&store),
        [(
            "plan".into(),
            Some(id.to_string()),
            Some(h.repo.id.to_string())
        )]
    );
    assert_eq!(
        TechRepo::get(&store, tech.id).unwrap().status,
        TechStatus::Confirmed
    );
    // Una sola petición, sin herramientas.
    let requests = h.requests().await;
    assert_eq!(requests.len(), 1);
    assert!(requests[0].get("tools").is_none());
}

/// Dos inicios directos a la vez de la misma tecnología: solo el primero
/// pide el plan a la IA; el segundo se niega sin gastar nada.
#[tokio::test(flavor = "multi_thread")]
async fn concurrent_direct_starts_create_one_plan() {
    let h = harness().await;
    let tech = h.proposed("Tauri");
    h.app.revoke_repo_permission(h.repo.id).unwrap();
    script(
        &h.server,
        vec![plan_turn(5).set_delay(Duration::from_millis(200))],
    )
    .await;

    let (first, second) = tokio::join!(h.app.start_learning(technology(tech.id)), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        h.app.start_learning(technology(tech.id)).await
    },);

    assert!(matches!(second, Err(Error::InvalidInput(_))), "{second:?}");
    assert_eq!(h.requests().await.len(), 1);
    let id = first.unwrap().learning_id.unwrap();
    assert_eq!(h.app.learnings().unwrap().len(), 1);
    // Terminado el primero, otro inicio devuelve el plan sin pedir nada.
    let again = h.app.start_learning(technology(tech.id)).await.unwrap();
    assert_eq!(again.learning_id, Some(id));
    assert_eq!(h.requests().await.len(), 1);
    let store = h.store();
    assert_eq!(
        usage_rows(&store),
        [(
            "plan".to_owned(),
            Some(id.to_string()),
            Some(h.repo.id.to_string())
        )]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn focused_tools_unsupported_falls_back_to_direct_plan() {
    let mut h = harness().await;
    let tech = h.proposed("Tauri");
    script(
        &h.server,
        vec![
            ResponseTemplate::new(200).set_body_json(json!({
                "content": [{"type": "text", "text": "No puedo usar herramientas."}],
                "stop_reason": "end_turn",
                "usage": usage(),
            })),
            ResponseTemplate::new(200).set_body_json(json!({
                "content": [{"type": "text", "text": "Sigo sin poder."}],
                "stop_reason": "end_turn",
                "usage": usage(),
            })),
            plan_turn(5),
        ],
    )
    .await;

    let started = h.app.start_learning(technology(tech.id)).await.unwrap();
    let op = h.finished(started.operation_id.unwrap()).await;

    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    let id = op.learning_id.unwrap();
    let detail = h.app.learning(id).unwrap();
    assert!(!detail.learning.has_repo_notes);
    assert_eq!(detail.sections.len(), 5);
    assert_eq!(detail.sections[0].title, "Plan 1");
    let store = h.store();
    assert_eq!(count(&store, "SELECT COUNT(*) FROM file_reads"), 0);
    // También el uso del intento de explorar.
    let scope = (Some(id.to_string()), Some(h.repo.id.to_string()));
    assert_eq!(
        usage_rows(&store),
        [
            ("explore".into(), scope.0.clone(), scope.1.clone()),
            ("plan".into(), scope.0, scope.1),
        ]
    );
    assert_eq!(h.requests().await.len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn regenerate_plan_reuses_notes_without_exploring() {
    let h = harness().await;
    let id = h.repo_plan(Some("MARCADOR-NOTAS del repo"));
    let old = h.app.learning(id).unwrap().sections;
    script(&h.server, vec![plan_turn(7)]).await;

    let detail = h.app.regenerate_plan(id).await.unwrap();

    assert_eq!(detail.sections.len(), 7);
    assert_eq!(detail.sections[0].title, "Plan 1");
    assert!(
        detail
            .sections
            .iter()
            .all(|s| old.iter().all(|o| o.id != s.id))
    );
    assert!(detail.learning.has_repo_notes);
    let requests = h.requests().await;
    assert_eq!(requests.len(), 1);
    assert!(requests[0].get("tools").is_none());
    let task = requests[0]["messages"][0]["content"].to_string();
    assert!(task.contains("MARCADOR-NOTAS del repo"), "{task}");
    assert!(task.contains("Tauri"), "{task}");
    let store = h.store();
    assert_eq!(count(&store, "SELECT COUNT(*) FROM file_reads"), 0);
    assert_eq!(
        usage_rows(&store),
        [(
            "plan".into(),
            Some(id.to_string()),
            Some(h.repo.id.to_string())
        )]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn regenerate_failure_keeps_sections() {
    let h = harness().await;
    let id = h.repo_plan(None);
    let before = h.app.learning(id).unwrap();
    script(&h.server, vec![plan_turn(4)]).await;

    let result = h.app.regenerate_plan(id).await;
    assert!(
        matches!(result, Err(Error::Ai(AiError::InvalidResponse(_)))),
        "{result:?}"
    );
    let after = h.app.learning(id).unwrap();
    assert_eq!(after.sections, before.sections);
    assert_eq!(after.learning, before.learning);
    // Los tokens del intento fallido se registran en el plan.
    assert_eq!(after.usage.input_tokens, before.usage.input_tokens + 100);
}

#[tokio::test(flavor = "multi_thread")]
async fn regenerate_refuses_while_exploring() {
    let mut h = harness().await;
    let id = h.repo_plan(Some("notas"));
    script(
        &h.server,
        vec![finish_turn("nuevas", 5).set_delay(Duration::from_millis(300))],
    )
    .await;
    let op_id = h.app.reexplore_learning(id).unwrap();

    let result = h.app.regenerate_plan(id).await;
    assert!(matches!(result, Err(Error::InvalidInput(_))), "{result:?}");
    h.finished(op_id).await;
}

/// Mientras una regeneración espera a la IA, ni otra regeneración ni una
/// reexploración del mismo plan pueden empezar; al terminar (bien o mal),
/// el plan vuelve a estar libre.
#[tokio::test(flavor = "multi_thread")]
async fn regenerating_plan_blocks_other_changes_until_it_ends() {
    let mut h = harness().await;
    let id = h.repo_plan(Some("notas"));
    script(
        &h.server,
        vec![
            plan_turn(6).set_delay(Duration::from_millis(300)),
            plan_turn(4),
            finish_turn("nuevas", 5),
        ],
    )
    .await;

    let meanwhile = async {
        while h.server.received_requests().await.unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        (
            h.app.regenerate_plan(id).await,
            h.app.reexplore_learning(id),
        )
    };
    let (regenerated, (second, reexplore)) = tokio::join!(h.app.regenerate_plan(id), meanwhile);

    assert_eq!(regenerated.unwrap().sections.len(), 6);
    assert!(matches!(second, Err(Error::InvalidInput(_))), "{second:?}");
    assert!(
        matches!(reexplore, Err(Error::InvalidInput(_))),
        "{reexplore:?}"
    );
    assert!(h.app.operations().is_empty());
    assert_eq!(h.requests().await.len(), 1);

    // Una regeneración fallida también libera el plan.
    let failed = h.app.regenerate_plan(id).await;
    assert!(matches!(failed, Err(Error::Ai(_))), "{failed:?}");
    let op_id = h.app.reexplore_learning(id).unwrap();
    let op = h.finished(op_id).await;
    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
}

#[tokio::test(flavor = "multi_thread")]
async fn reexplore_requires_permission() {
    let h = harness().await;
    let id = h.repo_plan(Some("notas"));
    h.app.revoke_repo_permission(h.repo.id).unwrap();
    match h.app.reexplore_learning(id) {
        Err(Error::InvalidInput(msg)) => assert!(msg.contains("sin permiso"), "{msg}"),
        other => panic!("inesperado: {other:?}"),
    }

    // Un plan sin repo no se puede reexplorar.
    let keyword_plan = LearningRepo::create(
        &h.store(),
        "docker",
        None,
        None,
        UiLanguage::Es,
        None,
        &drafts(5),
    )
    .unwrap();
    let result = h.app.reexplore_learning(keyword_plan.id);
    assert!(matches!(result, Err(Error::InvalidInput(_))), "{result:?}");
    assert!(h.app.operations().is_empty());
    assert!(h.requests().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn reexplore_replaces_notes_and_sections() {
    let mut h = harness().await;
    let id = h.repo_plan(Some("notas viejas"));
    script(
        &h.server,
        vec![
            tool_turn("toolu_1", "read_file", json!({"path": "src/main.rs"})),
            finish_turn("notas nuevas", 8),
        ],
    )
    .await;

    let op_id = h.app.reexplore_learning(id).unwrap();
    // Hasta que la exploración termina, se conserva lo anterior.
    assert_eq!(notes(&h.store(), id).as_deref(), Some("notas viejas"));
    let op = h.finished(op_id).await;

    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    assert_eq!(op.kind, OperationKind::Explore);
    assert_eq!(op.learning_id, Some(id));
    let detail = h.app.learning(id).unwrap();
    assert_eq!(detail.sections.len(), 8);
    assert_eq!(detail.sections[0].title, "Explorada 1");
    let store = h.store();
    assert_eq!(notes(&store, id).as_deref(), Some("notas nuevas"));
    let reads = h.app.repo_reads(h.repo.id).unwrap();
    assert_eq!(reads.len(), 1);
    assert_eq!(reads[0].operation, "explore");
    assert_eq!(
        usage_rows(&store),
        [(
            "explore".into(),
            Some(id.to_string()),
            Some(h.repo.id.to_string())
        )]
    );
}

/// Una reexploración fallida y una cancelada no tocan el plan: siguen las
/// notas y las secciones anteriores (con su contenido) y solo se guarda el
/// uso gastado.
#[tokio::test(flavor = "multi_thread")]
async fn failed_or_cancelled_reexploration_keeps_notes_and_sections() {
    let mut h = harness().await;
    let id = h.repo_plan(Some("notas viejas"));
    let section = h.app.learning(id).unwrap().sections[0].id;
    LearningRepo::set_section_content(&h.store(), section, "contenido previo").unwrap();
    let before = h.app.learning(id).unwrap();
    script(
        &h.server,
        vec![
            finish_turn("notas nuevas", 4),
            finish_turn("notas nuevas", 6).set_delay(Duration::from_millis(300)),
        ],
    )
    .await;

    let failed = h.app.reexplore_learning(id).unwrap();
    let op = h.finished(failed).await;
    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(op.error.unwrap().kind, "ai.invalidResponse");
    let after = h.app.learning(id).unwrap();
    assert_eq!(after.sections, before.sections);
    // Solo cambia el uso del plan: el turno gastado se registra.
    assert_eq!(after.usage.input_tokens, before.usage.input_tokens + 100);
    let before = after;
    assert_eq!(notes(&h.store(), id).as_deref(), Some("notas viejas"));

    let cancelled = h.app.reexplore_learning(id).unwrap();
    while h.server.received_requests().await.unwrap().len() < 2 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    h.app.cancel_operation(cancelled).unwrap();
    let op = h.finished(cancelled).await;
    assert_eq!(op.status, OperationStatus::Cancelled);
    assert_eq!(h.app.learning(id).unwrap(), before);
    assert_eq!(notes(&h.store(), id).as_deref(), Some("notas viejas"));

    // La fallida gastó un turno: se registra su uso; la cancelada no llegó
    // a recibir respuesta.
    let store = h.store();
    assert_eq!(
        usage_rows(&store),
        [(
            "explore".into(),
            Some(id.to_string()),
            Some(h.repo.id.to_string())
        )]
    );
    assert_eq!(count(&store, "SELECT COUNT(*) FROM file_reads"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelled_focused_exploration_records_usage_so_far() {
    let mut h = harness().await;
    let tech = h.proposed("Tauri");
    script(
        &h.server,
        vec![
            tool_turn("toolu_1", "list_dir", json!({})),
            finish_turn("notas", 5).set_delay(Duration::from_secs(5)),
        ],
    )
    .await;

    let started = h.app.start_learning(technology(tech.id)).await.unwrap();
    let op_id = started.operation_id.unwrap();
    while h.server.received_requests().await.unwrap().len() < 2 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    h.app.cancel_operation(op_id).unwrap();
    let op = h.finished(op_id).await;

    assert_eq!(op.status, OperationStatus::Cancelled);
    assert!(h.app.learnings().unwrap().is_empty());
    let store = h.store();
    assert_eq!(
        usage_rows(&store),
        [("explore".into(), None, Some(h.repo.id.to_string()))]
    );
    assert_eq!(count(&store, "SELECT COUNT(*) FROM file_reads"), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn section_management_through_app() {
    let h = harness().await;
    let id = h.repo_plan(None);
    let sections = h.app.learning(id).unwrap().sections;

    let detail = h.app.set_section_done(sections[0].id, true).unwrap();
    assert_eq!(detail.learning.sections_done, 1);
    let detail = h
        .app
        .move_section(sections[0].id, learn_core::learnings::Direction::Down)
        .unwrap();
    assert_eq!(detail.sections[1].id, sections[0].id);
    let detail = h.app.remove_section(sections[4].id).unwrap();
    assert_eq!(detail.sections.len(), 4);

    h.app.delete_learning(id).await.unwrap();
    assert!(matches!(h.app.learning(id), Err(Error::NotFound(_))));
    assert!(h.app.learnings().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_repo_keeps_its_plans() {
    let h = harness().await;
    let id = h.repo_plan(Some("notas"));
    h.app.remove_repo(h.repo.id).unwrap();
    let learning = h.app.learning(id).unwrap().learning;
    assert_eq!((learning.repo_id, learning.repo_name), (None, None));
    assert!(RepoRepo::get(&h.store(), h.repo.id).is_err());
}

fn text_turn(text: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "content": [{"type": "text", "text": text}],
        "stop_reason": "end_turn",
        "usage": usage(),
    }))
}

#[tokio::test(flavor = "multi_thread")]
async fn direct_plan_records_summed_usage_when_json_is_unparseable() {
    let h = harness().await;
    script(&h.server, vec![text_turn("no json"), text_turn("tampoco")]).await;

    let result = h.app.start_learning(keyword("docker")).await;
    assert!(
        matches!(result, Err(Error::Ai(AiError::InvalidResponse(_)))),
        "{result:?}"
    );
    assert!(h.app.learnings().unwrap().is_empty());
    let (input, output): (i64, i64) = h
        .store()
        .with_conn(|c| {
            c.query_row(
                "SELECT COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0)
                 FROM ai_usage WHERE operation = 'plan'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
        })
        .unwrap();
    assert_eq!((input, output), (200, 20));
}

impl Harness {
    /// Un ejercicio sin preparar en la primera sección del plan.
    fn exercise_in(&self, learning_id: Uuid) -> Uuid {
        let section = self.app.learning(learning_id).unwrap().sections[0].id;
        ExerciseRepo::add_outlines(
            &self.store(),
            learning_id,
            Some(section),
            vec![OutlineDraft {
                title: "Suma".into(),
                goal: "g".into(),
                difficulty: Difficulty::Easy,
            }],
        )
        .unwrap()
        .remove(0)
        .id
    }
}

/// Regenerar el plan no borra sus ejercicios: quedan sin sección.
#[tokio::test(flavor = "multi_thread")]
async fn regenerate_plan_orphans_exercises() {
    let h = harness().await;
    let id = h.repo_plan(None);
    let exercise = h.exercise_in(id);
    script(&h.server, vec![plan_turn(6)]).await;

    let detail = h.app.regenerate_plan(id).await.unwrap();

    assert_eq!(detail.sections.len(), 6);
    assert_eq!(detail.exercises.len(), 1);
    assert_eq!(detail.exercises[0].id, exercise);
    assert_eq!(detail.exercises[0].section_id, None);
}

/// Volver a explorar tampoco: quedan sin sección.
#[tokio::test(flavor = "multi_thread")]
async fn reexplore_orphans_exercises() {
    let mut h = harness().await;
    let id = h.repo_plan(Some("notas"));
    let exercise = h.exercise_in(id);
    script(&h.server, vec![finish_turn("nuevas", 5)]).await;

    let op_id = h.app.reexplore_learning(id).unwrap();
    let op = h.finished(op_id).await;
    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);

    let detail = h.app.learning(id).unwrap();
    assert_eq!(detail.exercises.len(), 1);
    assert_eq!(detail.exercises[0].id, exercise);
    assert_eq!(detail.exercises[0].section_id, None);
}
