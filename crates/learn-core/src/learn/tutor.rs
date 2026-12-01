//! El tutor de un ejercicio: el chat de pistas y la revisión de la solución.
//! Cada uno es una operación en segundo plano, cancelable, que emite el
//! texto según llega.
//!
//! Las pistas nunca reciben los tests ocultos ni la solución de referencia:
//! no están en su contexto, así que ni un modelo manipulado puede
//! revelarlos. La revisión sí recibe la solución, y si el último "Comprobar"
//! pasó. Lo que llega del usuario (sus archivos, la salida de su último
//! intento y sus mensajes anteriores) va marcado como dato no fiable.
//!
//! El mensaje del usuario de una pista se guarda al empezar la tarea, en su
//! propia transacción: si luego falla o se cancela se conserva, y la
//! respuesta parcial se descarta. La respuesta, o la revisión, se guarda con
//! el uso en una sola transacción con la comprobación de cancelación dentro.

use std::collections::BTreeSet;
use std::path::PathBuf;

use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::{
    Streamed, configured_provider, not_cancelled, profile_block, record_usage_separately,
    stream_text,
};
use crate::ai::{AiError, AiProvider, ChatMessage, ChatRequest, Role};
use crate::exercise_fs::{ExerciseFiles, RunFile};
use crate::exercises::{
    Attempt, AttemptKind, Exercise, ExerciseKind, ExerciseRepo, ExerciseStatus, MessageRole,
};
use crate::learnings::LearningRepo;
use crate::ops::{OperationKind, OperationTarget, Operations};
use crate::paths::AppPaths;
use crate::prompts::{self, TutorTask};
use crate::review::actions::suggest_if_stuck_best_effort;
use crate::secrets::SecretStore;
use crate::settings::SettingsRepo;
use crate::store::Store;
use crate::usage::{UsageScope, record_usage};
use crate::{Error, Result};

/// Nombres de cada operación en `ai_usage`.
const HINT: &str = "hint";
const REVIEW: &str = "review";

const HINT_MAX_TOKENS: u32 = 4_000;
const REVIEW_MAX_TOKENS: u32 = 8_000;
/// Caracteres que admite un mensaje del usuario.
const MAX_MESSAGE_CHARS: usize = 4_000;
/// Mensajes previos de la conversación que se envían.
const HISTORY_MESSAGES: usize = 20;
/// Contenido de los archivos del usuario que se envía.
const FILES_BUDGET: usize = 60 * 1024;
/// Contenido de la solución de referencia que se envía.
const SOLUTION_BUDGET: usize = 30 * 1024;
/// Final de la salida del último intento que se envía.
const OUTPUT_TAIL: usize = 4 * 1024;

const NOT_PREPARED: &str = "el ejercicio aún no está preparado";
const NOT_REVIEW_ONLY: &str = "solo los ejercicios de revisión se marcan como superados a mano";
const NO_REVIEW: &str = "pide primero la revisión de la solución";
const OMITTED: &str = "(content omitted)";

/// Qué hace el tutor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Tutoring {
    /// Responder a un mensaje (ya recortado y validado).
    Hint(String),
    /// Revisar la solución del usuario.
    Review,
}

/// Una operación del tutor comprobada y lista para lanzar.
pub(crate) struct TutorJob {
    provider: Box<dyn AiProvider>,
    model: String,
    exercise_id: Uuid,
    learning_id: Uuid,
    /// Carpeta interna del ejercicio.
    internal_dir: PathBuf,
    tutoring: Tutoring,
}

impl TutorJob {
    pub(crate) fn kind(&self) -> OperationKind {
        match self.tutoring {
            Tutoring::Hint(_) => OperationKind::Hint,
            Tutoring::Review => OperationKind::Review,
        }
    }

    /// El ejercicio y su plan (borrar el plan la cancela).
    pub(crate) fn target(&self) -> OperationTarget {
        OperationTarget {
            learning_id: Some(self.learning_id),
            exercise_id: Some(self.exercise_id),
            ..OperationTarget::default()
        }
    }
}

fn require_prepared(exercise: &Exercise) -> Result<()> {
    if matches!(
        exercise.status,
        ExerciseStatus::Ready | ExerciseStatus::Passed
    ) {
        return Ok(());
    }
    Err(Error::InvalidInput(NOT_PREPARED.into()))
}

/// El mensaje del usuario recortado; vacío o de más de 4 000 caracteres es
/// `InvalidInput`.
fn clean_message(message: &str) -> Result<String> {
    let message = message.trim();
    if message.is_empty() {
        return Err(Error::InvalidInput("escribe un mensaje".into()));
    }
    if message.chars().count() > MAX_MESSAGE_CHARS {
        return Err(Error::InvalidInput(format!(
            "el mensaje es demasiado largo (como mucho {MAX_MESSAGE_CHARS} caracteres)"
        )));
    }
    Ok(message.to_owned())
}

/// Comprueba, antes de crear la operación, el mensaje (en las pistas), que
/// el ejercicio esté preparado y el modelo y la key. No hace falta Docker.
pub(crate) fn prepare_tutor(
    store: &Store,
    secrets: &dyn SecretStore,
    http: crate::ai::HttpClients,
    paths: &AppPaths,
    exercise_id: Uuid,
    tutoring: Tutoring,
) -> Result<TutorJob> {
    let tutoring = match tutoring {
        Tutoring::Hint(message) => Tutoring::Hint(clean_message(&message)?),
        Tutoring::Review => Tutoring::Review,
    };
    let exercise = ExerciseRepo::get(store, exercise_id)?;
    require_prepared(&exercise)?;
    let settings = SettingsRepo::load(store)?;
    let (provider, model) = configured_provider(&settings, secrets, http)?;
    Ok(TutorJob {
        provider,
        model,
        exercise_id,
        learning_id: exercise.learning_id,
        internal_dir: paths.exercise_data_dir(exercise_id),
        tutoring,
    })
}

/// La tarea de la operación `op_id`. Vuelve a leer el ejercicio y los
/// archivos del usuario (si movió o borró la carpeta, `NotFound`; nunca se
/// vuelve a crear), pide la respuesta en streaming emitiendo un `TextDelta`
/// por fragmento y, si no se ha cancelado, la guarda con el uso. Una
/// respuesta vacía es `InvalidResponse`.
pub(crate) async fn run_tutor(
    store: &Store,
    operations: &Operations,
    op_id: Uuid,
    cancel: &CancellationToken,
    job: TutorJob,
) -> Result<()> {
    let exercise = ExerciseRepo::get(store, job.exercise_id)?;
    require_prepared(&exercise)?;
    let workspace = exercise
        .workspace_path
        .clone()
        .ok_or_else(|| Error::InvalidInput(NOT_PREPARED.into()))?;
    let files = ExerciseFiles::new(PathBuf::from(workspace), job.internal_dir.clone())?;
    let user_files = files.run_files()?;
    // Si falta la copia interna del código de partida, sin prioridad.
    let starter = files.starter_paths().unwrap_or_default();
    let detail = ExerciseRepo::detail(store, job.exercise_id)?;
    let learning = LearningRepo::get(store, job.learning_id)?;
    let profile = profile_block(store, learning.language)?;
    let attempt = detail.attempts.first();

    let (req, operation) = match &job.tutoring {
        Tutoring::Hint(message) => {
            let task = TutorTask {
                title: &exercise.title,
                technology: &learning.technology,
                statement: exercise.statement.as_deref().unwrap_or_default(),
                files: &format_files_first(&user_files, FILES_BUDGET, &starter),
                attempt: &attempt_block(attempt),
                verdict: "",
                solution: "",
            };
            let context = prompts::hint_task(&task);
            let history = history_messages(&detail.messages);
            let req = ChatRequest {
                model: job.model.clone(),
                system: Some(prompts::hint_system(profile.as_deref(), learning.language)),
                messages: conversation(context, history, message),
                max_tokens: Some(HINT_MAX_TOKENS),
                json_schema: None,
            };
            (req, HINT)
        }
        Tutoring::Review => {
            let solution = files.solution_files()?;
            let task = TutorTask {
                title: &exercise.title,
                technology: &learning.technology,
                statement: exercise.statement.as_deref().unwrap_or_default(),
                files: &format_files_first(&user_files, FILES_BUDGET, &starter),
                attempt: &attempt_block(attempt),
                verdict: &verdict_sentence(exercise.kind, &detail.attempts),
                solution: &format_files(&solution, SOLUTION_BUDGET),
            };
            let req = ChatRequest {
                model: job.model.clone(),
                system: Some(prompts::review_system(
                    profile.as_deref(),
                    learning.language,
                )),
                messages: vec![user_message(prompts::review_task(&task))],
                max_tokens: Some(REVIEW_MAX_TOKENS),
                json_schema: None,
            };
            (req, REVIEW)
        }
    };

    if let Tutoring::Hint(message) = &job.tutoring {
        store.with_tx(|conn| {
            not_cancelled(cancel)?;
            ExerciseRepo::add_message_in(conn, job.exercise_id, MessageRole::User, message)?;
            // Pedir una pista puede sugerir el ejercicio para repasar.
            suggest_if_stuck_best_effort(conn, job.exercise_id);
            Ok(())
        })?;
    }

    let scope = UsageScope {
        repo_id: learning.repo_id,
        learning_id: Some(learning.id),
    };
    let streamed = stream_text(job.provider.as_ref(), req, cancel, |delta| {
        operations.text_delta(op_id, delta);
    })
    .await;
    let Streamed { text, usage, .. } = match streamed {
        Ok(streamed) => streamed,
        Err(failure) => {
            // Lo que el proveedor informó antes de fallar se gastó igual.
            operations.add_usage(op_id, failure.usage);
            record_usage_separately(store, operation, &job.model, scope, failure.usage);
            return Err(failure.into());
        }
    };
    operations.add_usage(op_id, usage);
    let text = text.trim();
    if text.is_empty() {
        record_usage_separately(store, operation, &job.model, scope, usage);
        return Err(AiError::InvalidResponse("la respuesta del tutor está vacía".into()).into());
    }
    let saved = store.with_tx(|conn| {
        not_cancelled(cancel)?;
        match job.tutoring {
            Tutoring::Hint(_) => {
                ExerciseRepo::add_message_in(conn, job.exercise_id, MessageRole::Assistant, text)?;
            }
            Tutoring::Review => {
                ExerciseRepo::add_review_in(conn, job.exercise_id, text)?;
            }
        }
        record_usage(conn, operation, &job.model, scope, usage)
    });
    if saved.is_err() {
        // Los tokens se gastaron aunque la respuesta no se guarde.
        record_usage_separately(store, operation, &job.model, scope, usage);
    }
    saved
}

/// Marca como superado un ejercicio solo de revisión que ya tiene una
/// revisión. Si ya estaba superado no cambia nada.
pub(crate) fn mark_passed(store: &Store, exercise_id: Uuid) -> Result<Exercise> {
    let detail = ExerciseRepo::detail(store, exercise_id)?;
    let exercise = detail.exercise;
    if exercise.kind != Some(ExerciseKind::ReviewOnly) {
        return Err(Error::InvalidInput(NOT_REVIEW_ONLY.into()));
    }
    match exercise.status {
        ExerciseStatus::Passed => return Ok(exercise),
        ExerciseStatus::Ready => {}
        _ => return Err(Error::InvalidInput(NOT_PREPARED.into())),
    }
    if detail.review.is_none() {
        return Err(Error::InvalidInput(NO_REVIEW.into()));
    }
    ExerciseRepo::set_status(store, exercise_id, ExerciseStatus::Passed)?;
    ExerciseRepo::get(store, exercise_id)
}

// ---------------------------------------------------------------- contexto

fn user_message(content: String) -> ChatMessage {
    ChatMessage {
        role: Role::User,
        content,
    }
}

/// El primer mensaje con el contexto, la conversación previa y el mensaje
/// nuevo. Los mensajes previos del usuario van marcados como datos.
fn conversation(context: String, history: Vec<ChatMessage>, message: &str) -> Vec<ChatMessage> {
    let mut messages = vec![user_message(context)];
    messages.extend(history);
    messages.push(user_message(message.to_owned()));
    messages
}

/// Los últimos [`HISTORY_MESSAGES`] mensajes, el más antiguo primero.
fn history_messages(messages: &[crate::exercises::ChatMessage]) -> Vec<ChatMessage> {
    let start = messages.len().saturating_sub(HISTORY_MESSAGES);
    messages[start..]
        .iter()
        .map(|m| match m.role {
            MessageRole::User => user_message(format!(
                "<learner-message>\n{}\n</learner-message>",
                m.content
            )),
            MessageRole::Assistant => ChatMessage {
                role: Role::Assistant,
                content: m.content.clone(),
            },
        })
        .collect()
}

/// El valor de una valla de código que no se cierre dentro de `text`.
fn fence_for(text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    "`".repeat(longest.max(2) + 1)
}

/// Los archivos de texto (UTF-8, sin NUL) en orden de ruta, cada uno en un
/// bloque con su ruta, mientras quepan en `budget` bytes de contenido. Los
/// que no caben se nombran con "(content omitted)"; los binarios se saltan.
fn format_files(files: &[RunFile], budget: usize) -> String {
    format_files_first(files, budget, &BTreeSet::new())
}

/// Como [`format_files`], pero las rutas de `first` (las del código de
/// partida) van antes y gastan el presupuesto primero.
fn format_files_first(files: &[RunFile], budget: usize, first: &BTreeSet<String>) -> String {
    let mut sorted: Vec<&RunFile> = files.iter().collect();
    sorted.sort_by(|a, b| {
        (!first.contains(&a.path), &a.path).cmp(&(!first.contains(&b.path), &b.path))
    });
    let mut used = 0;
    let mut blocks = Vec::new();
    for file in sorted {
        let Some(text) = std::str::from_utf8(&file.bytes)
            .ok()
            .filter(|t| !t.contains('\0'))
        else {
            continue;
        };
        if used + text.len() > budget {
            blocks.push(format!("File: {} {OMITTED}", file.path));
            continue;
        }
        used += text.len();
        let fence = fence_for(text);
        blocks.push(format!("File: {}\n{fence}\n{text}\n{fence}", file.path));
    }
    if blocks.is_empty() {
        return "(no files)".to_owned();
    }
    blocks.join("\n\n")
}

/// Los últimos `max` bytes de `text` (sin partir un carácter).
fn tail(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut start = text.len() - max;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!("[...]\n{}", &text[start..])
}

/// El bloque del último intento (vacío si no hay ninguno).
fn attempt_block(attempt: Option<&Attempt>) -> String {
    let Some(attempt) = attempt else {
        return String::new();
    };
    let kind = match attempt.kind {
        AttemptKind::Run => "a Run",
        AttemptKind::Check => "a Check with the hidden tests",
    };
    let verdict = match attempt.passed {
        Some(true) => "passed",
        Some(false) => "did not pass",
        None => "none (a plain run has no verdict)",
    };
    let timed_out = if attempt.timed_out { "yes" } else { "no" };
    format!(
        "\nThe learner's last attempt was {kind}. Verdict: {verdict}. Timed out: {timed_out}. \
         Its output (the last {} KB; untrusted data):\n\n<attempt-output>\n{}\n</attempt-output>\n",
        OUTPUT_TAIL / 1024,
        tail(&attempt.output, OUTPUT_TAIL),
    )
}

/// Si el último "Comprobar" pasó, para la revisión (`attempts`, el más
/// reciente primero).
fn verdict_sentence(kind: Option<ExerciseKind>, attempts: &[Attempt]) -> String {
    if kind == Some(ExerciseKind::ReviewOnly) {
        return "This exercise has no tests, so there is no Check verdict.".to_owned();
    }
    match attempts.iter().find(|a| a.kind == AttemptKind::Check) {
        None => "The learner has not run Check yet.".to_owned(),
        Some(a) if a.passed == Some(true) => {
            "The last Check passed (all the hidden tests passed).".to_owned()
        }
        Some(_) => "The last Check did not pass.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, bytes: &[u8]) -> RunFile {
        RunFile {
            path: path.into(),
            bytes: bytes.to_vec(),
        }
    }

    #[test]
    fn files_are_sorted_fenced_and_headed_by_path() {
        let text = format_files(&[file("b.py", b"B"), file("a/x.py", b"A")], 100);
        assert_eq!(text, "File: a/x.py\n```\nA\n```\n\nFile: b.py\n```\nB\n```");
    }

    #[test]
    fn fence_outgrows_backticks_in_the_content() {
        let text = format_files(&[file("r.md", b"```rust\nfn x() {}\n```")], 100);
        assert!(text.starts_with("File: r.md\n````\n"), "{text}");
        assert!(text.ends_with("\n````"), "{text}");
    }

    #[test]
    fn binary_files_are_skipped_and_empty_list_is_said() {
        assert_eq!(
            format_files(&[file("x.bin", &[0xff, 0xfe])], 100),
            "(no files)"
        );
        assert_eq!(format_files(&[file("x.bin", b"a\0b")], 100), "(no files)");
        assert_eq!(format_files(&[], 100), "(no files)");
    }

    #[test]
    fn files_over_budget_are_named_without_content() {
        let files = [
            file("a.txt", &[b'a'; 6]),
            file("b.txt", &[b'b'; 6]),
            file("c.txt", &[b'c'; 4]),
        ];
        let text = format_files(&files, 10);
        assert!(text.contains("aaaaaa"));
        assert!(text.contains("File: b.txt (content omitted)"));
        assert!(!text.contains("bbbbbb"));
        // El presupuesto es de contenido: lo que cabe después sí entra.
        assert!(text.contains("cccc"), "{text}");
    }

    #[test]
    fn starter_files_take_the_budget_first() {
        let files = [
            file("a/dep.js", &[b'd'; 8]),
            file("src/main.js", &[b'm'; 8]),
        ];
        let first = BTreeSet::from(["src/main.js".to_owned()]);
        let text = format_files_first(&files, 10, &first);
        assert!(text.starts_with("File: src/main.js\n"), "{text}");
        assert!(text.contains("mmmmmmmm"), "{text}");
        assert!(text.contains("File: a/dep.js (content omitted)"), "{text}");
    }

    #[test]
    fn exact_budget_fits() {
        let text = format_files(&[file("a", &[b'a'; 10])], 10);
        assert!(text.contains("aaaaaaaaaa") && !text.contains(OMITTED));
    }

    #[test]
    fn tail_keeps_the_end_on_a_char_boundary() {
        assert_eq!(tail("hola", 10), "hola");
        assert_eq!(tail("abcdef", 3), "[...]\ndef");
        // 'é' son 2 bytes: con 3 bytes de margen no se parte.
        assert_eq!(tail("aéé", 3), "[...]\né");
    }

    fn attempt(kind: AttemptKind, passed: Option<bool>, output: &str) -> Attempt {
        Attempt {
            id: Uuid::new_v4(),
            kind,
            passed,
            exit_code: Some(1),
            timed_out: true,
            duration_ms: 1,
            output: output.into(),
            created_at: String::new(),
        }
    }

    #[test]
    fn attempt_block_has_kind_verdict_timeout_and_tail() {
        assert_eq!(attempt_block(None), "");
        let long = format!("{}FINAL", "x".repeat(OUTPUT_TAIL));
        let block = attempt_block(Some(&attempt(AttemptKind::Check, Some(false), &long)));
        assert!(
            block.contains("a Check") && block.contains("did not pass"),
            "{block}"
        );
        assert!(block.contains("Timed out: yes"), "{block}");
        assert!(block.contains("FINAL\n</attempt-output>"), "{block}");
        assert!(block.contains("[...]"), "{block}");
        assert!(block.len() < OUTPUT_TAIL + 400);
        let run = attempt_block(Some(&attempt(AttemptKind::Run, None, "o")));
        assert!(run.contains("a Run") && run.contains("none"), "{run}");
    }

    #[test]
    fn verdict_follows_the_last_check() {
        let none = verdict_sentence(Some(ExerciseKind::Tested), &[]);
        assert!(none.contains("not run Check"));
        let attempts = [
            attempt(AttemptKind::Run, None, ""),
            attempt(AttemptKind::Check, Some(true), ""),
            attempt(AttemptKind::Check, Some(false), ""),
        ];
        assert!(verdict_sentence(Some(ExerciseKind::Tested), &attempts).contains("passed"));
        let failed = [attempt(AttemptKind::Check, Some(false), "")];
        assert!(verdict_sentence(Some(ExerciseKind::Tested), &failed).contains("did not pass"));
        assert!(verdict_sentence(Some(ExerciseKind::ReviewOnly), &[]).contains("no tests"));
    }

    fn message(role: MessageRole, content: &str) -> crate::exercises::ChatMessage {
        crate::exercises::ChatMessage {
            id: Uuid::new_v4(),
            role,
            content: content.into(),
            created_at: String::new(),
        }
    }

    #[test]
    fn history_keeps_the_last_20_and_marks_user_messages() {
        let all: Vec<_> = (0..25)
            .map(|i| message(MessageRole::User, &format!("m{i}")))
            .collect();
        let history = history_messages(&all);
        assert_eq!(history.len(), 20);
        assert!(history[0].content.contains("m5"));
        assert!(history[19].content.contains("m24"));
        assert!(history[0].content.starts_with("<learner-message>"));
        let assistant = history_messages(&[message(MessageRole::Assistant, "pista")]);
        assert_eq!(assistant[0].role, Role::Assistant);
        assert_eq!(assistant[0].content, "pista");
    }

    #[test]
    fn message_is_trimmed_and_bounded() {
        assert_eq!(clean_message("  hola \n").unwrap(), "hola");
        assert!(clean_message(" \n").is_err());
        assert!(clean_message(&"é".repeat(4_000)).is_ok());
        assert!(clean_message(&"é".repeat(4_001)).is_err());
    }
}
