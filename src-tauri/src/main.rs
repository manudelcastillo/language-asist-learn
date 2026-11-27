// Evita la consola extra en Windows en release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// El núcleo se conecta a la app en la tarea de comandos Tauri.
use learn_core as _;

fn main() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error al arrancar la aplicación Tauri");
}
