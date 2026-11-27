//! Comandos de Tauri: cada uno delega en la fachada `learn_core::App`.

use learn_core::profile::{LearnerProfile, LearnerProfileInput};
use learn_core::settings::{AiSettings, AppSettings, ProviderKind};
use learn_core::{App, ConnectionReport, Error};
use tauri::State;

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
            ]
        );
    }

    #[test]
    fn startup_message_includes_cause() {
        let msg = startup_error_message(&Error::Io("disco lleno".into()));
        assert!(msg.contains("disco lleno"));
        assert!(msg.contains("base de datos"));
    }
}
