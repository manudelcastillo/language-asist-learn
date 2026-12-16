//! Tipos comunes a todos los proveedores de IA y el contrato [`AiProvider`].

pub mod anthropic;
pub mod factory;
pub mod json;
pub mod ollama;
pub mod openai;
pub mod sse;
pub mod tools;

use std::error::Error as _;
use std::time::Duration;

use async_trait::async_trait;
use futures::stream::BoxStream;
use reqwest::header::RETRY_AFTER;
use serde::{Deserialize, Serialize};

use crate::settings::ProviderKind;

pub use tools::{AgentMessage, ToolCall, ToolRequest, ToolResponse, ToolResult, ToolSpec};

/// Longitud máxima (en caracteres) del cuerpo de error HTTP que se conserva.
const MAX_ERROR_BODY_CHARS: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChatRequest {
    pub model: String,
    pub system: Option<String>,
    pub messages: Vec<ChatMessage>,
    pub max_tokens: Option<u32>,
    pub json_schema: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    /// Tokens de entrada a precio normal (incluye los que se escriben en caché).
    pub input_tokens: u64,
    /// Tokens de entrada leídos de la caché de prompts.
    #[serde(default)]
    pub cached_input_tokens: u64,
    pub output_tokens: u64,
}

impl Usage {
    /// Entrada equivalente para los topes: la normal más una décima parte de
    /// la leída de caché.
    pub fn equivalent_input(&self) -> u64 {
        self.input_tokens + self.cached_input_tokens / 10
    }
}

impl std::ops::Add for Usage {
    type Output = Usage;

    fn add(self, other: Usage) -> Usage {
        Usage {
            input_tokens: self.input_tokens + other.input_tokens,
            cached_input_tokens: self.cached_input_tokens + other.cached_input_tokens,
            output_tokens: self.output_tokens + other.output_tokens,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatResponse {
    pub text: String,
    pub usage: Usage,
    /// La respuesta se cortó por el tope de tokens de salida.
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamEvent {
    TextDelta(String),
    /// Uso conocido antes del final (p. ej. la entrada, al empezar): si el
    /// stream falla después, es lo que se gastó. `Done` trae el definitivo.
    Usage(Usage),
    /// Fin de la respuesta, con su uso. `truncated` si se cortó por el tope
    /// de tokens de salida.
    Done {
        usage: Usage,
        truncated: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: String,
    pub display_name: Option<String>,
}

/// Contrato común de los proveedores de IA (Anthropic, OpenAI, Ollama).
#[async_trait]
pub trait AiProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;

    async fn list_models(&self) -> Result<Vec<ModelInfo>, AiError>;

    async fn complete(&self, req: ChatRequest) -> Result<ChatResponse, AiError>;

    async fn stream(
        &self,
        req: ChatRequest,
    ) -> Result<BoxStream<'static, Result<StreamEvent, AiError>>, AiError>;

    /// Un turno con herramientas: el modelo responde con texto, con llamadas a
    /// herramientas o con ambos. Sin streaming.
    async fn complete_with_tools(&self, req: ToolRequest) -> Result<ToolResponse, AiError>;
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AiError {
    #[error("la API key no es válida o no tiene permisos")]
    Auth,
    #[error("límite de peticiones alcanzado{}", retry_after_text(*retry_after_secs))]
    RateLimited { retry_after_secs: Option<u64> },
    #[error("error de red: {0}")]
    Network(String),
    #[error("la petición tardó demasiado")]
    Timeout,
    #[error("el modelo se negó a responder")]
    Refusal,
    #[error("respuesta no válida: {0}")]
    InvalidResponse(String),
    #[error("error HTTP {status}: {body}")]
    Http { status: u16, body: String },
    #[error("este proveedor no admite llamadas a herramientas")]
    ToolsUnsupported,
    #[error("la respuesta de la IA se cortó por longitud")]
    Truncated,
}

fn retry_after_text(retry_after_secs: Option<u64>) -> String {
    match retry_after_secs {
        Some(secs) => format!("; reintenta en {secs} s"),
        None => String::new(),
    }
}

impl AiError {
    /// Sufijo estable del tipo de error (camelCase); `Error::kind` le antepone `ai.`.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            AiError::Auth => "auth",
            AiError::RateLimited { .. } => "rateLimited",
            AiError::Network(_) => "network",
            AiError::Timeout => "timeout",
            AiError::Refusal => "refusal",
            AiError::InvalidResponse(_) => "invalidResponse",
            AiError::Http { .. } => "http",
            AiError::ToolsUnsupported => "toolsUnsupported",
            AiError::Truncated => "truncated",
        }
    }
}

impl From<reqwest::Error> for AiError {
    fn from(err: reqwest::Error) -> Self {
        // Un timeout de conexión es a la vez `is_connect` e `is_timeout`: se
        // trata como error de red para que el mensaje lleve la URL (host
        // inalcanzable), no como una petición lenta.
        if err.is_timeout() && !err.is_connect() {
            return AiError::Timeout;
        }
        let url = err.url().map(redact_url);
        let is_decode = err.is_decode();
        let err = err.without_url();
        // El Display de reqwest es genérico ("error sending request"); la causa
        // útil (p. ej. "Connection refused") está en la cadena de `source`.
        let mut message = err.to_string();
        let mut source = err.source();
        while let Some(cause) = source {
            message.push_str(": ");
            message.push_str(&cause.to_string());
            source = cause.source();
        }
        if let Some(url) = url {
            message.push_str(&format!(" ({url})"));
        }
        if is_decode {
            AiError::InvalidResponse(message)
        } else {
            AiError::Network(message)
        }
    }
}

/// URL apta para mensajes de error: sin usuario, contraseña, query ni
/// fragmento, que pueden llevar credenciales.
fn redact_url(url: &reqwest::Url) -> String {
    let mut url = url.clone();
    // Solo falla con URLs sin host (p. ej. `data:`), que no tienen userinfo.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_query(None);
    url.set_fragment(None);
    url.to_string()
}

/// Mapea un estado HTTP no exitoso al error correspondiente.
pub fn map_status(status: u16, body: String, retry_after: Option<u64>) -> AiError {
    match status {
        401 | 403 => AiError::Auth,
        429 => AiError::RateLimited {
            retry_after_secs: retry_after,
        },
        _ => AiError::Http {
            status,
            body: truncate_chars(body, MAX_ERROR_BODY_CHARS),
        },
    }
}

/// Devuelve la respuesta si es 2xx; si no, la convierte con [`map_status`].
pub(crate) async fn check_status(resp: reqwest::Response) -> Result<reqwest::Response, AiError> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let retry_after = resp
        .headers()
        .get(RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse().ok());
    let body = resp.text().await.unwrap_or_default();
    Err(map_status(status.as_u16(), body, retry_after))
}

/// Lee como JSON una respuesta 2xx; si no lo es, el error de [`check_status`].
pub(crate) async fn parse_json<T: serde::de::DeserializeOwned>(
    resp: reqwest::Response,
) -> Result<T, AiError> {
    Ok(check_status(resp).await?.json().await?)
}

/// Convierte el cuerpo de una respuesta en eventos. `decode` recibe cada
/// trozo de bytes y, al acabar el cuerpo, `None` para lo que quedó a medias.
/// El stream termina tras el primer `Done` o el primer error; si el cuerpo
/// acaba antes del `Done`, emite `InvalidResponse(missing_end)`.
pub(crate) fn stream_events(
    resp: reqwest::Response,
    missing_end: &'static str,
    mut decode: impl FnMut(Option<&[u8]>) -> Vec<Result<StreamEvent, AiError>> + Send + 'static,
) -> BoxStream<'static, Result<StreamEvent, AiError>> {
    use futures::{StreamExt, future, stream};
    resp.bytes_stream()
        .map(Some)
        .chain(stream::once(future::ready(None)))
        .map(move |chunk| match chunk {
            Some(Ok(chunk)) => decode(Some(&chunk)),
            Some(Err(err)) => vec![Err(err.into())],
            // Fin del cuerpo: lo último sin terminar y, si no hubo `Done`
            // (el `scan` corta tras él), el stream estaba truncado.
            None => {
                let mut tail = decode(None);
                tail.push(Err(AiError::InvalidResponse(missing_end.into())));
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

/// Mensajes y herramientas al estilo de Chat Completions (OpenAI y Ollama):
/// `req.system` va como primer mensaje con rol `system`, y cada mensaje del
/// agente pasa por `wire`, que es lo propio de cada API.
pub(crate) fn chat_tools_parts(
    req: &ToolRequest,
    wire: fn(&AgentMessage) -> Vec<serde_json::Value>,
) -> (Vec<serde_json::Value>, Vec<serde_json::Value>) {
    use serde_json::json;
    let system = req
        .system
        .iter()
        .map(|content| json!({"role": "system", "content": content}));
    let messages = system.chain(req.messages.iter().flat_map(wire)).collect();
    let tools = req
        .tools
        .iter()
        .map(|tool| {
            json!({
                "type": "function",
                "function": {
                    "name": tool.name,
                    "description": tool.description,
                    "parameters": tool.input_schema,
                }
            })
        })
        .collect();
    (messages, tools)
}

/// El contenido de un resultado de herramienta; con error, `ERROR: ` delante.
pub(crate) fn tool_result_text(result: &ToolResult) -> String {
    if result.is_error {
        format!("ERROR: {}", result.content)
    } else {
        result.content.clone()
    }
}

/// Si `err` es el rechazo de una petición porque pide más tokens de salida
/// de los que admite el modelo: un 400 cuyo cuerpo nombra el parámetro del
/// tope (`max_tokens`, `max_completion_tokens`, `num_predict`) o el límite
/// de tokens de salida. Quien lo recibe puede reintentar con un tope menor.
pub fn is_output_limit_error(err: &AiError) -> bool {
    let AiError::Http { status: 400, body } = err else {
        return false;
    };
    let body = body.to_ascii_lowercase();
    [
        "max_tokens",
        "max_completion_tokens",
        "num_predict",
        "output token",
        "completion tokens",
    ]
    .iter()
    .any(|needle| body.contains(needle))
}

fn truncate_chars(mut text: String, max_chars: usize) -> String {
    if let Some((byte_index, _)) = text.char_indices().nth(max_chars) {
        text.truncate(byte_index);
    }
    text
}

/// Timeout de conexión de los dos clientes HTTP.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Timeout de inactividad entre lecturas del cliente de streaming.
pub const STREAM_IDLE_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout total de las peticiones cortas sin streaming (`list_models`).
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

/// Timeout total de las peticiones sin streaming que generan mucho texto o
/// llevan un historial largo: `complete` (p. ej. un plan) y
/// `complete_with_tools` (cada turno de una exploración).
pub const LONG_REQUEST_TIMEOUT: Duration = Duration::from_secs(600);

/// Los timeouts de [`HttpClients`]. Los tests inyectan valores pequeños.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HttpTimeouts {
    pub connect: Duration,
    /// Inactividad entre lecturas, solo en streaming.
    pub stream_idle: Duration,
    /// Total de una petición corta sin streaming.
    pub request: Duration,
    /// Total de una petición larga sin streaming.
    pub long_request: Duration,
}

impl Default for HttpTimeouts {
    fn default() -> Self {
        HttpTimeouts {
            connect: CONNECT_TIMEOUT,
            stream_idle: STREAM_IDLE_TIMEOUT,
            request: REQUEST_TIMEOUT,
            long_request: LONG_REQUEST_TIMEOUT,
        }
    }
}

/// Qué tipo de petición se hace, para elegir cliente y timeout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Call {
    /// Sin streaming y corta: `list_models`.
    Short,
    /// Sin streaming y larga: `complete` y `complete_with_tools`.
    Long,
    /// Streaming: sin timeout total.
    Stream,
}

/// Los dos clientes HTTP que comparten los proveedores.
///
/// - Streaming: timeout de conexión y de inactividad entre lecturas, sin
///   timeout total, para no cortar una respuesta larga que sigue llegando.
/// - Sin streaming: solo timeout de conexión, **sin** timeout de lectura:
///   estas respuestas no mandan ni las cabeceras hasta terminar de generar,
///   así que un timeout de lectura cortaría cualquier generación larga. Cada
///   petición lleva su timeout total (`request` o `long_request`).
#[derive(Debug, Clone)]
pub struct HttpClients {
    streaming: reqwest::Client,
    non_streaming: reqwest::Client,
    timeouts: HttpTimeouts,
}

impl HttpClients {
    pub fn new(timeouts: HttpTimeouts) -> Self {
        let builder = || {
            reqwest::Client::builder()
                .connect_timeout(timeouts.connect)
                .user_agent(concat!("language-asist-learn/", env!("CARGO_PKG_VERSION")))
        };
        let build = |b: reqwest::ClientBuilder| {
            b.build()
                .expect("configuración estática del cliente HTTP válida")
        };
        HttpClients {
            streaming: build(builder().read_timeout(timeouts.stream_idle)),
            non_streaming: build(builder()),
            timeouts,
        }
    }

    /// Una petición de tipo `call` a `url`, con su cliente y su timeout.
    pub(crate) fn request(
        &self,
        call: Call,
        method: reqwest::Method,
        url: impl reqwest::IntoUrl,
    ) -> reqwest::RequestBuilder {
        match call {
            Call::Short => self
                .non_streaming
                .request(method, url)
                .timeout(self.timeouts.request),
            Call::Long => self
                .non_streaming
                .request(method, url)
                .timeout(self.timeouts.long_request),
            Call::Stream => self.streaming.request(method, url),
        }
    }
}

/// Los clientes HTTP con los timeouts de la app.
pub fn http_clients() -> HttpClients {
    HttpClients::new(HttpTimeouts::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeouts_contract() {
        assert_eq!(REQUEST_TIMEOUT, Duration::from_secs(120));
        assert_eq!(LONG_REQUEST_TIMEOUT, Duration::from_secs(600));
        assert_eq!(CONNECT_TIMEOUT, Duration::from_secs(5));
        assert_eq!(STREAM_IDLE_TIMEOUT, Duration::from_secs(120));
        assert_eq!(
            HttpTimeouts::default(),
            HttpTimeouts {
                connect: CONNECT_TIMEOUT,
                stream_idle: STREAM_IDLE_TIMEOUT,
                request: REQUEST_TIMEOUT,
                long_request: LONG_REQUEST_TIMEOUT,
            }
        );
    }

    #[test]
    fn output_limit_errors_are_recognised() {
        let http = |status, body: &str| AiError::Http {
            status,
            body: body.into(),
        };
        for yes in [
            http(
                400,
                "max_tokens: 32000 > 16384, which is the maximum allowed number of output tokens",
            ),
            http(400, "{\"error\":{\"param\":\"max_completion_tokens\"}}"),
            http(400, "This model supports at most 16384 completion tokens"),
            http(400, "invalid num_predict"),
        ] {
            assert!(is_output_limit_error(&yes), "{yes:?}");
        }
        for no in [
            http(500, "max_tokens"),
            http(400, "messages: field required"),
            AiError::Timeout,
        ] {
            assert!(!is_output_limit_error(&no), "{no:?}");
        }
    }

    #[test]
    fn map_status_401_is_auth() {
        assert!(matches!(map_status(401, "no".into(), None), AiError::Auth));
        assert!(matches!(map_status(403, "no".into(), None), AiError::Auth));
    }

    #[test]
    fn map_status_429_is_rate_limited() {
        assert!(matches!(
            map_status(429, String::new(), Some(7)),
            AiError::RateLimited {
                retry_after_secs: Some(7)
            }
        ));
    }

    #[test]
    fn map_status_other_is_http_with_truncated_body() {
        let body = "é".repeat(600);
        match map_status(500, body, None) {
            AiError::Http { status, body } => {
                assert_eq!(status, 500);
                assert_eq!(body.chars().count(), 500);
            }
            other => panic!("inesperado: {other:?}"),
        }
    }

    #[tokio::test]
    async fn reqwest_connect_error_is_network_with_url() {
        // Puerto 9 (discard) en loopback: nadie escucha, la conexión se rechaza.
        let err = http_clients()
            .streaming
            .get("http://127.0.0.1:9/v1/models")
            .send()
            .await
            .unwrap_err();
        match AiError::from(err) {
            AiError::Network(msg) => assert!(msg.contains("127.0.0.1:9"), "{msg}"),
            other => panic!("inesperado: {other:?}"),
        }
    }

    #[tokio::test]
    async fn reqwest_connect_timeout_is_network_with_url() {
        // Dirección no enrutable: la conexión no se completa y vence el
        // timeout de conexión (5 s). Si la red la rechaza antes, también es
        // un error de conexión; en ambos casos debe ser `Network` con el host.
        let result = tokio::time::timeout(
            Duration::from_secs(10),
            http_clients()
                .streaming
                .get("http://10.255.255.1:11434/api/tags")
                .send(),
        )
        .await
        .expect("el timeout de conexión debe vencer antes de 10 s");
        match AiError::from(result.unwrap_err()) {
            AiError::Network(msg) => assert!(msg.contains("10.255.255.1:11434"), "{msg}"),
            other => panic!("inesperado: {other:?}"),
        }
    }

    #[tokio::test]
    async fn reqwest_expired_connect_timeout_is_network_not_timeout() {
        // Mismo caso con un timeout de conexión de 1 ms, para que venza seguro
        // aunque la red rechace la dirección rápido: reqwest lo marca a la vez
        // como `is_connect` y `is_timeout`, y debe ganar `Network` con la URL.
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_millis(1))
            .build()
            .unwrap();
        let err = client
            .get("http://10.255.255.1:11434/api/tags")
            .send()
            .await
            .unwrap_err();
        assert!(err.is_connect(), "{err:?}");
        match AiError::from(err) {
            AiError::Network(msg) => assert!(msg.contains("10.255.255.1:11434"), "{msg}"),
            other => panic!("inesperado: {other:?}"),
        }
    }

    #[tokio::test]
    async fn reqwest_error_url_hides_credentials_and_query() {
        let err = http_clients()
            .streaming
            .get("http://usuario:clave-secreta@127.0.0.1:9/v1/models?key=token-secreto#frag")
            .send()
            .await
            .unwrap_err();
        match AiError::from(err) {
            AiError::Network(msg) => {
                assert!(msg.contains("http://127.0.0.1:9/v1/models)"), "{msg}");
                for leaked in ["usuario", "clave-secreta", "token-secreto", "key=", "frag"] {
                    assert!(!msg.contains(leaked), "{leaked} en {msg}");
                }
            }
            other => panic!("inesperado: {other:?}"),
        }
    }

    #[test]
    fn redact_url_strips_userinfo_query_and_fragment() {
        let url =
            reqwest::Url::parse("https://u:p@api.example.com:8443/v1/models?key=s#f").unwrap();
        assert_eq!(redact_url(&url), "https://api.example.com:8443/v1/models");
    }
}
