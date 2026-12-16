//! Comandos de Tauri: cada uno delega en la fachada `learn_core::App`.

use learn_core::exercises::{Exercise, ExerciseDetail, ExerciseStatus};
use learn_core::learnings::{Direction, Learning, LearningDetail, StartLearning, StartedLearning};
use learn_core::ops::Operation;
use learn_core::profile::{LearnerProfile, LearnerProfileInput};
use learn_core::repos::{DEFAULT_EXCLUSIONS, FileRead, Repo};
use learn_core::settings::{AiSettings, AppSettings, ProviderKind};
use learn_core::technologies::{TechStatus, Technology};
use learn_core::{App, ConnectionReport, DockerReport, Error, FileContent, FileNode, ImagesUsage};
use learn_core::{CardInput, Concept, Grade, QuizResult, QuizRound, ReviewSummary};
use tauri::State;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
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
    "set_section_code_exercises",
    "move_section",
    "remove_section",
    "regenerate_plan",
    "reexplore_learning",
    "start_section",
    "list_operations",
    "cancel_operation",
    "pick_folder",
    "docker_status",
    "propose_exercises",
    "propose_quiz",
    "quiz_rounds",
    "finish_quiz",
    "start_exercise",
    "get_exercise",
    "exercise_tree",
    "read_exercise_file",
    "write_exercise_file",
    "create_exercise_dir",
    "rename_exercise_entry",
    "delete_exercise_entry",
    "start_run",
    "start_check",
    "start_rebuild",
    "start_hint",
    "start_review",
    "mark_exercise_passed",
    "reveal_solution",
    "reset_exercise",
    "delete_exercise",
    "env_images_usage",
    "remove_env_images",
    "open_exercise_folder",
    "add_section_concepts",
    "add_exercise_concept",
    "accept_concept",
    "dismiss_concept",
    "update_concept",
    "set_concept_cards",
    "delete_concept",
    "restart_concept",
    "grade_concept",
    "begin_practice_review",
    "list_concepts",
    "due_concepts",
    "review_summary",
    "start_concept_cards",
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
pub async fn set_section_code_exercises(
    app: State<'_, App>,
    section_id: Uuid,
    on: bool,
) -> Result<LearningDetail, Error> {
    app.set_section_code_exercises(section_id, on)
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

#[tauri::command]
pub async fn docker_status(app: State<'_, App>) -> Result<DockerReport, Error> {
    Ok(app.docker_status().await)
}

#[tauri::command]
pub async fn propose_exercises(
    app: State<'_, App>,
    section_id: Uuid,
) -> Result<Vec<Exercise>, Error> {
    app.propose_exercises(section_id).await
}

#[tauri::command]
pub async fn propose_quiz(app: State<'_, App>, section_id: Uuid) -> Result<QuizRound, Error> {
    app.propose_quiz(section_id).await
}

#[tauri::command]
pub async fn quiz_rounds(app: State<'_, App>, section_id: Uuid) -> Result<Vec<QuizRound>, Error> {
    app.quiz_rounds(section_id)
}

#[tauri::command]
pub async fn finish_quiz(
    app: State<'_, App>,
    round_id: Uuid,
    answers: Vec<u32>,
) -> Result<QuizResult, Error> {
    app.finish_quiz(round_id, answers)
}

#[tauri::command]
pub async fn start_exercise(app: State<'_, App>, exercise_id: Uuid) -> Result<Uuid, Error> {
    app.start_exercise(exercise_id).await
}

#[tauri::command]
pub async fn get_exercise(app: State<'_, App>, id: Uuid) -> Result<ExerciseDetail, Error> {
    app.exercise(id)
}

#[tauri::command]
pub async fn exercise_tree(app: State<'_, App>, id: Uuid) -> Result<Vec<FileNode>, Error> {
    app.exercise_tree(id)
}

#[tauri::command]
pub async fn read_exercise_file(
    app: State<'_, App>,
    id: Uuid,
    path: String,
) -> Result<FileContent, Error> {
    app.read_exercise_file(id, path)
}

#[tauri::command]
pub async fn write_exercise_file(
    app: State<'_, App>,
    id: Uuid,
    path: String,
    text: String,
) -> Result<FileContent, Error> {
    app.write_exercise_file(id, path, text)
}

#[tauri::command]
pub async fn create_exercise_dir(app: State<'_, App>, id: Uuid, path: String) -> Result<(), Error> {
    app.create_exercise_dir(id, path)
}

#[tauri::command]
pub async fn rename_exercise_entry(
    app: State<'_, App>,
    id: Uuid,
    from: String,
    to: String,
) -> Result<(), Error> {
    app.rename_exercise_entry(id, from, to)
}

#[tauri::command]
pub async fn delete_exercise_entry(
    app: State<'_, App>,
    id: Uuid,
    path: String,
) -> Result<(), Error> {
    app.delete_exercise_entry(id, path)
}

#[tauri::command]
pub async fn start_run(app: State<'_, App>, exercise_id: Uuid) -> Result<Uuid, Error> {
    app.start_run(exercise_id).await
}

#[tauri::command]
pub async fn start_check(app: State<'_, App>, exercise_id: Uuid) -> Result<Uuid, Error> {
    app.start_check(exercise_id).await
}

#[tauri::command]
pub async fn start_rebuild(app: State<'_, App>, exercise_id: Uuid) -> Result<Uuid, Error> {
    app.start_rebuild(exercise_id).await
}

#[tauri::command]
pub async fn start_hint(
    app: State<'_, App>,
    exercise_id: Uuid,
    message: String,
) -> Result<Uuid, Error> {
    app.start_hint(exercise_id, message)
}

#[tauri::command]
pub async fn start_review(app: State<'_, App>, exercise_id: Uuid) -> Result<Uuid, Error> {
    app.start_review(exercise_id)
}

#[tauri::command]
pub async fn mark_exercise_passed(
    app: State<'_, App>,
    exercise_id: Uuid,
) -> Result<Exercise, Error> {
    app.mark_exercise_passed(exercise_id)
}

#[tauri::command]
pub async fn reveal_solution(app: State<'_, App>, exercise_id: Uuid) -> Result<Exercise, Error> {
    app.reveal_solution(exercise_id)
}

#[tauri::command]
pub async fn reset_exercise(
    app: State<'_, App>,
    exercise_id: Uuid,
) -> Result<Option<String>, Error> {
    app.reset_exercise(exercise_id)
}

#[tauri::command]
pub async fn delete_exercise(app: State<'_, App>, exercise_id: Uuid) -> Result<(), Error> {
    app.delete_exercise(exercise_id).await
}

#[tauri::command]
pub async fn env_images_usage(app: State<'_, App>) -> Result<ImagesUsage, Error> {
    Ok(app.env_images_usage().await)
}

#[tauri::command]
pub async fn remove_env_images(app: State<'_, App>) -> Result<u32, Error> {
    app.remove_env_images().await
}

/// La carpeta de trabajo de un ejercicio preparado, tal como la guarda su
/// fila. `InvalidInput` si no está preparado; `NotFound` (con la ruta) si el
/// usuario la movió o la borró: nunca se vuelve a crear.
fn workspace_to_open(exercise: &Exercise) -> Result<std::path::PathBuf, Error> {
    let prepared = matches!(
        exercise.status,
        ExerciseStatus::Ready | ExerciseStatus::Passed
    );
    let workspace = exercise
        .workspace_path
        .as_deref()
        .filter(|_| prepared)
        .ok_or_else(|| Error::InvalidInput("El ejercicio aún no está preparado.".into()))?;
    let path = std::path::PathBuf::from(workspace);
    if !path.is_dir() {
        return Err(Error::NotFound(workspace.to_owned()));
    }
    Ok(path)
}

/// Abre la carpeta de trabajo en el gestor de archivos del sistema. La ruta
/// sale siempre de la fila del ejercicio; la webview no tiene permiso para
/// abrir nada por sí misma.
#[tauri::command]
pub async fn open_exercise_folder(
    app: State<'_, App>,
    handle: tauri::AppHandle,
    exercise_id: Uuid,
) -> Result<(), Error> {
    let path = workspace_to_open(&app.exercise(exercise_id)?.exercise)?;
    handle
        .opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| Error::Io(e.to_string()))
}

/// Mensaje del diálogo bloqueante cuando no se puede abrir el almacén local.
pub fn startup_error_message(err: &Error) -> String {
    format!(
        "No se pudo abrir la base de datos local.\n\n{err}\n\n\
         Cierra otras instancias de la aplicación y revisa los permisos de \
         ~/.local/share/language-asist-learn/."
    )
}

// Repaso espaciado.

/// `async` a propósito: lanza una operación de IA (las tarjetas) y eso solo
/// funciona dentro del runtime de tokio; en un comando síncrono el
/// lanzamiento falla en silencio y los conceptos se quedan sin tarjetas.
#[tauri::command]
pub async fn add_section_concepts(
    app: State<'_, App>,
    section_id: Uuid,
    names: Vec<String>,
    note: Option<String>,
) -> Result<Vec<Concept>, Error> {
    app.add_section_concepts(section_id, names, note)
}

#[tauri::command]
pub async fn add_exercise_concept(
    app: State<'_, App>,
    exercise_id: Uuid,
) -> Result<Concept, Error> {
    app.add_exercise_concept(exercise_id)
}

/// `async` a propósito, igual que `add_section_concepts`: al activar un
/// teórico sin tarjetas lanza su generación, que exige el runtime de tokio.
#[tauri::command]
pub async fn accept_concept(app: State<'_, App>, id: Uuid) -> Result<Concept, Error> {
    app.accept_concept(id)
}

#[tauri::command]
pub async fn dismiss_concept(app: State<'_, App>, id: Uuid) -> Result<Concept, Error> {
    app.dismiss_concept(id)
}

#[tauri::command]
pub async fn update_concept(
    app: State<'_, App>,
    id: Uuid,
    name: String,
    note: Option<String>,
) -> Result<Concept, Error> {
    app.update_concept(id, name, note)
}

#[tauri::command]
pub async fn set_concept_cards(
    app: State<'_, App>,
    id: Uuid,
    cards: Vec<CardInput>,
) -> Result<Concept, Error> {
    app.set_concept_cards(id, cards)
}

#[tauri::command]
pub async fn delete_concept(app: State<'_, App>, id: Uuid) -> Result<(), Error> {
    app.delete_concept(id)
}

#[tauri::command]
pub async fn restart_concept(app: State<'_, App>, id: Uuid) -> Result<Concept, Error> {
    app.restart_concept(id)
}

#[tauri::command]
pub async fn grade_concept(app: State<'_, App>, id: Uuid, grade: Grade) -> Result<Concept, Error> {
    app.grade_concept(id, grade)
}

#[tauri::command]
pub async fn begin_practice_review(app: State<'_, App>, id: Uuid) -> Result<Option<String>, Error> {
    app.begin_practice_review(id)
}

#[tauri::command]
pub async fn list_concepts(app: State<'_, App>) -> Result<Vec<Concept>, Error> {
    app.concepts()
}

#[tauri::command]
pub async fn due_concepts(app: State<'_, App>) -> Result<Vec<Concept>, Error> {
    app.due_concepts()
}

#[tauri::command]
pub async fn review_summary(app: State<'_, App>) -> Result<ReviewSummary, Error> {
    app.review_summary()
}

/// `async` a propósito: lanza una operación de IA y necesita el runtime de
/// tokio (ver `add_section_concepts`).
#[tauri::command]
pub async fn start_concept_cards(app: State<'_, App>, id: Uuid) -> Result<Uuid, Error> {
    app.start_concept_cards(id)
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
                "set_section_code_exercises",
                "move_section",
                "remove_section",
                "regenerate_plan",
                "reexplore_learning",
                "start_section",
                "list_operations",
                "cancel_operation",
                "pick_folder",
                "docker_status",
                "propose_exercises",
                "propose_quiz",
                "quiz_rounds",
                "finish_quiz",
                "start_exercise",
                "get_exercise",
                "exercise_tree",
                "read_exercise_file",
                "write_exercise_file",
                "create_exercise_dir",
                "rename_exercise_entry",
                "delete_exercise_entry",
                "start_run",
                "start_check",
                "start_rebuild",
                "start_hint",
                "start_review",
                "mark_exercise_passed",
                "reveal_solution",
                "reset_exercise",
                "delete_exercise",
                "env_images_usage",
                "remove_env_images",
                "open_exercise_folder",
                "add_section_concepts",
                "add_exercise_concept",
                "accept_concept",
                "dismiss_concept",
                "update_concept",
                "set_concept_cards",
                "delete_concept",
                "restart_concept",
                "grade_concept",
                "begin_practice_review",
                "list_concepts",
                "due_concepts",
                "review_summary",
                "start_concept_cards",
            ]
        );
    }

    fn exercise_row(status: ExerciseStatus, workspace: Option<String>) -> Exercise {
        use learn_core::exercises::Difficulty;
        Exercise {
            id: Uuid::new_v4(),
            learning_id: Uuid::new_v4(),
            section_id: None,
            position: 1,
            title: "t".into(),
            goal: "g".into(),
            difficulty: Difficulty::Easy,
            status,
            kind: None,
            note: None,
            statement: None,
            can_run: false,
            workspace_path: workspace,
            env_ready: false,
            solution_revealed: false,
            updated_at: "2026-01-01T00:00:00Z".into(),
        }
    }

    #[test]
    fn open_folder_rejects_unprepared_exercises() {
        let dir = tempfile::tempdir().unwrap();
        let path = Some(dir.path().to_string_lossy().into_owned());
        for status in [ExerciseStatus::Outlined, ExerciseStatus::Failed] {
            let err = workspace_to_open(&exercise_row(status, path.clone())).unwrap_err();
            assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
        }
        let err = workspace_to_open(&exercise_row(ExerciseStatus::Ready, None)).unwrap_err();
        assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    }

    #[test]
    fn open_folder_needs_the_folder_to_exist() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("movida");
        let row = exercise_row(
            ExerciseStatus::Ready,
            Some(missing.to_string_lossy().into_owned()),
        );
        assert!(matches!(workspace_to_open(&row), Err(Error::NotFound(p)) if p.contains("movida")));

        let row = exercise_row(
            ExerciseStatus::Passed,
            Some(dir.path().to_string_lossy().into_owned()),
        );
        assert_eq!(workspace_to_open(&row).unwrap(), dir.path());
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
        let app = App::with_runtime(
            Store::open(&dir.join("db.sqlite")).unwrap(),
            Arc::new(MemorySecretStore::default()),
            Arc::new(learn_core::ops::NullSink),
            Arc::new(learn_core::runner::FakeRuntime::new()),
            learn_core::paths::AppPaths::at(dir.to_path_buf()),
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
