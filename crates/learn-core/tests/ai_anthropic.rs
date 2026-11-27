use futures::StreamExt;
use learn_core::ai::anthropic::AnthropicProvider;
use learn_core::ai::{
    AgentMessage, AiError, AiProvider, ChatMessage, ChatRequest, ModelInfo, Role, StreamEvent,
    ToolCall, ToolRequest, ToolResult, ToolSpec, Usage, http_clients,
};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn provider(server: &MockServer) -> AnthropicProvider {
    AnthropicProvider::new(http_clients(), server.uri(), "k".into())
}

fn request(messages: Vec<ChatMessage>) -> ChatRequest {
    ChatRequest {
        model: "claude-opus-5-5".into(),
        system: None,
        messages,
        max_tokens: None,
        json_schema: None,
    }
}

fn user(content: &str) -> ChatMessage {
    ChatMessage {
        role: Role::User,
        content: content.into(),
    }
}

fn text_response(text: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "content": [{"type": "text", "text": text}],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 5, "output_tokens": 2}
    }))
}

/// Cuerpo JSON de la única petición recibida por el mock.
async fn received_body(server: &MockServer) -> Value {
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    serde_json::from_slice(&requests[0].body).unwrap()
}

#[tokio::test]
async fn complete_sends_headers_and_parses_text() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", "k"))
        .and(header("anthropic-version", "2026-10-21"))
        .respond_with(text_response("Hola"))
        .expect(1)
        .mount(&server)
        .await;

    let response = provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap();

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
    assert_eq!(body["model"], "claude-opus-5-5");
    assert_eq!(body["max_tokens"], 16000);
    assert_eq!(
        body["messages"],
        json!([{"role": "user", "content": "Hola"}])
    );
    assert!(body.get("stream").is_none());
    assert!(body.get("thinking").is_none());
    assert!(body.get("temperature").is_none());
    assert!(body.get("output_config").is_none());
}

#[tokio::test]
async fn complete_accepts_base_url_with_trailing_slash() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(text_response("Hola"))
        .expect(1)
        .mount(&server)
        .await;

    let provider = AnthropicProvider::new(http_clients(), format!("{}/", server.uri()), "k".into());
    let response = provider
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap();

    assert_eq!(response.text, "Hola");
}

#[tokio::test]
async fn complete_system_messages_go_to_system_field() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(text_response("ok"))
        .mount(&server)
        .await;

    let mut req = request(vec![
        ChatMessage {
            role: Role::System,
            content: "Sé breve.".into(),
        },
        user("Hola"),
        ChatMessage {
            role: Role::Assistant,
            content: "¿Qué tal?".into(),
        },
        user("Bien"),
    ]);
    req.system = Some("Eres un tutor.".into());
    req.max_tokens = Some(100);
    provider(&server).complete(req).await.unwrap();

    let body = received_body(&server).await;
    assert_eq!(body["system"], "Eres un tutor.\n\nSé breve.");
    assert_eq!(body["max_tokens"], 100);
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    assert!(messages.iter().all(|m| m["role"] != "system"));
    assert_eq!(
        messages[1],
        json!({"role": "assistant", "content": "¿Qué tal?"})
    );
}

#[tokio::test]
async fn complete_json_schema_sets_output_config() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(text_response("{\"a\":1}"))
        .mount(&server)
        .await;

    let schema = json!({"type": "object", "properties": {"a": {"type": "integer"}}});
    let mut req = request(vec![user("Dame JSON")]);
    req.json_schema = Some(schema.clone());
    provider(&server).complete(req).await.unwrap();

    let body = received_body(&server).await;
    assert_eq!(
        body["output_config"],
        json!({"format": {"type": "json_schema", "schema": schema}})
    );
}

#[tokio::test]
async fn complete_concatenates_text_blocks_and_skips_others() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [
                {"type": "thinking", "thinking": "pienso", "signature": "x"},
                {"type": "text", "text": "Ho"},
                {"type": "text", "text": "la"}
            ],
            "stop_reason": "end_turn",
            "usage": {"input_tokens": 1, "output_tokens": 1}
        })))
        .mount(&server)
        .await;

    let response = provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap();

    assert_eq!(response.text, "Hola");
}

#[tokio::test]
async fn complete_401_is_auth() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "type": "error",
            "error": {"type": "authentication_error", "message": "invalid x-api-key"}
        })))
        .mount(&server)
        .await;

    let err = provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap_err();

    assert_eq!(err, AiError::Auth);
}

#[tokio::test]
async fn complete_429_reads_retry_after() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "7"))
        .mount(&server)
        .await;

    let err = provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap_err();

    assert_eq!(
        err,
        AiError::RateLimited {
            retry_after_secs: Some(7)
        }
    );
}

#[tokio::test]
async fn complete_500_is_http_with_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(500).set_body_string("caído"))
        .mount(&server)
        .await;

    let err = provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap_err();

    assert_eq!(
        err,
        AiError::Http {
            status: 500,
            body: "caído".into()
        }
    );
}

#[tokio::test]
async fn refusal_stop_reason_is_refusal() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [],
            "stop_reason": "refusal",
            "usage": {"input_tokens": 5, "output_tokens": 0}
        })))
        .mount(&server)
        .await;

    let err = provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap_err();

    assert_eq!(err, AiError::Refusal);
}

const STREAM_BODY: &str = "\
event: message_start
data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"type\":\"message\",\"role\":\"assistant\",\"content\":[],\"model\":\"claude-opus-5-5\",\"stop_reason\":null,\"usage\":{\"input_tokens\":5,\"output_tokens\":1}}}

event: content_block_start
data: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}

event: ping
data: {\"type\":\"ping\"}

event: content_block_delta
data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Ho\"}}

event: content_block_delta
data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"la\"}}

event: content_block_stop
data: {\"type\":\"content_block_stop\",\"index\":0}

event: message_delta
data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\",\"stop_sequence\":null},\"usage\":{\"output_tokens\":2}}

event: message_stop
data: {\"type\":\"message_stop\"}

";

fn sse_response(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body)
}

async fn collect_stream(
    provider: &AnthropicProvider,
    req: ChatRequest,
) -> Vec<Result<StreamEvent, AiError>> {
    provider.stream(req).await.unwrap().collect().await
}

#[tokio::test]
async fn stream_yields_deltas_and_usage() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", "k"))
        .and(header("anthropic-version", "2026-10-21"))
        .respond_with(sse_response(STREAM_BODY))
        .expect(1)
        .mount(&server)
        .await;

    let events = collect_stream(&provider(&server), request(vec![user("Hola")])).await;

    assert_eq!(
        events,
        vec![
            Ok(StreamEvent::Usage(Usage {
                input_tokens: 5,
                cached_input_tokens: 0,
                output_tokens: 0
            })),
            Ok(StreamEvent::TextDelta("Ho".into())),
            Ok(StreamEvent::TextDelta("la".into())),
            Ok(StreamEvent::Done {
                usage: Usage {
                    input_tokens: 5,
                    cached_input_tokens: 0,
                    output_tokens: 2
                },
                truncated: false
            }),
        ]
    );
    let body = received_body(&server).await;
    assert_eq!(body["stream"], true);
    assert_eq!(body["max_tokens"], 64000);
}

#[tokio::test]
async fn stream_skips_thinking_deltas_and_unknown_events() {
    let body = "\
event: message_start
data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":3}}}

event: content_block_delta
data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"hmm\"}}

event: algo_nuevo
data: {\"type\":\"algo_nuevo\"}

event: content_block_delta
data: {\"type\":\"content_block_delta\",\"index\":1,\"delta\":{\"type\":\"text_delta\",\"text\":\"Sí\"}}

event: message_delta
data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":4}}

event: message_stop
data: {\"type\":\"message_stop\"}

";
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(sse_response(body))
        .mount(&server)
        .await;

    let events = collect_stream(&provider(&server), request(vec![user("Hola")])).await;

    assert_eq!(
        events,
        vec![
            Ok(StreamEvent::Usage(Usage {
                input_tokens: 3,
                cached_input_tokens: 0,
                output_tokens: 0
            })),
            Ok(StreamEvent::TextDelta("Sí".into())),
            Ok(StreamEvent::Done {
                usage: Usage {
                    input_tokens: 3,
                    cached_input_tokens: 0,
                    output_tokens: 4
                },
                truncated: false
            }),
        ]
    );
}

#[tokio::test]
async fn stream_error_event_is_invalid_response() {
    let body = "\
event: message_start
data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":3}}}

event: error
data: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}}

";
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(sse_response(body))
        .mount(&server)
        .await;

    let events = collect_stream(&provider(&server), request(vec![user("Hola")])).await;

    assert_eq!(
        events,
        vec![
            Ok(StreamEvent::Usage(Usage {
                input_tokens: 3,
                cached_input_tokens: 0,
                output_tokens: 0
            })),
            Err(AiError::InvalidResponse("Overloaded".into()))
        ]
    );
}

#[tokio::test]
async fn stream_refusal_stop_reason_is_refusal() {
    let body = "\
event: message_start
data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":3}}}

event: message_delta
data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"refusal\"},\"usage\":{\"output_tokens\":0}}

event: message_stop
data: {\"type\":\"message_stop\"}

";
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(sse_response(body))
        .mount(&server)
        .await;

    let events = collect_stream(&provider(&server), request(vec![user("Hola")])).await;

    assert_eq!(
        events,
        vec![
            Ok(StreamEvent::Usage(Usage {
                input_tokens: 3,
                cached_input_tokens: 0,
                output_tokens: 0
            })),
            Err(AiError::Refusal)
        ]
    );
}

#[tokio::test]
async fn stream_without_message_stop_is_invalid_response() {
    let body = "\
event: content_block_delta
data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Ho\"}}

";
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(sse_response(body))
        .mount(&server)
        .await;

    let events = collect_stream(&provider(&server), request(vec![user("Hola")])).await;

    assert_eq!(events.len(), 2);
    assert_eq!(events[0], Ok(StreamEvent::TextDelta("Ho".into())));
    assert!(matches!(events[1], Err(AiError::InvalidResponse(_))));
}

#[tokio::test]
async fn stream_message_stop_without_trailing_blank_line_is_done() {
    let body = "\
event: message_start
data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":3}}}

event: message_stop
data: {\"type\":\"message_stop\"}
";
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(sse_response(body))
        .mount(&server)
        .await;

    let events = collect_stream(&provider(&server), request(vec![user("Hola")])).await;

    assert_eq!(
        events,
        vec![
            Ok(StreamEvent::Usage(Usage {
                input_tokens: 3,
                cached_input_tokens: 0,
                output_tokens: 0
            })),
            Ok(StreamEvent::Done {
                usage: Usage {
                    input_tokens: 3,
                    cached_input_tokens: 0,
                    output_tokens: 0
                },
                truncated: false
            })
        ]
    );
}

#[tokio::test]
async fn stream_401_is_auth() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let result = provider(&server).stream(request(vec![user("Hola")])).await;

    assert_eq!(result.err(), Some(AiError::Auth));
}

#[tokio::test]
async fn list_models_parses() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(query_param("limit", "1000"))
        .and(header("x-api-key", "k"))
        .and(header("anthropic-version", "2026-10-21"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [
                {"type": "model", "id": "claude-opus-5-5", "display_name": "Claude Opus 5.5", "created_at": "2026-10-01T00:00:00Z"},
                {"type": "model", "id": "claude-sin-nombre"}
            ],
            "has_more": false,
            "first_id": "claude-opus-5-5",
            "last_id": "claude-sin-nombre"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let models = provider(&server).list_models().await.unwrap();

    assert_eq!(
        models,
        vec![
            ModelInfo {
                id: "claude-opus-5-5".into(),
                display_name: Some("Claude Opus 5.5".into()),
            },
            ModelInfo {
                id: "claude-sin-nombre".into(),
                display_name: None,
            },
        ]
    );
}

// --- Herramientas ---

fn tool_request(messages: Vec<AgentMessage>) -> ToolRequest {
    ToolRequest {
        model: "claude-opus-5-5".into(),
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
        context_tokens: None,
    }
}

fn tool_text_response() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "content": [{"type": "text", "text": "Listo"}],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 5, "output_tokens": 2}
    }))
}

async fn mount_tools(server: &MockServer, response: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", "k"))
        .and(header("anthropic-version", "2026-10-21"))
        .respond_with(response)
        .mount(server)
        .await;
}

#[tokio::test]
async fn tools_request_body_shape() {
    let server = MockServer::start().await;
    mount_tools(&server, tool_text_response()).await;

    let response = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap();

    assert_eq!(response.text, "Listo");
    let body = received_body(&server).await;
    assert_eq!(body["model"], "claude-opus-5-5");
    assert_eq!(body["max_tokens"], 16000);
    assert_eq!(body["system"], "Explora el repo.");
    assert_eq!(body["cache_control"], json!({"type": "ephemeral"}));
    assert_eq!(
        body["tools"],
        json!([{
            "name": "read_file",
            "description": "Lee un archivo",
            "input_schema": {
                "type": "object",
                "properties": {"path": {"type": "string"}},
                "required": ["path"]
            }
        }])
    );
    assert_eq!(
        body["messages"],
        json!([{"role": "user", "content": "Hola"}])
    );
    for absent in ["tool_choice", "thinking", "temperature", "stream"] {
        assert!(body.get(absent).is_none(), "{absent} no debe enviarse");
    }
}

#[tokio::test]
async fn tools_response_parses_calls_and_raw() {
    let content = json!([
        {"type": "thinking", "thinking": "", "signature": "sig-1"},
        {"type": "text", "text": "Voy a mirar "},
        {"type": "tool_use", "id": "toolu_1", "name": "read_file", "input": {"path": "a.rs"}},
        {"type": "text", "text": "dos archivos."},
        {"type": "tool_use", "id": "toolu_2", "name": "list_dir", "input": {"path": "."}}
    ]);
    let server = MockServer::start().await;
    mount_tools(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "content": content,
            "stop_reason": "tool_use",
            "usage": {"input_tokens": 5, "output_tokens": 9}
        })),
    )
    .await;

    let response = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap();

    assert_eq!(response.text, "Voy a mirar dos archivos.");
    assert_eq!(
        response.tool_calls,
        vec![
            ToolCall {
                id: "toolu_1".into(),
                name: "read_file".into(),
                input: json!({"path": "a.rs"}),
            },
            ToolCall {
                id: "toolu_2".into(),
                name: "list_dir".into(),
                input: json!({"path": "."}),
            },
        ]
    );
    assert_eq!(response.raw, Some(content));
}

#[tokio::test]
async fn assistant_turn_is_replayed_verbatim() {
    let raw = json!([
        {"type": "thinking", "thinking": "razono", "signature": "sig-ñ"},
        {"type": "text", "text": "Miro."},
        {"type": "tool_use", "id": "toolu_1", "name": "read_file", "input": {"path": "a.rs"}}
    ]);
    let server = MockServer::start().await;
    mount_tools(&server, tool_text_response()).await;

    let messages = vec![
        AgentMessage::User("Hola".into()),
        AgentMessage::Assistant {
            text: "Miro.".into(),
            tool_calls: vec![ToolCall {
                id: "toolu_1".into(),
                name: "read_file".into(),
                input: json!({"path": "a.rs"}),
            }],
            raw: Some(raw.clone()),
        },
        AgentMessage::ToolResults(vec![ToolResult {
            call_id: "toolu_1".into(),
            name: "read_file".into(),
            content: "fn main() {}".into(),
            is_error: false,
        }]),
    ];
    provider(&server)
        .complete_with_tools(tool_request(messages))
        .await
        .unwrap();

    let requests = server.received_requests().await.unwrap();
    let body: Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(body["messages"][1]["role"], "assistant");
    assert_eq!(body["messages"][1]["content"], raw);
    // Byte a byte: el JSON enviado contiene la serialización exacta de `raw`.
    let sent = String::from_utf8(requests[0].body.clone()).unwrap();
    assert!(
        sent.contains(&serde_json::to_string(&raw).unwrap()),
        "{sent}"
    );
}

#[tokio::test]
async fn assistant_turn_without_raw_is_rebuilt_from_text_and_calls() {
    let server = MockServer::start().await;
    mount_tools(&server, tool_text_response()).await;

    let messages = vec![
        AgentMessage::User("Hola".into()),
        AgentMessage::Assistant {
            text: String::new(),
            tool_calls: vec![ToolCall {
                id: "toolu_1".into(),
                name: "list_dir".into(),
                input: json!({"path": "."}),
            }],
            raw: None,
        },
        AgentMessage::ToolResults(vec![ToolResult {
            call_id: "toolu_1".into(),
            name: "list_dir".into(),
            content: "src/".into(),
            is_error: false,
        }]),
        AgentMessage::Assistant {
            text: "Hecho.".into(),
            tool_calls: Vec::new(),
            raw: None,
        },
        AgentMessage::User("¿Y?".into()),
    ];
    provider(&server)
        .complete_with_tools(tool_request(messages))
        .await
        .unwrap();

    let body = received_body(&server).await;
    assert_eq!(
        body["messages"][1],
        json!({"role": "assistant", "content": [
            {"type": "tool_use", "id": "toolu_1", "name": "list_dir", "input": {"path": "."}}
        ]})
    );
    assert_eq!(
        body["messages"][3],
        json!({"role": "assistant", "content": [{"type": "text", "text": "Hecho."}]})
    );
}

#[tokio::test]
async fn tool_results_go_in_one_user_message() {
    let server = MockServer::start().await;
    mount_tools(&server, tool_text_response()).await;

    let messages = vec![
        AgentMessage::User("Hola".into()),
        AgentMessage::Assistant {
            text: String::new(),
            tool_calls: vec![
                ToolCall {
                    id: "toolu_1".into(),
                    name: "read_file".into(),
                    input: json!({"path": "a.rs"}),
                },
                ToolCall {
                    id: "toolu_2".into(),
                    name: "read_file".into(),
                    input: json!({"path": "../fuera"}),
                },
            ],
            raw: None,
        },
        AgentMessage::ToolResults(vec![
            ToolResult {
                call_id: "toolu_1".into(),
                name: "read_file".into(),
                content: "fn main() {}".into(),
                is_error: false,
            },
            ToolResult {
                call_id: "toolu_2".into(),
                name: "read_file".into(),
                content: "ruta fuera del repo".into(),
                is_error: true,
            },
        ]),
    ];
    provider(&server)
        .complete_with_tools(tool_request(messages))
        .await
        .unwrap();

    let body = received_body(&server).await;
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    assert_eq!(
        messages[2],
        json!({"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "toolu_1", "content": "fn main() {}", "is_error": false},
            {"type": "tool_result", "tool_use_id": "toolu_2", "content": "ruta fuera del repo", "is_error": true}
        ]})
    );
}

#[tokio::test]
async fn usage_counts_cache_tokens() {
    let server = MockServer::start().await;
    mount_tools(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "content": [{"type": "text", "text": "ok"}],
            "stop_reason": "end_turn",
            "usage": {
                "input_tokens": 100,
                "cache_creation_input_tokens": 2000,
                "cache_read_input_tokens": 30000,
                "output_tokens": 7
            }
        })),
    )
    .await;

    let response = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap();

    assert_eq!(
        response.usage,
        Usage {
            input_tokens: 2100,
            cached_input_tokens: 30000,
            output_tokens: 7
        }
    );
}

#[tokio::test]
async fn complete_counts_cache_tokens() {
    let server = MockServer::start().await;
    mount_tools(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "content": [{"type": "text", "text": "ok"}],
            "stop_reason": "end_turn",
            "usage": {
                "input_tokens": 10,
                "cache_creation_input_tokens": 20,
                "cache_read_input_tokens": 300,
                "output_tokens": 4
            }
        })),
    )
    .await;

    let response = provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap();

    assert_eq!(
        response.usage,
        Usage {
            input_tokens: 30,
            cached_input_tokens: 300,
            output_tokens: 4
        }
    );
}

#[tokio::test]
async fn stream_counts_cache_tokens() {
    let body = "\
event: message_start
data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":10,\"cache_creation_input_tokens\":20,\"cache_read_input_tokens\":300,\"output_tokens\":1}}}

event: message_delta
data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":4}}

event: message_stop
data: {\"type\":\"message_stop\"}

";
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(sse_response(body))
        .mount(&server)
        .await;

    let events = collect_stream(&provider(&server), request(vec![user("Hola")])).await;

    assert_eq!(
        events,
        vec![
            Ok(StreamEvent::Usage(Usage {
                input_tokens: 30,
                cached_input_tokens: 300,
                output_tokens: 0
            })),
            Ok(StreamEvent::Done {
                usage: Usage {
                    input_tokens: 30,
                    cached_input_tokens: 300,
                    output_tokens: 4
                },
                truncated: false
            })
        ]
    );
}

#[tokio::test]
async fn tools_refusal_is_refusal() {
    let server = MockServer::start().await;
    mount_tools(
        &server,
        ResponseTemplate::new(200).set_body_json(json!({
            "content": [],
            "stop_reason": "refusal",
            "usage": {"input_tokens": 5, "output_tokens": 0}
        })),
    )
    .await;

    let err = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap_err();

    assert_eq!(err, AiError::Refusal);
}

#[tokio::test]
async fn tools_401_is_auth() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let err = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap_err();

    assert_eq!(err, AiError::Auth);
}

#[tokio::test]
async fn tools_max_tokens_stop_is_truncated() {
    for (stop_reason, truncated) in [
        ("max_tokens", true),
        ("tool_use", false),
        ("end_turn", false),
    ] {
        let server = MockServer::start().await;
        mount_tools(
            &server,
            ResponseTemplate::new(200).set_body_json(json!({
                "content": [{"type": "tool_use", "id": "toolu_1", "name": "read_file", "input": {}}],
                "stop_reason": stop_reason,
                "usage": {"input_tokens": 5, "output_tokens": 2}
            })),
        )
        .await;
        let response = provider(&server)
            .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
            .await
            .unwrap();
        assert_eq!(response.truncated, truncated, "{stop_reason}");
    }
}

#[tokio::test]
async fn complete_flags_a_cut_off_answer() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "content": [{"type": "text", "text": "{\"a\": "}],
            "stop_reason": "max_tokens",
            "usage": {"input_tokens": 5, "output_tokens": 2}
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(text_response("entero"))
        .mount(&server)
        .await;
    let p = provider(&server);
    let cut = p.complete(request(vec![user("x")])).await.unwrap();
    assert!(cut.truncated);
    assert_eq!(cut.usage.output_tokens, 2);
    let whole = p.complete(request(vec![user("x")])).await.unwrap();
    assert!(!whole.truncated);
}

#[tokio::test]
async fn stream_cut_by_max_tokens_is_truncated() {
    let body = STREAM_BODY.replace(
        "\"stop_reason\":\"end_turn\"",
        "\"stop_reason\":\"max_tokens\"",
    );
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(sse_response(&body))
        .mount(&server)
        .await;
    let events = collect_stream(&provider(&server), request(vec![user("Hola")])).await;
    assert!(
        matches!(
            events.last(),
            Some(Ok(StreamEvent::Done {
                truncated: true,
                ..
            }))
        ),
        "{events:?}"
    );
}

#[tokio::test]
async fn stream_output_limit_400_is_recognised_for_a_retry() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "type": "error",
            "error": {
                "type": "invalid_request_error",
                "message": "max_tokens: 32000 > 16384, which is the maximum allowed number of output tokens for claude-x"
            }
        })))
        .mount(&server)
        .await;
    let mut req = request(vec![user("Hola")]);
    req.max_tokens = Some(32_000);
    let err = provider(&server).stream(req).await.err().unwrap();
    assert!(learn_core::ai::is_output_limit_error(&err), "{err:?}");
}
