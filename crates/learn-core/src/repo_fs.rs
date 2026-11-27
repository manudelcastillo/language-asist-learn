//! Acceso de solo lectura a un repositorio local, confinado a su raíz y con
//! las exclusiones aplicadas. Es la frontera de seguridad de la exploración:
//! la IA solo ve lo que estas funciones devuelven, así que toda ruta y todo
//! patrón que llegan aquí se tratan como hostiles. Nada de este módulo
//! escribe en disco ni lanza procesos.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use globset::{GlobBuilder, GlobMatcher, GlobSet, GlobSetBuilder};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use regex::Regex;
use serde::Serialize;

use crate::repos::DEFAULT_EXCLUSIONS;
use crate::{Error, Result};

/// Un archivo de más de este tamaño no se lee ni se busca.
pub const MAX_FILE_BYTES: u64 = 256 * 1024;
/// Tope de líneas de una llamada a `read_file`.
pub const READ_MAX_LINES: usize = 400;
/// Tope de bytes de una llamada a `read_file`.
pub const READ_MAX_BYTES: usize = 32 * 1024;
/// Tope de coincidencias de una llamada a `search`.
pub const SEARCH_MAX_HITS: usize = 50;
/// Las líneas de una coincidencia se cortan a este número de caracteres.
pub const SEARCH_LINE_MAX_CHARS: usize = 200;
/// Tope de entradas de una llamada a `list_dir`.
pub const LIST_MAX_ENTRIES: usize = 500;

/// Un archivo es binario si tiene un byte NUL en estos primeros bytes.
const BINARY_SNIFF_BYTES: usize = 8 * 1024;
const GIT_DIR: &str = ".git";

/// Rechazo de una operación. El texto es para el modelo, en inglés.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsToolError {
    OutsideRoot,
    Excluded,
    NotFound,
    NotAFile,
    NotADirectory,
    Binary,
    TooLarge,
    InvalidRange,
}

impl fmt::Display for FsToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Self::OutsideRoot => {
                "path is outside the repository (use a relative path without '..')"
            }
            Self::Excluded => "path is excluded from exploration",
            Self::NotFound => "path not found",
            Self::NotAFile => "path is not a file",
            Self::NotADirectory => "path is not a directory",
            Self::Binary => "file is binary",
            Self::TooLarge => "file is too large to read (over 256 KB)",
            Self::InvalidRange => "invalid line range",
        };
        f.write_str(msg)
    }
}

impl std::error::Error for FsToolError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    File,
    Dir,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirEntry {
    pub name: String,
    pub kind: EntryKind,
    /// Solo para archivos no excluidos.
    pub size: Option<u64>,
    pub excluded: bool,
}

/// El contenido de una carpeta: las primeras [`LIST_MAX_ENTRIES`] entradas
/// por nombre y si se ha dejado alguna fuera.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirListing {
    pub entries: Vec<DirEntry>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSlice {
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub total_lines: u32,
    pub text: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub path: String,
    pub line: u32,
    pub text: String,
}

/// Las reglas de git de una carpeta.
enum GitRules {
    /// No tiene reglas propias.
    None,
    Rules(Gitignore),
    /// Tiene reglas que no se pueden leer o entender: ante la duda, todo lo
    /// que hay debajo se excluye.
    ExcludeAll,
}

/// Una ruta pedida que ha pasado el confinamiento.
struct Resolved {
    /// La ruta pedida, normalizada y relativa a la raíz (`""` es la raíz).
    rel: String,
    /// La ruta real, canónica y dentro de la raíz.
    real: PathBuf,
}

/// Patrones de exclusión: los que no llevan `/` se comparan con el nombre de
/// cada componente; los que sí, con la ruta relativa a la raíz.
struct Patterns {
    names: GlobSet,
    paths: GlobSet,
}

impl Patterns {
    fn new<'a>(patterns: impl Iterator<Item = &'a str>) -> Result<Patterns> {
        let mut names = GlobSetBuilder::new();
        let mut paths = GlobSetBuilder::new();
        for raw in patterns {
            let mut pattern = raw.trim().trim_end_matches('/');
            // `/x` y `./x` son `x` desde la raíz; con el `./` no casaría nunca.
            let mut anchored = false;
            loop {
                if let Some(rest) = pattern.strip_prefix("./") {
                    pattern = rest;
                } else if let Some(rest) = pattern.strip_prefix('/') {
                    pattern = rest;
                } else {
                    break;
                }
                anchored = true;
            }
            if pattern.is_empty() {
                continue;
            }
            // Sin distinguir mayúsculas: ante la duda, se excluye de más.
            let glob = GlobBuilder::new(pattern)
                .literal_separator(true)
                .case_insensitive(true)
                .build()
                .map_err(|e| Error::InvalidInput(format!("exclusión no válida «{raw}»: {e}")))?;
            if anchored || pattern.contains('/') {
                paths.add(glob);
            } else {
                names.add(glob);
            }
        }
        let build = |b: GlobSetBuilder| {
            b.build()
                .map_err(|e| Error::InvalidInput(format!("exclusiones no válidas: {e}")))
        };
        Ok(Patterns {
            names: build(names)?,
            paths: build(paths)?,
        })
    }
}

/// Comprueba que las exclusiones del usuario se pueden usar, compilándolas
/// igual que [`RepoFs::new`]. Un patrón no válido es `InvalidInput` con el
/// patrón en el mensaje.
pub(crate) fn check_exclusions(user_exclusions: &[String]) -> Result<()> {
    Patterns::new(user_exclusions.iter().map(String::as_str)).map(|_| ())
}

pub struct RepoFs {
    root: PathBuf,
    patterns: Patterns,
    /// Reglas de git de cada carpeta (por ruta relativa), cargadas al usarlas.
    gitignores: Mutex<HashMap<String, Arc<GitRules>>>,
}

impl RepoFs {
    pub fn new(root: &Path, user_exclusions: &[String]) -> Result<RepoFs> {
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(Error::InvalidInput(format!(
                "no es una carpeta: {}",
                root.display()
            )));
        }
        let patterns = Patterns::new(
            DEFAULT_EXCLUSIONS
                .iter()
                .copied()
                .chain(user_exclusions.iter().map(String::as_str)),
        )?;
        Ok(RepoFs {
            root,
            patterns,
            gitignores: Mutex::new(HashMap::new()),
        })
    }

    pub fn list_dir(&self, rel: &str) -> std::result::Result<DirListing, FsToolError> {
        let dir = self.resolve(rel)?;
        if !dir.real.is_dir() {
            return Err(FsToolError::NotADirectory);
        }
        let read = fs::read_dir(&dir.real).map_err(|_| FsToolError::NotFound)?;
        let mut entries = Vec::new();
        for entry in read.flatten() {
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if name == GIT_DIR {
                continue;
            }
            entries.push(self.describe(&join(&dir.rel, &name), name));
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let truncated = entries.len() > LIST_MAX_ENTRIES;
        entries.truncate(LIST_MAX_ENTRIES);
        Ok(DirListing { entries, truncated })
    }

    pub fn read_file(
        &self,
        rel: &str,
        start_line: Option<u32>,
        end_line: Option<u32>,
    ) -> std::result::Result<FileSlice, FsToolError> {
        let file = self.resolve(rel)?;
        let text = read_text(&file.real)?;
        let mut slice = slice_lines(&text, start_line, end_line)?;
        slice.path = file.rel;
        Ok(slice)
    }

    pub fn search(
        &self,
        pattern: &str,
        path_glob: Option<&str>,
    ) -> std::result::Result<Vec<SearchHit>, FsToolError> {
        // Un patrón que ni como texto literal compila (demasiado grande) no
        // casa con nada.
        let Ok(regex) = Regex::new(pattern).or_else(|_| Regex::new(&regex::escape(pattern))) else {
            return Ok(Vec::new());
        };
        let glob = match path_glob {
            Some(pattern) => match path_matcher(pattern) {
                Some(glob) => Some(glob),
                None => return Ok(Vec::new()),
            },
            None => None,
        };

        let mut files = Vec::new();
        self.collect_files(&self.root, "", &mut files);
        files.sort();

        let mut hits = Vec::new();
        for rel in files {
            if glob.as_ref().is_some_and(|g| !g.is_match(&rel)) {
                continue;
            }
            let Ok(text) = read_text(&self.root.join(&rel)) else {
                continue;
            };
            for (i, line) in text.lines().enumerate() {
                if let Some(found) = regex.find(line) {
                    hits.push(SearchHit {
                        path: rel.clone(),
                        line: line_number(i + 1),
                        text: window_around(line, found.start(), found.end()),
                    });
                    if hits.len() == SEARCH_MAX_HITS {
                        return Ok(hits);
                    }
                }
            }
        }
        Ok(hits)
    }

    /// Si `read_file` podría leer la ruta entera.
    pub fn is_readable(&self, rel: &str) -> bool {
        self.resolve(rel)
            .and_then(|file| read_text(&file.real))
            .is_ok()
    }

    /// Confina una ruta pedida: primero por su forma, luego por dónde lleva
    /// de verdad (resolviendo enlaces), y aplica las exclusiones a ambas.
    fn resolve(&self, rel: &str) -> std::result::Result<Resolved, FsToolError> {
        let mut parts = Vec::new();
        for component in Path::new(rel).components() {
            match component {
                Component::Normal(part) => {
                    parts.push(part.to_str().ok_or(FsToolError::NotFound)?);
                }
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(FsToolError::OutsideRoot);
                }
            }
        }
        let rel = parts.join("/");
        let lexical = self.root.join(&rel);

        // Antes de mirar si existe: un excluido inexistente no se distingue
        // de uno que existe. Solo se mira si es carpeta cuando la carpeta que
        // la contiene está de verdad dentro, para no consultar nada de fuera.
        let parent_inside = lexical
            .parent()
            .and_then(|p| p.canonicalize().ok())
            .is_some_and(|p| self.relative(&p).is_some());
        let is_dir = parent_inside && fs::symlink_metadata(&lexical).is_ok_and(|m| m.is_dir());
        if self.is_excluded(&rel, is_dir) {
            return Err(FsToolError::Excluded);
        }

        let real = match lexical.canonicalize() {
            Ok(real) => real,
            Err(_) => return Err(self.why_unresolvable(&parts)),
        };
        let real_rel = self.relative(&real).ok_or(FsToolError::OutsideRoot)?;
        if self.is_excluded(&real_rel, real.is_dir()) {
            return Err(FsToolError::Excluded);
        }
        Ok(Resolved { rel, real })
    }

    /// Por qué no se puede resolver una ruta, sin revelar nada de fuera de la
    /// raíz: si un tramo lleva fuera, o pasa por un enlace roto (que podría
    /// apuntar fuera), es `OutsideRoot`; si no, `NotFound`.
    fn why_unresolvable(&self, parts: &[&str]) -> FsToolError {
        let mut current = self.root.clone();
        for part in parts {
            let next = current.join(part);
            match next.canonicalize() {
                Ok(real) => {
                    if self.relative(&real).is_none() {
                        return FsToolError::OutsideRoot;
                    }
                    current = real;
                }
                Err(_) => {
                    let is_link = fs::symlink_metadata(&next).is_ok_and(|m| m.is_symlink());
                    return if is_link {
                        FsToolError::OutsideRoot
                    } else {
                        FsToolError::NotFound
                    };
                }
            }
        }
        FsToolError::NotFound
    }

    /// La ruta relativa (con `/`) de una ruta canónica, si está en la raíz.
    fn relative(&self, real: &Path) -> Option<String> {
        let rest = real.strip_prefix(&self.root).ok()?;
        let parts: Option<Vec<&str>> = rest.components().map(|c| c.as_os_str().to_str()).collect();
        Some(parts?.join("/"))
    }

    /// Una entrada de listado. Lo que no se puede resolver dentro de la raíz
    /// (enlaces que salen o rotos) aparece como archivo excluido, sin más.
    fn describe(&self, rel: &str, name: String) -> DirEntry {
        let hidden = DirEntry {
            name: name.clone(),
            kind: EntryKind::File,
            size: None,
            excluded: true,
        };
        let real = match self.root.join(rel).canonicalize() {
            Ok(real) => real,
            Err(_) => return hidden,
        };
        let Some(real_rel) = self.relative(&real) else {
            return hidden;
        };
        let Ok(meta) = fs::metadata(&real) else {
            return hidden;
        };
        let kind = if meta.is_dir() {
            EntryKind::Dir
        } else {
            EntryKind::File
        };
        let is_dir = kind == EntryKind::Dir;
        let excluded = self.is_excluded(rel, is_dir) || self.is_excluded(&real_rel, is_dir);
        DirEntry {
            name,
            kind,
            size: (kind == EntryKind::File && !excluded).then_some(meta.len()),
            excluded,
        }
    }

    /// Junta las rutas de los archivos no excluidos bajo `dir`. No sigue
    /// enlaces: lo que apunta dentro ya se recorre por su ruta real.
    fn collect_files(&self, dir: &Path, rel: &str, out: &mut Vec<String>) {
        let Ok(read) = fs::read_dir(dir) else {
            return;
        };
        for entry in read.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if name == GIT_DIR || file_type.is_symlink() {
                continue;
            }
            let child = join(rel, &name);
            if file_type.is_dir() {
                if !self.is_excluded(&child, true) {
                    self.collect_files(&entry.path(), &child, out);
                }
            } else if file_type.is_file() && !self.is_excluded(&child, false) {
                out.push(child);
            }
        }
    }

    /// Si una ruta relativa normalizada está excluida, ella o alguna de sus
    /// carpetas: `.git`, los patrones y las reglas de git.
    fn is_excluded(&self, rel: &str, is_dir: bool) -> bool {
        if rel.is_empty() {
            return false;
        }
        let parts: Vec<&str> = rel.split('/').collect();
        for depth in 1..=parts.len() {
            let name = parts[depth - 1];
            let prefix = parts[..depth].join("/");
            let prefix_is_dir = depth < parts.len() || is_dir;
            if name == GIT_DIR
                || self.patterns.names.is_match(name)
                || self.patterns.paths.is_match(&prefix)
                || self.git_ignores(&parts[..depth], prefix_is_dir)
            {
                return true;
            }
        }
        false
    }

    /// Lo que dicen las reglas de git de la ruta `parts`: si alguna carpeta
    /// de encima tiene reglas ilegibles, se excluye; si no, manda la carpeta
    /// más profunda que tenga una regla para ella.
    fn git_ignores(&self, parts: &[&str], is_dir: bool) -> bool {
        let rules: Vec<Arc<GitRules>> = (0..parts.len())
            .map(|depth| self.git_rules(&parts[..depth].join("/")))
            .collect();
        if rules.iter().any(|r| matches!(**r, GitRules::ExcludeAll)) {
            return true;
        }
        for depth in (0..parts.len()).rev() {
            let GitRules::Rules(gitignore) = &*rules[depth] else {
                continue;
            };
            let below = parts[depth..].join("/");
            let found = gitignore.matched(Path::new(&below), is_dir);
            if found.is_ignore() {
                return true;
            }
            if found.is_whitelist() {
                return false;
            }
        }
        false
    }

    fn git_rules(&self, dir_rel: &str) -> Arc<GitRules> {
        let mut cache = self
            .gitignores
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache
            .entry(dir_rel.to_owned())
            .or_insert_with(|| Arc::new(self.load_git_rules(dir_rel)))
            .clone()
    }

    /// Las reglas de git de una carpeta del repo: su `.gitignore` y, en la
    /// raíz, `.git/info/exclude` (con menos prioridad). Solo se leen archivos
    /// normales en carpetas reales de dentro: nada de enlaces ni de fuera.
    /// Si un archivo de reglas existe pero no se puede leer, o las reglas no
    /// se pueden construir, se excluye todo lo de debajo.
    fn load_git_rules(&self, dir_rel: &str) -> GitRules {
        let dir = self.root.join(dir_rel);
        if dir.canonicalize().ok().as_ref() != Some(&dir) {
            return GitRules::None;
        }
        let mut sources = Vec::new();
        if dir_rel.is_empty() {
            sources.push(dir.join(GIT_DIR).join("info").join("exclude"));
        }
        sources.push(dir.join(".gitignore"));

        let mut builder = GitignoreBuilder::new(&dir);
        let mut any = false;
        for source in sources {
            let text = match read_rules(&dir, &source) {
                RulesFile::Absent => continue,
                RulesFile::Unreadable => return GitRules::ExcludeAll,
                RulesFile::Text(text) => text,
            };
            for line in text.lines() {
                // Una línea que no se entiende se ignora, como hace git.
                any |= builder.add_line(None, line).is_ok();
            }
        }
        if !any {
            return GitRules::None;
        }
        match builder.build() {
            Ok(gitignore) => GitRules::Rules(gitignore),
            Err(_) => GitRules::ExcludeAll,
        }
    }
}

enum RulesFile {
    /// No hay archivo de reglas que tener en cuenta.
    Absent,
    /// Hay uno, pero no se puede leer entero.
    Unreadable,
    Text(String),
}

/// Lee un archivo de reglas. Solo cuentan los archivos normales bajo `dir`
/// sin pasar por enlaces (git tampoco sigue un `.gitignore` enlazado); de
/// esos, uno ilegible o de más de [`MAX_FILE_BYTES`] es `Unreadable`.
fn read_rules(dir: &Path, path: &Path) -> RulesFile {
    let Some(parent) = path.parent() else {
        return RulesFile::Absent;
    };
    if parent.canonicalize().ok().as_deref() != Some(parent) || !parent.starts_with(dir) {
        return RulesFile::Absent;
    }
    let Ok(meta) = fs::symlink_metadata(path) else {
        return RulesFile::Absent;
    };
    if !meta.is_file() {
        return RulesFile::Absent;
    }
    if meta.len() > MAX_FILE_BYTES {
        return RulesFile::Unreadable;
    }
    match fs::read(path) {
        Ok(bytes) if bytes.len() as u64 <= MAX_FILE_BYTES => {
            RulesFile::Text(String::from_utf8_lossy(&bytes).into_owned())
        }
        _ => RulesFile::Unreadable,
    }
}

/// El texto de un archivo legible: archivo normal, dentro del tamaño y no
/// binario.
fn read_text(path: &Path) -> std::result::Result<String, FsToolError> {
    let meta = fs::metadata(path).map_err(|_| FsToolError::NotFound)?;
    if !meta.is_file() {
        return Err(FsToolError::NotAFile);
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(FsToolError::TooLarge);
    }
    let bytes = fs::read(path).map_err(|_| FsToolError::NotFound)?;
    // Pudo crecer entre `metadata` y `read`.
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(FsToolError::TooLarge);
    }
    if looks_binary(&bytes) {
        return Err(FsToolError::Binary);
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Si un contenido es binario: tiene un byte NUL en sus primeros
/// [`BINARY_SNIFF_BYTES`] bytes.
pub(crate) fn looks_binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(BINARY_SNIFF_BYTES)].contains(&0)
}

/// Corta el texto al rango pedido (líneas desde 1, ambos extremos
/// incluidos) y a los topes, sin partir líneas salvo que la primera sola
/// pase del tope de bytes; entonces se parte, pero nunca un carácter.
fn slice_lines(
    text: &str,
    start_line: Option<u32>,
    end_line: Option<u32>,
) -> std::result::Result<FileSlice, FsToolError> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let total = lines.len();
    let start = start_line.map_or(1, |s| s as usize);
    let requested_end = end_line.map_or(total, |e| e as usize);
    let empty_file_from_start = total == 0 && start == 1;
    if start == 0
        || end_line.is_some_and(|e| (e as usize) < start)
        || (start > total && !empty_file_from_start)
    {
        return Err(FsToolError::InvalidRange);
    }
    let end = requested_end.min(total);

    let mut out = String::new();
    let mut last = start - 1;
    let mut cut = false;
    for (i, line) in lines.iter().enumerate().take(end).skip(start - 1) {
        if i + 1 - start == READ_MAX_LINES {
            break;
        }
        if out.len() + line.len() > READ_MAX_BYTES {
            if out.is_empty() {
                let mut at = READ_MAX_BYTES;
                while !line.is_char_boundary(at) {
                    at -= 1;
                }
                out.push_str(&line[..at]);
                last = i + 1;
                cut = true;
            }
            break;
        }
        out.push_str(line);
        last = i + 1;
    }
    Ok(FileSlice {
        path: String::new(),
        start_line: line_number(start),
        end_line: line_number(last),
        total_lines: line_number(total),
        text: out,
        truncated: cut || last < end,
    })
}

/// Un número de línea para el modelo. Los archivos caben en 256 KB, así que
/// nunca se satura de verdad.
fn line_number(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// La línea de una coincidencia, cortada a [`SEARCH_LINE_MAX_CHARS`]
/// caracteres alrededor de la coincidencia (bytes `start..end`) para que se
/// vea siempre.
fn window_around(line: &str, start: usize, end: usize) -> String {
    let total = line.chars().count();
    if total <= SEARCH_LINE_MAX_CHARS {
        return line.to_owned();
    }
    let match_start = line[..start].chars().count();
    let match_len = line[start..end].chars().count().min(SEARCH_LINE_MAX_CHARS);
    let before = (SEARCH_LINE_MAX_CHARS - match_len) / 2;
    let from = match_start
        .saturating_sub(before)
        .min(total - SEARCH_LINE_MAX_CHARS);
    line.chars()
        .skip(from)
        .take(SEARCH_LINE_MAX_CHARS)
        .collect()
}

pub(crate) fn join(rel: &str, name: &str) -> String {
    if rel.is_empty() {
        name.to_owned()
    } else {
        format!("{rel}/{name}")
    }
}

/// El filtro de rutas de `search`. Si el patrón no es un glob válido, se
/// compara como texto literal.
fn path_matcher(pattern: &str) -> Option<GlobMatcher> {
    GlobBuilder::new(pattern)
        .literal_separator(true)
        .build()
        .or_else(|_| GlobBuilder::new(&globset::escape(pattern)).build())
        .ok()
        .map(|g| g.compile_matcher())
}
