//! Proveedor Anthropic (API Messages) sobre HTTP con `reqwest`.

use async_trait::async_trait;
use futures::future;
use futures::stream::{self, BoxStream, StreamExt};
use reqwest::{Method, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::sse::{SseEvent, SseParser};
use super::{
    AgentMessage, AiError, AiProvider, Call, ChatRequest, ChatResponse, HttpClients, ModelInfo,
    Role, StreamEvent, ToolCall, ToolRequest, ToolResponse, Usage, check_status,
};
use crate::settings::ProviderKind;

const API_VERSION: &str = "2026-10-21";
const DEFAULT_MAX_TOKENS: u32 = 16000;
const DEFAULT_STREAM_MAX_TOKENS: u32 = 64000;
const STOP_REASON_REFUSAL: &str = "refusal";
/// `stop_reason` de un turno cortado por `max_tokens`.
const STOP_REASON_MAX_TOKENS: &str = "max_tokens";

pub struct AnthropicProvider {
    http: HttpClients,
    base_url: String,
    api_key: String,
}

impl AnthropicProvider {
    /// `base_url` es la raíz del API (p. ej. `https://api.anthropic.com`),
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
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", API_VERSION)
    }

    fn messages_request(&self, call: Call, body: &impl Serialize) -> RequestBuilder {
        self.request(call, Method::POST, "/v1/messages").json(body)
    }
}

#[async_trait]
impl AiProvider for AnthropicProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Anthropic
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, AiError> {
        let response = self
            .request(Call::Short, Method::GET, "/v1/models?limit=1000")
            .send()
            .await?;
        let models: ModelsResponse = parse_json(response).await?;
        Ok(models
            .data
            .into_iter()
            .map(|model| ModelInfo {
                id: model.id,
                display_name: model.display_name,
            })
            .collect())
    }

    async fn complete(&self, req: ChatRequest) -> Result<ChatResponse, AiError> {
        let body = MessagesBody::new(&req, DEFAULT_MAX_TOKENS, false);
        let response = self.messages_request(Call::Long, &body).send().await?;
        let message: MessagesResponse = parse_json(response).await?;
        if message.stop_reason.as_deref() == Some(STOP_REASON_REFUSAL) {
            return Err(AiError::Refusal);
        }
        let text = message
            .content
            .into_iter()
            .filter_map(|block| match block {
                ContentBlock::Text { text } => Some(text),
                ContentBlock::ToolUse { .. } | ContentBlock::Other => None,
            })
            .collect();
        Ok(ChatResponse {
            text,
            usage: message.usage.into(),
            truncated: message.stop_reason.as_deref() == Some(STOP_REASON_MAX_TOKENS),
        })
    }

    async fn stream(
        &self,
        req: ChatRequest,
    ) -> Result<BoxStream<'static, Result<StreamEvent, AiError>>, AiError> {
        let body = MessagesBody::new(&req, DEFAULT_STREAM_MAX_TOKENS, true);
        // Sin `.timeout`: el cliente ya corta por inactividad y un stream largo
        // puede durar más que cualquier timeout total.
        let response =
            check_status(self.messages_request(Call::Stream, &body).send().await?).await?;
        Ok(stream_events(response))
    }

    async fn complete_with_tools(&self, req: ToolRequest) -> Result<ToolResponse, AiError> {
        let body = ToolsBody::new(&req);
        let response = self.messages_request(Call::Long, &body).send().await?;
        // El contenido se conserva sin tipar para reenviarlo tal cual (`raw`).
        let message: MessagesResponse<serde_json::Value> = parse_json(response).await?;
        if message.stop_reason.as_deref() == Some(STOP_REASON_REFUSAL) {
            return Err(AiError::Refusal);
        }
        let mut text = String::new();
        let mut tool_calls = Vec::new();
        for block in &message.content {
            let block = ContentBlock::deserialize(block).map_err(|err| {
                AiError::InvalidResponse(format!("bloque de contenido no válido: {err}"))
            })?;
            match block {
                ContentBlock::Text { text: part } => text.push_str(&part),
                ContentBlock::ToolUse { id, name, input } => {
                    tool_calls.push(ToolCall { id, name, input });
                }
                ContentBlock::Other => {}
            }
        }
        Ok(ToolResponse {
            text,
            tool_calls,
            truncated: message.stop_reason.as_deref() == Some(STOP_REASON_MAX_TOKENS),
            raw: Some(serde_json::Value::Array(message.content)),
            usage: message.usage.into(),
        })
    }
}

// --- Petición ---

#[derive(Serialize)]
struct MessagesBody<'a> {
    model: &'a str,
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<String>,
    messages: Vec<WireMessage<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_config: Option<OutputConfig<'a>>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    stream: bool,
}

#[derive(Serialize)]
struct WireMessage<'a> {
    role: &'static str,
    content: &'a str,
}

#[derive(Serialize)]
struct OutputConfig<'a> {
    format: OutputFormat<'a>,
}

#[derive(Serialize)]
#[serde(tag = "type", rename = "json_schema")]
struct OutputFormat<'a> {
    schema: &'a serde_json::Value,
}

impl<'a> MessagesBody<'a> {
    /// Los mensajes `System` no van en `messages`: se concatenan, tras
    /// `req.system`, en el campo `system`.
    fn new(req: &'a ChatRequest, default_max_tokens: u32, stream: bool) -> Self {
        let mut system_parts: Vec<&str> = req.system.iter().map(String::as_str).collect();
        let mut messages = Vec::with_capacity(req.messages.len());
        for message in &req.messages {
            let role = match message.role {
                Role::System => {
                    system_parts.push(&message.content);
                    continue;
                }
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            messages.push(WireMessage {
                role,
                content: &message.content,
            });
        }
        let system = (!system_parts.is_empty()).then(|| system_parts.join("\n\n"));
        let output_config = req.json_schema.as_ref().map(|schema| OutputConfig {
            format: OutputFormat { schema },
        });
        Self {
            model: &req.model,
            max_tokens: req.max_tokens.unwrap_or(default_max_tokens),
            system,
            messages,
            output_config,
            stream,
        }
    }
}

// --- Petición con herramientas ---

#[derive(Serialize)]
struct ToolsBody<'a> {
    model: &'a str,
    max_tokens: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<&'a str>,
    messages: Vec<ToolsMessage<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<WireTool<'a>>,
    /// Caché de prompts automática: el punto de corte avanza con el historial.
    cache_control: CacheControl,
}

#[derive(Serialize)]
struct WireTool<'a> {
    name: &'a str,
    description: &'a str,
    input_schema: &'a serde_json::Value,
}

#[derive(Serialize)]
struct CacheControl {
    #[serde(rename = "type")]
    kind: &'static str,
}

#[derive(Serialize)]
struct ToolsMessage<'a> {
    role: &'static str,
    content: ToolsContent<'a>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum ToolsContent<'a> {
    Text(&'a str),
    /// Contenido de un turno del asistente tal como llegó del API.
    Raw(&'a serde_json::Value),
    Blocks(Vec<OutBlock<'a>>),
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum OutBlock<'a> {
    Text {
        text: &'a str,
    },
    ToolUse {
        id: &'a str,
        name: &'a str,
        input: &'a serde_json::Value,
    },
    ToolResult {
        tool_use_id: &'a str,
        content: &'a str,
        is_error: bool,
    },
}

impl<'a> ToolsBody<'a> {
    /// Sin `tool_choice` (automático: los modelos actuales rechazan forzar
    /// herramienta), sin `thinking` ni `temperature`.
    fn new(req: &'a ToolRequest) -> Self {
        Self {
            model: &req.model,
            max_tokens: req.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS),
            system: req.system.as_deref(),
            messages: req.messages.iter().map(ToolsMessage::from).collect(),
            tools: req
                .tools
                .iter()
                .map(|tool| WireTool {
                    name: &tool.name,
                    description: &tool.description,
                    input_schema: &tool.input_schema,
                })
                .collect(),
            cache_control: CacheControl { kind: "ephemeral" },
        }
    }
}

impl<'a> From<&'a AgentMessage> for ToolsMessage<'a> {
    fn from(message: &'a AgentMessage) -> Self {
        match message {
            AgentMessage::User(text) => ToolsMessage {
                role: "user",
                content: ToolsContent::Text(text),
            },
            // El turno se reenvía sin tocar (incluidos los bloques `thinking`);
            // solo se reconstruye si no hay contenido original.
            AgentMessage::Assistant { raw: Some(raw), .. } => ToolsMessage {
                role: "assistant",
                content: ToolsContent::Raw(raw),
            },
            AgentMessage::Assistant {
                text,
                tool_calls,
                raw: None,
            } => {
                let text_block = (!text.is_empty()).then(|| OutBlock::Text { text });
                let calls = tool_calls.iter().map(|call| OutBlock::ToolUse {
                    id: &call.id,
                    name: &call.name,
                    input: &call.input,
                });
                ToolsMessage {
                    role: "assistant",
                    content: ToolsContent::Blocks(text_block.into_iter().chain(calls).collect()),
                }
            }
            // Todos los resultados de un turno van en un único mensaje `user`.
            AgentMessage::ToolResults(results) => ToolsMessage {
                role: "user",
                content: ToolsContent::Blocks(
                    results
                        .iter()
                        .map(|result| OutBlock::ToolResult {
                            tool_use_id: &result.call_id,
                            content: &result.content,
                            is_error: result.is_error,
                        })
                        .collect(),
                ),
            },
        }
    }
}

// --- Respuesta sin streaming ---

#[derive(Deserialize)]
struct MessagesResponse<C = ContentBlock> {
    content: Vec<C>,
    stop_reason: Option<String>,
    usage: WireUsage,
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum ContentBlock {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "tool_use")]
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    /// `thinking` y cualquier otro bloque.
    #[serde(other)]
    Other,
}

/// Uso de entrada tal como lo informa el API: `input_tokens` es solo la parte
/// no cacheada; la escrita y la leída de caché vienen aparte.
#[derive(Deserialize)]
struct WireInputUsage {
    input_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
}

impl WireInputUsage {
    /// La escritura en caché cuenta como entrada normal; la lectura, aparte.
    fn into_usage(self, output_tokens: u64) -> Usage {
        Usage {
            input_tokens: self.input_tokens + self.cache_creation_input_tokens,
            cached_input_tokens: self.cache_read_input_tokens,
            output_tokens,
        }
    }
}

#[derive(Deserialize)]
struct WireUsage {
    #[serde(flatten)]
    input: WireInputUsage,
    output_tokens: u64,
}

impl From<WireUsage> for Usage {
    fn from(usage: WireUsage) -> Self {
        usage.input.into_usage(usage.output_tokens)
    }
}

#[derive(Deserialize)]
struct ModelsResponse {
    data: Vec<WireModel>,
}

#[derive(Deserialize)]
struct WireModel {
    id: String,
    display_name: Option<String>,
}

async fn parse_json<T: DeserializeOwned>(response: Response) -> Result<T, AiError> {
    Ok(check_status(response).await?.json().await?)
}

// --- Streaming ---

/// Convierte el cuerpo SSE en eventos. El stream termina tras el primer
/// `Done` o el primer error; si el cuerpo acaba antes de `message_stop`,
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
                    "el stream terminó sin message_stop".into(),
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

/// Traduce los eventos SSE de Anthropic a [`StreamEvent`] acumulando el uso.
#[derive(Default)]
struct EventDecoder {
    parser: SseParser,
    usage: Usage,
    /// `message_delta` trajo `stop_reason: "max_tokens"`.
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
        match event.event.as_deref() {
            Some("message_start") => {
                let data: MessageStart = parse_event(&event.data)?;
                self.usage = data.message.usage.into_usage(self.usage.output_tokens);
                Ok(Some(StreamEvent::Usage(self.usage)))
            }
            Some("content_block_delta") => {
                let data: ContentBlockDelta = parse_event(&event.data)?;
                Ok(match data.delta {
                    Delta::Text { text } => Some(StreamEvent::TextDelta(text)),
                    Delta::Other => None,
                })
            }
            Some("message_delta") => {
                let data: MessageDelta = parse_event(&event.data)?;
                if data.delta.stop_reason.as_deref() == Some(STOP_REASON_REFUSAL) {
                    return Err(AiError::Refusal);
                }
                self.usage.output_tokens = data.usage.output_tokens;
                if data.delta.stop_reason.as_deref() == Some(STOP_REASON_MAX_TOKENS) {
                    self.truncated = true;
                }
                Ok(None)
            }
            Some("message_stop") => Ok(Some(StreamEvent::Done {
                usage: self.usage,
                truncated: self.truncated,
            })),
            Some("error") => {
                let data: ErrorEvent = parse_event(&event.data)?;
                Err(AiError::InvalidResponse(data.error.message))
            }
            // `ping` y tipos de evento desconocidos.
            _ => Ok(None),
        }
    }
}

fn parse_event<T: DeserializeOwned>(data: &str) -> Result<T, AiError> {
    serde_json::from_str(data)
        .map_err(|err| AiError::InvalidResponse(format!("evento SSE no válido: {err}")))
}

#[derive(Deserialize)]
struct MessageStart {
    message: MessageStartMessage,
}

#[derive(Deserialize)]
struct MessageStartMessage {
    usage: WireInputUsage,
}

#[derive(Deserialize)]
struct ContentBlockDelta {
    delta: Delta,
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum Delta {
    #[serde(rename = "text_delta")]
    Text { text: String },
    /// `thinking_delta`, `input_json_delta`, etc.
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct MessageDelta {
    delta: MessageDeltaDelta,
    usage: OutputUsage,
}

#[derive(Deserialize)]
struct MessageDeltaDelta {
    stop_reason: Option<String>,
}

#[derive(Deserialize)]
struct OutputUsage {
    output_tokens: u64,
}

#[derive(Deserialize)]
struct ErrorEvent {
    error: ErrorDetail,
}

#[derive(Deserialize)]
struct ErrorDetail {
    message: String,
}
