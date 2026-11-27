//! Proveedor OpenAI (API Chat Completions) sobre HTTP con `reqwest`.
//!
//! Sirve también para endpoints compatibles: la URL base es configurable.

use async_trait::async_trait;
use futures::future;
use futures::stream::{self, BoxStream, StreamExt};
use reqwest::{Method, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::sse::{SseEvent, SseParser};
use super::{
    AiError, AiProvider, ChatRequest, ChatResponse, ModelInfo, REQUEST_TIMEOUT, Role, StreamEvent,
    ToolRequest, ToolResponse, Usage, check_status,
};
use crate::settings::ProviderKind;

const STREAM_DONE_MARKER: &str = "[DONE]";

pub struct OpenAiProvider {
    http: reqwest::Client,
    base_url: String,
    api_key: String,
}

impl OpenAiProvider {
    /// `base_url` incluye la versión (p. ej. `https://api.openai.com/v1`),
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
            .bearer_auth(&self.api_key)
    }

    fn completions_request(&self, body: &CompletionBody<'_>) -> RequestBuilder {
        self.request(Method::POST, "/chat/completions").json(body)
    }
}

#[async_trait]
impl AiProvider for OpenAiProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::OpenAi
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, AiError> {
        let response = self
            .request(Method::GET, "/models")
            .timeout(REQUEST_TIMEOUT)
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
        let response = self
            .completions_request(&body)
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await?;
        let completion: CompletionResponse = parse_json(response).await?;
        let message = completion
            .choices
            .into_iter()
            .next()
            .ok_or_else(|| AiError::InvalidResponse("la respuesta no trae choices".into()))?
            .message;
        if message.refusal.is_some() {
            return Err(AiError::Refusal);
        }
        Ok(ChatResponse {
            text: message.content.unwrap_or_default(),
            usage: completion.usage.map(Usage::from).unwrap_or_default(),
        })
    }

    async fn stream(
        &self,
        req: ChatRequest,
    ) -> Result<BoxStream<'static, Result<StreamEvent, AiError>>, AiError> {
        let body = CompletionBody::new(&req, true);
        // Sin `.timeout`: el cliente ya corta por inactividad y un stream largo
        // puede durar más que REQUEST_TIMEOUT.
        let response = check_status(self.completions_request(&body).send().await?).await?;
        Ok(stream_events(response))
    }

    /// Pendiente: las llamadas a herramientas llegan en un task posterior.
    async fn complete_with_tools(&self, _req: ToolRequest) -> Result<ToolResponse, AiError> {
        Err(AiError::ToolsUnsupported)
    }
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
}

#[derive(Deserialize)]
struct ChoiceMessage {
    content: Option<String>,
    refusal: Option<String>,
}

/// Algunos servidores compatibles mandan `usage` incompleto: lo que falte
/// cuenta como 0 en vez de invalidar la respuesta.
#[derive(Default, Deserialize)]
#[serde(default)]
struct WireUsage {
    prompt_tokens: u64,
    completion_tokens: u64,
}

impl From<WireUsage> for Usage {
    fn from(usage: WireUsage) -> Self {
        Usage {
            input_tokens: usage.prompt_tokens,
            cached_input_tokens: 0,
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
            *finished = matches!(item, Ok(StreamEvent::Done(_)) | Err(_));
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
            return Ok(Some(StreamEvent::Done(self.usage)));
        }
        let chunk: StreamChunk = serde_json::from_str(&event.data)
            .map_err(|err| AiError::InvalidResponse(format!("evento SSE no válido: {err}")))?;
        if let Some(error) = chunk.error {
            return Err(AiError::InvalidResponse(error.message));
        }
        if let Some(usage) = chunk.usage {
            self.usage = usage.into();
        }
        let Some(delta) = chunk.choices.into_iter().next().map(|choice| choice.delta) else {
            return Ok(None);
        };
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
    delta: StreamDelta,
}

#[derive(Deserialize)]
struct StreamDelta {
    content: Option<String>,
    refusal: Option<String>,
}

#[derive(Deserialize)]
struct ErrorDetail {
    message: String,
}
