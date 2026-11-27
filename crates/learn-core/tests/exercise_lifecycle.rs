//! Ciclo de vida de un ejercicio desde la fachada: archivos para el editor,
//! ver la solución, restablecer, borrar (sin tocar nunca la carpeta del
//! usuario), su sitio en el plan, y las imágenes y el estado de Docker.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use common::TestApp;
use learn_core::Error;
use learn_core::exercise_fs::{ExerciseFiles, FileSpec, NodeKind};
use learn_core::exercises::{
    Difficulty, ExerciseEnv, ExerciseKind, ExerciseRepo, ExerciseStatus, OutlineDraft,
    PreparedExercise,
};
use learn_core::learnings::{LearningRepo, SectionDraft};
use learn_core::ops::{Operation, OperationStatus};
use learn_core::runner::{DockerStatus, FakeCall, RunOutput, RunnerError, Scripted, help_commands};
use learn_core::settings::UiLanguage;
use learn_core::store::Store;
use uuid::Uuid;

const STATEMENT: &str = "# Suma\n";
const STARTER: &str = "def add(a, b):\n    pass\n";
const SOLUTION: &str = "def add(a, b):\n    return a + b\n";
const TEST: &str = "import add\n";

struct Harness {
    t: TestApp,
    learning_id: Uuid,
    sections: Vec<Uuid>,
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

fn harness() -> Harness {
    let t = common::test_app();
    let store = Store::open(&t.paths.db_path).unwrap();
    let learning = LearningRepo::create(
        &store,
        "Python",
        None,
        None,
        UiLanguage::Es,
        None,
        &[
            SectionDraft {
                title: "Funciones".into(),
                goal: "g".into(),
                concepts: vec![],
            },
            SectionDraft {
                title: "Clases".into(),
                goal: "g".into(),
                concepts: vec![],
            },
        ],
    )
    .unwrap();
    let sections = LearningRepo::detail(&store, learning.id)
        .unwrap()
        .sections
        .iter()
        .map(|s| s.id)
        .collect();
    Harness {
        t,
        learning_id: learning.id,
        sections,
    }
}

impl Harness {
    fn store(&self) -> Store {
        Store::open(&self.t.paths.db_path).unwrap()
    }

    /// Un ejercicio sin preparar en la sección dada.
    fn outlined(&self, section: Option<Uuid>, title: &str) -> Uuid {
        ExerciseRepo::add_outlines(
            &self.store(),
            self.learning_id,
            section,
            vec![OutlineDraft {
                title: title.into(),
                goal: "g".into(),
                difficulty: Difficulty::Easy,
            }],
        )
        .unwrap()
        .remove(0)
        .id
    }

    /// Un ejercicio `tested` preparado a mano (sin IA), con su carpeta,
    /// su carpeta interna y su imagen de entorno.
    fn prepared(&self, section: Option<Uuid>, title: &str) -> (Uuid, PathBuf) {
        let id = self.outlined(section, title);
        let workspace = self.t.dir.path().join("trabajo").join(id.to_string());
        let internal = self.internal(id);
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
        ExerciseRepo::set_prepared(
            &self.store(),
            id,
            &PreparedExercise {
                kind: ExerciseKind::Tested,
                note: None,
                statement: STATEMENT.into(),
                env: Some(env()),
                workspace_path: workspace.to_string_lossy().into_owned(),
            },
        )
        .unwrap();
        self.t.runtime.add_image(&tag(id));
        (id, workspace)
    }

    fn internal(&self, id: Uuid) -> PathBuf {
        self.t.paths.exercise_data_dir(id)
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

    fn rows(&self, table: &str) -> i64 {
        self.store()
            .with_conn(|c| c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)))
            .unwrap()
    }

    /// Lanza "Comprobar" con un contenedor que no termina hasta cancelarlo
    /// y espera a que llegue al motor.
    async fn blocked_check(&self, id: Uuid) -> Uuid {
        self.t.runtime.push_run(Scripted::BlockUntilCancelled);
        let op = self.t.app.start_check(id).await.unwrap();
        tokio::time::timeout(Duration::from_secs(10), async {
            while !self
                .t
                .runtime
                .calls()
                .iter()
                .any(|c| matches!(c, FakeCall::Run(_)))
            {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("el contenedor no llegó a lanzarse");
        op
    }
}

fn tag(id: Uuid) -> String {
    format!("lal-exercise-{id}")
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

/// Todos los archivos bajo `root` con su contenido, por ruta relativa.
fn snapshot(root: &Path) -> Vec<(String, String)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.push((rel, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

fn is_invalid<T: std::fmt::Debug>(result: learn_core::Result<T>) -> bool {
    matches!(result, Err(Error::InvalidInput(_)))
}

// ------------------------------------------------------------ en el plan

#[tokio::test(flavor = "multi_thread")]
async fn learning_detail_includes_exercises() {
    let h = harness();
    let without_section = h.outlined(None, "Suelto");
    let in_second = h.outlined(Some(h.sections[1]), "Segunda");
    let in_first = h.outlined(Some(h.sections[0]), "Primera");

    let detail = h.t.app.learning(h.learning_id).unwrap();
    let ids: Vec<Uuid> = detail.exercises.iter().map(|e| e.id).collect();
    assert_eq!(ids, [in_first, in_second, without_section]);
    assert_eq!(detail.exercises[0].title, "Primera");
}

#[tokio::test(flavor = "multi_thread")]
async fn removing_section_orphans_exercises() {
    let h = harness();
    let (id, workspace) = h.prepared(Some(h.sections[1]), "Suma");
    let before = snapshot(&workspace);

    let detail = h.t.app.remove_section(h.sections[1]).unwrap();
    assert_eq!(detail.sections.len(), 1);
    assert_eq!(detail.exercises.len(), 1);
    assert_eq!(detail.exercises[0].id, id);
    assert_eq!(detail.exercises[0].section_id, None);
    assert_eq!(detail.exercises[0].status, ExerciseStatus::Ready);
    assert_eq!(snapshot(&workspace), before);
}

/// Con una operación de ejercicio en curso en el plan, ni regenerarlo ni
/// volver a explorarlo pueden empezar (antes de pedir nada a la IA).
#[tokio::test(flavor = "multi_thread")]
async fn regenerate_rejected_while_exercise_operation_runs() {
    let h = harness();
    let (id, _) = h.prepared(Some(h.sections[0]), "Suma");
    let op = h.blocked_check(id).await;

    let regenerated = h.t.app.regenerate_plan(h.learning_id).await;
    assert!(
        matches!(&regenerated, Err(Error::InvalidInput(m)) if m.contains("operación en curso")),
        "{regenerated:?}"
    );
    let reexplored = h.t.app.reexplore_learning(h.learning_id);
    assert!(
        matches!(&reexplored, Err(Error::InvalidInput(m)) if m.contains("operación en curso")),
        "{reexplored:?}"
    );

    h.t.app.cancel_operation(op).unwrap();
    finished(&h.t, op).await;
    // Libre otra vez: ahora falla por otra razón (sin modelo ni repo).
    let regenerated = h.t.app.regenerate_plan(h.learning_id).await;
    assert!(
        !matches!(&regenerated, Err(Error::InvalidInput(m)) if m.contains("operación en curso")),
        "{regenerated:?}"
    );
}

// --------------------------------------------------------------- archivos

#[tokio::test(flavor = "multi_thread")]
async fn file_facade_roundtrip() {
    let h = harness();
    let (id, workspace) = h.prepared(None, "Suma");
    let app = &h.t.app;

    let detail = app.exercise(id).unwrap();
    assert_eq!(detail.exercise.id, id);
    let tree: Vec<(String, NodeKind)> = app
        .exercise_tree(id)
        .unwrap()
        .into_iter()
        .map(|n| (n.path, n.kind))
        .collect();
    assert_eq!(
        tree,
        [
            ("README.md".to_owned(), NodeKind::File),
            ("add.py".to_owned(), NodeKind::File)
        ]
    );
    assert_eq!(
        app.read_exercise_file(id, "add.py".into()).unwrap().text,
        STARTER
    );

    let written = app
        .write_exercise_file(id, "src/util.py".into(), "x = 1\n".into())
        .unwrap();
    assert_eq!(written.path, "src/util.py");
    assert_eq!(
        std::fs::read_to_string(workspace.join("src/util.py")).unwrap(),
        "x = 1\n"
    );
    app.create_exercise_dir(id, "docs".into()).unwrap();
    app.rename_exercise_entry(id, "src/util.py".into(), "docs/util.py".into())
        .unwrap();
    assert_eq!(
        app.read_exercise_file(id, "docs/util.py".into())
            .unwrap()
            .text,
        "x = 1\n"
    );
    app.delete_exercise_entry(id, "docs".into()).unwrap();
    assert!(!workspace.join("docs").exists());
    let missing = app.read_exercise_file(id, "docs/util.py".into());
    assert!(
        matches!(&missing, Err(Error::NotFound(m)) if m.contains("docs/util.py")),
        "{missing:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn file_facade_rejects_unprepared_exercise() {
    let h = harness();
    let id = h.outlined(None, "Sin preparar");
    let app = &h.t.app;
    assert!(is_invalid(app.exercise_tree(id)));
    assert!(is_invalid(app.read_exercise_file(id, "a.py".into())));
    assert!(is_invalid(app.write_exercise_file(
        id,
        "a.py".into(),
        "x".into()
    )));
    assert!(is_invalid(app.create_exercise_dir(id, "d".into())));
    assert!(is_invalid(app.rename_exercise_entry(
        id,
        "a".into(),
        "b".into()
    )));
    assert!(is_invalid(app.delete_exercise_entry(id, "a".into())));
    assert!(matches!(
        app.exercise_tree(Uuid::new_v4()),
        Err(Error::NotFound(_))
    ));

    // Si el usuario movió la carpeta: `NotFound` con su ruta, y no se crea.
    let (id, workspace) = h.prepared(None, "Movido");
    std::fs::rename(&workspace, workspace.with_extension("movida")).unwrap();
    let err = app.exercise_tree(id).unwrap_err();
    assert!(
        matches!(&err, Error::NotFound(m) if m.contains(&*workspace.to_string_lossy())),
        "{err:?}"
    );
    let write = app.write_exercise_file(id, "x".into(), "y".into());
    assert!(matches!(write, Err(Error::NotFound(_))), "{write:?}");
    assert!(!workspace.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn file_facade_rejects_escape() {
    let h = harness();
    let (id, workspace) = h.prepared(None, "Suma");
    let app = &h.t.app;
    let outside = h.t.dir.path().join("fuera.txt");
    std::fs::write(&outside, "secreto").unwrap();
    std::os::unix::fs::symlink(&outside, workspace.join("enlace")).unwrap();

    for path in ["../fuera.txt", "/etc/passwd", "a/../../fuera.txt", ""] {
        assert!(
            is_invalid(app.read_exercise_file(id, path.into())),
            "{path}"
        );
        assert!(
            is_invalid(app.write_exercise_file(id, path.into(), "x".into())),
            "{path}"
        );
        assert!(
            is_invalid(app.create_exercise_dir(id, path.into())),
            "{path}"
        );
        assert!(
            is_invalid(app.delete_exercise_entry(id, path.into())),
            "{path}"
        );
        assert!(
            is_invalid(app.rename_exercise_entry(id, "add.py".into(), path.into())),
            "{path}"
        );
    }
    assert!(is_invalid(app.read_exercise_file(id, "enlace".into())));
    assert!(is_invalid(app.write_exercise_file(
        id,
        "enlace".into(),
        "x".into()
    )));
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "secreto");
    assert_eq!(
        std::fs::read_to_string(workspace.join("add.py")).unwrap(),
        STARTER
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn file_facade_rejects_tooling_names() {
    let h = harness();
    let (id, workspace) = h.prepared(None, "Suma");
    let app = &h.t.app;
    for path in [
        "src/.git/config",
        ".GIT/config",
        "a/.vscode/tasks.json",
        ".envrc",
    ] {
        let message = |r: learn_core::Result<()>| match r {
            Err(Error::InvalidInput(m)) => m,
            other => panic!("{path}: {other:?}"),
        };
        let m = message(
            app.write_exercise_file(id, path.into(), "x".into())
                .map(|_| ()),
        );
        assert!(m.contains(path) && m.contains("no se permite"), "{m}");
        message(app.create_exercise_dir(id, path.into()));
        message(app.rename_exercise_entry(id, "add.py".into(), path.into()));
    }
    assert!(workspace.join("add.py").exists());
    app.write_exercise_file(id, ".github/ci.yml".into(), "x".into())
        .unwrap();
    app.write_exercise_file(id, ".gitignore".into(), "x".into())
        .unwrap();
}

// --------------------------------------------- solución y restablecer

#[tokio::test(flavor = "multi_thread")]
async fn reveal_solution_copies_and_marks() {
    let h = harness();
    let (id, workspace) = h.prepared(None, "Suma");
    assert!(!h.t.app.exercise(id).unwrap().exercise.solution_revealed);

    let exercise = h.t.app.reveal_solution(id).unwrap();
    assert!(exercise.solution_revealed);
    assert_eq!(
        std::fs::read_to_string(workspace.join("_solucion/add.py")).unwrap(),
        SOLUTION
    );
    // El código del usuario no cambia.
    assert_eq!(
        std::fs::read_to_string(workspace.join("add.py")).unwrap(),
        STARTER
    );
    // Idempotente.
    let again = h.t.app.reveal_solution(id).unwrap();
    assert!(again.solution_revealed);

    let outlined = h.outlined(None, "Sin preparar");
    assert!(is_invalid(h.t.app.reveal_solution(outlined)));
}

#[tokio::test(flavor = "multi_thread")]
async fn reset_returns_backup_name() {
    let h = harness();
    let (id, workspace) = h.prepared(None, "Suma");
    std::fs::write(workspace.join("add.py"), "MI-CODIGO").unwrap();
    std::fs::write(workspace.join("notas.txt"), "mías").unwrap();

    let backup = h.t.app.reset_exercise(id).unwrap().expect("con copia");
    assert!(backup.starts_with("_copia-"), "{backup}");
    assert_eq!(
        std::fs::read_to_string(workspace.join(&backup).join("add.py")).unwrap(),
        "MI-CODIGO"
    );
    assert_eq!(
        std::fs::read_to_string(workspace.join(&backup).join("notas.txt")).unwrap(),
        "mías"
    );
    assert_eq!(
        std::fs::read_to_string(workspace.join("add.py")).unwrap(),
        STARTER
    );
    assert!(!workspace.join("notas.txt").exists());

    let outlined = h.outlined(None, "Sin preparar");
    assert!(is_invalid(h.t.app.reset_exercise(outlined)));
}

#[tokio::test(flavor = "multi_thread")]
async fn reset_rejected_while_check_runs() {
    let h = harness();
    let (id, workspace) = h.prepared(None, "Suma");
    std::fs::write(workspace.join("add.py"), "MI-CODIGO").unwrap();
    let op = h.blocked_check(id).await;

    let result = h.t.app.reset_exercise(id);
    assert!(is_invalid(result));
    assert_eq!(
        std::fs::read_to_string(workspace.join("add.py")).unwrap(),
        "MI-CODIGO"
    );
    // Editar sí se puede mientras corre.
    h.t.app
        .write_exercise_file(id, "add.py".into(), "OTRO".into())
        .unwrap();

    h.t.app.cancel_operation(op).unwrap();
    finished(&h.t, op).await;
    h.t.app.reset_exercise(id).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn reset_recreates_a_moved_or_deleted_folder_with_the_starter_code() {
    let h = harness();
    let (id, workspace) = h.prepared(None, "Suma");
    std::fs::remove_dir_all(&workspace).unwrap();

    // Todo lo demás sigue diciendo con claridad que no está.
    for result in [
        h.t.app.exercise_tree(id).map(|_| ()),
        h.t.app.read_exercise_file(id, "add.py".into()).map(|_| ()),
        h.t.app.reveal_solution(id).map(|_| ()),
    ] {
        assert!(
            matches!(&result, Err(Error::NotFound(m)) if m.contains(&*workspace.to_string_lossy())),
            "{result:?}"
        );
    }
    assert!(!workspace.exists());

    // Restablecer la vuelve a crear, sin copia (no había nada que guardar).
    assert_eq!(h.t.app.reset_exercise(id).unwrap(), None);
    assert_eq!(
        std::fs::read_to_string(workspace.join("add.py")).unwrap(),
        STARTER
    );
    assert!(workspace.join("README.md").exists());
    assert!(std::fs::read_dir(&workspace).unwrap().all(|e| {
        !e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("_copia-")
    }));
    assert!(h.t.app.exercise_tree(id).is_ok());

    // Con la carpeta de vuelta, restablecer vuelve a hacer copia.
    assert!(h.t.app.reset_exercise(id).unwrap().is_some());
}

// ------------------------------------------------------------------ borrar

#[tokio::test(flavor = "multi_thread")]
async fn delete_exercise_removes_image_and_internal_but_not_workspace() {
    let h = harness();
    let (id, workspace) = h.prepared(Some(h.sections[0]), "Suma");
    let (other, _) = h.prepared(Some(h.sections[0]), "Otro");
    std::fs::write(workspace.join("add.py"), "MI-CODIGO").unwrap();
    let store = h.store();
    ExerciseRepo::add_message(&store, id, learn_core::exercises::MessageRole::User, "m").unwrap();
    ExerciseRepo::add_review(&store, id, "r").unwrap();
    let before = snapshot(&workspace);

    h.t.app.delete_exercise(id).await.unwrap();

    assert!(matches!(h.t.app.exercise(id), Err(Error::NotFound(_))));
    assert_eq!(h.rows("exercise_messages"), 0);
    assert_eq!(h.rows("exercise_reviews"), 0);
    assert!(!h.internal(id).exists());
    assert!(!h.t.runtime.has_image(&tag(id)));
    assert_eq!(h.removed_images(), [tag(id)]);
    assert_eq!(snapshot(&workspace), before);
    // El otro ejercicio no se toca.
    assert!(h.internal(other).is_dir());
    assert!(h.t.runtime.has_image(&tag(other)));
    assert_eq!(h.t.app.learning(h.learning_id).unwrap().exercises.len(), 1);
    assert!(matches!(
        h.t.app.delete_exercise(id).await,
        Err(Error::NotFound(_))
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_exercise_cancels_its_operations() {
    let h = harness();
    let (id, workspace) = h.prepared(None, "Suma");
    let before = snapshot(&workspace);
    let op = h.blocked_check(id).await;

    h.t.app.delete_exercise(id).await.unwrap();

    let op = finished(&h.t, op).await;
    assert_eq!(op.status, OperationStatus::Cancelled);
    assert_eq!(h.rows("exercise_attempts"), 0);
    assert_eq!(h.rows("exercises"), 0);
    assert!(!h.internal(id).exists());
    assert_eq!(snapshot(&workspace), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_exercise_without_docker_still_deletes() {
    let h = harness();
    let (id, workspace) = h.prepared(None, "Suma");
    let before = snapshot(&workspace);
    h.t.runtime.set_status(DockerStatus::NotRunning);

    h.t.app.delete_exercise(id).await.unwrap();

    assert!(matches!(h.t.app.exercise(id), Err(Error::NotFound(_))));
    assert!(!h.internal(id).exists());
    assert_eq!(snapshot(&workspace), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn delete_learning_cleans_every_exercise_and_keeps_workspaces() {
    let h = harness();
    let (first, first_ws) = h.prepared(Some(h.sections[0]), "Uno");
    let (second, second_ws) = h.prepared(None, "Dos");
    let outlined = h.outlined(Some(h.sections[1]), "Tres");
    let snapshots = (snapshot(&first_ws), snapshot(&second_ws));
    let op = h.blocked_check(first).await;

    h.t.app.delete_learning(h.learning_id).await.unwrap();

    assert_eq!(finished(&h.t, op).await.status, OperationStatus::Cancelled);
    assert!(matches!(
        h.t.app.learning(h.learning_id),
        Err(Error::NotFound(_))
    ));
    assert_eq!(h.rows("exercises"), 0);
    for id in [first, second, outlined] {
        assert!(!h.internal(id).exists());
        assert!(!h.t.runtime.has_image(&tag(id)));
    }
    assert_eq!((snapshot(&first_ws), snapshot(&second_ws)), snapshots);
    assert!(matches!(
        h.t.app.delete_learning(h.learning_id).await,
        Err(Error::NotFound(_))
    ));
}

// ------------------------------------------------------- Docker e imágenes

#[tokio::test(flavor = "multi_thread")]
async fn remove_env_images_clears_env_ready() {
    let h = harness();
    let (first, _) = h.prepared(None, "Uno");
    let (second, _) = h.prepared(None, "Dos");
    h.t.runtime.add_image("alpine:3.20");

    assert_eq!(h.t.app.remove_env_images().await.unwrap(), 2);

    assert!(!h.t.runtime.has_image(&tag(first)));
    assert!(!h.t.runtime.has_image(&tag(second)));
    assert!(h.t.runtime.has_image("alpine:3.20"));
    for id in [first, second] {
        assert!(!h.t.app.exercise(id).unwrap().exercise.env_ready);
    }
    assert_eq!(h.t.app.remove_env_images().await.unwrap(), 0);

    h.t.runtime.set_status(DockerStatus::NotRunning);
    let err = h.t.app.remove_env_images().await.unwrap_err();
    assert_eq!(err.kind(), "dockerUnavailable", "{err:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn env_images_usage_sums() {
    let h = harness();
    h.t.runtime.add_image_sized("lal-exercise-a", 1_000);
    h.t.runtime.add_image_sized("lal-exercise-b", 2_500);
    h.t.runtime.add_image_sized("alpine:3.20", 9_999);

    let usage = h.t.app.env_images_usage().await;
    assert_eq!((usage.count, usage.bytes), (2, 3_500));

    // Diez entornos de Node: comparten la imagen base y solo cuenta lo suyo.
    for i in 0..10 {
        h.t.runtime
            .add_image_with_own(&format!("lal-exercise-node{i}"), 1_200_000_000, 50_000_000);
    }
    let usage = h.t.app.env_images_usage().await;
    assert_eq!((usage.count, usage.bytes), (12, 3_500 + 500_000_000));

    h.t.runtime.set_status(DockerStatus::PermissionDenied);
    let usage = h.t.app.env_images_usage().await;
    assert_eq!((usage.count, usage.bytes), (0, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn docker_status_reports_commands() {
    let h = harness();
    let report = h.t.app.docker_status().await;
    assert!(matches!(report.status, DockerStatus::Ready { .. }));
    assert!(report.commands.is_empty());

    h.t.runtime.set_status(DockerStatus::NotRunning);
    let report = h.t.app.docker_status().await;
    assert_eq!(report.status, DockerStatus::NotRunning);
    assert_eq!(report.commands, ["sudo systemctl enable --now docker"]);

    h.t.runtime.set_status(DockerStatus::NotInstalled);
    let report = h.t.app.docker_status().await;
    let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    assert_eq!(
        report.commands,
        help_commands(&DockerStatus::NotInstalled, &os_release)
    );
}

// ------------------------------------- borrar con una reconstrucción en curso

/// Una reconstrucción cuyo `build_env` no termina hasta avisar a `gate` (y
/// no atiende la cancelación, como el `commit` de Docker); sale bien y deja
/// la imagen. Espera a que llegue al motor.
async fn gated_rebuild(h: &Harness, id: Uuid, gate: &Arc<tokio::sync::Notify>) -> Uuid {
    h.t.runtime.push_build_env(Scripted::WaitFor(
        gate.clone(),
        Ok(RunOutput {
            exit_code: Some(0),
            ..RunOutput::default()
        }),
    ));
    let op = h.t.app.start_rebuild(id).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while !h
            .t
            .runtime
            .calls()
            .iter()
            .any(|c| matches!(c, FakeCall::BuildEnv(_)))
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("la reconstrucción no llegó al motor");
    op
}

fn assert_nothing_left(h: &Harness, id: Uuid, workspace: &Path, before: &[(String, String)]) {
    assert!(!h.t.runtime.has_image(&tag(id)));
    assert!(!h.internal(id).exists());
    assert_eq!(snapshot(workspace), before);
    assert!(
        h.t.app
            .operations()
            .iter()
            .all(|op| op.status != OperationStatus::Running)
    );
    assert_eq!(h.rows("exercises"), 0);
}

/// Borrar espera (con un tope) a que la reconstrucción termine antes de
/// quitar la imagen: no queda la que deja su `commit`.
#[tokio::test(flavor = "multi_thread")]
async fn delete_waits_for_a_winding_down_rebuild() {
    let h = harness();
    let (id, workspace) = h.prepared(None, "Suma");
    let before = snapshot(&workspace);
    let gate = Arc::new(tokio::sync::Notify::new());
    let op = gated_rebuild(&h, id, &gate).await;

    let app = h.t.app.clone();
    let deleting = tokio::spawn(async move { app.delete_exercise(id).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        !deleting.is_finished(),
        "el borrado no esperó a la operación"
    );
    gate.notify_one();
    deleting.await.unwrap().unwrap();

    assert_eq!(finished(&h.t, op).await.status, OperationStatus::Cancelled);
    assert_nothing_left(&h, id, &workspace, &before);
}

/// Si la reconstrucción termina después de la limpieza (se agotó la espera,
/// o empezó después de cancelar), ella misma quita la imagen que dejó.
#[tokio::test(flavor = "multi_thread")]
async fn rebuild_finishing_after_deletion_removes_its_image() {
    let h = harness();
    let (id, workspace) = h.prepared(None, "Suma");
    let before = snapshot(&workspace);
    let gate = Arc::new(tokio::sync::Notify::new());
    let op = gated_rebuild(&h, id, &gate).await;
    h.t.app.set_delete_wait(Duration::from_millis(20));

    h.t.app.delete_exercise(id).await.unwrap();
    assert!(!h.t.runtime.has_image(&tag(id)));
    gate.notify_one();

    finished(&h.t, op).await;
    assert_nothing_left(&h, id, &workspace, &before);
}

/// Una reconstrucción que se pidió antes de borrar pero se registra después
/// (esperaba al estado de Docker) no llega a construir nada.
#[tokio::test(flavor = "multi_thread")]
async fn rebuild_registered_after_deletion_builds_nothing() {
    let h = harness();
    let (id, workspace) = h.prepared(None, "Suma");
    let before = snapshot(&workspace);
    let gate = Arc::new(tokio::sync::Notify::new());
    h.t.runtime.gate_status(gate.clone());
    let app = h.t.app.clone();
    let starting = tokio::spawn(async move { app.start_rebuild(id).await });
    tokio::time::timeout(Duration::from_secs(10), async {
        while !h.t.runtime.calls().contains(&FakeCall::Status) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();

    h.t.app.delete_exercise(id).await.unwrap();
    gate.notify_one();
    if let Ok(op) = starting.await.unwrap() {
        finished(&h.t, op).await;
    }

    assert!(
        !h.t.runtime
            .calls()
            .iter()
            .any(|c| matches!(c, FakeCall::BuildEnv(_)))
    );
    assert_nothing_left(&h, id, &workspace, &before);
}

/// Si Docker deja de responder a mitad, cuenta lo borrado y solo esos
/// ejercicios pierden el entorno.
#[tokio::test(flavor = "multi_thread")]
async fn remove_env_images_counts_partial_removal() {
    let h = harness();
    let (a, _) = h.prepared(None, "Uno");
    let (b, _) = h.prepared(None, "Dos");
    // Las imágenes se recorren por etiqueta.
    let (first, second) = if tag(a) < tag(b) { (a, b) } else { (b, a) };
    h.t.runtime.push_remove_image(Scripted::Return(Ok(())));
    h.t.runtime
        .push_remove_image(Scripted::Return(Err(RunnerError::Unavailable(
            DockerStatus::NotRunning,
        ))));

    assert_eq!(h.t.app.remove_env_images().await.unwrap(), 1);
    assert!(!h.t.app.exercise(first).unwrap().exercise.env_ready);
    assert!(h.t.app.exercise(second).unwrap().exercise.env_ready);
    assert!(h.t.runtime.has_image(&tag(second)));

    // Si no se pudo borrar ninguna, es un error.
    h.t.runtime
        .push_remove_image(Scripted::Return(Err(RunnerError::Unavailable(
            DockerStatus::NotRunning,
        ))));
    let err = h.t.app.remove_env_images().await.unwrap_err();
    assert_eq!(err.kind(), "dockerUnavailable", "{err:?}");
    assert!(h.t.app.exercise(second).unwrap().exercise.env_ready);
}
