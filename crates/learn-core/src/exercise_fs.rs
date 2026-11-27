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

use std::collections::{BTreeMap, BTreeSet};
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

const MAX_COMPONENT_BYTES: usize = 255;
const SLUG_MAX_CHARS: usize = 60;
const SLUG_EMPTY: &str = "ejercicio";
const NO_SECTION_DIR: &str = "00-sin-seccion";
const README: &str = "README.md";
const GIT_DIR: &str = ".git";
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
fn at_path(path: &str, e: FsError) -> Error {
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
    let tmp = dir.join(format!(".lal-{}.tmp", Uuid::new_v4().simple()));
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

/// `_solucion/` o `_copia-*/`: carpetas que crea la app en la raíz.
fn is_app_dir(name: &OsStr, file_type: &FileType) -> bool {
    file_type.is_dir()
        && name
            .to_str()
            .is_some_and(|n| n == SOLUTION_DIR || n.starts_with(BACKUP_PREFIX))
}

fn tree_level(dir: &Path, rel: &str, out: &mut Vec<FileNode>) -> io::Result<()> {
    for child in sorted_children(dir)? {
        if out.len() >= MAX_TREE_NODES {
            break;
        }
        let path = join(rel, &child.name);
        if child.file_type.is_dir() {
            out.push(FileNode {
                path: path.clone(),
                kind: NodeKind::Dir,
                size: None,
            });
            // Una subcarpeta ilegible se muestra vacía.
            let _ = tree_level(&child.path, &path, out);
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
            });
        }
    }
    Ok(())
}

/// Los archivos normales bajo `dir` (sin seguir enlaces, sin entrar en
/// `.git`, sin los de más de [`MAX_EDIT_BYTES`]). Con `skip_app_dirs`, en la
/// raíz se saltan `_solucion/` y `_copia-*/`.
fn collect_files(
    dir: &Path,
    rel: &str,
    skip_app_dirs: bool,
    out: &mut BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    let children = sorted_children(dir).map_err(|e| at_path(rel, io_error(e)))?;
    for child in children {
        let path = join(rel, &child.name);
        if child.file_type.is_dir() {
            let skipped = child.name == GIT_DIR
                || (skip_app_dirs
                    && rel.is_empty()
                    && is_app_dir(OsStr::new(&child.name), &child.file_type));
            if !skipped {
                collect_files(&child.path, &path, skip_app_dirs, out)?;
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
                out.insert(path, bytes);
            }
        }
    }
    Ok(())
}

fn files_under(dir: &Path, skip_app_dirs: bool) -> Result<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    collect_files(dir, "", skip_app_dirs, &mut out)?;
    Ok(out)
}

fn into_run_files(files: BTreeMap<String, Vec<u8>>) -> Vec<RunFile> {
    files
        .into_iter()
        .map(|(path, bytes)| RunFile { path, bytes })
        .collect()
}

/// Valida las rutas de una lista de archivos que van a la misma carpeta:
/// todas pasan el rechazo léxico y ninguna es a la vez archivo y carpeta
/// de otra.
fn validate_layout<'a>(paths: impl Iterator<Item = &'a str>) -> Result<()> {
    let mut files = BTreeSet::new();
    let mut dirs = BTreeSet::new();
    for path in paths {
        let parts = parse(path).map_err(|e| at_path(path, e))?;
        for depth in 1..parts.len() {
            dirs.insert(parts[..depth].join("/"));
        }
        files.insert(path);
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
}

impl ExerciseFiles {
    /// Ambas carpetas deben existir; `workspace` se canonicaliza si se puede.
    pub fn new(workspace: PathBuf, internal: PathBuf) -> ExerciseFiles {
        let workspace = workspace.canonicalize().unwrap_or(workspace);
        ExerciseFiles {
            workspace,
            internal,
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
        let user_starter: Vec<&FileSpec> = starter.iter().filter(|f| f.path != README).collect();
        validate_layout(user_starter.iter().map(|f| f.path.as_str()).chain([README]))?;
        for list in [starter, tests, solution] {
            validate_layout(list.iter().map(|f| f.path.as_str()))?;
        }
        if fs::read_dir(&self.workspace)?.next().is_some() {
            return Err(Error::InvalidInput(format!(
                "la carpeta del ejercicio no está vacía: {}",
                self.workspace.display()
            )));
        }

        for file in user_starter {
            write_spec(&self.workspace, &file.path, file.content.as_bytes())?;
        }
        write_spec(&self.workspace, README, statement.as_bytes())?;

        write_spec(&self.internal, STATEMENT_FILE, statement.as_bytes())?;
        for (dir, list) in [
            (STARTER_DIR, starter),
            (TESTS_DIR, tests),
            (SOLUTION_INTERNAL_DIR, solution),
        ] {
            let root = self.internal.join(dir);
            fs::create_dir_all(&root)?;
            for file in list {
                write_spec(&root, &file.path, file.content.as_bytes())?;
            }
        }
        Ok(())
    }

    /// El árbol de la carpeta de trabajo, en orden de recorrido (carpetas
    /// antes que archivos en cada nivel, luego por nombre), sin entrar en
    /// enlaces y con como mucho [`MAX_TREE_NODES`] nodos.
    pub fn tree(&self) -> Result<Vec<FileNode>> {
        let mut out = Vec::new();
        tree_level(&self.workspace, "", &mut out)?;
        Ok(out)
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
        let parts = parse(rel)?;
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
        let parts = parse(rel)?;
        let path = ensure_parent(&self.workspace, &parts)?;
        fs::create_dir(&path).map_err(io_error)
    }

    /// Mueve un archivo o carpeta. El destino no debe existir; si sus
    /// carpetas faltan, se crean.
    pub fn rename(&self, from: &str, to: &str) -> FsResult<()> {
        let from_parts = parse(from)?;
        let to_parts = parse(to)?;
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

    /// Los archivos de la carpeta de trabajo que van a un contenedor, por
    /// ruta.
    pub fn run_files(&self) -> Result<Vec<RunFile>> {
        Ok(into_run_files(files_under(&self.workspace, true)?))
    }

    /// [`Self::run_files`] con los tests ocultos encima: si el usuario tiene
    /// un archivo en la ruta de un test, manda el test (en disco no se toca).
    pub fn check_files(&self) -> Result<CheckFiles> {
        let mut files = files_under(&self.workspace, true)?;
        let tests = files_under(&self.internal.join(TESTS_DIR), false)?;
        let shadowed = tests
            .keys()
            .filter(|path| files.contains_key(*path))
            .cloned()
            .collect();
        files.extend(tests);
        Ok(CheckFiles {
            files: into_run_files(files),
            shadowed,
        })
    }

    /// Los archivos para verificar el ejercicio generado: el código de
    /// partida, la solución encima si `with_solution`, y los tests.
    pub fn verify_files(&self, with_solution: bool) -> Result<Vec<RunFile>> {
        let mut files = files_under(&self.internal.join(STARTER_DIR), false)?;
        if with_solution {
            files.extend(files_under(
                &self.internal.join(SOLUTION_INTERNAL_DIR),
                false,
            )?);
        }
        files.extend(files_under(&self.internal.join(TESTS_DIR), false)?);
        Ok(into_run_files(files))
    }

    /// "Restablecer archivos": mueve todo lo de la carpeta de trabajo salvo
    /// `_solucion/` y las copias anteriores a una copia nueva
    /// `_copia-AAAAMMDD-HHMMSS/` y vuelve a poner el código de partida y el
    /// `README.md`. Devuelve el nombre de la copia. Si algo falla después de
    /// mover, el trabajo del usuario sigue entero en la copia.
    pub fn reset(&self) -> Result<String> {
        // Lo que se restaura se lee antes de mover nada: si falta, la
        // carpeta de trabajo no se toca.
        let statement = fs::read(self.internal.join(STATEMENT_FILE))?;
        let starter = files_under(&self.internal.join(STARTER_DIR), false)?;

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

    /// Crea `_copia-<fecha local>` (o `-2`, `-3`… si ya existe) y devuelve
    /// su nombre. Sin zona horaria local conocida, la fecha es UTC.
    fn create_backup_dir(&self) -> Result<String> {
        let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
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
        let files = files_under(&self.internal.join(SOLUTION_INTERNAL_DIR), false)?;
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

/// Escribe un archivo confinado bajo `root`, con la ruta en el error.
fn write_spec(root: &Path, path: &str, bytes: &[u8]) -> Result<()> {
    parse(path)
        .and_then(|parts| write_confined(root, &parts, bytes))
        .map(|_| ())
        .map_err(|e| at_path(path, e))
}
