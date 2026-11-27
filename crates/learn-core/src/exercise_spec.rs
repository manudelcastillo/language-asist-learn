//! La especificación de un ejercicio que entrega la IA y su validación.
//!
//! Es la frontera entre la salida de la IA y la ejecución de código en
//! Docker: todo lo que [`validate_spec`] deja pasar se escribe en disco y se
//! ejecuta, así que las reglas son estrictas y los mensajes de rechazo están
//! escritos para devolvérselos al modelo (en inglés, dirigidos a él) y que
//! corrija. Los comandos son líneas de shell por diseño: se ejecutan después
//! con `sh -c` dentro del contenedor aislado (sin red, sin privilegios) y no
//! se interpretan ni se sanean aquí más allá de su tamaño.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::exercise_fs::{
    BACKUP_PREFIX, FileSpec, README, SOLUTION_DIR, heavy_dir_of, is_reserved_root,
    is_valid_relative_path, tooling_component,
};
use crate::exercises::{Difficulty, ExerciseEnv, ExerciseKind};

/// Repositorios de imagen permitidos como base de un ejercicio.
pub const ALLOWED_IMAGES: &[&str] = &[
    "node",
    "python",
    "rust",
    "golang",
    "eclipse-temurin",
    "maven",
    "gradle",
    "ruby",
    "php",
    "gcc",
    "elixir",
    "denoland/deno",
    "oven/bun",
    "mcr.microsoft.com/dotnet/sdk",
    "swift",
    "debian",
    "alpine",
];

/// Archivos como mucho por lista.
pub const MAX_FILES_PER_LIST: usize = 20;
/// Bytes de contenido como mucho, sumando las tres listas: con el escapado
/// JSON, la especificación entera cabe en la respuesta de la IA
/// (`max_tokens` de la preparación).
pub const MAX_TOTAL_BYTES: usize = 80 * 1024;
/// Caracteres como mucho de un comando.
pub const MAX_COMMAND_CHARS: usize = 2_000;
/// Caracteres como mucho de la carpeta de trabajo del contenedor.
pub const MAX_WORKDIR_CHARS: usize = 200;
/// Tiempo de los tests si la especificación no lo indica.
pub const DEFAULT_TIMEOUT_SECONDS: u32 = 120;
/// Tiempo máximo de los tests.
pub const MAX_TIMEOUT_SECONDS: u32 = 300;
/// Carpeta de trabajo del contenedor: la de la especificación es esta o una
/// carpeta dentro de ella.
pub const DEFAULT_WORKDIR: &str = "/work";
/// Bytes como mucho del enunciado.
pub const MAX_STATEMENT_BYTES: usize = 50 * 1024;
/// Caracteres como mucho del motivo de un ejercicio solo de revisión.
pub const MAX_REASON_CHARS: usize = 2_000;
/// Bytes como mucho de la ruta de un archivo.
pub const MAX_PATH_BYTES: usize = 300;
const MAX_TAG_CHARS: usize = 128;
const LISTS: [&str; 3] = ["starterFiles", "testFiles", "solutionFiles"];

/// Un campo `null` (o ausente) cuenta como el valor por defecto.
fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// Lo que la IA entrega de un ejercicio. Los campos desconocidos se ignoran
/// al leer; el esquema que se le envía sí es estricto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExerciseSpec {
    #[serde(default, deserialize_with = "null_as_default")]
    pub statement: String,
    pub kind: ExerciseKind,
    #[serde(default)]
    pub review_only_reason: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub workdir: Option<String>,
    #[serde(default)]
    pub install_command: Option<String>,
    #[serde(default)]
    pub test_command: Option<String>,
    #[serde(default)]
    pub run_command: Option<String>,
    #[serde(default)]
    pub timeout_seconds: Option<u32>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub starter_files: Vec<FileSpec>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub test_files: Vec<FileSpec>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub solution_files: Vec<FileSpec>,
}

fn file_list_schema(description: &str) -> Value {
    json!({
        "type": "array",
        "description": format!(
            "{description} At most {MAX_FILES_PER_LIST} files; the three lists together hold at \
             most {} KB of content.",
            MAX_TOTAL_BYTES / 1024
        ),
        "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["path", "content"],
            "properties": {
                "path": {
                    "type": "string",
                    "description": "Relative path with `/` separators: no leading `/`, no `..`, no empty parts."
                },
                "content": {"type": "string", "description": "Full text of the file."}
            }
        }
    })
}

fn nullable_string(description: &str) -> Value {
    json!({"type": ["string", "null"], "description": description})
}

/// Esquema estricto de la especificación de un ejercicio.
pub fn exercise_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": [
            "statement", "kind", "reviewOnlyReason", "image", "workdir", "installCommand",
            "testCommand", "runCommand", "timeoutSeconds", "starterFiles", "testFiles",
            "solutionFiles"
        ],
        "properties": {
            "statement": {
                "type": "string",
                "description": "The exercise statement in Markdown: what to build or fix and how it is checked."
            },
            "kind": {
                "type": "string",
                "enum": ["tested", "reviewOnly"],
                "description": "`tested` when automated tests can check it in a container; `reviewOnly` otherwise."
            },
            "reviewOnlyReason": nullable_string("Why the exercise cannot be tested automatically (reviewOnly only)."),
            "image": nullable_string(&format!(
                "Base image as `<repository>:<tag>` with an explicit tag other than `latest`. \
                 Repository is one of: {}.",
                ALLOWED_IMAGES.join(", ")
            )),
            "workdir": nullable_string("Working directory inside the container: `/work` or a folder under it such as `/work/app`; defaults to /work."),
            "installCommand": nullable_string("Shell command that installs dependencies (the only step with network); optional."),
            "testCommand": nullable_string("Shell command that exits 0 only when the tests pass (tested only)."),
            "runCommand": nullable_string("Shell command that runs the learner's program; optional."),
            "timeoutSeconds": {
                "type": ["integer", "null"],
                "description": "Time limit of the tests in seconds, 1 to 300; defaults to 120."
            },
            "starterFiles": file_list_schema("Files the learner starts with. At least one."),
            "testFiles": file_list_schema("Hidden test files; they must not share a path with a starter file."),
            "solutionFiles": file_list_schema(
                "Reference solution: files that replace a starter file (same path) or are new. \
                 The tests must fail without them and pass with them."
            )
        }
    })
}

/// Esquema de la propuesta de tres ejercicios de una sección.
pub fn outline_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["exercises"],
        "properties": {
            "exercises": {
                "type": "array",
                "minItems": 3,
                "maxItems": 3,
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["title", "goal", "difficulty"],
                    "properties": {
                        "title": {"type": "string", "description": "Short exercise title."},
                        "goal": {
                            "type": "string",
                            "description": "One or two sentences: what the learner has to build or fix."
                        },
                        "difficulty": {"type": "string", "enum": ["easy", "medium", "hard"]}
                    }
                }
            }
        }
    })
}

/// [`outline_schema`] como se envía al proveedor: sin `minItems` ni
/// `maxItems`, que no todos admiten (el número se comprueba al leer).
pub(crate) fn outline_output_schema() -> Value {
    let mut schema = outline_schema();
    if let Some(exercises) = schema["properties"]["exercises"].as_object_mut() {
        exercises.remove("minItems");
        exercises.remove("maxItems");
    }
    schema
}

/// Lee la dificultad de una propuesta; `None` si no es una de las tres.
pub(crate) fn parse_difficulty(text: &str) -> Option<Difficulty> {
    match text.trim().to_ascii_lowercase().as_str() {
        "easy" => Some(Difficulty::Easy),
        "medium" => Some(Difficulty::Medium),
        "hard" => Some(Difficulty::Hard),
        _ => None,
    }
}

fn allowed_images_list() -> String {
    ALLOWED_IMAGES.join(", ")
}

/// Comprueba una imagen base: `<repositorio>:<etiqueta>` con exactamente un
/// `:`, sin espacios ni `@` (nada de digest), repositorio idéntico a uno de
/// [`ALLOWED_IMAGES`] (distingue mayúsculas, sin registro alternativo) y
/// etiqueta explícita, distinta de `latest`.
pub fn validate_image(image: &str) -> Result<(), String> {
    if image.chars().any(char::is_whitespace) || image.contains('@') {
        return Err(format!(
            "image `{image}` must not contain whitespace or `@` (no digests, no extra arguments)"
        ));
    }
    let mut parts = image.split(':');
    let (Some(repository), Some(tag), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(format!(
            "image `{image}` must have the form `<repository>:<tag>` with exactly one `:`"
        ));
    };
    if !ALLOWED_IMAGES.contains(&repository) {
        return Err(format!(
            "image `{image}` is not allowed; choose one of: {}",
            allowed_images_list()
        ));
    }
    if tag == "latest" {
        return Err(format!(
            "image `{image}` must use an explicit tag, not `latest`"
        ));
    }
    let mut chars = tag.chars();
    let valid_tag = tag.chars().count() <= MAX_TAG_CHARS
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
    if !valid_tag {
        return Err(format!(
            "image `{image}` has an invalid tag: use 1 to {MAX_TAG_CHARS} characters from \
             letters, digits, `_`, `.` and `-`, not starting with `.` or `-`"
        ));
    }
    Ok(())
}

/// Un comando recortado; `None` si es nulo o solo tiene espacios.
fn normalized_command(command: Option<&str>) -> Option<&str> {
    command.map(str::trim).filter(|c| !c.is_empty())
}

fn check_command(name: &str, command: Option<&str>, problems: &mut Vec<String>) {
    let Some(command) = normalized_command(command) else {
        return;
    };
    if command.chars().count() > MAX_COMMAND_CHARS {
        problems.push(format!(
            "{name} is longer than {MAX_COMMAND_CHARS} characters; shorten it or move the logic into a script file"
        ));
    }
    if command.contains('\0') {
        problems.push(format!("{name} must not contain NUL characters"));
    }
}

fn check_workdir(workdir: &str, problems: &mut Vec<String>) {
    let under_work = workdir == DEFAULT_WORKDIR
        || workdir
            .strip_prefix("/work/")
            .is_some_and(is_valid_relative_path);
    let clean = workdir.chars().count() <= MAX_WORKDIR_CHARS
        && !workdir.chars().any(|c| c.is_whitespace() || c.is_control());
    if !(under_work && clean) {
        problems.push(format!(
            "workdir `{workdir}` is not valid: workdir must be /work or a folder under it \
             (for example `/work/app`), at most {MAX_WORKDIR_CHARS} characters, without \
             whitespace, `.`, `..` or empty parts"
        ));
    }
}

/// Comprueba una lista de archivos: cantidad, rutas, nombres reservados y
/// repetidas. Devuelve las rutas válidas y distintas.
fn check_list<'a>(
    list: &str,
    files: &'a [FileSpec],
    problems: &mut Vec<String>,
) -> BTreeSet<&'a str> {
    if files.len() > MAX_FILES_PER_LIST {
        problems.push(format!(
            "{list} has {} files; at most {MAX_FILES_PER_LIST} are allowed",
            files.len()
        ));
    }
    let mut seen = BTreeSet::new();
    for file in files {
        let path = file.path.as_str();
        if path.chars().any(char::is_control) {
            problems.push(format!(
                "{list}: path `{}` contains control characters; use plain visible characters",
                path.escape_debug()
            ));
            continue;
        }
        if path.len() > MAX_PATH_BYTES {
            problems.push(format!(
                "{list}: a path is longer than {MAX_PATH_BYTES} bytes; use a shorter path"
            ));
            continue;
        }
        if !is_valid_relative_path(path) {
            problems.push(format!(
                "{list}: path `{path}` is not valid; use a relative path with `/` separators, \
                 without `.`, `..`, empty parts, a leading `/` or backslashes"
            ));
            continue;
        }
        let first = path.split('/').next().unwrap_or_default();
        if is_reserved_root(first) {
            problems.push(format!(
                "{list}: path `{path}` is reserved; do not start paths with `{SOLUTION_DIR}/` or `{BACKUP_PREFIX}`"
            ));
            continue;
        }
        if path.split('/').rev().skip(1).any(|part| part == README) {
            problems.push(format!(
                "{list}: path `{path}` uses `{README}` as a folder; `{README}` must be a file"
            ));
            continue;
        }
        if path == README && list != LISTS[0] {
            problems.push(format!(
                "{list}: path `{path}` is reserved; `{README}` at the root is the statement \
                 shown to the learner: put it only in starterFiles (it is replaced by the statement)"
            ));
            continue;
        }
        if let Some(dir) = heavy_dir_of(path) {
            problems.push(format!(
                "{list}: path `{path}` is inside `{dir}`, a dependency or build folder that is \
                 not copied to the container; put the exercise code elsewhere"
            ));
            continue;
        }
        if let Some(name) = tooling_component(path) {
            problems.push(format!(
                "{list}: path `{path}` contains `{name}`, which editors and tools on the \
                 learner's machine may execute or trust; do not use it at any depth"
            ));
            continue;
        }
        if !seen.insert(path) {
            problems.push(format!("{list}: path `{path}` appears more than once"));
        }
    }
    seen
}

/// Detecta una ruta que es archivo en una lista y carpeta en otra (o de otro
/// archivo): al juntarse en la carpeta del ejercicio no se podrían crear.
fn check_file_dir_clash(paths: &BTreeSet<&str>, problems: &mut Vec<String>) {
    let dirs: BTreeSet<String> = paths
        .iter()
        .flat_map(|path| {
            let parts: Vec<&str> = path.split('/').collect();
            (1..parts.len())
                .map(|depth| parts[..depth].join("/"))
                .collect::<Vec<_>>()
        })
        .collect();
    for path in paths {
        if dirs.contains(*path) {
            problems.push(format!(
                "path `{path}` is used both as a file and as a folder"
            ));
        }
    }
}

/// Todos los problemas de `spec`, en frases cortas dirigidas al modelo para
/// que corrija. `Ok` solo si es seguro escribirla en disco y ejecutarla.
pub fn validate_spec(spec: &ExerciseSpec) -> Result<(), Vec<String>> {
    let mut problems = Vec::new();
    if spec.statement.trim().is_empty() {
        problems.push("statement is empty; write the exercise statement".to_owned());
    }
    if spec.statement.len() > MAX_STATEMENT_BYTES {
        problems.push(format!(
            "statement is longer than {MAX_STATEMENT_BYTES} bytes; make it shorter"
        ));
    }
    let starter = check_list(LISTS[0], &spec.starter_files, &mut problems);
    let tests = check_list(LISTS[1], &spec.test_files, &mut problems);
    let solution = check_list(LISTS[2], &spec.solution_files, &mut problems);
    if spec.starter_files.is_empty() {
        problems.push("starterFiles is empty; provide at least one starter file".to_owned());
    }
    let total: usize = [&spec.starter_files, &spec.test_files, &spec.solution_files]
        .iter()
        .flat_map(|list| list.iter())
        .map(|file| file.content.len())
        .sum();
    if total > MAX_TOTAL_BYTES {
        problems.push(format!(
            "the files total {total} bytes; the limit is {MAX_TOTAL_BYTES} bytes ({} KB) across \
             starterFiles, testFiles and solutionFiles",
            MAX_TOTAL_BYTES / 1024
        ));
    }
    for path in starter.intersection(&tests) {
        problems.push(format!(
            "test file `{path}` has the same path as a starter file; tests must be separate files"
        ));
    }
    for path in solution.intersection(&tests) {
        problems.push(format!(
            "solution file `{path}` has the same path as a test file; solutions must only replace starter files or be new"
        ));
    }
    let all: BTreeSet<&str> = starter
        .iter()
        .chain(&tests)
        .chain(&solution)
        .copied()
        .collect();
    check_file_dir_clash(&all, &mut problems);

    match spec.kind {
        ExerciseKind::ReviewOnly => {
            let reason = spec.review_only_reason.as_deref().map(str::trim);
            if reason.is_some_and(|r| r.chars().count() > MAX_REASON_CHARS) {
                problems.push(format!(
                    "reviewOnlyReason is longer than {MAX_REASON_CHARS} characters; shorten it"
                ));
            }
            if reason.is_none_or(str::is_empty) {
                problems.push(
                    "reviewOnlyReason is empty; explain why the exercise cannot be tested automatically"
                        .to_owned(),
                );
            }
        }
        ExerciseKind::Tested => check_tested(spec, &mut problems),
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

fn check_tested(spec: &ExerciseSpec, problems: &mut Vec<String>) {
    match spec.image.as_deref() {
        None => problems.push(format!(
            "image is required for a tested exercise; choose one of: {}, with an explicit tag",
            allowed_images_list()
        )),
        Some(image) => {
            if let Err(problem) = validate_image(image) {
                problems.push(problem);
            }
        }
    }
    if normalized_command(spec.test_command.as_deref()).is_none() {
        problems.push(
            "testCommand is empty; a tested exercise needs a command that runs the tests"
                .to_owned(),
        );
    }
    check_command("testCommand", spec.test_command.as_deref(), problems);
    check_command("installCommand", spec.install_command.as_deref(), problems);
    check_command("runCommand", spec.run_command.as_deref(), problems);
    if let Some(workdir) = spec.workdir.as_deref() {
        check_workdir(workdir, problems);
    }
    if let Some(timeout) = spec.timeout_seconds
        && !(1..=MAX_TIMEOUT_SECONDS).contains(&timeout)
    {
        problems.push(format!(
            "timeoutSeconds is {timeout}; it must be between 1 and {MAX_TIMEOUT_SECONDS}"
        ));
    }
    if spec.test_files.is_empty() {
        problems
            .push("testFiles is empty; a tested exercise needs at least one test file".to_owned());
    }
    if spec.solution_files.is_empty() {
        problems.push(
            "solutionFiles is empty; a tested exercise needs a reference solution that makes the tests pass"
                .to_owned(),
        );
    } else {
        let starter_content: BTreeMap<&str, &str> = spec
            .starter_files
            .iter()
            .map(|f| (f.path.as_str(), f.content.as_str()))
            .collect();
        let changes_something = spec.solution_files.iter().any(|f| {
            starter_content
                .get(f.path.as_str())
                .is_none_or(|content| *content != f.content)
        });
        if !changes_something {
            problems.push(
                "every solution file is identical to its starter file; the solution must change or add code so that the tests pass"
                    .to_owned(),
            );
        }
    }
}

/// El entorno de un ejercicio `tested` ya validado: `/work` y 120 s por
/// defecto; los comandos recortados y los vacíos como ausentes.
pub fn env_from_spec(spec: &ExerciseSpec) -> ExerciseEnv {
    let command = |c: &Option<String>| normalized_command(c.as_deref()).map(str::to_owned);
    ExerciseEnv {
        image: spec.image.clone().unwrap_or_default(),
        workdir: spec
            .workdir
            .clone()
            .unwrap_or_else(|| DEFAULT_WORKDIR.to_owned()),
        install_command: command(&spec.install_command),
        test_command: command(&spec.test_command),
        run_command: command(&spec.run_command),
        timeout_seconds: spec.timeout_seconds.unwrap_or(DEFAULT_TIMEOUT_SECONDS),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, content: &str) -> FileSpec {
        FileSpec {
            path: path.into(),
            content: content.into(),
        }
    }

    fn tested() -> ExerciseSpec {
        ExerciseSpec {
            statement: "Implement add.".into(),
            kind: ExerciseKind::Tested,
            review_only_reason: None,
            image: Some("python:3.13".into()),
            workdir: None,
            install_command: None,
            test_command: Some("python -m unittest".into()),
            run_command: None,
            timeout_seconds: None,
            starter_files: vec![file("add.py", "def add(a, b):\n    pass\n")],
            test_files: vec![file("test_add.py", "import add\n")],
            solution_files: vec![file("add.py", "def add(a, b):\n    return a + b\n")],
        }
    }

    fn problems(spec: &ExerciseSpec) -> Vec<String> {
        validate_spec(spec).expect_err("debería rechazarse")
    }

    fn assert_mentions(spec: &ExerciseSpec, needle: &str) {
        let found = problems(spec);
        assert!(
            found.iter().any(|p| p.contains(needle)),
            "{needle}: {found:?}"
        );
    }

    #[test]
    fn validate_image_cases() {
        for ok in [
            "node:22-alpine",
            "python:3.13",
            "mcr.microsoft.com/dotnet/sdk:9.0",
            "denoland/deno:2.1.4",
        ] {
            assert_eq!(validate_image(ok), Ok(()), "{ok}");
        }
        for bad in [
            "node",
            "node:latest",
            "evil/img:1",
            "docker.io/library/node:22",
            "node:22@sha256:abc",
            "node:",
            "NODE:22",
            "node:22 --privileged",
            "node:22:3",
            "node:-1",
            "node:.x",
            ":22",
            "",
            &format!("node:{}", "a".repeat(129)),
        ] {
            assert!(validate_image(bad).is_err(), "{bad}");
        }
        assert_eq!(validate_image(&format!("node:{}", "a".repeat(128))), Ok(()));
        let msg = validate_image("evil/img:1").unwrap_err();
        assert!(
            msg.contains("not allowed") && msg.contains("node, python"),
            "{msg}"
        );
    }

    #[test]
    fn valid_tested_spec_passes() {
        assert_eq!(validate_spec(&tested()), Ok(()));
    }

    #[test]
    fn valid_review_only_spec_passes() {
        let spec = ExerciseSpec {
            kind: ExerciseKind::ReviewOnly,
            review_only_reason: Some("Needs a design discussion".into()),
            image: Some("evil/img:1".into()),
            test_command: Some("  ".into()),
            test_files: vec![],
            solution_files: vec![],
            ..tested()
        };
        assert_eq!(validate_spec(&spec), Ok(()));
        let spec = ExerciseSpec {
            review_only_reason: Some(" ".into()),
            ..spec
        };
        assert_mentions(&spec, "reviewOnlyReason");
    }

    #[test]
    fn spec_rejects_too_many_files() {
        let spec = ExerciseSpec {
            starter_files: (0..21).map(|i| file(&format!("f{i}.py"), "x")).collect(),
            ..tested()
        };
        assert_mentions(&spec, "starterFiles has 21 files; at most 20");
        let spec = ExerciseSpec {
            starter_files: (0..20).map(|i| file(&format!("f{i}.py"), "x")).collect(),
            ..tested()
        };
        assert_eq!(validate_spec(&spec), Ok(()));
    }

    #[test]
    fn spec_rejects_oversize() {
        let spec = ExerciseSpec {
            starter_files: vec![file("big.txt", &"x".repeat(5 * 1024 * 1024))],
            ..tested()
        };
        assert_mentions(&spec, "bytes");
        // La suma de las tres listas cuenta: 80 KB justos pasan, uno más no.
        let quarter = "x".repeat(20 * 1024);
        let spec = ExerciseSpec {
            starter_files: vec![file("a.txt", &quarter)],
            test_files: vec![file("t.txt", &quarter)],
            solution_files: vec![
                file("a.txt", &format!("{}y", &quarter[1..])),
                file("b.txt", &quarter),
            ],
            ..tested()
        };
        assert_eq!(validate_spec(&spec), Ok(()));
        let spec = ExerciseSpec {
            solution_files: vec![
                file("a.txt", &format!("{quarter}y")),
                file("b.txt", &quarter),
            ],
            ..spec
        };
        assert_mentions(&spec, "limit is 81920 bytes (80 KB)");
        let third = "x".repeat(70 * 1024);
        let spec = ExerciseSpec {
            starter_files: vec![file("a.txt", &third)],
            test_files: vec![file("t.txt", &third)],
            solution_files: vec![file("a.txt", &format!("{third}y")), file("b.txt", &third)],
            ..tested()
        };
        assert_mentions(&spec, "bytes");
    }

    #[test]
    fn spec_rejects_bad_paths() {
        for bad in [
            "../x",
            "/abs",
            "a//b",
            "_solucion/x",
            "_copia-2026/x",
            "a/./b",
            "a\\b",
            "",
        ] {
            let spec = ExerciseSpec {
                starter_files: vec![file(bad, "x")],
                ..tested()
            };
            assert_mentions(&spec, &format!("`{bad}`"));
        }
        let spec = ExerciseSpec {
            starter_files: vec![file("a.py", "x"), file("a.py", "y")],
            ..tested()
        };
        assert_mentions(&spec, "more than once");
        let spec = ExerciseSpec {
            starter_files: vec![file("a", "x")],
            test_files: vec![file("a/t.py", "y")],
            ..tested()
        };
        assert_mentions(&spec, "both as a file and as a folder");
    }

    #[test]
    fn spec_rejects_test_shadowing_starter() {
        let spec = ExerciseSpec {
            test_files: vec![file("add.py", "x")],
            ..tested()
        };
        assert_mentions(&spec, "same path as a starter file");
        let spec = ExerciseSpec {
            test_files: vec![file("test_add.py", "x")],
            solution_files: vec![file("test_add.py", "y")],
            ..tested()
        };
        assert_mentions(&spec, "same path as a test file");
    }

    #[test]
    fn spec_rejects_empty_test_command() {
        for command in [None, Some("   ".to_owned())] {
            let spec = ExerciseSpec {
                test_command: command,
                ..tested()
            };
            assert_mentions(&spec, "testCommand is empty");
        }
        let spec = ExerciseSpec {
            test_command: Some("a\0b".into()),
            ..tested()
        };
        assert_mentions(&spec, "NUL");
        let spec = ExerciseSpec {
            install_command: Some("x".repeat(2_001)),
            ..tested()
        };
        assert_mentions(&spec, "installCommand is longer");
    }

    #[test]
    fn spec_rejects_tested_without_tests_or_solution() {
        let spec = ExerciseSpec {
            test_files: vec![],
            ..tested()
        };
        assert_mentions(&spec, "testFiles is empty");
        let spec = ExerciseSpec {
            solution_files: vec![],
            ..tested()
        };
        assert_mentions(&spec, "solutionFiles is empty");
        let spec = ExerciseSpec {
            solution_files: tested().starter_files,
            ..tested()
        };
        assert_mentions(&spec, "identical");
        let spec = ExerciseSpec {
            starter_files: vec![],
            solution_files: vec![],
            ..tested()
        };
        assert_mentions(&spec, "starterFiles is empty");
        let spec = ExerciseSpec {
            image: None,
            statement: " ".into(),
            ..tested()
        };
        assert_mentions(&spec, "image is required");
        assert_mentions(&spec, "statement is empty");
    }

    #[test]
    fn spec_rejects_timeout_out_of_range() {
        for t in [0, 301] {
            let spec = ExerciseSpec {
                timeout_seconds: Some(t),
                ..tested()
            };
            assert_mentions(&spec, "timeoutSeconds");
        }
        for t in [1, 300] {
            let spec = ExerciseSpec {
                timeout_seconds: Some(t),
                ..tested()
            };
            assert_eq!(validate_spec(&spec), Ok(()));
        }
    }

    #[test]
    fn spec_rejects_workdir_outside_work() {
        for bad in [
            "work",
            "/",
            "//",
            "/.",
            "/./",
            "//.",
            "/etc",
            "/proc",
            "/usr",
            "/work/../etc",
            "/work/./a",
            "/work//a",
            "/work/",
            "/workspace",
            "/work a",
            "/work/a\\b",
            &format!("/work/{}", "a".repeat(200)),
            "",
        ] {
            let spec = ExerciseSpec {
                workdir: Some(bad.into()),
                ..tested()
            };
            assert_mentions(&spec, "workdir");
        }
        let msg = &problems(&ExerciseSpec {
            workdir: Some("/etc".into()),
            ..tested()
        })[0];
        assert!(msg.contains("must be /work or a folder under it"), "{msg}");
        for ok in ["/work", "/work/app", "/work/a/b-c_d.e"] {
            let spec = ExerciseSpec {
                workdir: Some(ok.into()),
                ..tested()
            };
            assert_eq!(validate_spec(&spec), Ok(()), "{ok}");
        }
    }

    #[test]
    fn spec_rejects_oversize_texts() {
        let spec = ExerciseSpec {
            statement: "x".repeat(50 * 1024 + 1),
            ..tested()
        };
        assert_mentions(&spec, "statement is longer");
        let spec = ExerciseSpec {
            statement: "x".repeat(50 * 1024),
            ..tested()
        };
        assert_eq!(validate_spec(&spec), Ok(()));
        let spec = ExerciseSpec {
            kind: ExerciseKind::ReviewOnly,
            review_only_reason: Some("x".repeat(2_001)),
            ..tested()
        };
        assert_mentions(&spec, "reviewOnlyReason is longer");
    }

    #[test]
    fn spec_rejects_long_or_control_paths_and_editor_folders() {
        let long = format!("{}/{}/a.py", "d".repeat(200), "e".repeat(100));
        let spec = ExerciseSpec {
            starter_files: vec![file(&long, "x")],
            ..tested()
        };
        assert_mentions(&spec, "longer than 300 bytes");
        let spec = ExerciseSpec {
            starter_files: vec![file(&vec!["a".repeat(59); 5].join("/"), "x")],
            ..tested()
        };
        assert_eq!(validate_spec(&spec), Ok(()));
        for bad in ["a\u{7}b.py", "a\nb.py", "a\u{85}b.py"] {
            let spec = ExerciseSpec {
                starter_files: vec![file(bad, "x")],
                ..tested()
            };
            assert_mentions(&spec, "control characters");
        }
        for bad in [
            ".git/config",
            ".vscode/tasks.json",
            ".idea/x.xml",
            ".devcontainer/devcontainer.json",
            ".envrc",
            ".husky/pre-commit",
            "src/.git/config",
            "a/b/.git/config",
            ".GIT/config",
            "src/.VSCode/settings.json",
            "pkg/.envrc",
        ] {
            for list in 0..3 {
                let mut spec = tested();
                let target = match list {
                    0 => &mut spec.starter_files,
                    1 => &mut spec.test_files,
                    _ => &mut spec.solution_files,
                };
                target.push(file(bad, "x"));
                assert_mentions(&spec, "editors and tools");
            }
        }
        for ok in [
            ".gitignore",
            ".github/x.yml",
            ".eslintrc",
            ".storybook/main.js",
            "src/.gitkeep",
        ] {
            let spec = ExerciseSpec {
                starter_files: vec![file(ok, "x")],
                solution_files: vec![file(ok, "y")],
                ..tested()
            };
            assert_eq!(validate_spec(&spec), Ok(()), "{ok}");
        }
    }

    #[test]
    fn spec_rejects_code_under_heavy_folders() {
        for bad in [
            "node_modules/x/index.js",
            "src/target/a.rs",
            "build/out.js",
            "a/__pycache__/m.py",
            "vendor/bundle/x.rb",
            "lib/vendor/bundle/x.rb",
            ".venv/x.py",
            "dist/index.js",
        ] {
            for list in 0..3 {
                let mut spec = tested();
                let target = match list {
                    0 => &mut spec.starter_files,
                    1 => &mut spec.test_files,
                    _ => &mut spec.solution_files,
                };
                target.push(file(bad, "x"));
                assert_mentions(&spec, "dependency or build folder");
            }
        }
        for ok in [
            "vendor/x.rb",
            "builder/a.js",
            "src/dist.js",
            "build.gradle",
            "target.txt",
        ] {
            let spec = ExerciseSpec {
                starter_files: vec![file(ok, "x")],
                ..tested()
            };
            assert_eq!(validate_spec(&spec), Ok(()), "{ok}");
        }
    }

    #[test]
    fn spec_reports_all_problems_at_once() {
        let spec = ExerciseSpec {
            statement: String::new(),
            image: Some("evil/img:1".into()),
            test_command: None,
            timeout_seconds: Some(0),
            workdir: Some("rel".into()),
            starter_files: vec![file("../x", "1")],
            test_files: vec![],
            solution_files: vec![],
            ..tested()
        };
        let found = problems(&spec);
        assert!(found.len() >= 7, "{found:?}");
    }

    #[test]
    fn env_from_spec_applies_defaults_and_trims() {
        let env = env_from_spec(&ExerciseSpec {
            install_command: Some("   ".into()),
            run_command: Some(" python add.py ".into()),
            test_command: Some(" pytest ".into()),
            ..tested()
        });
        assert_eq!(env.image, "python:3.13");
        assert_eq!(env.workdir, "/work");
        assert_eq!(env.timeout_seconds, 120);
        assert_eq!(env.install_command, None);
        assert_eq!(env.run_command.as_deref(), Some("python add.py"));
        assert_eq!(env.test_command.as_deref(), Some("pytest"));
        let env = env_from_spec(&ExerciseSpec {
            workdir: Some("/app".into()),
            timeout_seconds: Some(30),
            ..tested()
        });
        assert_eq!((env.workdir.as_str(), env.timeout_seconds), ("/app", 30));
    }

    #[test]
    fn spec_deserializes_tolerantly() {
        let spec: ExerciseSpec = serde_json::from_value(json!({
            "statement": "s",
            "kind": "reviewOnly",
            "reviewOnlyReason": null,
            "image": null,
            "starterFiles": [{"path": "a", "content": "b", "extra": 1}],
            "testFiles": null,
            "unknown": true
        }))
        .unwrap();
        assert_eq!(spec.kind, ExerciseKind::ReviewOnly);
        assert_eq!(spec.starter_files.len(), 1);
        assert!(spec.test_files.is_empty() && spec.solution_files.is_empty());
        assert_eq!(spec.timeout_seconds, None);
    }

    #[test]
    fn spec_readme_rules() {
        // Un README.md de partida en la raíz vale (el enunciado lo sustituye).
        let spec = ExerciseSpec {
            starter_files: vec![file("README.md", "x"), file("add.py", "y")],
            ..tested()
        };
        assert_eq!(validate_spec(&spec), Ok(()));
        let spec = ExerciseSpec {
            starter_files: vec![file("docs/README.md", "x"), file("add.py", "y")],
            ..tested()
        };
        assert_eq!(validate_spec(&spec), Ok(()));
        // En la raíz de los tests o de la solución, no.
        let spec = ExerciseSpec {
            test_files: vec![file("README.md", "x"), file("test_add.py", "y")],
            ..tested()
        };
        assert_mentions(&spec, "testFiles: path `README.md` is reserved");
        let spec = ExerciseSpec {
            solution_files: vec![file("README.md", "x"), file("add.py", "z")],
            ..tested()
        };
        assert_mentions(&spec, "solutionFiles: path `README.md` is reserved");
        // Como carpeta, en ninguna lista.
        for list in 0..3 {
            let mut spec = tested();
            let bad = file("README.md/x.py", "x");
            match list {
                0 => spec.starter_files.push(bad),
                1 => spec.test_files.push(bad),
                _ => spec.solution_files.push(bad),
            }
            assert_mentions(&spec, "`README.md/x.py`");
        }
        let spec = ExerciseSpec {
            starter_files: vec![file("src/README.md/a.py", "x"), file("add.py", "y")],
            ..tested()
        };
        assert_mentions(&spec, "`src/README.md/a.py`");
    }

    #[test]
    fn spec_limits_fit_one_answer() {
        assert_eq!(MAX_FILES_PER_LIST, 20);
        assert_eq!(MAX_TOTAL_BYTES, 80 * 1024);
        let description = exercise_schema()["properties"]["testFiles"]["description"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            description.contains("At most 20 files") && description.contains("80 KB"),
            "{description}"
        );
    }

    #[test]
    fn schemas_are_strict() {
        let schema = exercise_schema();
        assert_eq!(schema["additionalProperties"], false);
        let required = schema["required"].as_array().unwrap().len();
        assert_eq!(required, schema["properties"].as_object().unwrap().len());
        let outline = outline_schema();
        assert_eq!(outline["properties"]["exercises"]["minItems"], 3);
        assert_eq!(outline["properties"]["exercises"]["maxItems"], 3);
        assert!(
            outline_output_schema()["properties"]["exercises"]
                .get("minItems")
                .is_none()
        );
    }
}
