use std::path::Path;

use rusqlite::{Connection, Row};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;
use uuid::Uuid;

use crate::store::Store;
use crate::{Error, Result};

/// Patrones siempre excluidos, además de las exclusiones del usuario. Lo que
/// ignora git, `.git`, los binarios y los archivos grandes no son patrones y
/// los trata el acceso al repositorio.
pub const DEFAULT_EXCLUSIONS: &[&str] = &[
    ".env",
    ".env.*",
    "*.pem",
    "*.key",
    "id_rsa*",
    "id_ed25519*",
    "id_ecdsa*",
    "id_dsa*",
    "*.p12",
    "*.pfx",
    "*.keystore",
    "credentials*.json",
    "secrets.*",
    "*.kdbx",
    ".netrc",
    ".npmrc",
    ".pypirc",
    "credentials",
    ".git-credentials",
    "*.tfstate",
    "*.tfvars",
    ".dockercfg",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repo {
    pub id: Uuid,
    pub path: String,
    pub name: String,
    pub permission_granted_at: Option<String>,
    /// Solo las exclusiones del usuario, sin las de `DEFAULT_EXCLUSIONS`.
    pub exclusions: Vec<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileRead {
    pub path: String,
    pub operation: String,
    pub read_at: String,
}

pub struct RepoRepo;

const COLUMNS: &str = "id, path, name, permission_granted_at, exclusions, updated_at";

fn now() -> Result<String> {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .map_err(|e| Error::InvalidInput(e.to_string()))
}

fn from_row(r: &Row) -> rusqlite::Result<Repo> {
    let id: String = r.get(0)?;
    let exclusions: String = r.get(4)?;
    // Un valor guardado ilegible es un error: perder las exclusiones del
    // usuario en silencio dejaría leer lo que quiso ocultar.
    let unreadable = |index: usize, msg: String| {
        rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, msg.into())
    };
    let parsed_id = Uuid::parse_str(&id)
        .map_err(|e| unreadable(0, format!("id de repositorio ilegible ({id}): {e}")))?;
    let exclusions = serde_json::from_str(&exclusions).map_err(|e| {
        unreadable(
            4,
            format!("exclusiones ilegibles del repositorio {id}: {e}"),
        )
    })?;
    Ok(Repo {
        id: parsed_id,
        path: r.get(1)?,
        name: r.get(2)?,
        permission_granted_at: r.get(3)?,
        exclusions,
        updated_at: r.get(5)?,
    })
}

fn optional<T>(r: rusqlite::Result<T>) -> rusqlite::Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Una carpeta demasiado amplia para darle acceso a la app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TooBroad {
    /// La raíz del sistema de archivos.
    Root,
    /// La carpeta personal en sí (sus subcarpetas sí valen).
    Home,
}

/// Si `path` (ya canónica) es la raíz o la carpeta personal.
pub(crate) fn too_broad(path: &Path) -> Option<TooBroad> {
    if path.parent().is_none() {
        return Some(TooBroad::Root);
    }
    let home = directories::BaseDirs::new().and_then(|dirs| dirs.home_dir().canonicalize().ok());
    (home.as_deref() == Some(path)).then_some(TooBroad::Home)
}

/// Rechaza la raíz del sistema de archivos y la carpeta personal: dar
/// permiso de lectura sobre ellas expondría todo lo del usuario (sus
/// subcarpetas sí valen). `path` ya es canónica.
fn refuse_too_broad(path: &Path) -> Result<()> {
    match too_broad(path) {
        None => Ok(()),
        Some(TooBroad::Root) => Err(Error::InvalidInput(format!(
            "no se puede añadir la raíz del sistema de archivos ({}): elige la carpeta del proyecto",
            path.display()
        ))),
        Some(TooBroad::Home) => Err(Error::InvalidInput(format!(
            "no se puede añadir la carpeta personal entera ({}): elige la carpeta del proyecto",
            path.display()
        ))),
    }
}

impl RepoRepo {
    pub fn add(store: &Store, path: &Path) -> Result<Repo> {
        if !path.is_dir() {
            return Err(Error::InvalidInput(format!(
                "no es una carpeta existente: {}",
                path.display()
            )));
        }
        let canonical = path.canonicalize()?;
        refuse_too_broad(&canonical)?;
        let path = canonical.to_string_lossy().into_owned();
        let existing = store.with_conn(|conn| {
            optional(conn.query_row(
                &format!("SELECT {COLUMNS} FROM repos WHERE path = ?1"),
                [&path],
                from_row,
            ))
        })?;
        if let Some(repo) = existing {
            return Ok(repo);
        }
        let name = canonical
            .file_name()
            .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
        let id = Uuid::new_v4();
        let ts = now()?;
        store.with_conn(|conn| {
            conn.execute(
                "INSERT INTO repos(id, path, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
                (id.to_string(), &path, &name, &ts),
            )?;
            Ok(())
        })?;
        Ok(Repo {
            id,
            path,
            name,
            permission_granted_at: None,
            exclusions: Vec::new(),
            updated_at: ts,
        })
    }

    pub fn get(store: &Store, id: Uuid) -> Result<Repo> {
        store
            .with_conn(|conn| {
                optional(conn.query_row(
                    &format!("SELECT {COLUMNS} FROM repos WHERE id = ?1"),
                    [id.to_string()],
                    from_row,
                ))
            })?
            .ok_or_else(|| Error::NotFound(format!("repositorio {id}")))
    }

    pub fn list(store: &Store) -> Result<Vec<Repo>> {
        store.with_conn(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {COLUMNS} FROM repos ORDER BY updated_at DESC, rowid DESC"
            ))?;
            stmt.query_map([], from_row)?.collect()
        })
    }

    pub fn remove(store: &Store, id: Uuid) -> Result<()> {
        store.with_conn(|conn| {
            conn.execute("DELETE FROM repos WHERE id = ?1", [id.to_string()])?;
            Ok(())
        })
    }

    pub fn grant_permission(store: &Store, id: Uuid) -> Result<Repo> {
        Self::set_permission(store, id, Some(now()?))
    }

    pub fn revoke_permission(store: &Store, id: Uuid) -> Result<Repo> {
        Self::set_permission(store, id, None)
    }

    fn set_permission(store: &Store, id: Uuid, granted_at: Option<String>) -> Result<Repo> {
        Self::update(store, id, "permission_granted_at", granted_at)
    }

    pub fn set_exclusions(store: &Store, id: Uuid, exclusions: Vec<String>) -> Result<Repo> {
        let mut clean: Vec<String> = Vec::new();
        for e in exclusions {
            let e = e.trim();
            if !e.is_empty() && !clean.iter().any(|c| c == e) {
                clean.push(e.to_owned());
            }
        }
        // Un patrón no válido guardado haría fallar toda exploración del repo.
        crate::repo_fs::check_exclusions(&clean)?;
        let json = serde_json::to_string(&clean)
            .map_err(|e| Error::InvalidInput(format!("exclusiones no serializables: {e}")))?;
        Self::update(store, id, "exclusions", Some(json))
    }

    /// Cambia una columna (nombre fijo, no del usuario) y devuelve el repo.
    fn update(store: &Store, id: Uuid, column: &str, value: Option<String>) -> Result<Repo> {
        let ts = now()?;
        let changed = store.with_conn(|conn| {
            conn.execute(
                &format!("UPDATE repos SET {column} = ?1, updated_at = ?2 WHERE id = ?3"),
                (value, &ts, id.to_string()),
            )
        })?;
        if changed == 0 {
            return Err(Error::NotFound(format!("repositorio {id}")));
        }
        Self::get(store, id)
    }

    pub fn log_reads(
        store: &Store,
        repo_id: Uuid,
        operation: &str,
        paths: &[String],
    ) -> Result<()> {
        store.with_tx(|conn| Self::log_reads_in(conn, repo_id, operation, paths))
    }

    /// [`RepoRepo::log_reads`] sobre una conexión dada (p. ej. dentro de una
    /// transacción).
    pub(crate) fn log_reads_in(
        conn: &Connection,
        repo_id: Uuid,
        operation: &str,
        paths: &[String],
    ) -> Result<()> {
        let ts = now()?;
        let mut stmt = conn.prepare(
            "INSERT INTO file_reads(id, repo_id, path, operation, read_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for path in paths {
            stmt.execute((
                Uuid::new_v4().to_string(),
                repo_id.to_string(),
                path,
                operation,
                &ts,
            ))?;
        }
        Ok(())
    }

    pub fn reads(store: &Store, repo_id: Uuid) -> Result<Vec<FileRead>> {
        store.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT path, operation, read_at FROM file_reads WHERE repo_id = ?1
                 ORDER BY read_at DESC, rowid DESC",
            )?;
            stmt.query_map([repo_id.to_string()], |r| {
                Ok(FileRead {
                    path: r.get(0)?,
                    operation: r.get(1)?,
                    read_at: r.get(2)?,
                })
            })?
            .collect()
        })
    }
}
