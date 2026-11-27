//! Validación de la carpeta de trabajo al guardar los ajustes. Va en su
//! propio binario de tests porque cambia `HOME` (a una carpeta temporal,
//! para no tocar nunca la carpeta personal real).

mod common;

use learn_core::Error;
use learn_core::settings::AppSettings;

fn with_workspace(dir: &str) -> AppSettings {
    AppSettings {
        workspace_dir: Some(dir.into()),
        ..AppSettings::default()
    }
}

#[test]
fn workspace_dir_validation() {
    let home = tempfile::tempdir().unwrap();
    let home_path = home.path().canonicalize().unwrap();
    // SAFETY: es el único test de este binario; ningún otro hilo lee el
    // entorno a la vez.
    unsafe { std::env::set_var("HOME", &home_path) };
    let t = common::test_app();
    let app = &t.app;

    let home_str = home_path.to_string_lossy().into_owned();
    let data_dir = t.paths.data_dir.join("ejercicios");
    let refused = [
        "relativa/carpeta".to_owned(),
        "/".to_owned(),
        "~".to_owned(),
        "~/".to_owned(),
        home_str.clone(),
        format!("{home_str}/"),
        format!("{home_str}/a/../"),
        data_dir.to_string_lossy().into_owned(),
        t.paths.data_dir.to_string_lossy().into_owned(),
    ];
    for dir in refused {
        let result = app.save_settings(with_workspace(&dir));
        assert!(
            matches!(&result, Err(Error::InvalidInput(m)) if !m.is_empty()),
            "{dir}: {result:?}"
        );
        assert_eq!(app.settings().unwrap().workspace_dir, None, "{dir}");
    }
    assert!(!data_dir.exists());

    // Una carpeta que no se puede crear (su padre es un archivo).
    let file = t.dir.path().join("archivo");
    std::fs::write(&file, "x").unwrap();
    let below_file = file.join("sub").to_string_lossy().into_owned();
    let result = app.save_settings(with_workspace(&below_file));
    assert!(matches!(result, Err(Error::InvalidInput(_))), "{result:?}");

    // `~/algo` se acepta y se crea.
    app.save_settings(with_workspace("~/estudio/ejercicios"))
        .unwrap();
    assert!(home_path.join("estudio/ejercicios").is_dir());
    assert_eq!(
        app.settings().unwrap().workspace_dir.as_deref(),
        Some("~/estudio/ejercicios")
    );
    assert_eq!(
        app.settings().unwrap().effective_workspace_dir(),
        home_path.join("estudio/ejercicios")
    );

    // Una absoluta que ya existe también vale.
    let absolute = t.dir.path().join("trabajo");
    std::fs::create_dir(&absolute).unwrap();
    app.save_settings(with_workspace(&absolute.to_string_lossy()))
        .unwrap();

    // Guardar otros ajustes con la misma carpeta no la vuelve a validar ni
    // a crear: el usuario pudo borrarla, o guardarse antes una que hoy no
    // valdría.
    let kept = "~/estudio/ejercicios";
    app.save_settings(with_workspace(kept)).unwrap();
    std::fs::remove_dir_all(home_path.join("estudio")).unwrap();
    let mut other = with_workspace(&format!("  {kept} "));
    other.ui_language = learn_core::settings::UiLanguage::En;
    app.save_settings(other).unwrap();
    assert!(!home_path.join("estudio").exists());
    assert_eq!(
        app.settings().unwrap().ui_language,
        learn_core::settings::UiLanguage::En
    );
    let store = learn_core::store::Store::open(&t.paths.db_path).unwrap();
    learn_core::settings::SettingsRepo::save(&store, &with_workspace("relativa")).unwrap();
    app.save_settings(with_workspace("relativa")).unwrap();
    // Cambiarla sí se valida.
    assert!(app.save_settings(with_workspace("otra/relativa")).is_err());

    // En blanco se guarda como `None` (la de por defecto).
    app.save_settings(with_workspace("   ")).unwrap();
    assert_eq!(app.settings().unwrap().workspace_dir, None);
    app.save_settings(AppSettings::default()).unwrap();
    assert_eq!(app.settings().unwrap().workspace_dir, None);
}
