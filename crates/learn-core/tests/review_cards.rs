//! Tarjetas de repaso escritas por la IA, como operación `cards` en segundo
//! plano.

use std::sync::Arc;
use std::time::Duration;

use learn_core::exercises::{
    Difficulty, ExerciseEnv, ExerciseKind, ExerciseRepo, OutlineDraft, PreparedExercise,
};
use learn_core::learnings::{LearningRepo, SectionDraft};
use learn_core::ops::{Operation, OperationKind, OperationStatus};
use learn_core::profile::{KnownLanguage, LearnerProfileInput, Level};
use learn_core::secrets::MemorySecretStore;
use learn_core::settings::{AiSettings, AppSettings, ProviderKind, UiLanguage};
use learn_core::store::Store;
use learn_core::{App, CardInput, Concept, Error};
use serde_json::{Value, json};
use tempfile::TempDir;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const DB_FILE: &str = "app.db";
const CONTENT: &str = "MARCADOR-CONTENIDO: los decoradores envuelven las historias.";

struct Harness {
    dir: TempDir,
    server: MockServer,
    app: App,
    learning_id: Uuid,
    section_id: Uuid,
}

/// App con la IA apuntando al servidor falso, perfil y un plan con una
/// sección con contenido, pero **sin key**: lo que se apunte aquí no lanza
/// tarjetas hasta llamar a [`Harness::with_key`].
async fn harness() -> Harness {
    let server = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join(DB_FILE)).unwrap();
    let app = App::with_runtime(
        store,
        Arc::new(MemorySecretStore::default()),
        Arc::new(learn_core::ops::NullSink),
        Arc::new(learn_core::runner::FakeRuntime::new()),
        learn_core::paths::AppPaths::at(dir.path().to_path_buf()),
    );
    app.save_settings(AppSettings {
        ui_language: UiLanguage::En,
        content_language: None,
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
    let store = Store::open(&dir.path().join(DB_FILE)).unwrap();
    let learning = LearningRepo::create(
        &store,
        "Storybook",
        None,
        None,
        UiLanguage::Es,
        None,
        &[SectionDraft {
            title: "MARCADOR-TITULO".into(),
            goal: "MARCADOR-OBJETIVO".into(),
            concepts: vec!["decorators".into()],
        }],
    )
    .unwrap();
    let section_id = LearningRepo::detail(&store, learning.id).unwrap().sections[0].id;
    LearningRepo::set_section_content(&store, section_id, CONTENT).unwrap();
    Harness {
        dir,
        server,
        app,
        learning_id: learning.id,
        section_id,
    }
}

impl Harness {
    fn store(&self) -> Store {
        Store::open(&self.dir.path().join(DB_FILE)).unwrap()
    }

    fn with_key(&self) {
        self.app
            .set_api_key(ProviderKind::Anthropic, "sk-ant-test".into())
            .unwrap();
    }

    /// Un concepto teórico apuntado con "Me cuesta".
    fn concept(&self, name: &str, note: Option<&str>) -> Concept {
        self.app
            .add_section_concepts(self.section_id, vec![name.into()], note.map(Into::into))
            .unwrap()
            .remove(0)
    }

    fn cards_ops(&self) -> Vec<Operation> {
        self.app
            .operations()
            .into_iter()
            .filter(|op| op.kind == OperationKind::Cards)
            .collect()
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

    fn saved(&self, id: Uuid) -> Vec<(u32, String, String)> {
        self.app
            .concepts()
            .unwrap()
            .into_iter()
            .find(|c| c.id == id)
            .unwrap()
            .cards
            .into_iter()
            .map(|c| (c.position, c.question, c.answer))
            .collect()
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

    fn usage_rows(&self) -> Vec<(String, Option<String>, i64)> {
        self.store()
            .with_conn(|c| {
                let mut stmt = c.prepare(
                    "SELECT operation, learning_id, input_tokens FROM ai_usage ORDER BY rowid",
                )?;
                stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .collect()
            })
            .unwrap()
    }
}

fn reply(text: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "content": [{"type": "text", "text": text}],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 100, "output_tokens": 10},
    }))
}

fn cards(pairs: &[(&str, &str)]) -> ResponseTemplate {
    let cards: Vec<Value> = pairs
        .iter()
        .map(|(q, a)| json!({"question": q, "answer": a}))
        .collect();
    reply(&json!({ "cards": cards }).to_string())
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

#[tokio::test(flavor = "multi_thread")]
async fn two_cards_are_saved_in_order_with_their_usage() {
    let h = harness().await;
    let concept = h.concept("MARCADOR-NOMBRE", Some("MARCADOR-NOTA"));
    h.with_key();
    script(
        &h.server,
        vec![cards(&[
            ("  ¿Qué es un decorador?  ", " Una **envoltura**. "),
            ("¿Dónde se declara?", "En `preview.ts`."),
        ])],
    )
    .await;

    let id = h.app.start_concept_cards(concept.id).unwrap();
    let op = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Done, "{op:?}");
    assert_eq!(op.kind, OperationKind::Cards);
    assert_eq!(op.concept_id, Some(concept.id));
    assert_eq!(op.learning_id, Some(h.learning_id));
    assert_eq!(op.usage.input_tokens, 100);
    assert_eq!(
        h.saved(concept.id),
        [
            (
                1,
                "¿Qué es un decorador?".to_owned(),
                "Una **envoltura**.".to_owned()
            ),
            (
                2,
                "¿Dónde se declara?".to_owned(),
                "En `preview.ts`.".to_owned()
            ),
        ]
    );
    assert_eq!(
        h.usage_rows(),
        [("cards".to_owned(), Some(h.learning_id.to_string()), 100)]
    );
    // El contexto: concepto, sección, perfil e idioma de la interfaz.
    let requests = h.requests().await;
    assert_eq!(requests.len(), 1);
    let body = requests[0].to_string();
    for marker in [
        "MARCADOR-NOMBRE",
        "MARCADOR-NOTA",
        "MARCADOR-TITULO",
        "MARCADOR-OBJETIVO",
        "MARCADOR-CONTENIDO",
        "MARCADOR-PERFIL",
        "English",
    ] {
        assert!(body.contains(marker), "falta {marker} en {body}");
    }
    assert_eq!(requests[0]["max_tokens"], 2000);
}

#[tokio::test(flavor = "multi_thread")]
async fn keeps_the_first_three_non_empty_cards() {
    let h = harness().await;
    let concept = h.concept("decorators", None);
    h.with_key();
    script(
        &h.server,
        vec![cards(&[
            ("q1", "a1"),
            ("  ", "sin pregunta"),
            ("q2", "a2"),
            ("sin respuesta", ""),
            ("q3", "a3"),
            ("q4", "a4"),
        ])],
    )
    .await;

    let id = h.app.start_concept_cards(concept.id).unwrap();
    assert_eq!(h.finished(id).await.status, OperationStatus::Done);
    let questions: Vec<_> = h.saved(concept.id).into_iter().map(|c| c.1).collect();
    assert_eq!(questions, ["q1", "q2", "q3"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn broken_json_fails_without_cards() {
    let h = harness().await;
    let concept = h.concept("decorators", None);
    h.with_key();
    script(&h.server, vec![reply("no json"), reply("tampoco")]).await;

    let id = h.app.start_concept_cards(concept.id).unwrap();
    let op = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Failed);
    let kind = op.error.unwrap().kind;
    assert!(kind.starts_with("ai."), "{kind}");
    assert!(h.saved(concept.id).is_empty());
    // Los dos intentos se gastaron igual.
    assert_eq!(
        h.usage_rows(),
        [("cards".to_owned(), Some(h.learning_id.to_string()), 200)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn all_empty_cards_fail_and_keep_the_existing_ones() {
    let h = harness().await;
    let concept = h.concept("decorators", None);
    h.app
        .set_concept_cards(
            concept.id,
            vec![CardInput {
                question: "previa".into(),
                answer: "respuesta".into(),
            }],
        )
        .unwrap();
    h.with_key();
    script(&h.server, vec![cards(&[("", "a"), ("q", " ")])]).await;

    let id = h.app.start_concept_cards(concept.id).unwrap();
    let op = h.finished(id).await;

    assert_eq!(op.status, OperationStatus::Failed);
    let kind = op.error.unwrap().kind;
    assert!(kind.starts_with("ai."), "{kind}");
    assert_eq!(
        h.saved(concept.id),
        [(1, "previa".to_owned(), "respuesta".to_owned())]
    );
    assert_eq!(h.usage_rows().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn never_two_at_once_for_the_same_concept() {
    let h = harness().await;
    let first = h.concept("decorators", None);
    let second = h.concept("loaders", None);
    h.with_key();
    script(
        &h.server,
        vec![
            cards(&[("q", "a")]).set_delay(Duration::from_millis(300)),
            cards(&[("q", "a")]).set_delay(Duration::from_millis(300)),
        ],
    )
    .await;

    let a = h.app.start_concept_cards(first.id).unwrap();
    let again = h.app.start_concept_cards(first.id);
    assert!(matches!(again, Err(Error::InvalidInput(_))), "{again:?}");
    assert_eq!(h.cards_ops().len(), 1);

    // Otro concepto sí, a la vez.
    let b = h.app.start_concept_cards(second.id).unwrap();
    let ops = h.cards_ops();
    assert_eq!(ops.len(), 2);
    assert!(ops.iter().all(|op| op.status == OperationStatus::Running));
    assert_eq!(h.finished(a).await.status, OperationStatus::Done);
    assert_eq!(h.finished(b).await.status, OperationStatus::Done);
    assert_eq!(h.requests().await.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_active_theory_concepts_and_a_configured_ai() {
    let h = harness().await;
    let concept = h.concept("decorators", None);
    // Sin key: el mismo error que las demás operaciones, sin operación.
    let missing = h.app.start_concept_cards(concept.id);
    assert!(
        matches!(missing, Err(Error::MissingApiKey { .. })),
        "{missing:?}"
    );
    h.with_key();
    let unknown = h.app.start_concept_cards(Uuid::new_v4());
    assert!(matches!(unknown, Err(Error::NotFound(_))), "{unknown:?}");

    // Un práctico no tiene tarjetas.
    let store = h.store();
    let exercise = ExerciseRepo::add_outlines(
        &store,
        h.learning_id,
        Some(h.section_id),
        vec![OutlineDraft {
            title: "Préstamos".into(),
            goal: "g".into(),
            difficulty: Difficulty::Easy,
        }],
    )
    .unwrap()[0]
        .id;
    ExerciseRepo::set_prepared(
        &store,
        exercise,
        &PreparedExercise {
            kind: ExerciseKind::Tested,
            note: None,
            statement: "# E".into(),
            env: Some(ExerciseEnv {
                image: "python:3.13".into(),
                workdir: "/work".into(),
                install_command: None,
                test_command: Some("python -m unittest".into()),
                run_command: None,
                timeout_seconds: 30,
            }),
            workspace_path: "/tmp/no-se-usa".into(),
        },
    )
    .unwrap();
    let practice = h.app.add_exercise_concept(exercise).unwrap();
    let refused = h.app.start_concept_cards(practice.id);
    assert!(
        matches!(refused, Err(Error::InvalidInput(_))),
        "{refused:?}"
    );

    assert!(h.cards_ops().is_empty());
    assert!(h.requests().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn adding_concepts_launches_cards_for_the_new_ones() {
    let h = harness().await;
    // Sin key, los conceptos se apuntan igual y quedan sin tarjetas.
    let existing = h.concept("decorators", None);
    assert!(h.cards_ops().is_empty());

    h.with_key();
    script(&h.server, vec![cards(&[("q", "a")]), cards(&[("q", "a")])]).await;
    let added = h
        .app
        .add_section_concepts(
            h.section_id,
            vec!["Decorators".into(), "loaders".into(), "args".into()],
            None,
        )
        .unwrap();
    assert_eq!(added.len(), 3);
    assert_eq!(added[0].id, existing.id);

    let ops = h.cards_ops();
    let mut launched: Vec<_> = ops.iter().map(|op| op.concept_id.unwrap()).collect();
    launched.sort();
    let mut new: Vec<_> = vec![added[1].id, added[2].id];
    new.sort();
    assert_eq!(launched, new);
    for op in ops {
        assert_eq!(h.finished(op.id).await.status, OperationStatus::Done);
    }
    assert_eq!(h.saved(added[1].id).len(), 1);
    assert!(h.saved(existing.id).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn deleting_the_concept_cancels_its_cards() {
    let h = harness().await;
    let concept = h.concept("decorators", None);
    let other = h.concept("loaders", None);
    h.with_key();
    script(
        &h.server,
        vec![
            cards(&[("q", "a")]).set_delay(Duration::from_millis(500)),
            cards(&[("q", "a")]).set_delay(Duration::from_millis(500)),
        ],
    )
    .await;
    let id = h.app.start_concept_cards(concept.id).unwrap();
    let kept = h.app.start_concept_cards(other.id).unwrap();

    h.app.delete_concept(concept.id).unwrap();

    assert_eq!(h.finished(id).await.status, OperationStatus::Cancelled);
    // La de otro concepto sigue.
    assert_eq!(h.finished(kept).await.status, OperationStatus::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn editing_the_cards_by_hand_wins_over_the_running_generation() {
    let h = harness().await;
    let concept = h.concept("decorators", None);
    h.with_key();
    script(
        &h.server,
        vec![cards(&[("de la IA", "a")]).set_delay(Duration::from_millis(300))],
    )
    .await;
    let id = h.app.start_concept_cards(concept.id).unwrap();

    h.app
        .set_concept_cards(
            concept.id,
            vec![CardInput {
                question: "mía".into(),
                answer: "respuesta".into(),
            }],
        )
        .unwrap();

    assert_eq!(h.finished(id).await.status, OperationStatus::Cancelled);
    // Ni después de que la IA habría respondido cambia lo guardado.
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(
        h.saved(concept.id),
        [(1, "mía".to_owned(), "respuesta".to_owned())]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_hand_edit_does_not_cancel_the_generation() {
    let h = harness().await;
    let concept = h.concept("decorators", None);
    h.with_key();
    script(
        &h.server,
        vec![cards(&[("de la IA", "a")]).set_delay(Duration::from_millis(200))],
    )
    .await;
    let id = h.app.start_concept_cards(concept.id).unwrap();
    let empty = CardInput {
        question: " ".into(),
        answer: "a".into(),
    };
    assert!(h.app.set_concept_cards(concept.id, vec![empty]).is_err());
    assert_eq!(h.finished(id).await.status, OperationStatus::Done);
    assert_eq!(h.saved(concept.id)[0].1, "de la IA");
}
