// Evita la consola extra en Windows en release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod events;

use std::sync::Arc;

use learn_core::paths::AppPaths;
use learn_core::runner::DockerRuntime;
use learn_core::secrets::KeyringSecretStore;
use learn_core::store::Store;
use learn_core::{App, Error};

use events::TauriSink;

fn open_app(sink: Arc<TauriSink>) -> Result<App, Error> {
    let paths = AppPaths::for_user()?;
    paths.ensure_dirs()?;
    let store = Store::open(&paths.db_path)?;
    Ok(App::with_runtime(
        store,
        Arc::new(KeyringSecretStore::new("language-asist-learn")),
        sink,
        Arc::new(DockerRuntime::connect()),
        paths,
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
    let sink = Arc::new(TauriSink::default());
    let app = open_app(sink.clone()).unwrap_or_else(|err| fail_startup(&err));
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(app)
        .setup(move |tauri_app| {
            sink.set_handle(tauri_app.handle().clone());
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
            commands::add_repo,
            commands::list_repos,
            commands::get_repo,
            commands::remove_repo,
            commands::grant_repo_permission,
            commands::revoke_repo_permission,
            commands::set_repo_exclusions,
            commands::repo_reads,
            commands::default_exclusions,
            commands::list_technologies,
            commands::add_keyword,
            commands::set_technology_status,
            commands::start_detection,
            commands::start_learning,
            commands::list_learnings,
            commands::get_learning,
            commands::delete_learning,
            commands::set_section_done,
            commands::move_section,
            commands::remove_section,
            commands::regenerate_plan,
            commands::reexplore_learning,
            commands::start_section,
            commands::list_operations,
            commands::cancel_operation,
            commands::pick_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error al arrancar la aplicación Tauri");
}
