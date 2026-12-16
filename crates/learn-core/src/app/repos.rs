//! Repositorios, sus tecnologías y la detección.

use std::path::Path;

use crate::Result;
use crate::learn;
use crate::ops::{OperationKind, OperationTarget};
use crate::repos::{FileRead, Repo, RepoRepo};
use crate::technologies::{TechRepo, TechStatus, Technology};
use uuid::Uuid;

use super::App;

impl App {
    pub fn add_repo(&self, path: String) -> Result<Repo> {
        RepoRepo::add(&self.inner.store, Path::new(&path))
    }

    pub fn repos(&self) -> Result<Vec<Repo>> {
        RepoRepo::list(&self.inner.store)
    }

    pub fn repo(&self, id: Uuid) -> Result<Repo> {
        RepoRepo::get(&self.inner.store, id)
    }

    /// Borra el repo con sus tecnologías y lecturas (sus planes se quedan,
    /// sin repo) y después cancela sus operaciones en curso: una tarea que
    /// vuelva a leer el repo al arrancar ya no lo encuentra.
    pub fn remove_repo(&self, id: Uuid) -> Result<()> {
        RepoRepo::remove(&self.inner.store, id)?;
        learn::cancel_repo_operations(&self.inner.operations, id);
        Ok(())
    }

    pub fn grant_repo_permission(&self, id: Uuid) -> Result<Repo> {
        RepoRepo::grant_permission(&self.inner.store, id)
    }

    /// Retira el permiso y cancela las operaciones en curso del repo.
    pub fn revoke_repo_permission(&self, id: Uuid) -> Result<Repo> {
        let repo = RepoRepo::revoke_permission(&self.inner.store, id)?;
        learn::cancel_repo_operations(&self.inner.operations, id);
        Ok(repo)
    }

    /// Guarda las exclusiones del usuario; un patrón no válido es
    /// `InvalidInput` y no se guarda nada.
    pub fn set_repo_exclusions(&self, id: Uuid, exclusions: Vec<String>) -> Result<Repo> {
        RepoRepo::set_exclusions(&self.inner.store, id, exclusions)
    }

    pub fn repo_reads(&self, id: Uuid) -> Result<Vec<FileRead>> {
        RepoRepo::reads(&self.inner.store, id)
    }

    pub fn technologies(&self, repo_id: Uuid) -> Result<Vec<Technology>> {
        TechRepo::list(&self.inner.store, repo_id)
    }

    pub fn add_keyword(&self, repo_id: Uuid, name: String) -> Result<Technology> {
        TechRepo::add_keyword(&self.inner.store, repo_id, name)
    }

    pub fn set_technology_status(&self, id: Uuid, status: TechStatus) -> Result<Technology> {
        TechRepo::set_status(&self.inner.store, id, status)
    }

    /// Lanza la detección de tecnologías del repo en segundo plano y devuelve
    /// el id de la operación. Los fallos previos (repo, permiso, modelo, key)
    /// salen aquí, sin crear la operación.
    ///
    /// Debe llamarse desde dentro del runtime de tokio (multihilo), es decir,
    /// desde un comando asíncrono de Tauri; fuera de él devuelve
    /// `Error::Internal` sin registrar nada.
    pub fn start_detection(&self, repo_id: Uuid) -> Result<Uuid> {
        let inner = &self.inner;
        let job = learn::prepare_detection(
            &inner.store,
            inner.secrets.as_ref(),
            inner.http.clone(),
            repo_id,
        )?;
        let app = self.clone();
        let target = OperationTarget {
            repo_id: Some(repo_id),
            ..OperationTarget::default()
        };
        self.start_operation(
            OperationKind::Detect,
            target,
            move |id, cancel| async move {
                let inner = &app.inner;
                learn::run_detection(&inner.store, &inner.operations, id, &cancel, job).await
            },
        )
    }
}
