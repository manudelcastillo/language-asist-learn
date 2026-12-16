use std::fs;
use std::path::{Path, PathBuf};

use learn_core::Error;
use learn_core::exercise_fs::{
    BACKUP_PREFIX, ExerciseFiles, FileSpec, FsError, MAX_EDIT_BYTES, MAX_RUN_BYTES, MAX_RUN_FILES,
    NodeKind, RunFile, SOLUTION_DIR, StagedExercise, create_unique_dir, exercise_dir, slug,
};
use tempfile::TempDir;

fn spec(path: &str, content: &str) -> FileSpec {
    FileSpec {
        path: path.to_owned(),
        content: content.to_owned(),
    }
}

fn put(root: &Path, rel: &str, content: impl AsRef<[u8]>) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// `workspace` y `internal` recién creadas; `outside` es una carpeta hermana
/// con un secreto, para comprobar que nada se sale de `workspace`.
struct Fixture {
    _tmp: TempDir,
    workspace: PathBuf,
    internal: PathBuf,
    outside: PathBuf,
    files: ExerciseFiles,
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let workspace = tmp.path().join("workspace");
    let internal = tmp.path().join("internal");
    let outside = tmp.path().join("fuera");
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(&internal).unwrap();
    fs::create_dir_all(&outside).unwrap();
    put(&outside, "secreto.txt", "SECRETO");
    let workspace = workspace.canonicalize().unwrap();
    let files = ExerciseFiles::new(workspace.clone(), internal.clone()).unwrap();
    Fixture {
        _tmp: tmp,
        workspace,
        internal,
        outside,
        files,
    }
}

/// Un ejercicio ya preparado: enunciado, dos archivos de partida, un test
/// oculto y la solución.
fn initialised() -> Fixture {
    let f = fixture();
    f.files
        .init(
            "# Enunciado\n",
            &[
                spec("src/main.js", "// tu código\n"),
                spec("package.json", "{}\n"),
            ],
            &[spec("test/main.test.js", "test();\n")],
            &[spec("src/main.js", "// solución\n")],
        )
        .unwrap();
    f
}

fn paths(files: &[RunFile]) -> Vec<&str> {
    files.iter().map(|f| f.path.as_str()).collect()
}

fn bytes_of<'a>(files: &'a [RunFile], path: &str) -> &'a [u8] {
    &files.iter().find(|f| f.path == path).unwrap().bytes
}

fn backups(workspace: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(workspace)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with(BACKUP_PREFIX))
        .collect();
    names.sort();
    names
}

// ---------------------------------------------------------------- nombres

#[test]
fn slug_examples() {
    assert_eq!(
        slug("Anatomía de una story (CSF)"),
        "anatomia-de-una-story-csf"
    );
    assert_eq!(slug("¿¡!?"), "ejercicio");
    assert_eq!(slug(""), "ejercicio");
    assert_eq!(slug("  Ñandú  --  ÁRBOL  "), "nandu-arbol");

    let long = "ab ".repeat(67); // 201 caracteres
    let s = slug(&long[..200]);
    assert!(s.len() <= 60, "{s}");
    assert!(!s.ends_with('-'), "{s}");
    assert!(s.starts_with("ab-ab-"));
}

#[test]
fn exercise_dir_layout() {
    let dir = exercise_dir(
        Path::new("/raiz"),
        "Storybook a fondo",
        3,
        "Anatomía de una story",
        7,
        "Tu primera story",
    );
    assert_eq!(
        dir,
        Path::new("/raiz/storybook-a-fondo/03-anatomia-de-una-story/07-tu-primera-story")
    );
}

#[test]
fn exercise_dir_without_section() {
    let dir = exercise_dir(Path::new("/raiz"), "Plan", 0, "", 12, "Algo");
    assert_eq!(dir, Path::new("/raiz/plan/00-sin-seccion/12-algo"));
}

#[test]
fn create_unique_dir_never_reuses() {
    let tmp = tempfile::tempdir().unwrap();
    let wanted = tmp.path().join("plan/01-sec/01-ej");
    put(&wanted, "mio.txt", "trabajo");

    let made = create_unique_dir(&wanted).unwrap();
    assert_eq!(
        made,
        tmp.path()
            .join("plan/01-sec/01-ej-2")
            .canonicalize()
            .unwrap()
    );
    assert!(made.is_dir());
    assert_eq!(fs::read_dir(&made).unwrap().count(), 0);
    assert_eq!(
        fs::read_to_string(wanted.join("mio.txt")).unwrap(),
        "trabajo"
    );

    let third = create_unique_dir(&wanted).unwrap();
    assert!(third.ends_with("01-ej-3"));

    // Una carpeta que no existe se crea tal cual, con sus padres.
    let fresh = tmp.path().join("otro/plan/x");
    assert_eq!(
        create_unique_dir(&fresh).unwrap(),
        fresh.canonicalize().unwrap()
    );
}

// ------------------------------------------------------------- init y árbol

#[test]
fn init_writes_workspace_and_internal() {
    let f = fixture();
    f.files
        .init(
            "# Enunciado\n",
            &[
                spec("src/main.js", "// tu código\n"),
                spec("README.md", "pisado por el enunciado"),
            ],
            &[spec("test/main.test.js", "test();\n")],
            &[spec("src/main.js", "// solución\n")],
        )
        .unwrap();

    let ws = &f.workspace;
    assert_eq!(
        fs::read_to_string(ws.join("README.md")).unwrap(),
        "# Enunciado\n"
    );
    assert_eq!(
        fs::read_to_string(ws.join("src/main.js")).unwrap(),
        "// tu código\n"
    );
    assert!(
        !ws.join("test").exists(),
        "los tests ocultos no van al usuario"
    );

    let int = &f.internal;
    assert_eq!(
        fs::read_to_string(int.join("statement.md")).unwrap(),
        "# Enunciado\n"
    );
    assert_eq!(
        fs::read_to_string(int.join("starter/src/main.js")).unwrap(),
        "// tu código\n"
    );
    assert_eq!(
        fs::read_to_string(int.join("tests/test/main.test.js")).unwrap(),
        "test();\n"
    );
    assert_eq!(
        fs::read_to_string(int.join("solution/src/main.js")).unwrap(),
        "// solución\n"
    );
}

#[test]
fn init_validates_every_path_before_writing() {
    for bad in ["../fuera.txt", "/abs", "a//b", "", "a/./b", "a\\b"] {
        let f = fixture();
        let err = f
            .files
            .init(
                "# E\n",
                &[spec("ok.txt", "x")],
                &[spec("t.txt", "x")],
                &[spec(bad, "x")],
            )
            .unwrap_err();
        assert!(matches!(err, Error::InvalidInput(_)), "{bad}: {err:?}");
        assert_eq!(fs::read_dir(&f.workspace).unwrap().count(), 0, "{bad}");
        assert_eq!(fs::read_dir(&f.internal).unwrap().count(), 0, "{bad}");
        assert!(!f.workspace.parent().unwrap().join("fuera.txt").exists());
    }
}

#[test]
fn init_refuses_a_workspace_with_content() {
    let f = fixture();
    put(&f.workspace, "mio.txt", "trabajo");
    let err = f
        .files
        .init("# E\n", &[spec("mio.txt", "pisado")], &[], &[])
        .unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert_eq!(
        fs::read_to_string(f.workspace.join("mio.txt")).unwrap(),
        "trabajo"
    );
}

#[test]
fn tree_lists_nested_sorted() {
    let f = fixture();
    put(&f.workspace, "zeta.txt", "z");
    put(&f.workspace, "alfa.txt", "aa");
    put(&f.workspace, "src/b.js", "b");
    put(&f.workspace, "src/a.js", "a");
    put(&f.workspace, "src/lib/c.js", "c");
    put(&f.workspace, "_solucion/s.js", "s");
    put(&f.workspace, "_copia-20261127-101010/x.js", "x");

    let tree = f.files.tree().unwrap();
    let listed: Vec<(&str, NodeKind, Option<u64>)> = tree
        .iter()
        .map(|n| (n.path.as_str(), n.kind, n.size))
        .collect();
    assert_eq!(
        listed,
        vec![
            ("_copia-20261127-101010", NodeKind::Dir, None),
            ("_copia-20261127-101010/x.js", NodeKind::File, Some(1)),
            ("_solucion", NodeKind::Dir, None),
            ("_solucion/s.js", NodeKind::File, Some(1)),
            ("src", NodeKind::Dir, None),
            ("src/lib", NodeKind::Dir, None),
            ("src/lib/c.js", NodeKind::File, Some(1)),
            ("src/a.js", NodeKind::File, Some(1)),
            ("src/b.js", NodeKind::File, Some(1)),
            ("alfa.txt", NodeKind::File, Some(2)),
            ("zeta.txt", NodeKind::File, Some(1)),
        ]
    );
}

#[test]
fn tree_is_capped() {
    let f = fixture();
    for i in 0..2_100 {
        put(&f.workspace, &format!("f{i}.txt"), "");
    }
    assert_eq!(f.files.tree().unwrap().len(), 2_000);
}

#[test]
fn tree_cap_keeps_shallow_entries() {
    let f = fixture();
    for i in 0..2_100 {
        put(&f.workspace, &format!("data/f{i:04}.csv"), "");
    }
    put(&f.workspace, "main.py", "");
    let tree = f.files.tree().unwrap();
    assert_eq!(tree.len(), 2_000);
    let listed: Vec<&str> = tree.iter().map(|n| n.path.as_str()).collect();
    // Sigue en orden de recorrido: la carpeta, lo que cupo de ella y la raíz.
    assert_eq!(listed[..2], ["data", "data/f0000.csv"]);
    assert_eq!(
        listed[1_997..],
        ["data/f1996.csv", "data/f1997.csv", "main.py"]
    );
}

// ---------------------------------------------------------- leer y escribir

#[test]
fn write_then_read_roundtrip() {
    let f = fixture();
    let written = f.files.write("hola.txt", "¡hola!\n").unwrap();
    assert_eq!(written.path, "hola.txt");
    assert_eq!(written.text, "¡hola!\n");
    assert!(!written.modified_at.is_empty());

    let read = f.files.read("hola.txt").unwrap();
    assert_eq!(read, written);

    // Sobrescribir un archivo existente reemplaza su contenido y no deja
    // temporales.
    f.files.write("hola.txt", "adiós\n").unwrap();
    assert_eq!(f.files.read("hola.txt").unwrap().text, "adiós\n");
    assert_eq!(fs::read_dir(&f.workspace).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn write_keeps_permissions_of_existing_file() {
    use std::os::unix::fs::PermissionsExt;
    let f = fixture();
    put(&f.workspace, "run.sh", "#!/bin/sh\n");
    fs::set_permissions(
        f.workspace.join("run.sh"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    f.files.write("run.sh", "#!/bin/sh\necho hola\n").unwrap();
    let mode = fs::metadata(f.workspace.join("run.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
}

#[test]
fn write_creates_parent_dirs() {
    let f = fixture();
    f.files.write("a/b/c.txt", "c").unwrap();
    assert_eq!(
        fs::read_to_string(f.workspace.join("a/b/c.txt")).unwrap(),
        "c"
    );
}

#[test]
fn write_rejects_too_large_and_directories() {
    let f = fixture();
    let big = "a".repeat(MAX_EDIT_BYTES + 1);
    assert_eq!(f.files.write("big.txt", &big), Err(FsError::TooLarge));
    assert!(!f.workspace.join("big.txt").exists());

    fs::create_dir(f.workspace.join("dir")).unwrap();
    assert_eq!(f.files.write("dir", "x"), Err(FsError::NotAFile));
}

#[test]
fn read_binary_is_rejected() {
    let f = fixture();
    put(&f.workspace, "img.bin", b"PNG\0\x01\x02");
    assert_eq!(f.files.read("img.bin"), Err(FsError::Binary));
    put(&f.workspace, "latin1.txt", b"caf\xe9");
    assert_eq!(f.files.read("latin1.txt"), Err(FsError::Binary));
}

#[test]
fn read_over_1mb_is_rejected() {
    let f = fixture();
    put(&f.workspace, "big.txt", "a".repeat(MAX_EDIT_BYTES + 1));
    assert_eq!(f.files.read("big.txt"), Err(FsError::TooLarge));
    put(&f.workspace, "justo.txt", "a".repeat(MAX_EDIT_BYTES));
    assert!(f.files.read("justo.txt").is_ok());
}

#[test]
fn read_missing_and_directory() {
    let f = fixture();
    assert_eq!(f.files.read("nada.txt"), Err(FsError::NotFound));
    assert_eq!(f.files.read("nada/x.txt"), Err(FsError::NotFound));
    fs::create_dir(f.workspace.join("dir")).unwrap();
    assert_eq!(f.files.read("dir"), Err(FsError::NotAFile));
}

#[test]
fn create_dir_and_conflicts() {
    let f = fixture();
    f.files.create_dir("a/b").unwrap();
    assert!(f.workspace.join("a/b").is_dir());
    assert_eq!(f.files.create_dir("a/b"), Err(FsError::AlreadyExists));
    put(&f.workspace, "file.txt", "x");
    assert_eq!(f.files.create_dir("file.txt"), Err(FsError::AlreadyExists));
    assert_eq!(
        f.files.create_dir("file.txt/sub"),
        Err(FsError::AlreadyExists)
    );
}

#[test]
fn rename_does_not_overwrite() {
    let f = fixture();
    put(&f.workspace, "a.txt", "A");
    put(&f.workspace, "b.txt", "B");
    assert_eq!(
        f.files.rename("a.txt", "b.txt"),
        Err(FsError::AlreadyExists)
    );
    assert_eq!(fs::read_to_string(f.workspace.join("a.txt")).unwrap(), "A");
    assert_eq!(fs::read_to_string(f.workspace.join("b.txt")).unwrap(), "B");

    f.files.rename("a.txt", "sub/c.txt").unwrap();
    assert!(!f.workspace.join("a.txt").exists());
    assert_eq!(
        fs::read_to_string(f.workspace.join("sub/c.txt")).unwrap(),
        "A"
    );

    assert_eq!(f.files.rename("nada", "otra"), Err(FsError::NotFound));
    assert_eq!(
        f.files.rename("sub", "sub/dentro"),
        Err(FsError::InvalidPath)
    );
}

#[test]
fn delete_dir_recursive() {
    let f = fixture();
    put(&f.workspace, "src/a/b.txt", "b");
    put(&f.workspace, "src/c.txt", "c");
    put(&f.workspace, "otro.txt", "o");
    f.files.delete("src").unwrap();
    assert!(!f.workspace.join("src").exists());
    f.files.delete("otro.txt").unwrap();
    assert!(!f.workspace.join("otro.txt").exists());
    assert!(f.workspace.is_dir());
    assert_eq!(f.files.delete("otro.txt"), Err(FsError::NotFound));
}

#[test]
fn fs_errors_map_to_core_errors() {
    assert!(matches!(Error::from(FsError::NotFound), Error::NotFound(_)));
    for e in [
        FsError::OutsideWorkspace,
        FsError::AlreadyExists,
        FsError::NotAFile,
        FsError::Binary,
        FsError::TooLarge,
        FsError::InvalidPath,
    ] {
        assert!(matches!(Error::from(e), Error::InvalidInput(_)));
    }
}

// ----------------------------------------------------------- confinamiento

#[test]
fn write_rejects_parent_escape() {
    let f = fixture();
    let long = "a".repeat(256);
    for bad in [
        "../x",
        "a/../../x",
        "/abs",
        "a//b",
        "",
        "./x",
        "a/.",
        "a/",
        "a\\..\\x",
        "a\0b",
        long.as_str(),
    ] {
        assert_eq!(
            f.files.write(bad, "x"),
            Err(FsError::InvalidPath),
            "{bad:?}"
        );
        assert_eq!(f.files.read(bad), Err(FsError::InvalidPath), "{bad:?}");
        assert_eq!(
            f.files.create_dir(bad),
            Err(FsError::InvalidPath),
            "{bad:?}"
        );
        assert_eq!(f.files.delete(bad), Err(FsError::InvalidPath), "{bad:?}");
        assert_eq!(
            f.files.rename(bad, "y"),
            Err(FsError::InvalidPath),
            "{bad:?}"
        );
        assert_eq!(
            f.files.rename("y", bad),
            Err(FsError::InvalidPath),
            "{bad:?}"
        );
    }
    assert_eq!(fs::read_dir(&f.workspace).unwrap().count(), 0);
    assert!(!f.outside.parent().unwrap().join("x").exists());
    assert_eq!(fs::read_dir(&f.outside).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn write_through_symlinked_dir_is_rejected() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    symlink(&f.outside, f.workspace.join("out")).unwrap();
    assert_eq!(f.files.write("out/x", "x"), Err(FsError::OutsideWorkspace));
    assert_eq!(
        f.files.write("out/deep/x", "x"),
        Err(FsError::OutsideWorkspace)
    );
    assert_eq!(f.files.create_dir("out/d"), Err(FsError::OutsideWorkspace));
    assert_eq!(
        f.files.read("out/secreto.txt"),
        Err(FsError::OutsideWorkspace)
    );
    assert_eq!(
        f.files.delete("out/secreto.txt"),
        Err(FsError::OutsideWorkspace)
    );
    assert!(!f.outside.join("x").exists());
    assert!(!f.outside.join("deep").exists());
    assert!(!f.outside.join("d").exists());
    assert!(f.outside.join("secreto.txt").exists());

    // También un enlace que apunta dentro: no se atraviesa ningún enlace.
    fs::create_dir(f.workspace.join("real")).unwrap();
    symlink(f.workspace.join("real"), f.workspace.join("alias")).unwrap();
    assert_eq!(
        f.files.write("alias/x", "x"),
        Err(FsError::OutsideWorkspace)
    );
}

#[cfg(unix)]
#[test]
fn write_to_symlink_file_is_rejected() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    let secret = f.outside.join("secreto.txt");
    symlink(&secret, f.workspace.join("link.txt")).unwrap();
    assert_eq!(
        f.files.write("link.txt", "pisado"),
        Err(FsError::OutsideWorkspace)
    );
    assert_eq!(f.files.read("link.txt"), Err(FsError::OutsideWorkspace));
    assert_eq!(fs::read_to_string(&secret).unwrap(), "SECRETO");
    assert!(
        fs::symlink_metadata(f.workspace.join("link.txt"))
            .unwrap()
            .is_symlink()
    );

    // Un enlace roto tampoco se usa para crear su destino.
    let target = f.outside.join("nuevo.txt");
    symlink(&target, f.workspace.join("roto.txt")).unwrap();
    assert_eq!(
        f.files.write("roto.txt", "x"),
        Err(FsError::OutsideWorkspace)
    );
    assert!(!target.exists());
}

#[cfg(unix)]
#[test]
fn rename_to_outside_is_rejected() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    put(&f.workspace, "mio.txt", "trabajo");
    symlink(&f.outside, f.workspace.join("out")).unwrap();

    assert_eq!(
        f.files.rename("mio.txt", "out/mio.txt"),
        Err(FsError::OutsideWorkspace)
    );
    assert_eq!(
        f.files.rename("out/secreto.txt", "robado.txt"),
        Err(FsError::OutsideWorkspace)
    );
    assert_eq!(
        f.files.rename("mio.txt", "../mio.txt"),
        Err(FsError::InvalidPath)
    );
    assert_eq!(
        f.files.rename("mio.txt", "out"),
        Err(FsError::AlreadyExists)
    );
    assert!(f.workspace.join("mio.txt").exists());
    assert!(!f.outside.join("mio.txt").exists());
    assert!(!f.workspace.join("robado.txt").exists());
}

#[cfg(unix)]
#[test]
fn delete_symlink_removes_link_not_target() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    symlink(&f.outside, f.workspace.join("out")).unwrap();
    symlink(f.outside.join("secreto.txt"), f.workspace.join("s.txt")).unwrap();
    f.files.delete("out").unwrap();
    f.files.delete("s.txt").unwrap();
    assert!(fs::symlink_metadata(f.workspace.join("out")).is_err());
    assert!(fs::symlink_metadata(f.workspace.join("s.txt")).is_err());
    assert_eq!(
        fs::read_to_string(f.outside.join("secreto.txt")).unwrap(),
        "SECRETO"
    );

    // Borrar una carpeta con un enlace dentro no toca el destino del enlace.
    put(&f.workspace, "dir/a.txt", "a");
    symlink(&f.outside, f.workspace.join("dir/out")).unwrap();
    f.files.delete("dir").unwrap();
    assert!(f.outside.join("secreto.txt").exists());
}

#[cfg(unix)]
#[test]
fn tree_does_not_follow_symlinks() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    put(&f.workspace, "a.txt", "a");
    symlink(&f.outside, f.workspace.join("out")).unwrap();
    let tree = f.files.tree().unwrap();
    let listed: Vec<(&str, NodeKind, Option<u64>)> = tree
        .iter()
        .map(|n| (n.path.as_str(), n.kind, n.size))
        .collect();
    assert_eq!(
        listed,
        vec![
            ("a.txt", NodeKind::File, Some(1)),
            ("out", NodeKind::File, None),
        ]
    );
}

// --------------------------------------------------- archivos para ejecutar

#[test]
fn run_files_skip_solution_and_backups() {
    let f = fixture();
    put(&f.workspace, "src/main.js", "main");
    put(&f.workspace, "README.md", "# E");
    put(&f.workspace, "_solucion/src/main.js", "sol");
    put(&f.workspace, "_copia-20261127-101010/src/main.js", "old");
    put(&f.workspace, "src/_solucion/ok.js", "anidada sí");
    put(&f.workspace, ".git/config", "[core]");
    put(&f.workspace, "lib/.git/HEAD", "ref");
    put(&f.workspace, "justo.bin", vec![b'a'; 1024 * 1024]);

    let files = f.files.run_files().unwrap();
    assert_eq!(
        paths(&files),
        vec![
            "README.md",
            "justo.bin",
            "src/_solucion/ok.js",
            "src/main.js"
        ]
    );
    assert_eq!(bytes_of(&files, "src/main.js"), b"main");
}

#[test]
fn run_files_reject_big_files() {
    let f = fixture();
    put(&f.workspace, "src/main.js", "main");
    put(&f.workspace, "big.bin", vec![b'a'; 1024 * 1024 + 1]);
    // Pasarse es un error, no un recorte: ejecutar sin él daría otro resultado.
    let err = f.files.run_files().unwrap_err();
    assert!(
        matches!(&err, Error::InvalidInput(m) if m.contains("big.bin")),
        "{err:?}"
    );
}

#[cfg(unix)]
#[test]
fn run_files_skip_symlinks() {
    use std::os::unix::fs::symlink;
    let f = fixture();
    put(&f.workspace, "a.txt", "a");
    symlink(&f.outside, f.workspace.join("out")).unwrap();
    symlink(f.outside.join("secreto.txt"), f.workspace.join("s.txt")).unwrap();
    assert_eq!(paths(&f.files.run_files().unwrap()), vec!["a.txt"]);
}

#[test]
fn check_files_tests_win_and_report_shadowed() {
    let f = initialised();
    put(&f.workspace, "test/main.test.js", "trampa();\n");
    put(&f.workspace, "notas.txt", "n");

    let check = f.files.check_files().unwrap();
    assert_eq!(
        paths(&check.files),
        vec![
            "README.md",
            "notas.txt",
            "package.json",
            "src/main.js",
            "test/main.test.js"
        ]
    );
    assert_eq!(bytes_of(&check.files, "test/main.test.js"), b"test();\n");
    assert_eq!(check.shadowed, vec!["test/main.test.js".to_owned()]);
    // En disco no se toca.
    assert_eq!(
        fs::read_to_string(f.workspace.join("test/main.test.js")).unwrap(),
        "trampa();\n"
    );

    let f = initialised();
    assert!(f.files.check_files().unwrap().shadowed.is_empty());
}

#[test]
fn verify_files_with_and_without_solution() {
    let f = initialised();
    // Lo que el usuario cambie no cuenta para verificar.
    put(&f.workspace, "src/main.js", "cambiado");

    let without = f.files.verify_files(false).unwrap();
    assert_eq!(
        paths(&without),
        vec!["package.json", "src/main.js", "test/main.test.js"]
    );
    assert_eq!(bytes_of(&without, "src/main.js"), b"// tu c\xc3\xb3digo\n");

    let with = f.files.verify_files(true).unwrap();
    assert_eq!(paths(&with), paths(&without));
    assert_eq!(bytes_of(&with, "src/main.js"), "// solución\n".as_bytes());
}

// ------------------------------------------------ restablecer y solución

#[test]
fn reset_backs_up_then_restores() {
    let f = initialised();
    put(&f.workspace, "src/main.js", "mi trabajo");
    put(&f.workspace, "src/extra/util.js", "util");
    put(&f.workspace, "README.md", "mis notas");
    fs::remove_file(f.workspace.join("package.json")).unwrap();
    f.files.reveal_solution().unwrap();

    let backup = f.files.reset().unwrap();
    assert!(backup.starts_with(BACKUP_PREFIX), "{backup}");
    let stamp = &backup[BACKUP_PREFIX.len()..];
    assert_eq!(stamp.len(), "20261127-101010".len(), "{backup}");
    assert!(
        stamp
            .chars()
            .enumerate()
            .all(|(i, c)| if i == 8 { c == '-' } else { c.is_ascii_digit() }),
        "{backup}"
    );

    // El trabajo del usuario, entero, en la copia.
    let b = f.workspace.join(&backup);
    assert_eq!(
        fs::read_to_string(b.join("src/main.js")).unwrap(),
        "mi trabajo"
    );
    assert_eq!(
        fs::read_to_string(b.join("src/extra/util.js")).unwrap(),
        "util"
    );
    assert_eq!(
        fs::read_to_string(b.join("README.md")).unwrap(),
        "mis notas"
    );
    assert!(!b.join(SOLUTION_DIR).exists());

    // El código de partida vuelve; la solución sigue donde estaba.
    let ws = &f.workspace;
    assert_eq!(
        fs::read_to_string(ws.join("src/main.js")).unwrap(),
        "// tu código\n"
    );
    assert_eq!(fs::read_to_string(ws.join("package.json")).unwrap(), "{}\n");
    assert_eq!(
        fs::read_to_string(ws.join("README.md")).unwrap(),
        "# Enunciado\n"
    );
    assert!(!ws.join("src/extra").exists());
    assert!(ws.join(SOLUTION_DIR).join("src/main.js").exists());
}

#[test]
fn reset_restores_statement_over_starter_readme() {
    let f = fixture();
    f.files
        .init("# Enunciado\n", &[spec("README.md", "partida")], &[], &[])
        .unwrap();
    f.files.reset().unwrap();
    assert_eq!(
        fs::read_to_string(f.workspace.join("README.md")).unwrap(),
        "# Enunciado\n"
    );
}

#[test]
fn reset_twice_keeps_both_backups() {
    let f = initialised();
    put(&f.workspace, "src/main.js", "primero");
    let first = f.files.reset().unwrap();
    put(&f.workspace, "src/main.js", "segundo");
    let second = f.files.reset().unwrap();

    assert_ne!(first, second);
    assert_eq!(backups(&f.workspace), {
        let mut v = vec![first.clone(), second.clone()];
        v.sort();
        v
    });
    assert_eq!(
        fs::read_to_string(f.workspace.join(&first).join("src/main.js")).unwrap(),
        "primero"
    );
    assert_eq!(
        fs::read_to_string(f.workspace.join(&second).join("src/main.js")).unwrap(),
        "segundo"
    );
    // La segunda copia no contiene la primera.
    assert!(!f.workspace.join(&second).join(&first).exists());
}

#[test]
fn reset_without_internal_moves_nothing() {
    let f = initialised();
    put(&f.workspace, "src/main.js", "mi trabajo");
    f.files.remove_internal().unwrap();
    assert!(f.files.reset().is_err());
    assert_eq!(
        fs::read_to_string(f.workspace.join("src/main.js")).unwrap(),
        "mi trabajo"
    );
    assert!(backups(&f.workspace).is_empty());
}

#[test]
fn reveal_solution_copies_without_touching_user_files() {
    let f = initialised();
    put(&f.workspace, "src/main.js", "mi trabajo");
    f.files.reveal_solution().unwrap();
    let sol = f.workspace.join(SOLUTION_DIR);
    assert_eq!(
        fs::read_to_string(sol.join("src/main.js")).unwrap(),
        "// solución\n"
    );
    assert_eq!(
        fs::read_to_string(f.workspace.join("src/main.js")).unwrap(),
        "mi trabajo"
    );

    // Una segunda vez reemplaza la solución anterior.
    put(&sol, "sobra.txt", "x");
    f.files.reveal_solution().unwrap();
    assert!(!sol.join("sobra.txt").exists());
    assert!(sol.join("src/main.js").exists());
}

#[cfg(unix)]
#[test]
fn reveal_solution_does_not_follow_a_symlinked_solution_dir() {
    use std::os::unix::fs::symlink;
    let f = initialised();
    symlink(&f.outside, f.workspace.join(SOLUTION_DIR)).unwrap();
    assert!(f.files.reveal_solution().is_err());
    assert!(f.outside.join("secreto.txt").exists());
    assert!(!f.outside.join("src").exists());
}

#[test]
fn remove_internal_leaves_workspace() {
    let f = initialised();
    f.files.remove_internal().unwrap();
    assert!(!f.internal.exists());
    assert!(f.workspace.join("src/main.js").exists());
    assert!(f.workspace.join("README.md").exists());
    // Sin nada que borrar, no falla.
    f.files.remove_internal().unwrap();
}

// ------------------------------------------------------- ronda de arreglos 1

#[test]
fn init_rejects_reserved_root_names_and_duplicates() {
    let reserved = [
        "_solucion/main.js",
        "_solucion",
        "_copia-x/main.js",
        "_copia-",
    ];
    for bad in reserved {
        for list in 0..3 {
            let f = fixture();
            let mut lists = [vec![spec("ok.txt", "x")], vec![], vec![]];
            lists[list].push(spec(bad, "x"));
            let err = f
                .files
                .init("# E\n", &lists[0], &lists[1], &lists[2])
                .unwrap_err();
            assert!(
                matches!(err, Error::InvalidInput(_)),
                "{bad} {list}: {err:?}"
            );
            assert_eq!(fs::read_dir(&f.workspace).unwrap().count(), 0);
            assert_eq!(fs::read_dir(&f.internal).unwrap().count(), 0);
        }
    }
    // Más abajo no son reservados.
    let f = fixture();
    f.files
        .init("# E\n", &[spec("src/_solucion/a.js", "a")], &[], &[])
        .unwrap();

    for list in 0..3 {
        let f = fixture();
        let mut lists = [vec![], vec![], vec![]];
        lists[list].push(spec("a.js", "1"));
        lists[list].push(spec("a.js", "2"));
        let err = f
            .files
            .init("# E\n", &lists[0], &lists[1], &lists[2])
            .unwrap_err();
        assert!(matches!(err, Error::InvalidInput(_)), "{list}: {err:?}");
        assert_eq!(fs::read_dir(&f.workspace).unwrap().count(), 0);
    }
}

/// Ninguna ruta es prefijo de carpeta de otra.
fn assert_no_prefix_clash(files: &[RunFile]) {
    for a in files {
        for b in files {
            assert!(
                !b.path.starts_with(&format!("{}/", a.path)),
                "{} y {}",
                a.path,
                b.path
            );
        }
    }
}

#[test]
fn check_files_drops_user_dir_at_test_file_path() {
    let f = initialised();
    put(&f.workspace, "test/main.test.js/x", "trampa");
    put(&f.workspace, "test/main.test.js/y/z", "trampa");
    let check = f.files.check_files().unwrap();
    assert_no_prefix_clash(&check.files);
    assert_eq!(bytes_of(&check.files, "test/main.test.js"), b"test();\n");
    assert_eq!(
        check.shadowed,
        vec![
            "test/main.test.js/x".to_owned(),
            "test/main.test.js/y/z".to_owned()
        ]
    );
}

#[test]
fn check_files_drops_user_file_at_test_ancestor() {
    let f = initialised();
    put(&f.workspace, "test", "soy un archivo");
    put(&f.workspace, "test2", "otro");
    let check = f.files.check_files().unwrap();
    assert_no_prefix_clash(&check.files);
    assert_eq!(bytes_of(&check.files, "test/main.test.js"), b"test();\n");
    assert!(paths(&check.files).contains(&"test2"));
    assert_eq!(check.shadowed, vec!["test".to_owned()]);
    // En disco no se toca.
    assert_eq!(
        fs::read_to_string(f.workspace.join("test")).unwrap(),
        "soy un archivo"
    );
}

#[test]
fn verify_files_later_layer_wins_on_clashes() {
    let f = fixture();
    f.files
        .init(
            "# E\n",
            &[spec("lib", "archivo de partida"), spec("a/b.js", "b")],
            &[spec("a", "test que tapa la carpeta a")],
            &[spec("lib/x.js", "solución")],
        )
        .unwrap();
    let without = f.files.verify_files(false).unwrap();
    assert_no_prefix_clash(&without);
    assert_eq!(paths(&without), vec!["a", "lib"]);
    let with = f.files.verify_files(true).unwrap();
    assert_no_prefix_clash(&with);
    assert_eq!(paths(&with), vec!["a", "lib/x.js"]);
}

#[test]
fn new_rejects_symlinked_or_missing_workspace_and_nested_internal() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path().join("ws");
    let internal = tmp.path().join("int");
    fs::create_dir_all(&ws).unwrap();
    fs::create_dir_all(&internal).unwrap();
    assert!(ExerciseFiles::new(ws.clone(), internal.clone()).is_ok());

    assert!(ExerciseFiles::new(tmp.path().join("nada"), internal.clone()).is_err());
    put(tmp.path(), "archivo", "x");
    assert!(ExerciseFiles::new(tmp.path().join("archivo"), internal.clone()).is_err());

    assert!(ExerciseFiles::new(ws.clone(), ws.clone()).is_err());
    fs::create_dir_all(ws.join("dentro")).unwrap();
    assert!(ExerciseFiles::new(ws.clone(), ws.join("dentro")).is_err());
    assert!(ExerciseFiles::new(ws.clone(), tmp.path().to_path_buf()).is_err());

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&ws, tmp.path().join("alias")).unwrap();
        assert!(ExerciseFiles::new(tmp.path().join("alias"), internal.clone()).is_err());
    }
}

#[test]
fn run_limits_are_errors_not_truncation() {
    assert_eq!(MAX_RUN_FILES, 5_000);
    assert_eq!(MAX_RUN_BYTES, 50 * 1024 * 1024);

    let f = initialised();
    let files = f.files.with_run_limits(3, 1024);
    // README.md, package.json, src/main.js: justo en el límite.
    assert_eq!(files.run_files().unwrap().len(), 3);
    put(&f.workspace, "extra.txt", "x");
    let err = files.run_files().unwrap_err();
    assert!(
        matches!(&err, Error::InvalidInput(m) if m.contains('3')),
        "{err:?}"
    );
    // Con el test oculto encima también pasa del límite.
    fs::remove_file(f.workspace.join("extra.txt")).unwrap();
    assert!(files.check_files().is_err());
    assert!(files.verify_files(true).is_ok());

    let files = f.files.with_run_limits(100, 40);
    put(&f.workspace, "grande.txt", "a".repeat(41));
    let err = files.run_files().unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
}

#[test]
fn leftover_temp_files_are_hidden() {
    let f = fixture();
    put(&f.workspace, "a.txt", "a");
    put(&f.workspace, ".lal-0123abcd.tmp", "a medias");
    put(&f.workspace, "src/.lal-ffff.tmp", "a medias");
    let tree: Vec<String> = f
        .files
        .tree()
        .unwrap()
        .into_iter()
        .map(|n| n.path)
        .collect();
    assert_eq!(tree, vec!["src", "a.txt"]);
    assert_eq!(paths(&f.files.run_files().unwrap()), vec!["a.txt"]);
}

// ------------------------------------------- preparación en la carpeta interna

fn stage(internal: &Path) -> learn_core::Result<StagedExercise> {
    StagedExercise::write(
        internal.to_path_buf(),
        "# Enunciado\n",
        &[
            spec("src/main.js", "// tu código\n"),
            spec("package.json", "{}\n"),
        ],
        &[spec("test/main.test.js", "test();\n")],
        &[spec("src/main.js", "// solución\n")],
    )
}

#[test]
fn staged_exercise_writes_only_the_internal_layout() {
    let tmp = tempfile::tempdir().unwrap();
    let internal = tmp.path().join("datos/exercises/x");
    let staged = stage(&internal).unwrap();
    assert_eq!(
        fs::read_to_string(internal.join("statement.md")).unwrap(),
        "# Enunciado\n"
    );
    assert_eq!(
        fs::read_to_string(internal.join("starter/src/main.js")).unwrap(),
        "// tu código\n"
    );
    assert_eq!(
        fs::read_to_string(internal.join("tests/test/main.test.js")).unwrap(),
        "test();\n"
    );
    assert_eq!(
        fs::read_to_string(internal.join("solution/src/main.js")).unwrap(),
        "// solución\n"
    );
    let mut top: Vec<String> = fs::read_dir(&internal)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    top.sort();
    assert_eq!(top, ["solution", "starter", "statement.md", "tests"]);

    // Las mismas instantáneas que da `ExerciseFiles` del mismo ejercicio.
    let f = initialised();
    assert_eq!(
        staged.verify_files(false).unwrap(),
        f.files.verify_files(false).unwrap()
    );
    assert_eq!(
        staged.verify_files(true).unwrap(),
        f.files.verify_files(true).unwrap()
    );
}

#[test]
fn staged_exercise_validates_before_writing_and_needs_an_empty_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let internal = tmp.path().join("x");
    for bad in ["../fuera.txt", "_solucion/a", "a//b"] {
        let err = StagedExercise::write(
            internal.clone(),
            "# E\n",
            &[spec("ok.txt", "x")],
            &[spec(bad, "x")],
            &[],
        )
        .unwrap_err();
        assert!(matches!(err, Error::InvalidInput(_)), "{bad}: {err:?}");
        assert!(!internal.exists(), "{bad}");
        assert!(!tmp.path().join("fuera.txt").exists());
    }
    put(&internal, "viejo.txt", "x");
    let err = stage(&internal).unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert!(!internal.join("starter").exists());
}

#[test]
fn init_workspace_writes_statement_and_starter_only() {
    let f = fixture();
    stage(&f.internal).unwrap();
    f.files
        .init_workspace(
            "# Enunciado\n",
            &[
                spec("src/main.js", "// tu código\n"),
                spec("README.md", "pisado"),
            ],
        )
        .unwrap();
    let mut names: Vec<String> = f
        .files
        .run_files()
        .unwrap()
        .into_iter()
        .map(|r| r.path)
        .collect();
    names.sort();
    assert_eq!(names, ["README.md", "src/main.js"]);
    assert_eq!(
        fs::read_to_string(f.workspace.join("README.md")).unwrap(),
        "# Enunciado\n"
    );
    // Una carpeta con contenido no se toca.
    let err = f
        .files
        .init_workspace("# Otro\n", &[spec("src/main.js", "pisado")])
        .unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    assert_eq!(
        fs::read_to_string(f.workspace.join("src/main.js")).unwrap(),
        "// tu código\n"
    );
}

// ------------------------------------------- nombres de herramientas (.git…)

const TOOLING_BAD: [&str; 8] = [
    ".git/config",
    "src/.git/config",
    "a/b/.git/config",
    ".GIT/config",
    "pkg/.envrc",
    "x/.husky/pre-commit",
    "src/.VSCode/tasks.json",
    "a/.idea/x.xml",
];
const TOOLING_OK: [&str; 4] = [
    ".gitignore",
    ".github/x.yml",
    "src/.gitkeep",
    ".devcontainerx",
];

#[test]
fn init_rejects_tooling_names_at_any_depth() {
    for bad in TOOLING_BAD {
        for list in 0..3 {
            let f = fixture();
            let mut lists = [vec![spec("ok.txt", "x")], vec![], vec![]];
            lists[list].push(spec(bad, "x"));
            let err = f
                .files
                .init("# E\n", &lists[0], &lists[1], &lists[2])
                .unwrap_err();
            assert!(
                matches!(&err, Error::InvalidInput(m) if m.contains("herramientas")),
                "{bad} {list}: {err:?}"
            );
            assert_eq!(fs::read_dir(&f.workspace).unwrap().count(), 0);
            assert_eq!(fs::read_dir(&f.internal).unwrap().count(), 0);
        }
        let tmp = tempfile::tempdir().unwrap();
        let err = StagedExercise::write(
            tmp.path().join("staged"),
            "# E\n",
            &[spec(bad, "x")],
            &[],
            &[],
        )
        .unwrap_err();
        assert!(matches!(err, Error::InvalidInput(_)), "{bad}: {err:?}");
    }
    let f = fixture();
    let ok: Vec<FileSpec> = TOOLING_OK.iter().map(|p| spec(p, "x")).collect();
    f.files.init("# E\n", &ok, &ok, &ok).unwrap();
}

#[test]
fn editor_cannot_create_tooling_names() {
    let f = fixture();
    put(&f.workspace, "a.txt", "A");
    for bad in TOOLING_BAD {
        assert!(
            matches!(f.files.write(bad, "x"), Err(FsError::ToolingName(_))),
            "{bad}"
        );
        assert!(
            matches!(f.files.create_dir(bad), Err(FsError::ToolingName(_))),
            "{bad}"
        );
        assert!(
            matches!(f.files.rename("a.txt", bad), Err(FsError::ToolingName(_))),
            "{bad}"
        );
    }
    let msg = Error::from(FsError::ToolingName(".git".into())).to_string();
    assert!(msg.contains(".git"), "{msg}");
    assert_eq!(
        fs::read_dir(&f.workspace).unwrap().count(),
        1,
        "nada creado"
    );
    for ok in TOOLING_OK {
        f.files.write(ok, "x").unwrap();
    }
    f.files.create_dir("src/.github").unwrap();
    f.files.rename("a.txt", "src/.github/a.txt").unwrap();
    // Leer y borrar algo que ya existe (puesto por otro) sigue funcionando.
    put(&f.workspace, "viejo/.git/config", "x");
    assert!(f.files.read("viejo/.git/config").is_ok());
    f.files.delete("viejo/.git").unwrap();
}

#[test]
fn reset_and_reveal_refuse_an_internal_copy_with_tooling_names() {
    let f = initialised();
    put(&f.internal, "starter/src/.husky/pre-commit", "x");
    put(&f.internal, "solution/a/.envrc", "x");
    put(&f.workspace, "src/main.js", "mi trabajo");
    assert!(matches!(f.files.reset(), Err(Error::InvalidInput(_))));
    assert!(backups(&f.workspace).is_empty());
    assert_eq!(
        fs::read_to_string(f.workspace.join("src/main.js")).unwrap(),
        "mi trabajo"
    );
    assert!(matches!(
        f.files.reveal_solution(),
        Err(Error::InvalidInput(_))
    ));
    assert!(!f.workspace.join(SOLUTION_DIR).exists());
}

// ------------------------------------- carpetas de dependencias y de compilación

/// Una carpeta de trabajo con 6 000 archivos en `node_modules` y otras
/// carpetas pesadas, además del código del usuario.
fn heavy_workspace() -> Fixture {
    let f = initialised();
    for i in 0..6_000 {
        put(
            &f.workspace,
            &format!("node_modules/pkg{}/f{i}.js", i % 50),
            "x",
        );
    }
    for heavy in [
        "target/debug/app",
        "src/__pycache__/m.pyc",
        ".venv/lib/x.py",
        "venv/x",
        "a/b/build/out.o",
        "dist/x.js",
        ".next/x",
        ".turbo/x",
        ".cache/x",
        ".pytest_cache/x",
        ".mypy_cache/x",
        ".gradle/x",
        "vendor/bundle/ruby/x.rb",
    ] {
        put(&f.workspace, heavy, "pesado");
    }
    put(&f.workspace, "vendor/otro/keep.rb", "se copia");
    put(&f.workspace, "src/builder/keep.js", "se copia");
    f
}

#[test]
fn heavy_dirs_are_not_copied_to_containers() {
    let f = heavy_workspace();
    let run = f.files.run_files().unwrap();
    let mut got = paths(&run);
    got.sort_unstable();
    assert_eq!(
        got,
        [
            "README.md",
            "package.json",
            "src/builder/keep.js",
            "src/main.js",
            "vendor/otro/keep.rb"
        ]
    );
    let check = f.files.check_files().unwrap();
    assert!(paths(&check.files).contains(&"test/main.test.js"));
    assert!(
        !paths(&check.files)
            .iter()
            .any(|p| p.contains("node_modules") || p.contains("pesado")),
    );
}

#[test]
fn heavy_dirs_show_as_one_skipped_node() {
    let f = heavy_workspace();
    let tree = f.files.tree().unwrap();
    let skipped: Vec<&str> = tree
        .iter()
        .filter(|n| n.skipped)
        .map(|n| n.path.as_str())
        .collect();
    for dir in [
        "node_modules",
        "target",
        "src/__pycache__",
        ".venv",
        "a/b/build",
        "vendor/bundle",
    ] {
        assert!(skipped.contains(&dir), "{dir}: {skipped:?}");
    }
    assert!(tree.iter().all(|n| !n.path.starts_with("node_modules/")));
    assert!(tree.iter().all(|n| !n.path.starts_with("vendor/bundle/")));
    let vendor = tree.iter().find(|n| n.path == "vendor").unwrap();
    assert!(!vendor.skipped);
    assert!(tree.iter().any(|n| n.path == "vendor/otro/keep.rb"));
    assert!(tree.iter().any(|n| n.path == "src/main.js"));
    let node = tree.iter().find(|n| n.path == "node_modules").unwrap();
    assert_eq!(node.kind, NodeKind::Dir);
    assert!(tree.len() < 100, "{}", tree.len());
}

#[test]
fn heavy_dir_names_are_matched_exactly() {
    for (path, heavy) in [
        ("node_modules", true),
        ("a/node_modules", true),
        ("a/target", true),
        ("vendor/bundle", true),
        ("x/vendor/bundle", true),
        ("vendor", false),
        ("bundle", false),
        ("targets", false),
        ("src/builder", false),
    ] {
        assert_eq!(learn_core::exercise_fs::is_heavy_dir(path), heavy, "{path}");
    }
}
