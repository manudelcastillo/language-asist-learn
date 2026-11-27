use learn_core::paths::AppPaths;
use learn_core::store::Store;

fn profiles_count(store: &Store) -> i64 {
    store
        .with_conn(|c| c.query_row("SELECT count(*) FROM profiles", [], |r| r.get(0)))
        .unwrap()
}

#[test]
fn ensure_dirs_creates_missing_nested_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let paths = AppPaths::at(tmp.path().join("a/b"));
    paths.ensure_dirs().unwrap();
    assert!(paths.data_dir.is_dir());
    assert!(paths.db_path.ends_with("app.db"));
}

#[test]
fn open_twice_is_idempotent() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("app.db");
    Store::open(&path).unwrap();
    let store = Store::open(&path).unwrap();
    assert_eq!(profiles_count(&store), 0);
}

#[test]
fn in_memory_has_tables() {
    let store = Store::open_in_memory().unwrap();
    assert_eq!(profiles_count(&store), 0);
    let n: i64 = store
        .with_conn(|c| c.query_row("SELECT count(*) FROM settings", [], |r| r.get(0)))
        .unwrap();
    assert_eq!(n, 0);
}

#[test]
fn migration_0002_creates_tables() {
    let store = Store::open_in_memory().unwrap();
    for table in [
        "repos",
        "technologies",
        "learnings",
        "sections",
        "file_reads",
        "ai_usage",
    ] {
        let n: i64 = store
            .with_conn(|c| c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)))
            .unwrap();
        assert_eq!(n, 0, "{table}");
    }
}

#[test]
fn migration_0003_creates_tables() {
    let store = Store::open_in_memory().unwrap();
    for table in [
        "exercises",
        "exercise_attempts",
        "exercise_messages",
        "exercise_reviews",
    ] {
        let n: i64 = store
            .with_conn(|c| c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)))
            .unwrap();
        assert_eq!(n, 0, "{table}");
    }
}
