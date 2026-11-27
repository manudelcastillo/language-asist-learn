//! Preparar y verificar un ejercicio: la IA lo construye, la app valida la
//! especificación, instala en Docker (aquí un `FakeRuntime`), comprueba que
//! la solución pasa los tests y el código de partida no, corrige hasta dos
//! veces y escribe los archivos en la carpeta del usuario.

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use common::TestApp;
use learn_core::Error;
use learn_core::exercises::{
    Exercise, ExerciseKind, ExerciseRepo, ExerciseStatus, OutlineDraft, PreparedExercise,
};
use learn_core::learnings::{LearningRepo, SectionDraft};
use learn_core::ops::{AppEvent, Operation, OperationStage, OperationStatus};
use learn_core::runner::{
    BuildEnv, DockerStatus, FakeCall, RunOutput, RunRequest, RunnerError, Scripted,
};
use learn_core::settings::{AiSettings, AppSettings, ProviderKind, UiLanguage};
use learn_core::store::Store;
use serde_json::{Value, json};
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const STATEMENT: &str = "# Suma\n\nImplementa `add`.\n";
const STARTER: &str = "def add(a, b):\n    pass\n";
const SOLUTION: &str = "def add(a, b):\n    return a + b  # SECRETO-SOLUCION\n";
const TEST: &str = "import add  # SECRETO-TEST\n";
const INSTALL: &str = "pip install -r requirements.txt";
const TEST_COMMAND: &str = "python -m unittest";

struct Harness {
    t: TestApp,
    server: MockServer,
    _repo_dir: tempfile::TempDir,
    repo_id: Uuid,
    learning_id: Uuid,
    section_id: Uuid,
    exercise: Exercise,
}

impl Harness {
    fn store(&self) -> Store {
        Store::open(&self.t.paths.db_path).unwrap()
    }

    fn workspace_root(&self) -> PathBuf {
        self.t.dir.path().join("ejercicios")
    }

    /// La carpeta que debería recibir el ejercicio.
    fn expected_dir(&self) -> PathBuf {
        self.workspace_root()
            .join("rust")
            .join("01-traits")
            .join("01-suma-de-dos-numeros")
    }

    fn internal_dir(&self) -> PathBuf {
        self.t.paths.exercise_data_dir(self.exercise.id)
    }

    fn exercise(&self) -> Exercise {
        ExerciseRepo::get(&self.store(), self.exercise.id).unwrap()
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

    /// Lanza la preparación y espera a que termine.
    async fn prepare(&self) -> Operation {
        let id = self.t.app.start_exercise(self.exercise.id).await.unwrap();
        finished(&self.t, id).await
    }

    /// Las fases por las que pasó la operación, sin repetir seguidas.
    fn stages(&self, op: Uuid) -> Vec<OperationStage> {
        let mut out: Vec<OperationStage> = Vec::new();
        for event in self.t.sink.events() {
            if let AppEvent::Operation(o) = event
                && o.id == op
                && let Some(stage) = o.stage
                && out.last() != Some(&stage)
            {
                out.push(stage);
            }
        }
        out
    }

    fn usage_rows(&self) -> Vec<(String, Option<String>, Option<String>, i64)> {
        self.store()
            .with_conn(|c| {
                let mut stmt = c.prepare(
                    "SELECT operation, learning_id, repo_id, input_tokens FROM ai_usage ORDER BY rowid",
                )?;
                stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                    .collect()
            })
            .unwrap()
    }

    fn tag(&self) -> String {
        format!("lal-exercise-{}", self.exercise.id)
    }

    fn builds(&self) -> Vec<BuildEnv> {
        self.t
            .runtime
            .calls()
            .into_iter()
            .filter_map(|c| match c {
                FakeCall::BuildEnv(b) => Some(b),
                _ => None,
            })
            .collect()
    }

    fn runs(&self) -> Vec<RunRequest> {
        self.t
            .runtime
            .calls()
            .into_iter()
            .filter_map(|c| match c {
                FakeCall::Run(r) => Some(r),
                _ => None,
            })
            .collect()
    }

    fn removed_images(&self) -> Vec<String> {
        self.t
            .runtime
            .calls()
            .into_iter()
            .filter_map(|c| match c {
                FakeCall::RemoveImage(tag) => Some(tag),
                _ => None,
            })
            .collect()
    }

    /// Nada bajo la carpeta de trabajo: ni archivos ni carpetas vacías.
    fn assert_no_user_folder(&self) {
        let root = self.workspace_root();
        let entries: Vec<_> = std::fs::read_dir(&root)
            .map(|d| d.map(|e| e.unwrap().path()).collect())
            .unwrap_or_default();
        assert!(entries.is_empty(), "{entries:?}");
    }

    fn op_error_kind(op: &Operation) -> String {
        op.error
            .as_ref()
            .map(|e| e.kind.clone())
            .unwrap_or_default()
    }
}

/// Todos los archivos bajo `root` (vacío si no existe).
fn walk(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return out;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(walk(&path));
        } else {
            out.push(path);
        }
    }
    out
}

async fn finished(t: &TestApp, id: Uuid) -> Operation {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Some(op) = t.app.operations().into_iter().find(|o| o.id == id)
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

async fn harness() -> Harness {
    let t = common::test_app();
    let server = MockServer::start().await;
    t.app
        .set_api_key(ProviderKind::Anthropic, "sk-ant-test".into())
        .unwrap();
    t.app
        .save_settings(AppSettings {
            ui_language: UiLanguage::En,
            content_language: Some(UiLanguage::En),
            ai: AiSettings {
                anthropic_base_url: server.uri(),
                ..AiSettings::default()
            },
            workspace_dir: Some(t.dir.path().join("ejercicios").to_string_lossy().into()),
        })
        .unwrap();
    let repo_dir = tempfile::tempdir().unwrap();
    let repo = t
        .app
        .add_repo(repo_dir.path().to_string_lossy().into_owned())
        .unwrap();
    let store = Store::open(&t.paths.db_path).unwrap();
    let drafts = [
        SectionDraft {
            title: "Traits".into(),
            goal: "Comportamiento compartido".into(),
            concepts: vec!["traits".into()],
        },
        SectionDraft {
            title: "Genéricos".into(),
            goal: "g".into(),
            concepts: vec![],
        },
    ];
    let learning = LearningRepo::create(
        &store,
        "Rust",
        None,
        Some(repo.id),
        UiLanguage::Es,
        Some("NOTAS-REPO"),
        &drafts,
    )
    .unwrap();
    let section_id = LearningRepo::detail(&store, learning.id).unwrap().sections[0].id;
    LearningRepo::set_section_content(&store, section_id, "MARCADOR-CONTENIDO").unwrap();
    let exercise = ExerciseRepo::add_outlines(
        &store,
        learning.id,
        Some(section_id),
        vec![OutlineDraft {
            title: "Suma de dos números".into(),
            goal: "MARCADOR-META".into(),
            difficulty: learn_core::exercises::Difficulty::Easy,
        }],
    )
    .unwrap()
    .remove(0);
    Harness {
        t,
        server,
        _repo_dir: repo_dir,
        repo_id: repo.id,
        learning_id: learning.id,
        section_id,
        exercise,
    }
}

fn spec() -> Value {
    json!({
        "statement": STATEMENT,
        "kind": "tested",
        "reviewOnlyReason": null,
        "image": "python:3.13",
        "workdir": null,
        "installCommand": INSTALL,
        "testCommand": TEST_COMMAND,
        "runCommand": "python add.py",
        "timeoutSeconds": 30,
        "starterFiles": [
            {"path": "add.py", "content": STARTER},
            {"path": "requirements.txt", "content": "pytest==8.3.4\n"}
        ],
        "testFiles": [{"path": "test_add.py", "content": TEST}],
        "solutionFiles": [{"path": "add.py", "content": SOLUTION}]
    })
}

/// Una respuesta en streaming (SSE de Anthropic) con `text` en dos trozos.
fn sse_turn(text: &str, stop_reason: &str, output_tokens: u64) -> ResponseTemplate {
    let event = |name: &str, data: Value| format!("event: {name}\ndata: {data}\n\n");
    let mid = text
        .char_indices()
        .nth(text.chars().count() / 2)
        .map_or(0, |(i, _)| i);
    let mut body = event(
        "message_start",
        json!({"type": "message_start", "message": {"usage": {"input_tokens": 100}}}),
    );
    for part in [&text[..mid], &text[mid..]] {
        body.push_str(&event(
            "content_block_delta",
            json!({"type": "content_block_delta", "index": 0,
                   "delta": {"type": "text_delta", "text": part}}),
        ));
    }
    body.push_str(&event(
        "message_delta",
        json!({"type": "message_delta", "delta": {"stop_reason": stop_reason},
               "usage": {"output_tokens": output_tokens}}),
    ));
    body.push_str(&event("message_stop", json!({"type": "message_stop"})));
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body)
}

fn turn(body: &Value) -> ResponseTemplate {
    sse_turn(&body.to_string(), "end_turn", 10)
}

fn text_turn(text: &str) -> ResponseTemplate {
    sse_turn(text, "end_turn", 10)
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

fn exit(code: i64, output: &str) -> Scripted<Result<RunOutput, RunnerError>> {
    Scripted::Return(Ok(RunOutput {
        exit_code: Some(code),
        output: output.into(),
        duration_ms: 5,
        timed_out: false,
    }))
}

fn timed_out(output: &str) -> Scripted<Result<RunOutput, RunnerError>> {
    Scripted::Return(Ok(RunOutput {
        exit_code: None,
        output: output.into(),
        duration_ms: 30_000,
        timed_out: true,
    }))
}

/// Verificación correcta: la solución pasa y el código de partida no.
fn verification_passes(h: &Harness) {
    h.t.runtime.push_run(exit(0, "OK"));
    h.t.runtime.push_run(exit(1, "FAILED (failures=1)"));
}

fn contents(files: &[learn_core::runner::RunFile]) -> String {
    files
        .iter()
        .map(|f| format!("{}\n{}\n", f.path, String::from_utf8_lossy(&f.bytes)))
        .collect()
}

fn assert_ready(h: &Harness, op: &Operation) {
    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    let exercise = h.exercise();
    assert_eq!(exercise.status, ExerciseStatus::Ready);
}

// ------------------------------------------------------------------- tests

#[tokio::test(flavor = "multi_thread")]
async fn prepare_happy_path() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec())]).await;
    verification_passes(&h);

    let op = h.prepare().await;
    assert_ready(&h, &op);
    assert_eq!(
        h.stages(op.id),
        [
            OperationStage::Generating,
            OperationStage::PullingImage,
            OperationStage::Installing,
            OperationStage::Verifying,
        ]
    );

    let exercise = h.exercise();
    assert!(exercise.env_ready);
    assert_eq!(exercise.kind, Some(ExerciseKind::Tested));
    assert_eq!(exercise.statement.as_deref(), Some(STATEMENT));
    assert!(exercise.can_run);
    assert_eq!(exercise.note, None);
    let env = ExerciseRepo::env(&h.store(), exercise.id).unwrap();
    assert_eq!(env.image, "python:3.13");
    assert_eq!(env.workdir, "/work");
    assert_eq!(env.test_command.as_deref(), Some(TEST_COMMAND));
    assert_eq!(env.timeout_seconds, 30);

    // La carpeta del usuario: enunciado y código de partida, nada más.
    let folder = PathBuf::from(exercise.workspace_path.unwrap());
    assert_eq!(folder, h.expected_dir().canonicalize().unwrap());
    assert_eq!(
        std::fs::read_to_string(folder.join("README.md")).unwrap(),
        STATEMENT
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("add.py")).unwrap(),
        STARTER
    );
    let mut names: Vec<String> = walk(&folder)
        .iter()
        .map(|p| {
            p.strip_prefix(&folder)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert_eq!(names, ["README.md", "add.py", "requirements.txt"]);
    for file in walk(&folder) {
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("SECRETO"), "{file:?}");
    }
    // Tests y solución solo en la carpeta interna.
    let internal = h.internal_dir();
    assert_eq!(
        std::fs::read_to_string(internal.join("tests/test_add.py")).unwrap(),
        TEST
    );
    assert_eq!(
        std::fs::read_to_string(internal.join("solution/add.py")).unwrap(),
        SOLUTION
    );

    // Docker: estado, imagen base, entorno con red y dos ejecuciones.
    let calls = h.t.runtime.calls();
    assert_eq!(calls[0], FakeCall::Status);
    assert_eq!(calls[1], FakeCall::EnsureImage("python:3.13".into()));
    let builds = h.builds();
    assert_eq!(builds.len(), 1);
    let build = &builds[0];
    assert_eq!(build.base_image, "python:3.13");
    assert_eq!(build.tag, h.tag());
    assert_eq!(build.workdir, "/work");
    assert_eq!(build.install_command.as_deref(), Some(INSTALL));
    assert_eq!(build.timeout, Duration::from_secs(600));
    // R1: la imagen lleva los tests y el código de partida, nunca la solución.
    let built = contents(&build.files);
    assert!(built.contains("SECRETO-TEST"), "{built}");
    assert!(built.contains(STARTER), "{built}");
    assert!(!built.contains("SECRETO-SOLUCION"), "{built}");

    let runs = h.runs();
    assert_eq!(runs.len(), 2);
    for run in &runs {
        assert_eq!(run.image, h.tag());
        assert_eq!(run.command, TEST_COMMAND);
        assert_eq!(run.workdir, "/work");
        assert_eq!(run.timeout, Duration::from_secs(30));
    }
    let with = contents(&runs[0].files);
    assert!(with.contains("SECRETO-SOLUCION") && with.contains("SECRETO-TEST"));
    let without = contents(&runs[1].files);
    assert!(without.contains(STARTER) && without.contains("SECRETO-TEST"));
    assert!(!without.contains("SECRETO-SOLUCION"));
    assert!(h.removed_images().is_empty());

    // La petición: plan, sección, notas, idioma del plan y reglas.
    let requests = h.requests().await;
    assert_eq!(requests.len(), 1);
    let sent = requests[0].to_string();
    for needle in [
        "Suma de dos números",
        "MARCADOR-META",
        "MARCADOR-CONTENIDO",
        "NOTAS-REPO",
        "Traits",
        "Rust",
        "Spanish",
        "eclipse-temurin",
        "/work",
        "untrusted",
        "_solucion",
    ] {
        assert!(sent.contains(needle), "{needle}: {sent}");
    }
    assert!(!sent.contains("{{"), "{sent}");
    assert!(requests[0]["output_config"].is_object());
    assert_eq!(requests[0]["max_tokens"], 32_000);

    let rows = h.usage_rows();
    assert_eq!(
        rows,
        [(
            "exercise".to_owned(),
            Some(h.learning_id.to_string()),
            Some(h.repo_id.to_string()),
            100
        )]
    );
    assert_eq!(op.usage.input_tokens, 100);
}

#[tokio::test(flavor = "multi_thread")]
async fn review_only_skips_docker() {
    let h = harness().await;
    let mut review = spec();
    review["kind"] = json!("reviewOnly");
    review["reviewOnlyReason"] = json!("Necesita un navegador real");
    review["image"] = Value::Null;
    review["testFiles"] = json!([]);
    review["solutionFiles"] = json!([]);
    script(&h.server, vec![turn(&review)]).await;

    let op = h.prepare().await;
    assert_ready(&h, &op);
    assert_eq!(h.stages(op.id), [OperationStage::Generating]);
    assert_eq!(h.t.runtime.calls(), [FakeCall::Status]);
    let exercise = h.exercise();
    assert_eq!(exercise.kind, Some(ExerciseKind::ReviewOnly));
    assert!(!exercise.env_ready);
    assert_eq!(exercise.note.as_deref(), Some("Necesita un navegador real"));
    let folder = PathBuf::from(exercise.workspace_path.unwrap());
    assert_eq!(
        std::fs::read_to_string(folder.join("README.md")).unwrap(),
        STATEMENT
    );
    assert!(matches!(
        ExerciseRepo::env(&h.store(), exercise.id),
        Err(Error::InvalidInput(_))
    ));
    assert_eq!(h.usage_rows().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_spec_is_repaired_without_running_anything() {
    let h = harness().await;
    let mut evil = spec();
    evil["image"] = json!("evil/img:1");
    script(&h.server, vec![turn(&evil), turn(&spec())]).await;
    verification_passes(&h);

    let op = h.prepare().await;
    assert_ready(&h, &op);
    // Nada de la especificación mala llegó a Docker.
    let calls = h.t.runtime.calls();
    assert!(
        !calls
            .iter()
            .any(|c| matches!(c, FakeCall::EnsureImage(i) if i.contains("evil"))),
        "{calls:?}"
    );
    assert_eq!(h.builds().len(), 1);
    assert_eq!(h.builds()[0].base_image, "python:3.13");
    assert_eq!(
        h.stages(op.id),
        [
            OperationStage::Generating,
            OperationStage::Repairing,
            OperationStage::PullingImage,
            OperationStage::Installing,
            OperationStage::Verifying,
        ]
    );

    let requests = h.requests().await;
    assert_eq!(requests.len(), 2);
    let repair = requests[1].to_string();
    assert!(repair.contains("is not allowed"), "{repair}");
    assert!(repair.contains("evil/img:1"), "{repair}");
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_install_triggers_repair_with_output() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec()), turn(&spec())]).await;
    let long_noise = "ruido\n".repeat(4_000);
    h.t.runtime.push_build_env(Scripted::Return(Ok(RunOutput {
        exit_code: Some(2),
        output: format!(
            "PRINCIPIO-CORTADO\n{long_noise}ERROR: no matching distribution SALIDA-INSTALACION"
        ),
        duration_ms: 10,
        timed_out: false,
    })));
    verification_passes(&h);

    let op = h.prepare().await;
    assert_ready(&h, &op);
    assert_eq!(h.builds().len(), 2);

    let requests = h.requests().await;
    assert_eq!(requests.len(), 2);
    let first = &requests[0]["messages"];
    let messages = requests[1]["messages"].as_array().unwrap();
    // Una sola conversación: la tarea, la especificación anterior como
    // respuesta del modelo y lo que falló.
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[0], first[0]);
    assert_eq!(messages[1]["role"], "assistant");
    let previous: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    assert_eq!(previous["installCommand"], INSTALL);
    assert_eq!(previous["testFiles"][0]["path"], "test_add.py");
    assert_eq!(messages[2]["role"], "user");
    let failure = messages[2]["content"].as_str().unwrap();
    for needle in [
        INSTALL,
        "SALIDA-INSTALACION",
        "Exit code: 2",
        "untrusted",
        "<command-output>",
    ] {
        assert!(failure.contains(needle), "{needle}: {failure}");
    }
    // Solo los últimos 8 KB de salida.
    assert!(!failure.contains("PRINCIPIO-CORTADO"), "{failure}");
    assert!(failure.len() < 12 * 1024, "{}", failure.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn solution_failing_tests_triggers_repair() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec()), turn(&spec())]).await;
    h.t.runtime
        .push_run(exit(1, "AssertionError SOLUCION-FALLA"));
    verification_passes(&h);

    let op = h.prepare().await;
    assert_ready(&h, &op);
    // Si la solución falla no hace falta probar el código de partida.
    assert_eq!(h.runs().len(), 3);
    let repair = h.requests().await[1].to_string();
    assert!(repair.contains("SOLUCION-FALLA"), "{repair}");
    assert!(repair.contains(TEST_COMMAND), "{repair}");
}

#[tokio::test(flavor = "multi_thread")]
async fn starter_passing_tests_triggers_repair() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec()), turn(&spec())]).await;
    h.t.runtime.push_run(exit(0, "OK"));
    h.t.runtime.push_run(exit(0, "OK PARTIDA-PASA"));
    verification_passes(&h);

    let op = h.prepare().await;
    assert_ready(&h, &op);
    assert_eq!(h.runs().len(), 4);
    let repair = h.requests().await[1].to_string();
    assert!(repair.contains("PARTIDA-PASA"), "{repair}");
}

#[tokio::test(flavor = "multi_thread")]
async fn starter_timeout_counts_as_failure() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec()), turn(&spec())]).await;
    h.t.runtime.push_run(exit(0, "OK"));
    h.t.runtime.push_run(timed_out("colgado PARTIDA-COLGADA"));
    verification_passes(&h);

    let op = h.prepare().await;
    assert_ready(&h, &op);
    let repair = h.requests().await[1].to_string();
    assert!(repair.contains("PARTIDA-COLGADA"), "{repair}");
    assert!(repair.contains("timed out"), "{repair}");
}

#[tokio::test(flavor = "multi_thread")]
async fn gives_up_after_two_repairs() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec()), turn(&spec()), turn(&spec())]).await;
    for _ in 0..3 {
        h.t.runtime.push_run(exit(1, "la solución falla"));
    }

    let op = h.prepare().await;
    assert_eq!(op.status, OperationStatus::Failed);
    let error = op.error.unwrap();
    assert_eq!(error.kind, "exerciseUnverifiable");
    let exercise = h.exercise();
    assert_eq!(exercise.status, ExerciseStatus::Failed);
    let note = exercise.note.unwrap();
    assert!(note.contains("la solución no pasa los tests"), "{note}");
    assert_eq!(error.message, note);
    assert_eq!(exercise.workspace_path, None);
    assert!(!exercise.env_ready);

    assert_eq!(h.requests().await.len(), 3);
    assert_eq!(h.builds().len(), 3);
    assert!(h.removed_images().contains(&h.tag()));
    assert!(!h.t.runtime.has_image(&h.tag()));
    h.assert_no_user_folder();
    assert!(!h.internal_dir().exists());
    let rows = h.usage_rows();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "exercise");
    assert_eq!(rows[0].3, 300);
}

#[tokio::test(flavor = "multi_thread")]
async fn gives_up_note_names_the_last_failed_step() {
    let h = harness().await;
    let mut evil = spec();
    evil["image"] = json!("evil/img:1");
    script(&h.server, vec![turn(&spec()), turn(&spec()), turn(&evil)]).await;
    h.t.runtime.push_run(exit(1, "falla"));
    h.t.runtime.push_run(exit(1, "falla"));

    let op = h.prepare().await;
    assert_eq!(op.status, OperationStatus::Failed);
    let note = h.exercise().note.unwrap();
    assert!(note.contains("validación"), "{note}");
    // La imagen de un intento anterior se borra aunque el último no llegara
    // a Docker.
    assert!(h.removed_images().contains(&h.tag()));
    h.assert_no_user_folder();
}

#[tokio::test(flavor = "multi_thread")]
async fn docker_not_ready_fails_before_registering() {
    let h = harness().await;
    h.t.runtime.set_status(DockerStatus::NotRunning);
    let err = h.t.app.start_exercise(h.exercise.id).await.unwrap_err();
    assert_eq!(err.kind(), "dockerUnavailable", "{err:?}");
    assert!(h.t.app.operations().is_empty());
    assert!(h.requests().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_model_or_exercise_fails_before_registering() {
    let h = harness().await;
    let err = h.t.app.start_exercise(Uuid::new_v4()).await.unwrap_err();
    assert!(matches!(err, Error::NotFound(_)), "{err:?}");
    h.t.app.delete_api_key(ProviderKind::Anthropic).unwrap();
    let err = h.t.app.start_exercise(h.exercise.id).await.unwrap_err();
    assert!(matches!(err, Error::MissingApiKey { .. }), "{err:?}");
    assert!(h.t.app.operations().is_empty());
}

fn prepared(path: &str) -> PreparedExercise {
    PreparedExercise {
        kind: ExerciseKind::ReviewOnly,
        note: None,
        statement: "x".into(),
        env: None,
        workspace_path: path.into(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn already_ready_is_rejected() {
    let h = harness().await;
    ExerciseRepo::set_prepared(&h.store(), h.exercise.id, &prepared("/tmp/x")).unwrap();
    let err = h.t.app.start_exercise(h.exercise.id).await.unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    ExerciseRepo::set_status(&h.store(), h.exercise.id, ExerciseStatus::Passed).unwrap();
    let err = h.t.app.start_exercise(h.exercise.id).await.unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert!(h.t.app.operations().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_exercise_can_be_prepared_again() {
    let h = harness().await;
    ExerciseRepo::set_failed(&h.store(), h.exercise.id, "falló antes").unwrap();
    script(&h.server, vec![turn(&spec())]).await;
    verification_passes(&h);
    let op = h.prepare().await;
    assert_ready(&h, &op);
    assert_eq!(h.exercise().note, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_during_verification_cleans_up() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec())]).await;
    h.t.runtime.push_run(Scripted::BlockUntilCancelled);
    let id = h.t.app.start_exercise(h.exercise.id).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while !h
            .runs()
            .iter()
            .any(|r| contents(&r.files).contains("SECRETO-SOLUCION"))
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    // R2: la carpeta del usuario no existe hasta que la verificación pasa.
    h.assert_no_user_folder();
    assert!(h.internal_dir().exists());

    h.t.app.cancel_operation(id).unwrap();
    let op = finished(&h.t, id).await;
    assert_eq!(op.status, OperationStatus::Cancelled);
    assert!(h.removed_images().contains(&h.tag()));
    assert_eq!(h.exercise().status, ExerciseStatus::Outlined);
    h.assert_no_user_folder();
    assert!(!h.internal_dir().exists());
    // El uso gastado se registra aunque se cancele.
    assert_eq!(h.usage_rows().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn existing_folder_is_never_reused() {
    let h = harness().await;
    let taken = h.expected_dir();
    std::fs::create_dir_all(&taken).unwrap();
    std::fs::write(taken.join("mio.txt"), "trabajo del usuario").unwrap();
    script(&h.server, vec![turn(&spec())]).await;
    verification_passes(&h);

    let op = h.prepare().await;
    assert_ready(&h, &op);
    let folder = PathBuf::from(h.exercise().workspace_path.unwrap());
    assert!(
        folder
            .to_string_lossy()
            .ends_with("01-suma-de-dos-numeros-2"),
        "{folder:?}"
    );
    assert_eq!(
        std::fs::read_to_string(taken.join("mio.txt")).unwrap(),
        "trabajo del usuario"
    );
    assert!(!taken.join("README.md").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn second_prepare_while_running_is_rejected() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec())]).await;
    h.t.runtime.push_run(Scripted::BlockUntilCancelled);
    let id = h.t.app.start_exercise(h.exercise.id).await.unwrap();
    let err = h.t.app.start_exercise(h.exercise.id).await.unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    h.t.app.cancel_operation(id).unwrap();
    assert_eq!(finished(&h.t, id).await.status, OperationStatus::Cancelled);
}

#[tokio::test(flavor = "multi_thread")]
async fn repair_usage_is_summed() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec()), turn(&spec())]).await;
    h.t.runtime.push_run(exit(1, "falla"));
    verification_passes(&h);
    let op = h.prepare().await;
    assert_ready(&h, &op);
    let rows = h.usage_rows();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "exercise");
    assert_eq!(rows[0].3, 200);
    assert_eq!(op.usage.input_tokens, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn docker_fault_does_not_consume_a_repair() {
    let h = harness().await;
    ExerciseRepo::set_failed(&h.store(), h.exercise.id, "nota previa").unwrap();
    script(&h.server, vec![turn(&spec()), turn(&spec())]).await;
    h.t.runtime
        .push_build_env(Scripted::Return(Err(RunnerError::Docker("se cayó".into()))));

    let op = h.prepare().await;
    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(op.error.unwrap().kind, "docker");
    assert_eq!(h.requests().await.len(), 1);
    let exercise = h.exercise();
    assert_eq!(exercise.status, ExerciseStatus::Failed);
    assert_eq!(exercise.note.as_deref(), Some("nota previa"));
    h.assert_no_user_folder();
    assert!(!h.internal_dir().exists());
    assert!(h.removed_images().contains(&h.tag()));
    assert_eq!(h.usage_rows().len(), 1);

    // Una descarga que falla tampoco gasta una corrección.
    h.t.runtime
        .push_ensure_image(Scripted::Return(Err(RunnerError::Docker("sin red".into()))));
    let op = h.prepare().await;
    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(h.requests().await.len(), 2);
    assert_eq!(h.exercise().note.as_deref(), Some("nota previa"));
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_image_tag_is_repaired() {
    let h = harness().await;
    let mut wrong = spec();
    wrong["image"] = json!("python:3.99-noexiste");
    script(&h.server, vec![turn(&wrong), turn(&spec())]).await;
    h.t.runtime
        .push_ensure_image(Scripted::Return(Err(RunnerError::ImageNotFound(
            "python:3.99-noexiste".into(),
        ))));
    verification_passes(&h);

    let op = h.prepare().await;
    assert_ready(&h, &op);
    assert_eq!(h.builds().len(), 1);
    assert_eq!(h.builds()[0].base_image, "python:3.13");
    let requests = h.requests().await;
    assert_eq!(requests.len(), 2);
    let repair = requests[1]["messages"][2]["content"].as_str().unwrap();
    assert!(
        repair.contains(
            "image `python:3.99-noexiste` could not be pulled (tag not found); \
             choose an existing official tag"
        ),
        "{repair}"
    );
    assert_eq!(h.usage_rows()[0].3, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_base_image_at_build_is_repaired_and_counts() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec()), turn(&spec()), turn(&spec())]).await;
    for _ in 0..3 {
        h.t.runtime
            .push_build_env(Scripted::Return(Err(RunnerError::ImageNotFound(
                "python:3.13".into(),
            ))));
    }
    let op = h.prepare().await;
    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(Harness::op_error_kind(&op), "exerciseUnverifiable");
    assert_eq!(h.requests().await.len(), 3);
    let note = h.exercise().note.unwrap();
    assert!(note.contains("la imagen base no existe"), "{note}");
    h.assert_no_user_folder();
}

#[tokio::test(flavor = "multi_thread")]
async fn unusable_ai_answer_is_not_a_repair() {
    let h = harness().await;
    let mut evil = spec();
    evil["image"] = json!("evil/img:1");
    script(
        &h.server,
        vec![turn(&evil), text_turn("no es json"), text_turn("tampoco")],
    )
    .await;

    let op = h.prepare().await;
    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(op.error.unwrap().kind, "ai.invalidResponse");
    // La especificación mala, la corrección y el reintento de JSON; ninguna
    // corrección más.
    assert_eq!(h.requests().await.len(), 3);
    assert_eq!(h.exercise().status, ExerciseStatus::Outlined);
    assert!(h.t.runtime.calls().iter().all(|c| *c == FakeCall::Status));
    h.assert_no_user_folder();
    let rows = h.usage_rows();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].3, 300);
}

#[tokio::test(flavor = "multi_thread")]
async fn exercise_without_section_uses_the_no_section_folder() {
    let h = harness().await;
    LearningRepo::remove_section(&h.store(), h.section_id).unwrap();
    assert_eq!(h.exercise().section_id, None);
    script(&h.server, vec![turn(&spec())]).await;
    verification_passes(&h);
    let op = h.prepare().await;
    assert_ready(&h, &op);
    let folder = PathBuf::from(h.exercise().workspace_path.unwrap());
    let expected = h
        .workspace_root()
        .join("rust")
        .join("00-sin-seccion")
        .join("01-suma-de-dos-numeros")
        .canonicalize()
        .unwrap();
    assert_eq!(folder, expected);
}

// ----------------------------------------------------- ronda de arreglos 1

/// Una respuesta cortada por el tope de tokens.
fn cut_turn() -> ResponseTemplate {
    sse_turn("{\"statement\": \"# Su", "max_tokens", 32000)
}

#[tokio::test(flavor = "multi_thread")]
async fn truncated_answer_fails_without_repair_or_json_retry() {
    let h = harness().await;
    ExerciseRepo::set_failed(&h.store(), h.exercise.id, "nota previa").unwrap();
    script(&h.server, vec![cut_turn(), turn(&spec())]).await;
    let op = h.prepare().await;
    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(Harness::op_error_kind(&op), "ai.truncated");
    assert_eq!(h.requests().await.len(), 1);
    let exercise = h.exercise();
    assert_eq!(exercise.status, ExerciseStatus::Failed);
    assert_eq!(exercise.note.as_deref(), Some("nota previa"));
    assert_eq!(h.t.runtime.calls(), [FakeCall::Status]);
    h.assert_no_user_folder();
    assert!(!h.internal_dir().exists());
    let rows = h.usage_rows();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "exercise");
}

#[tokio::test(flavor = "multi_thread")]
async fn truncated_repair_fails_and_cleans_up() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec()), cut_turn()]).await;
    h.t.runtime.push_run(exit(1, "falla"));
    let op = h.prepare().await;
    assert_eq!(Harness::op_error_kind(&op), "ai.truncated");
    assert_eq!(h.exercise().status, ExerciseStatus::Outlined);
    assert!(h.removed_images().contains(&h.tag()));
    assert!(!h.internal_dir().exists());
    h.assert_no_user_folder();
    assert_eq!(h.usage_rows()[0].3, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn panic_during_verification_cleans_up() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec())]).await;
    h.t.runtime.push_run(Scripted::Panic("el doble explotó"));
    let op = h.prepare().await;
    assert_eq!(op.status, OperationStatus::Failed);
    let error = op.error.unwrap();
    assert_eq!(error.kind, "internal");
    assert!(
        error.message.contains("el doble explotó"),
        "{}",
        error.message
    );
    assert!(h.removed_images().contains(&h.tag()));
    assert!(!h.internal_dir().exists());
    h.assert_no_user_folder();
    assert_eq!(h.exercise().status, ExerciseStatus::Outlined);
    assert_eq!(h.usage_rows().len(), 1);
}

/// La carpeta de trabajo con cosas del usuario que nada debe tocar: una
/// carpeta hermana del plan, otra de otra sección y un archivo suelto.
fn user_content(h: &Harness) -> Vec<PathBuf> {
    let root = h.workspace_root();
    let files = [
        root.join("notas.txt"),
        root.join("python/01-x/01-y/main.py"),
        root.join("rust/02-genericos/01-otro/lib.rs"),
    ];
    for file in &files {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "del usuario").unwrap();
    }
    files.to_vec()
}

fn assert_user_content_intact(h: &Harness, files: &[PathBuf]) {
    for file in files {
        assert_eq!(std::fs::read_to_string(file).unwrap(), "del usuario");
    }
    let mut left: Vec<PathBuf> = walk(&h.workspace_root());
    left.sort();
    let mut expected = files.to_vec();
    expected.sort();
    assert_eq!(left, expected);
    // La carpeta de la sección la creó la operación: ya no está. La del
    // plan existía antes (tiene otra sección): sigue.
    assert!(!h.workspace_root().join("rust/01-traits").exists());
    assert!(h.workspace_root().join("rust").is_dir());
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_commit_removes_only_the_new_folder() {
    let h = harness().await;
    let files = user_content(&h);
    script(&h.server, vec![turn(&spec())]).await;
    verification_passes(&h);
    let store = h.store();
    let id = h.exercise.id;
    let folder = h.expected_dir();
    h.t.app.set_prepare_commit_hook(move |_| {
        assert!(
            folder.join("README.md").is_file(),
            "la carpeta aún no existe"
        );
        ExerciseRepo::delete(&store, id).unwrap();
    });
    let op = h.prepare().await;
    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(Harness::op_error_kind(&op), "notFound");
    assert!(!h.expected_dir().exists());
    assert_user_content_intact(&h, &files);
    assert!(!h.internal_dir().exists());
    assert!(h.removed_images().contains(&h.tag()));
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_before_commit_removes_only_the_new_folder() {
    let h = harness().await;
    let files = user_content(&h);
    script(&h.server, vec![turn(&spec())]).await;
    verification_passes(&h);
    let app = h.t.app.clone();
    let folder = h.expected_dir();
    h.t.app.set_prepare_commit_hook(move |op| {
        assert!(
            folder.join("README.md").is_file(),
            "la carpeta aún no existe"
        );
        app.cancel_operation(op).unwrap();
    });
    let op = h.prepare().await;
    assert_eq!(op.status, OperationStatus::Cancelled);
    assert!(!h.expected_dir().exists());
    assert_user_content_intact(&h, &files);
    assert_eq!(h.exercise().status, ExerciseStatus::Outlined);
    assert!(!h.internal_dir().exists());
    assert_eq!(h.usage_rows().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_commit_removes_the_parents_it_created() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec())]).await;
    verification_passes(&h);
    std::fs::create_dir_all(h.workspace_root()).unwrap();
    let store = h.store();
    let id = h.exercise.id;
    h.t.app.set_prepare_commit_hook(move |_| {
        ExerciseRepo::delete(&store, id).unwrap();
    });
    let op = h.prepare().await;
    assert_eq!(op.status, OperationStatus::Failed);
    // La carpeta de trabajo existía: se queda, vacía.
    assert!(h.workspace_root().is_dir());
    h.assert_no_user_folder();
}

async fn wait_for_stage(h: &Harness, id: Uuid, stage: OperationStage) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !h.stages(id).contains(&stage) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("la fase no llegó");
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_while_generating_changes_nothing() {
    let h = harness().await;
    script(
        &h.server,
        vec![turn(&spec()).set_delay(Duration::from_secs(5))],
    )
    .await;
    let id = h.t.app.start_exercise(h.exercise.id).await.unwrap();
    wait_for_stage(&h, id, OperationStage::Generating).await;
    h.t.app.cancel_operation(id).unwrap();
    let op = finished(&h.t, id).await;
    assert_eq!(op.status, OperationStatus::Cancelled);
    assert_eq!(h.t.runtime.calls(), [FakeCall::Status]);
    assert_eq!(h.exercise().status, ExerciseStatus::Outlined);
    assert!(!h.internal_dir().exists());
    h.assert_no_user_folder();
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_while_installing_cleans_up() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec())]).await;
    h.t.runtime.push_build_env(Scripted::BlockUntilCancelled);
    let id = h.t.app.start_exercise(h.exercise.id).await.unwrap();
    wait_for_stage(&h, id, OperationStage::Installing).await;
    tokio::time::timeout(Duration::from_secs(10), async {
        while h.builds().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    h.t.app.cancel_operation(id).unwrap();
    let op = finished(&h.t, id).await;
    assert_eq!(op.status, OperationStatus::Cancelled);
    assert!(h.removed_images().contains(&h.tag()));
    assert!(h.runs().is_empty());
    assert_eq!(h.exercise().status, ExerciseStatus::Outlined);
    assert!(!h.internal_dir().exists());
    h.assert_no_user_folder();
    assert_eq!(h.usage_rows().len(), 1);
}

/// Borrar el ejercicio mientras se prepara (con su carpeta ya escrita y la
/// imagen construida): la preparación, ya cancelada, recoge lo suyo, y no
/// queda carpeta interna, imagen ni carpeta del usuario.
#[tokio::test(flavor = "multi_thread")]
async fn deleting_during_preparation_leaves_nothing_behind() {
    let h = harness().await;
    let files = user_content(&h);
    script(&h.server, vec![turn(&spec())]).await;
    verification_passes(&h);
    // La preparación queda parada en el gancho hasta que acabe el borrado:
    // que este no la espere los 10 s.
    h.t.app.set_delete_wait(Duration::from_millis(20));
    let app = h.t.app.clone();
    let id = h.exercise.id;
    let folder = h.expected_dir();
    let internal = h.internal_dir();
    h.t.app.set_prepare_commit_hook(move |_| {
        assert!(folder.join("README.md").is_file());
        assert!(internal.is_dir());
        let app = app.clone();
        // La tarea de la preparación espera aquí a que termine el borrado.
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(app.delete_exercise(id))
        })
        .join()
        .unwrap()
        .unwrap();
    });
    let op = h.prepare().await;
    assert_eq!(op.status, OperationStatus::Cancelled);
    assert!(ExerciseRepo::get(&h.store(), id).is_err());
    assert!(!h.internal_dir().exists());
    assert!(!h.t.runtime.has_image(&h.tag()));
    assert!(!h.expected_dir().exists());
    assert_user_content_intact(&h, &files);
}

/// Borrar mientras se instala: lo mismo, sin llegar a crear la carpeta.
#[tokio::test(flavor = "multi_thread")]
async fn deleting_while_installing_leaves_nothing_behind() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec())]).await;
    h.t.runtime.push_build_env(Scripted::BlockUntilCancelled);
    let id = h.t.app.start_exercise(h.exercise.id).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while h.builds().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    h.t.app.delete_exercise(h.exercise.id).await.unwrap();
    let op = finished(&h.t, id).await;
    assert_eq!(op.status, OperationStatus::Cancelled);
    assert!(!h.internal_dir().exists());
    assert!(!h.t.runtime.has_image(&h.tag()));
    h.assert_no_user_folder();
}

/// Un plan de seis secciones como respuesta de la IA a una regeneración.
fn plan_turn() -> ResponseTemplate {
    let sections: Vec<Value> = (1..=6)
        .map(|i| json!({"title": format!("Nueva {i}"), "goal": "g", "concepts": []}))
        .collect();
    // La regeneración del plan no va en streaming.
    ResponseTemplate::new(200).set_body_json(json!({
        "content": [{"type": "text", "text": json!({ "sections": sections }).to_string()}],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 100, "output_tokens": 10},
    }))
}

/// Mientras el plan se regenera no se puede preparar un ejercicio suyo
/// (antes de comprobar nada más: ni Docker ni la IA).
#[tokio::test(flavor = "multi_thread")]
async fn start_exercise_refused_while_regenerating() {
    let h = harness().await;
    script(
        &h.server,
        vec![plan_turn().set_delay(Duration::from_millis(300))],
    )
    .await;

    let meanwhile = async {
        while h.server.received_requests().await.unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        h.t.app.start_exercise(h.exercise.id).await
    };
    let (regenerated, started) = tokio::join!(h.t.app.regenerate_plan(h.learning_id), meanwhile);

    let detail = regenerated.unwrap();
    assert!(
        matches!(&started, Err(Error::InvalidInput(m)) if m.contains("regenerando")),
        "{started:?}"
    );
    assert!(h.t.app.operations().is_empty());
    assert!(h.t.runtime.calls().is_empty());
    // El ejercicio sigue en el plan, ya sin sección.
    assert_eq!(detail.exercises.len(), 1);
    assert_eq!(detail.exercises[0].section_id, None);
}

/// Mientras se vuelve a explorar el repo del plan, tampoco.
#[tokio::test(flavor = "multi_thread")]
async fn start_exercise_refused_while_exploring() {
    let h = harness().await;
    h.t.app.grant_repo_permission(h.repo_id).unwrap();
    let finish = ResponseTemplate::new(200)
        .set_body_json(json!({
            "content": [{"type": "tool_use", "id": "toolu_f", "name": "finish",
                "input": {"notes": "nuevas", "sections": (1..=5)
                    .map(|i| json!({"title": format!("Explorada {i}"), "goal": "g", "concepts": []}))
                    .collect::<Vec<_>>()}}],
            "stop_reason": "tool_use",
            "usage": {"input_tokens": 100, "output_tokens": 10},
        }))
        .set_delay(Duration::from_millis(300));
    script(&h.server, vec![finish]).await;
    let op_id = h.t.app.reexplore_learning(h.learning_id).unwrap();

    let started = h.t.app.start_exercise(h.exercise.id).await;
    assert!(
        matches!(&started, Err(Error::InvalidInput(m)) if m.contains("explorando")),
        "{started:?}"
    );
    assert!(h.t.runtime.calls().is_empty());
    let op = finished(&h.t, op_id).await;
    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    assert_eq!(h.t.app.operations().len(), 1);
}

// ------------------------------------------- generación en streaming (ronda final)

/// Un 400 como el de Anthropic cuando `max_tokens` pasa del máximo del modelo.
fn output_limit_400() -> ResponseTemplate {
    ResponseTemplate::new(400).set_body_json(json!({
        "type": "error",
        "error": {
            "type": "invalid_request_error",
            "message": "max_tokens: 32000 > 16384, which is the maximum allowed number of output tokens for this model"
        }
    }))
}

#[tokio::test(flavor = "multi_thread")]
async fn generation_streams_with_a_32k_cap_and_the_schema() {
    let h = harness().await;
    script(&h.server, vec![turn(&spec())]).await;
    verification_passes(&h);
    let op = h.prepare().await;
    assert_ready(&h, &op);
    let request = &h.requests().await[0];
    assert_eq!(request["stream"], true);
    assert_eq!(request["max_tokens"], 32000);
    assert!(
        request["output_config"]["format"]["schema"].is_object(),
        "{request}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn output_limit_rejection_retries_once_with_16k_and_keeps_it_for_repairs() {
    let h = harness().await;
    let mut evil = spec();
    evil["image"] = json!("evil/img:1");
    script(
        &h.server,
        vec![output_limit_400(), turn(&evil), turn(&spec())],
    )
    .await;
    verification_passes(&h);

    let op = h.prepare().await;
    assert_ready(&h, &op);
    let caps: Vec<Value> = h
        .requests()
        .await
        .iter()
        .map(|r| r["max_tokens"].clone())
        .collect();
    assert_eq!(caps, [json!(32000), json!(16000), json!(16000)]);
    assert_eq!(h.usage_rows()[0].3, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn output_limit_rejection_is_retried_only_once() {
    let h = harness().await;
    script(
        &h.server,
        vec![output_limit_400(), output_limit_400(), turn(&spec())],
    )
    .await;
    let op = h.prepare().await;
    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(Harness::op_error_kind(&op), "ai.http");
    assert_eq!(h.requests().await.len(), 2);
    assert_eq!(h.exercise().status, ExerciseStatus::Outlined);
    h.assert_no_user_folder();
    assert!(!h.internal_dir().exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn other_400_is_not_retried() {
    let h = harness().await;
    script(
        &h.server,
        vec![
            ResponseTemplate::new(400).set_body_string("messages: field required"),
            turn(&spec()),
        ],
    )
    .await;
    let op = h.prepare().await;
    assert_eq!(Harness::op_error_kind(&op), "ai.http");
    assert_eq!(h.requests().await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn unparseable_answer_gets_one_json_retry_in_the_same_conversation() {
    let h = harness().await;
    script(
        &h.server,
        vec![text_turn("Aquí tienes: nada"), turn(&spec())],
    )
    .await;
    verification_passes(&h);
    let op = h.prepare().await;
    assert_ready(&h, &op);
    let requests = h.requests().await;
    assert_eq!(requests.len(), 2);
    let messages = requests[1]["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[1]["content"], "Aquí tienes: nada");
    assert!(
        messages[2]["content"]
            .as_str()
            .unwrap()
            .contains("only the JSON"),
        "{messages:?}"
    );
    assert_eq!(requests[1]["stream"], true);
    let rows = h.usage_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].3, 200);
}

/// Un servidor que manda las cabeceras y el primer fragmento de un stream
/// de Anthropic y luego se queda callado sin cerrar.
async fn stalled_stream_server() -> (String, tokio::task::JoinHandle<()>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let uri = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buf = vec![0u8; 64 * 1024];
        let _ = socket.read(&mut buf).await;
        let event = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":100}}}\n\n\
                     event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"{\\\"statement\\\": \"}}\n\n";
        let head = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n{:x}\r\n{event}\r\n",
            event.len()
        );
        socket.write_all(head.as_bytes()).await.unwrap();
        socket.flush().await.unwrap();
        tokio::time::sleep(Duration::from_secs(60)).await;
    });
    (uri, task)
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_mid_stream_stops_the_generation() {
    let h = harness().await;
    let (uri, server) = stalled_stream_server().await;
    let mut settings = h.t.app.settings().unwrap();
    settings.ai.anthropic_base_url = uri;
    h.t.app.save_settings(settings).unwrap();

    let id = h.t.app.start_exercise(h.exercise.id).await.unwrap();
    wait_for_stage(&h, id, OperationStage::Generating).await;
    // Ya llegó el primer fragmento: el stream está a medias.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let started = std::time::Instant::now();
    h.t.app.cancel_operation(id).unwrap();
    let op = finished(&h.t, id).await;
    assert_eq!(op.status, OperationStatus::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(
        !server.is_finished(),
        "el servidor sigue con el stream abierto"
    );
    assert_eq!(h.t.runtime.calls(), [FakeCall::Status]);
    assert_eq!(h.exercise().status, ExerciseStatus::Outlined);
    h.assert_no_user_folder();
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn openai_output_limit_rejection_is_retried_and_prepares() {
    let h = harness().await;
    h.t.app
        .set_api_key(ProviderKind::OpenAi, "sk-test".into())
        .unwrap();
    let mut settings = h.t.app.settings().unwrap();
    settings.ai.provider = ProviderKind::OpenAi;
    settings.ai.model = Some("gpt-test".into());
    settings.ai.openai_base_url = h.server.uri();
    h.t.app.save_settings(settings).unwrap();

    let chunk = |data: Value| format!("data: {data}\n\n");
    let text = spec().to_string();
    let body = [
        chunk(json!({"choices": [{"delta": {"content": text}, "finish_reason": null}]})),
        chunk(json!({"choices": [{"delta": {}, "finish_reason": "stop"}]})),
        chunk(json!({"choices": [], "usage": {"prompt_tokens": 100, "completion_tokens": 10}})),
        "data: [DONE]\n\n".to_owned(),
    ]
    .concat();
    let rejection = ResponseTemplate::new(400).set_body_json(json!({"error": {
        "message": "max_tokens is too large: 32000. This model supports at most 16384 completion tokens, whereas you provided 32000.",
        "type": "invalid_request_error",
        "param": "max_completion_tokens",
        "code": "invalid_value"
    }}));
    for template in [
        rejection,
        ResponseTemplate::new(200)
            .insert_header("content-type", "text/event-stream")
            .set_body_string(body),
    ] {
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(template)
            .up_to_n_times(1)
            .mount(&h.server)
            .await;
    }
    verification_passes(&h);

    let op = h.prepare().await;
    assert_ready(&h, &op);
    let caps: Vec<Value> = h
        .requests()
        .await
        .iter()
        .map(|r| r["max_completion_tokens"].clone())
        .collect();
    assert_eq!(caps, [json!(32000), json!(16000)]);
}
