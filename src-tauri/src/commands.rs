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
    app.delete_learning(id).await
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

    /// App con un repo con permiso y Ollama configurado (sin key) contra un
    /// puerto local sin servicio: `prepare_detection` tiene éxito y se llega
    /// de verdad a la ruta de arranque (`start_operation`).
    fn app_ready_for_detection(dir: &std::path::Path) -> (App, Uuid) {
        use learn_core::profile::LearnerProfileInput;
        use learn_core::secrets::MemorySecretStore;
        use learn_core::store::Store;
        use std::sync::Arc;

        let repo_dir = dir.join("repo");
        std::fs::create_dir(&repo_dir).unwrap();
        let app = App::new(
            Store::open(&dir.join("db.sqlite")).unwrap(),
            Arc::new(MemorySecretStore::default()),
        );
        let mut settings = app.settings().unwrap();
        settings.ai.provider = ProviderKind::Ollama;
        settings.ai.model = Some("modelo".into());
        settings.ai.ollama_base_url = "http://127.0.0.1:1".into();
        app.save_settings(settings).unwrap();
        app.save_profile(LearnerProfileInput {
            known_languages: vec![learn_core::profile::KnownLanguage {
                name: "Rust".into(),
                ..Default::default()
            }],
            ..Default::default()
        })
        .unwrap();
        let repo = app
            .add_repo(repo_dir.to_string_lossy().into_owned())
            .unwrap();
        app.grant_repo_permission(repo.id).unwrap();
        (app, repo.id)
    }

    /// Los `start_*` lanzan tareas de tokio: bajo el runtime de Tauri
    /// funcionan; sin runtime devuelven el error y no registran nada.
    #[test]
    fn start_detection_needs_and_gets_the_tauri_async_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let (app, repo_id) = app_ready_for_detection(dir.path());

        let outside =
            std::thread::scope(|s| s.spawn(|| app.start_detection(repo_id)).join()).unwrap();
        assert!(
            matches!(&outside, Err(Error::Internal(m)) if m.contains("runtime")),
            "{outside:?}"
        );
        assert!(app.operations().is_empty());

        let op_id = tauri::async_runtime::block_on(async { app.start_detection(repo_id) })
            .expect("bajo el runtime de Tauri debe arrancar");
        assert!(app.operations().iter().any(|op| op.id == op_id));
        // Deja que la tarea termine (falla por la red) para no dejarla viva.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while app
            .operations()
            .iter()
            .any(|op| op.id == op_id && op.status == learn_core::ops::OperationStatus::Running)
        {
            assert!(
                std::time::Instant::now() < deadline,
                "la operación no termina"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}
