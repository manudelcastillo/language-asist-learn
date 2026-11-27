//! Timeouts de los dos clientes HTTP, con valores pequeños inyectados: la
//! respuesta sin streaming solo manda cabeceras al terminar de generar, así
//! que no puede tener timeout de lectura; el streaming sí lo tiene.

use std::time::Duration;

use futures::StreamExt;
use learn_core::ai::anthropic::AnthropicProvider;
use learn_core::ai::{
    AiError, AiProvider, ChatMessage, ChatRequest, HttpClients, HttpTimeouts, Role,
};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Cabeceras que tardan más que el timeout de lectura del streaming.
const HEADER_DELAY: Duration = Duration::from_millis(400);

fn timeouts() -> HttpTimeouts {
    HttpTimeouts {
        connect: Duration::from_secs(5),
        stream_idle: Duration::from_millis(100),
        request: Duration::from_secs(5),
        long_request: Duration::from_secs(5),
    }
}

fn request() -> ChatRequest {
    ChatRequest {
        model: "m".into(),
        system: None,
        messages: vec![ChatMessage {
            role: Role::User,
            content: "Hola".into(),
        }],
        max_tokens: None,
        json_schema: None,
    }
}

async fn slow_server(body: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(body.set_delay(HEADER_DELAY))
        .mount(&server)
        .await;
    server
}

fn message_body() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "content": [{"type": "text", "text": "Listo"}],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 1, "output_tokens": 1}
    }))
}

#[tokio::test]
async fn non_streaming_waits_for_late_headers_beyond_the_stream_idle_timeout() {
    let server = slow_server(message_body()).await;
    let provider = AnthropicProvider::new(HttpClients::new(timeouts()), server.uri(), "k".into());
    let response = provider.complete(request()).await.unwrap();
    assert_eq!(response.text, "Listo");
}

#[tokio::test]
async fn non_streaming_uses_its_own_total_timeout() {
    let server = slow_server(message_body()).await;
    let clients = HttpClients::new(HttpTimeouts {
        long_request: Duration::from_millis(100),
        ..timeouts()
    });
    let provider = AnthropicProvider::new(clients, server.uri(), "k".into());
    assert_eq!(
        provider.complete(request()).await.unwrap_err(),
        AiError::Timeout
    );
}

#[tokio::test]
async fn stalled_stream_still_times_out() {
    let server = slow_server(
        ResponseTemplate::new(200)
            .insert_header("content-type", "text/event-stream")
            .set_body_string("event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n"),
    )
    .await;
    let provider = AnthropicProvider::new(HttpClients::new(timeouts()), server.uri(), "k".into());
    let result = match provider.stream(request()).await {
        Ok(stream) => stream
            .collect::<Vec<_>>()
            .await
            .into_iter()
            .find_map(Result::err),
        Err(err) => Some(err),
    };
    assert_eq!(result, Some(AiError::Timeout));
}
