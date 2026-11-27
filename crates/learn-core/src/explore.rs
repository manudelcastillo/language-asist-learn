//! Bucle de exploración: un modelo recorre un repositorio local con tres
//! herramientas de solo lectura (`list_dir`, `read_file`, `search`) y entrega
//! un resultado estructurado llamando a `finish`.
//!
//! Este módulo no guarda nada: ni las lecturas ni el uso. Los devuelve en
//! [`ExploreOutcome`] (y el uso también en [`ExploreError`]) para que quien
//! lo llame los registre.

use std::collections::HashSet;

use serde::Serialize;
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use crate::ai::json::parse_json_lenient;
use crate::ai::{
    AgentMessage, AiError, AiProvider, ToolCall, ToolRequest, ToolResult, ToolSpec, Usage,
};
use crate::repo_fs::RepoFs;
use crate::settings::ProviderKind;

const LIST_DIR: &str = "list_dir";
const READ_FILE: &str = "read_file";
const SEARCH: &str = "search";
const FINISH: &str = "finish";
/// Marca que ponen los proveedores en la entrada de una llamada cuyos
/// argumentos no eran JSON válido.
const INVALID_ARGUMENTS: &str = "_invalid_arguments";

/// Tope de tokens de salida de cada turno del modelo.
const TURN_MAX_TOKENS: u32 = 16_000;
/// Caracteres del patrón de búsqueda que se muestran en el progreso.
const ACTIVITY_PATTERN_MAX_CHARS: usize = 60;

const INVALID_FINISH: &str =
    "invalid arguments: the input of `finish` must be a JSON object matching its schema";

const TRUNCATED: &str = "your output was cut off by the output token limit, so this call \
     was not run; retry more concisely";
const TRUNCATED_TEXT: &str = "Your answer was cut off by the output token limit. Keep it \
     shorter: use the tools to explore, then call `finish` with a concise answer.";
/// Turnos cortados seguidos tras los que se abandona la exploración.
const MAX_TRUNCATED_IN_A_ROW: u32 = 3;
const LIMIT_REACHED_RESULT: &str = "limit reached; call `finish` now";
const TOOLS_NUDGE: &str = "You have not used any tool yet: use the tools to explore the \
     repository, then call `finish` with your final answer.";
const NUDGE: &str = "You did not call `finish`. Call `finish` now with your final answer.";
const LIMIT_REACHED: &str = "The exploration limit has been reached. Do not request more \
     files: call `finish` now with your final answer based on what you have seen.";

/// Topes de una exploración.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExploreLimits {
    /// Llamadas a herramientas ejecutadas.
    pub max_steps: u32,
    /// Bytes devueltos por `read_file` y `search`.
    pub max_bytes: u64,
    /// Tokens de entrada equivalentes ([`Usage::equivalent_input`]).
    pub max_input_tokens: u64,
    /// Ventana de contexto que se pide al proveedor, si la admite.
    pub context_tokens: Option<u32>,
}

impl ExploreLimits {
    pub fn for_provider(kind: ProviderKind) -> ExploreLimits {
        match kind {
            ProviderKind::Ollama => ExploreLimits {
                max_steps: 15,
                max_bytes: 60 * 1024,
                max_input_tokens: 400_000,
                context_tokens: Some(32_768),
            },
            ProviderKind::Anthropic | ProviderKind::OpenAi => ExploreLimits {
                max_steps: 30,
                max_bytes: 200 * 1024,
                max_input_tokens: 400_000,
                context_tokens: None,
            },
        }
    }
}

/// Avance de una exploración, tras cada herramienta ejecutada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreProgress {
    pub steps: u32,
    pub max_steps: u32,
    pub bytes_read: u64,
    pub max_bytes: u64,
    /// Lo último que se ha hecho, en inglés neutro (`read_file src/main.rs`).
    pub activity: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExploreOutcome {
    /// La entrada de `finish` (o el JSON de la respuesta en texto).
    pub result: Value,
    pub usage: Usage,
    /// Archivos leídos con `read_file` o con coincidencias de `search`, sin
    /// duplicados y en orden de primera lectura.
    pub files_read: Vec<String>,
}

/// Por qué no terminó bien una exploración.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExploreErrorKind {
    #[error("el modelo no admite llamadas a herramientas")]
    ToolsUnsupported,
    #[error("exploración cancelada")]
    Cancelled,
    #[error("el modelo no entregó un resultado")]
    NoResult,
    #[error(transparent)]
    Ai(AiError),
}

impl From<AiError> for ExploreErrorKind {
    fn from(err: AiError) -> Self {
        match err {
            AiError::ToolsUnsupported => ExploreErrorKind::ToolsUnsupported,
            err => ExploreErrorKind::Ai(err),
        }
    }
}

/// Una exploración fallida o cancelada, con el uso gastado hasta entonces
/// (los turnos que llegaron a responder), para que quien la llame lo
/// registre aunque no guarde nada más.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{kind}")]
pub struct ExploreError {
    pub kind: ExploreErrorKind,
    pub usage: Usage,
}

impl ExploreError {
    fn new(kind: impl Into<ExploreErrorKind>, usage: Usage) -> Self {
        ExploreError {
            kind: kind.into(),
            usage,
        }
    }
}

/// Las herramientas que se ofrecen al modelo; `finish` recibe el resultado
/// con el esquema `result_schema`.
pub fn tool_specs(result_schema: &Value) -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: LIST_DIR.into(),
            description: "List the entries of a directory of the repository (at most 500, \
                sorted by name). Excluded entries are marked and cannot be read."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "Directory relative to the repository root; omit or use \".\" for the root."
                    }
                }
            }),
        },
        ToolSpec {
            name: READ_FILE.into(),
            description: "Read a text file of the repository, optionally a range of lines \
                (1-based, inclusive). Returns at most 400 lines or 32 KB per call."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string", "description": "File path relative to the repository root."},
                    "start_line": {"type": "integer", "minimum": 1},
                    "end_line": {"type": "integer", "minimum": 1}
                },
                "required": ["path"]
            }),
        },
        ToolSpec {
            name: SEARCH.into(),
            description: "Search the repository's text files for a regular expression \
                (case-sensitive). Returns at most 50 matching lines."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "pattern": {"type": "string", "description": "Regular expression."},
                    "path_glob": {"type": "string", "description": "Only search files whose path matches this glob, e.g. \"**/*.rs\"."}
                },
                "required": ["pattern"]
            }),
        },
        ToolSpec {
            name: FINISH.into(),
            description: "Deliver the final answer. Call it exactly once, when you are done."
                .into(),
            input_schema: result_schema.clone(),
        },
    ]
}

/// Explora el repositorio con el modelo hasta que llame a `finish`.
#[allow(clippy::too_many_arguments)]
pub async fn explore(
    provider: &dyn AiProvider,
    fs: &RepoFs,
    model: &str,
    system: &str,
    task: &str,
    result_schema: Value,
    limits: ExploreLimits,
    cancel: &CancellationToken,
    on_progress: &(dyn Fn(ExploreProgress) + Send + Sync),
) -> Result<ExploreOutcome, ExploreError> {
    // Las herramientas y el sistema no cambian en toda la exploración: los
    // turnos anteriores se reenvían con su razonamiento, que el proveedor
    // ata a la conversación con sus herramientas, y la caché de prompts
    // depende de ellos. Al llegar a un tope se avisa con un mensaje y se
    // responde con error a lo que no sea `finish`.
    let tools = tool_specs(&result_schema);

    let mut messages = vec![AgentMessage::User(task.to_owned())];
    let mut state = State::default();
    let mut usage = Usage::default();
    let mut nudged = false;
    let mut tools_nudged = false;
    let mut truncated_in_a_row = 0;
    let mut capped = false;

    loop {
        if cancel.is_cancelled() {
            return Err(ExploreError::new(ExploreErrorKind::Cancelled, usage));
        }
        let request = ToolRequest {
            model: model.to_owned(),
            system: Some(system.to_owned()),
            messages: messages.clone(),
            tools: tools.clone(),
            max_tokens: Some(TURN_MAX_TOKENS),
            context_tokens: limits.context_tokens,
        };
        // Cancelar no espera a que termine el turno en curso: soltar la
        // petición cierra la conexión.
        let response = tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(ExploreErrorKind::Cancelled),
            response = provider.complete_with_tools(request) => response.map_err(Into::into),
        };
        let response = response.map_err(|kind| ExploreError::new(kind, usage))?;
        usage = usage + response.usage;
        let truncated = response.truncated;
        let calls = response.tool_calls.clone();
        let text = response.text.clone();
        // Un turno sin texto ni llamadas no se guarda: Anthropic rechaza un
        // mensaje del asistente vacío que no sea el último.
        if !calls.is_empty() || !text.trim().is_empty() {
            messages.push(response.into_message());
        }

        // Un turno cortado por el tope de salida puede traer llamadas
        // incompletas: no se ejecutan (tampoco un `finish`) y se pide
        // repetir. Un texto cortado tampoco cuenta como respuesta ni como
        // señal de que el modelo no sabe usar herramientas. Tras varios
        // cortes seguidos se abandona: sin uso informado, nada más lo para.
        if truncated {
            truncated_in_a_row += 1;
            if calls.is_empty() {
                messages.push(AgentMessage::User(TRUNCATED_TEXT.to_owned()));
            } else {
                let results = calls.iter().map(|c| error_result(c, TRUNCATED)).collect();
                messages.push(AgentMessage::ToolResults(results));
            }
            if capped || truncated_in_a_row >= MAX_TRUNCATED_IN_A_ROW {
                return Err(ExploreError::new(ExploreErrorKind::NoResult, usage));
            }
            if limit_reached(&state, usage, &limits) {
                capped = true;
                messages.push(AgentMessage::User(LIMIT_REACHED.to_owned()));
            }
            continue;
        }
        truncated_in_a_row = 0;

        if let Some(result) = calls.iter().find_map(finish_result) {
            return Ok(state.outcome(result.clone(), usage));
        }

        if calls.is_empty() {
            if let Some(result) = json_object(&text) {
                return Ok(state.outcome(result, usage));
            }
            // Sin ninguna herramienta usada aún: se le recuerda una vez que
            // las use; si vuelve a contestar solo con texto, el modelo no
            // sabe usarlas.
            if state.steps == 0 && !capped {
                if tools_nudged {
                    return Err(ExploreError::new(ExploreErrorKind::ToolsUnsupported, usage));
                }
                tools_nudged = true;
                messages.push(AgentMessage::User(TOOLS_NUDGE.to_owned()));
                continue;
            }
            if capped || nudged {
                return Err(ExploreError::new(ExploreErrorKind::NoResult, usage));
            }
            nudged = true;
            // Si ya se alcanzó un tope, el aviso de tope sirve de recordatorio.
            capped = limit_reached(&state, usage, &limits);
            let reminder = if capped { LIMIT_REACHED } else { NUDGE };
            messages.push(AgentMessage::User(reminder.to_owned()));
            continue;
        }

        if capped {
            // Tras el aviso de tope ha pedido otra cosa que `finish`: no se
            // ejecuta, se responde cada llamada con un error y se termina.
            let results = calls.iter().map(finish_only_result).collect();
            messages.push(AgentMessage::ToolResults(results));
            return Err(ExploreError::new(ExploreErrorKind::NoResult, usage));
        }

        // Los topes se miran antes de cada llamada: un turno con muchas
        // llamadas en paralelo no puede pasarse de ellos. Las que quedan
        // tras el tope se responden con error sin ejecutarse.
        let mut results = Vec::with_capacity(calls.len());
        for call in &calls {
            if cancel.is_cancelled() {
                return Err(ExploreError::new(ExploreErrorKind::Cancelled, usage));
            }
            if limit_reached(&state, usage, &limits) {
                results.push(error_result(call, LIMIT_REACHED_RESULT));
                continue;
            }
            let (result, activity) = state.run(fs, call);
            results.push(result);
            on_progress(ExploreProgress {
                steps: state.steps,
                max_steps: limits.max_steps,
                bytes_read: state.bytes_read,
                max_bytes: limits.max_bytes,
                activity: Some(activity),
            });
        }
        messages.push(AgentMessage::ToolResults(results));

        if limit_reached(&state, usage, &limits) {
            capped = true;
            messages.push(AgentMessage::User(LIMIT_REACHED.to_owned()));
        }
    }
}

/// El resultado que trae una llamada a `finish`, si es válido: un objeto
/// que no sea la marca de argumentos ilegibles del proveedor.
fn finish_result(call: &ToolCall) -> Option<&Value> {
    let input = call.input.as_object()?;
    (call.name == FINISH && !input.contains_key(INVALID_ARGUMENTS)).then_some(&call.input)
}

/// La respuesta, sin ejecutar nada, a una llamada que no da resultado cuando
/// ya se ha alcanzado un tope y solo vale `finish`. Dejarla sin respuesta
/// rompería el historial.
fn finish_only_result(call: &ToolCall) -> ToolResult {
    let content = if call.name == FINISH {
        INVALID_FINISH
    } else {
        "only `finish` is available now"
    };
    error_result(call, content)
}

/// Un resultado de error para una llamada que no se ejecuta.
fn error_result(call: &ToolCall, content: &str) -> ToolResult {
    ToolResult {
        call_id: call.id.clone(),
        name: call.name.clone(),
        content: content.to_owned(),
        is_error: true,
    }
}

fn limit_reached(state: &State, usage: Usage, limits: &ExploreLimits) -> bool {
    state.steps >= limits.max_steps
        || state.bytes_read >= limits.max_bytes
        || usage.equivalent_input() >= limits.max_input_tokens
}

/// El JSON de una respuesta en texto, si es un objeto.
fn json_object(text: &str) -> Option<Value> {
    parse_json_lenient::<Value>(text)
        .ok()
        .filter(Value::is_object)
}

/// Lo acumulado por las herramientas ejecutadas.
#[derive(Default)]
struct State {
    steps: u32,
    bytes_read: u64,
    files_read: Vec<String>,
    seen: HashSet<String>,
}

impl State {
    fn outcome(self, result: Value, usage: Usage) -> ExploreOutcome {
        ExploreOutcome {
            result,
            usage,
            files_read: self.files_read,
        }
    }

    fn note_file(&mut self, path: &str) {
        if self.seen.insert(path.to_owned()) {
            self.files_read.push(path.to_owned());
        }
    }

    /// Ejecuta una llamada y devuelve su resultado y la actividad para el
    /// progreso. Cuenta un paso aunque la llamada falle.
    fn run(&mut self, fs: &RepoFs, call: &ToolCall) -> (ToolResult, String) {
        self.steps += 1;
        let mut activity = call.name.clone();
        let (content, is_error) = match self.execute(fs, call, &mut activity) {
            Ok(content) => (content, false),
            Err(message) => (message, true),
        };
        let result = ToolResult {
            call_id: call.id.clone(),
            name: call.name.clone(),
            content,
            is_error,
        };
        (result, activity)
    }

    /// El resultado de una llamada (JSON compacto) o el error para el modelo.
    fn execute(
        &mut self,
        fs: &RepoFs,
        call: &ToolCall,
        activity: &mut String,
    ) -> Result<String, String> {
        match call.name.as_str() {
            LIST_DIR => {
                let path = Args::of(call)?.optional_str("path")?;
                *activity = format!("{LIST_DIR} {}", path.unwrap_or("."));
                let listing = fs.list_dir(path.unwrap_or("")).map_err(fs_error)?;
                Ok(to_json(&listing))
            }
            READ_FILE => {
                let args = Args::of(call)?;
                let path = args.required_str("path")?;
                let start = args.optional_line("start_line")?;
                let end = args.optional_line("end_line")?;
                *activity = format!("{READ_FILE} {path}");
                let slice = fs.read_file(path, start, end).map_err(fs_error)?;
                let content = to_json(&slice);
                self.bytes_read += content.len() as u64;
                self.note_file(&slice.path);
                Ok(content)
            }
            SEARCH => {
                let args = Args::of(call)?;
                let pattern = args.required_str("pattern")?;
                let path_glob = args.optional_str("path_glob")?;
                let shown: String = pattern.chars().take(ACTIVITY_PATTERN_MAX_CHARS).collect();
                *activity = format!("{SEARCH} \"{shown}\"");
                let hits = fs.search(pattern, path_glob).map_err(fs_error)?;
                let content = to_json(&json!({ "hits": hits }));
                self.bytes_read += content.len() as u64;
                for hit in &hits {
                    self.note_file(&hit.path);
                }
                Ok(content)
            }
            // Solo llega aquí un `finish` cuya entrada no vale como resultado.
            FINISH => Err(INVALID_FINISH.to_owned()),
            other => Err(format!(
                "unknown tool `{other}`; available tools: list_dir, read_file, search, finish"
            )),
        }
    }
}

fn to_json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("los resultados de RepoFs se serializan siempre")
}

fn fs_error(err: crate::repo_fs::FsToolError) -> String {
    format!("{err:?}: {err}")
}

/// Los argumentos de una llamada, validados campo a campo. Los campos que no
/// se conocen se ignoran; un `null` cuenta como ausente.
struct Args<'a>(&'a Map<String, Value>);

impl<'a> Args<'a> {
    fn of(call: &'a ToolCall) -> Result<Args<'a>, String> {
        match call.input.as_object() {
            Some(map) if map.contains_key(INVALID_ARGUMENTS) => {
                Err("invalid arguments: they are not valid JSON".to_owned())
            }
            Some(map) => Ok(Args(map)),
            None => Err("invalid arguments: expected a JSON object".to_owned()),
        }
    }

    fn field(&self, name: &str) -> Option<&'a Value> {
        self.0.get(name).filter(|v| !v.is_null())
    }

    fn required_str(&self, name: &str) -> Result<&'a str, String> {
        self.optional_str(name)?
            .ok_or_else(|| format!("invalid arguments: `{name}` is required"))
    }

    fn optional_str(&self, name: &str) -> Result<Option<&'a str>, String> {
        match self.field(name) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s)),
            Some(_) => Err(format!("invalid arguments: `{name}` must be a string")),
        }
    }

    fn optional_line(&self, name: &str) -> Result<Option<u32>, String> {
        match self.field(name) {
            None => Ok(None),
            Some(value) => value
                .as_u64()
                .filter(|n| *n >= 1)
                .and_then(|n| u32::try_from(n).ok())
                .map(Some)
                .ok_or_else(|| format!("invalid arguments: `{name}` must be a positive integer")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finish_only_result_is_an_error_for_the_same_call() {
        let call = ToolCall {
            id: "c9".into(),
            name: READ_FILE.into(),
            input: json!({"path": "README.md"}),
        };
        assert_eq!(
            finish_only_result(&call),
            ToolResult {
                call_id: "c9".into(),
                name: READ_FILE.into(),
                content: "only `finish` is available now".into(),
                is_error: true,
            }
        );
        let bad_finish = ToolCall {
            name: FINISH.into(),
            ..call
        };
        assert_eq!(finish_only_result(&bad_finish).content, INVALID_FINISH);
    }

    #[test]
    fn finish_result_rejects_non_objects_and_invalid_arguments() {
        let finish = |input: Value| ToolCall {
            id: "f".into(),
            name: FINISH.into(),
            input,
        };
        assert!(finish_result(&finish(json!({"a": 1}))).is_some());
        assert!(finish_result(&finish(json!("x"))).is_none());
        assert!(finish_result(&finish(json!({"_invalid_arguments": "{"}))).is_none());
        let other = ToolCall {
            name: SEARCH.into(),
            ..finish(json!({"pattern": "x"}))
        };
        assert!(finish_result(&other).is_none());
    }
}
