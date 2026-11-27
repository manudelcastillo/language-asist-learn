//! Proveedor Ollama (`/api/chat` con NDJSON y `/api/tags`) sobre HTTP con `reqwest`.
//!
//! Ollama no usa API key ni cabeceras de autenticación.

use async_trait::async_trait;
use futures::future;
use futures::stream::{self, BoxStream, StreamExt};
use reqwest::{RequestBuilder, Response};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::{
    AiError, AiProvider, ChatRequest, ChatResponse, ModelInfo, REQUEST_TIMEOUT, Role, StreamEvent,
    ToolRequest, ToolResponse, Usage, check_status,
};
use crate::settings::ProviderKind;

pub struct OllamaProvider {
    http: reqwest::Client,
    base_url: String,
}

impl OllamaProvider {
    /// `base_url` es la raíz del servidor (p. ej. `http://localhost:11434`),
    /// con o sin `/` final. El cliente debe traer `connect_timeout`
    /// (`ai::http_client()` lo fija).
    pub fn new(http: reqwest::Client, base_url: String) -> Self {
        let base_url = base_url.trim_end_matches('/').to_owned();
        Self { http, base_url }
    }

    fn chat_request(&self, body: &ChatBody<'_>) -> RequestBuilder {
        self.http
            .post(format!("{}/api/chat", self.base_url))
            .json(body)
    }
}

#[async_trait]
impl AiProvider for OllamaProvider {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Ollama
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, AiError> {
        let response = self
            .http
            .get(format!("{}/api/tags", self.base_url))
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await?;
        let tags: TagsResponse = parse_json(response).await?;
        let mut models: Vec<ModelInfo> = tags
            .models
            .into_iter()
            .map(|model| ModelInfo {
                id: model.name,
                display_name: None,
            })
            .collect();
        models.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(models)
    }

    async fn complete(&self, req: ChatRequest) -> Result<ChatResponse, AiError> {
        let body = ChatBody::new(&req, false);
        let response = self
            .chat_request(&body)
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await?;
        let reply: ChatLine = parse_json(response).await?;
        let usage = reply.usage();
        Ok(ChatResponse {
            text: reply
                .message
                .map(|message| message.content)
                .unwrap_or_default(),
            usage,
        })
    }

    async fn stream(
        &self,
        req: ChatRequest,
    ) -> Result<BoxStream<'static, Result<StreamEvent, AiError>>, AiError> {
        let body = ChatBody::new(&req, true);
        // Sin `.timeout`: el cliente ya corta por inactividad y un stream largo
        // puede durar más que REQUEST_TIMEOUT.
        let response = check_status(self.chat_request(&body).send().await?).await?;
        Ok(stream_events(response))
    }

    /// Pendiente: las llamadas a herramientas llegan en un task posterior.
    async fn complete_with_tools(&self, _req: ToolRequest) -> Result<ToolResponse, AiError> {
        Err(AiError::ToolsUnsupported)
    }
}

// --- Petición ---

#[derive(Serialize)]
struct ChatBody<'a> {
    model: &'a str,
    messages: Vec<WireMessage<'a>>,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<&'a serde_json::Value>,
}

#[derive(Serialize)]
struct WireMessage<'a> {
    role: &'static str,
    content: &'a str,
}

impl<'a> ChatBody<'a> {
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
            stream,
            format: req.json_schema.as_ref(),
        }
    }
}

// --- Respuesta ---

/// Respuesta de `/api/chat` sin streaming o una línea NDJSON del streaming.
#[derive(Deserialize)]
struct ChatLine {
    message: Option<ReplyMessage>,
    #[serde(default)]
    done: bool,
    prompt_eval_count: Option<u64>,
    eval_count: Option<u64>,
    /// Forma del error dentro del stream de Ollama.
    error: Option<String>,
}

#[derive(Deserialize)]
struct ReplyMessage {
    #[serde(default)]
    content: String,
}

impl ChatLine {
    fn usage(&self) -> Usage {
        Usage {
            input_tokens: self.prompt_eval_count.unwrap_or(0),
            cached_input_tokens: 0,
            output_tokens: self.eval_count.unwrap_or(0),
        }
    }
}

#[derive(Deserialize)]
struct TagsResponse {
    models: Vec<WireModel>,
}

#[derive(Deserialize)]
struct WireModel {
    name: String,
}

async fn parse_json<T: DeserializeOwned>(response: Response) -> Result<T, AiError> {
    Ok(check_status(response).await?.json().await?)
}

// --- Streaming ---

/// Convierte el cuerpo NDJSON en eventos. El stream termina tras el primer
/// `Done` o el primer error; si el cuerpo acaba antes de la línea con
/// `done: true`, emite un error.
fn stream_events(response: Response) -> BoxStream<'static, Result<StreamEvent, AiError>> {
    let mut lines = LineBuffer::default();
    response
        .bytes_stream()
        .map(Some)
        .chain(stream::once(future::ready(None)))
        .map(move |chunk| match chunk {
            Some(Ok(chunk)) => lines
                .push(&chunk)
                .iter()
                .filter_map(|l| decode_line(l))
                .collect(),
            Some(Err(err)) => vec![Err(err.into())],
            // Fin del cuerpo: última línea sin salto y, si no hubo `Done`
            // (el `scan` corta tras él), el stream estaba truncado.
            None => {
                let mut tail: Vec<_> = lines
                    .finish()
                    .iter()
                    .filter_map(|l| decode_line(l))
                    .collect();
                tail.push(Err(AiError::InvalidResponse(
                    "el stream terminó sin done: true".into(),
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

fn decode_line(line: &str) -> Option<Result<StreamEvent, AiError>> {
    let line: ChatLine = match serde_json::from_str(line) {
        Ok(line) => line,
        Err(err) => {
            return Some(Err(AiError::InvalidResponse(format!(
                "línea NDJSON no válida: {err}"
            ))));
        }
    };
    if let Some(error) = line.error {
        return Some(Err(AiError::InvalidResponse(error)));
    }
    if line.done {
        return Some(Ok(StreamEvent::Done(line.usage())));
    }
    line.message
        .map(|message| message.content)
        .filter(|text| !text.is_empty())
        .map(|text| Ok(StreamEvent::TextDelta(text)))
}

/// Acumula bytes y devuelve solo líneas completas. Decodifica UTF-8 por línea,
/// así un carácter multibyte partido entre chunks no se corrompe.
#[derive(Default)]
struct LineBuffer {
    pending: Vec<u8>,
}

impl LineBuffer {
    /// Devuelve las líneas completadas por `chunk`, sin el salto y sin vacías.
    fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        self.pending.extend_from_slice(chunk);
        let mut lines = Vec::new();
        while let Some(end) = self.pending.iter().position(|&byte| byte == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=end).collect();
            lines.extend(decode(&line[..end]));
        }
        lines
    }

    /// Devuelve la última línea si el cuerpo acabó sin salto final.
    fn finish(&mut self) -> Vec<String> {
        decode(&std::mem::take(&mut self.pending))
            .into_iter()
            .collect()
    }
}

fn decode(bytes: &[u8]) -> Option<String> {
    let line = String::from_utf8_lossy(bytes);
    let line = line.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_split_across_chunks() {
        let mut buffer = LineBuffer::default();
        assert!(buffer.push(b"{\"a\":").is_empty());
        assert_eq!(buffer.push(b"1}\n{\"b\""), vec!["{\"a\":1}"]);
        assert_eq!(buffer.push(b":2}\r\n\n"), vec!["{\"b\":2}"]);
    }

    #[test]
    fn multibyte_char_split_across_chunks() {
        let bytes = "ñandú\n".as_bytes();
        let mut buffer = LineBuffer::default();
        // 'ñ' ocupa los bytes 0..2: se corta por la mitad.
        assert!(buffer.push(&bytes[..1]).is_empty());
        assert_eq!(buffer.push(&bytes[1..]), vec!["ñandú"]);
    }

    #[test]
    fn final_line_without_newline_is_flushed() {
        let mut buffer = LineBuffer::default();
        assert_eq!(buffer.push(b"uno\ndos"), vec!["uno"]);
        assert_eq!(buffer.finish(), vec!["dos"]);
        assert!(buffer.finish().is_empty());
    }
}
