//! Propuesta de tres ejercicios para una sección del plan.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use learn_core::exercises::{Difficulty, Exercise, ExerciseRepo};
use learn_core::learnings::{LearningRepo, SectionDraft};
use learn_core::profile::{KnownLanguage, LearnerProfileInput, Level};
use learn_core::repos::Repo;
use learn_core::secrets::{MemorySecretStore, SecretStore};
use learn_core::settings::{AiSettings, AppSettings, UiLanguage};
use learn_core::store::Store;
use learn_core::{App, Error};
use serde_json::{Value, json};
use tempfile::TempDir;
use uuid::Uuid;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const DB_FILE: &str = "app.db";
const CONTENT: &str = "MARCADOR-CONTENIDO: los traits describen comportamiento compartido.";

struct Harness {
    dir: TempDir,
    _repo_dir: TempDir,
    server: MockServer,
    app: App,
    repo: Repo,
}

impl Harness {
    fn store(&self) -> Store {
        Store::open(&self.dir.path().join(DB_FILE)).unwrap()
    }

    /// Un plan del repo con notas, cuya primera sección tiene contenido.
    fn plan(&self) -> (Uuid, Uuid) {
        let drafts: Vec<SectionDraft> = (1..=5)
            .map(|i| SectionDraft {
                title: format!("Sección {i}"),
                goal: format!("Objetivo {i}"),
                concepts: vec![format!("concepto {i}")],
            })
            .collect();
        let learning = LearningRepo::create(
            &self.store(),
            "Rust",
            None,
            Some(self.repo.id),
            UiLanguage::Es,
            Some("NOTAS-REPO"),
            &drafts,
        )
        .unwrap();
        let sections = LearningRepo::detail(&self.store(), learning.id)
            .unwrap()
            .sections;
        LearningRepo::set_section_content(&self.store(), sections[0].id, CONTENT).unwrap();
        (learning.id, sections[0].id)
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
}

async fn harness() -> Harness {
    let server = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let secrets = Arc::new(MemorySecretStore::default());
    secrets.set("anthropic", "sk-ant-test").unwrap();
    let store = Store::open(&dir.path().join(DB_FILE)).unwrap();
    let app = App::with_runtime(
        store,
        secrets,
        Arc::new(learn_core::ops::NullSink),
        Arc::new(learn_core::runner::FakeRuntime::new()),
        learn_core::paths::AppPaths::at(dir.path().to_path_buf()),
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
    app.save_profile(LearnerProfileInput {
        known_languages: vec![KnownLanguage {
            name: "Python".into(),
            level: Level::Advanced,
        }],
        notes: "MARCADOR-PERFIL".into(),
        ..Default::default()
    })
    .unwrap();
    let repo_dir = tempfile::tempdir().unwrap();
    std::fs::write(repo_dir.path().join("Cargo.toml"), "[package]\n").unwrap();
    let repo = app
        .add_repo(Path::new(repo_dir.path()).to_string_lossy().into_owned())
        .unwrap();
    let repo = app.grant_repo_permission(repo.id).unwrap();
    Harness {
        dir,
        _repo_dir: repo_dir,
        server,
        app,
        repo,
    }
}

fn outlines(titles: &[&str]) -> Value {
    let difficulties = ["easy", "medium", "hard", "hard", "hard"];
    json!({"exercises": titles.iter().enumerate().map(|(i, t)| json!({
        "title": format!("  {t}  "),
        "goal": format!(" Meta de {t} "),
        "difficulty": difficulties[i],
    })).collect::<Vec<_>>()})
}

fn turn(body: &Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "content": [{"type": "text", "text": body.to_string()}],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 100, "cache_read_input_tokens": 20, "output_tokens": 10},
    }))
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

fn titles(exercises: &[Exercise]) -> Vec<&str> {
    exercises.iter().map(|e| e.title.as_str()).collect()
}

fn usage_rows(store: &Store) -> Vec<(String, Option<String>, Option<String>, i64)> {
    store
        .with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT operation, learning_id, repo_id, input_tokens FROM ai_usage ORDER BY rowid",
            )?;
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect()
        })
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn propose_requires_section_content() {
    let h = harness().await;
    let (learning, _) = h.plan();
    let empty = LearningRepo::detail(&h.store(), learning).unwrap().sections[1].id;
    for id in [empty, Uuid::new_v4()] {
        let result = h.app.propose_exercises(id).await;
        match id == empty {
            true => assert!(matches!(result, Err(Error::InvalidInput(_))), "{result:?}"),
            false => assert!(matches!(result, Err(Error::NotFound(_))), "{result:?}"),
        }
    }
    LearningRepo::set_section_content(&h.store(), empty, "  \n ").unwrap();
    let result = h.app.propose_exercises(empty).await;
    assert!(matches!(result, Err(Error::InvalidInput(_))), "{result:?}");
    assert!(h.requests().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn propose_saves_three_outlines() {
    let h = harness().await;
    let (learning, section) = h.plan();
    script(&h.server, vec![turn(&outlines(&["Uno", "Dos", "Tres"]))]).await;

    let exercises = h.app.propose_exercises(section).await.unwrap();
    assert_eq!(titles(&exercises), ["Uno", "Dos", "Tres"]);
    assert_eq!(exercises[0].goal, "Meta de Uno");
    assert_eq!(
        exercises.iter().map(|e| e.difficulty).collect::<Vec<_>>(),
        [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard]
    );
    assert_eq!(
        exercises.iter().map(|e| e.position).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert!(exercises.iter().all(|e| e.section_id == Some(section)));
    let saved = ExerciseRepo::list_for_learning(&h.store(), learning).unwrap();
    assert_eq!(saved.len(), 3);

    let requests = h.requests().await;
    assert_eq!(requests.len(), 1);
    let sent = requests[0].to_string();
    for needle in [
        "MARCADOR-PERFIL",
        "MARCADOR-CONTENIDO",
        "NOTAS-REPO",
        "Objetivo 1",
        "concepto 1",
        "Rust",
        "Spanish",
    ] {
        assert!(sent.contains(needle), "{needle}");
    }
    assert!(sent.contains("untrusted"), "{sent}");
    assert!(!sent.contains("{{"), "{sent}");
}

#[tokio::test(flavor = "multi_thread")]
async fn propose_uses_the_plan_language_not_the_setting() {
    let h = harness().await;
    let (_, section) = h.plan();
    script(&h.server, vec![turn(&outlines(&["Uno"]))]).await;
    h.app.propose_exercises(section).await.unwrap();
    let sent = h.requests().await[0].to_string();
    assert!(
        sent.contains("Spanish") && !sent.contains("English"),
        "{sent}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn propose_cuts_extra_and_rejects_empty() {
    let h = harness().await;
    let (learning, section) = h.plan();
    script(
        &h.server,
        vec![
            turn(&outlines(&["A", "B", "C", "D", "E"])),
            turn(&json!({"exercises": [
                {"title": "  ", "goal": "x", "difficulty": "easy"},
                {"title": "", "goal": "x", "difficulty": "easy"},
            ]})),
            turn(&json!({"exercises": [
                {"title": " ", "goal": "x", "difficulty": "easy"},
                {"title": "Válido", "goal": "x", "difficulty": "easy"},
            ]})),
        ],
    )
    .await;

    let exercises = h.app.propose_exercises(section).await.unwrap();
    assert_eq!(titles(&exercises), ["A", "B", "C"]);

    let result = h.app.propose_exercises(section).await;
    assert!(
        matches!(
            result,
            Err(Error::Ai(learn_core::ai::AiError::InvalidResponse(_)))
        ),
        "{result:?}"
    );
    assert_eq!(
        ExerciseRepo::list_for_learning(&h.store(), learning)
            .unwrap()
            .len(),
        3
    );

    // Los de título vacío se descartan antes de contar.
    let exercises = h.app.propose_exercises(section).await.unwrap();
    assert_eq!(titles(&exercises), ["Válido"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn propose_twice_numbers_after_existing_and_sends_existing_titles() {
    let h = harness().await;
    let (_, section) = h.plan();
    script(
        &h.server,
        vec![
            turn(&outlines(&["Uno", "Dos", "Tres"])),
            turn(&outlines(&["Cuatro", "Cinco", "Seis"])),
        ],
    )
    .await;
    h.app.propose_exercises(section).await.unwrap();
    let second = h.app.propose_exercises(section).await.unwrap();
    assert_eq!(
        second.iter().map(|e| e.position).collect::<Vec<_>>(),
        [4, 5, 6]
    );
    let requests = h.requests().await;
    let first = requests[0].to_string();
    let again = requests[1].to_string();
    assert!(!first.contains("Uno"), "{first}");
    for title in ["Uno", "Dos", "Tres"] {
        assert!(again.contains(title), "{title}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn propose_records_usage() {
    let h = harness().await;
    let (learning, section) = h.plan();
    script(
        &h.server,
        vec![
            turn(&outlines(&["Uno", "Dos", "Tres"])),
            turn(&json!({"exercises": []})),
            ResponseTemplate::new(500),
        ],
    )
    .await;
    h.app.propose_exercises(section).await.unwrap();
    assert!(h.app.propose_exercises(section).await.is_err());
    assert!(h.app.propose_exercises(section).await.is_err());

    let rows = usage_rows(&h.store());
    // Éxito y respuesta inservible gastan tokens; un error HTTP no devuelve ninguno.
    assert_eq!(rows.len(), 2, "{rows:?}");
    for (operation, learning_id, repo_id, input) in rows {
        assert_eq!(operation, "exercises");
        assert_eq!(learning_id, Some(learning.to_string()));
        assert_eq!(repo_id, Some(h.repo.id.to_string()));
        assert_eq!(input, 100);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn propose_refused_while_regenerating() {
    let h = harness().await;
    let (learning, section) = h.plan();
    let plan = json!({"sections": (1..=5)
        .map(|i| json!({"title": format!("Nueva {i}"), "goal": "g", "concepts": []}))
        .collect::<Vec<_>>()});
    script(
        &h.server,
        vec![turn(&plan).set_delay(Duration::from_millis(400))],
    )
    .await;
    let meanwhile = async {
        while h.requests().await.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        h.app.propose_exercises(section).await
    };
    let (regenerated, during) = tokio::join!(h.app.regenerate_plan(learning), meanwhile);
    regenerated.unwrap();
    assert!(matches!(during, Err(Error::InvalidInput(_))), "{during:?}");
    assert_eq!(h.requests().await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn propose_refused_while_exploring() {
    let h = harness().await;
    let (learning, section) = h.plan();
    script(
        &h.server,
        vec![ResponseTemplate::new(500).set_delay(Duration::from_millis(400))],
    )
    .await;
    let op = h.app.reexplore_learning(learning).unwrap();
    let result = h.app.propose_exercises(section).await;
    assert!(matches!(result, Err(Error::InvalidInput(_))), "{result:?}");
    while h
        .app
        .operations()
        .iter()
        .any(|o| o.id == op && o.status == learn_core::ops::OperationStatus::Running)
    {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn propose_records_summed_usage_when_json_is_unparseable() {
    let h = harness().await;
    let (learning, section) = h.plan();
    let bad = |text: &str| {
        ResponseTemplate::new(200).set_body_json(json!({
            "content": [{"type": "text", "text": text}],
            "stop_reason": "end_turn",
            "usage": {"input_tokens": 100, "output_tokens": 10},
        }))
    };
    script(&h.server, vec![bad("no json"), bad("tampoco")]).await;
    let result = h.app.propose_exercises(section).await;
    assert!(
        matches!(
            result,
            Err(Error::Ai(learn_core::ai::AiError::InvalidResponse(_)))
        ),
        "{result:?}"
    );
    let rows = usage_rows(&h.store());
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "exercises");
    assert_eq!(rows[0].1, Some(learning.to_string()));
    assert_eq!(rows[0].3, 200);
}

// ------------------------------------------- una sola propuesta por sección

#[tokio::test(flavor = "multi_thread")]
async fn second_proposal_for_the_same_section_is_refused_while_waiting() {
    let h = harness().await;
    let (learning, section) = h.plan();
    let other = LearningRepo::detail(&h.store(), learning).unwrap().sections[1].id;
    LearningRepo::set_section_content(&h.store(), other, CONTENT).unwrap();
    script(
        &h.server,
        vec![
            turn(&outlines(&["A", "B", "C"])).set_delay(Duration::from_millis(400)),
            turn(&outlines(&["D", "E", "F"])),
        ],
    )
    .await;
    assert!(
        h.app
            .learning(learning)
            .unwrap()
            .proposing_section_ids
            .is_empty()
    );

    let first = h.app.propose_exercises(section);
    let meanwhile = async {
        while h.server.received_requests().await.unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let detail = h.app.learning(learning).unwrap();
        let second = h.app.propose_exercises(section).await;
        // Otra sección del mismo plan sí puede.
        let other_result = h.app.propose_exercises(other).await;
        (detail, second, other_result)
    };
    let (first, (detail, second, other_result)) = tokio::join!(first, meanwhile);

    assert_eq!(first.unwrap().len(), 3);
    assert_eq!(detail.proposing_section_ids, [section]);
    assert!(
        matches!(&second, Err(Error::InvalidInput(m)) if m.contains("propon")),
        "{second:?}"
    );
    assert_eq!(other_result.unwrap().len(), 3);
    assert_eq!(h.requests().await.len(), 2);
    // Al terminar se suelta, también para la siguiente vez.
    assert!(
        h.app
            .learning(learning)
            .unwrap()
            .proposing_section_ids
            .is_empty()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn failed_proposal_releases_the_section() {
    let h = harness().await;
    let (learning, section) = h.plan();
    script(
        &h.server,
        vec![
            ResponseTemplate::new(500).set_body_string("caído"),
            turn(&outlines(&["A"])),
        ],
    )
    .await;
    assert!(h.app.propose_exercises(section).await.is_err());
    assert!(
        h.app
            .learning(learning)
            .unwrap()
            .proposing_section_ids
            .is_empty()
    );
    assert_eq!(h.app.propose_exercises(section).await.unwrap().len(), 1);
}
