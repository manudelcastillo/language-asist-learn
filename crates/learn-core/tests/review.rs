//! Repaso desde la fachada: apuntar conceptos ("Me cuesta"), la detección
//! automática al comprobar, aceptar y descartar, calificar y rehacer un
//! ejercicio.

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use common::TestApp;
use learn_core::exercise_fs::{ExerciseFiles, FileSpec};
use learn_core::exercises::{
    Difficulty, ExerciseEnv, ExerciseKind, ExerciseRepo, OutlineDraft, PreparedExercise,
};
use learn_core::learnings::{LearningRepo, SectionDraft};
use learn_core::ops::{Operation, OperationStatus};
use learn_core::review::local_today;
use learn_core::runner::{FakeCall, RunOutput, RunnerError, Scripted};
use learn_core::settings::UiLanguage;
use learn_core::store::Store;
use learn_core::{
    CardInput, ConceptKind, ConceptSource, ConceptStatus, Error, Grade, ReviewSummary,
    SuggestionReason,
};
use time::Duration as Days;
use uuid::Uuid;

const STATEMENT: &str = "# Suma\n";
const STARTER: &str = "def add(a, b):\n    pass\n";
const SOLUTION: &str = "def add(a, b):\n    return a + b\n";
const TEST: &str = "import add\n";

struct Harness {
    t: TestApp,
    learning_id: Uuid,
    section_id: Uuid,
}

fn spec(path: &str, content: &str) -> FileSpec {
    FileSpec {
        path: path.into(),
        content: content.into(),
    }
}

fn harness() -> Harness {
    let t = common::test_app();
    let store = Store::open(&t.paths.db_path).unwrap();
    let learning = LearningRepo::create(
        &store,
        "Storybook",
        None,
        None,
        UiLanguage::Es,
        None,
        &[SectionDraft {
            title: "Historias".into(),
            goal: "g".into(),
            concepts: vec!["argTypes".into(), "decorators".into()],
        }],
    )
    .unwrap();
    let section_id = LearningRepo::detail(&store, learning.id).unwrap().sections[0].id;
    Harness {
        t,
        learning_id: learning.id,
        section_id,
    }
}

impl Harness {
    fn store(&self) -> Store {
        Store::open(&self.t.paths.db_path).unwrap()
    }

    fn outlined(&self, title: &str) -> Uuid {
        ExerciseRepo::add_outlines(
            &self.store(),
            self.learning_id,
            Some(self.section_id),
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

    /// Un ejercicio `tested` preparado a mano, con su carpeta, su carpeta
    /// interna y su imagen de entorno.
    fn prepared(&self, title: &str) -> (Uuid, PathBuf) {
        let id = self.outlined(title);
        let workspace = self.t.dir.path().join("trabajo").join(id.to_string());
        let internal = self.t.paths.exercise_data_dir(id);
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
                env: Some(ExerciseEnv {
                    image: "python:3.13".into(),
                    workdir: "/work".into(),
                    install_command: None,
                    test_command: Some("python -m unittest".into()),
                    run_command: Some("python add.py".into()),
                    timeout_seconds: 30,
                }),
                workspace_path: workspace.to_string_lossy().into_owned(),
            },
        )
        .unwrap();
        self.t.runtime.add_image(&format!("lal-exercise-{id}"));
        (id, workspace)
    }

    /// "Comprobar" con el resultado dado, hasta que termina.
    async fn check(&self, id: Uuid, out: RunOutput) {
        self.t.runtime.push_run(Scripted::Return(Ok(out)));
        let op = self.t.app.start_check(id).await.unwrap();
        let op = finished(&self.t, op).await;
        assert_eq!(op.status, OperationStatus::Done, "{op:?}");
    }

    async fn failed_check(&self, id: Uuid) {
        self.check(id, exit(1)).await;
    }

    /// Lanza "Comprobar" con un contenedor que no termina hasta cancelarlo
    /// y espera a que llegue al motor.
    async fn blocked_check(&self, id: Uuid) -> Uuid {
        let scripted: Scripted<Result<RunOutput, RunnerError>> = Scripted::BlockUntilCancelled;
        self.t.runtime.push_run(scripted);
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

    fn concept_for(&self, exercise_id: Uuid) -> Option<learn_core::Concept> {
        self.t
            .app
            .concepts()
            .unwrap()
            .into_iter()
            .find(|c| c.exercise_id == Some(exercise_id))
    }
}

fn exit(code: i64) -> RunOutput {
    RunOutput {
        exit_code: Some(code),
        output: "salida".into(),
        duration_ms: 7,
        timed_out: false,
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

fn is_invalid<T: std::fmt::Debug>(result: &learn_core::Result<T>) -> bool {
    matches!(result, Err(Error::InvalidInput(_)))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

// ------------------------------------------------------ "Me cuesta" (lección)

#[test]
fn section_concepts_are_trimmed_and_deduplicated() {
    let h = harness();
    let app = &h.t.app;
    let added = app
        .add_section_concepts(
            h.section_id,
            vec!["argTypes".into(), "ARGTYPES ".into(), "".into()],
            None,
        )
        .unwrap();
    assert_eq!(added.len(), 1);
    let concept = &added[0];
    assert_eq!(concept.name, "argTypes");
    assert_eq!(concept.kind, ConceptKind::Theory);
    assert_eq!(concept.status, ConceptStatus::Active);
    assert_eq!(concept.source, ConceptSource::Manual);
    assert_eq!(concept.section_id, Some(h.section_id));
    assert_eq!(concept.learning_id, h.learning_id);
    assert_eq!((concept.level, concept.due_on), (0, local_today()));
    assert_eq!(concept.note, None);

    // Repetir con una nota nueva no duplica: le añade la nota.
    let again = app
        .add_section_concepts(
            h.section_id,
            vec!["argtypes".into()],
            Some("  ¿controles?  ".into()),
        )
        .unwrap();
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].id, concept.id);
    assert_eq!(again[0].note.as_deref(), Some("¿controles?"));
    // La misma nota otra vez no cambia nada; una distinta se suma.
    app.add_section_concepts(
        h.section_id,
        vec!["argTypes".into()],
        Some("¿controles?".into()),
    )
    .unwrap();
    let more = app
        .add_section_concepts(
            h.section_id,
            vec!["argTypes".into()],
            Some("¿y los tipos?".into()),
        )
        .unwrap();
    assert_eq!(
        more[0].note.as_deref(),
        Some("¿controles?\n\n¿y los tipos?")
    );
    assert_eq!(app.concepts().unwrap().len(), 1);

    // Varios nombres a la vez, cada uno con la nota.
    let two = app
        .add_section_concepts(
            h.section_id,
            vec!["decorators".into(), "loaders".into()],
            Some("todo".into()),
        )
        .unwrap();
    let names: Vec<_> = two.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["decorators", "loaders"]);
    assert!(two.iter().all(|c| c.note.as_deref() == Some("todo")));
    assert_eq!(app.concepts().unwrap().len(), 3);
}

/// Mayúsculas fuera del ASCII: "Índices" e "índices" son el mismo concepto,
/// en la misma llamada y en llamadas separadas.
#[test]
fn section_concepts_ignore_non_ascii_case() {
    let h = harness();
    let app = &h.t.app;
    let first = app
        .add_section_concepts(h.section_id, vec!["Índices".into(), "ÍNDICES".into()], None)
        .unwrap();
    assert_eq!(first.len(), 1);
    let again = app
        .add_section_concepts(h.section_id, vec!["índices".into()], Some("nota".into()))
        .unwrap();
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].id, first[0].id);
    assert_eq!(again[0].name, "Índices");
    assert_eq!(again[0].note.as_deref(), Some("nota"));
    assert_eq!(app.concepts().unwrap().len(), 1);
}

#[test]
fn section_concept_from_text_only() {
    let h = harness();
    let note: String = "á".repeat(120);
    let added =
        h.t.app
            .add_section_concepts(h.section_id, vec!["  ".into()], Some(note.clone()))
            .unwrap();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].name.chars().count(), 80);
    assert_eq!(added[0].name, "á".repeat(80));
    assert_eq!(added[0].note.as_deref(), Some(note.as_str()));
}

#[test]
fn section_concepts_need_a_name_or_a_note() {
    let h = harness();
    let app = &h.t.app;
    assert!(is_invalid(&app.add_section_concepts(
        h.section_id,
        vec![],
        None
    )));
    assert!(is_invalid(&app.add_section_concepts(
        h.section_id,
        vec![" ".into()],
        Some("   ".into())
    )));
    let missing = app.add_section_concepts(Uuid::new_v4(), vec!["x".into()], None);
    assert!(matches!(missing, Err(Error::NotFound(_))), "{missing:?}");
    assert!(app.concepts().unwrap().is_empty());
}

// ---------------------------------------------------- "Me cuesta" (ejercicio)

#[tokio::test(flavor = "multi_thread")]
async fn exercise_concept_needs_a_prepared_exercise() {
    let h = harness();
    let outlined = h.outlined("Sin preparar");
    assert!(is_invalid(&h.t.app.add_exercise_concept(outlined)));
    assert!(h.t.app.concepts().unwrap().is_empty());

    let (id, _) = h.prepared("Historias con args");
    let concept = h.t.app.add_exercise_concept(id).unwrap();
    assert_eq!(concept.kind, ConceptKind::Practice);
    assert_eq!(concept.status, ConceptStatus::Active);
    assert_eq!(concept.source, ConceptSource::Manual);
    assert_eq!(concept.name, "Historias con args");
    assert_eq!(concept.exercise_id, Some(id));
    assert_eq!(concept.section_id, Some(h.section_id));
    assert_eq!((concept.level, concept.due_on), (0, local_today()));

    let again = h.t.app.add_exercise_concept(id).unwrap();
    assert_eq!(again.id, concept.id);
    assert_eq!(h.t.app.concepts().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn exercise_concept_activates_a_dismissed_suggestion() {
    let h = harness();
    let (id, _) = h.prepared("Suma");
    h.failed_check(id).await;
    h.failed_check(id).await;
    let suggested = h.concept_for(id).expect("sugerido");
    let dismissed = h.t.app.dismiss_concept(suggested.id).unwrap();
    assert_eq!(dismissed.status, ConceptStatus::Dismissed);

    let active = h.t.app.add_exercise_concept(id).unwrap();
    assert_eq!(active.id, suggested.id);
    assert_eq!(active.status, ConceptStatus::Active);
    assert_eq!((active.level, active.due_on), (0, local_today()));
}

// -------------------------------------------------------------- detección

#[tokio::test(flavor = "multi_thread")]
async fn two_failed_checks_suggest_a_practice_concept() {
    let h = harness();
    let (id, _) = h.prepared("Suma");
    h.failed_check(id).await;
    assert!(h.concept_for(id).is_none(), "uno solo no basta");
    // Un tiempo agotado no cuenta.
    h.check(
        id,
        RunOutput {
            exit_code: None,
            output: "colgado".into(),
            duration_ms: 30_000,
            timed_out: true,
        },
    )
    .await;
    assert!(h.concept_for(id).is_none(), "el tiempo agotado no cuenta");
    // Ni un "Comprobar" que pasa.
    h.check(id, exit(0)).await;
    assert!(h.concept_for(id).is_none());

    h.failed_check(id).await;
    let concept = h.concept_for(id).expect("sugerido tras el segundo fallo");
    assert_eq!(concept.kind, ConceptKind::Practice);
    assert_eq!(concept.status, ConceptStatus::Suggested);
    assert_eq!(concept.source, ConceptSource::Auto);
    assert_eq!(concept.reason, Some(SuggestionReason::FailedChecks));
    assert_eq!(concept.name, "Suma");
    assert_eq!(
        h.t.app.review_summary().unwrap(),
        ReviewSummary {
            due: 0,
            suggested: 1
        }
    );
    assert!(h.t.app.due_concepts().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dismissed_suggestion_is_never_suggested_again() {
    let h = harness();
    let (id, _) = h.prepared("Suma");
    h.failed_check(id).await;
    h.failed_check(id).await;
    let concept = h.concept_for(id).unwrap();
    h.t.app.dismiss_concept(concept.id).unwrap();
    h.failed_check(id).await;
    let all = h.t.app.concepts().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].status, ConceptStatus::Dismissed);
}

#[tokio::test(flavor = "multi_thread")]
async fn accept_and_dismiss_suggestions() {
    let h = harness();
    let (id, _) = h.prepared("Suma");
    h.failed_check(id).await;
    h.failed_check(id).await;
    let concept = h.concept_for(id).unwrap();

    let accepted = h.t.app.accept_concept(concept.id).unwrap();
    assert_eq!(accepted.status, ConceptStatus::Active);
    assert_eq!((accepted.level, accepted.due_on), (0, local_today()));
    assert_eq!(h.t.app.due_concepts().unwrap().len(), 1);
    assert_eq!(
        h.t.app.review_summary().unwrap(),
        ReviewSummary {
            due: 1,
            suggested: 0
        }
    );
    // Un activo no se descarta: se borra.
    assert!(is_invalid(&h.t.app.dismiss_concept(concept.id)));
    let missing = h.t.app.accept_concept(Uuid::new_v4());
    assert!(matches!(missing, Err(Error::NotFound(_))), "{missing:?}");
}

// ------------------------------------------------------------- calificar

#[test]
fn grade_again_moves_the_concept_to_tomorrow() {
    let h = harness();
    let app = &h.t.app;
    let concept = app
        .add_section_concepts(h.section_id, vec!["argTypes".into()], None)
        .unwrap()
        .remove(0);
    assert_eq!(app.due_concepts().unwrap().len(), 1);

    let graded = app.grade_concept(concept.id, Grade::Again).unwrap();
    let today = local_today();
    assert_eq!((graded.level, graded.due_on), (0, today + Days::days(1)));
    assert_eq!(graded.review_count, 1);
    assert!(graded.reviewed_at.is_some());
    assert!(app.due_concepts().unwrap().is_empty());
    assert_eq!(
        app.review_summary().unwrap(),
        ReviewSummary {
            due: 0,
            suggested: 0
        }
    );

    let good = app.grade_concept(concept.id, Grade::Good).unwrap();
    assert_eq!((good.level, good.due_on), (1, today + Days::days(1)));
    let easy = app.grade_concept(concept.id, Grade::Easy).unwrap();
    assert_eq!((easy.level, easy.due_on), (3, today + Days::days(7)));
    assert_eq!(easy.review_count, 3);

    let restarted = app.restart_concept(concept.id).unwrap();
    assert_eq!((restarted.level, restarted.due_on), (0, today));
    assert_eq!(app.due_concepts().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn grade_needs_an_existing_active_concept() {
    let h = harness();
    let app = &h.t.app;
    let concept = app
        .add_section_concepts(h.section_id, vec!["argTypes".into()], None)
        .unwrap()
        .remove(0);
    app.delete_concept(concept.id).unwrap();
    let gone = app.grade_concept(concept.id, Grade::Good);
    assert!(matches!(gone, Err(Error::NotFound(_))), "{gone:?}");
    let gone = app.delete_concept(concept.id);
    assert!(matches!(gone, Err(Error::NotFound(_))), "{gone:?}");

    let (id, _) = h.prepared("Suma");
    h.failed_check(id).await;
    h.failed_check(id).await;
    let suggested = h.concept_for(id).unwrap();
    assert!(is_invalid(&app.grade_concept(suggested.id, Grade::Good)));
    assert!(is_invalid(&app.restart_concept(suggested.id)));
    assert_eq!(h.concept_for(id).unwrap().review_count, 0);
}

// ------------------------------------------------------- editar y tarjetas

#[test]
fn update_and_cards() {
    let h = harness();
    let app = &h.t.app;
    let concept = app
        .add_section_concepts(h.section_id, vec!["argTypes".into()], Some("n".into()))
        .unwrap()
        .remove(0);

    let edited = app
        .update_concept(concept.id, "  Controles  ".into(), Some("  ".into()))
        .unwrap();
    assert_eq!(edited.name, "Controles");
    assert_eq!(edited.note, None);
    assert!(is_invalid(&app.update_concept(
        concept.id,
        " ".into(),
        None
    )));

    let card = |q: &str, a: &str| CardInput {
        question: q.into(),
        answer: a.into(),
    };
    let with_cards = app
        .set_concept_cards(concept.id, vec![card(" ¿a? ", " **a** "), card("¿b?", "b")])
        .unwrap();
    let got: Vec<_> = with_cards
        .cards
        .iter()
        .map(|c| (c.position, c.question.as_str(), c.answer.as_str()))
        .collect();
    assert_eq!(got, [(1, "¿a?", "**a**"), (2, "¿b?", "b")]);
    assert!(is_invalid(&app.set_concept_cards(
        concept.id,
        vec![
            card("1", "1"),
            card("2", "2"),
            card("3", "3"),
            card("4", "4")
        ]
    )));
    assert!(is_invalid(
        &app.set_concept_cards(concept.id, vec![card("¿?", " ")])
    ));
    assert_eq!(app.concepts().unwrap()[0].cards.len(), 2);
    let none = app.set_concept_cards(concept.id, vec![]).unwrap();
    assert!(none.cards.is_empty());
}

// --------------------------------------------------------- repaso práctico

#[tokio::test(flavor = "multi_thread")]
async fn begin_practice_review_resets_the_files_and_records_the_start() {
    let h = harness();
    let (id, workspace) = h.prepared("Suma");
    let concept = h.t.app.add_exercise_concept(id).unwrap();
    assert_eq!(concept.review_started_at, None);
    std::fs::write(workspace.join("add.py"), "MI-CODIGO").unwrap();

    let backup =
        h.t.app
            .begin_practice_review(concept.id)
            .unwrap()
            .expect("con copia");
    assert!(backup.starts_with("_copia-"), "{backup}");
    assert_eq!(read(&workspace.join(&backup).join("add.py")), "MI-CODIGO");
    assert_eq!(read(&workspace.join("add.py")), STARTER);
    let started = h.concept_for(id).unwrap().review_started_at;
    assert!(started.is_some());

    // Calificar limpia la hora de inicio.
    let graded = h.t.app.grade_concept(concept.id, Grade::Good).unwrap();
    assert_eq!(graded.review_started_at, None);
}

/// Review Focus 1: con un "Comprobar" en curso, falla igual que
/// "Restablecer" y no toca nada.
#[tokio::test(flavor = "multi_thread")]
async fn begin_practice_review_refuses_while_checking() {
    let h = harness();
    let (id, workspace) = h.prepared("Suma");
    let concept = h.t.app.add_exercise_concept(id).unwrap();
    std::fs::write(workspace.join("add.py"), "MI-CODIGO").unwrap();
    let op = h.blocked_check(id).await;

    let reset = h.t.app.reset_exercise(id).unwrap_err();
    let review = h.t.app.begin_practice_review(concept.id).unwrap_err();
    assert!(matches!(review, Error::InvalidInput(_)), "{review:?}");
    assert_eq!(review.to_string(), reset.to_string());
    assert_eq!(read(&workspace.join("add.py")), "MI-CODIGO");
    assert_eq!(h.concept_for(id).unwrap().review_started_at, None);

    h.t.app.cancel_operation(op).unwrap();
    finished(&h.t, op).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn begin_practice_review_needs_an_active_practice_concept() {
    let h = harness();
    let theory =
        h.t.app
            .add_section_concepts(h.section_id, vec!["argTypes".into()], None)
            .unwrap()
            .remove(0);
    assert!(is_invalid(&h.t.app.begin_practice_review(theory.id)));

    let (id, _) = h.prepared("Suma");
    h.failed_check(id).await;
    h.failed_check(id).await;
    let suggested = h.concept_for(id).unwrap();
    assert!(is_invalid(&h.t.app.begin_practice_review(suggested.id)));
    let missing = h.t.app.begin_practice_review(Uuid::new_v4());
    assert!(matches!(missing, Err(Error::NotFound(_))), "{missing:?}");
}

// --------------------------------------------------- borrar el ejercicio

#[tokio::test(flavor = "multi_thread")]
async fn deleting_the_exercise_turns_its_concept_into_theory() {
    let h = harness();
    let (active_ex, _) = h.prepared("Suma");
    let (suggested_ex, _) = h.prepared("Resta");
    let concept = h.t.app.add_exercise_concept(active_ex).unwrap();
    h.failed_check(suggested_ex).await;
    h.failed_check(suggested_ex).await;
    assert!(h.concept_for(suggested_ex).is_some());

    h.t.app.delete_exercise(active_ex).await.unwrap();
    h.t.app.delete_exercise(suggested_ex).await.unwrap();

    let all = h.t.app.concepts().unwrap();
    assert_eq!(all.len(), 1, "la sugerencia se va con su ejercicio");
    let kept = &all[0];
    assert_eq!(kept.id, concept.id);
    assert_eq!(kept.kind, ConceptKind::Theory);
    assert_eq!(kept.status, ConceptStatus::Active);
    assert_eq!(kept.exercise_id, None);
    assert_eq!(kept.name, "Suma");
}

// ---------------------------------------------------------------- resumen

#[tokio::test(flavor = "multi_thread")]
async fn summary_counts_due_today_and_suggestions() {
    let h = harness();
    let app = &h.t.app;
    assert_eq!(
        app.review_summary().unwrap(),
        ReviewSummary {
            due: 0,
            suggested: 0
        }
    );
    let added = app
        .add_section_concepts(
            h.section_id,
            vec!["argTypes".into(), "decorators".into()],
            None,
        )
        .unwrap();
    app.grade_concept(added[1].id, Grade::Good).unwrap();
    let (id, _) = h.prepared("Suma");
    h.failed_check(id).await;
    h.failed_check(id).await;

    assert_eq!(
        app.review_summary().unwrap(),
        ReviewSummary {
            due: 1,
            suggested: 1
        }
    );
    let due: Vec<_> = app
        .due_concepts()
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(due, [added[0].id]);
    assert_eq!(app.concepts().unwrap().len(), 3);
}
