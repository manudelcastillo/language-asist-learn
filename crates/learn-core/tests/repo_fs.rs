use std::fs;
use std::path::Path;

use learn_core::repo_fs::{
    EntryKind, FsToolError, LIST_MAX_ENTRIES, MAX_FILE_BYTES, READ_MAX_BYTES, READ_MAX_LINES,
    RepoFs, SEARCH_LINE_MAX_CHARS, SEARCH_MAX_HITS,
};
use tempfile::TempDir;

fn write(root: &Path, rel: &str, content: impl AsRef<[u8]>) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// Repo de prueba: `outside` es una carpeta hermana con un secreto, para
/// comprobar que nada se sale de `repo`.
struct Fixture {
    _tmp: TempDir,
    repo: std::path::PathBuf,
    outside: std::path::PathBuf,
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    let outside = tmp.path().join("outside");
    fs::create_dir_all(repo.join(".git/info")).unwrap();
    write(&repo, ".git/config", "[core]\n");
    write(&repo, ".gitignore", "target/\n*.log\n");
    write(&repo, ".env", "TOKEN=SECRETO_ENV\n");
    write(&repo, ".env.local", "TOKEN=SECRETO_LOCAL\n");
    write(&repo, "conf/server.pem", "-----BEGIN-----\n");
    write(
        &repo,
        "src/main.rs",
        "fn main() {\n    println!(\"hola\");\n}\n",
    );
    write(&repo, "src/lib.rs", "pub fn hola() {}\n");
    write(&repo, "src/nested/.gitignore", "generated.rs\n");
    write(&repo, "src/nested/generated.rs", "fn generated() {}\n");
    write(&repo, "src/nested/kept.rs", "fn kept() {}\n");
    write(&repo, "target/out.txt", "salida\n");
    write(&repo, "debug.log", "SECRETO_LOG\n");
    write(&repo, "README.md", "# Repo\n");
    write(&repo, "img.bin", b"\x89PNG\x00\x01\x02");
    write(&repo, "big.txt", "x".repeat(300 * 1024));
    write(&outside, "secret.txt", "SECRETO_FUERA\n");
    Fixture {
        _tmp: tmp,
        repo,
        outside,
    }
}

fn fs_for(f: &Fixture) -> RepoFs {
    RepoFs::new(&f.repo, &[]).unwrap()
}

#[test]
fn constants_match_the_spec() {
    assert_eq!(MAX_FILE_BYTES, 256 * 1024);
    assert_eq!(READ_MAX_LINES, 400);
    assert_eq!(READ_MAX_BYTES, 32 * 1024);
    assert_eq!(SEARCH_MAX_HITS, 50);
    assert_eq!(SEARCH_LINE_MAX_CHARS, 200);
    assert_eq!(LIST_MAX_ENTRIES, 500);
}

#[test]
fn reads_a_plain_file() {
    let f = fixture();
    let slice = fs_for(&f).read_file("./src/main.rs", None, None).unwrap();
    assert_eq!(slice.path, "src/main.rs");
    assert_eq!(slice.start_line, 1);
    assert_eq!(slice.end_line, 3);
    assert_eq!(slice.total_lines, 3);
    assert!(slice.text.contains("println!"));
    assert!(!slice.truncated);
}

// ---- Review Focus 1: confinamiento ----

#[test]
fn read_rejects_parent_escape() {
    let f = fixture();
    let fs = fs_for(&f);
    for rel in [
        "../outside/secret.txt",
        "../x",
        "a/../../x",
        "src/../../x",
        "..",
    ] {
        assert_eq!(
            fs.read_file(rel, None, None).unwrap_err(),
            FsToolError::OutsideRoot,
            "{rel}"
        );
    }
    // Un `..` que se quedaría dentro también se rechaza: no se interpreta.
    assert_eq!(
        fs.read_file("src/../README.md", None, None).unwrap_err(),
        FsToolError::OutsideRoot
    );
    assert_eq!(fs.list_dir("..").unwrap_err(), FsToolError::OutsideRoot);
}

#[test]
fn read_rejects_absolute_path() {
    let f = fixture();
    let fs = fs_for(&f);
    let abs = f.outside.join("secret.txt");
    assert_eq!(
        fs.read_file(abs.to_str().unwrap(), None, None).unwrap_err(),
        FsToolError::OutsideRoot
    );
    // Ni siquiera la ruta absoluta de un archivo de dentro.
    let inside = f.repo.join("README.md");
    assert_eq!(
        fs.read_file(inside.to_str().unwrap(), None, None)
            .unwrap_err(),
        FsToolError::OutsideRoot
    );
    assert_eq!(
        fs.read_file("/etc/passwd", None, None).unwrap_err(),
        FsToolError::OutsideRoot
    );
}

#[test]
fn nonexistent_path_is_not_found() {
    let f = fixture();
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file("src/nope.rs", None, None).unwrap_err(),
        FsToolError::NotFound
    );
    assert_eq!(fs.list_dir("nope").unwrap_err(), FsToolError::NotFound);
}

#[cfg(unix)]
#[test]
fn read_rejects_symlink_pointing_outside() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    symlink(f.outside.join("secret.txt"), f.repo.join("leak.txt")).unwrap();
    symlink(f.outside.join("missing.txt"), f.repo.join("dangling.txt")).unwrap();
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file("leak.txt", None, None).unwrap_err(),
        FsToolError::OutsideRoot
    );
    // Un enlace roto da lo mismo que uno que apunta fuera y existe: no se
    // filtra si algo existe fuera de la raíz.
    assert_eq!(
        fs.read_file("dangling.txt", None, None).unwrap_err(),
        FsToolError::OutsideRoot
    );
    assert!(fs.read_file("leak.txt", None, None).is_err());
}

#[cfg(unix)]
#[test]
fn list_rejects_symlinked_dir_outside() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    symlink(&f.outside, f.repo.join("ext")).unwrap();
    let fs = fs_for(&f);
    assert_eq!(fs.list_dir("ext").unwrap_err(), FsToolError::OutsideRoot);
    assert_eq!(
        fs.read_file("ext/secret.txt", None, None).unwrap_err(),
        FsToolError::OutsideRoot
    );
    // Lo que no existe al otro lado del enlace tampoco se distingue.
    assert_eq!(
        fs.read_file("ext/missing.txt", None, None).unwrap_err(),
        FsToolError::OutsideRoot
    );
    // La búsqueda no sigue el enlace.
    assert!(fs.search("SECRETO_FUERA", None).unwrap().is_empty());
    // En el listado de la raíz aparece, pero marcado como excluido.
    let entry = fs
        .list_dir("")
        .unwrap()
        .entries
        .into_iter()
        .find(|e| e.name == "ext")
        .unwrap();
    assert!(entry.excluded);
}

#[cfg(unix)]
#[test]
fn symlink_inside_root_is_allowed() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    symlink(f.repo.join("src/main.rs"), f.repo.join("main_link.rs")).unwrap();
    symlink("src", f.repo.join("src_link")).unwrap();
    let fs = fs_for(&f);
    let slice = fs.read_file("main_link.rs", None, None).unwrap();
    assert_eq!(slice.path, "main_link.rs");
    assert!(slice.text.contains("println!"));
    let names: Vec<String> = fs
        .list_dir("src_link")
        .unwrap()
        .entries
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert!(names.contains(&"main.rs".to_owned()));
}

#[cfg(unix)]
#[test]
fn symlink_to_excluded_file_is_excluded() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    symlink(f.repo.join(".env"), f.repo.join("config.txt")).unwrap();
    symlink(".git", f.repo.join("gitdir")).unwrap();
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file("config.txt", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert_eq!(fs.list_dir("gitdir").unwrap_err(), FsToolError::Excluded);
    assert!(fs.search("SECRETO_ENV", None).unwrap().is_empty());
    let entry = fs
        .list_dir("")
        .unwrap()
        .entries
        .into_iter()
        .find(|e| e.name == "config.txt")
        .unwrap();
    assert!(entry.excluded);
}

#[cfg(unix)]
#[test]
fn symlinked_gitignore_outside_is_not_read() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    // Unas reglas de fuera no deben cambiar lo que se ve dentro.
    write(&f.outside, "rules", "README.md\n");
    write(&f.repo, "other/README.md", "dentro\n");
    symlink(f.outside.join("rules"), f.repo.join("other/.gitignore")).unwrap();
    let fs = fs_for(&f);
    assert!(fs.read_file("other/README.md", None, None).is_ok());
}

// ---- Review Focus 2: exclusiones ----

#[test]
fn read_rejects_env_and_key_files() {
    let f = fixture();
    let fs = fs_for(&f);
    for rel in [
        ".env",
        ".env.local",
        "conf/server.pem",
        "./.env",
        "conf/../.env",
    ] {
        let err = fs.read_file(rel, None, None).unwrap_err();
        assert!(
            matches!(err, FsToolError::Excluded | FsToolError::OutsideRoot),
            "{rel}: {err:?}"
        );
    }
    assert_eq!(
        fs.read_file("./.env", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert_eq!(
        fs.read_file(".env.local", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert_eq!(
        fs.read_file("conf/server.pem", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    for rel in [
        "id_ed25519",
        "keys/id_ecdsa.pub",
        "id_dsa",
        "vault.kdbx",
        ".netrc",
        ".npmrc",
        "py/.pypirc",
        ".aws/credentials",
        ".git-credentials",
        "infra/terraform.tfstate",
        "infra/prod.tfvars",
        ".dockercfg",
    ] {
        write(&f.repo, rel, "SECRETO\n");
        assert_eq!(
            fs.read_file(rel, None, None).unwrap_err(),
            FsToolError::Excluded,
            "{rel}"
        );
    }
    // La carpeta .git, nunca.
    assert_eq!(
        fs.read_file(".git/config", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert_eq!(fs.list_dir(".git").unwrap_err(), FsToolError::Excluded);
    // Un excluido que no existe no revela que no existe.
    assert_eq!(
        fs.read_file("deep/.env.production", None, None)
            .unwrap_err(),
        FsToolError::Excluded
    );
}

#[test]
fn search_never_returns_excluded_files() {
    let f = fixture();
    let fs = fs_for(&f);
    assert!(fs.search("SECRETO", None).unwrap().is_empty());
    assert!(fs.search("salida", None).unwrap().is_empty());
    assert!(fs.search("fn generated", None).unwrap().is_empty());
    assert!(fs.search("core", None).unwrap().is_empty());
    assert!(fs.search("BEGIN", None).unwrap().is_empty());
}

#[test]
fn list_marks_excluded_without_hiding() {
    let f = fixture();
    let fs = fs_for(&f);
    let listing = fs.list_dir("").unwrap();
    assert!(!listing.truncated);
    let entries = listing.entries;
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted);
    assert!(!names.contains(&".git"));
    let env = entries.iter().find(|e| e.name == ".env").unwrap();
    assert!(env.excluded);
    assert_eq!(env.kind, EntryKind::File);
    let target = entries.iter().find(|e| e.name == "target").unwrap();
    assert!(target.excluded);
    assert_eq!(target.kind, EntryKind::Dir);
    let readme = entries.iter().find(|e| e.name == "README.md").unwrap();
    assert!(!readme.excluded);
    assert_eq!(readme.size, Some(7));
    let src = entries.iter().find(|e| e.name == "src").unwrap();
    assert_eq!(src.kind, EntryKind::Dir);
    assert_eq!(src.size, None);
    assert_eq!(fs.list_dir(".").unwrap().entries, entries);
}

#[test]
fn gitignored_file_is_excluded() {
    let f = fixture();
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file("debug.log", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert_eq!(
        fs.read_file("target/out.txt", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert_eq!(fs.list_dir("target").unwrap_err(), FsToolError::Excluded);
}

#[test]
fn git_info_exclude_is_respected() {
    let f = fixture();
    write(&f.repo, ".git/info/exclude", "README.md\n");
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file("README.md", None, None).unwrap_err(),
        FsToolError::Excluded
    );
}

#[test]
fn nested_gitignore_is_respected() {
    let f = fixture();
    write(&f.repo, "other/generated.rs", "fn other() {}\n");
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file("src/nested/generated.rs", None, None)
            .unwrap_err(),
        FsToolError::Excluded
    );
    assert!(fs.read_file("src/nested/kept.rs", None, None).is_ok());
    // La regla anidada solo vale bajo su carpeta.
    assert!(fs.read_file("other/generated.rs", None, None).is_ok());
}

#[test]
fn user_exclusion_pattern_applies() {
    let f = fixture();
    write(&f.repo, "docs/guide.md", "GUIA\n");
    write(&f.repo, "docs/deep/more.md", "MAS\n");
    write(&f.repo, "db/schema.sql", "CREATE TABLE\n");
    let fs = RepoFs::new(&f.repo, &["docs/**".to_owned(), "*.sql".to_owned()]).unwrap();
    assert_eq!(
        fs.read_file("docs/guide.md", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert_eq!(
        fs.read_file("docs/deep/more.md", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert_eq!(
        fs.read_file("db/schema.sql", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert!(fs.search("GUIA|MAS|CREATE", None).unwrap().is_empty());
    // Sin esas exclusiones, se leen.
    assert!(fs_for(&f).read_file("docs/guide.md", None, None).is_ok());
}

#[test]
fn invalid_user_exclusion_is_an_error() {
    let f = fixture();
    assert!(RepoFs::new(&f.repo, &["a[".to_owned()]).is_err());
}

#[test]
fn no_gitignore_dir_works() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "a.txt", "uno\n");
    write(tmp.path(), "sub/b.txt", "dos\n");
    write(tmp.path(), ".env", "SECRETO\n");
    let fs = RepoFs::new(tmp.path(), &[]).unwrap();
    assert_eq!(fs.list_dir("").unwrap().entries.len(), 3);
    assert_eq!(fs.read_file("sub/b.txt", None, None).unwrap().text, "dos\n");
    assert_eq!(
        fs.read_file(".env", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    let hits = fs.search("uno|dos|SECRETO", None).unwrap();
    let paths: Vec<&str> = hits.iter().map(|h| h.path.as_str()).collect();
    assert_eq!(paths, ["a.txt", "sub/b.txt"]);
}

#[test]
fn new_rejects_missing_root() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(RepoFs::new(&tmp.path().join("nope"), &[]).is_err());
}

// ---- Tipos de archivo ----

#[test]
fn binary_file_is_rejected() {
    let f = fixture();
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file("img.bin", None, None).unwrap_err(),
        FsToolError::Binary
    );
    assert!(fs.read_file("README.md", None, None).is_ok());
}

#[test]
fn large_file_is_rejected() {
    let f = fixture();
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file("big.txt", None, None).unwrap_err(),
        FsToolError::TooLarge
    );
    assert!(fs.search("xxx", None).unwrap().is_empty());
}

#[test]
fn dir_and_file_mismatch() {
    let f = fixture();
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file("src", None, None).unwrap_err(),
        FsToolError::NotAFile
    );
    assert_eq!(
        fs.list_dir("README.md").unwrap_err(),
        FsToolError::NotADirectory
    );
}

// ---- Rangos y topes ----

#[test]
fn read_range_and_caps() {
    let f = fixture();
    let text: String = (1..=1000).map(|i| format!("línea {i}\n")).collect();
    write(&f.repo, "mil.txt", &text);
    let fs = fs_for(&f);

    let all = fs.read_file("mil.txt", None, None).unwrap();
    assert_eq!((all.start_line, all.end_line), (1, 400));
    assert_eq!(all.total_lines, 1000);
    assert!(all.truncated);
    assert!(all.text.starts_with("línea 1\n"));
    assert!(all.text.ends_with("línea 400\n"));

    let tail = fs.read_file("mil.txt", Some(990), Some(1200)).unwrap();
    assert_eq!((tail.start_line, tail.end_line), (990, 1000));
    assert!(!tail.truncated);
    assert!(tail.text.starts_with("línea 990\n"));

    let mid = fs.read_file("mil.txt", Some(10), Some(12)).unwrap();
    assert_eq!(mid.text, "línea 10\nlínea 11\nlínea 12\n");

    let from = fs.read_file("mil.txt", Some(900), None).unwrap();
    assert_eq!((from.start_line, from.end_line), (900, 1000));

    for (s, e) in [(Some(5), Some(2)), (Some(0), None), (Some(1001), None)] {
        assert_eq!(
            fs.read_file("mil.txt", s, e).unwrap_err(),
            FsToolError::InvalidRange,
            "{s:?}-{e:?}"
        );
    }
}

#[test]
fn read_caps_at_32_kb_on_line_boundary() {
    let f = fixture();
    let line = format!("{}\n", "a".repeat(99)); // 100 bytes
    write(&f.repo, "wide.txt", line.repeat(390));
    let fs = fs_for(&f);
    let slice = fs.read_file("wide.txt", None, None).unwrap();
    assert!(slice.truncated);
    assert!(slice.text.len() <= READ_MAX_BYTES);
    assert_eq!(slice.end_line, (READ_MAX_BYTES / 100) as u32);
    assert!(slice.text.ends_with('\n'));
}

#[test]
fn read_cap_does_not_split_utf8() {
    let f = fixture();
    // Una sola línea de 40 000 bytes de caracteres de 2 bytes, con un
    // desfase de 1 byte para que el corte caiga en mitad de un carácter.
    let line = format!("a{}\n", "ñ".repeat(20_000));
    write(&f.repo, "ene.txt", &line);
    let fs = fs_for(&f);
    let slice = fs.read_file("ene.txt", None, None).unwrap();
    assert!(slice.truncated);
    assert!(slice.text.len() <= READ_MAX_BYTES);
    assert!(slice.text.len() > READ_MAX_BYTES - 4);
    assert!(slice.text.chars().skip(1).all(|c| c == 'ñ'));
    assert_eq!((slice.start_line, slice.end_line), (1, 1));
}

#[test]
fn empty_file_reads_as_empty() {
    let f = fixture();
    write(&f.repo, "empty.txt", "");
    let slice = fs_for(&f).read_file("empty.txt", None, None).unwrap();
    assert_eq!(slice.total_lines, 0);
    assert_eq!(slice.text, "");
    assert!(!slice.truncated);
}

// ---- Búsqueda ----

#[test]
fn search_finds_lines_in_path_order() {
    let f = fixture();
    write(&f.repo, "a/z.rs", "hola\n");
    write(&f.repo, "a.rs", "hola\n");
    let hits = fs_for(&f).search("hola", None).unwrap();
    let found: Vec<(&str, u32)> = hits.iter().map(|h| (h.path.as_str(), h.line)).collect();
    assert_eq!(
        found,
        [
            ("a.rs", 1),
            ("a/z.rs", 1),
            ("src/lib.rs", 1),
            ("src/main.rs", 2)
        ]
    );
    assert_eq!(hits[3].text, "    println!(\"hola\");");
}

#[test]
fn search_is_case_sensitive() {
    let f = fixture();
    assert!(fs_for(&f).search("HOLA", None).unwrap().is_empty());
}

#[test]
fn search_caps_at_50_hits() {
    let f = fixture();
    write(&f.repo, "many.txt", "aguja\n".repeat(80));
    let hits = fs_for(&f).search("aguja", None).unwrap();
    assert_eq!(hits.len(), SEARCH_MAX_HITS);
    assert_eq!(hits.last().unwrap().line, 50);
}

#[test]
fn search_invalid_regex_falls_back_to_literal() {
    let f = fixture();
    write(&f.repo, "call.txt", "foo(1)\nfoo\n");
    let hits = fs_for(&f).search("foo(", None).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].path.as_str(), hits[0].line), ("call.txt", 1));
}

#[test]
fn search_path_glob_filters() {
    let f = fixture();
    write(&f.repo, "notes.txt", "fn en texto\n");
    let fs = fs_for(&f);
    let hits = fs.search("fn ", Some("**/*.rs")).unwrap();
    assert!(!hits.is_empty());
    assert!(hits.iter().all(|h| h.path.ends_with(".rs")));
    let only_src = fs.search("fn ", Some("src/*.rs")).unwrap();
    assert!(only_src.iter().all(|h| h.path.starts_with("src/")));
    assert!(!only_src.iter().any(|h| h.path.starts_with("src/nested/")));
    let txt = fs.search("fn ", Some("*.txt")).unwrap();
    assert_eq!(txt.len(), 1);
}

#[test]
fn search_truncates_long_lines() {
    let f = fixture();
    write(&f.repo, "long.txt", format!("aguja{}\n", "é".repeat(1000)));
    let hits = fs_for(&f).search("aguja", None).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].text.chars().count(), SEARCH_LINE_MAX_CHARS);
    assert!(hits[0].text.starts_with("aguja"));
}

#[test]
fn search_window_keeps_late_match_visible() {
    let f = fixture();
    let line = format!("{}aguja{}\n", "é".repeat(1000), "o".repeat(1000));
    write(&f.repo, "long.txt", line);
    let hits = fs_for(&f).search("aguja", None).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].text.chars().count(), SEARCH_LINE_MAX_CHARS);
    assert!(hits[0].text.contains("aguja"), "{}", hits[0].text);
    // Hay contexto a ambos lados.
    assert!(hits[0].text.starts_with('é'));
    assert!(hits[0].text.ends_with('o'));
}

#[test]
fn search_window_at_line_end() {
    let f = fixture();
    write(&f.repo, "long.txt", format!("{}aguja\n", "é".repeat(1000)));
    let hits = fs_for(&f).search("aguja", None).unwrap();
    assert_eq!(hits[0].text.chars().count(), SEARCH_LINE_MAX_CHARS);
    assert!(hits[0].text.ends_with("aguja"));
}

// ---- Listados grandes ----

#[test]
fn list_dir_caps_entries_and_says_so() {
    let f = fixture();
    for i in 0..(LIST_MAX_ENTRIES + 20) {
        write(&f.repo, &format!("many/f{i:04}.txt"), "x");
    }
    let listing = fs_for(&f).list_dir("many").unwrap();
    assert!(listing.truncated);
    assert_eq!(listing.entries.len(), LIST_MAX_ENTRIES);
    // Los primeros por nombre.
    assert_eq!(listing.entries[0].name, "f0000.txt");
    assert_eq!(listing.entries.last().unwrap().name, "f0499.txt");

    for i in 0..3 {
        write(&f.repo, &format!("few/f{i}.txt"), "x");
    }
    assert!(!fs_for(&f).list_dir("few").unwrap().truncated);
}

#[test]
fn list_dir_serializes_camel_case() {
    let f = fixture();
    let json = serde_json::to_value(fs_for(&f).list_dir("src").unwrap()).unwrap();
    assert_eq!(json["truncated"], false);
    assert!(json["entries"].is_array());
}

// ---- Patrones del usuario con `./` ----

#[test]
fn user_exclusion_with_leading_dot_slash_applies() {
    let f = fixture();
    write(&f.repo, "docs/guide.md", "GUIA\n");
    write(&f.repo, "notes.txt", "NOTA\n");
    let fs = RepoFs::new(
        &f.repo,
        &["./docs/**".to_owned(), "././notes.txt".to_owned()],
    )
    .unwrap();
    assert_eq!(
        fs.read_file("docs/guide.md", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert_eq!(
        fs.read_file("notes.txt", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert!(fs.search("GUIA|NOTA", None).unwrap().is_empty());
}

// ---- Reglas de git ilegibles: se excluye todo lo de debajo ----

#[test]
fn oversized_gitignore_excludes_its_dir() {
    let f = fixture();
    write(&f.repo, "pkg/code.rs", "fn code() {}\n");
    write(
        &f.repo,
        "pkg/.gitignore",
        "#".repeat(MAX_FILE_BYTES as usize + 1),
    );
    write(&f.repo, "other.rs", "fn other() {}\n");
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file("pkg/code.rs", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert!(fs.search("fn code", None).unwrap().is_empty());
    // Lo de fuera de esa carpeta no se ve afectado.
    assert!(fs.read_file("other.rs", None, None).is_ok());
}

#[test]
fn oversized_git_info_exclude_excludes_everything() {
    let f = fixture();
    write(
        &f.repo,
        ".git/info/exclude",
        "#".repeat(MAX_FILE_BYTES as usize + 1),
    );
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file("README.md", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert!(fs.search("hola", None).unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn unreadable_gitignore_excludes_its_dir() {
    use std::os::unix::fs::PermissionsExt;
    let f = fixture();
    write(&f.repo, "pkg/code.rs", "fn code() {}\n");
    write(&f.repo, "pkg/.gitignore", "nada\n");
    let rules = f.repo.join("pkg/.gitignore");
    fs::set_permissions(&rules, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&rules).is_ok() {
        // Como root los permisos no impiden leer: no hay nada que probar.
        return;
    }
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file("pkg/code.rs", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert!(fs.read_file("README.md", None, None).is_ok());
}

// ---- Más confinamiento ----

#[test]
fn case_variant_env_is_excluded() {
    let f = fixture();
    write(&f.repo, ".ENV", "TOKEN=SECRETO_MAYUS\n");
    write(&f.repo, "conf/Server.PEM", "-----BEGIN-----\n");
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file(".ENV", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert_eq!(
        fs.read_file("conf/Server.PEM", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert!(fs.search("SECRETO_MAYUS", None).unwrap().is_empty());
}

#[test]
fn trailing_slash_does_not_escape_exclusion() {
    let f = fixture();
    let fs = fs_for(&f);
    for rel in [".env/", ".env//", "./.env/"] {
        assert_eq!(
            fs.read_file(rel, None, None).unwrap_err(),
            FsToolError::Excluded,
            "{rel}"
        );
    }
    assert_eq!(fs.list_dir(".git/").unwrap_err(), FsToolError::Excluded);
}

#[cfg(unix)]
#[test]
fn symlink_chain_outside_is_outside_root() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    symlink(f.outside.join("secret.txt"), f.repo.join("hop2")).unwrap();
    symlink("hop2", f.repo.join("hop1")).unwrap();
    let fs = fs_for(&f);
    assert_eq!(
        fs.read_file("hop1", None, None).unwrap_err(),
        FsToolError::OutsideRoot
    );
    assert!(fs.search("SECRETO_FUERA", None).unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn symlinked_dir_to_gitignored_dir_cannot_be_read() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    symlink("target", f.repo.join("build_link")).unwrap();
    let fs = fs_for(&f);
    assert_eq!(
        fs.list_dir("build_link").unwrap_err(),
        FsToolError::Excluded
    );
    assert_eq!(
        fs.read_file("build_link/out.txt", None, None).unwrap_err(),
        FsToolError::Excluded
    );
    assert!(fs.search("salida", None).unwrap().is_empty());
}
