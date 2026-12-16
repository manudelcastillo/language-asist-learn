use std::path::Path;
use std::sync::{LazyLock, Mutex};

use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use time::OffsetDateTime;

use crate::{Error, Result};

static MIGRATIONS: LazyLock<Migrations<'static>> = LazyLock::new(|| {
    Migrations::new(vec![
        M::up(include_str!("migrations/0001_init.sql")),
        M::up(include_str!("migrations/0002_learn.sql")),
        M::up(include_str!("migrations/0003_exercises.sql")),
        M::up(include_str!("migrations/0004_review.sql")),
        M::up(include_str!("migrations/0005_quiz.sql")),
    ])
});

/// Marca de tiempo RFC 3339 UTC con microsegundos de ancho fijo, para que
/// ordenar por texto sea ordenar por tiempo.
pub(crate) fn now() -> Result<String> {
    let t = OffsetDateTime::now_utc();
    if !(0..=9999).contains(&t.year()) {
        return Err(Error::Internal(format!("año fuera de rango: {}", t.year())));
    }
    Ok(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:06}Z",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
        t.microsecond()
    ))
}

/// El texto con que se guarda un valor de enum (el mismo que en el IPC).
pub(crate) fn db_value(value: impl Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(s)) => s,
        other => unreachable!("los enums que se guardan se serializan como texto: {other:?}"),
    }
}

/// Un enum guardado; un valor desconocido cae a `fallback`.
pub(crate) fn db_enum<T: DeserializeOwned>(raw: String, fallback: T) -> T {
    serde_json::from_value(Value::String(raw)).unwrap_or(fallback)
}

pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        let mut conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Store::init(&mut conn)?;
        Ok(Store {
            conn: Mutex::new(conn),
        })
    }

    pub fn open_in_memory() -> Result<Store> {
        let mut conn = Connection::open_in_memory()?;
        Store::init(&mut conn)?;
        Ok(Store {
            conn: Mutex::new(conn),
        })
    }

    fn init(conn: &mut Connection) -> Result<()> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        MIGRATIONS.to_latest(conn)?;
        Ok(())
    }

    pub fn with_conn<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| Error::Db("conexión envenenada".into()))?;
        Ok(f(&conn)?)
    }

    /// Ejecuta `f` en una transacción: se confirma si `f` acaba bien y se
    /// deshace entera si falla.
    pub(crate) fn with_tx<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| Error::Db("conexión envenenada".into()))?;
        let tx = conn.unchecked_transaction()?;
        let value = f(&tx)?;
        tx.commit()?;
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ancho fijo: ordenar por texto es ordenar por tiempo.
    #[test]
    fn now_has_fixed_width() {
        let ts = now().unwrap();
        assert_eq!(ts.len(), "2026-01-01T00:00:00.000000Z".len(), "{ts}");
        assert!(ts.ends_with('Z'), "{ts}");
    }

    #[test]
    fn migration_turns_code_exercises_on_for_sections_with_exercises() {
        let mut conn = Connection::open_in_memory().unwrap();
        MIGRATIONS.to_version(&mut conn, 4).unwrap();
        conn.execute_batch(
            "INSERT INTO learnings(id, technology, language, created_at, updated_at)
                 VALUES ('l', 'Rust', 'es', 't', 't');
             INSERT INTO sections(id, learning_id, position, title, goal, created_at, updated_at)
                 VALUES ('con', 'l', 1, 'a', 'g', 't', 't'), ('sin', 'l', 2, 'b', 'g', 't', 't');
             INSERT INTO exercises(id, learning_id, section_id, position, title, goal,
                     difficulty, status, created_at, updated_at)
                 VALUES ('e', 'l', 'con', 1, 't', 'g', 'easy', 'proposed', 't', 't');",
        )
        .unwrap();
        MIGRATIONS.to_latest(&mut conn).unwrap();
        let on: Vec<String> = conn
            .prepare("SELECT id FROM sections WHERE code_exercises = 1")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(on, ["con"]);
    }
}
