use std::path::PathBuf;

use uuid::Uuid;

use directories::ProjectDirs;

use crate::{Error, Result};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
}

impl AppPaths {
    /// Rutas del usuario actual (`~/.local/share/language-asist-learn/` en Linux).
    pub fn for_user() -> Result<AppPaths> {
        let dirs = ProjectDirs::from("dev", "langasist", "language-asist-learn")
            .ok_or_else(|| Error::Io("no se pudo determinar el directorio de datos".into()))?;
        Ok(AppPaths::at(dirs.data_dir().to_path_buf()))
    }

    pub fn at(data_dir: PathBuf) -> AppPaths {
        let db_path = data_dir.join("app.db");
        AppPaths { data_dir, db_path }
    }

    /// Carpeta de datos propios de un ejercicio (tests ocultos, solución y
    /// copia del código de partida).
    pub fn exercise_data_dir(&self, exercise_id: Uuid) -> PathBuf {
        self.data_dir
            .join("exercises")
            .join(exercise_id.to_string())
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        std::fs::create_dir_all(&self.data_dir)?;
        Ok(())
    }
}
