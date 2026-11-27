// Evita la consola extra en Windows en release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use std::sync::Arc;

use learn_core::paths::AppPaths;
use learn_core::secrets::KeyringSecretStore;
use learn_core::store::Store;
use learn_core::{App, Error};
use tauri::Manager;
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

fn open_app() -> Result<App, Error> {
    let paths = AppPaths::for_user()?;
    paths.ensure_dirs()?;
    let store = Store::open(&paths.db_path)?;
    Ok(App::new(
        store,
        Arc::new(KeyringSecretStore::new("language-asist-learn")),
    ))
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|tauri_app| {
            match open_app() {
                Ok(app) => {
                    tauri_app.manage(app);
                }
                Err(err) => {
                    tauri_app
                        .dialog()
                        .message(commands::startup_error_message(&err))
                        .title("language-asist-learn")
                        .kind(MessageDialogKind::Error)
                        .blocking_show();
                    std::process::exit(1);
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::get_profile,
            commands::save_profile,
            commands::set_api_key,
            commands::has_api_key,
            commands::delete_api_key,
            commands::list_models,
            commands::test_connection,
        ])
        .run(tauri::generate_context!())
        .expect("error al arrancar la aplicación Tauri");
}
