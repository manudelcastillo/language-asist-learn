//! La carpeta de trabajo de un ejercicio y su copia interna: nombres, árbol,
//! lectura y escritura confinadas, los archivos que van a un contenedor,
//! "Restablecer archivos" con copia previa y "Ver solución".
//!
//! Es la frontera de seguridad de la escritura: las rutas llegan de la IA (los
//! archivos de un ejercicio generado) y de la UI, así que todas se tratan como
//! hostiles. Reglas para toda ruta relativa:
//!
//! 1. Léxicas: nada de rutas vacías o absolutas, componentes `.`, `..` o
//!    vacíos, `\`, NUL ni componentes de más de 255 bytes ([`FsError::InvalidPath`]).
//! 2. Se recorre desde la raíz componente a componente con `symlink_metadata`
//!    (sin seguir nada): un enlace simbólico en un tramo intermedio es
//!    [`FsError::OutsideWorkspace`] aunque apunte dentro. En el último tramo,
//!    leer o escribir un enlace se rechaza; borrarlo borra el enlace, no su
//!    destino.
//! 3. Los archivos se crean con `create_new` (que no sigue un enlace) y se
//!    colocan con `rename` (que reemplaza la entrada, no la sigue).
//!
//! Riesgo residual documentado: entre la comprobación y la operación, un
//! proceso local concurrente podría cambiar un tramo por un enlace (al leer
//! un archivo, al renombrar sobre un destino recién creado). El modelo de
//! amenaza son rutas hostiles, no un atacante local concurrente.
//!
//! Nada de este módulo borra la carpeta de trabajo, y nada sobrescribe el
//! trabajo del usuario salvo sus propias ediciones: "Restablecer" mueve antes
//! todo a una copia `_copia-…/` y nunca la borra.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File, FileType, Metadata, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::repo_fs::{join, looks_binary};
use crate::{Error, Result};

/// Tope de un archivo que se edita, y de uno que se copia a un contenedor.
pub const MAX_EDIT_BYTES: usize = 1024 * 1024;
/// Carpeta, en la raíz de trabajo, donde "Ver solución" deja la solución.
pub const SOLUTION_DIR: &str = "_solucion";
/// Prefijo de las copias que hace "Restablecer archivos".
pub const BACKUP_PREFIX: &str = "_copia-";
/// Tope de nodos de [`ExerciseFiles::tree`].
pub const MAX_TREE_NODES: usize = 2_000;

/// Tope de archivos que se copian a un contenedor.
pub const MAX_RUN_FILES: usize = 5_000;
/// Tope de bytes, en total, que se copian a un contenedor.
pub const MAX_RUN_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone, Copy)]
struct RunLimits {
    files: usize,
    bytes: u64,
}

impl RunLimits {
    const DEFAULT: RunLimits = RunLimits {
        files: MAX_RUN_FILES,
        bytes: MAX_RUN_BYTES,
    };

    /// Pasarse es un error, no un recorte: el contenedor vería un ejercicio
    /// a medias.
    fn check(&self, files: usize, bytes: u64) -> Result<()> {
        // Las carpetas de dependencias y de compilación conocidas ya se
        // saltan (`is_heavy_dir`).
        const ADVICE: &str = "quita de la carpeta del ejercicio los archivos y carpetas que no \
                              hagan falta para ejecutarlo";
        if files > self.files {
            return Err(Error::InvalidInput(format!(
                "hay más de {} archivos para copiar al contenedor; {ADVICE}",
                self.files
            )));
        }
        if bytes > self.bytes {
            let limit = if self.bytes >= 1024 * 1024 {
                format!("{} MB", self.bytes / (1024 * 1024))
            } else {
                format!("{} bytes", self.bytes)
            };
            return Err(Error::InvalidInput(format!(
                "los archivos para copiar al contenedor pasan de {limit}; {ADVICE}"
            )));
        }
        Ok(())
    }

    fn check_all(&self, files: &FileMap) -> Result<()> {
        let bytes = files.values().map(|b| b.len() as u64).sum();
        self.check(files.len(), bytes)
    }
}

const MAX_COMPONENT_BYTES: usize = 255;
/// Nombre de los temporales de escritura: `.lal-<uuid>.tmp`.
const TEMP_PREFIX: &str = ".lal-";
const TEMP_SUFFIX: &str = ".tmp";
const SLUG_MAX_CHARS: usize = 60;
const SLUG_EMPTY: &str = "ejercicio";
const NO_SECTION_DIR: &str = "00-sin-seccion";
/// Archivo de la carpeta de trabajo con el enunciado.
pub(crate) const README: &str = "README.md";
const GIT_DIR: &str = ".git";

/// Nombres de archivo o carpeta que no se admiten en ningún nivel de la
/// carpeta del ejercicio (sin distinguir mayúsculas): las herramientas y
/// editores del equipo del usuario pueden ejecutar lo que contienen al abrir
/// la carpeta (p. ej. `core.fsmonitor` en un `.git/config`).
pub const TOOLING_NAMES: [&str; 6] = [
    ".git",
    ".envrc",
    ".husky",
    ".vscode",
    ".idea",
    ".devcontainer",
];

/// Carpetas de dependencias y de compilación, por nombre a cualquier
/// profundidad: no se copian a los contenedores (la imagen de entorno ya
/// tiene las dependencias), no se le pasan al tutor y el árbol las muestra
/// como un solo nodo sin abrir.
pub const HEAVY_DIR_NAMES: [&str; 13] = [
    "node_modules",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    ".gradle",
    "build",
    "dist",
    ".next",
    ".turbo",
    ".cache",
    ".pytest_cache",
    ".mypy_cache",
];
/// Como [`HEAVY_DIR_NAMES`], pero por ruta (tramos seguidos, a cualquier
/// profundidad).
pub const HEAVY_DIR_PATHS: [&str; 1] = ["vendor/bundle"];

/// Si la carpeta `rel` (relativa, con `/`) es de dependencias o de
/// compilación ([`HEAVY_DIR_NAMES`], [`HEAVY_DIR_PATHS`]).
pub fn is_heavy_dir(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    HEAVY_DIR_NAMES.contains(&name)
        || HEAVY_DIR_PATHS
            .iter()
            .any(|path| rel == *path || rel.ends_with(&format!("/{path}")))
}

/// La primera carpeta de la ruta de archivo `rel` que es pesada
/// ([`is_heavy_dir`]), si la hay.
pub fn heavy_dir_of(rel: &str) -> Option<&str> {
    rel.match_indices('/')
        .map(|(i, _)| &rel[..i])
        .find(|dir| is_heavy_dir(dir))
}

/// El primer componente de `rel` que es uno de [`TOOLING_NAMES`], sin
/// distinguir mayúsculas.
pub fn tooling_component(rel: &str) -> Option<&str> {
    rel.split('/').find(|part| {
        TOOLING_NAMES
            .iter()
            .any(|name| part.eq_ignore_ascii_case(name))
    })
}
/// Intentos de `-2`, `-3`… al buscar un nombre de carpeta libre.
const MAX_NAME_ATTEMPTS: u32 = 1_000;

// Estructura de la carpeta interna.
const STATEMENT_FILE: &str = "statement.md";
const STARTER_DIR: &str = "starter";
const TESTS_DIR: &str = "tests";
const SOLUTION_INTERNAL_DIR: &str = "solution";

/// Rechazo de una operación sobre la carpeta del ejercicio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsError {
    /// La ruta sale de la carpeta o pasa por un enlace simbólico.
    OutsideWorkspace,
    NotFound,
    AlreadyExists,
    NotAFile,
    /// Binario o no es UTF-8: no se puede editar como texto.
    Binary,
    TooLarge,
    InvalidPath,
    /// La ruta tiene un componente de [`TOOLING_NAMES`] (va el nombre).
    ToolingName(String),
    /// Fallo de E/S que no es ninguno de los anteriores (permisos, disco…).
    Io(String),
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Self::OutsideWorkspace => {
                "la ruta sale de la carpeta del ejercicio o pasa por un enlace simbólico"
            }
            Self::NotFound => "no existe ese archivo o carpeta",
            Self::AlreadyExists => "ya existe un archivo o carpeta con ese nombre",
            Self::NotAFile => "no es un archivo",
            Self::Binary => "el archivo no es de texto (binario o no UTF-8)",
            Self::TooLarge => "el archivo pasa de 1 MB",
            Self::InvalidPath => {
                "ruta no válida: relativa, separada por «/», sin «.», «..» ni partes vacías"
            }
            Self::ToolingName(name) => {
                return write!(
                    f,
                    "ruta no válida: «{name}» no se permite en la carpeta del ejercicio, porque \
                     las herramientas y editores del equipo pueden ejecutar lo que contenga"
                );
            }
            Self::Io(e) => return write!(f, "error de E/S: {e}"),
        };
        f.write_str(msg)
    }
}

impl std::error::Error for FsError {}

impl From<FsError> for Error {
    fn from(e: FsError) -> Self {
        match e {
            FsError::NotFound => Error::NotFound(e.to_string()),
            FsError::Io(msg) => Error::Io(msg),
            other => Error::InvalidInput(other.to_string()),
        }
    }
}

type FsResult<T> = std::result::Result<T, FsError>;

fn io_error(e: io::Error) -> FsError {
    match e.kind() {
        io::ErrorKind::NotFound => FsError::NotFound,
        io::ErrorKind::AlreadyExists => FsError::AlreadyExists,
        _ => FsError::Io(e.to_string()),
    }
}

/// Un [`FsError`] con la ruta que lo causó en el mensaje.
pub(crate) fn at_path(path: &str, e: FsError) -> Error {
    match Error::from(e) {
        Error::NotFound(msg) => Error::NotFound(format!("«{path}»: {msg}")),
        Error::Io(msg) => Error::Io(format!("«{path}»: {msg}")),
        Error::InvalidInput(msg) => Error::InvalidInput(format!("«{path}»: {msg}")),
        other => other,
    }
}

/// Un archivo de un ejercicio generado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSpec {
    pub path: String,
    pub content: String,
}

/// Un archivo que se copia a un contenedor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunFile {
    pub path: String,
    pub bytes: Vec<u8>,
}

/// Los archivos de "Comprobar": los del usuario con los tests ocultos
/// encima, y las rutas del usuario que un test ha tapado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckFiles {
    pub files: Vec<RunFile>,
    pub shadowed: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    File,
    Dir,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileNode {
    /// Relativa a la carpeta de trabajo, con `/`.
    pub path: String,
    pub kind: NodeKind,
    /// Solo de archivos normales; un enlace simbólico aparece como archivo
    /// sin tamaño.
    pub size: Option<u64>,
    /// Carpeta de dependencias o de compilación ([`is_heavy_dir`]): no se
    /// copia al contenedor y su contenido no se lista. Solo va en el JSON si
    /// es `true`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub skipped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub path: String,
    pub text: String,
    /// RFC 3339 UTC, con la precisión del sistema de archivos.
    pub modified_at: String,
}

// ------------------------------------------------------------------ nombres

/// Un nombre de carpeta a partir de un título: minúsculas ASCII, sin
/// acentos, guiones entre palabras, 60 caracteres como mucho.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for c in text.chars().flat_map(char::to_lowercase).map(fold_accent) {
        if !(c.is_ascii_lowercase() || c.is_ascii_digit()) {
            pending_dash = true;
            continue;
        }
        let dash = pending_dash && !out.is_empty();
        if out.len() + usize::from(dash) + 1 > SLUG_MAX_CHARS {
            break;
        }
        if dash {
            out.push('-');
        }
        out.push(c);
        pending_dash = false;
    }
    if out.is_empty() {
        SLUG_EMPTY.to_owned()
    } else {
        out
    }
}

fn fold_accent(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        other => other,
    }
}

/// `<root>/<plan>/<NN-sección>/<NN-ejercicio>`. Un título de sección vacío
/// es "sin sección": `00-sin-seccion`.
pub fn exercise_dir(
    root: &Path,
    plan: &str,
    section_position: u32,
    section_title: &str,
    exercise_position: u32,
    exercise_title: &str,
) -> PathBuf {
    let section = if section_title.trim().is_empty() {
        NO_SECTION_DIR.to_owned()
    } else {
        format!("{section_position:02}-{}", slug(section_title))
    };
    root.join(slug(plan))
        .join(section)
        .join(format!("{exercise_position:02}-{}", slug(exercise_title)))
}

/// Crea una carpeta nueva (y sus padres). Si ya existe, prueba `-2`, `-3`…:
/// nunca devuelve una carpeta que existiera. Devuelve la ruta canónica.
pub fn create_unique_dir(wanted: &Path) -> Result<PathBuf> {
    let invalid = || Error::InvalidInput(format!("carpeta no válida: {}", wanted.display()));
    let name = wanted
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or_else(invalid)?;
    let parent = wanted.parent().ok_or_else(invalid)?;
    fs::create_dir_all(parent)?;
    for n in 1..=MAX_NAME_ATTEMPTS {
        let candidate = if n == 1 {
            wanted.to_path_buf()
        } else {
            parent.join(format!("{name}-{n}"))
        };
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate.canonicalize()?),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::Io(format!(
        "no hay un nombre libre para {}",
        wanted.display()
    )))
}

// ----------------------------------------------------- rutas confinadas

/// Los componentes de una ruta relativa, si pasa el rechazo léxico.
fn parse(rel: &str) -> FsResult<Vec<&str>> {
    if rel.is_empty() || rel.starts_with('/') || rel.contains(['\\', '\0']) {
        return Err(FsError::InvalidPath);
    }
    let parts: Vec<&str> = rel.split('/').collect();
    for part in &parts {
        let mut components = Path::new(part).components();
        // Exactamente un componente normal igual al texto: descarta `.`,
        // `..`, vacíos y prefijos de unidad en Windows.
        let single_normal = matches!(components.next(), Some(Component::Normal(c)) if c == OsStr::new(part))
            && components.next().is_none();
        if !single_normal || part.len() > MAX_COMPONENT_BYTES {
            return Err(FsError::InvalidPath);
        }
    }
    Ok(parts)
}

/// Como [`parse`], para una ruta que se va a crear: tampoco admite
/// componentes de [`TOOLING_NAMES`].
fn parse_new(rel: &str) -> FsResult<Vec<&str>> {
    let parts = parse(rel)?;
    match tooling_component(rel) {
        Some(name) => Err(FsError::ToolingName(name.to_owned())),
        None => Ok(parts),
    }
}

/// Si el primer componente de una ruta es un nombre reservado de la app
/// (`_solucion`, `_copia-*`).
pub(crate) fn is_reserved_root(first_component: &str) -> bool {
    first_component == SOLUTION_DIR || first_component.starts_with(BACKUP_PREFIX)
}

/// Si `rel` pasa el rechazo léxico de rutas relativas (regla 1 de la
/// cabecera). Lo usa la validación de las especificaciones generadas.
pub(crate) fn is_valid_relative_path(rel: &str) -> bool {
    parse(rel).is_ok()
}

/// Comprueba un tramo intermedio que ya existe: una carpeta de verdad.
fn check_existing_dir(meta: &Metadata, on_file: FsError) -> FsResult<()> {
    if meta.is_symlink() {
        Err(FsError::OutsideWorkspace)
    } else if meta.is_dir() {
        Ok(())
    } else {
        Err(on_file)
    }
}

/// La metadata del último tramo, sin seguirlo; `None` si no existe.
fn leaf_meta(path: &Path) -> FsResult<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_error(e)),
    }
}

/// Una entrada que existe bajo `root`, sin atravesar enlaces. El último
/// tramo puede ser un enlace (se devuelve su propia metadata).
fn lookup_existing(root: &Path, parts: &[&str]) -> FsResult<(PathBuf, Metadata)> {
    let (last, dirs) = parts.split_last().ok_or(FsError::InvalidPath)?;
    let mut path = root.to_path_buf();
    for dir in dirs {
        path.push(dir);
        let meta = fs::symlink_metadata(&path).map_err(io_error)?;
        check_existing_dir(&meta, FsError::NotFound)?;
    }
    path.push(last);
    let meta = leaf_meta(&path)?.ok_or(FsError::NotFound)?;
    Ok((path, meta))
}

/// Crea, sin atravesar enlaces, las carpetas que faltan hasta el padre de
/// la ruta y devuelve la ruta completa (que puede existir o no).
fn ensure_parent(root: &Path, parts: &[&str]) -> FsResult<PathBuf> {
    let (last, dirs) = parts.split_last().ok_or(FsError::InvalidPath)?;
    let mut path = root.to_path_buf();
    for dir in dirs {
        path.push(dir);
        match leaf_meta(&path)? {
            Some(meta) => check_existing_dir(&meta, FsError::AlreadyExists)?,
            // `create_dir` no sigue un enlace que apareciera entretanto: falla.
            None => match fs::create_dir(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    let meta = fs::symlink_metadata(&path).map_err(io_error)?;
                    check_existing_dir(&meta, FsError::AlreadyExists)?;
                }
                Err(e) => return Err(io_error(e)),
            },
        }
    }
    path.push(last);
    Ok(path)
}

/// Escribe un archivo bajo `root`, creando las carpetas que falten. Nunca
/// escribe a través de un enlace; si el archivo existe, lo reemplaza entero
/// conservando sus permisos.
fn write_confined(root: &Path, parts: &[&str], bytes: &[u8]) -> FsResult<PathBuf> {
    let path = ensure_parent(root, parts)?;
    let permissions = match leaf_meta(&path)? {
        Some(meta) if meta.is_symlink() => return Err(FsError::OutsideWorkspace),
        Some(meta) if !meta.is_file() => return Err(FsError::NotAFile),
        Some(meta) => Some(meta.permissions()),
        None => None,
    };
    replace_file(&path, bytes, permissions).map_err(io_error)?;
    Ok(path)
}

/// Escribe en un temporal nuevo de la misma carpeta y lo renombra encima:
/// un corte a medias nunca deja el archivo a medio escribir, y `rename`
/// reemplaza la entrada sin seguirla.
fn replace_file(path: &Path, bytes: &[u8], permissions: Option<Permissions>) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("ruta sin carpeta"))?;
    let tmp = dir.join(format!(
        "{TEMP_PREFIX}{}{TEMP_SUFFIX}",
        Uuid::new_v4().simple()
    ));
    let result = (|| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        file.write_all(bytes)?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// El texto de un archivo editable: archivo normal (no enlace), de como
/// mucho [`MAX_EDIT_BYTES`], sin NUL al principio y UTF-8 válido (si no, al
/// guardarlo se estropearía).
fn read_text(path: &Path, meta: &Metadata) -> FsResult<String> {
    if meta.is_symlink() {
        return Err(FsError::OutsideWorkspace);
    }
    if !meta.is_file() {
        return Err(FsError::NotAFile);
    }
    if meta.len() > MAX_EDIT_BYTES as u64 {
        return Err(FsError::TooLarge);
    }
    let bytes = read_capped(path)
        .map_err(io_error)?
        .ok_or(FsError::TooLarge)?;
    if looks_binary(&bytes) {
        return Err(FsError::Binary);
    }
    String::from_utf8(bytes).map_err(|_| FsError::Binary)
}

/// Lee un archivo si no pasa de [`MAX_EDIT_BYTES`] (pudo crecer desde que se
/// miró su tamaño); `None` si pasa.
fn read_capped(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_EDIT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok((bytes.len() <= MAX_EDIT_BYTES).then_some(bytes))
}

fn modified_at(meta: &Metadata) -> String {
    meta.modified()
        .map(OffsetDateTime::from)
        .unwrap_or_else(|_| OffsetDateTime::now_utc())
        .format(&Rfc3339)
        .unwrap_or_default()
}

// ------------------------------------------------------------ recorridos

struct Child {
    name: String,
    file_type: FileType,
    path: PathBuf,
}

/// Las entradas de una carpeta con nombre UTF-8, carpetas primero y luego
/// por nombre. El tipo es el de la propia entrada: un enlace no es carpeta.
fn sorted_children(dir: &Path) -> io::Result<Vec<Child>> {
    let mut children = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        children.push(Child {
            name,
            file_type: entry.file_type()?,
            path: entry.path(),
        });
    }
    children
        .sort_by(|a, b| (!a.file_type.is_dir(), &a.name).cmp(&(!b.file_type.is_dir(), &b.name)));
    Ok(children)
}

/// Un temporal de [`replace_file`] que quedó por un corte a medias.
fn is_leftover_temp(child: &Child) -> bool {
    !child.file_type.is_dir()
        && child.name.starts_with(TEMP_PREFIX)
        && child.name.ends_with(TEMP_SUFFIX)
}

/// `_solucion/` o `_copia-*/`: carpetas que crea la app en la raíz.
fn is_app_dir(name: &OsStr, file_type: &FileType) -> bool {
    file_type.is_dir()
        && name
            .to_str()
            .is_some_and(|n| n == SOLUTION_DIR || n.starts_with(BACKUP_PREFIX))
}

/// El árbol a lo ancho: con el tope, entra antes lo menos profundo (que la
/// raíz no se pierda tras una carpeta con miles de archivos). Al final se
/// pone en orden de recorrido.
fn tree_nodes(root: &Path) -> io::Result<Vec<FileNode>> {
    let mut out = Vec::new();
    let mut pending = VecDeque::from([(root.to_path_buf(), String::new())]);
    'walk: while let Some((dir, rel)) = pending.pop_front() {
        // La raíz ilegible es un error; una subcarpeta ilegible se muestra vacía.
        let children = match sorted_children(&dir) {
            Ok(children) => children,
            Err(e) if rel.is_empty() => return Err(e),
            Err(_) => continue,
        };
        for child in children {
            if out.len() >= MAX_TREE_NODES {
                break 'walk;
            }
            if is_leftover_temp(&child) {
                continue;
            }
            let path = join(&rel, &child.name);
            if child.file_type.is_dir() {
                // Una carpeta pesada se muestra, pero no se abre.
                let skipped = is_heavy_dir(&path);
                if !skipped {
                    pending.push_back((child.path, path.clone()));
                }
                out.push(FileNode {
                    path,
                    kind: NodeKind::Dir,
                    size: None,
                    skipped,
                });
            } else {
                let size = if child.file_type.is_file() {
                    fs::symlink_metadata(&child.path).ok().map(|m| m.len())
                } else {
                    None
                };
                out.push(FileNode {
                    path,
                    kind: NodeKind::File,
                    size,
                    skipped: false,
                });
            }
        }
    }
    out.sort_by(|a, b| walk_key(a).cmp(&walk_key(b)));
    Ok(out)
}

/// El orden de `sorted_children` en cada tramo: carpetas antes, luego nombre.
fn walk_key(node: &FileNode) -> Vec<(bool, &str)> {
    let mut key: Vec<(bool, &str)> = node.path.split('/').map(|p| (false, p)).collect();
    if let (NodeKind::File, Some(last)) = (node.kind, key.last_mut()) {
        last.0 = true;
    }
    key
}

/// Archivos por ruta, en orden de ruta.
type FileMap = BTreeMap<String, Vec<u8>>;

/// Junta los archivos normales de un árbol (sin seguir enlaces, sin entrar
/// en `.git`, sin temporales ni archivos de más de [`MAX_EDIT_BYTES`]). Con
/// `workspace` (la carpeta del usuario), en la raíz se saltan `_solucion/` y
/// `_copia-*/`, y a cualquier profundidad las carpetas pesadas
/// ([`is_heavy_dir`]). Para en cuanto se pasa de los topes, sin leer el
/// resto.
struct Collector {
    workspace: bool,
    limits: RunLimits,
    out: FileMap,
    bytes: u64,
}

impl Collector {
    fn collect(&mut self, dir: &Path, rel: &str) -> Result<()> {
        let children = sorted_children(dir).map_err(|e| at_path(rel, io_error(e)))?;
        for child in children {
            if is_leftover_temp(&child) {
                continue;
            }
            let path = join(rel, &child.name);
            if child.file_type.is_dir() {
                let skipped = child.name == GIT_DIR
                    || (self.workspace
                        && ((rel.is_empty()
                            && is_app_dir(OsStr::new(&child.name), &child.file_type))
                            || is_heavy_dir(&path)));
                if !skipped {
                    self.collect(&child.path, &path)?;
                }
            } else if child.file_type.is_file() {
                let meta =
                    fs::symlink_metadata(&child.path).map_err(|e| at_path(&path, io_error(e)))?;
                if meta.len() > MAX_EDIT_BYTES as u64 {
                    continue;
                }
                if let Some(bytes) =
                    read_capped(&child.path).map_err(|e| at_path(&path, io_error(e)))?
                {
                    self.bytes += bytes.len() as u64;
                    self.out.insert(path, bytes);
                    self.limits.check(self.out.len(), self.bytes)?;
                }
            }
        }
        Ok(())
    }
}

fn files_under(dir: &Path, workspace: bool, limits: RunLimits) -> Result<FileMap> {
    let mut collector = Collector {
        workspace,
        limits,
        out: BTreeMap::new(),
        bytes: 0,
    };
    collector.collect(dir, "")?;
    Ok(collector.out)
}

/// Pone `top` encima de `base`: de `base` se quita toda ruta igual a una de
/// `top`, que quede debajo de una de `top` o que sea una carpeta de una de
/// `top`, para que ninguna ruta del resultado sea carpeta de otra. Devuelve
/// las rutas de `base` quitadas.
fn overlay(base: &mut FileMap, top: FileMap) -> BTreeSet<String> {
    let mut dropped = BTreeSet::new();
    for path in top.keys() {
        let prefix = format!("{path}/");
        let below: Vec<String> = base
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
            .map(|(k, _)| k.clone())
            .collect();
        let ancestors = path.match_indices('/').map(|(i, _)| &path[..i]);
        for gone in below
            .iter()
            .map(String::as_str)
            .chain(ancestors)
            .chain([path.as_str()])
        {
            if base.remove(gone).is_some() {
                dropped.insert(gone.to_owned());
            }
        }
    }
    base.extend(top);
    dropped
}

fn into_run_files(files: BTreeMap<String, Vec<u8>>) -> Vec<RunFile> {
    files
        .into_iter()
        .map(|(path, bytes)| RunFile { path, bytes })
        .collect()
}

/// Valida las rutas de una lista de archivos que van a la misma carpeta:
/// todas pasan el rechazo léxico, ninguna empieza por un nombre reservado de
/// la app (`_solucion`, `_copia-*`), ninguna tiene un componente de
/// [`TOOLING_NAMES`], no hay repetidas y ninguna es a la vez archivo y
/// carpeta de otra.
fn validate_layout<'a>(paths: impl Iterator<Item = &'a str>) -> Result<()> {
    let mut files = BTreeSet::new();
    let mut dirs = BTreeSet::new();
    for path in paths {
        let parts = parse_new(path).map_err(|e| at_path(path, e))?;
        if is_reserved_root(parts[0]) {
            return Err(at_path(path, FsError::InvalidPath));
        }
        for depth in 1..parts.len() {
            dirs.insert(parts[..depth].join("/"));
        }
        if !files.insert(path) {
            return Err(Error::InvalidInput(format!("«{path}» está repetido")));
        }
    }
    if let Some(clash) = files.iter().find(|f| dirs.contains(**f)) {
        return Err(Error::InvalidInput(format!(
            "«{clash}» es a la vez archivo y carpeta"
        )));
    }
    Ok(())
}

// ------------------------------------------------------- ExerciseFiles

/// La carpeta de trabajo de un ejercicio (la del usuario) y su carpeta
/// interna (enunciado, código de partida, tests ocultos y solución).
pub struct ExerciseFiles {
    workspace: PathBuf,
    internal: PathBuf,
    limits: RunLimits,
}

impl ExerciseFiles {
    /// Ambas carpetas deben existir. `workspace` debe ser una carpeta de
    /// verdad (no un enlace), y ninguna de las dos puede estar dentro de la
    /// otra.
    pub fn new(workspace: PathBuf, internal: PathBuf) -> Result<ExerciseFiles> {
        let not_a_dir =
            |p: &Path| Error::InvalidInput(format!("no es una carpeta: {}", p.display()));
        match fs::symlink_metadata(&workspace) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(not_a_dir(&workspace)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(Error::NotFound(format!(
                    "la carpeta del ejercicio no existe: {}",
                    workspace.display()
                )));
            }
            Err(e) => return Err(e.into()),
        }
        let workspace = workspace.canonicalize()?;
        let internal = internal.canonicalize()?;
        if !internal.is_dir() {
            return Err(not_a_dir(&internal));
        }
        if internal.starts_with(&workspace) || workspace.starts_with(&internal) {
            return Err(Error::InvalidInput(format!(
                "la carpeta interna ({}) y la del ejercicio ({}) no pueden estar una dentro de otra",
                internal.display(),
                workspace.display()
            )));
        }
        Ok(ExerciseFiles {
            workspace,
            internal,
            limits: RunLimits::DEFAULT,
        })
    }

    /// Los mismos archivos con otros topes para ejecutar (solo para tests).
    #[cfg(any(test, feature = "test-util"))]
    pub fn with_run_limits(&self, files: usize, bytes: u64) -> ExerciseFiles {
        ExerciseFiles {
            workspace: self.workspace.clone(),
            internal: self.internal.clone(),
            limits: RunLimits { files, bytes },
        }
    }

    /// Prepara una carpeta de trabajo recién creada y vacía: `README.md` con
    /// el enunciado (que manda sobre un `README.md` de partida) y los
    /// archivos de partida; en la interna, `statement.md`, `starter/`,
    /// `tests/` y `solution/`. Todas las rutas se validan antes de escribir
    /// nada, y una carpeta de trabajo con contenido se rechaza.
    pub fn init(
        &self,
        statement: &str,
        starter: &[FileSpec],
        tests: &[FileSpec],
        solution: &[FileSpec],
    ) -> Result<()> {
        validate_internal(starter, tests, solution)?;
        self.init_workspace(statement, starter)?;
        write_internal(&self.internal, statement, starter, tests, solution)
    }

    /// Solo la parte de la carpeta de trabajo de [`Self::init`]: `README.md`
    /// con el enunciado y los archivos de partida, en una carpeta vacía. Es
    /// el último paso de preparar un ejercicio cuya carpeta interna ya se
    /// escribió y verificó ([`StagedExercise`]).
    pub fn init_workspace(&self, statement: &str, starter: &[FileSpec]) -> Result<()> {
        let user_starter: Vec<&FileSpec> = starter.iter().filter(|f| f.path != README).collect();
        validate_layout(user_starter.iter().map(|f| f.path.as_str()).chain([README]))?;
        validate_layout(starter.iter().map(|f| f.path.as_str()))?;
        if fs::read_dir(&self.workspace)?.next().is_some() {
            return Err(Error::InvalidInput(format!(
                "la carpeta del ejercicio no está vacía: {}",
                self.workspace.display()
            )));
        }
        for file in user_starter {
            write_spec(&self.workspace, &file.path, file.content.as_bytes())?;
        }
        write_spec(&self.workspace, README, statement.as_bytes())
    }

    /// El árbol de la carpeta de trabajo, en orden de recorrido (carpetas
    /// antes que archivos en cada nivel, luego por nombre), sin entrar en
    /// enlaces, sin temporales de escritura y con como mucho
    /// [`MAX_TREE_NODES`] nodos.
    pub fn tree(&self) -> Result<Vec<FileNode>> {
        Ok(tree_nodes(&self.workspace)?)
    }

    pub fn read(&self, rel: &str) -> FsResult<FileContent> {
        let parts = parse(rel)?;
        let (path, meta) = lookup_existing(&self.workspace, &parts)?;
        let text = read_text(&path, &meta)?;
        Ok(FileContent {
            path: rel.to_owned(),
            text,
            modified_at: modified_at(&meta),
        })
    }

    /// Guarda un archivo (nuevo o existente), creando las carpetas que
    /// falten.
    pub fn write(&self, rel: &str, text: &str) -> FsResult<FileContent> {
        let parts = parse_new(rel)?;
        if text.len() > MAX_EDIT_BYTES {
            return Err(FsError::TooLarge);
        }
        let path = write_confined(&self.workspace, &parts, text.as_bytes())?;
        let meta = fs::symlink_metadata(&path).map_err(io_error)?;
        Ok(FileContent {
            path: rel.to_owned(),
            text: text.to_owned(),
            modified_at: modified_at(&meta),
        })
    }

    pub fn create_dir(&self, rel: &str) -> FsResult<()> {
        let parts = parse_new(rel)?;
        let path = ensure_parent(&self.workspace, &parts)?;
        fs::create_dir(&path).map_err(io_error)
    }

    /// Mueve un archivo o carpeta. El destino no debe existir; si sus
    /// carpetas faltan, se crean.
    pub fn rename(&self, from: &str, to: &str) -> FsResult<()> {
        let from_parts = parse(from)?;
        let to_parts = parse_new(to)?;
        if to_parts.len() > from_parts.len() && to_parts.starts_with(&from_parts) {
            return Err(FsError::InvalidPath);
        }
        let (from_path, _) = lookup_existing(&self.workspace, &from_parts)?;
        let to_path = ensure_parent(&self.workspace, &to_parts)?;
        if leaf_meta(&to_path)?.is_some() {
            return Err(FsError::AlreadyExists);
        }
        // Riesgo residual: `rename` pisaría un destino creado justo ahora.
        fs::rename(&from_path, &to_path).map_err(io_error)
    }

    /// Borra un archivo o una carpeta entera. Un enlace se borra como
    /// enlace; su destino no se toca.
    pub fn delete(&self, rel: &str) -> FsResult<()> {
        let parts = parse(rel)?;
        let (path, meta) = lookup_existing(&self.workspace, &parts)?;
        if meta.is_dir() {
            // `remove_dir_all` no sigue los enlaces de dentro.
            fs::remove_dir_all(&path).map_err(io_error)
        } else {
            fs::remove_file(&path).map_err(io_error)
        }
    }

    /// Los archivos de una carpeta interna (`starter`, `tests`, `solution`).
    fn internal_files(&self, dir: &str) -> Result<FileMap> {
        files_under(&self.internal.join(dir), false, self.limits)
    }

    /// Las rutas del código de partida (de la copia interna), para dar
    /// prioridad a esos archivos en el contexto del tutor.
    pub fn starter_paths(&self) -> Result<BTreeSet<String>> {
        Ok(self.internal_files(STARTER_DIR)?.into_keys().collect())
    }

    /// Los archivos de la carpeta de trabajo que van a un contenedor, por
    /// ruta. Pasar de [`MAX_RUN_FILES`] o [`MAX_RUN_BYTES`] es un error.
    pub fn run_files(&self) -> Result<Vec<RunFile>> {
        Ok(into_run_files(files_under(
            &self.workspace,
            true,
            self.limits,
        )?))
    }

    /// Los archivos de la solución de referencia, por ruta. Solo para la
    /// revisión: las pistas no la usan. Sin carpeta de solución, ninguno.
    pub fn solution_files(&self) -> Result<Vec<RunFile>> {
        if !self.internal.join(SOLUTION_INTERNAL_DIR).is_dir() {
            return Ok(Vec::new());
        }
        Ok(into_run_files(self.internal_files(SOLUTION_INTERNAL_DIR)?))
    }

    /// [`Self::run_files`] con los tests ocultos encima. Mandan los tests:
    /// se quita toda ruta del usuario que coincida con un test, quede debajo
    /// de uno o sea una carpeta de uno, y esas rutas van en `shadowed` (en
    /// disco no se toca nada).
    pub fn check_files(&self) -> Result<CheckFiles> {
        let mut files = files_under(&self.workspace, true, self.limits)?;
        let shadowed = overlay(&mut files, self.internal_files(TESTS_DIR)?);
        self.limits.check_all(&files)?;
        Ok(CheckFiles {
            files: into_run_files(files),
            shadowed: shadowed.into_iter().collect(),
        })
    }

    /// Los archivos para verificar el ejercicio generado: el código de
    /// partida, la solución encima si `with_solution`, y los tests encima de
    /// todo (con la misma regla de choques que [`Self::check_files`]).
    pub fn verify_files(&self, with_solution: bool) -> Result<Vec<RunFile>> {
        verify_snapshot(&self.internal, self.limits, with_solution)
    }

    /// "Restablecer archivos": mueve todo lo de la carpeta de trabajo salvo
    /// `_solucion/` y las copias anteriores a una copia nueva
    /// `_copia-AAAAMMDD-HHMMSS/` (UTC) y vuelve a poner el código de partida y el
    /// `README.md`. Devuelve el nombre de la copia. Si algo falla después de
    /// mover, el trabajo del usuario sigue entero en la copia.
    pub fn reset(&self) -> Result<String> {
        // Lo que se restaura se lee antes de mover nada: si falta, la
        // carpeta de trabajo no se toca.
        let statement = fs::read(self.internal.join(STATEMENT_FILE))?;
        let starter = self.internal_files(STARTER_DIR)?;
        validate_layout(starter.keys().map(String::as_str))?;

        let backup_name = self.create_backup_dir()?;
        let backup = self.workspace.join(&backup_name);
        let mut to_move = Vec::new();
        for entry in fs::read_dir(&self.workspace)? {
            let entry = entry?;
            let name = entry.file_name();
            if !is_app_dir(&name, &entry.file_type()?) {
                to_move.push(name);
            }
        }
        for name in to_move {
            // Mismo sistema de archivos: se mueve, no se copia. Un enlace se
            // mueve como enlace. Si uno falla, se para antes de restaurar
            // nada: lo movido está en la copia y lo demás, en su sitio.
            fs::rename(self.workspace.join(&name), backup.join(&name))?;
        }

        for (path, bytes) in &starter {
            write_spec(&self.workspace, path, bytes)?;
        }
        write_spec(&self.workspace, README, &statement)?;
        Ok(backup_name)
    }

    /// Vuelve a poner el código de partida y el `README.md` en una carpeta
    /// de trabajo vacía (la recreada cuando el usuario la movió o la
    /// borró): no hay nada que copiar antes. Con contenido es un error.
    pub fn restore_into_empty(&self) -> Result<()> {
        let statement = fs::read(self.internal.join(STATEMENT_FILE))?;
        let starter = self.internal_files(STARTER_DIR)?;
        validate_layout(starter.keys().map(String::as_str))?;
        if fs::read_dir(&self.workspace)?.next().is_some() {
            return Err(Error::InvalidInput(format!(
                "la carpeta del ejercicio no está vacía: {}",
                self.workspace.display()
            )));
        }
        for (path, bytes) in &starter {
            write_spec(&self.workspace, path, bytes)?;
        }
        write_spec(&self.workspace, README, &statement)
    }

    /// Crea `_copia-<fecha y hora UTC>` (o `-2`, `-3`… si ya existe) y
    /// devuelve su nombre. Es UTC a propósito: `time` no da la hora local en
    /// un proceso con varios hilos, como la app.
    fn create_backup_dir(&self) -> Result<String> {
        let now = OffsetDateTime::now_utc();
        let base = format!(
            "{BACKUP_PREFIX}{:04}{:02}{:02}-{:02}{:02}{:02}",
            now.year(),
            u8::from(now.month()),
            now.day(),
            now.hour(),
            now.minute(),
            now.second()
        );
        for n in 1..=MAX_NAME_ATTEMPTS {
            let name = if n == 1 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            match fs::create_dir(self.workspace.join(&name)) {
                Ok(()) => return Ok(name),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(Error::Io(format!("no hay un nombre libre para {base}")))
    }

    /// "Ver solución": copia la solución a `_solucion/`, reemplazando la de
    /// una vez anterior. No toca nada más; si `_solucion` existe y no es una
    /// carpeta (un archivo o un enlace del usuario), se rechaza.
    pub fn reveal_solution(&self) -> Result<()> {
        let files = self.internal_files(SOLUTION_INTERNAL_DIR)?;
        validate_layout(files.keys().map(String::as_str))?;
        let target = self.workspace.join(SOLUTION_DIR);
        match leaf_meta(&target).map_err(|e| at_path(SOLUTION_DIR, e))? {
            Some(meta) if meta.is_dir() => fs::remove_dir_all(&target)?,
            Some(_) => return Err(at_path(SOLUTION_DIR, FsError::AlreadyExists)),
            None => {}
        }
        fs::create_dir(&target)?;
        for (path, bytes) in &files {
            write_spec(&target, path, bytes)?;
        }
        Ok(())
    }

    /// Borra la carpeta interna; la de trabajo no se toca.
    pub fn remove_internal(&self) -> Result<()> {
        match fs::remove_dir_all(&self.internal) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

// ------------------------------------------------------ StagedExercise

/// La carpeta interna de un ejercicio que aún no tiene carpeta de trabajo:
/// al prepararlo se escribe y se verifica aquí, y la carpeta del usuario
/// solo se crea cuando la verificación pasa.
#[derive(Debug)]
pub struct StagedExercise {
    internal: PathBuf,
    limits: RunLimits,
}

impl StagedExercise {
    /// Escribe en `internal` (que se crea si falta y debe estar vacía)
    /// `statement.md`, `starter/`, `tests/` y `solution/`, con las mismas
    /// reglas que [`ExerciseFiles::init`]: todas las rutas se validan antes
    /// de crear o escribir nada.
    pub fn write(
        internal: PathBuf,
        statement: &str,
        starter: &[FileSpec],
        tests: &[FileSpec],
        solution: &[FileSpec],
    ) -> Result<StagedExercise> {
        validate_internal(starter, tests, solution)?;
        fs::create_dir_all(&internal)?;
        if fs::read_dir(&internal)?.next().is_some() {
            return Err(Error::InvalidInput(format!(
                "la carpeta interna del ejercicio no está vacía: {}",
                internal.display()
            )));
        }
        write_internal(&internal, statement, starter, tests, solution)?;
        Ok(StagedExercise {
            internal,
            limits: RunLimits::DEFAULT,
        })
    }

    /// Como [`ExerciseFiles::verify_files`].
    pub fn verify_files(&self, with_solution: bool) -> Result<Vec<RunFile>> {
        verify_snapshot(&self.internal, self.limits, with_solution)
    }
}

/// Valida las tres listas de la carpeta interna.
fn validate_internal(
    starter: &[FileSpec],
    tests: &[FileSpec],
    solution: &[FileSpec],
) -> Result<()> {
    for list in [starter, tests, solution] {
        validate_layout(list.iter().map(|f| f.path.as_str()))?;
    }
    Ok(())
}

/// Escribe `statement.md`, `starter/`, `tests/` y `solution/` bajo
/// `internal`. Las rutas ya se validaron.
fn write_internal(
    internal: &Path,
    statement: &str,
    starter: &[FileSpec],
    tests: &[FileSpec],
    solution: &[FileSpec],
) -> Result<()> {
    write_spec(internal, STATEMENT_FILE, statement.as_bytes())?;
    for (dir, list) in [
        (STARTER_DIR, starter),
        (TESTS_DIR, tests),
        (SOLUTION_INTERNAL_DIR, solution),
    ] {
        let root = internal.join(dir);
        fs::create_dir_all(&root)?;
        for file in list {
            write_spec(&root, &file.path, file.content.as_bytes())?;
        }
    }
    Ok(())
}

/// Los archivos para verificar un ejercicio desde su carpeta interna: el
/// código de partida, la solución encima si `with_solution`, y los tests
/// encima de todo.
fn verify_snapshot(
    internal: &Path,
    limits: RunLimits,
    with_solution: bool,
) -> Result<Vec<RunFile>> {
    let files_of = |dir: &str| files_under(&internal.join(dir), false, limits);
    let mut files = files_of(STARTER_DIR)?;
    if with_solution {
        overlay(&mut files, files_of(SOLUTION_INTERNAL_DIR)?);
    }
    overlay(&mut files, files_of(TESTS_DIR)?);
    limits.check_all(&files)?;
    Ok(into_run_files(files))
}

/// Escribe un archivo confinado bajo `root`, con la ruta en el error.
fn write_spec(root: &Path, path: &str, bytes: &[u8]) -> Result<()> {
    parse(path)
        .and_then(|parts| write_confined(root, &parts, bytes))
        .map(|_| ())
        .map_err(|e| at_path(path, e))
}
