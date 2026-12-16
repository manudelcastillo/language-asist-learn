use learn_core::Error;
use learn_core::repos::{DEFAULT_EXCLUSIONS, READS_SHOWN, RepoRepo};
use learn_core::store::Store;

fn count(store: &Store, sql: &str) -> i64 {
    store
        .with_conn(|c| c.query_row(sql, [], |r| r.get(0)))
        .unwrap()
}

#[test]
fn add_rejects_missing_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let r = RepoRepo::add(&store, &tmp.path().join("nope"));
    assert!(matches!(r, Err(Error::InvalidInput(_))));
}

#[test]
fn add_rejects_a_file() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("f.txt");
    std::fs::write(&file, "x").unwrap();
    let store = Store::open_in_memory().unwrap();
    assert!(matches!(
        RepoRepo::add(&store, &file),
        Err(Error::InvalidInput(_))
    ));
}

#[test]
fn add_twice_returns_same_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let a = RepoRepo::add(&store, tmp.path()).unwrap();
    let b = RepoRepo::add(&store, tmp.path()).unwrap();
    assert_eq!(a.id, b.id);
    assert_eq!(RepoRepo::list(&store).unwrap().len(), 1);
    assert!(a.permission_granted_at.is_none());
    assert!(a.exclusions.is_empty());
}

#[test]
fn add_stores_canonical_path() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("a")).unwrap();
    let store = Store::open_in_memory().unwrap();
    let plain = RepoRepo::add(&store, &tmp.path().join("a")).unwrap();
    let dotted = RepoRepo::add(&store, &tmp.path().join("a/../a")).unwrap();
    assert_eq!(plain.id, dotted.id);
    assert_eq!(plain.name, "a");
    assert_eq!(
        plain.path,
        tmp.path()
            .join("a")
            .canonicalize()
            .unwrap()
            .to_string_lossy()
    );
}

#[test]
fn get_missing_is_not_found() {
    let store = Store::open_in_memory().unwrap();
    assert!(matches!(
        RepoRepo::get(&store, uuid::Uuid::new_v4()),
        Err(Error::NotFound(_))
    ));
}

#[test]
fn grant_then_revoke_permission() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let repo = RepoRepo::add(&store, tmp.path()).unwrap();
    let granted = RepoRepo::grant_permission(&store, repo.id).unwrap();
    assert!(granted.permission_granted_at.is_some());
    assert!(
        RepoRepo::get(&store, repo.id)
            .unwrap()
            .permission_granted_at
            .is_some()
    );
    let revoked = RepoRepo::revoke_permission(&store, repo.id).unwrap();
    assert!(revoked.permission_granted_at.is_none());
}

#[test]
fn set_exclusions_trims_and_dedups() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let repo = RepoRepo::add(&store, tmp.path()).unwrap();
    let updated = RepoRepo::set_exclusions(
        &store,
        repo.id,
        vec![
            " docs ".into(),
            "".into(),
            "docs".into(),
            "  ".into(),
            "*.log".into(),
        ],
    )
    .unwrap();
    assert_eq!(updated.exclusions, vec!["docs", "*.log"]);
    assert_eq!(
        RepoRepo::get(&store, repo.id).unwrap().exclusions,
        ["docs", "*.log"]
    );
}

#[test]
fn set_exclusions_rejects_invalid_glob_and_keeps_previous() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let repo = RepoRepo::add(&store, tmp.path()).unwrap();
    RepoRepo::set_exclusions(&store, repo.id, vec!["docs".into()]).unwrap();
    match RepoRepo::set_exclusions(&store, repo.id, vec!["*.log".into(), "src/[ab".into()]) {
        Err(Error::InvalidInput(msg)) => assert!(msg.contains("src/[ab"), "{msg}"),
        other => panic!("inesperado: {other:?}"),
    }
    assert_eq!(RepoRepo::get(&store, repo.id).unwrap().exclusions, ["docs"]);
}

#[test]
fn default_exclusions_cover_secrets() {
    for p in [
        ".env",
        ".env.*",
        "*.pem",
        "*.key",
        "id_rsa*",
        "id_ed25519*",
        "id_ecdsa*",
        "id_dsa*",
        "*.kdbx",
        ".netrc",
        ".npmrc",
        ".pypirc",
        "secrets.*",
    ] {
        assert!(DEFAULT_EXCLUSIONS.contains(&p), "{p}");
    }
}

#[test]
fn add_refuses_filesystem_root() {
    let store = Store::open_in_memory().unwrap();
    match RepoRepo::add(&store, std::path::Path::new("/")) {
        Err(Error::InvalidInput(msg)) => assert!(msg.contains("raíz"), "{msg}"),
        other => panic!("inesperado: {other:?}"),
    }
    assert_eq!(count(&store, "SELECT COUNT(*) FROM repos"), 0);
}

#[test]
fn add_refuses_the_home_directory_itself() {
    // Solo se comprueba la ruta: no se lee nada de la carpeta personal.
    let Some(home) = directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf()) else {
        return;
    };
    if !home.is_dir() {
        return;
    }
    let store = Store::open_in_memory().unwrap();
    match RepoRepo::add(&store, &home) {
        Err(Error::InvalidInput(msg)) => assert!(msg.contains("carpeta personal"), "{msg}"),
        other => panic!("inesperado: {other:?}"),
    }
    assert_eq!(count(&store, "SELECT COUNT(*) FROM repos"), 0);
}

#[test]
fn remove_cascades_technologies_and_reads_but_keeps_learnings() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let repo = RepoRepo::add(&store, tmp.path()).unwrap();
    let id = repo.id.to_string();
    store
        .with_conn(|c| {
            c.execute_batch(&format!(
                "INSERT INTO technologies(id, repo_id, name, name_key, kind, reason, confidence, origin, status, created_at, updated_at)
                   VALUES ('t1', '{id}', 'Rust', 'rust', 'language', 'r', 'high', 'detected', 'pending', 'x', 'x');
                 INSERT INTO learnings(id, technology, technology_id, repo_id, language, created_at, updated_at)
                   VALUES ('l1', 'Rust', 't1', '{id}', 'es', 'x', 'x');
                 INSERT INTO file_reads(id, repo_id, path, operation, read_at)
                   VALUES ('f1', '{id}', 'a.rs', 'read_file', 'x');"
            ))
        })
        .unwrap();
    RepoRepo::remove(&store, repo.id).unwrap();
    assert_eq!(count(&store, "SELECT count(*) FROM repos"), 0);
    assert_eq!(count(&store, "SELECT count(*) FROM technologies"), 0);
    assert_eq!(count(&store, "SELECT count(*) FROM file_reads"), 0);
    assert_eq!(count(&store, "SELECT count(*) FROM learnings"), 1);
    assert_eq!(
        count(
            &store,
            "SELECT count(*) FROM learnings WHERE repo_id IS NULL AND technology_id IS NULL"
        ),
        1
    );
}

#[test]
fn log_reads_then_list() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let repo = RepoRepo::add(&store, tmp.path()).unwrap();
    assert!(RepoRepo::reads(&store, repo.id).unwrap().is_empty());
    RepoRepo::log_reads(
        &store,
        repo.id,
        "read_file",
        &["a.rs".into(), "b.rs".into()],
    )
    .unwrap();
    RepoRepo::log_reads(&store, repo.id, "list_dir", &["src".into()]).unwrap();
    let reads = RepoRepo::reads(&store, repo.id).unwrap();
    assert_eq!(reads.len(), 3);
    assert_eq!(reads[0].path, "src");
    assert_eq!(reads[0].operation, "list_dir");
    assert!(!reads[0].read_at.is_empty());
}

#[test]
fn unreadable_stored_exclusions_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let repo = RepoRepo::add(&store, tmp.path()).unwrap();
    store
        .with_conn(|c| {
            c.execute(
                "UPDATE repos SET exclusions = 'no es json' WHERE id = ?1",
                [repo.id.to_string()],
            )
        })
        .unwrap();
    assert!(matches!(RepoRepo::get(&store, repo.id), Err(Error::Db(_))));
    assert!(matches!(RepoRepo::list(&store), Err(Error::Db(_))));
}

#[test]
fn unreadable_stored_id_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    RepoRepo::add(&store, tmp.path()).unwrap();
    store
        .with_conn(|c| c.execute("UPDATE repos SET id = 'no-es-uuid'", []))
        .unwrap();
    assert!(matches!(RepoRepo::list(&store), Err(Error::Db(_))));
}

#[test]
fn reads_returns_only_the_newest() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let repo = RepoRepo::add(&store, tmp.path()).unwrap();
    let paths: Vec<String> = (0..=READS_SHOWN).map(|n| format!("f{n}")).collect();
    RepoRepo::log_reads(&store, repo.id, "read_file", &paths).unwrap();
    let reads = RepoRepo::reads(&store, repo.id).unwrap();
    assert_eq!(reads.len() as i64, READS_SHOWN);
    assert_eq!(reads[0].path, format!("f{READS_SHOWN}"));
    assert!(reads.iter().all(|r| r.path != "f0"));
}

#[test]
fn concurrent_adds_of_the_same_folder_return_one_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::open_in_memory().unwrap();
    let ids: Vec<_> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..8)
            .map(|_| s.spawn(|| RepoRepo::add(&store, tmp.path()).unwrap().id))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(ids.iter().all(|id| *id == ids[0]));
    assert_eq!(count(&store, "SELECT COUNT(*) FROM repos"), 1);
}
