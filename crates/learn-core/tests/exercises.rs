//! Ejercicios: capa de datos.

use learn_core::Error;
use learn_core::exercises::{
    AttemptKind, Difficulty, ExerciseEnv, ExerciseKind, ExerciseRepo, ExerciseStatus, MessageRole,
    NewAttempt, OutlineDraft, PreparedExercise,
};
use learn_core::learnings::{LearningRepo, SectionDraft};
use learn_core::settings::UiLanguage;
use learn_core::store::Store;
use serde_json::json;
use uuid::Uuid;

fn plan(store: &Store) -> (Uuid, Vec<Uuid>) {
    let drafts: Vec<SectionDraft> = (1..=2)
        .map(|i| SectionDraft {
            title: format!("S{i}"),
            goal: "g".into(),
            concepts: vec![],
        })
        .collect();
    let learning =
        LearningRepo::create(store, "Rust", None, None, UiLanguage::Es, None, &drafts).unwrap();
    let sections = LearningRepo::detail(store, learning.id)
        .unwrap()
        .sections
        .into_iter()
        .map(|s| s.id)
        .collect();
    (learning.id, sections)
}

fn outline(title: &str) -> OutlineDraft {
    OutlineDraft {
        title: title.into(),
        goal: "meta".into(),
        difficulty: Difficulty::Easy,
    }
}

fn one(store: &Store) -> (Uuid, Uuid) {
    let (learning, sections) = plan(store);
    let ex = ExerciseRepo::add_outlines(store, learning, Some(sections[0]), vec![outline("A")])
        .unwrap()
        .remove(0);
    (learning, ex.id)
}

fn prepared(env: bool) -> PreparedExercise {
    PreparedExercise {
        kind: if env {
            ExerciseKind::Tested
        } else {
            ExerciseKind::ReviewOnly
        },
        note: Some("nota".into()),
        statement: "Enunciado".into(),
        env: env.then(|| ExerciseEnv {
            image: "alpine:3.20".into(),
            workdir: "/work".into(),
            install_command: None,
            test_command: Some("sh test.sh".into()),
            run_command: Some("sh run.sh".into()),
            timeout_seconds: 120,
        }),
        workspace_path: "/tmp/w".into(),
    }
}

fn prepare(store: &Store, id: Uuid, env: bool) {
    ExerciseRepo::set_prepared(store, id, &prepared(env)).unwrap();
}

fn attempt(kind: AttemptKind, passed: Option<bool>, output: &str) -> NewAttempt {
    NewAttempt {
        kind,
        passed,
        exit_code: Some(0),
        timed_out: false,
        duration_ms: 5,
        output: output.into(),
    }
}

fn count(store: &Store, sql: &str) -> i64 {
    store
        .with_conn(|c| c.query_row(sql, [], |r| r.get(0)))
        .unwrap()
}

#[test]
fn add_outlines_numbers_after_existing() {
    let store = Store::open_in_memory().unwrap();
    let (learning, sections) = plan(&store);
    let first = ExerciseRepo::add_outlines(
        &store,
        learning,
        Some(sections[0]),
        vec![outline("A"), outline("B")],
    )
    .unwrap();
    assert_eq!(first.iter().map(|e| e.position).collect::<Vec<_>>(), [1, 2]);
    assert!(
        first
            .iter()
            .all(|e| e.status == ExerciseStatus::Outlined && !e.can_run)
    );
    let next = ExerciseRepo::add_outlines(&store, learning, Some(sections[0]), vec![outline("C")])
        .unwrap();
    assert_eq!(next[0].position, 3);
    let other = ExerciseRepo::add_outlines(&store, learning, Some(sections[1]), vec![outline("D")])
        .unwrap();
    assert_eq!(other[0].position, 1);
    let loose = ExerciseRepo::add_outlines(&store, learning, None, vec![outline("E")]).unwrap();
    assert_eq!(loose[0].position, 1);
}

#[test]
fn detail_roundtrip_with_attempts_messages_review() {
    let store = Store::open_in_memory().unwrap();
    let (_, id) = one(&store);
    for i in 0..21 {
        ExerciseRepo::add_attempt(
            &store,
            id,
            attempt(AttemptKind::Run, None, &format!("o{i}")),
        )
        .unwrap();
    }
    ExerciseRepo::add_message(&store, id, MessageRole::User, "hola").unwrap();
    ExerciseRepo::add_message(&store, id, MessageRole::Assistant, "qué tal").unwrap();
    ExerciseRepo::add_review(&store, id, "viejo").unwrap();
    let last = ExerciseRepo::add_review(&store, id, "nuevo").unwrap();

    let d = ExerciseRepo::detail(&store, id).unwrap();
    assert_eq!(d.attempts.len(), 20);
    assert_eq!(d.attempts[0].output, "o20");
    assert_eq!(d.attempts[19].output, "o1");
    assert_eq!(
        d.messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>(),
        ["hola", "qué tal"]
    );
    assert_eq!(d.messages[1].role, MessageRole::Assistant);
    assert_eq!(d.review.unwrap().id, last.id);
    assert_eq!(d.exercise.id, id);

    let v = serde_json::to_value(ExerciseRepo::detail(&store, id).unwrap()).unwrap();
    assert_eq!(v["title"], "A");
    assert_eq!(v["attempts"][0]["timedOut"], false);
    assert!(v.get("exercise").is_none());
}

#[test]
fn passing_check_marks_passed() {
    let store = Store::open_in_memory().unwrap();
    let (_, id) = one(&store);
    prepare(&store, id, true);
    ExerciseRepo::add_attempt(&store, id, attempt(AttemptKind::Check, Some(true), "ok")).unwrap();
    assert_eq!(
        ExerciseRepo::get(&store, id).unwrap().status,
        ExerciseStatus::Passed
    );
    // un fallo posterior no revierte
    ExerciseRepo::add_attempt(&store, id, attempt(AttemptKind::Check, Some(false), "no")).unwrap();
    assert_eq!(
        ExerciseRepo::get(&store, id).unwrap().status,
        ExerciseStatus::Passed
    );
}

#[test]
fn failing_check_keeps_ready() {
    let store = Store::open_in_memory().unwrap();
    let (_, id) = one(&store);
    prepare(&store, id, true);
    ExerciseRepo::add_attempt(&store, id, attempt(AttemptKind::Check, Some(false), "no")).unwrap();
    assert_eq!(
        ExerciseRepo::get(&store, id).unwrap().status,
        ExerciseStatus::Ready
    );
}

#[test]
fn run_attempt_never_changes_status() {
    let store = Store::open_in_memory().unwrap();
    let (_, id) = one(&store);
    prepare(&store, id, true);
    ExerciseRepo::add_attempt(&store, id, attempt(AttemptKind::Run, Some(true), "ok")).unwrap();
    assert_eq!(
        ExerciseRepo::get(&store, id).unwrap().status,
        ExerciseStatus::Ready
    );
}

#[test]
fn prepared_sets_fields_and_env() {
    let store = Store::open_in_memory().unwrap();
    let (_, id) = one(&store);
    prepare(&store, id, true);
    let ex = ExerciseRepo::get(&store, id).unwrap();
    assert_eq!(ex.status, ExerciseStatus::Ready);
    assert_eq!(ex.kind, Some(ExerciseKind::Tested));
    assert!(ex.env_ready && ex.can_run);
    assert_eq!(ex.workspace_path.as_deref(), Some("/tmp/w"));
    assert_eq!(ex.statement.as_deref(), Some("Enunciado"));
    let env = ExerciseRepo::env(&store, id).unwrap();
    assert_eq!(env.image, "alpine:3.20");
    assert_eq!(env.install_command, None);
    assert_eq!(env.timeout_seconds, 120);
    // los comandos no van al IPC
    let v = serde_json::to_value(&ex).unwrap();
    assert!(v.get("runCommand").is_none() && v.get("image").is_none());
    assert_eq!(v["canRun"], true);

    let (_, review_only) = one(&store);
    prepare(&store, review_only, false);
    let ex = ExerciseRepo::get(&store, review_only).unwrap();
    assert!(!ex.env_ready && !ex.can_run);
    assert_eq!(serde_json::to_value(&ex).unwrap()["kind"], "reviewOnly");
}

#[test]
fn env_before_prepared_is_invalid_input() {
    let store = Store::open_in_memory().unwrap();
    let (_, id) = one(&store);
    assert!(matches!(
        ExerciseRepo::env(&store, id),
        Err(Error::InvalidInput(_))
    ));
    assert!(matches!(
        ExerciseRepo::env(&store, Uuid::new_v4()),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn simple_setters() {
    let store = Store::open_in_memory().unwrap();
    let (_, id) = one(&store);
    prepare(&store, id, true);
    ExerciseRepo::set_env_ready(&store, id, false).unwrap();
    assert!(!ExerciseRepo::get(&store, id).unwrap().env_ready);
    ExerciseRepo::set_solution_revealed(&store, id).unwrap();
    assert!(ExerciseRepo::get(&store, id).unwrap().solution_revealed);
    ExerciseRepo::set_failed(&store, id, "no compila").unwrap();
    let ex = ExerciseRepo::get(&store, id).unwrap();
    assert_eq!(ex.status, ExerciseStatus::Failed);
    assert_eq!(ex.note.as_deref(), Some("no compila"));
    ExerciseRepo::set_status(&store, id, ExerciseStatus::Ready).unwrap();
    assert_eq!(
        ExerciseRepo::get(&store, id).unwrap().status,
        ExerciseStatus::Ready
    );
    ExerciseRepo::delete(&store, id).unwrap();
    assert!(matches!(
        ExerciseRepo::get(&store, id),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        ExerciseRepo::delete(&store, id),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn deleting_section_keeps_exercise_without_section() {
    let store = Store::open_in_memory().unwrap();
    let (learning, sections) = plan(&store);
    let ex = ExerciseRepo::add_outlines(&store, learning, Some(sections[0]), vec![outline("A")])
        .unwrap()
        .remove(0);
    assert_eq!(ex.section_id, Some(sections[0]));
    store
        .with_conn(|c| {
            c.execute(
                "DELETE FROM sections WHERE id = ?1",
                [sections[0].to_string()],
            )
        })
        .unwrap();
    assert_eq!(ExerciseRepo::get(&store, ex.id).unwrap().section_id, None);
}

#[test]
fn deleting_learning_cascades() {
    let store = Store::open_in_memory().unwrap();
    let (learning, id) = one(&store);
    ExerciseRepo::add_attempt(&store, id, attempt(AttemptKind::Run, None, "o")).unwrap();
    ExerciseRepo::add_message(&store, id, MessageRole::User, "m").unwrap();
    ExerciseRepo::add_review(&store, id, "r").unwrap();
    LearningRepo::delete(&store, learning).unwrap();
    for table in [
        "exercises",
        "exercise_attempts",
        "exercise_messages",
        "exercise_reviews",
    ] {
        assert_eq!(count(&store, &format!("SELECT count(*) FROM {table}")), 0);
    }
}

#[test]
fn list_for_learning_orders_orphans_last() {
    let store = Store::open_in_memory().unwrap();
    let (learning, sections) = plan(&store);
    let add = |section, title| {
        ExerciseRepo::add_outlines(&store, learning, section, vec![outline(title)]).unwrap();
    };
    add(None, "huérfano");
    add(Some(sections[1]), "s2-1");
    add(Some(sections[0]), "s1-1");
    add(Some(sections[1]), "s2-2");
    add(Some(sections[0]), "s1-2");
    let titles: Vec<String> = ExerciseRepo::list_for_learning(&store, learning)
        .unwrap()
        .into_iter()
        .map(|e| e.title)
        .collect();
    assert_eq!(titles, ["s1-1", "s1-2", "s2-1", "s2-2", "huérfano"]);
}

#[test]
fn unknown_enum_values_fall_back() {
    let store = Store::open_in_memory().unwrap();
    let (_, id) = one(&store);
    store
        .with_conn(|c| {
            c.execute(
                "UPDATE exercises SET difficulty = 'x', status = 'y', kind = 'z' WHERE id = ?1",
                [id.to_string()],
            )?;
            Ok(())
        })
        .unwrap();
    let ex = ExerciseRepo::get(&store, id).unwrap();
    assert_eq!(ex.difficulty, Difficulty::Medium);
    assert_eq!(ex.status, ExerciseStatus::Outlined);
    assert_eq!(ex.kind, Some(ExerciseKind::Tested));
    assert_eq!(serde_json::to_value(ex.status).unwrap(), json!("outlined"));
}

#[test]
fn exercise_data_dir_is_under_data_dir() {
    let paths = learn_core::paths::AppPaths::at("/d".into());
    let id = Uuid::new_v4();
    assert_eq!(
        paths.exercise_data_dir(id),
        std::path::PathBuf::from(format!("/d/exercises/{id}"))
    );
}

#[test]
fn add_outlines_for_a_missing_section_is_not_found() {
    let store = Store::open_in_memory().unwrap();
    let (learning, _) = plan(&store);
    let result =
        ExerciseRepo::add_outlines(&store, learning, Some(Uuid::new_v4()), vec![outline("A")]);
    assert!(matches!(result, Err(Error::NotFound(_))), "{result:?}");
    assert!(
        ExerciseRepo::list_for_learning(&store, learning)
            .unwrap()
            .is_empty()
    );
}

/// Una operación que termina después de borrar su ejercicio no puede
/// escribir: cada escritura tardía es `NotFound`, no un error de la base.
#[test]
fn late_writes_on_a_deleted_exercise_are_not_found() {
    let store = Store::open_in_memory().unwrap();
    let (_, id) = one(&store);
    ExerciseRepo::delete(&store, id).unwrap();
    let not_found = |r: learn_core::Result<()>| matches!(r, Err(Error::NotFound(_)));
    assert!(not_found(
        ExerciseRepo::add_attempt(&store, id, attempt(AttemptKind::Check, Some(true), "o"))
            .map(|_| ())
    ));
    assert!(not_found(
        ExerciseRepo::add_message(&store, id, MessageRole::Assistant, "m").map(|_| ())
    ));
    assert!(not_found(
        ExerciseRepo::add_review(&store, id, "r").map(|_| ())
    ));
    assert!(not_found(ExerciseRepo::set_prepared(
        &store,
        id,
        &prepared(true)
    )));
    assert!(not_found(ExerciseRepo::set_env_ready(&store, id, false)));
    assert!(not_found(ExerciseRepo::set_solution_revealed(&store, id)));
    for table in ["exercise_attempts", "exercise_messages", "exercise_reviews"] {
        assert_eq!(count(&store, &format!("SELECT COUNT(*) FROM {table}")), 0);
    }
}

/// Solo los 20 intentos más recientes guardan la salida; los demás siguen
/// contando (sin salida).
#[test]
fn old_attempts_lose_their_output() {
    let store = Store::open_in_memory().unwrap();
    let (_, id) = one(&store);
    prepare(&store, id, true);
    for n in 0..25 {
        let out = format!("salida {n}");
        ExerciseRepo::add_attempt(&store, id, attempt(AttemptKind::Run, None, &out)).unwrap();
    }
    assert_eq!(count(&store, "SELECT COUNT(*) FROM exercise_attempts"), 25);
    assert_eq!(
        count(
            &store,
            "SELECT COUNT(*) FROM exercise_attempts WHERE output <> ''"
        ),
        20
    );
    let detail = ExerciseRepo::detail(&store, id).unwrap();
    assert_eq!(detail.attempts.len(), 20);
    assert_eq!(detail.attempts[0].output, "salida 24");
    assert_eq!(detail.attempts[19].output, "salida 5");
}
