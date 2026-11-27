//! Tecnologías de un repo: alta manual, cambios de estado y fusión de lo
//! detectado por la IA.

use learn_core::Error;
use learn_core::repos::{Repo, RepoRepo};
use learn_core::store::Store;
use learn_core::technologies::{
    Confidence, DetectedTechnology, TechKind, TechOrigin, TechRepo, TechStatus, Technology,
    detection_schema, name_key,
};
use serde_json::json;
use tempfile::TempDir;
use uuid::Uuid;

fn setup() -> (TempDir, Store, Repo) {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let repo = RepoRepo::add(&store, tmp.path()).unwrap();
    (tmp, store, repo)
}

fn detected(name: &str) -> DetectedTechnology {
    DetectedTechnology {
        name: name.into(),
        kind: TechKind::Framework,
        reason: format!("motivo de {name}"),
        evidence: vec!["Cargo.toml".into()],
        confidence: Confidence::High,
        question: None,
    }
}

fn by_name<'a>(list: &'a [Technology], name: &str) -> &'a Technology {
    list.iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("falta {name} en {list:?}"))
}

fn names(list: &[Technology]) -> Vec<&str> {
    list.iter().map(|t| t.name.as_str()).collect()
}

fn add_learning(store: &Store, technology_id: Uuid) {
    store
        .with_conn(|c| {
            c.execute(
                "INSERT INTO learnings(id, technology, technology_id, language, created_at, updated_at)
                 VALUES (?1, 'x', ?2, 'es', 't', 't')",
                (Uuid::new_v4().to_string(), technology_id.to_string()),
            )
        })
        .unwrap();
}

#[test]
fn name_key_normalizes() {
    assert_eq!(name_key("  Web   Socket "), "web socket");
    assert_eq!(name_key("Tauri"), "tauri");
    assert_eq!(name_key("a\t\nb"), "a b");
}

#[test]
fn add_keyword_creates_confirmed_user_entry() {
    let (_tmp, store, repo) = setup();
    let t = TechRepo::add_keyword(&store, repo.id, "  docker ".into()).unwrap();
    assert_eq!(t.name, "docker");
    assert_eq!(t.repo_id, repo.id);
    assert_eq!(t.kind, TechKind::Concept);
    assert_eq!(t.origin, TechOrigin::User);
    assert_eq!(t.status, TechStatus::Confirmed);
    assert!(t.evidence.is_empty());
    assert_eq!(TechRepo::list(&store, repo.id).unwrap(), vec![t.clone()]);
    assert_eq!(TechRepo::get(&store, t.id).unwrap(), t);
}

#[test]
fn add_keyword_blank_is_invalid() {
    let (_tmp, store, repo) = setup();
    for blank in ["", "  \t"] {
        assert!(matches!(
            TechRepo::add_keyword(&store, repo.id, blank.into()),
            Err(Error::InvalidInput(_))
        ));
    }
    assert!(TechRepo::list(&store, repo.id).unwrap().is_empty());
}

#[test]
fn add_keyword_unknown_repo_is_not_found() {
    let store = Store::open_in_memory().unwrap();
    assert!(matches!(
        TechRepo::add_keyword(&store, Uuid::new_v4(), "docker".into()),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn add_keyword_existing_confirms_it() {
    let (_tmp, store, repo) = setup();
    let merged = TechRepo::merge_detected(&store, repo.id, vec![detected("WebSocket")]).unwrap();
    let proposed = by_name(&merged, "WebSocket").clone();
    assert_eq!(proposed.status, TechStatus::Proposed);

    let t = TechRepo::add_keyword(&store, repo.id, "websocket".into()).unwrap();
    assert_eq!(t.id, proposed.id);
    assert_eq!(t.name, "WebSocket");
    assert_eq!(t.origin, TechOrigin::Ai);
    assert_eq!(t.status, TechStatus::Confirmed);
    assert_eq!(TechRepo::list(&store, repo.id).unwrap().len(), 1);
}

#[test]
fn set_status_changes_and_unknown_is_not_found() {
    let (_tmp, store, repo) = setup();
    let merged = TechRepo::merge_detected(&store, repo.id, vec![detected("Tauri")]).unwrap();
    let t = TechRepo::set_status(&store, merged[0].id, TechStatus::Discarded).unwrap();
    assert_eq!(t.status, TechStatus::Discarded);
    assert_eq!(
        TechRepo::get(&store, t.id).unwrap().status,
        TechStatus::Discarded
    );
    assert!(matches!(
        TechRepo::set_status(&store, Uuid::new_v4(), TechStatus::Confirmed),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        TechRepo::get(&store, Uuid::new_v4()),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn merge_inserts_new_as_proposed() {
    let (_tmp, store, repo) = setup();
    let mut doubt = detected("WebGL");
    doubt.kind = TechKind::Concept;
    doubt.confidence = Confidence::Doubt;
    doubt.question = Some("¿Quieres aprender WebGL?".into());
    let merged = TechRepo::merge_detected(&store, repo.id, vec![detected("Tauri"), doubt]).unwrap();

    assert_eq!(names(&merged), ["Tauri", "WebGL"]);
    let tauri = by_name(&merged, "Tauri");
    assert_eq!(tauri.kind, TechKind::Framework);
    assert_eq!(tauri.reason, "motivo de Tauri");
    assert_eq!(tauri.evidence, ["Cargo.toml"]);
    assert_eq!(tauri.confidence, Confidence::High);
    assert_eq!(tauri.question, None);
    assert_eq!(tauri.origin, TechOrigin::Ai);
    assert_eq!(tauri.status, TechStatus::Proposed);
    let webgl = by_name(&merged, "WebGL");
    assert_eq!(webgl.confidence, Confidence::Doubt);
    assert_eq!(webgl.question.as_deref(), Some("¿Quieres aprender WebGL?"));
    assert_eq!(TechRepo::list(&store, repo.id).unwrap(), merged);
}

#[test]
fn merge_normalizes_the_detection() {
    let (_tmp, store, repo) = setup();
    let mut first = detected(" Tauri ");
    first.question = Some("  ".into());
    first.evidence = (0..15).map(|i| format!("f{i}.rs")).collect();
    let mut dup = detected("tauri");
    dup.reason = "duplicado".into();
    let merged =
        TechRepo::merge_detected(&store, repo.id, vec![first, detected("   "), dup]).unwrap();

    assert_eq!(names(&merged), ["Tauri"]);
    let tauri = &merged[0];
    assert_eq!(tauri.reason, "motivo de  Tauri ");
    assert_eq!(tauri.question, None);
    assert_eq!(tauri.evidence.len(), 10);
    assert_eq!(tauri.evidence[0], "f0.rs");
}

#[test]
fn merge_keeps_user_decisions() {
    let (_tmp, store, repo) = setup();
    let merged =
        TechRepo::merge_detected(&store, repo.id, vec![detected("Tauri"), detected("WebGL")])
            .unwrap();
    TechRepo::set_status(&store, by_name(&merged, "Tauri").id, TechStatus::Discarded).unwrap();
    TechRepo::set_status(&store, by_name(&merged, "WebGL").id, TechStatus::Confirmed).unwrap();

    let mut tauri = detected("Tauri");
    tauri.reason = "nuevo motivo".into();
    tauri.evidence = vec!["src-tauri/Cargo.toml".into()];
    let mut webgl = detected("WebGL");
    webgl.confidence = Confidence::Doubt;
    webgl.question = Some("¿Seguro?".into());
    let merged = TechRepo::merge_detected(&store, repo.id, vec![tauri, webgl]).unwrap();

    let tauri = by_name(&merged, "Tauri");
    assert_eq!(tauri.status, TechStatus::Discarded);
    assert_eq!(tauri.reason, "nuevo motivo");
    assert_eq!(tauri.evidence, ["src-tauri/Cargo.toml"]);
    let webgl = by_name(&merged, "WebGL");
    assert_eq!(webgl.status, TechStatus::Confirmed);
    assert_eq!(webgl.confidence, Confidence::Doubt);
    assert_eq!(webgl.question.as_deref(), Some("¿Seguro?"));
}

#[test]
fn merge_removes_stale_ai_proposals() {
    let (_tmp, store, repo) = setup();
    TechRepo::merge_detected(&store, repo.id, vec![detected("Tauri"), detected("Vue")]).unwrap();
    let merged = TechRepo::merge_detected(&store, repo.id, vec![detected("Tauri")]).unwrap();
    assert_eq!(names(&merged), ["Tauri"]);
}

#[test]
fn merge_keeps_stale_decided_ai_entries() {
    let (_tmp, store, repo) = setup();
    let merged =
        TechRepo::merge_detected(&store, repo.id, vec![detected("Vue"), detected("React")])
            .unwrap();
    TechRepo::set_status(&store, by_name(&merged, "Vue").id, TechStatus::Discarded).unwrap();
    TechRepo::set_status(&store, by_name(&merged, "React").id, TechStatus::Confirmed).unwrap();
    let merged = TechRepo::merge_detected(&store, repo.id, Vec::new()).unwrap();
    assert_eq!(names(&merged), ["Vue", "React"]);
}

#[test]
fn merge_keeps_stale_with_learning() {
    let (_tmp, store, repo) = setup();
    let merged = TechRepo::merge_detected(&store, repo.id, vec![detected("Vue")]).unwrap();
    add_learning(&store, merged[0].id);
    let merged = TechRepo::merge_detected(&store, repo.id, Vec::new()).unwrap();
    assert_eq!(names(&merged), ["Vue"]);
    assert_eq!(merged[0].status, TechStatus::Proposed);
}

#[test]
fn merge_keeps_user_keywords() {
    let (_tmp, store, repo) = setup();
    let docker = TechRepo::add_keyword(&store, repo.id, "docker".into()).unwrap();
    let merged = TechRepo::merge_detected(&store, repo.id, vec![detected("Tauri")]).unwrap();
    assert_eq!(names(&merged), ["docker", "Tauri"]);
    assert_eq!(by_name(&merged, "docker"), &docker);

    // Si la IA la detecta, se actualiza sin perder origen ni estado.
    let merged = TechRepo::merge_detected(&store, repo.id, vec![detected("Docker")]).unwrap();
    assert_eq!(names(&merged), ["docker"]);
    let docker = &merged[0];
    assert_eq!(docker.origin, TechOrigin::User);
    assert_eq!(docker.status, TechStatus::Confirmed);
    assert_eq!(docker.kind, TechKind::Framework);
    assert_eq!(docker.reason, "motivo de Docker");
}

#[test]
fn merge_matches_case_insensitively() {
    let (_tmp, store, repo) = setup();
    let first = TechRepo::merge_detected(&store, repo.id, vec![detected("tauri")]).unwrap();
    let second = TechRepo::merge_detected(&store, repo.id, vec![detected("Tauri")]).unwrap();
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].id, first[0].id);
    assert_eq!(second[0].name, "tauri");
}

#[test]
fn merge_is_scoped_to_the_repo() {
    let (_tmp, store, repo) = setup();
    let other_dir = tempfile::tempdir().unwrap();
    let other = RepoRepo::add(&store, other_dir.path()).unwrap();
    TechRepo::merge_detected(&store, other.id, vec![detected("Vue")]).unwrap();
    TechRepo::merge_detected(&store, repo.id, vec![detected("Tauri")]).unwrap();
    assert_eq!(names(&TechRepo::list(&store, other.id).unwrap()), ["Vue"]);
}

#[test]
fn unknown_enum_values_fall_back() {
    let (_tmp, store, repo) = setup();
    let id = Uuid::new_v4();
    store
        .with_conn(|c| {
            c.execute(
                "INSERT INTO technologies(id, repo_id, name, name_key, kind, reason, evidence,
                     confidence, question, origin, status, created_at, updated_at)
                 VALUES (?1, ?2, 'X', 'x', 'raro', 'r', 'no es json', 'quizá', NULL, 'otro',
                     'pendiente', 't', 't')",
                (id.to_string(), repo.id.to_string()),
            )
        })
        .unwrap();
    let t = TechRepo::get(&store, id).unwrap();
    assert_eq!(t.kind, TechKind::Concept);
    assert_eq!(t.confidence, Confidence::Doubt);
    assert_eq!(t.origin, TechOrigin::Ai);
    assert_eq!(t.status, TechStatus::Proposed);
    assert!(t.evidence.is_empty());

    // Lo mismo al leer la respuesta del modelo.
    let d: DetectedTechnology = serde_json::from_value(json!({
        "name": "X", "kind": "library", "reason": "r",
        "evidence": ["a.rs"], "confidence": "medium", "question": null
    }))
    .unwrap();
    assert_eq!(d.kind, TechKind::Concept);
    assert_eq!(d.confidence, Confidence::Doubt);
}

#[test]
fn technology_serializes_camel_case_and_lowercase() {
    let (_tmp, store, repo) = setup();
    let t = TechRepo::add_keyword(&store, repo.id, "docker".into()).unwrap();
    let value = serde_json::to_value(&t).unwrap();
    assert_eq!(value["repoId"], json!(repo.id.to_string()));
    assert_eq!(value["kind"], "concept");
    assert_eq!(value["confidence"], "high");
    assert_eq!(value["origin"], "user");
    assert_eq!(value["status"], "confirmed");
}

#[test]
fn detection_schema_is_strict() {
    let schema = detection_schema();
    assert_eq!(schema["type"], "object");
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(schema["required"], json!(["technologies"]));
    let item = &schema["properties"]["technologies"]["items"];
    assert_eq!(item["type"], "object");
    assert_eq!(item["additionalProperties"], false);
    assert_eq!(
        item["properties"]["kind"]["enum"],
        json!(["language", "framework", "tool", "concept", "internal"])
    );
    assert_eq!(
        item["properties"]["confidence"]["enum"],
        json!(["high", "doubt"])
    );
    // Todas las propiedades son obligatorias (la pregunta admite null).
    let mut required: Vec<String> = serde_json::from_value(item["required"].clone()).unwrap();
    let mut props: Vec<String> = item["properties"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    required.sort();
    props.sort();
    assert_eq!(required, props);
}
