//! Comandos de Tauri: cada uno delega en la fachada `learn_core::App`.

use learn_core::learnings::{Direction, Learning, LearningDetail, StartLearning, StartedLearning};
use learn_core::ops::Operation;
use learn_core::profile::{LearnerProfile, LearnerProfileInput};
use learn_core::repos::{DEFAULT_EXCLUSIONS, FileRead, Repo};
use learn_core::settings::{AiSettings, AppSettings, ProviderKind};
use learn_core::technologies::{TechStatus, Technology};
use learn_core::{App, ConnectionReport, Error};
use tauri::State;
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

/// Nombres de los comandos expuestos a la UI. Debe coincidir con la lista de
/// `generate_handler!` en `main.rs`.
#[cfg(test)]
pub const COMMANDS: &[&str] = &[
    "get_settings",
    "save_settings",
    "get_profile",
    "save_profile",
    "set_api_key",
    "has_api_key",
    "delete_api_key",
    "list_models",
    "test_connection",
    "add_repo",
    "list_repos",
    "get_repo",
    "remove_repo",
    "grant_repo_permission",
    "revoke_repo_permission",
    "set_repo_exclusions",
    "repo_reads",
    "default_exclusions",
    "list_technologies",
    "add_keyword",
    "set_technology_status",
    "start_detection",
    "start_learning",
    "list_learnings",
    "get_learning",
    "delete_learning",
    "set_section_done",
    "move_section",
    "remove_section",
    "regenerate_plan",
    "reexplore_learning",
    "start_section",
    "list_operations",
    "cancel_operation",
    "pick_folder",
];

#[tauri::command]
pub async fn get_settings(app: State<'_, App>) -> Result<AppSettings, Error> {
    app.settings()
}

#[tauri::command]
pub async fn save_settings(app: State<'_, App>, settings: AppSettings) -> Result<(), Error> {
    app.save_settings(settings)
}

#[tauri::command]
pub async fn get_profile(app: State<'_, App>) -> Result<Option<LearnerProfile>, Error> {
    app.profile()
}

#[tauri::command]
pub async fn save_profile(
    app: State<'_, App>,
    input: LearnerProfileInput,
) -> Result<LearnerProfile, Error> {
    app.save_profile(input)
}

#[tauri::command]
pub async fn set_api_key(
    app: State<'_, App>,
    provider: ProviderKind,
    key: String,
) -> Result<(), Error> {
    app.set_api_key(provider, key)
}

#[tauri::command]
pub async fn has_api_key(app: State<'_, App>, provider: ProviderKind) -> Result<bool, Error> {
    app.has_api_key(provider)
}

#[tauri::command]
pub async fn delete_api_key(app: State<'_, App>, provider: ProviderKind) -> Result<(), Error> {
    app.delete_api_key(provider)
}

#[tauri::command]
pub async fn list_models(
    app: State<'_, App>,
    ai: AiSettings,
    api_key: Option<String>,
) -> Result<Vec<learn_core::ai::ModelInfo>, Error> {
    app.list_models(ai, api_key).await
}

#[tauri::command]
pub async fn test_connection(
    app: State<'_, App>,
    ai: AiSettings,
    api_key: Option<String>,
) -> Result<ConnectionReport, Error> {
    app.test_connection(ai, api_key).await
}

#[tauri::command]
pub async fn add_repo(app: State<'_, App>, path: String) -> Result<Repo, Error> {
    app.add_repo(path)
}

#[tauri::command]
pub async fn list_repos(app: State<'_, App>) -> Result<Vec<Repo>, Error> {
    app.repos()
}

#[tauri::command]
pub async fn get_repo(app: State<'_, App>, id: Uuid) -> Result<Repo, Error> {
    app.repo(id)
}

#[tauri::command]
pub async fn remove_repo(app: State<'_, App>, id: Uuid) -> Result<(), Error> {
    app.remove_repo(id)
}

#[tauri::command]
pub async fn grant_repo_permission(app: State<'_, App>, id: Uuid) -> Result<Repo, Error> {
    app.grant_repo_permission(id)
}

#[tauri::command]
pub async fn revoke_repo_permission(app: State<'_, App>, id: Uuid) -> Result<Repo, Error> {
    app.revoke_repo_permission(id)
}

#[tauri::command]
pub async fn set_repo_exclusions(
    app: State<'_, App>,
    id: Uuid,
    exclusions: Vec<String>,
) -> Result<Repo, Error> {
    app.set_repo_exclusions(id, exclusions)
}

#[tauri::command]
pub async fn repo_reads(app: State<'_, App>, id: Uuid) -> Result<Vec<FileRead>, Error> {
    app.repo_reads(id)
}

#[tauri::command]
pub async fn default_exclusions() -> Vec<String> {
    DEFAULT_EXCLUSIONS.iter().map(|s| (*s).to_owned()).collect()
}

#[tauri::command]
pub async fn list_technologies(
    app: State<'_, App>,
    repo_id: Uuid,
) -> Result<Vec<Technology>, Error> {
    app.technologies(repo_id)
}

#[tauri::command]
pub async fn add_keyword(
    app: State<'_, App>,
    repo_id: Uuid,
    name: String,
) -> Result<Technology, Error> {
    app.add_keyword(repo_id, name)
}

#[tauri::command]
pub async fn set_technology_status(
    app: State<'_, App>,
    id: Uuid,
    status: TechStatus,
) -> Result<Technology, Error> {
    app.set_technology_status(id, status)
}

// Los `start_*` lanzan tareas de tokio: deben ser `async` para ejecutarse en
// el runtime de Tauri.
#[tauri::command]
pub async fn start_detection(app: State<'_, App>, repo_id: Uuid) -> Result<Uuid, Error> {
    app.start_detection(repo_id)
}

#[tauri::command]
pub async fn start_learning(
    app: State<'_, App>,
    req: StartLearning,
) -> Result<StartedLearning, Error> {
    app.start_learning(req).await
}

#[tauri::command]
pub async fn list_learnings(app: State<'_, App>) -> Result<Vec<Learning>, Error> {
    app.learnings()
}

#[tauri::command]
pub async fn get_learning(app: State<'_, App>, id: Uuid) -> Result<LearningDetail, Error> {
    app.learning(id)
}

#[tauri::command]
pub async fn delete_learning(app: State<'_, App>, id: Uuid) -> Result<(), Error> {
    app.delete_learning(id)
}

#[tauri::command]
pub async fn set_section_done(
    app: State<'_, App>,
    section_id: Uuid,
    done: bool,
) -> Result<LearningDetail, Error> {
    app.set_section_done(section_id, done)
}

#[tauri::command]
pub async fn move_section(
    app: State<'_, App>,
    section_id: Uuid,
    direction: Direction,
) -> Result<LearningDetail, Error> {
    app.move_section(section_id, direction)
}

#[tauri::command]
pub async fn remove_section(
    app: State<'_, App>,
    section_id: Uuid,
) -> Result<LearningDetail, Error> {
    app.remove_section(section_id)
}

#[tauri::command]
pub async fn regenerate_plan(
    app: State<'_, App>,
    learning_id: Uuid,
) -> Result<LearningDetail, Error> {
    app.regenerate_plan(learning_id).await
}

#[tauri::command]
pub async fn reexplore_learning(app: State<'_, App>, learning_id: Uuid) -> Result<Uuid, Error> {
    app.reexplore_learning(learning_id)
}

#[tauri::command]
pub async fn start_section(app: State<'_, App>, section_id: Uuid) -> Result<Uuid, Error> {
    app.start_section(section_id)
}

#[tauri::command]
pub async fn list_operations(app: State<'_, App>) -> Result<Vec<Operation>, Error> {
    Ok(app.operations())
}

#[tauri::command]
pub async fn cancel_operation(app: State<'_, App>, id: Uuid) -> Result<(), Error> {
    app.cancel_operation(id)
}

/// Selector nativo de carpetas. Usa la API con callback (no bloquea el hilo
/// principal ni el bucle de eventos) y la convierte en futuro con un canal.
/// `None` si el usuario cancela.
#[tauri::command]
pub async fn pick_folder(window: tauri::WebviewWindow) -> Option<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    window.dialog().file().pick_folder(move |folder| {
        let _ = tx.send(folder);
    });
    let folder = rx.await.ok()??;
    folder
        .into_path()
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

/// Mensaje del diálogo bloqueante cuando no se puede abrir el almacén local.
pub fn startup_error_message(err: &Error) -> String {
    format!(
        "No se pudo abrir la base de datos local.\n\n{err}\n\n\
         Cierra otras instancias de la aplicación y revisa los permisos de \
         ~/.local/share/language-asist-learn/."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_commands_registered() {
        assert_eq!(
            COMMANDS,
            [
                "get_settings",
                "save_settings",
                "get_profile",
                "save_profile",
                "set_api_key",
                "has_api_key",
                "delete_api_key",
                "list_models",
                "test_connection",
                "add_repo",
                "list_repos",
                "get_repo",
                "remove_repo",
                "grant_repo_permission",
                "revoke_repo_permission",
                "set_repo_exclusions",
                "repo_reads",
                "default_exclusions",
                "list_technologies",
                "add_keyword",
                "set_technology_status",
                "start_detection",
                "start_learning",
                "list_learnings",
                "get_learning",
                "delete_learning",
                "set_section_done",
                "move_section",
                "remove_section",
                "regenerate_plan",
                "reexplore_learning",
                "start_section",
                "list_operations",
                "cancel_operation",
                "pick_folder",
            ]
        );
    }

    #[test]
    fn startup_message_includes_cause() {
        let msg = startup_error_message(&Error::Io("disco lleno".into()));
        assert!(msg.contains("disco lleno"));
        assert!(msg.contains("base de datos"));
    }

    /// Los `start_*` necesitan el runtime de tokio: bajo el runtime que usa
    /// Tauri para los comandos asíncronos no deben devolver el error de
    /// "sin runtime" (aquí fallan antes por otro motivo: el repo no existe).
    #[test]
    fn start_detection_runs_under_tauri_async_runtime() {
        use learn_core::secrets::MemorySecretStore;
        use learn_core::store::Store;
        use std::sync::Arc;

        let app = App::new(
            Store::open_in_memory().unwrap(),
            Arc::new(MemorySecretStore::default()),
        );
        let under_runtime =
            tauri::async_runtime::block_on(async { app.start_detection(Uuid::new_v4()) });
        let outside = app.start_detection(Uuid::new_v4());

        let is_no_runtime =
            |r: &Result<Uuid, Error>| matches!(r, Err(Error::Internal(m)) if m.contains("runtime"));
        assert!(under_runtime.is_err());
        assert!(!is_no_runtime(&under_runtime), "{under_runtime:?}");
        assert!(outside.is_err());
    }
}
