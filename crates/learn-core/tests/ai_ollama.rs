use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use futures::StreamExt;
use learn_core::ai::ollama::OllamaProvider;
use learn_core::ai::{
    AiError, AiProvider, ChatMessage, ChatRequest, ModelInfo, Role, StreamEvent, Usage, http_client,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn provider(server: &MockServer) -> OllamaProvider {
    OllamaProvider::new(http_client(), server.uri())
}

fn request() -> ChatRequest {
    ChatRequest {
        model: "llama3".into(),
        system: Some("Eres un tutor.".into()),
        messages: vec![ChatMessage {
            role: Role::User,
            content: "Hola".into(),
        }],
        max_tokens: None,
        json_schema: None,
    }
}

async fn received_body(server: &MockServer) -> Value {
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    serde_json::from_slice(&requests[0].body).unwrap()
}

#[tokio::test]
async fn complete_parses_message() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "model": "llama3",
            "message": {"role": "assistant", "content": "Hola"},
            "done": true,
            "prompt_eval_count": 5,
            "eval_count": 2
        })))
        .expect(1)
        .mount(&server)
        .await;

    let response = provider(&server).complete(request()).await.unwrap();

    assert_eq!(response.text, "Hola");
    assert_eq!(
        response.usage,
        Usage {
            input_tokens: 5,
            cached_input_tokens: 0,
            output_tokens: 2
        }
    );
    let body = received_body(&server).await;
    assert_eq!(body["model"], "llama3");
    assert_eq!(body["stream"], false);
    assert_eq!(
        body["messages"],
        json!([
            {"role": "system", "content": "Eres un tutor."},
            {"role": "user", "content": "Hola"}
        ])
    );
    assert!(body.get("format").is_none());
}

#[tokio::test]
async fn complete_missing_counts_are_zero_and_schema_goes_in_format() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "message": {"role": "assistant", "content": "{}"},
            "done": true
        })))
        .mount(&server)
        .await;

    let schema = json!({"type": "object"});
    let mut req = request();
    req.json_schema = Some(schema.clone());
    let response = provider(&server).complete(req).await.unwrap();

    assert_eq!(response.usage, Usage::default());
    assert_eq!(received_body(&server).await["format"], schema);
}

#[tokio::test]
async fn complete_http_error_is_mapped() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(404).set_body_string("model not found"))
        .mount(&server)
        .await;

    let err = provider(&server).complete(request()).await.unwrap_err();

    assert_eq!(
        err,
        AiError::Http {
            status: 404,
            body: "model not found".into()
        }
    );
}

#[tokio::test]
async fn base_url_trailing_slash_is_normalised() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"models": []})))
        .expect(1)
        .mount(&server)
        .await;

    let provider = OllamaProvider::new(http_client(), format!("{}/", server.uri()));

    assert_eq!(provider.list_models().await.unwrap(), vec![]);
}

#[tokio::test]
async fn list_models_from_tags() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "models": [{"name": "mistral:7b", "size": 1}, {"name": "llama3:latest"}]
        })))
        .mount(&server)
        .await;

    let models = provider(&server).list_models().await.unwrap();

    assert_eq!(
        models,
        vec![
            ModelInfo {
                id: "llama3:latest".into(),
                display_name: None
            },
            ModelInfo {
                id: "mistral:7b".into(),
                display_name: None
            },
        ]
    );
}

#[tokio::test]
async fn unreachable_base_url_is_network_error_fast() {
    let provider = OllamaProvider::new(http_client(), "http://127.0.0.1:1".into());

    let result = tokio::time::timeout(Duration::from_secs(10), provider.list_models())
        .await
        .expect("debe fallar rápido, sin colgarse");

    match result {
        Err(AiError::Network(msg)) => assert!(msg.contains("127.0.0.1:1"), "{msg}"),
        other => panic!("se esperaba Network, llegó {other:?}"),
    }
}

// --- Streaming ---

async fn collect_stream(provider: &OllamaProvider) -> Vec<Result<StreamEvent, AiError>> {
    provider.stream(request()).await.unwrap().collect().await
}

async fn stream_body(body: &str) -> Vec<Result<StreamEvent, AiError>> {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_string(body))
        .mount(&server)
        .await;
    let events = collect_stream(&provider(&server)).await;
    assert_eq!(received_body(&server).await["stream"], true);
    events
}

fn delta(text: &str) -> Result<StreamEvent, AiError> {
    Ok(StreamEvent::TextDelta(text.into()))
}

#[tokio::test]
async fn stream_deltas_then_done() {
    let body = concat!(
        r#"{"message":{"role":"assistant","content":"Ho"},"done":false}"#,
        "\n",
        r#"{"message":{"role":"assistant","content":""},"done":false}"#,
        "\n",
        r#"{"message":{"role":"assistant","content":"la"},"done":false}"#,
        "\n",
        r#"{"message":{"role":"assistant","content":""},"done":true,"prompt_eval_count":4,"eval_count":3}"#,
        "\n",
    );

    assert_eq!(
        stream_body(body).await,
        vec![
            delta("Ho"),
            delta("la"),
            Ok(StreamEvent::Done(Usage {
                input_tokens: 4,
                cached_input_tokens: 0,
                output_tokens: 3
            })),
        ]
    );
}

#[tokio::test]
async fn stream_final_line_without_newline() {
    let body = concat!(
        r#"{"message":{"content":"a"},"done":false}"#,
        "\n",
        r#"{"message":{"content":""},"done":true}"#,
    );

    assert_eq!(
        stream_body(body).await,
        vec![delta("a"), Ok(StreamEvent::Done(Usage::default()))]
    );
}

#[tokio::test]
async fn stream_error_line_is_invalid_response() {
    let body = concat!(
        r#"{"message":{"content":"a"},"done":false}"#,
        "\n",
        r#"{"error":"model runner crashed"}"#,
        "\n",
    );

    assert_eq!(
        stream_body(body).await,
        vec![
            delta("a"),
            Err(AiError::InvalidResponse("model runner crashed".into()))
        ]
    );
}

#[tokio::test]
async fn stream_without_done_is_invalid_response() {
    let body = concat!(r#"{"message":{"content":"a"},"done":false}"#, "\n");

    let events = stream_body(body).await;

    assert_eq!(events.len(), 2);
    assert_eq!(events[0], delta("a"));
    assert!(matches!(events[1], Err(AiError::InvalidResponse(_))));
}

#[tokio::test]
async fn stream_http_error_is_mapped() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
        .mount(&server)
        .await;

    let result = provider(&server).stream(request()).await;

    match result {
        Err(err) => assert_eq!(
            err,
            AiError::Http {
                status: 500,
                body: "boom".into()
            }
        ),
        Ok(_) => panic!("se esperaba un error HTTP"),
    }
}

/// Servidor HTTP mínimo que envía el cuerpo en chunks reales (con pausa
/// entre ellos) para que una línea NDJSON llegue partida por la red.
fn serve_chunks(chunks: Vec<&'static [u8]>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut buf = [0u8; 4096];
        let _ = socket.read(&mut buf);
        socket
            .write_all(
                b"HTTP/1.1 200 OK\r\ncontent-type: application/x-ndjson\r\ntransfer-encoding: chunked\r\n\r\n",
            )
            .unwrap();
        for chunk in chunks {
            socket
                .write_all(format!("{:x}\r\n", chunk.len()).as_bytes())
                .unwrap();
            socket.write_all(chunk).unwrap();
            socket.write_all(b"\r\n").unwrap();
            socket.flush().unwrap();
            std::thread::sleep(Duration::from_millis(100));
        }
        socket.write_all(b"0\r\n\r\n").unwrap();
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn stream_ndjson_split_lines() {
    let base = serve_chunks(vec![
        b"{\"message\":{\"content\":\"Ho\"},\"do",
        b"ne\":false}\n{\"message\":{\"content\":\"\xC3",
        b"\xA1\"},\"done\":false}\n{\"message\":{\"content\":\"\"},\"done\":true,\"eval_count\":2}\n",
    ]);

    let events = collect_stream(&OllamaProvider::new(http_client(), base)).await;

    assert_eq!(
        events,
        vec![
            delta("Ho"),
            delta("á"),
            Ok(StreamEvent::Done(Usage {
                input_tokens: 0,
                cached_input_tokens: 0,
                output_tokens: 2
            })),
        ]
    );
}
