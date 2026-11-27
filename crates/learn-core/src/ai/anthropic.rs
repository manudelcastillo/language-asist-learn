//! Proveedor Anthropic (API Messages) sobre HTTP con `reqwest`.

use async_trait::async_trait;
use futures::future;
use futures::stream::{self, BoxStream, StreamExt};
use reqwest::header::RETRY_AFTER;
use reqwest::{Method, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::sse::{SseEvent, SseParser};
use super::{
    AiError, AiProvider, ChatRequest, ChatResponse, ModelInfo, REQUEST_TIMEOUT, Role, StreamEvent,
    Usage, map_status,
};
use crate::settings::ProviderKind;

const API_VERSION: &str = "2026-10-21";
const DEFAULT_MAX_TOKENS: u32 = 16000;
const DEFAULT_STREAM_MAX_TOKENS: u32 = 64000;
const STOP_REASON_REFUSAL: &str = "refusal";

pub struct AnthropicProvider {
    http: reqwest::Client,
    base_url: String,
    api_key: String,
}

impl AnthropicProvider {
    /// `base_url` es la raíz del API (p. ej. `https://api.anthropic.com`),
    /// con o sin `/` final.
    pub fn new(http: reqwest::Client, base_url: String, api_key: String) -> Self {
        let base_url = base_url.trim_end_matches('/').to_owned();
        Self {
            http,
            base_url,
            api_key,
        }
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{path}", self.base_url))
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", API_VERSION)
    }

    fn messages_request(&self, body: &MessagesBody<'_>) -> RequestBuilder {
        self.request(Method::POST, "/v1/messages").json(body)
    }
}

#[async_trait]
impl AiProvider for AnthropicProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Anthropic
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, AiError> {
        let response = self
            .request(Method::GET, "/v1/models?limit=1000")
            .timeout(REQUEST_TIMEOUT)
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
        let response = self
            .messages_request(&body)
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await?;
        let message: MessagesResponse = parse_json(response).await?;
        if message.stop_reason.as_deref() == Some(STOP_REASON_REFUSAL) {
            return Err(AiError::Refusal);
        }
        let text = message
            .content
            .into_iter()
            .filter_map(|block| match block {
                ContentBlock::Text { text } => Some(text),
                ContentBlock::Other => None,
            })
            .collect();
        Ok(ChatResponse {
            text,
            usage: Usage {
                input_tokens: message.usage.input_tokens,
                output_tokens: message.usage.output_tokens,
            },
        })
    }

    async fn stream(
        &self,
        req: ChatRequest,
    ) -> Result<BoxStream<'static, Result<StreamEvent, AiError>>, AiError> {
        let body = MessagesBody::new(&req, DEFAULT_STREAM_MAX_TOKENS, true);
        // Sin `.timeout`: el cliente ya corta por inactividad y un stream largo
        // puede durar más que REQUEST_TIMEOUT.
        let response = check_status(self.messages_request(&body).send().await?).await?;
        Ok(stream_events(response))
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

// --- Respuesta sin streaming ---

#[derive(Deserialize)]
struct MessagesResponse {
    content: Vec<ContentBlock>,
    stop_reason: Option<String>,
    usage: WireUsage,
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum ContentBlock {
    #[serde(rename = "text")]
    Text { text: String },
    /// `thinking` y cualquier otro bloque que no sea texto.
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct WireUsage {
    input_tokens: u64,
    output_tokens: u64,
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

/// Devuelve la respuesta si es 2xx; si no, la convierte con [`map_status`].
async fn check_status(response: Response) -> Result<Response, AiError> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let retry_after = response
        .headers()
        .get(RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse().ok());
    let body = response.text().await.unwrap_or_default();
    Err(map_status(status.as_u16(), body, retry_after))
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
    let truncated = vec![Err(AiError::InvalidResponse(
        "el stream terminó sin message_stop".into(),
    ))];
    response
        .bytes_stream()
        .map(move |chunk| match chunk {
            Ok(chunk) => decoder.push(&chunk),
            Err(err) => vec![Err(err.into())],
        })
        .chain(stream::once(future::ready(truncated)))
        .flat_map(stream::iter)
        .scan(false, |finished, item| {
            if *finished {
                return future::ready(None);
            }
            *finished = matches!(item, Ok(StreamEvent::Done(_)) | Err(_));
            future::ready(Some(item))
        })
        .boxed()
}

/// Traduce los eventos SSE de Anthropic a [`StreamEvent`] acumulando el uso.
#[derive(Default)]
struct EventDecoder {
    parser: SseParser,
    usage: Usage,
}

impl EventDecoder {
    fn push(&mut self, chunk: &[u8]) -> Vec<Result<StreamEvent, AiError>> {
        self.parser
            .push(chunk)
            .into_iter()
            .filter_map(|event| self.decode(event).transpose())
            .collect()
    }

    fn decode(&mut self, event: SseEvent) -> Result<Option<StreamEvent>, AiError> {
        match event.event.as_deref() {
            Some("message_start") => {
                let data: MessageStart = parse_event(&event.data)?;
                self.usage.input_tokens = data.message.usage.input_tokens;
                Ok(None)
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
                Ok(None)
            }
            Some("message_stop") => Ok(Some(StreamEvent::Done(self.usage))),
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
    usage: InputUsage,
}

#[derive(Deserialize)]
struct InputUsage {
    input_tokens: u64,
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
