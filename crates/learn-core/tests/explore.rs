mod common;

use std::fs;
use std::path::Path;
use std::sync::Mutex;

use common::{ScriptedToolProvider, TURN_USAGE, call, calls, text, with_usage};
use learn_core::ai::{AgentMessage, AiError, ToolRequest, ToolResult, Usage};
use learn_core::explore::{
    ExploreError, ExploreErrorKind, ExploreLimits, ExploreOutcome, ExploreProgress, explore,
    tool_specs,
};
use learn_core::repo_fs::RepoFs;
use learn_core::settings::ProviderKind;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio_util::sync::CancellationToken;

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn repo() -> (TempDir, RepoFs) {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "src/main.rs", "fn main() {\n    hola();\n}\n");
    write(tmp.path(), "src/lib.rs", "pub fn hola() {}\n");
    write(tmp.path(), "README.md", "# Repo\n");
    write(tmp.path(), ".env", "TOKEN=SECRETO\n");
    let fs = RepoFs::new(tmp.path(), &[]).unwrap();
    (tmp, fs)
}

fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {"technologies": {"type": "array", "items": {"type": "string"}}},
        "required": ["technologies"]
    })
}

fn limits() -> ExploreLimits {
    ExploreLimits::for_provider(ProviderKind::Anthropic)
}

/// Corre la exploración y devuelve el resultado y los avisos de progreso.
async fn run(
    provider: &ScriptedToolProvider,
    fs: &RepoFs,
    limits: ExploreLimits,
) -> (Result<ExploreOutcome, ExploreError>, Vec<ExploreProgress>) {
    let progress = Mutex::new(Vec::new());
    let on_progress = |p: ExploreProgress| progress.lock().unwrap().push(p);
    let result = explore(
        provider,
        fs,
        "modelo",
        "sistema",
        "detecta tecnologías",
        schema(),
        limits,
        &CancellationToken::new(),
        &on_progress,
    )
    .await;
    (result, progress.into_inner().unwrap())
}

/// El motivo del fallo de una exploración, si falló.
fn kind_of(result: &Result<ExploreOutcome, ExploreError>) -> Option<&ExploreErrorKind> {
    result.as_ref().err().map(|err| &err.kind)
}

fn tool_names(req: &ToolRequest) -> Vec<&str> {
    req.tools.iter().map(|t| t.name.as_str()).collect()
}

const ALL_TOOLS: [&str; 4] = ["list_dir", "read_file", "search", "finish"];

/// Si el último mensaje de una petición es el aviso de tope.
fn ends_with_limit_notice(req: &ToolRequest) -> bool {
    matches!(req.messages.last(), Some(AgentMessage::User(m)) if m.contains("limit has been reached"))
}

/// Los resultados de herramientas del último mensaje `ToolResults` de una
/// petición.
fn last_results(req: &ToolRequest) -> &[ToolResult] {
    req.messages
        .iter()
        .rev()
        .find_map(|m| match m {
            AgentMessage::ToolResults(results) => Some(results.as_slice()),
            _ => None,
        })
        .expect("sin ToolResults")
}

/// Como [`calls`], con identificadores generados.
fn owned_calls(list: &[(String, &str, Value)]) -> Result<learn_core::ai::ToolResponse, AiError> {
    let borrowed: Vec<(&str, &str, Value)> = list
        .iter()
        .map(|(id, name, input)| (id.as_str(), *name, input.clone()))
        .collect();
    calls(&borrowed)
}

fn finish(id: &str) -> Result<learn_core::ai::ToolResponse, AiError> {
    call(id, "finish", json!({"technologies": ["rust"]}))
}

#[tokio::test]
async fn happy_path_reads_then_finishes() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("c1", "list_dir", json!({"path": "src"})),
        call("c2", "read_file", json!({"path": "src/main.rs"})),
        finish("c3"),
    ]);
    let (result, progress) = run(&provider, &fs, limits()).await;
    let outcome = result.unwrap();
    assert_eq!(outcome.result, json!({"technologies": ["rust"]}));
    assert_eq!(outcome.files_read, ["src/main.rs"]);
    assert_eq!(
        outcome.usage,
        Usage {
            input_tokens: 300,
            cached_input_tokens: 0,
            output_tokens: 30,
        }
    );
    let steps: Vec<u32> = progress.iter().map(|p| p.steps).collect();
    assert_eq!(steps, [1, 2]);
    assert_eq!(progress[0].activity.as_deref(), Some("list_dir src"));
    assert_eq!(
        progress[1].activity.as_deref(),
        Some("read_file src/main.rs")
    );
    assert_eq!(progress[0].bytes_read, 0);
    assert!(progress[1].bytes_read > 0);
    assert_eq!(progress[1].max_steps, 30);
    assert_eq!(progress[1].max_bytes, 200 * 1024);

    let requests = provider.requests();
    assert_eq!(requests.len(), 3);
    let first = &requests[0];
    assert_eq!(first.model, "modelo");
    assert_eq!(first.system.as_deref(), Some("sistema"));
    assert_eq!(
        first.messages,
        [AgentMessage::User("detecta tecnologías".into())]
    );
    assert_eq!(first.max_tokens, Some(16_000));
    assert_eq!(first.context_tokens, None);
    assert_eq!(
        tool_names(first),
        ["list_dir", "read_file", "search", "finish"]
    );
    // El historial crece sin reescribirse: cada petición empieza con la
    // anterior.
    assert!(requests[2].messages.starts_with(&requests[1].messages));
    let read = &last_results(&requests[2])[0];
    assert_eq!(read.call_id, "c2");
    assert_eq!(read.name, "read_file");
    assert!(!read.is_error);
    let content: Value = serde_json::from_str(&read.content).unwrap();
    assert_eq!(content["path"], "src/main.rs");
    assert!(content["text"].as_str().unwrap().contains("hola();"));
    // JSON compacto.
    assert!(!read.content.contains('\n'));
    assert!(!read.content.contains("\": "));
}

#[test]
fn tool_specs_offer_four_tools_with_finish_schema() {
    let specs = tool_specs(&schema());
    let names: Vec<&str> = specs.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["list_dir", "read_file", "search", "finish"]);
    assert_eq!(specs[3].input_schema, schema());
    assert_eq!(specs[1].input_schema["required"], json!(["path"]));
    assert_eq!(specs[2].input_schema["required"], json!(["pattern"]));
    for spec in &specs {
        assert!(!spec.description.is_empty());
    }
}

#[tokio::test]
async fn tool_results_keep_order_and_ids() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        calls(&[
            ("a", "read_file", json!({"path": "README.md"})),
            ("b", "list_dir", json!({})),
        ]),
        finish("c"),
    ]);
    let (result, progress) = run(&provider, &fs, limits()).await;
    result.unwrap();
    assert_eq!(progress.len(), 2);
    assert_eq!(progress[1].activity.as_deref(), Some("list_dir ."));
    let requests = provider.requests();
    let second = &requests[1];
    // Usuario, asistente, resultados.
    assert_eq!(second.messages.len(), 3);
    let results = last_results(second);
    let ids: Vec<&str> = results.iter().map(|r| r.call_id.as_str()).collect();
    assert_eq!(ids, ["a", "b"]);
    assert!(results.iter().all(|r| !r.is_error));
    // Sin `path`, `list_dir` lista la raíz.
    let listing: Value = serde_json::from_str(&results[1].content).unwrap();
    let names: Vec<&str> = listing["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"README.md"));
}

#[tokio::test]
async fn finish_wins_over_other_calls_in_same_turn() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![calls(&[
        ("a", "read_file", json!({"path": "README.md"})),
        ("b", "finish", json!({"technologies": []})),
    ])]);
    let (result, progress) = run(&provider, &fs, limits()).await;
    let outcome = result.unwrap();
    assert_eq!(outcome.result, json!({"technologies": []}));
    assert!(outcome.files_read.is_empty());
    assert!(progress.is_empty());
}

#[tokio::test]
async fn finish_with_non_object_input_is_an_error_result() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![call("a", "finish", json!("rust")), finish("b")]);
    let (result, progress) = run(&provider, &fs, limits()).await;
    assert_eq!(result.unwrap().result, json!({"technologies": ["rust"]}));
    assert_eq!(progress.len(), 1);
    let results = last_results(&provider.requests()[1]).to_vec();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].call_id, "a");
    assert!(results[0].is_error);
}

#[tokio::test]
async fn finish_with_invalid_arguments_is_not_a_result() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "finish", json!({"_invalid_arguments": "{"})),
        finish("b"),
    ]);
    let (result, progress) = run(&provider, &fs, limits()).await;
    assert_eq!(result.unwrap().result, json!({"technologies": ["rust"]}));
    assert_eq!(progress.len(), 1);
    let results = last_results(&provider.requests()[1]).to_vec();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].call_id, "a");
    assert!(results[0].is_error);
}

#[tokio::test]
async fn empty_turn_after_tools_is_not_kept_in_history() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "list_dir", json!({})),
        text(""),
        finish("b"),
    ]);
    let (result, _) = run(&provider, &fs, limits()).await;
    result.unwrap();
    let requests = provider.requests();
    let third = &requests[2];
    // Usuario, asistente, resultados y el aviso: sin el turno vacío.
    assert_eq!(third.messages.len(), 4);
    assert!(matches!(third.messages[3], AgentMessage::User(_)));
    assert!(!third.messages.iter().any(|m| matches!(
        m,
        AgentMessage::Assistant { text, tool_calls, .. } if text.is_empty() && tool_calls.is_empty()
    )));

    let provider =
        ScriptedToolProvider::new(vec![call("a", "list_dir", json!({})), text(""), text("  ")]);
    let (result, _) = run(&provider, &fs, limits()).await;
    assert!(matches!(kind_of(&result), Some(ExploreErrorKind::NoResult)));
}

#[tokio::test]
async fn text_and_calls_in_one_turn_runs_the_calls() {
    let (_tmp, fs) = repo();
    let mut turn = call("a", "read_file", json!({"path": "README.md"})).unwrap();
    turn.text = "Voy a mirar el README. {\"technologies\": []}".into();
    let provider = ScriptedToolProvider::new(vec![Ok(turn), finish("b")]);
    let (result, _) = run(&provider, &fs, limits()).await;
    let outcome = result.unwrap();
    assert_eq!(outcome.result, json!({"technologies": ["rust"]}));
    assert_eq!(outcome.files_read, ["README.md"]);
}

// ---- Review Focus 3 ----

#[tokio::test]
async fn text_only_first_turn_is_nudged_to_use_tools() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        text("Primero miraré el repo."),
        call("a", "list_dir", json!({})),
        finish("b"),
    ]);
    let (result, progress) = run(&provider, &fs, limits()).await;
    assert_eq!(result.unwrap().result, json!({"technologies": ["rust"]}));
    assert_eq!(progress.len(), 1);
    let requests = provider.requests();
    let second = &requests[1];
    assert_eq!(second.messages.len(), 3);
    assert!(matches!(second.messages[1], AgentMessage::Assistant { .. }));
    match &second.messages[2] {
        AgentMessage::User(nudge) => {
            assert!(nudge.contains("use the tools"), "{nudge}");
            assert!(nudge.contains("`finish`"), "{nudge}");
        }
        other => panic!("inesperado: {other:?}"),
    }
}

#[tokio::test]
async fn two_text_only_turns_at_start_are_tools_unsupported() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        text("No puedo usar herramientas."),
        text("De verdad que no."),
    ]);
    let (result, _) = run(&provider, &fs, limits()).await;
    assert!(matches!(
        kind_of(&result),
        Some(ExploreErrorKind::ToolsUnsupported)
    ));
    assert_eq!(result.unwrap_err().usage, TURN_USAGE + TURN_USAGE);
    assert_eq!(provider.requests().len(), 2);
}

#[tokio::test]
async fn plain_json_answer_is_accepted() {
    let (_tmp, fs) = repo();
    let provider =
        ScriptedToolProvider::new(vec![text("```json\n{\"technologies\": [\"rust\"]}\n```")]);
    let (result, _) = run(&provider, &fs, limits()).await;
    let outcome = result.unwrap();
    assert_eq!(outcome.result, json!({"technologies": ["rust"]}));
    assert_eq!(outcome.usage, TURN_USAGE);
}

#[tokio::test]
async fn unknown_tool_returns_error_result_and_continues() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "write_file", json!({"path": "x"})),
        finish("b"),
    ]);
    let (result, progress) = run(&provider, &fs, limits()).await;
    result.unwrap();
    assert_eq!(progress.len(), 1);
    assert_eq!(progress[0].steps, 1);
    let results = last_results(&provider.requests()[1]).to_vec();
    assert!(results[0].is_error);
    assert!(
        results[0].content.contains("write_file"),
        "{}",
        results[0].content
    );
}

#[tokio::test]
async fn invalid_arguments_return_error_result_and_continues() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        calls(&[
            ("a", "read_file", json!({"_invalid_arguments": "{path: "})),
            ("b", "read_file", json!({"path": 7})),
            ("c", "read_file", json!({})),
            (
                "d",
                "read_file",
                json!({"path": "README.md", "start_line": 0}),
            ),
            (
                "e",
                "read_file",
                json!({"path": "README.md", "end_line": "3"}),
            ),
            ("f", "search", json!({"pattern": ["x"]})),
            ("g", "search", json!({"pattern": "x", "path_glob": 3})),
            ("h", "list_dir", json!({"path": false})),
            ("i", "list_dir", json!("src")),
        ]),
        calls(&[
            // Campos de más se ignoran.
            (
                "j",
                "read_file",
                json!({"path": "README.md", "extra": true}),
            ),
            (
                "k",
                "read_file",
                json!({"path": "src/main.rs", "start_line": 2, "end_line": 2}),
            ),
        ]),
        finish("z"),
    ]);
    let (result, progress) = run(&provider, &fs, limits()).await;
    let outcome = result.unwrap();
    assert_eq!(outcome.files_read, ["README.md", "src/main.rs"]);
    assert_eq!(progress.last().unwrap().steps, 11);
    let requests = provider.requests();
    let bad = last_results(&requests[1]);
    assert_eq!(bad.len(), 9);
    assert!(bad.iter().all(|r| r.is_error), "{bad:?}");
    let good = last_results(&requests[2]);
    assert!(good.iter().all(|r| !r.is_error), "{good:?}");
    let slice: Value = serde_json::from_str(&good[1].content).unwrap();
    assert_eq!(slice["text"], "    hola();\n");
}

#[tokio::test]
async fn fs_error_is_returned_to_model() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "read_file", json!({"path": ".env"})),
        finish("b"),
    ]);
    let (result, _) = run(&provider, &fs, limits()).await;
    let outcome = result.unwrap();
    assert!(outcome.files_read.is_empty());
    let results = last_results(&provider.requests()[1]).to_vec();
    assert!(results[0].is_error);
    assert!(
        results[0].content.contains("Excluded"),
        "{}",
        results[0].content
    );
    assert!(!results[0].content.contains("SECRETO"));
}

// ---- Review Focus 4 ----

#[tokio::test]
async fn step_cap_asks_for_finish_keeping_the_tools() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "list_dir", json!({})),
        call("b", "read_file", json!({"path": "README.md"})),
        finish("c"),
    ]);
    let limits = ExploreLimits {
        max_steps: 2,
        ..limits()
    };
    let (result, _) = run(&provider, &fs, limits).await;
    result.unwrap();
    let requests = provider.requests();
    assert_eq!(tool_names(&requests[1]).len(), 4);
    assert!(!ends_with_limit_notice(&requests[1]));
    let third = &requests[2];
    assert_eq!(tool_names(third), ALL_TOOLS);
    assert!(ends_with_limit_notice(third));
    // Los resultados y luego el aviso al usuario.
    let n = third.messages.len();
    assert!(matches!(
        third.messages[n - 2],
        AgentMessage::ToolResults(_)
    ));
    assert!(matches!(third.messages[n - 1], AgentMessage::User(_)));
}

#[tokio::test]
async fn turn_over_step_budget_runs_calls_up_to_the_cap() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        calls(&[
            ("a", "list_dir", json!({})),
            ("b", "list_dir", json!({"path": "src"})),
            ("c", "read_file", json!({"path": "README.md"})),
        ]),
        finish("d"),
    ]);
    let limits = ExploreLimits {
        max_steps: 2,
        ..limits()
    };
    let (result, progress) = run(&provider, &fs, limits).await;
    result.unwrap();
    assert_eq!(progress.last().unwrap().steps, 2);
    let requests = provider.requests();
    let results = last_results(&requests[1]);
    assert_eq!(results.len(), 3);
    assert!(!results[0].is_error && !results[1].is_error);
    assert!(results[2].is_error);
    assert_eq!(tool_names(&requests[1]), ALL_TOOLS);
    assert!(ends_with_limit_notice(&requests[1]));
}

#[tokio::test]
async fn never_finishing_is_no_result() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "list_dir", json!({})),
        call("b", "list_dir", json!({})),
        text("Sigo pensando."),
    ]);
    let limits = ExploreLimits {
        max_steps: 2,
        ..limits()
    };
    let (result, _) = run(&provider, &fs, limits).await;
    assert!(matches!(kind_of(&result), Some(ExploreErrorKind::NoResult)));
    assert_eq!(result.as_ref().unwrap_err().usage.input_tokens, 300);
    assert_eq!(provider.requests().len(), 3);
}

#[tokio::test]
async fn other_call_after_the_cap_is_answered_then_no_result() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "list_dir", json!({})),
        call("b", "read_file", json!({"path": "README.md"})),
        // Script de más: no debe pedirse.
        finish("c"),
    ]);
    let limits = ExploreLimits {
        max_steps: 1,
        ..limits()
    };
    let progress = Mutex::new(Vec::new());
    let on_progress = |p: ExploreProgress| progress.lock().unwrap().push(p);
    let result = explore(
        &provider,
        &fs,
        "modelo",
        "sistema",
        "tarea",
        schema(),
        limits,
        &CancellationToken::new(),
        &on_progress,
    )
    .await;
    assert!(matches!(kind_of(&result), Some(ExploreErrorKind::NoResult)));
    assert_eq!(provider.requests().len(), 2);
    assert_eq!(provider.remaining(), 1);
    // La llamada de después del tope no se ejecuta: ni paso, ni bytes, ni
    // progreso.
    let progress = progress.into_inner().unwrap();
    assert_eq!(progress.len(), 1);
    assert!(progress.iter().all(|p| p.steps <= p.max_steps));
    assert_eq!(progress[0].bytes_read, 0);
}

#[tokio::test]
async fn capped_request_accepts_plain_json() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "list_dir", json!({})),
        text("{\"technologies\": [\"go\"]}"),
    ]);
    let limits = ExploreLimits {
        max_steps: 1,
        ..limits()
    };
    let (result, _) = run(&provider, &fs, limits).await;
    assert_eq!(result.unwrap().result, json!({"technologies": ["go"]}));
}

#[tokio::test]
async fn byte_cap_forces_finish() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "read_file", json!({"path": "src/main.rs"})),
        finish("b"),
    ]);
    let limits = ExploreLimits {
        max_bytes: 10,
        ..limits()
    };
    let (result, progress) = run(&provider, &fs, limits).await;
    result.unwrap();
    assert!(progress[0].bytes_read >= 10);
    assert!(ends_with_limit_notice(&provider.requests()[1]));
}

#[tokio::test]
async fn list_dir_does_not_count_bytes() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![call("a", "list_dir", json!({})), finish("b")]);
    let limits = ExploreLimits {
        max_bytes: 1,
        ..limits()
    };
    let (result, progress) = run(&provider, &fs, limits).await;
    result.unwrap();
    assert_eq!(progress[0].bytes_read, 0);
    assert!(!ends_with_limit_notice(&provider.requests()[1]));
}

#[tokio::test]
async fn token_cap_forces_finish() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        with_usage(
            call("a", "list_dir", json!({})),
            Usage {
                input_tokens: 350_000,
                cached_input_tokens: 500_000,
                output_tokens: 10,
            },
        ),
        finish("b"),
    ]);
    let (result, _) = run(&provider, &fs, limits()).await;
    let outcome = result.unwrap();
    assert_eq!(outcome.usage.input_tokens, 350_100);
    assert!(ends_with_limit_notice(&provider.requests()[1]));
}

#[tokio::test]
async fn under_token_cap_keeps_all_tools() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        with_usage(
            call("a", "list_dir", json!({})),
            Usage {
                input_tokens: 350_000,
                cached_input_tokens: 400_000,
                output_tokens: 10,
            },
        ),
        finish("b"),
    ]);
    let (result, _) = run(&provider, &fs, limits()).await;
    result.unwrap();
    assert!(!ends_with_limit_notice(&provider.requests()[1]));
}

#[tokio::test]
async fn nudge_once_when_text_after_tools() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "list_dir", json!({})),
        text("Ya lo tengo claro."),
        finish("b"),
    ]);
    let (result, _) = run(&provider, &fs, limits()).await;
    result.unwrap();
    let requests = provider.requests();
    let third = &requests[2];
    assert!(matches!(third.messages.last(), Some(AgentMessage::User(_))));
    assert!(matches!(
        third.messages[third.messages.len() - 2],
        AgentMessage::Assistant { .. }
    ));
    assert_eq!(tool_names(third).len(), 4);

    let provider = ScriptedToolProvider::new(vec![
        call("a", "list_dir", json!({})),
        text("Ya lo tengo claro."),
        text("De verdad."),
    ]);
    let (result, _) = run(&provider, &fs, limits()).await;
    assert!(matches!(kind_of(&result), Some(ExploreErrorKind::NoResult)));
}

#[tokio::test]
async fn token_cap_after_text_turn_forces_finish() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "list_dir", json!({})),
        with_usage(
            text("Ya lo tengo claro."),
            Usage {
                input_tokens: 400_000,
                cached_input_tokens: 0,
                output_tokens: 10,
            },
        ),
        finish("b"),
    ]);
    let (result, _) = run(&provider, &fs, limits()).await;
    result.unwrap();
    let requests = provider.requests();
    assert_eq!(tool_names(&requests[2]), ALL_TOOLS);
    assert!(ends_with_limit_notice(&requests[2]));
}

#[tokio::test]
async fn cancel_before_call_is_cancelled() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![finish("a")]);
    let cancel = CancellationToken::new();
    cancel.cancel();
    let result = explore(
        &provider,
        &fs,
        "modelo",
        "sistema",
        "tarea",
        schema(),
        limits(),
        &cancel,
        &|_| {},
    )
    .await;
    assert!(matches!(
        kind_of(&result),
        Some(ExploreErrorKind::Cancelled)
    ));
    assert_eq!(result.unwrap_err().usage, Usage::default());
    assert!(provider.requests().is_empty());
}

#[tokio::test]
async fn cancel_between_tools_is_cancelled() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        calls(&[("a", "list_dir", json!({})), ("b", "list_dir", json!({}))]),
        finish("c"),
    ]);
    let cancel = CancellationToken::new();
    let seen = Mutex::new(0);
    let on_progress = |_: ExploreProgress| {
        *seen.lock().unwrap() += 1;
        cancel.cancel();
    };
    let result = explore(
        &provider,
        &fs,
        "modelo",
        "sistema",
        "tarea",
        schema(),
        limits(),
        &cancel,
        &on_progress,
    )
    .await;
    assert!(matches!(
        kind_of(&result),
        Some(ExploreErrorKind::Cancelled)
    ));
    // El uso del turno ya recibido viaja con el error.
    assert_eq!(result.unwrap_err().usage, TURN_USAGE);
    assert_eq!(*seen.lock().unwrap(), 1);
    assert_eq!(provider.requests().len(), 1);
}

#[tokio::test]
async fn provider_tools_unsupported_maps_to_explore_error() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![Err(AiError::ToolsUnsupported)]);
    let (result, _) = run(&provider, &fs, limits()).await;
    assert!(matches!(
        kind_of(&result),
        Some(ExploreErrorKind::ToolsUnsupported)
    ));
}

#[tokio::test]
async fn provider_error_is_ai() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "list_dir", json!({})),
        Err(AiError::Timeout),
    ]);
    let (result, _) = run(&provider, &fs, limits()).await;
    assert!(matches!(
        kind_of(&result),
        Some(ExploreErrorKind::Ai(AiError::Timeout))
    ));
    assert_eq!(result.unwrap_err().usage, TURN_USAGE);
}

#[tokio::test]
async fn search_hits_count_as_files_read() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "search", json!({"pattern": "hola"})),
        call("b", "read_file", json!({"path": "src/lib.rs"})),
        call(
            "c",
            "search",
            json!({"pattern": "Repo", "path_glob": "*.md"}),
        ),
        finish("d"),
    ]);
    let (result, progress) = run(&provider, &fs, limits()).await;
    let outcome = result.unwrap();
    // Sin duplicados, en orden de primera lectura.
    assert_eq!(
        outcome.files_read,
        ["src/lib.rs", "src/main.rs", "README.md"]
    );
    assert_eq!(progress[0].activity.as_deref(), Some("search \"hola\""));
    assert!(progress[0].bytes_read > 0);
}

#[tokio::test]
async fn long_search_pattern_is_truncated_in_activity() {
    let (_tmp, fs) = repo();
    let pattern = "ñ".repeat(100);
    let provider = ScriptedToolProvider::new(vec![
        call("a", "search", json!({"pattern": pattern})),
        finish("b"),
    ]);
    let (result, progress) = run(&provider, &fs, limits()).await;
    result.unwrap();
    let expected = format!("search \"{}\"", "ñ".repeat(60));
    assert_eq!(progress[0].activity.as_deref(), Some(expected.as_str()));
}

#[test]
fn ollama_limits() {
    let ollama = ExploreLimits::for_provider(ProviderKind::Ollama);
    assert_eq!(ollama.max_steps, 15);
    assert_eq!(ollama.max_bytes, 60 * 1024);
    assert_eq!(ollama.max_input_tokens, 400_000);
    assert_eq!(ollama.context_tokens, Some(32_768));
    for kind in [ProviderKind::Anthropic, ProviderKind::OpenAi] {
        let limits = ExploreLimits::for_provider(kind);
        assert_eq!(limits.max_steps, 30);
        assert_eq!(limits.max_bytes, 200 * 1024);
        assert_eq!(limits.max_input_tokens, 400_000);
        assert_eq!(limits.context_tokens, None);
    }
}

#[tokio::test]
async fn ollama_context_tokens_reach_the_request() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::with_kind(ProviderKind::Ollama, vec![finish("a")]);
    let (result, _) = run(
        &provider,
        &fs,
        ExploreLimits::for_provider(ProviderKind::Ollama),
    )
    .await;
    result.unwrap();
    assert_eq!(provider.requests()[0].context_tokens, Some(32_768));
}

#[test]
fn progress_serializes_camel_case() {
    let json = serde_json::to_value(ExploreProgress {
        steps: 1,
        max_steps: 30,
        bytes_read: 5,
        max_bytes: 10,
        activity: Some("list_dir .".into()),
    })
    .unwrap();
    assert_eq!(
        json,
        json!({"steps": 1, "maxSteps": 30, "bytesRead": 5, "maxBytes": 10, "activity": "list_dir ."})
    );
}

/// Las herramientas y el sistema de una petición, serializados.
fn tools_and_system(req: &ToolRequest) -> Value {
    let tools: Vec<Value> = req
        .tools
        .iter()
        .map(|t| json!({"name": t.name, "description": t.description, "input_schema": t.input_schema}))
        .collect();
    json!({"tools": tools, "system": req.system})
}

#[tokio::test]
async fn tools_and_system_never_change_during_a_capped_run() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        call("a", "list_dir", json!({})),
        call("b", "read_file", json!({"path": "README.md"})),
        // Ya con el tope: se responde con error sin ejecutarla.
        call("c", "read_file", json!({"path": "src/main.rs"})),
    ]);
    let limits = ExploreLimits {
        max_steps: 2,
        ..limits()
    };
    let (result, progress) = run(&provider, &fs, limits).await;
    assert!(matches!(kind_of(&result), Some(ExploreErrorKind::NoResult)));
    assert_eq!(progress.len(), 2);
    let requests = provider.requests();
    assert_eq!(requests.len(), 3);
    let first = tools_and_system(&requests[0]);
    for req in &requests {
        assert_eq!(tools_and_system(req), first);
    }
    assert_eq!(tool_names(&requests[2]), ALL_TOOLS);
    assert!(ends_with_limit_notice(&requests[2]));
}

#[tokio::test]
async fn parallel_calls_stop_at_the_step_cap() {
    let (_tmp, fs) = repo();
    let first: Vec<(String, &str, Value)> = (0..29)
        .map(|i| (format!("l{i}"), "list_dir", json!({})))
        .collect();
    let second: Vec<(String, &str, Value)> = (0..40)
        .map(|i| (format!("r{i}"), "read_file", json!({"path": "README.md"})))
        .collect();
    let provider =
        ScriptedToolProvider::new(vec![owned_calls(&first), owned_calls(&second), finish("z")]);
    let (result, progress) = run(&provider, &fs, limits()).await;
    let outcome = result.unwrap();
    assert_eq!(outcome.files_read, ["README.md"]);
    assert_eq!(progress.len(), 30);
    assert!(progress.iter().all(|p| p.steps <= p.max_steps));
    assert_eq!(progress.last().unwrap().steps, 30);
    let requests = provider.requests();
    let results = last_results(&requests[2]);
    assert_eq!(results.len(), 40);
    let ids: Vec<String> = results.iter().map(|r| r.call_id.clone()).collect();
    let expected: Vec<String> = (0..40).map(|i| format!("r{i}")).collect();
    assert_eq!(ids, expected);
    assert!(!results[0].is_error);
    for skipped in &results[1..] {
        assert!(skipped.is_error);
        assert_eq!(skipped.content, "limit reached; call `finish` now");
    }
    assert!(ends_with_limit_notice(&requests[2]));
}

#[tokio::test]
async fn parallel_calls_stop_at_the_byte_cap() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        calls(&[
            ("a", "read_file", json!({"path": "src/main.rs"})),
            ("b", "read_file", json!({"path": "src/lib.rs"})),
            ("c", "search", json!({"pattern": "hola"})),
        ]),
        finish("z"),
    ]);
    let limits = ExploreLimits {
        max_bytes: 10,
        ..limits()
    };
    let (result, progress) = run(&provider, &fs, limits).await;
    let outcome = result.unwrap();
    assert_eq!(outcome.files_read, ["src/main.rs"]);
    assert_eq!(progress.len(), 1);
    let results = last_results(&provider.requests()[1]).to_vec();
    assert_eq!(results.len(), 3);
    assert!(!results[0].is_error);
    // Se pasa del tope como mucho en un resultado.
    assert_eq!(progress[0].bytes_read, results[0].content.len() as u64);
    assert!(results[1].is_error && results[2].is_error);
}

/// Proveedor cuyo turno con herramientas no termina nunca.
struct HangingProvider;

#[async_trait::async_trait]
impl learn_core::ai::AiProvider for HangingProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Anthropic
    }

    async fn list_models(&self) -> Result<Vec<learn_core::ai::ModelInfo>, AiError> {
        unimplemented!()
    }

    async fn complete(
        &self,
        _req: learn_core::ai::ChatRequest,
    ) -> Result<learn_core::ai::ChatResponse, AiError> {
        unimplemented!()
    }

    async fn stream(
        &self,
        _req: learn_core::ai::ChatRequest,
    ) -> Result<
        futures::stream::BoxStream<'static, Result<learn_core::ai::StreamEvent, AiError>>,
        AiError,
    > {
        unimplemented!()
    }

    async fn complete_with_tools(
        &self,
        _req: ToolRequest,
    ) -> Result<learn_core::ai::ToolResponse, AiError> {
        std::future::pending().await
    }
}

#[tokio::test]
async fn cancel_interrupts_a_model_turn_in_flight() {
    let (_tmp, fs) = repo();
    let cancel = CancellationToken::new();
    let canceller = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        canceller.cancel();
    });
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        explore(
            &HangingProvider,
            &fs,
            "modelo",
            "sistema",
            "tarea",
            schema(),
            limits(),
            &cancel,
            &|_| {},
        ),
    )
    .await
    .expect("la exploración no atendió la cancelación");
    assert!(matches!(
        kind_of(&result),
        Some(ExploreErrorKind::Cancelled)
    ));
}

/// Marca un turno preparado como cortado por el tope de salida.
fn truncated(
    turn: Result<learn_core::ai::ToolResponse, AiError>,
) -> Result<learn_core::ai::ToolResponse, AiError> {
    turn.map(|mut resp| {
        resp.truncated = true;
        resp
    })
}

#[tokio::test]
async fn truncated_turn_calls_are_not_run_and_ask_to_retry() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        truncated(calls(&[
            ("a", "read_file", json!({"path": "README.md"})),
            ("b", "finish", json!({"technologies": ["corte"]})),
        ])),
        finish("c"),
    ]);
    let (result, progress) = run(&provider, &fs, limits()).await;
    let outcome = result.unwrap();
    // El `finish` cortado no vale: vale el del turno siguiente.
    assert_eq!(outcome.result, json!({"technologies": ["rust"]}));
    assert!(outcome.files_read.is_empty());
    assert!(progress.is_empty());
    let requests = provider.requests();
    let results = last_results(&requests[1]);
    assert_eq!(results.len(), 2);
    for result in results {
        assert!(result.is_error);
        assert!(result.content.contains("cut off"), "{}", result.content);
    }
}

/// Un turno cortado y sin uso, como el de un servidor que no informa de él.
fn truncated_without_usage(
    turn: Result<learn_core::ai::ToolResponse, AiError>,
) -> Result<learn_core::ai::ToolResponse, AiError> {
    with_usage(truncated(turn), Usage::default())
}

#[tokio::test]
async fn always_truncated_turns_end_after_three() {
    let (_tmp, fs) = repo();
    let turn = || truncated_without_usage(call("a", "read_file", json!({"path": "README.md"})));
    let provider = ScriptedToolProvider::new(vec![turn(), turn(), turn(), turn()]);
    let (result, progress) = run(&provider, &fs, limits()).await;
    assert!(matches!(kind_of(&result), Some(ExploreErrorKind::NoResult)));
    assert_eq!(result.unwrap_err().usage, Usage::default());
    assert_eq!(provider.requests().len(), 3);
    assert_eq!(provider.remaining(), 1);
    assert!(progress.is_empty());
}

#[tokio::test]
async fn truncated_count_resets_after_a_complete_turn() {
    let (_tmp, fs) = repo();
    let cut = || truncated_without_usage(call("a", "read_file", json!({"path": "README.md"})));
    let provider = ScriptedToolProvider::new(vec![
        cut(),
        cut(),
        call("b", "list_dir", json!({})),
        cut(),
        cut(),
        finish("c"),
    ]);
    let (result, _) = run(&provider, &fs, limits()).await;
    assert_eq!(result.unwrap().result, json!({"technologies": ["rust"]}));
    assert_eq!(provider.requests().len(), 6);
}

#[tokio::test]
async fn truncated_text_first_turns_are_not_tools_unsupported() {
    let (_tmp, fs) = repo();
    let provider = ScriptedToolProvider::new(vec![
        truncated(text("Una explicación muy larga que se corta")),
        truncated(text("Otra explicación larga que también se")),
        call("a", "list_dir", json!({})),
        finish("b"),
    ]);
    let (result, _) = run(&provider, &fs, limits()).await;
    assert_eq!(result.unwrap().result, json!({"technologies": ["rust"]}));
    let requests = provider.requests();
    match requests[1].messages.last() {
        Some(AgentMessage::User(m)) => {
            assert!(m.contains("cut off") && m.contains("tools"), "{m}")
        }
        other => panic!("inesperado: {other:?}"),
    }

    // Tras un texto cortado, el recordatorio de usar herramientas sigue
    // disponible: hacen falta dos turnos de texto completos.
    let provider = ScriptedToolProvider::new(vec![
        truncated(text("Larga y cortada")),
        text("No puedo usar herramientas."),
        text("De verdad que no."),
    ]);
    let (result, _) = run(&provider, &fs, limits()).await;
    assert!(matches!(
        kind_of(&result),
        Some(ExploreErrorKind::ToolsUnsupported)
    ));
    assert_eq!(provider.requests().len(), 3);
}
