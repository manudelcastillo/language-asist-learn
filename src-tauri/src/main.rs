// Evita la consola extra en Windows en release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use std::sync::Arc;

use learn_core::paths::AppPaths;
use learn_core::secrets::KeyringSecretStore;
use learn_core::store::Store;
use learn_core::{App, Error};

fn open_app() -> Result<App, Error> {
    let paths = AppPaths::for_user()?;
    paths.ensure_dirs()?;
    let store = Store::open(&paths.db_path)?;
    Ok(App::new(
        store,
        Arc::new(KeyringSecretStore::new("language-asist-learn")),
    ))
}

/// Muestra el error de arranque en un diálogo nativo y termina con código 1.
///
/// Se llama antes de construir la app de Tauri: no hay bucle de eventos, así
/// que el diálogo de `rfd` (GTK en su propio hilo) es síncrono y no depende de
/// Tauri.
fn fail_startup(err: &Error) -> ! {
    let message = commands::startup_error_message(err);
    eprintln!("{message}");
    rfd::MessageDialog::new()
        .set_title("language-asist-learn")
        .set_description(&message)
        .set_level(rfd::MessageLevel::Error)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
    std::process::exit(1);
}

fn main() {
    let app = open_app().unwrap_or_else(|err| fail_startup(&err));
    tauri::Builder::default()
        .manage(app)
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
