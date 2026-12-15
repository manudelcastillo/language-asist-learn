use std::path::Path;
use std::sync::{LazyLock, Mutex};

use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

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
