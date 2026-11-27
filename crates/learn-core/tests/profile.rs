use learn_core::Error;
use learn_core::profile::{KnownLanguage, LearnerProfileInput, Level, ProfileRepo};
use learn_core::settings::UiLanguage;
use learn_core::store::Store;

fn lang(name: &str, level: Level) -> KnownLanguage {
    KnownLanguage {
        name: name.into(),
        level,
    }
}

fn input() -> LearnerProfileInput {
    LearnerProfileInput {
        known_languages: vec![
            lang("Rust", Level::Advanced),
            lang("Python", Level::Intermediate),
        ],
        years_experience: Some(8),
        project_kinds: "backends".into(),
        ..Default::default()
    }
}

#[test]
fn current_is_none_initially() {
    let store = Store::open_in_memory().unwrap();
    assert!(ProfileRepo::current(&store).unwrap().is_none());
}

#[test]
fn save_creates_then_updates_same_id() {
    let store = Store::open_in_memory().unwrap();
    let first = ProfileRepo::save(&store, input()).unwrap();
    let mut changed = input();
    changed.notes = "otra".into();
    let second = ProfileRepo::save(&store, changed).unwrap();
    assert_eq!(first.id, second.id);
    let cur = ProfileRepo::current(&store).unwrap().unwrap();
    assert_eq!(cur.id, first.id);
    assert_eq!(cur.data.notes, "otra");
}

#[test]
fn roundtrip_preserves_unicode() {
    let store = Store::open_in_memory().unwrap();
    let mut i = input();
    i.notes = "Aprendo mejor con ejemplos ñ 🚀".into();
    ProfileRepo::save(&store, i).unwrap();
    let cur = ProfileRepo::current(&store).unwrap().unwrap();
    assert_eq!(cur.data.notes, "Aprendo mejor con ejemplos ñ 🚀");
}

#[test]
fn save_rejects_empty_languages() {
    let store = Store::open_in_memory().unwrap();
    let mut i = input();
    i.known_languages.clear();
    assert!(matches!(
        ProfileRepo::save(&store, i),
        Err(Error::InvalidInput(_))
    ));
}

#[test]
fn save_rejects_blank_language_name() {
    let store = Store::open_in_memory().unwrap();
    let mut i = input();
    i.known_languages.push(lang("   ", Level::Beginner));
    assert!(matches!(
        ProfileRepo::save(&store, i),
        Err(Error::InvalidInput(_))
    ));
}

#[test]
fn prompt_block_es() {
    let store = Store::open_in_memory().unwrap();
    let p = ProfileRepo::save(&store, input()).unwrap();
    let block = p.to_prompt_block(UiLanguage::Es);
    assert!(block.contains("Rust (avanzado)"));
    assert!(block.contains("Python (intermedio)"));
    assert!(block.contains('8'));
    assert!(block.contains("backends"));
    assert!(block.contains("analogías"));
    assert!(!block.contains("Preferencias de aprendizaje"));
}

#[test]
fn prompt_block_en() {
    let store = Store::open_in_memory().unwrap();
    let p = ProfileRepo::save(&store, input()).unwrap();
    let block = p.to_prompt_block(UiLanguage::En);
    assert!(block.contains("Rust (advanced)"));
    assert!(block.contains("analogies"));
}

#[test]
fn current_tolerates_unknown_fields() {
    let store = Store::open_in_memory().unwrap();
    store
        .with_conn(|c| {
            c.execute(
                "INSERT INTO profiles(id, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
                (
                    "11111111-1111-4111-8111-111111111111",
                    r#"{"knownLanguages":[{"name":"Rust","level":"expert"}],"extra":true}"#,
                    "2026-01-01T00:00:00Z",
                ),
            )?;
            Ok(())
        })
        .unwrap();
    let cur = ProfileRepo::current(&store).unwrap().unwrap();
    assert_eq!(cur.data.notes, "");
    assert_eq!(cur.data.known_languages[0].level, Level::Expert);
}

#[test]
fn corrupt_stored_profile_reads_as_none_and_save_overwrites_it() {
    let store = Store::open_in_memory().unwrap();
    let id = "22222222-2222-4222-8222-222222222222";
    store
        .with_conn(|c| {
            c.execute(
                "INSERT INTO profiles(id, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
                (id, "{esto no es json", "2026-01-01T00:00:00Z"),
            )?;
            Ok(())
        })
        .unwrap();
    // Un perfil ilegible se trata como si no hubiera: el onboarding lo rehace.
    assert_eq!(ProfileRepo::current(&store).unwrap(), None);
    let saved = ProfileRepo::save(&store, input()).unwrap();
    assert_eq!(saved.id.to_string(), id);
    let cur = ProfileRepo::current(&store).unwrap().unwrap();
    assert_eq!(cur.id.to_string(), id);
    assert_eq!(cur.data, input());
}

#[test]
fn save_trims_language_names() {
    let store = Store::open_in_memory().unwrap();
    let mut i = input();
    i.known_languages[0].name = "  Rust \t".into();
    let saved = ProfileRepo::save(&store, i).unwrap();
    assert_eq!(saved.data.known_languages[0].name, "Rust");
    let cur = ProfileRepo::current(&store).unwrap().unwrap();
    assert_eq!(cur.data.known_languages[0].name, "Rust");
}

#[test]
fn corrupt_profile_id_reads_as_none_and_save_succeeds() {
    let store = Store::open_in_memory().unwrap();
    store
        .with_conn(|c| {
            c.execute(
                "INSERT INTO profiles(id, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
                (
                    "no-es-un-uuid",
                    r#"{"knownLanguages":[]}"#,
                    "2026-01-01T00:00:00Z",
                ),
            )?;
            Ok(())
        })
        .unwrap();
    assert_eq!(ProfileRepo::current(&store).unwrap(), None);
    let saved = ProfileRepo::save(&store, input()).unwrap();
    assert_eq!(ProfileRepo::current(&store).unwrap(), Some(saved));
}

#[test]
fn current_tolerates_unknown_level() {
    let store = Store::open_in_memory().unwrap();
    store
        .with_conn(|c| {
            c.execute(
                "INSERT INTO profiles(id, data, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
                (
                    "33333333-3333-4333-8333-333333333333",
                    r#"{"knownLanguages":[{"name":"Rust","level":"grandmaster"},{"name":"Go","level":"expert"}],"notes":"n"}"#,
                    "2026-01-01T00:00:00Z",
                ),
            )?;
            Ok(())
        })
        .unwrap();
    let cur = ProfileRepo::current(&store).unwrap().unwrap();
    assert_eq!(cur.data.known_languages[0].level, Level::Intermediate);
    assert_eq!(cur.data.known_languages[1].level, Level::Expert);
    assert_eq!(cur.data.notes, "n");
}

#[test]
fn level_serializes_unchanged() {
    let json = serde_json::to_string(&lang("Rust", Level::Advanced)).unwrap();
    assert_eq!(json, r#"{"name":"Rust","level":"advanced"}"#);
}
