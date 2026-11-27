//! Proveedor OpenAI (API Chat Completions) sobre HTTP con `reqwest`.
//!
//! Sirve también para endpoints compatibles: la URL base es configurable.

use async_trait::async_trait;
use futures::future;
use futures::stream::{self, BoxStream, StreamExt};
use reqwest::{Method, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::sse::{SseEvent, SseParser};
use super::{
    AgentMessage, AiError, AiProvider, Call, ChatRequest, ChatResponse, HttpClients, ModelInfo,
    Role, StreamEvent, ToolCall, ToolRequest, ToolResponse, Usage, check_status, map_status,
};
use crate::settings::ProviderKind;

const STREAM_DONE_MARKER: &str = "[DONE]";

pub struct OpenAiProvider {
    http: HttpClients,
    base_url: String,
    api_key: String,
}

impl OpenAiProvider {
    /// `base_url` incluye la versión (p. ej. `https://api.openai.com/v1`),
    /// con o sin `/` final.
    pub fn new(http: HttpClients, base_url: String, api_key: String) -> Self {
        let base_url = base_url.trim_end_matches('/').to_owned();
        Self {
            http,
            base_url,
            api_key,
        }
    }

    fn request(&self, call: Call, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(call, method, format!("{}{path}", self.base_url))
            .bearer_auth(&self.api_key)
    }

    fn completions_request(&self, call: Call, body: &CompletionBody<'_>) -> RequestBuilder {
        self.request(call, Method::POST, "/chat/completions")
            .json(body)
    }
}

#[async_trait]
impl AiProvider for OpenAiProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::OpenAi
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, AiError> {
        let response = self
            .request(Call::Short, Method::GET, "/models")
            .send()
            .await?;
        let models: ModelsResponse = parse_json(response).await?;
        let mut models: Vec<ModelInfo> = models
            .data
            .into_iter()
            .map(|model| ModelInfo {
                id: model.id,
                display_name: None,
            })
            .collect();
        models.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(models)
    }

    async fn complete(&self, req: ChatRequest) -> Result<ChatResponse, AiError> {
        let body = CompletionBody::new(&req, false);
        let response = self.completions_request(Call::Long, &body).send().await?;
        let completion: CompletionResponse = parse_json(response).await?;
        let choice = completion
            .choices
            .into_iter()
            .next()
            .ok_or_else(|| AiError::InvalidResponse("la respuesta no trae choices".into()))?;
        let message = choice.message;
        if message.refusal.is_some() {
            return Err(AiError::Refusal);
        }
        Ok(ChatResponse {
            text: message.content.unwrap_or_default(),
            usage: completion.usage.map(Usage::from).unwrap_or_default(),
            truncated: choice.finish_reason.as_deref() == Some(FINISH_REASON_LENGTH),
        })
    }

    async fn stream(
        &self,
        req: ChatRequest,
    ) -> Result<BoxStream<'static, Result<StreamEvent, AiError>>, AiError> {
        let body = CompletionBody::new(&req, true);
        // Sin `.timeout`: el cliente ya corta por inactividad y un stream largo
        // puede durar más que cualquier timeout total.
        let response =
            check_status(self.completions_request(Call::Stream, &body).send().await?).await?;
        Ok(stream_events(response))
    }

    async fn complete_with_tools(&self, req: ToolRequest) -> Result<ToolResponse, AiError> {
        let body = ToolsBody::new(&req);
        let response = self
            .request(Call::Long, Method::POST, "/chat/completions")
            .json(&body)
            .send()
            .await?;
        let completion: CompletionResponse = check_tools_status(response).await?.json().await?;
        let choice = completion
            .choices
            .into_iter()
            .next()
            .ok_or_else(|| AiError::InvalidResponse("la respuesta no trae choices".into()))?;
        let message = choice.message;
        if message.refusal.is_some() {
            return Err(AiError::Refusal);
        }
        Ok(ToolResponse {
            text: message.content.unwrap_or_default(),
            tool_calls: message.tool_calls.into_iter().map(ToolCall::from).collect(),
            raw: None,
            truncated: choice.finish_reason.as_deref() == Some(FINISH_REASON_LENGTH),
            usage: completion.usage.map(Usage::from).unwrap_or_default(),
        })
    }
}

/// Como [`check_status`], pero un 400/404 cuyo cuerpo dice que el modelo o el
/// endpoint no admiten herramientas es [`AiError::ToolsUnsupported`]. Hay que
/// mirar el cuerpo antes del mapeo genérico, que lo convertiría en `Http`.
async fn check_tools_status(response: Response) -> Result<Response, AiError> {
    let status = response.status();
    if !matches!(status.as_u16(), 400 | 404) {
        return check_status(response).await;
    }
    let body = response.text().await.unwrap_or_default();
    let lower = body.to_lowercase();
    if lower.contains("tool") && lower.contains("support") {
        return Err(AiError::ToolsUnsupported);
    }
    Err(map_status(status.as_u16(), body, None))
}

// --- Petición ---

#[derive(Serialize)]
struct CompletionBody<'a> {
    model: &'a str,
    messages: Vec<WireMessage<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_completion_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    response_format: Option<ResponseFormat<'a>>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream_options: Option<StreamOptions>,
}

#[derive(Serialize)]
struct WireMessage<'a> {
    role: &'static str,
    content: &'a str,
}

#[derive(Serialize)]
#[serde(tag = "type", rename = "json_schema")]
struct ResponseFormat<'a> {
    json_schema: JsonSchema<'a>,
}

#[derive(Serialize)]
struct JsonSchema<'a> {
    name: &'static str,
    schema: &'a serde_json::Value,
    strict: bool,
}

/// Cuerpo con herramientas. Los mensajes se construyen como JSON porque su
/// forma depende del rol (llamadas del asistente, resultados de herramienta).
#[derive(Serialize)]
struct ToolsBody<'a> {
    model: &'a str,
    messages: Vec<serde_json::Value>,
    tools: Vec<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_completion_tokens: Option<u32>,
}

impl<'a> ToolsBody<'a> {
    /// `req.system` va como primer mensaje con rol `system`; `raw` del
    /// asistente se ignora. Un resultado con error lleva el prefijo `ERROR: `.
    fn new(req: &'a ToolRequest) -> Self {
        let system = req
            .system
            .iter()
            .map(|content| json!({"role": "system", "content": content}));
        let rest = req.messages.iter().flat_map(wire_messages);
        let tools = req.tools.iter().map(|tool| {
            json!({
                "type": "function",
                "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.input_schema,
                }
            })
        });
        Self {
            model: &req.model,
            messages: system.chain(rest).collect(),
            tools: tools.collect(),
            max_completion_tokens: req.max_tokens,
        }
    }
}

fn wire_messages(message: &AgentMessage) -> Vec<serde_json::Value> {
    match message {
        AgentMessage::User(content) => vec![json!({"role": "user", "content": content})],
        AgentMessage::Assistant {
            text, tool_calls, ..
        } => {
            let mut wire = json!({"role": "assistant", "content": text});
            if !tool_calls.is_empty() {
                wire["tool_calls"] = tool_calls
                    .iter()
                    .map(|call| {
                        json!({
                            "id": call.id,
                            "type": "function",
                            "function": {
                                "name": call.name,
                                // La API espera los argumentos como cadena JSON.
                                "arguments": call.input.to_string(),
                            }
                        })
                    })
                    .collect();
            }
            vec![wire]
        }
        AgentMessage::ToolResults(results) => results
            .iter()
            .map(|result| {
                let content = if result.is_error {
                    format!("ERROR: {}", result.content)
                } else {
                    result.content.clone()
                };
                json!({"role": "tool", "tool_call_id": result.call_id, "content": content})
            })
            .collect(),
    }
}

#[derive(Serialize)]
struct StreamOptions {
    include_usage: bool,
}

impl<'a> CompletionBody<'a> {
    /// `req.system` va como primer mensaje con rol `system`.
    fn new(req: &'a ChatRequest, stream: bool) -> Self {
        let system = req.system.iter().map(|content| WireMessage {
            role: "system",
            content,
        });
        let rest = req.messages.iter().map(|message| WireMessage {
            role: match message.role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
            },
            content: &message.content,
        });
        Self {
            model: &req.model,
            messages: system.chain(rest).collect(),
            max_completion_tokens: req.max_tokens,
            response_format: req.json_schema.as_ref().map(|schema| ResponseFormat {
                json_schema: JsonSchema {
                    name: "output",
                    schema,
                    strict: true,
                },
            }),
            stream,
            stream_options: stream.then_some(StreamOptions {
                include_usage: true,
            }),
        }
    }
}

// --- Respuesta sin streaming ---

#[derive(Deserialize)]
struct CompletionResponse {
    choices: Vec<Choice>,
    usage: Option<WireUsage>,
}

#[derive(Deserialize)]
struct Choice {
    message: ChoiceMessage,
    /// `"length"` si se cortó por el tope de tokens de salida.
    #[serde(default)]
    finish_reason: Option<String>,
}

/// `finish_reason` de una respuesta cortada por el tope de tokens.
const FINISH_REASON_LENGTH: &str = "length";

#[derive(Deserialize)]
struct ChoiceMessage {
    content: Option<String>,
    refusal: Option<String>,
    /// Ausente o `null` cuando el modelo responde solo con texto.
    #[serde(default, deserialize_with = "null_as_default")]
    tool_calls: Vec<WireToolCall>,
}

fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Deserialize)]
struct WireToolCall {
    id: String,
    function: WireFunction,
}

#[derive(Deserialize)]
struct WireFunction {
    name: String,
    /// Normalmente una cadena JSON, que el modelo puede devolver mal
    /// formada; algunos servidores compatibles mandan ya el objeto.
    #[serde(default)]
    arguments: serde_json::Value,
}

impl From<WireToolCall> for ToolCall {
    fn from(call: WireToolCall) -> Self {
        let input = match call.function.arguments {
            serde_json::Value::String(text) => {
                serde_json::from_str(&text).unwrap_or_else(|_| json!({"_invalid_arguments": text}))
            }
            serde_json::Value::Null => json!({}),
            object @ serde_json::Value::Object(_) => object,
            other => json!({"_invalid_arguments": other.to_string()}),
        };
        ToolCall {
            id: call.id,
            name: call.function.name,
            input,
        }
    }
}

/// Algunos servidores compatibles mandan `usage` incompleto: lo que falte
/// cuenta como 0 en vez de invalidar la respuesta.
#[derive(Default, Deserialize)]
#[serde(default)]
struct WireUsage {
    prompt_tokens: u64,
    completion_tokens: u64,
    prompt_tokens_details: Option<PromptTokensDetails>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PromptTokensDetails {
    cached_tokens: Option<u64>,
}

impl From<WireUsage> for Usage {
    /// `prompt_tokens` incluye los de caché: se separan para que
    /// `input_tokens` sea solo la entrada sin cachear.
    fn from(usage: WireUsage) -> Self {
        let cached = usage
            .prompt_tokens_details
            .and_then(|details| details.cached_tokens)
            .unwrap_or(0);
        Usage {
            input_tokens: usage.prompt_tokens.saturating_sub(cached),
            cached_input_tokens: cached,
            output_tokens: usage.completion_tokens,
        }
    }
}

#[derive(Deserialize)]
struct ModelsResponse {
    data: Vec<WireModel>,
}

#[derive(Deserialize)]
struct WireModel {
    id: String,
}

async fn parse_json<T: DeserializeOwned>(response: Response) -> Result<T, AiError> {
    Ok(check_status(response).await?.json().await?)
}

// --- Streaming ---

/// Convierte el cuerpo SSE en eventos. El stream termina tras el primer
/// `Done` o el primer error; si el cuerpo acaba antes de `data: [DONE]`,
/// emite un error.
fn stream_events(response: Response) -> BoxStream<'static, Result<StreamEvent, AiError>> {
    let mut decoder = EventDecoder::default();
    response
        .bytes_stream()
        .map(Some)
        .chain(stream::once(future::ready(None)))
        .map(move |chunk| match chunk {
            Some(Ok(chunk)) => decoder.push(&chunk),
            Some(Err(err)) => vec![Err(err.into())],
            // Fin del cuerpo: último evento sin línea en blanco y, si no hubo
            // `Done` (el `scan` corta tras él), el stream estaba truncado.
            None => {
                let mut tail = decoder.finish();
                tail.push(Err(AiError::InvalidResponse(
                    "el stream terminó sin [DONE]".into(),
                )));
                tail
            }
        })
        .flat_map(stream::iter)
        .scan(false, |finished, item| {
            if *finished {
                return future::ready(None);
            }
            *finished = matches!(item, Ok(StreamEvent::Done { .. }) | Err(_));
            future::ready(Some(item))
        })
        .boxed()
}

/// Traduce los chunks SSE de Chat Completions a [`StreamEvent`].
///
/// El uso llega en un chunk aparte (con `choices` vacío) y solo si el servidor
/// lo soporta; si no llega, `Done` lleva uso cero.
#[derive(Default)]
struct EventDecoder {
    parser: SseParser,
    usage: Usage,
    /// Un chunk trajo `finish_reason: "length"`.
    truncated: bool,
}

impl EventDecoder {
    fn push(&mut self, chunk: &[u8]) -> Vec<Result<StreamEvent, AiError>> {
        self.parser
            .push(chunk)
            .into_iter()
            .filter_map(|event| self.decode(event).transpose())
            .collect()
    }

    fn finish(&mut self) -> Vec<Result<StreamEvent, AiError>> {
        self.parser
            .finish()
            .into_iter()
            .filter_map(|event| self.decode(event).transpose())
            .collect()
    }

    fn decode(&mut self, event: SseEvent) -> Result<Option<StreamEvent>, AiError> {
        if event.data.trim() == STREAM_DONE_MARKER {
            return Ok(Some(StreamEvent::Done {
                usage: self.usage,
                truncated: self.truncated,
            }));
        }
        let chunk: StreamChunk = serde_json::from_str(&event.data)
            .map_err(|err| AiError::InvalidResponse(format!("evento SSE no válido: {err}")))?;
        if let Some(error) = chunk.error {
            return Err(AiError::InvalidResponse(error.message));
        }
        let reported = chunk.usage.is_some();
        if let Some(usage) = chunk.usage {
            self.usage = usage.into();
        }
        let Some(choice) = chunk.choices.into_iter().next() else {
            return Ok(reported.then_some(StreamEvent::Usage(self.usage)));
        };
        if choice.finish_reason.as_deref() == Some(FINISH_REASON_LENGTH) {
            self.truncated = true;
        }
        let delta = choice.delta;
        if delta.refusal.is_some() {
            return Err(AiError::Refusal);
        }
        Ok(delta
            .content
            .filter(|text| !text.is_empty())
            .map(StreamEvent::TextDelta))
    }
}

#[derive(Deserialize)]
struct StreamChunk {
    #[serde(default)]
    choices: Vec<StreamChoice>,
    usage: Option<WireUsage>,
    error: Option<ErrorDetail>,
}

#[derive(Deserialize)]
struct StreamChoice {
    #[serde(default)]
    delta: StreamDelta,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Default, Deserialize)]
struct StreamDelta {
    content: Option<String>,
    refusal: Option<String>,
}

#[derive(Deserialize)]
struct ErrorDetail {
    message: String,
}
