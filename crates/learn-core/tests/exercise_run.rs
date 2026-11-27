//! Practicar un ejercicio preparado: "Ejecutar", "Comprobar" y reconstruir
//! su entorno, cada una en una operación en segundo plano sobre el motor de
//! contenedores (aquí un `FakeRuntime`; el último test usa Docker real).

mod common;

use std::path::PathBuf;
use std::time::Duration;

use common::TestApp;
use learn_core::Error;
use learn_core::exercise_fs::{ExerciseFiles, FileSpec};
use learn_core::exercises::{
    AttemptKind, Difficulty, ExerciseDetail, ExerciseEnv, ExerciseKind, ExerciseRepo,
    ExerciseStatus, OutlineDraft, PreparedExercise,
};
use learn_core::learnings::{LearningRepo, SectionDraft};
use learn_core::ops::{AppEvent, Operation, OperationStage, OperationStatus};
use learn_core::runner::{
    BuildEnv, ContainerRuntime, DockerStatus, FakeCall, RunFile, RunOutput, RunRequest,
    RunnerError, Scripted,
};
use learn_core::settings::UiLanguage;
use learn_core::store::Store;
use uuid::Uuid;

const STATEMENT: &str = "# Suma\n";
const STARTER: &str = "def add(a, b):\n    pass\n";
const SOLUTION: &str = "def add(a, b):\n    return a + b  # SECRETO-SOLUCION\n";
const TEST: &str = "import add  # SECRETO-TEST\n";
const TEST_COMMAND: &str = "python -m unittest";
const RUN_COMMAND: &str = "python add.py";
const INSTALL: &str = "pip install -r requirements.txt";

struct Harness {
    t: TestApp,
    exercise_id: Uuid,
    workspace: PathBuf,
}

fn env(run_command: Option<&str>) -> ExerciseEnv {
    ExerciseEnv {
        image: "python:3.13".into(),
        workdir: "/work".into(),
        install_command: Some(INSTALL.into()),
        test_command: Some(TEST_COMMAND.into()),
        run_command: run_command.map(str::to_owned),
        timeout_seconds: 30,
    }
}

fn spec(path: &str, content: &str) -> FileSpec {
    FileSpec {
        path: path.into(),
        content: content.into(),
    }
}

/// Un ejercicio preparado a mano (sin IA), con su imagen de entorno.
fn harness_with(kind: ExerciseKind, env: Option<ExerciseEnv>, lang: UiLanguage) -> Harness {
    let t = common::test_app();
    let store = Store::open(&t.paths.db_path).unwrap();
    let learning = LearningRepo::create(
        &store,
        "Python",
        None,
        None,
        lang,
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
    let workspace = t.dir.path().join("trabajo");
    let internal = t.paths.exercise_data_dir(exercise.id);
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&internal).unwrap();
    ExerciseFiles::new(workspace.clone(), internal)
        .unwrap()
        .init(
            STATEMENT,
            &[
                spec("add.py", STARTER),
                spec("requirements.txt", "pytest\n"),
            ],
            &[spec("test_add.py", TEST)],
            &[spec("add.py", SOLUTION)],
        )
        .unwrap();
    ExerciseRepo::set_prepared(
        &store,
        exercise.id,
        &PreparedExercise {
            kind,
            note: None,
            statement: STATEMENT.into(),
            env,
            workspace_path: workspace.to_string_lossy().into_owned(),
        },
    )
    .unwrap();
    t.runtime
        .add_image(&format!("lal-exercise-{}", exercise.id));
    Harness {
        t,
        exercise_id: exercise.id,
        workspace,
    }
}

fn harness() -> Harness {
    harness_with(
        ExerciseKind::Tested,
        Some(env(Some(RUN_COMMAND))),
        UiLanguage::Es,
    )
}

impl Harness {
    fn store(&self) -> Store {
        Store::open(&self.t.paths.db_path).unwrap()
    }

    fn detail(&self) -> ExerciseDetail {
        ExerciseRepo::detail(&self.store(), self.exercise_id).unwrap()
    }

    fn tag(&self) -> String {
        format!("lal-exercise-{}", self.exercise_id)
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

    async fn check(&self) -> Operation {
        let id = self.t.app.start_check(self.exercise_id).await.unwrap();
        finished(&self.t, id).await
    }

    async fn run(&self) -> Operation {
        let id = self.t.app.start_run(self.exercise_id).await.unwrap();
        finished(&self.t, id).await
    }

    async fn rebuild(&self) -> Operation {
        let id = self.t.app.start_rebuild(self.exercise_id).await.unwrap();
        finished(&self.t, id).await
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.workspace.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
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

fn exit(code: i64, output: &str) -> Scripted<Result<RunOutput, RunnerError>> {
    Scripted::Return(Ok(RunOutput {
        exit_code: Some(code),
        output: output.into(),
        duration_ms: 7,
        timed_out: false,
    }))
}

fn contents(files: &[RunFile]) -> String {
    files
        .iter()
        .map(|f| format!("{}\n{}\n", f.path, String::from_utf8_lossy(&f.bytes)))
        .collect()
}

fn error_of(op: &Operation) -> (String, String) {
    let error = op.error.clone().expect("la operación no tiene error");
    (error.kind, error.message)
}

// ------------------------------------------------------------- Comprobar

#[tokio::test(flavor = "multi_thread")]
async fn check_pass_saves_attempt_and_marks_passed() {
    let h = harness();
    h.t.runtime.push_run(exit(0, "OK"));
    let op = h.check().await;
    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    assert_eq!(h.stages(op.id), [OperationStage::Running]);

    let detail = h.detail();
    assert_eq!(detail.exercise.status, ExerciseStatus::Passed);
    assert_eq!(detail.attempts.len(), 1);
    let attempt = &detail.attempts[0];
    assert_eq!(attempt.kind, AttemptKind::Check);
    assert_eq!(attempt.passed, Some(true));
    assert_eq!(attempt.exit_code, Some(0));
    assert!(!attempt.timed_out);
    assert_eq!(attempt.duration_ms, 7);
    assert_eq!(attempt.output, "OK");

    let runs = h.runs();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].image, h.tag());
    assert_eq!(runs[0].workdir, "/work");
    assert_eq!(runs[0].command, TEST_COMMAND);
    assert_eq!(runs[0].timeout, Duration::from_secs(30));
    assert_eq!(h.t.runtime.calls()[0], FakeCall::Status);
}

#[tokio::test(flavor = "multi_thread")]
async fn check_fail_saves_output_and_keeps_ready() {
    let h = harness();
    h.t.runtime.push_run(exit(1, "AssertionError FALLO"));
    let op = h.check().await;
    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    let detail = h.detail();
    assert_eq!(detail.exercise.status, ExerciseStatus::Ready);
    assert!(detail.exercise.env_ready);
    let attempt = &detail.attempts[0];
    assert_eq!(attempt.passed, Some(false));
    assert_eq!(attempt.exit_code, Some(1));
    assert_eq!(attempt.output, "AssertionError FALLO");
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_check_after_passing_keeps_passed() {
    let h = harness();
    h.t.runtime.push_run(exit(0, "OK"));
    h.t.runtime.push_run(exit(1, "falla"));
    h.check().await;
    let op = h.check().await;
    assert_eq!(op.status, OperationStatus::Done);
    let detail = h.detail();
    assert_eq!(detail.exercise.status, ExerciseStatus::Passed);
    assert_eq!(detail.attempts.len(), 2);
    assert_eq!(detail.attempts[0].passed, Some(false));
}

#[tokio::test(flavor = "multi_thread")]
async fn check_timeout_is_recorded_as_failed() {
    let h = harness();
    h.t.runtime.push_run(Scripted::Return(Ok(RunOutput {
        exit_code: None,
        output: "colgado".into(),
        duration_ms: 30_000,
        timed_out: true,
    })));
    let op = h.check().await;
    assert_eq!(op.status, OperationStatus::Done);
    let detail = h.detail();
    assert_eq!(detail.exercise.status, ExerciseStatus::Ready);
    let attempt = &detail.attempts[0];
    assert_eq!(attempt.passed, Some(false));
    assert!(attempt.timed_out);
    assert_eq!(attempt.exit_code, None);
    assert_eq!(attempt.output, "colgado");
}

#[tokio::test(flavor = "multi_thread")]
async fn check_sends_user_files_plus_hidden_tests_without_solution_or_backups() {
    let h = harness();
    h.write(
        "add.py",
        "def add(a, b):\n    return a + b  # DEL-USUARIO\n",
    );
    h.write("_solucion/add.py", SOLUTION);
    h.write("_copia-20261127-100000/add.py", "copia COPIA-VIEJA\n");
    h.write("src/extra.py", "EXTRA\n");
    let op = h.check().await;
    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    let sent = contents(&h.runs()[0].files);
    for needle in ["DEL-USUARIO", "SECRETO-TEST", "src/extra.py", "README.md"] {
        assert!(sent.contains(needle), "{needle}: {sent}");
    }
    for absent in ["SECRETO-SOLUCION", "COPIA-VIEJA", "_solucion", "_copia-"] {
        assert!(!sent.contains(absent), "{absent}: {sent}");
    }
    // Sin rutas tapadas, sin aviso.
    assert_eq!(h.detail().attempts[0].output, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn check_warns_about_shadowed_files() {
    let h = harness();
    h.write("test_add.py", "MI-TEST\n");
    h.t.runtime.push_run(exit(1, "salida del runner"));
    let op = h.check().await;
    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    // Mandan los tests ocultos.
    let sent = contents(&h.runs()[0].files);
    assert!(sent.contains("SECRETO-TEST") && !sent.contains("MI-TEST"));
    let output = h.detail().attempts[0].output.clone();
    let (notice, rest) = output.split_once('\n').unwrap();
    assert!(notice.starts_with("Aviso:"), "{notice}");
    assert!(notice.contains("test_add.py"), "{notice}");
    assert_eq!(rest, "salida del runner");
    // En disco no se toca nada.
    assert_eq!(
        std::fs::read_to_string(h.workspace.join("test_add.py")).unwrap(),
        "MI-TEST\n"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn shadowed_notice_follows_the_plan_language() {
    let h = harness_with(
        ExerciseKind::Tested,
        Some(env(Some(RUN_COMMAND))),
        UiLanguage::En,
    );
    h.write("test_add.py", "MI-TEST\n");
    h.check().await;
    let output = h.detail().attempts[0].output.clone();
    assert!(output.starts_with("Note:"), "{output}");
    assert!(output.contains("test_add.py"), "{output}");
}

#[tokio::test(flavor = "multi_thread")]
async fn check_on_review_only_is_rejected() {
    let h = harness_with(ExerciseKind::ReviewOnly, None, UiLanguage::Es);
    let err = h.t.app.start_check(h.exercise_id).await.unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert!(err.to_string().contains("solo de revisión"), "{err}");
    let err = h.t.app.start_rebuild(h.exercise_id).await.unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    let err = h.t.app.start_run(h.exercise_id).await.unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert!(h.t.app.operations().is_empty());
    assert!(h.runs().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn check_without_env_is_rejected() {
    let h = harness();
    ExerciseRepo::set_env_ready(&h.store(), h.exercise_id, false).unwrap();
    let err = h.t.app.start_check(h.exercise_id).await.unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert!(err.to_string().contains("reconstr"), "{err}");
    let err = h.t.app.start_run(h.exercise_id).await.unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert!(h.t.app.operations().is_empty());
    assert!(h.runs().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn unprepared_or_missing_exercise_is_rejected() {
    let h = harness();
    let err = h.t.app.start_check(Uuid::new_v4()).await.unwrap_err();
    assert!(matches!(err, Error::NotFound(_)), "{err:?}");
    ExerciseRepo::set_status(&h.store(), h.exercise_id, ExerciseStatus::Failed).unwrap();
    for err in [
        h.t.app.start_check(h.exercise_id).await.unwrap_err(),
        h.t.app.start_run(h.exercise_id).await.unwrap_err(),
        h.t.app.start_rebuild(h.exercise_id).await.unwrap_err(),
    ] {
        assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    }
    assert!(h.t.app.operations().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn docker_not_ready_fails_before_registering() {
    let h = harness();
    h.t.runtime.set_status(DockerStatus::NotRunning);
    for err in [
        h.t.app.start_check(h.exercise_id).await.unwrap_err(),
        h.t.app.start_run(h.exercise_id).await.unwrap_err(),
        h.t.app.start_rebuild(h.exercise_id).await.unwrap_err(),
    ] {
        assert_eq!(err.kind(), "dockerUnavailable", "{err:?}");
    }
    assert!(h.t.app.operations().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_image_clears_env_ready_and_asks_to_rebuild() {
    let h = harness();
    // P. ej. tras limpiar las imágenes en Ajustes.
    h.t.runtime.remove_image(&h.tag()).await.unwrap();
    let op = h.check().await;
    assert_eq!(op.status, OperationStatus::Failed);
    let (kind, message) = error_of(&op);
    assert_eq!(kind, "invalidInput");
    assert!(message.contains("reconstr"), "{message}");
    let detail = h.detail();
    assert!(!detail.exercise.env_ready);
    assert!(detail.attempts.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_workspace_folder_is_a_clear_not_found() {
    let h = harness();
    let moved = h.t.dir.path().join("movida");
    std::fs::rename(&h.workspace, &moved).unwrap();
    let op = h.check().await;
    assert_eq!(op.status, OperationStatus::Failed);
    let (kind, message) = error_of(&op);
    assert_eq!(kind, "notFound");
    assert!(
        message.contains(&h.workspace.to_string_lossy().into_owned()),
        "{message}"
    );
    // No se vuelve a crear.
    assert!(!h.workspace.exists());
    assert!(h.detail().attempts.is_empty());
    assert!(h.runs().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn snapshot_over_the_limits_fails_without_attempt() {
    let h = harness();
    let many = h.workspace.join("muchos");
    std::fs::create_dir_all(&many).unwrap();
    for i in 0..5_001 {
        std::fs::write(many.join(format!("f{i}.txt")), "x").unwrap();
    }
    let op = h.check().await;
    assert_eq!(op.status, OperationStatus::Failed);
    let (kind, message) = error_of(&op);
    assert_eq!(kind, "invalidInput");
    assert!(message.contains("5000"), "{message}");
    assert!(h.detail().attempts.is_empty());
    assert!(h.runs().is_empty());
}

// --------------------------------------------------------------- Ejecutar

#[tokio::test(flavor = "multi_thread")]
async fn run_requires_run_command() {
    let h = harness_with(ExerciseKind::Tested, Some(env(None)), UiLanguage::Es);
    let err = h.t.app.start_run(h.exercise_id).await.unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert!(h.t.app.operations().is_empty());
    assert!(h.runs().is_empty());
}

/// Un comando en blanco "pasaría" (sale con 0): se rechaza antes de nada.
#[tokio::test(flavor = "multi_thread")]
async fn blank_commands_are_rejected() {
    for test_command in [None, Some("  ")] {
        let mut no_tests = env(Some(RUN_COMMAND));
        no_tests.test_command = test_command.map(str::to_owned);
        let h = harness_with(ExerciseKind::Tested, Some(no_tests), UiLanguage::Es);
        let err = h.t.app.start_check(h.exercise_id).await.unwrap_err();
        assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
        assert!(err.to_string().contains("comando de tests"), "{err}");
        assert!(h.t.app.operations().is_empty());
        assert!(h.runs().is_empty());
    }
    let h = harness_with(ExerciseKind::Tested, Some(env(Some(" "))), UiLanguage::Es);
    let err = h.t.app.start_run(h.exercise_id).await.unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert!(h.runs().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn run_saves_attempt_without_verdict() {
    let h = harness();
    h.t.runtime.push_run(exit(3, "hola"));
    let op = h.run().await;
    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    assert_eq!(h.stages(op.id), [OperationStage::Running]);
    let attempt = &h.detail().attempts[0];
    assert_eq!(attempt.kind, AttemptKind::Run);
    assert_eq!(attempt.passed, None);
    assert_eq!(attempt.exit_code, Some(3));
    assert_eq!(attempt.output, "hola");

    let runs = h.runs();
    assert_eq!(runs[0].image, h.tag());
    assert_eq!(runs[0].command, RUN_COMMAND);
    assert_eq!(runs[0].timeout, Duration::from_secs(60));
    // Solo los archivos del usuario: ni tests ocultos ni solución.
    let sent = contents(&runs[0].files);
    assert!(sent.contains(STARTER), "{sent}");
    assert!(!sent.contains("SECRETO"), "{sent}");
}

#[tokio::test(flavor = "multi_thread")]
async fn run_never_marks_passed() {
    let h = harness();
    h.t.runtime.push_run(exit(0, "OK"));
    let op = h.run().await;
    assert_eq!(op.status, OperationStatus::Done);
    let detail = h.detail();
    assert_eq!(detail.exercise.status, ExerciseStatus::Ready);
    assert_eq!(detail.attempts[0].passed, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn passed_exercise_can_still_run_and_check() {
    let h = harness();
    ExerciseRepo::set_status(&h.store(), h.exercise_id, ExerciseStatus::Passed).unwrap();
    assert_eq!(h.run().await.status, OperationStatus::Done);
    assert_eq!(h.check().await.status, OperationStatus::Done);
    assert_eq!(h.detail().attempts.len(), 2);
}

// ------------------------------------------------------------ Reconstruir

#[tokio::test(flavor = "multi_thread")]
async fn rebuild_success_sets_env_ready() {
    let h = harness();
    ExerciseRepo::set_env_ready(&h.store(), h.exercise_id, false).unwrap();
    h.write("add.py", "# EDITADO\n");
    let op = h.rebuild().await;
    assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
    assert_eq!(
        h.stages(op.id),
        [OperationStage::PullingImage, OperationStage::Installing]
    );
    assert!(h.detail().exercise.env_ready);
    assert!(h.detail().attempts.is_empty());

    let calls = h.t.runtime.calls();
    assert!(calls.contains(&FakeCall::EnsureImage("python:3.13".into())));
    let builds = h.builds();
    assert_eq!(builds.len(), 1);
    let build = &builds[0];
    assert_eq!(build.base_image, "python:3.13");
    assert_eq!(build.tag, h.tag());
    assert_eq!(build.workdir, "/work");
    assert_eq!(build.install_command.as_deref(), Some(INSTALL));
    assert_eq!(build.timeout, Duration::from_secs(600));
    let sent = contents(&build.files);
    assert!(sent.contains("# EDITADO") && sent.contains("SECRETO-TEST"));
    assert!(!sent.contains("SECRETO-SOLUCION"), "{sent}");
}

#[tokio::test(flavor = "multi_thread")]
async fn rebuild_failure_keeps_previous_image() {
    let h = harness();
    h.t.runtime
        .push_build_env(exit(2, "ERROR: no matching distribution"));
    let op = h.rebuild().await;
    assert_eq!(op.status, OperationStatus::Failed);
    let (kind, message) = error_of(&op);
    assert_eq!(kind, "invalidInput");
    assert!(
        message.contains("la instalación de dependencias falló; revisa la salida"),
        "{message}"
    );
    assert!(h.t.runtime.has_image(&h.tag()));
    let detail = h.detail();
    assert!(detail.exercise.env_ready);
    assert_eq!(detail.exercise.status, ExerciseStatus::Ready);
    assert_eq!(detail.attempts.len(), 1);
    let attempt = &detail.attempts[0];
    assert_eq!(attempt.kind, AttemptKind::Run);
    assert_eq!(attempt.passed, Some(false));
    assert_eq!(attempt.exit_code, Some(2));
    assert!(attempt.output.contains("no matching distribution"));
}

// ----------------------------------------------- cancelación y exclusión

#[tokio::test(flavor = "multi_thread")]
async fn cancelled_check_saves_no_attempt() {
    let h = harness();
    h.t.runtime.push_run(Scripted::BlockUntilCancelled);
    let id = h.t.app.start_check(h.exercise_id).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while h.runs().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    h.t.app.cancel_operation(id).unwrap();
    let op = finished(&h.t, id).await;
    assert_eq!(op.status, OperationStatus::Cancelled);
    assert_eq!(h.t.runtime.cancellations_seen(), 1);
    let detail = h.detail();
    assert!(detail.attempts.is_empty());
    assert_eq!(detail.exercise.status, ExerciseStatus::Ready);
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelled_rebuild_saves_nothing() {
    let h = harness();
    h.t.runtime.push_build_env(Scripted::BlockUntilCancelled);
    let id = h.t.app.start_rebuild(h.exercise_id).await.unwrap();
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
    assert_eq!(h.t.runtime.cancellations_seen(), 1);
    assert!(h.detail().attempts.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn run_and_check_exclude_each_other() {
    let h = harness();
    h.t.runtime.push_run(Scripted::BlockUntilCancelled);
    let id = h.t.app.start_run(h.exercise_id).await.unwrap();
    for err in [
        h.t.app.start_check(h.exercise_id).await.unwrap_err(),
        h.t.app.start_run(h.exercise_id).await.unwrap_err(),
        h.t.app.start_rebuild(h.exercise_id).await.unwrap_err(),
    ] {
        assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    }
    h.t.app.cancel_operation(id).unwrap();
    assert_eq!(finished(&h.t, id).await.status, OperationStatus::Cancelled);
    // Libre otra vez.
    assert_eq!(h.check().await.status, OperationStatus::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn sweep_delegates_to_runtime() {
    let h = harness();
    h.t.runtime.push_sweep(Scripted::Return(Ok(3)));
    assert_eq!(h.t.app.sweep_containers().await, 3);
    assert_eq!(h.t.runtime.calls(), [FakeCall::Sweep]);
    // Sin Docker no es un error: no hay nada que limpiar.
    h.t.runtime
        .push_sweep(Scripted::Return(Err(RunnerError::Unavailable(
            DockerStatus::NotRunning,
        ))));
    assert_eq!(h.t.app.sweep_containers().await, 0);
}

// ----------------------------------------------------------- Docker real

mod real {
    use super::*;
    use learn_core::App;
    use learn_core::runner::DockerRuntime;
    use learn_core::settings::{AiSettings, AppSettings, ProviderKind};
    use serde_json::json;
    use std::sync::Arc;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    /// Se ejecuta a mano:
    /// `cargo test -p learn-core --test exercise_run -- --ignored`.
    /// Prepara el ejercicio por el camino real (IA simulada, Docker real con
    /// `alpine:3.20`), lo comprueba con el código de partida (falla),
    /// escribe la solución en la carpeta y lo comprueba otra vez (pasa).
    #[tokio::test(flavor = "multi_thread")]
    #[ignore]
    async fn real_check_with_shell_exercise() {
        let dir = tempfile::tempdir().unwrap();
        let paths = learn_core::paths::AppPaths::at(dir.path().join("data"));
        paths.ensure_dirs().unwrap();
        let store = Store::open(&paths.db_path).unwrap();
        let runtime = Arc::new(DockerRuntime::connect());
        let app = App::with_runtime(
            store,
            Arc::new(learn_core::secrets::MemorySecretStore::default()),
            Arc::new(common::RecordingSink::default()),
            runtime.clone(),
            paths.clone(),
        );
        let server = MockServer::start().await;
        app.set_api_key(ProviderKind::Anthropic, "sk-ant-test".into())
            .unwrap();
        app.save_settings(AppSettings {
            ui_language: UiLanguage::Es,
            content_language: Some(UiLanguage::Es),
            ai: AiSettings {
                anthropic_base_url: server.uri(),
                ..AiSettings::default()
            },
            workspace_dir: Some(dir.path().join("ejercicios").to_string_lossy().into()),
        })
        .unwrap();
        let store = Store::open(&paths.db_path).unwrap();
        let learning = LearningRepo::create(
            &store,
            "Shell",
            None,
            None,
            UiLanguage::Es,
            None,
            &[SectionDraft {
                title: "Archivos".into(),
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
                title: "La respuesta".into(),
                goal: "g".into(),
                difficulty: Difficulty::Easy,
            }],
        )
        .unwrap()
        .remove(0);
        let spec = json!({
            "statement": "# La respuesta\n\nEscribe 42 en answer.txt.\n",
            "kind": "tested",
            "reviewOnlyReason": null,
            "image": "alpine:3.20",
            "workdir": null,
            "installCommand": null,
            "testCommand": "sh test.sh",
            "runCommand": "cat answer.txt",
            "timeoutSeconds": 30,
            "starterFiles": [{"path": "answer.txt", "content": "0\n"}],
            "testFiles": [{"path": "test.sh", "content":
                "if grep -qx 42 answer.txt; then echo PASA; else echo NO-PASA; exit 1; fi\n"}],
            "solutionFiles": [{"path": "answer.txt", "content": "42\n"}]
        });
        // La preparación pide la especificación en streaming.
        let event =
            |name: &str, data: serde_json::Value| format!("event: {name}\ndata: {data}\n\n");
        let body = [
            event(
                "message_start",
                json!({"type": "message_start", "message": {"usage": {"input_tokens": 100}}}),
            ),
            event(
                "content_block_delta",
                json!({"type": "content_block_delta", "index": 0,
                       "delta": {"type": "text_delta", "text": spec.to_string()}}),
            ),
            event(
                "message_delta",
                json!({"type": "message_delta", "delta": {"stop_reason": "end_turn"},
                       "usage": {"output_tokens": 10}}),
            ),
            event("message_stop", json!({"type": "message_stop"})),
        ]
        .concat();
        Mock::given(method("POST"))
            .and(path("/v1/messages"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/event-stream")
                    .set_body_string(body),
            )
            .mount(&server)
            .await;

        let tag = format!("lal-exercise-{}", exercise.id);
        let wait = |id| {
            let app = app.clone();
            async move {
                tokio::time::timeout(Duration::from_secs(300), async {
                    loop {
                        if let Some(op) = app.operations().into_iter().find(|o| o.id == id)
                            && op.status != OperationStatus::Running
                        {
                            return op;
                        }
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                })
                .await
                .expect("la operación no terminó")
            }
        };
        let result = async {
            let op = wait(app.start_exercise(exercise.id).await.unwrap()).await;
            assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);

            let op = wait(app.start_check(exercise.id).await.unwrap()).await;
            assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
            let detail = ExerciseRepo::detail(&store, exercise.id).unwrap();
            assert_eq!(detail.exercise.status, ExerciseStatus::Ready);
            assert_eq!(detail.attempts[0].passed, Some(false));
            assert_eq!(detail.attempts[0].output, "NO-PASA\n");

            let folder = PathBuf::from(detail.exercise.workspace_path.unwrap());
            ExerciseFiles::new(folder, paths.exercise_data_dir(exercise.id))
                .unwrap()
                .write("answer.txt", "42\n")
                .unwrap();
            let op = wait(app.start_check(exercise.id).await.unwrap()).await;
            assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
            let detail = ExerciseRepo::detail(&store, exercise.id).unwrap();
            assert_eq!(detail.attempts[0].passed, Some(true));
            assert_eq!(detail.attempts[0].output, "PASA\n");
            assert_eq!(detail.exercise.status, ExerciseStatus::Passed);

            let op = wait(app.start_run(exercise.id).await.unwrap()).await;
            assert_eq!(op.status, OperationStatus::Done, "{:?}", op.error);
            let detail = ExerciseRepo::detail(&store, exercise.id).unwrap();
            assert_eq!(detail.attempts[0].output, "42\n");
        };
        // La imagen de entorno se quita aunque el test falle.
        let outcome = futures::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(result)).await;
        runtime.remove_image(&tag).await.unwrap();
        if let Err(panic) = outcome {
            std::panic::resume_unwind(panic);
        }
    }
}

// --------------------------------- carpetas de dependencias en la del usuario

#[tokio::test(flavor = "multi_thread")]
async fn node_modules_on_the_host_does_not_break_run_check_or_rebuild() {
    let h = harness();
    for i in 0..6_000 {
        h.write(&format!("node_modules/p{}/f{i}.js", i % 40), "x");
    }
    h.write("target/release/big.bin", "binario");
    assert_eq!(h.run().await.status, OperationStatus::Done);
    assert_eq!(h.check().await.status, OperationStatus::Done);
    assert_eq!(h.rebuild().await.status, OperationStatus::Done);
    for files in h
        .runs()
        .into_iter()
        .map(|r| r.files)
        .chain(h.builds().into_iter().map(|b| b.files))
    {
        assert!(files.len() < 10, "{}", files.len());
        assert!(
            files
                .iter()
                .all(|f| !f.path.starts_with("node_modules/") && !f.path.starts_with("target/"))
        );
    }
    let tree = h.t.app.exercise_tree(h.exercise_id).unwrap();
    let node = tree.iter().find(|n| n.path == "node_modules").unwrap();
    assert!(node.skipped);
    assert!(tree.iter().any(|n| n.path == "add.py"));
}

// ---------------------------------------------------- cierre de la app

#[tokio::test(flavor = "multi_thread")]
async fn cancel_all_operations_cancels_every_running_one() {
    let h = harness();
    h.t.runtime.push_run(Scripted::BlockUntilCancelled);
    let check = h.t.app.start_check(h.exercise_id).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while h.runs().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    h.t.app.cancel_all_operations();
    assert_eq!(
        finished(&h.t, check).await.status,
        OperationStatus::Cancelled
    );
    assert_eq!(h.t.runtime.cancellations_seen(), 1);
    // Sin nada en curso no hace nada.
    h.t.app.cancel_all_operations();
}

#[tokio::test(flavor = "multi_thread")]
async fn shutdown_cancels_operations_then_sweeps_containers() {
    let h = harness();
    h.t.runtime.push_build_env(Scripted::BlockUntilCancelled);
    let rebuild = h.t.app.start_rebuild(h.exercise_id).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while h.builds().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    h.t.runtime.push_sweep(Scripted::Return(Ok(2)));
    let removed = h.t.app.shutdown(Duration::from_secs(5)).await;
    assert_eq!(removed, 2);
    let op =
        h.t.app
            .operations()
            .into_iter()
            .find(|o| o.id == rebuild)
            .unwrap();
    assert_eq!(op.status, OperationStatus::Cancelled);
    let calls = h.t.runtime.calls();
    assert_eq!(calls.last(), Some(&FakeCall::Sweep), "{calls:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn shutdown_never_waits_longer_than_its_limit() {
    let h = harness();
    // Docker colgado: el barrido no vuelve nunca.
    h.t.runtime.push_sweep(Scripted::BlockUntilCancelled);
    let started = std::time::Instant::now();
    let removed = h.t.app.shutdown(Duration::from_millis(300)).await;
    assert_eq!(removed, 0);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn shutdown_without_docker_returns_at_once() {
    let h = harness();
    h.t.runtime
        .push_sweep(Scripted::Return(Err(RunnerError::Docker(
            "sin socket".into(),
        ))));
    let started = std::time::Instant::now();
    assert_eq!(h.t.app.shutdown(Duration::from_secs(5)).await, 0);
    assert!(started.elapsed() < Duration::from_secs(1));
}
