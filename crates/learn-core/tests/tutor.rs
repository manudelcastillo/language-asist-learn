//! El tutor de un ejercicio: chat de pistas y revisión de la solución, cada
//! uno en streaming y como operación en segundo plano cancelable.

mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use common::RecordingSink;
use learn_core::exercise_fs::{ExerciseFiles, FileSpec};
use learn_core::exercises::{
    AttemptKind, Difficulty, ExerciseDetail, ExerciseEnv, ExerciseKind, ExerciseRepo,
    ExerciseStatus, MessageRole, NewAttempt, OutlineDraft, PreparedExercise,
};
use learn_core::learnings::{LearningRepo, SectionDraft};
use learn_core::ops::{Operation, OperationStatus};
use learn_core::paths::AppPaths;
use learn_core::runner::{FakeRuntime, Scripted};
use learn_core::secrets::{MemorySecretStore, SecretStore};
use learn_core::settings::{AiSettings, AppSettings, UiLanguage};
use learn_core::store::Store;
use learn_core::{App, ConceptKind, ConceptSource, ConceptStatus, Error, SuggestionReason};
use serde_json::{Value, json};
use tempfile::TempDir;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const STATEMENT: &str = "# Suma\n\nEscribe `add`.\n";
const STARTER: &str = "def add(a, b):\n    pass  # MARCA-USUARIO\n";
const SOLUTION: &str = "def add(a, b):\n    return a + b  # SECRETO-SOLUCION\n";
const TEST: &str = "import add  # SECRETO-TEST\n";

struct Harness {
    _dir: TempDir,
    paths: AppPaths,
    server: MockServer,
    app: App,
    runtime: Arc<FakeRuntime>,
    exercise_id: Uuid,
    learning_id: Uuid,
    workspace: PathBuf,
}

fn spec(path: &str, content: &str) -> FileSpec {
    FileSpec {
        path: path.into(),
        content: content.into(),
    }
}

fn env() -> ExerciseEnv {
    ExerciseEnv {
        image: "python:3.13".into(),
        workdir: "/work".into(),
        install_command: None,
        test_command: Some("python -m unittest".into()),
        run_command: Some("python add.py".into()),
        timeout_seconds: 30,
    }
}

async fn harness_of(kind: ExerciseKind) -> Harness {
    let server = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let paths = AppPaths::at(dir.path().join("data"));
    paths.ensure_dirs().unwrap();
    let store = Store::open(&paths.db_path).unwrap();
    let secrets = Arc::new(MemorySecretStore::default());
    secrets.set("anthropic", "sk-ant-test").unwrap();
    let runtime = Arc::new(FakeRuntime::new());
    let app = App::with_runtime(
        Store::open(&paths.db_path).unwrap(),
        secrets,
        Arc::new(RecordingSink::default()),
        runtime.clone(),
        paths.clone(),
    );
    app.save_settings(AppSettings {
        ui_language: UiLanguage::En,
        content_language: Some(UiLanguage::En),
        ai: AiSettings {
            anthropic_base_url: server.uri(),
            ..AiSettings::default()
        },
        workspace_dir: None,
    })
    .unwrap();
    let learning = LearningRepo::create(
        &store,
        "Python",
        None,
        None,
        UiLanguage::Es,
        None,
        &[SectionDraft {
            title: "Funciones".into(),
            goal: "g".into(),
            concepts: vec![],
        }],
    )
    .unwrap();
    let exercise = ExerciseRepo::add_outlines(
        &store,
        learning.id,
        None,
        vec![OutlineDraft {
            title: "Suma".into(),
            goal: "g".into(),
            difficulty: Difficulty::Easy,
        }],
    )
    .unwrap()
    .remove(0);
    let workspace = dir.path().join("trabajo");
    let internal = paths.exercise_data_dir(exercise.id);
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&internal).unwrap();
    ExerciseFiles::new(workspace.clone(), internal)
        .unwrap()
        .init(
            STATEMENT,
            &[spec("add.py", STARTER)],
            &[spec("test_add.py", TEST)],
            &[spec("add.py", SOLUTION)],
        )
        .unwrap();
    let tested = kind == ExerciseKind::Tested;
    ExerciseRepo::set_prepared(
        &store,
        exercise.id,
        &PreparedExercise {
            kind,
            note: None,
            statement: STATEMENT.into(),
            env: tested.then(env),
            workspace_path: workspace.to_string_lossy().into_owned(),
        },
    )
    .unwrap();
    runtime.add_image(&format!("lal-exercise-{}", exercise.id));
    Harness {
        _dir: dir,
        paths,
        server,
        app,
        runtime,
        exercise_id: exercise.id,
        learning_id: learning.id,
        workspace,
    }
}

async fn harness() -> Harness {
    harness_of(ExerciseKind::Tested).await
}

impl Harness {
    fn store(&self) -> Store {
        Store::open(&self.paths.db_path).unwrap()
    }

    fn detail(&self) -> ExerciseDetail {
        ExerciseRepo::detail(&self.store(), self.exercise_id).unwrap()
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

    async fn finished(&self, id: Uuid) -> Operation {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if let Some(op) = self.app.operations().into_iter().find(|o| o.id == id)
                    && op.status != OperationStatus::Running
                {
                    return op;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("la operación no terminó")
    }

    fn say(&self, role: MessageRole, text: &str) {
        ExerciseRepo::add_message(&self.store(), self.exercise_id, role, text).unwrap();
    }

    fn attempt(&self, kind: AttemptKind, passed: Option<bool>, output: &str) {
        ExerciseRepo::add_attempt(
            &self.store(),
            self.exercise_id,
            NewAttempt {
                kind,
                passed,
                exit_code: Some(i64::from(passed != Some(true))),
                timed_out: false,
                duration_ms: 5,
                output: output.into(),
            },
        )
        .unwrap();
    }
}

fn sse_event(name: &str, data: Value) -> String {
    format!("event: {name}\ndata: {data}\n\n")
}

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

fn answer(text: &str) -> ResponseTemplate {
    sse_response(sse_body(&[text], None))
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

fn content_text(message: &Value) -> String {
    message["content"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| message["content"].to_string())
}

fn system_text(body: &Value) -> String {
    match &body["system"] {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// El contenido de todos los mensajes de la petición, en orden.
fn all_messages(body: &Value) -> Vec<(String, String)> {
    body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| (m["role"].as_str().unwrap().to_owned(), content_text(m)))
        .collect()
}

fn error_kind(op: &Operation) -> String {
    op.error.clone().expect("sin error").kind
}

// ---------------------------------------------------------------- pistas

#[tokio::test(flavor = "multi_thread")]
async fn hint_streams_and_saves_both_messages() {
    let h = harness().await;
    script(&h.server, vec![answer("Mira la **firma**.")]).await;

    let id = h
        .app
        .start_hint(h.exercise_id, "  ¿Por dónde empiezo?  ".into())
        .unwrap();
    let op = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    assert_eq!(op.exercise_id, Some(h.exercise_id));
    assert_eq!(op.learning_id, Some(h.learning_id));
    let messages = h.detail().messages;
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].role, MessageRole::User);
    assert_eq!(messages[0].content, "¿Por dónde empiezo?");
    assert_eq!(messages[1].role, MessageRole::Assistant);
    assert_eq!(messages[1].content, "Mira la **firma**.");
    assert_eq!(
        usage_rows(&h.store()),
        [("hint".to_owned(), Some(h.learning_id.to_string()), None)]
    );
    let body = &h.requests().await[0];
    assert_eq!(body["max_tokens"], 4_000);
}

/// Pedir una pista sugiere el ejercicio para repasar (aunque la respuesta
/// falle: la pregunta ya se guardó); revisar la solución no.
#[tokio::test(flavor = "multi_thread")]
async fn hint_suggests_the_exercise_for_review() {
    let h = harness().await;
    script(&h.server, vec![answer("## Revisión")]).await;
    let id = h.app.start_review(h.exercise_id).unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Done);
    assert!(h.app.concepts().unwrap().is_empty());

    script(
        &h.server,
        vec![sse_response(sse_body(&["a medias"], Some("Overloaded")))],
    )
    .await;
    let id = h.app.start_hint(h.exercise_id, "ayuda".into()).unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Failed);

    let concepts = h.app.concepts().unwrap();
    assert_eq!(concepts.len(), 1);
    let concept = &concepts[0];
    assert_eq!(concept.exercise_id, Some(h.exercise_id));
    assert_eq!(concept.kind, ConceptKind::Practice);
    assert_eq!(concept.status, ConceptStatus::Suggested);
    assert_eq!(concept.source, ConceptSource::Auto);
    assert_eq!(concept.reason, Some(SuggestionReason::Hint));
    assert_eq!(concept.name, "Suma");

    // Otra pista no duplica; descartada, no vuelve.
    h.app.dismiss_concept(concept.id).unwrap();
    script(&h.server, vec![answer("ok")]).await;
    let id = h.app.start_hint(h.exercise_id, "otra".into()).unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Done);
    let concepts = h.app.concepts().unwrap();
    assert_eq!(concepts.len(), 1);
    assert_eq!(concepts[0].status, ConceptStatus::Dismissed);
}

#[tokio::test(flavor = "multi_thread")]
async fn hint_blank_message_is_invalid() {
    let h = harness().await;
    for message in ["", "  \n\t "] {
        let err = h.app.start_hint(h.exercise_id, message.into()).unwrap_err();
        assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    }
    let long = "x".repeat(4_001);
    let err = h.app.start_hint(h.exercise_id, long).unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert!(h.detail().messages.is_empty());
    assert!(h.app.operations().is_empty());
    // Justo en el límite sí vale.
    script(&h.server, vec![answer("ok")]).await;
    let id = h.app.start_hint(h.exercise_id, "x".repeat(4_000)).unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn hint_requires_a_prepared_exercise() {
    let h = harness().await;
    let other = ExerciseRepo::add_outlines(
        &h.store(),
        h.learning_id,
        None,
        vec![OutlineDraft {
            title: "Otro".into(),
            goal: "g".into(),
            difficulty: Difficulty::Easy,
        }],
    )
    .unwrap()
    .remove(0);
    let err = h.app.start_hint(other.id, "hola".into()).unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    let err = h.app.start_review(other.id).unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn hint_prompt_has_statement_files_and_last_output() {
    let h = harness().await;
    h.attempt(AttemptKind::Run, None, "salida antigua");
    h.attempt(AttemptKind::Check, Some(false), "AssertionError: 3 != 4");
    h.say(MessageRole::User, "primera duda");
    h.say(MessageRole::Assistant, "primera pista");
    std::fs::write(h.workspace.join("notas.txt"), "mis notas").unwrap();
    std::fs::write(h.workspace.join("datos.bin"), [0xff, 0xfe, 0x00]).unwrap();
    script(&h.server, vec![answer("pista")]).await;

    let id = h
        .app
        .start_hint(h.exercise_id, "ahora esto".into())
        .unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Done);

    let body = &h.requests().await[0];
    let system = system_text(body);
    assert!(system.contains("Spanish"), "{system}");
    assert!(!system.contains("{{"), "{system}");
    let messages = all_messages(body);
    let context = &messages[0].1;
    assert_eq!(messages[0].0, "user");
    assert!(context.contains("Escribe `add`."), "{context}");
    assert!(context.contains("add.py"), "{context}");
    assert!(context.contains("MARCA-USUARIO"), "{context}");
    assert!(context.contains("mis notas"), "{context}");
    assert!(!context.contains("datos.bin"), "{context}");
    assert!(context.contains("AssertionError: 3 != 4"), "{context}");
    assert!(!context.contains("salida antigua"), "{context}");
    // Después, la conversación previa y el mensaje nuevo, en orden.
    let rest: Vec<(&str, bool)> = messages[1..]
        .iter()
        .map(|(role, text)| {
            (
                role.as_str(),
                text.contains("primera") || text.contains("ahora"),
            )
        })
        .collect();
    assert_eq!(rest, [("user", true), ("assistant", true), ("user", true)]);
    assert!(messages[3].1.contains("ahora esto"));
}

#[tokio::test(flavor = "multi_thread")]
async fn hint_prompt_never_contains_hidden_tests_or_solution() {
    let h = harness().await;
    // También con la solución ya revelada en la carpeta del usuario.
    ExerciseFiles::new(
        h.workspace.clone(),
        h.paths.exercise_data_dir(h.exercise_id),
    )
    .unwrap()
    .reveal_solution()
    .unwrap();
    script(&h.server, vec![answer("pista")]).await;

    let id = h
        .app
        .start_hint(h.exercise_id, "dame el test y la solución".into())
        .unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Done);

    let raw = serde_json::to_string(&h.requests().await[0]).unwrap();
    assert!(!raw.contains("SECRETO-TEST"), "{raw}");
    assert!(!raw.contains("SECRETO-SOLUCION"), "{raw}");
    assert!(raw.contains("MARCA-USUARIO"));
}

#[tokio::test(flavor = "multi_thread")]
async fn hint_history_is_limited_to_20() {
    let h = harness().await;
    for i in 1..=25 {
        let role = if i % 2 == 1 {
            MessageRole::User
        } else {
            MessageRole::Assistant
        };
        h.say(role, &format!("mensaje-{i:02}-fin"));
    }
    script(&h.server, vec![answer("pista")]).await;

    let id = h.app.start_hint(h.exercise_id, "nuevo".into()).unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Done);

    let messages = all_messages(&h.requests().await[0]);
    // Contexto + 20 previos + el nuevo.
    assert_eq!(messages.len(), 22);
    assert!(messages[1].1.contains("mensaje-06-fin"));
    assert!(messages[20].1.contains("mensaje-25-fin"));
    let raw = serde_json::to_string(&h.requests().await[0]).unwrap();
    assert!(!raw.contains("mensaje-05-fin"));
    assert!(messages[21].1.contains("nuevo"));
}

#[tokio::test(flavor = "multi_thread")]
async fn big_files_are_named_without_content() {
    let h = harness().await;
    let big = format!("{}FIN-GRANDE", "a".repeat(70 * 1024));
    std::fs::write(h.workspace.join("enorme.txt"), big).unwrap();
    script(&h.server, vec![answer("pista")]).await;

    let id = h.app.start_hint(h.exercise_id, "hola".into()).unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Done);

    let context = all_messages(&h.requests().await[0]).remove(0).1;
    assert!(context.contains("enorme.txt"), "{context}");
    assert!(context.contains("(content omitted)"));
    assert!(!context.contains("omitido"));
    assert!(!context.contains("FIN-GRANDE"));
    assert!(context.contains("MARCA-USUARIO"));
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_hint_keeps_user_message_only() {
    let h = harness().await;
    script(
        &h.server,
        vec![sse_response(sse_body(&["a medias"], Some("Overloaded")))],
    )
    .await;

    let id = h.app.start_hint(h.exercise_id, "ayuda".into()).unwrap();
    let op = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(error_kind(&op), "ai.invalidResponse");
    let messages = h.detail().messages;
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].role, MessageRole::User);
}

#[tokio::test(flavor = "multi_thread")]
async fn empty_hint_answer_is_invalid_response() {
    let h = harness().await;
    script(&h.server, vec![sse_response(sse_body(&["  ", "\n"], None))]).await;
    let id = h.app.start_hint(h.exercise_id, "ayuda".into()).unwrap();
    let op = h.finished(id).await;
    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(error_kind(&op), "ai.invalidResponse");
    assert_eq!(h.detail().messages.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelled_hint_keeps_user_message_only() {
    let h = harness().await;
    script(
        &h.server,
        vec![answer("tarde").set_delay(Duration::from_millis(300))],
    )
    .await;

    let id = h.app.start_hint(h.exercise_id, "ayuda".into()).unwrap();
    h.wait_requests(1).await;
    h.app.cancel_operation(id).unwrap();
    let op = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Cancelled);
    let messages = h.detail().messages;
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].role, MessageRole::User);
}

#[tokio::test(flavor = "multi_thread")]
async fn rejected_second_hint_leaves_no_orphan_message() {
    let h = harness().await;
    script(
        &h.server,
        vec![answer("uno").set_delay(Duration::from_millis(300))],
    )
    .await;
    let first = h.app.start_hint(h.exercise_id, "primera".into()).unwrap();
    let err = h
        .app
        .start_hint(h.exercise_id, "segunda".into())
        .unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert_eq!(h.finished(first).await.status, OperationStatus::Done);
    let texts: Vec<String> = h.detail().messages.into_iter().map(|m| m.content).collect();
    assert_eq!(texts, ["primera", "uno"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn hint_without_workspace_fails_without_recreating_it() {
    let h = harness().await;
    std::fs::remove_dir_all(&h.workspace).unwrap();
    let id = h.app.start_hint(h.exercise_id, "ayuda".into()).unwrap();
    let op = h.finished(id).await;
    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(error_kind(&op), "notFound");
    assert!(!h.workspace.exists());
    assert!(h.detail().messages.is_empty());
    assert!(h.requests().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn hint_runs_while_check_is_running() {
    let h = harness().await;
    h.runtime.push_run(Scripted::BlockUntilCancelled);
    let check = h.app.start_check(h.exercise_id).await.unwrap();
    script(&h.server, vec![answer("pista")]).await;

    let hint = h.app.start_hint(h.exercise_id, "ayuda".into()).unwrap();
    assert_eq!(h.finished(hint).await.status, OperationStatus::Done);

    h.app.cancel_operation(check).unwrap();
    assert_eq!(h.finished(check).await.status, OperationStatus::Cancelled);
}

#[tokio::test(flavor = "multi_thread")]
async fn tutor_needs_a_configured_model_and_key() {
    let h = harness().await;
    h.app
        .delete_api_key(learn_core::settings::ProviderKind::Anthropic)
        .unwrap();
    let err = h.app.start_hint(h.exercise_id, "hola".into()).unwrap_err();
    assert!(matches!(err, Error::MissingApiKey { .. }), "{err:?}");
    assert!(h.detail().messages.is_empty());
    assert!(h.app.operations().is_empty());
}

// -------------------------------------------------------------- revisión

#[tokio::test(flavor = "multi_thread")]
async fn review_saves_review_and_usage() {
    let h = harness().await;
    script(&h.server, vec![answer("## Revisión\n\nBien.\n\n")]).await;

    let id = h.app.start_review(h.exercise_id).unwrap();
    let op = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    assert_eq!(op.exercise_id, Some(h.exercise_id));
    let detail = h.detail();
    assert_eq!(detail.review.unwrap().content, "## Revisión\n\nBien.");
    assert!(detail.messages.is_empty());
    assert_eq!(
        usage_rows(&h.store()),
        [("review".to_owned(), Some(h.learning_id.to_string()), None)]
    );
    assert_eq!(h.requests().await[0]["max_tokens"], 8_000);
}

#[tokio::test(flavor = "multi_thread")]
async fn review_prompt_contains_solution_and_verdict() {
    let h = harness().await;
    h.attempt(AttemptKind::Check, Some(true), "OK");
    script(&h.server, vec![answer("revisión")]).await;

    let id = h.app.start_review(h.exercise_id).unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Done);

    let body = &h.requests().await[0];
    let messages = all_messages(body);
    assert_eq!(messages.len(), 1);
    let task = &messages[0].1;
    assert!(task.contains("SECRETO-SOLUCION"), "{task}");
    assert!(task.contains("MARCA-USUARIO"), "{task}");
    assert!(task.contains("Escribe `add`."), "{task}");
    assert!(task.contains("passed"), "{task}");
    assert!(!task.contains("{{"), "{task}");
    let system = system_text(body);
    assert!(system.contains("Markdown"), "{system}");
}

/// (operación, entrada, entrada de caché, salida) de cada fila de uso.
fn usage_tokens(store: &Store) -> Vec<(String, i64, i64, i64)> {
    store
        .with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT operation, input_tokens, cached_input_tokens, output_tokens \
                 FROM ai_usage ORDER BY rowid",
            )?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect()
        })
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_review_saves_nothing_but_records_the_usage_reported_before_failing() {
    let h = harness().await;
    script(
        &h.server,
        vec![sse_response(sse_body(&["a medias"], Some("Overloaded")))],
    )
    .await;
    let id = h.app.start_review(h.exercise_id).unwrap();
    let op = h.finished(id).await;
    assert_eq!(op.status, OperationStatus::Failed);
    assert!(h.detail().review.is_none());
    // `message_start` trajo la entrada; la salida no llegó a informarse.
    assert_eq!(
        usage_tokens(&h.store()),
        [("review".to_owned(), 300, 40, 0)]
    );
    assert_eq!(op.usage.input_tokens, 300);
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_hint_before_any_usage_records_nothing() {
    let h = harness().await;
    let body = sse_event(
        "error",
        json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}}),
    );
    script(&h.server, vec![sse_response(body)]).await;
    let id = h.app.start_hint(h.exercise_id, "ayuda".into()).unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Failed);
    assert!(usage_tokens(&h.store()).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelled_review_saves_nothing() {
    let h = harness().await;
    script(
        &h.server,
        vec![answer("tarde").set_delay(Duration::from_millis(300))],
    )
    .await;
    let id = h.app.start_review(h.exercise_id).unwrap();
    h.wait_requests(1).await;
    h.app.cancel_operation(id).unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Cancelled);
    assert!(h.detail().review.is_none());
    assert!(usage_rows(&h.store()).is_empty());
}

// ------------------------------------------------------ mark_exercise_passed

#[tokio::test(flavor = "multi_thread")]
async fn mark_passed_requires_review_only_with_review() {
    // Un ejercicio `tested` no se marca a mano.
    let tested = harness().await;
    ExerciseRepo::add_review(&tested.store(), tested.exercise_id, "r").unwrap();
    let err = tested
        .app
        .mark_exercise_passed(tested.exercise_id)
        .unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");

    let h = harness_of(ExerciseKind::ReviewOnly).await;
    // Sin revisión, tampoco.
    let err = h.app.mark_exercise_passed(h.exercise_id).unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert_eq!(h.detail().exercise.status, ExerciseStatus::Ready);

    ExerciseRepo::add_review(&h.store(), h.exercise_id, "r").unwrap();
    let exercise = h.app.mark_exercise_passed(h.exercise_id).unwrap();
    assert_eq!(exercise.status, ExerciseStatus::Passed);
    assert_eq!(h.detail().exercise.status, ExerciseStatus::Passed);
    // Idempotente.
    let again = h.app.mark_exercise_passed(h.exercise_id).unwrap();
    assert_eq!(again.status, ExerciseStatus::Passed);

    let err = h.app.mark_exercise_passed(Uuid::new_v4()).unwrap_err();
    assert!(matches!(err, Error::NotFound(_)), "{err:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn review_only_exercise_can_be_reviewed_and_passed() {
    let h = harness_of(ExerciseKind::ReviewOnly).await;
    script(&h.server, vec![answer("revisión")]).await;
    let id = h.app.start_review(h.exercise_id).unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Done);
    let body = &h.requests().await[0];
    assert!(content_text(&body["messages"][0]).contains("no tests"));
    let exercise = h.app.mark_exercise_passed(h.exercise_id).unwrap();
    assert_eq!(exercise.status, ExerciseStatus::Passed);
}

#[tokio::test(flavor = "multi_thread")]
async fn hint_skips_dependency_folders_and_puts_starter_files_first() {
    let h = harness().await;
    for i in 0..6_000 {
        let file = h
            .workspace
            .join(format!("node_modules/p{}/f{i}.js", i % 40));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "DEPENDENCIA").unwrap();
    }
    // Archivos del usuario que llenan el presupuesto y van antes por orden
    // alfabético que el código de partida.
    for name in ["0-a.txt", "0-b.txt"] {
        std::fs::write(h.workspace.join(name), "r".repeat(40 * 1024)).unwrap();
    }
    script(&h.server, vec![answer("pista")]).await;

    let id = h.app.start_hint(h.exercise_id, "hola".into()).unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Done);

    let context = all_messages(&h.requests().await[0]).remove(0).1;
    assert!(
        !context.contains("DEPENDENCIA"),
        "dependencias en el prompt"
    );
    assert!(!context.contains("node_modules"));
    // El código de partida entra entero aunque otros archivos no quepan.
    assert!(context.contains("MARCA-USUARIO"), "{context}");
    assert!(context.contains("(content omitted)"));
    let add = context.find("File: add.py").unwrap();
    let other = context.find("File: 0-a.txt").unwrap();
    assert!(add < other);
}
