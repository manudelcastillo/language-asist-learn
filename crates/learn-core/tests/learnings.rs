//! Planes de estudio y sus secciones: capa de datos y esquemas.

use learn_core::Error;
use learn_core::ai::Usage;
use learn_core::learnings::{
    Direction, Learning, LearningRepo, SectionDraft, focused_schema, plan_schema,
};
use learn_core::repos::RepoRepo;
use learn_core::settings::UiLanguage;
use learn_core::store::Store;
use learn_core::technologies::TechRepo;
use serde_json::{Value, json};
use uuid::Uuid;

fn drafts(n: usize) -> Vec<SectionDraft> {
    (1..=n)
        .map(|i| SectionDraft {
            title: format!("Sección {i}"),
            goal: format!("Objetivo {i}"),
            concepts: vec![format!("c{i}a"), format!("c{i}b")],
        })
        .collect()
}

fn plan(store: &Store, technology: &str, sections: usize) -> Learning {
    LearningRepo::create(
        store,
        technology,
        None,
        None,
        UiLanguage::Es,
        None,
        &drafts(sections),
    )
    .unwrap()
}

fn titles(store: &Store, id: Uuid) -> Vec<String> {
    LearningRepo::detail(store, id)
        .unwrap()
        .sections
        .into_iter()
        .map(|s| s.title)
        .collect()
}

fn count(store: &Store, sql: &str) -> i64 {
    store
        .with_conn(|c| c.query_row(sql, [], |r| r.get(0)))
        .unwrap()
}

#[test]
fn create_and_detail_roundtrip() {
    let store = Store::open_in_memory().unwrap();
    let learning = LearningRepo::create(
        &store,
        "Docker",
        None,
        None,
        UiLanguage::Es,
        Some("NOTAS"),
        &drafts(5),
    )
    .unwrap();
    assert_eq!(learning.technology, "Docker");
    assert_eq!(learning.technology_id, None);
    assert_eq!(learning.repo_id, None);
    assert_eq!(learning.repo_name, None);
    assert_eq!(learning.language, UiLanguage::Es);
    assert!(learning.has_repo_notes);
    assert_eq!((learning.sections_total, learning.sections_done), (5, 0));

    let detail = LearningRepo::detail(&store, learning.id).unwrap();
    assert_eq!(detail.learning, learning);
    assert_eq!(detail.usage, Usage::default());
    assert_eq!(detail.sections.len(), 5);
    for (i, section) in detail.sections.iter().enumerate() {
        let n = i + 1;
        assert_eq!(section.learning_id, learning.id);
        assert_eq!(section.position, n as u32);
        assert_eq!(section.title, format!("Sección {n}"));
        assert_eq!(section.goal, format!("Objetivo {n}"));
        assert_eq!(section.concepts, [format!("c{n}a"), format!("c{n}b")]);
        assert_eq!(section.content, None);
        assert!(!section.done);
    }

    // Claves del IPC: el aprendizaje va aplanado en el detalle.
    let value = serde_json::to_value(&detail).unwrap();
    for key in [
        "id",
        "technology",
        "technologyId",
        "repoId",
        "repoName",
        "language",
        "hasRepoNotes",
        "sectionsTotal",
        "sectionsDone",
        "updatedAt",
        "sections",
        "usage",
    ] {
        assert!(value.get(key).is_some(), "falta {key}: {value}");
    }
    assert_eq!(value["language"], "es");
    let section = &value["sections"][0];
    for key in [
        "id",
        "learningId",
        "position",
        "title",
        "goal",
        "concepts",
        "content",
        "done",
    ] {
        assert!(section.get(key).is_some(), "falta {key}: {section}");
    }
}

#[test]
fn create_without_sections_is_invalid() {
    let store = Store::open_in_memory().unwrap();
    let result = LearningRepo::create(&store, "Rust", None, None, UiLanguage::En, None, &[]);
    assert!(matches!(result, Err(Error::InvalidInput(_))), "{result:?}");
    assert_eq!(count(&store, "SELECT COUNT(*) FROM learnings"), 0);
}

#[test]
fn list_reports_progress() {
    let store = Store::open_in_memory().unwrap();
    let older = plan(&store, "Rust", 5);
    let newer = plan(&store, "Go", 5);
    assert_eq!(
        LearningRepo::list(&store)
            .unwrap()
            .iter()
            .map(|l| l.id)
            .collect::<Vec<_>>(),
        [newer.id, older.id]
    );

    let sections = LearningRepo::detail(&store, older.id).unwrap().sections;
    LearningRepo::set_section_done(&store, sections[0].id, true).unwrap();
    let detail = LearningRepo::set_section_done(&store, sections[3].id, true).unwrap();
    assert_eq!(
        (
            detail.learning.sections_total,
            detail.learning.sections_done
        ),
        (5, 2)
    );
    assert!(detail.sections[0].done && detail.sections[3].done);

    // Marcar una sección cuenta como actividad: el plan sube al principio.
    let list = LearningRepo::list(&store).unwrap();
    assert_eq!(list[0].id, older.id);
    assert_eq!((list[0].sections_total, list[0].sections_done), (5, 2));
    assert_eq!((list[1].sections_total, list[1].sections_done), (5, 0));

    LearningRepo::set_section_done(&store, sections[0].id, false).unwrap();
    assert_eq!(
        LearningRepo::detail(&store, older.id)
            .unwrap()
            .learning
            .sections_done,
        1
    );
}

#[test]
fn find_by_technology() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let repo = RepoRepo::add(&store, tmp.path()).unwrap();
    let tech = TechRepo::add_keyword(&store, repo.id, "Docker".into()).unwrap();
    let other = TechRepo::add_keyword(&store, repo.id, "Rust".into()).unwrap();
    assert_eq!(
        LearningRepo::find_by_technology(&store, tech.id).unwrap(),
        None
    );

    let created = LearningRepo::create(
        &store,
        "Docker",
        Some(tech.id),
        Some(repo.id),
        UiLanguage::En,
        None,
        &drafts(5),
    )
    .unwrap();
    assert_eq!(created.repo_name.as_deref(), Some(repo.name.as_str()));
    let found = LearningRepo::find_by_technology(&store, tech.id)
        .unwrap()
        .unwrap();
    assert_eq!(found, created);
    assert_eq!(
        LearningRepo::find_by_technology(&store, other.id).unwrap(),
        None
    );

    // Sin el repo, el plan se conserva sin nombre de repo.
    RepoRepo::remove(&store, repo.id).unwrap();
    let kept = LearningRepo::detail(&store, created.id).unwrap().learning;
    assert_eq!((kept.repo_id, kept.repo_name), (None, None));
}

#[test]
fn move_section_swaps_and_ignores_edges() {
    let store = Store::open_in_memory().unwrap();
    let learning = plan(&store, "Rust", 5);
    let sections = LearningRepo::detail(&store, learning.id).unwrap().sections;

    let detail = LearningRepo::move_section(&store, sections[1].id, Direction::Up).unwrap();
    let order: Vec<_> = detail.sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        order,
        [
            "Sección 2",
            "Sección 1",
            "Sección 3",
            "Sección 4",
            "Sección 5"
        ]
    );
    let positions: Vec<_> = detail.sections.iter().map(|s| s.position).collect();
    assert_eq!(positions, [1, 2, 3, 4, 5]);

    LearningRepo::move_section(&store, sections[2].id, Direction::Down).unwrap();
    assert_eq!(
        titles(&store, learning.id),
        [
            "Sección 2",
            "Sección 1",
            "Sección 4",
            "Sección 3",
            "Sección 5"
        ]
    );

    // En los extremos no cambia nada.
    let before = LearningRepo::detail(&store, learning.id).unwrap();
    LearningRepo::move_section(&store, sections[1].id, Direction::Up).unwrap();
    LearningRepo::move_section(&store, sections[4].id, Direction::Down).unwrap();
    assert_eq!(LearningRepo::detail(&store, learning.id).unwrap(), before);
}

#[test]
fn remove_section_renumbers() {
    let store = Store::open_in_memory().unwrap();
    let learning = plan(&store, "Rust", 5);
    let sections = LearningRepo::detail(&store, learning.id).unwrap().sections;

    let detail = LearningRepo::remove_section(&store, sections[1].id).unwrap();
    let order: Vec<_> = detail
        .sections
        .iter()
        .map(|s| (s.position, s.title.as_str()))
        .collect();
    assert_eq!(
        order,
        [
            (1, "Sección 1"),
            (2, "Sección 3"),
            (3, "Sección 4"),
            (4, "Sección 5")
        ]
    );
    assert_eq!(detail.learning.sections_total, 4);
}

#[test]
fn remove_last_section_is_invalid() {
    let store = Store::open_in_memory().unwrap();
    let learning = plan(&store, "Rust", 1);
    let section = LearningRepo::detail(&store, learning.id).unwrap().sections[0].id;
    let result = LearningRepo::remove_section(&store, section);
    assert!(matches!(result, Err(Error::InvalidInput(_))), "{result:?}");
    assert_eq!(titles(&store, learning.id), ["Sección 1"]);
}

#[test]
fn unknown_ids_are_not_found() {
    let store = Store::open_in_memory().unwrap();
    let missing = Uuid::new_v4();
    assert!(matches!(
        LearningRepo::detail(&store, missing),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        LearningRepo::delete(&store, missing),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        LearningRepo::set_section_done(&store, missing, true),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        LearningRepo::move_section(&store, missing, Direction::Up),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        LearningRepo::remove_section(&store, missing),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        LearningRepo::set_section_content(&store, missing, "x"),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        LearningRepo::replace_sections(&store, missing, &drafts(5)),
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        LearningRepo::set_repo_notes(&store, missing, "x"),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn replace_sections_drops_content() {
    let store = Store::open_in_memory().unwrap();
    let learning = plan(&store, "Rust", 5);
    let old = LearningRepo::detail(&store, learning.id).unwrap().sections;
    LearningRepo::set_section_content(&store, old[0].id, "# Contenido").unwrap();
    LearningRepo::set_section_done(&store, old[1].id, true).unwrap();
    assert_eq!(
        LearningRepo::detail(&store, learning.id).unwrap().sections[0]
            .content
            .as_deref(),
        Some("# Contenido")
    );

    let mut new = drafts(6);
    new[0].title = "Nueva".into();
    let detail = LearningRepo::replace_sections(&store, learning.id, &new).unwrap();
    assert_eq!(detail.sections.len(), 6);
    assert_eq!(detail.sections[0].title, "Nueva");
    assert!(
        detail
            .sections
            .iter()
            .all(|s| s.content.is_none() && !s.done)
    );
    assert!(
        detail
            .sections
            .iter()
            .all(|s| old.iter().all(|o| o.id != s.id))
    );
    assert_eq!(count(&store, "SELECT COUNT(*) FROM sections"), 6);

    let empty = LearningRepo::replace_sections(&store, learning.id, &[]);
    assert!(matches!(empty, Err(Error::InvalidInput(_))), "{empty:?}");
    assert_eq!(count(&store, "SELECT COUNT(*) FROM sections"), 6);
}

#[test]
fn set_repo_notes_updates_flag() {
    let store = Store::open_in_memory().unwrap();
    let learning = plan(&store, "Rust", 5);
    assert!(!learning.has_repo_notes);
    let detail = LearningRepo::set_repo_notes(&store, learning.id, "## Notas").unwrap();
    assert!(detail.learning.has_repo_notes);
}

#[test]
fn delete_cascades_sections() {
    let store = Store::open_in_memory().unwrap();
    let learning = plan(&store, "Rust", 5);
    let kept = plan(&store, "Go", 5);
    LearningRepo::delete(&store, learning.id).unwrap();
    assert!(matches!(
        LearningRepo::detail(&store, learning.id),
        Err(Error::NotFound(_))
    ));
    assert_eq!(count(&store, "SELECT COUNT(*) FROM sections"), 5);
    assert_eq!(LearningRepo::list(&store).unwrap(), [kept]);
}

#[test]
fn usage_sums_in_detail() {
    let store = Store::open_in_memory().unwrap();
    let learning = plan(&store, "Rust", 5);
    let other = plan(&store, "Go", 5);
    let usage = |i, c, o| Usage {
        input_tokens: i,
        cached_input_tokens: c,
        output_tokens: o,
    };
    LearningRepo::log_usage(&store, learning.id, None, "plan", "m", usage(100, 10, 5)).unwrap();
    LearningRepo::log_usage(
        &store,
        learning.id,
        Some(Uuid::new_v4()),
        "section",
        "m",
        usage(50, 0, 20),
    )
    .unwrap();
    LearningRepo::log_usage(&store, other.id, None, "plan", "m", usage(1, 1, 1)).unwrap();

    assert_eq!(
        LearningRepo::detail(&store, learning.id).unwrap().usage,
        usage(150, 10, 25)
    );
    let operations: Vec<String> = store
        .with_conn(|c| {
            let mut stmt =
                c.prepare("SELECT operation FROM ai_usage WHERE learning_id = ?1 ORDER BY rowid")?;
            stmt.query_map([learning.id.to_string()], |r| r.get(0))?
                .collect()
        })
        .unwrap();
    assert_eq!(operations, ["plan", "section"]);
}

fn sections_schema(schema: &Value) -> &Value {
    &schema["properties"]["sections"]
}

#[test]
fn plan_schema_bounds() {
    let schema = plan_schema();
    assert_eq!(schema["type"], "object");
    assert_eq!(schema["additionalProperties"], false);
    assert_eq!(schema["required"], json!(["sections"]));
    let sections = sections_schema(&schema);
    assert_eq!(sections["minItems"], 5);
    assert_eq!(sections["maxItems"], 12);
    let item = &sections["items"];
    assert_eq!(item["additionalProperties"], false);
    assert_eq!(item["required"], json!(["title", "goal", "concepts"]));
    assert_eq!(item["properties"]["concepts"]["type"], "array");

    let focused = focused_schema();
    assert_eq!(focused["additionalProperties"], false);
    assert_eq!(focused["required"], json!(["notes", "sections"]));
    assert_eq!(focused["properties"]["notes"]["type"], "string");
    assert_eq!(sections_schema(&focused), sections);
}

#[test]
fn set_section_code_exercises_toggles_and_new_sections_start_off() {
    let store = Store::open_in_memory().unwrap();
    let learning = plan(&store, "Rust", 5);
    let sections = LearningRepo::detail(&store, learning.id).unwrap().sections;
    assert!(sections.iter().all(|s| !s.code_exercises));

    let detail = LearningRepo::set_section_code_exercises(&store, sections[1].id, true).unwrap();
    assert_eq!(
        detail
            .sections
            .iter()
            .map(|s| s.code_exercises)
            .collect::<Vec<_>>(),
        [false, true, false, false, false]
    );
    let detail = LearningRepo::set_section_code_exercises(&store, sections[1].id, false).unwrap();
    assert!(detail.sections.iter().all(|s| !s.code_exercises));

    assert!(matches!(
        LearningRepo::set_section_code_exercises(&store, Uuid::new_v4(), true),
        Err(Error::NotFound(_))
    ));
}
