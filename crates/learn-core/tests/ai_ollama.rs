use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::Duration;

use futures::StreamExt;
use learn_core::ai::ollama::OllamaProvider;
use learn_core::ai::{
    AgentMessage, AiError, AiProvider, ChatMessage, ChatRequest, ModelInfo, Role, StreamEvent,
    ToolCall, ToolRequest, ToolResult, ToolSpec, Usage, http_clients,
};
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn provider(server: &MockServer) -> OllamaProvider {
    OllamaProvider::new(http_clients(), server.uri())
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

    let provider = OllamaProvider::new(http_clients(), format!("{}/", server.uri()));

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
    let provider = OllamaProvider::new(http_clients(), "http://127.0.0.1:1".into());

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
            Ok(StreamEvent::Done {
                usage: Usage {
                    input_tokens: 4,
                    cached_input_tokens: 0,
                    output_tokens: 3
                },
                truncated: false
            }),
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
        vec![
            delta("a"),
            Ok(StreamEvent::Done {
                usage: Usage::default(),
                truncated: false
            })
        ]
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

    let events = collect_stream(&OllamaProvider::new(http_clients(), base)).await;

    assert_eq!(
        events,
        vec![
            delta("Ho"),
            delta("á"),
            Ok(StreamEvent::Done {
                usage: Usage {
                    input_tokens: 0,
                    cached_input_tokens: 0,
                    output_tokens: 2
                },
                truncated: false
            }),
        ]
    );
}

// --- Herramientas ---

fn tool_request(messages: Vec<AgentMessage>) -> ToolRequest {
    ToolRequest {
        model: "llama3".into(),
        system: Some("Explora el repo.".into()),
        messages,
        tools: vec![ToolSpec {
            name: "read_file".into(),
            description: "Lee un archivo".into(),
            input_schema: json!({
                "type": "object",
                "properties": {"path": {"type": "string"}},
                "required": ["path"]
            }),
        }],
        max_tokens: None,
        context_tokens: Some(32_768),
    }
}

fn tool_text_response() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "message": {"role": "assistant", "content": "Listo"},
        "done": true,
        "prompt_eval_count": 5,
        "eval_count": 2
    }))
}

async fn mount_chat(server: &MockServer, response: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(response)
        .mount(server)
        .await;
}

#[tokio::test]
async fn tools_request_sets_num_ctx() {
    let server = MockServer::start().await;
    mount_chat(&server, tool_text_response()).await;

    let response = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap();

    assert_eq!(response.text, "Listo");
    assert_eq!(response.raw, None);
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
    assert_eq!(body["options"], json!({"num_ctx": 32768}));
    assert_eq!(
        body["messages"],
        json!([
            {"role": "system", "content": "Explora el repo."},
            {"role": "user", "content": "Hola"}
        ])
    );
    assert_eq!(
        body["tools"],
        json!([{
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Lee un archivo",
                "parameters": {
                    "type": "object",
                    "properties": {"path": {"type": "string"}},
                    "required": ["path"]
                }
            }
        }])
    );
}

#[tokio::test]
async fn tools_response_generates_ids() {
    let server = MockServer::start().await;
    mount_chat(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "message": {
                "role": "assistant",
                "content": "",
                "tool_calls": [
                    {"function": {"name": "read_file", "arguments": {"path": "a.rs"}}},
                    {"function": {"name": "list_dir", "arguments": {"path": "."}}}
                ]
            },
            "done": true
        })),
    )
    .await;

    let response = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap();

    assert_eq!(
        response.tool_calls,
        vec![
            ToolCall {
                id: "call_0".into(),
                name: "read_file".into(),
                input: json!({"path": "a.rs"})
            },
            ToolCall {
                id: "call_1".into(),
                name: "list_dir".into(),
                input: json!({"path": "."})
            },
        ]
    );
}

#[tokio::test]
async fn tool_results_use_tool_name() {
    let server = MockServer::start().await;
    mount_chat(&server, tool_text_response()).await;

    let call = |id: &str| ToolCall {
        id: id.into(),
        name: "read_file".into(),
        input: json!({"path": "a.rs"}),
    };
    let messages = vec![
        AgentMessage::User("Hola".into()),
        AgentMessage::Assistant {
            text: "Miro.".into(),
            tool_calls: vec![call("call_0"), call("call_1")],
            raw: Some(json!({"ignorado": true})),
        },
        AgentMessage::ToolResults(vec![
            ToolResult {
                call_id: "call_0".into(),
                name: "read_file".into(),
                content: "fn main() {}".into(),
                is_error: false,
            },
            ToolResult {
                call_id: "call_1".into(),
                name: "read_file".into(),
                content: "fuera del repo".into(),
                is_error: true,
            },
        ]),
        AgentMessage::Assistant {
            text: "Hecho".into(),
            tool_calls: vec![],
            raw: None,
        },
    ];
    provider(&server)
        .complete_with_tools(tool_request(messages))
        .await
        .unwrap();

    let body = received_body(&server).await;
    assert_eq!(
        body["messages"],
        json!([
            {"role": "system", "content": "Explora el repo."},
            {"role": "user", "content": "Hola"},
            {
                "role": "assistant",
                "content": "Miro.",
                "tool_calls": [
                    {"function": {"name": "read_file", "arguments": {"path": "a.rs"}}},
                    {"function": {"name": "read_file", "arguments": {"path": "a.rs"}}}
                ]
            },
            {"role": "tool", "tool_name": "read_file", "content": "fn main() {}"},
            {"role": "tool", "tool_name": "read_file", "content": "ERROR: fuera del repo"},
            {"role": "assistant", "content": "Hecho"}
        ])
    );
}

#[tokio::test]
async fn does_not_support_tools_is_tools_unsupported() {
    let server = MockServer::start().await;
    mount_chat(
        &server,
        ResponseTemplate::new(400).set_body_json(
            json!({"error": "registry.ollama.ai/library/gemma does not support tools"}),
        ),
    )
    .await;
    let err = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap_err();
    assert_eq!(err, AiError::ToolsUnsupported);

    let server = MockServer::start().await;
    mount_chat(
        &server,
        ResponseTemplate::new(400).set_body_json(json!({"error": "bad request"})),
    )
    .await;
    let err = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap_err();
    assert!(matches!(err, AiError::Http { status: 400, .. }), "{err:?}");
}

#[tokio::test]
async fn max_tokens_becomes_num_predict() {
    let server = MockServer::start().await;
    mount_chat(&server, tool_text_response()).await;
    let mut req = request();
    req.max_tokens = Some(300);
    provider(&server).complete(req).await.unwrap();
    assert_eq!(
        received_body(&server).await["options"],
        json!({"num_ctx": 32768, "num_predict": 300})
    );

    // También en streaming.
    let server = MockServer::start().await;
    mount_chat(
        &server,
        ResponseTemplate::new(200).set_body_string("{\"done\":true}\n"),
    )
    .await;
    let mut req = request();
    req.max_tokens = Some(300);
    let _: Vec<_> = provider(&server).stream(req).await.unwrap().collect().await;
    assert_eq!(
        received_body(&server).await["options"],
        json!({"num_ctx": 32768, "num_predict": 300})
    );

    // Con herramientas, junto a `num_ctx`.
    let server = MockServer::start().await;
    mount_chat(&server, tool_text_response()).await;
    let mut req = tool_request(vec![AgentMessage::User("Hola".into())]);
    req.max_tokens = Some(300);
    provider(&server).complete_with_tools(req).await.unwrap();
    assert_eq!(
        received_body(&server).await["options"],
        json!({"num_ctx": 32768, "num_predict": 300})
    );
}

#[tokio::test]
async fn every_request_sets_num_ctx() {
    // `complete` sin `max_tokens`.
    let server = MockServer::start().await;
    mount_chat(&server, tool_text_response()).await;
    provider(&server).complete(request()).await.unwrap();
    assert_eq!(
        received_body(&server).await["options"],
        json!({"num_ctx": 32768})
    );

    // `stream` sin `max_tokens`.
    let server = MockServer::start().await;
    mount_chat(
        &server,
        ResponseTemplate::new(200).set_body_string("{\"done\":true}\n"),
    )
    .await;
    let _: Vec<_> = provider(&server)
        .stream(request())
        .await
        .unwrap()
        .collect()
        .await;
    assert_eq!(
        received_body(&server).await["options"],
        json!({"num_ctx": 32768})
    );

    // Con herramientas y sin ventana pedida, la de siempre.
    let server = MockServer::start().await;
    mount_chat(&server, tool_text_response()).await;
    let mut req = tool_request(vec![AgentMessage::User("Hola".into())]);
    req.context_tokens = None;
    provider(&server).complete_with_tools(req).await.unwrap();
    assert_eq!(
        received_body(&server).await["options"],
        json!({"num_ctx": 32768})
    );

    // Si la petición pide otra ventana, se respeta.
    let server = MockServer::start().await;
    mount_chat(&server, tool_text_response()).await;
    let mut req = tool_request(vec![AgentMessage::User("Hola".into())]);
    req.context_tokens = Some(8_192);
    provider(&server).complete_with_tools(req).await.unwrap();
    assert_eq!(
        received_body(&server).await["options"],
        json!({"num_ctx": 8192})
    );
}

#[tokio::test]
async fn complete_error_field_on_200_is_invalid_response() {
    let server = MockServer::start().await;
    mount_chat(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({"error": "model runner crashed"})),
    )
    .await;
    let err = provider(&server).complete(request()).await.unwrap_err();
    assert_eq!(err, AiError::InvalidResponse("model runner crashed".into()));
}

#[tokio::test]
async fn tools_length_done_reason_is_truncated() {
    for (done_reason, truncated) in [
        (json!("length"), true),
        (json!("stop"), false),
        (Value::Null, false),
    ] {
        let server = MockServer::start().await;
        mount_chat(
            &server,
            ResponseTemplate::new(200).set_body_json(json!({
                "message": {"role": "assistant", "content": "Lis"},
                "done": true,
                "done_reason": done_reason,
                "prompt_eval_count": 5,
                "eval_count": 2
            })),
        )
        .await;
        let response = provider(&server)
            .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
            .await
            .unwrap();
        assert_eq!(response.truncated, truncated, "{done_reason}");
    }
}

#[tokio::test]
async fn complete_flags_a_cut_off_answer() {
    let server = MockServer::start().await;
    let reply = |reason: &str| {
        ResponseTemplate::new(200).set_body_json(json!({
            "model": "llama3",
            "message": {"role": "assistant", "content": "{\"a\": "},
            "done": true,
            "done_reason": reason,
            "prompt_eval_count": 5,
            "eval_count": 2
        }))
    };
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(reply("length"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(reply("stop"))
        .mount(&server)
        .await;
    let p = provider(&server);
    let cut = p.complete(request()).await.unwrap();
    assert!(cut.truncated);
    assert_eq!(cut.usage.output_tokens, 2);
    assert!(!p.complete(request()).await.unwrap().truncated);
}

#[tokio::test]
async fn stream_cut_by_length_is_truncated() {
    let events = stream_body(concat!(
        "{\"message\":{\"role\":\"assistant\",\"content\":\"Ho\"},\"done\":false}\n",
        "{\"message\":{\"role\":\"assistant\",\"content\":\"\"},\"done\":true,\"done_reason\":\"length\",\"prompt_eval_count\":3,\"eval_count\":7}\n",
    ))
    .await;
    assert_eq!(
        events,
        vec![
            delta("Ho"),
            Ok(StreamEvent::Done {
                usage: Usage {
                    input_tokens: 3,
                    cached_input_tokens: 0,
                    output_tokens: 7
                },
                truncated: true
            }),
        ]
    );
}

#[tokio::test]
async fn stream_output_limit_400_is_recognised_for_a_retry() {
    // Ollama no suele rechazar `num_predict`, pero un servidor o proxy
    // delante puede hacerlo con un 400 que lo nombra.
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(400).set_body_json(
            json!({"error": "num_predict 32000 exceeds the model's maximum output tokens"}),
        ))
        .mount(&server)
        .await;
    let mut req = request();
    req.max_tokens = Some(32_000);
    let err = provider(&server).stream(req).await.err().unwrap();
    assert!(learn_core::ai::is_output_limit_error(&err), "{err:?}");
    assert_eq!(
        received_body(&server).await["options"]["num_predict"],
        32000
    );
}
