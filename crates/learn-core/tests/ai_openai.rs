use futures::StreamExt;
use learn_core::ai::openai::OpenAiProvider;
use learn_core::ai::{
    AgentMessage, AiError, AiProvider, ChatMessage, ChatRequest, ModelInfo, Role, StreamEvent,
    ToolCall, ToolRequest, ToolResult, ToolSpec, Usage, http_clients,
};
use serde_json::{Value, json};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn provider(server: &MockServer) -> OpenAiProvider {
    OpenAiProvider::new(http_clients(), format!("{}/v1", server.uri()), "k".into())
}

fn request(messages: Vec<ChatMessage>) -> ChatRequest {
    ChatRequest {
        model: "gpt-x".into(),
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
        "choices": [{"index": 0, "message": {"role": "assistant", "content": text, "refusal": null}, "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 5, "completion_tokens": 2, "total_tokens": 7}
    }))
}

async fn received_body(server: &MockServer) -> Value {
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    serde_json::from_slice(&requests[0].body).unwrap()
}

#[tokio::test]
async fn complete_bearer_and_text() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("authorization", "Bearer k"))
        .respond_with(text_response("Hola"))
        .expect(1)
        .mount(&server)
        .await;

    let mut req = request(vec![user("Hola")]);
    req.system = Some("Eres un tutor.".into());
    req.max_tokens = Some(100);
    let response = provider(&server).complete(req).await.unwrap();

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
    assert_eq!(body["model"], "gpt-x");
    assert_eq!(body["max_completion_tokens"], 100);
    assert_eq!(
        body["messages"],
        json!([
            {"role": "system", "content": "Eres un tutor."},
            {"role": "user", "content": "Hola"}
        ])
    );
    assert!(body.get("stream").is_none());
    assert!(body.get("response_format").is_none());
}

#[tokio::test]
async fn complete_without_max_tokens_omits_field() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(text_response("ok"))
        .mount(&server)
        .await;

    provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap();

    assert!(
        received_body(&server)
            .await
            .get("max_completion_tokens")
            .is_none()
    );
}

#[tokio::test]
async fn complete_accepts_base_url_with_trailing_slash() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(text_response("Hola"))
        .expect(1)
        .mount(&server)
        .await;

    let provider = OpenAiProvider::new(http_clients(), format!("{}/v1/", server.uri()), "k".into());
    let response = provider
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap();

    assert_eq!(response.text, "Hola");
}

#[tokio::test]
async fn complete_without_usage_is_zero() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"content": "Hola"}}]
        })))
        .mount(&server)
        .await;

    let response = provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap();

    assert_eq!(response.text, "Hola");
    assert_eq!(response.usage, Usage::default());
}

#[tokio::test]
async fn complete_with_partial_usage_fills_missing_with_zero() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"content": "Hola"}}],
            "usage": {"prompt_tokens": 5}
        })))
        .mount(&server)
        .await;

    let response = provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap();

    assert_eq!(
        response.usage,
        Usage {
            input_tokens: 5,
            cached_input_tokens: 0,
            output_tokens: 0
        }
    );
}

#[tokio::test]
async fn stream_with_partial_usage_fills_missing_with_zero() {
    let server = MockServer::start().await;
    let body = "data: {\"choices\":[{\"delta\":{\"content\":\"Ho\"}}]}\n\n\
data: {\"choices\":[],\"usage\":{\"completion_tokens\":2}}\n\n\
data: [DONE]\n\n";
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "text/event-stream"))
        .mount(&server)
        .await;

    let events: Vec<_> = provider(&server)
        .stream(request(vec![user("Hola")]))
        .await
        .unwrap()
        .collect()
        .await;

    assert_eq!(
        events.last().unwrap().as_ref().unwrap(),
        &StreamEvent::Done {
            usage: Usage {
                input_tokens: 0,
                cached_input_tokens: 0,
                output_tokens: 2
            },
            truncated: false
        }
    );
}

#[tokio::test]
async fn complete_401_is_auth() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "error": {"message": "Incorrect API key", "type": "invalid_request_error"}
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
async fn json_schema_sets_response_format() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(text_response("{\"a\":1}"))
        .mount(&server)
        .await;

    let schema = json!({"type": "object", "properties": {"a": {"type": "integer"}}});
    let mut req = request(vec![user("Dame JSON")]);
    req.json_schema = Some(schema.clone());
    provider(&server).complete(req).await.unwrap();

    let body = received_body(&server).await;
    assert_eq!(
        body["response_format"],
        json!({
            "type": "json_schema",
            "json_schema": {"name": "output", "schema": schema, "strict": true}
        })
    );
}

#[tokio::test]
async fn refusal_field_is_refusal() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"message": {"content": null, "refusal": "No puedo ayudar con eso."}}],
            "usage": {"prompt_tokens": 5, "completion_tokens": 0}
        })))
        .mount(&server)
        .await;

    let err = provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap_err();

    assert_eq!(err, AiError::Refusal);
}

#[tokio::test]
async fn complete_empty_choices_is_invalid_response() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"choices": []})))
        .mount(&server)
        .await;

    let err = provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap_err();

    assert!(matches!(err, AiError::InvalidResponse(_)));
}

fn sse_response(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body)
}

async fn collect_stream(
    provider: &OpenAiProvider,
    req: ChatRequest,
) -> Vec<Result<StreamEvent, AiError>> {
    provider.stream(req).await.unwrap().collect().await
}

async fn stream_body(body: &str) -> Vec<Result<StreamEvent, AiError>> {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse_response(body))
        .mount(&server)
        .await;
    collect_stream(&provider(&server), request(vec![user("Hola")])).await
}

#[tokio::test]
async fn stream_deltas_then_done() {
    let body = "\
data: {\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"\"}}]}

data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Ho\"}}]}

data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"la\"}}]}

data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}

data: {\"choices\":[],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":2,\"total_tokens\":7}}

data: [DONE]

";
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("authorization", "Bearer k"))
        .respond_with(sse_response(body))
        .expect(1)
        .mount(&server)
        .await;

    let events = collect_stream(&provider(&server), request(vec![user("Hola")])).await;

    assert_eq!(
        events,
        vec![
            Ok(StreamEvent::TextDelta("Ho".into())),
            Ok(StreamEvent::TextDelta("la".into())),
            Ok(StreamEvent::Usage(Usage {
                input_tokens: 5,
                cached_input_tokens: 0,
                output_tokens: 2
            })),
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
    assert_eq!(body["stream_options"], json!({"include_usage": true}));
}

#[tokio::test]
async fn stream_without_usage_chunk_has_zero_usage() {
    let body = "\
data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}

data: [DONE]

";
    assert_eq!(
        stream_body(body).await,
        vec![
            Ok(StreamEvent::TextDelta("Hi".into())),
            Ok(StreamEvent::Done {
                usage: Usage::default(),
                truncated: false
            }),
        ]
    );
}

#[tokio::test]
async fn stream_done_without_trailing_blank_line() {
    let body = "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: [DONE]\n";
    assert_eq!(
        stream_body(body).await,
        vec![
            Ok(StreamEvent::TextDelta("Hi".into())),
            Ok(StreamEvent::Done {
                usage: Usage::default(),
                truncated: false
            }),
        ]
    );
}

#[tokio::test]
async fn stream_refusal_delta_is_refusal() {
    let body = "\
data: {\"choices\":[{\"delta\":{\"refusal\":\"No puedo.\"}}]}

data: [DONE]

";
    assert_eq!(stream_body(body).await, vec![Err(AiError::Refusal)]);
}

#[tokio::test]
async fn stream_null_refusal_is_ignored() {
    let body = "\
data: {\"choices\":[{\"delta\":{\"content\":\"Hi\",\"refusal\":null}}]}

data: [DONE]

";
    assert_eq!(
        stream_body(body).await,
        vec![
            Ok(StreamEvent::TextDelta("Hi".into())),
            Ok(StreamEvent::Done {
                usage: Usage::default(),
                truncated: false
            }),
        ]
    );
}

#[tokio::test]
async fn stream_without_done_is_invalid_response() {
    let body = "\
data: {\"choices\":[{\"delta\":{\"content\":\"Ho\"}}]}

";
    let events = stream_body(body).await;

    assert_eq!(events.len(), 2);
    assert_eq!(events[0], Ok(StreamEvent::TextDelta("Ho".into())));
    assert!(matches!(events[1], Err(AiError::InvalidResponse(_))));
}

#[tokio::test]
async fn stream_invalid_json_is_invalid_response() {
    let events = stream_body("data: {no json\n\ndata: [DONE]\n\n").await;

    assert_eq!(events.len(), 1);
    assert!(matches!(events[0], Err(AiError::InvalidResponse(_))));
}

#[tokio::test]
async fn stream_401_is_auth() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let result = provider(&server).stream(request(vec![user("Hola")])).await;

    assert_eq!(result.err(), Some(AiError::Auth));
}

#[tokio::test]
async fn list_models_sorted() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .and(header("authorization", "Bearer k"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "object": "list",
            "data": [
                {"id": "gpt-z", "object": "model"},
                {"id": "gpt-a", "object": "model"},
                {"id": "gpt-m", "object": "model"}
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let models = provider(&server).list_models().await.unwrap();

    let model = |id: &str| ModelInfo {
        id: id.into(),
        display_name: None,
    };
    assert_eq!(models, vec![model("gpt-a"), model("gpt-m"), model("gpt-z")]);
}

// --- Herramientas ---

fn tool_request(messages: Vec<AgentMessage>) -> ToolRequest {
    ToolRequest {
        model: "gpt-x".into(),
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
        max_tokens: Some(500),
        context_tokens: Some(32_768),
    }
}

fn tool_message_response(message: Value, usage: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "choices": [{"index": 0, "message": message, "finish_reason": "stop"}],
        "usage": usage
    }))
}

fn tool_text_response() -> ResponseTemplate {
    tool_message_response(
        json!({"role": "assistant", "content": "Listo", "refusal": null}),
        json!({"prompt_tokens": 5, "completion_tokens": 2}),
    )
}

async fn mount_tools(server: &MockServer, response: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("authorization", "Bearer k"))
        .respond_with(response)
        .mount(server)
        .await;
}

fn tool_call(id: &str, path: &str) -> ToolCall {
    ToolCall {
        id: id.into(),
        name: "read_file".into(),
        input: json!({"path": path}),
    }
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
    assert_eq!(response.raw, None);
    let body = received_body(&server).await;
    assert_eq!(body["model"], "gpt-x");
    assert_eq!(body["max_completion_tokens"], 500);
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
    for absent in ["tool_choice", "stream", "response_format"] {
        assert!(body.get(absent).is_none(), "{absent} no debe enviarse");
    }
}

#[tokio::test]
async fn tools_response_parses_calls() {
    let server = MockServer::start().await;
    mount_tools(
        &server,
        tool_message_response(
            json!({
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {"name": "read_file", "arguments": "{\"path\":\"a.rs\"}"}
                }]
            }),
            json!({"prompt_tokens": 5, "completion_tokens": 2}),
        ),
    )
    .await;

    let response = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap();

    assert_eq!(response.text, "");
    assert_eq!(response.tool_calls, vec![tool_call("call_1", "a.rs")]);
}

#[tokio::test]
async fn invalid_arguments_are_wrapped() {
    let server = MockServer::start().await;
    mount_tools(
        &server,
        tool_message_response(
            json!({
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {"name": "read_file", "arguments": "{\"path\": "}
                }]
            }),
            json!({"prompt_tokens": 5, "completion_tokens": 2}),
        ),
    )
    .await;

    let response = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap();

    assert_eq!(
        response.tool_calls[0].input,
        json!({"_invalid_arguments": "{\"path\": "})
    );
}

#[tokio::test]
async fn tool_results_one_message_each_and_error_prefix() {
    let server = MockServer::start().await;
    mount_tools(&server, tool_text_response()).await;

    let messages = vec![
        AgentMessage::User("Hola".into()),
        AgentMessage::Assistant {
            text: "Miro.".into(),
            tool_calls: vec![tool_call("call_1", "a.rs"), tool_call("call_2", "../x")],
            raw: Some(json!({"ignorado": true})),
        },
        AgentMessage::ToolResults(vec![
            ToolResult {
                call_id: "call_1".into(),
                name: "read_file".into(),
                content: "fn main() {}".into(),
                is_error: false,
            },
            ToolResult {
                call_id: "call_2".into(),
                name: "read_file".into(),
                content: "fuera del repo".into(),
                is_error: true,
            },
        ]),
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
                    {"id": "call_1", "type": "function",
                     "function": {"name": "read_file", "arguments": "{\"path\":\"a.rs\"}"}},
                    {"id": "call_2", "type": "function",
                     "function": {"name": "read_file", "arguments": "{\"path\":\"../x\"}"}}
                ]
            },
            {"role": "tool", "tool_call_id": "call_1", "content": "fn main() {}"},
            {"role": "tool", "tool_call_id": "call_2", "content": "ERROR: fuera del repo"}
        ])
    );
}

#[tokio::test]
async fn assistant_without_calls_omits_tool_calls() {
    let server = MockServer::start().await;
    mount_tools(&server, tool_text_response()).await;

    let messages = vec![
        AgentMessage::User("Hola".into()),
        AgentMessage::Assistant {
            text: "Hecho".into(),
            tool_calls: vec![],
            raw: None,
        },
        AgentMessage::User("Sigue".into()),
    ];
    provider(&server)
        .complete_with_tools(tool_request(messages))
        .await
        .unwrap();

    let body = received_body(&server).await;
    assert_eq!(
        body["messages"][2],
        json!({"role": "assistant", "content": "Hecho"})
    );
}

#[tokio::test]
async fn usage_splits_cached_tokens() {
    let cases = [
        (json!({"cached_tokens": 40}), 60, 40),
        (json!({"cached_tokens": null}), 100, 0),
        (json!(null), 100, 0),
        // Cifra incoherente: la resta no debe desbordar.
        (json!({"cached_tokens": 500}), 0, 500),
    ];
    for (details, input, cached) in cases {
        let server = MockServer::start().await;
        let mut usage = json!({"prompt_tokens": 100, "completion_tokens": 7});
        usage["prompt_tokens_details"] = details;
        mount_tools(
            &server,
            tool_message_response(
                json!({"role": "assistant", "content": "ok", "refusal": null}),
                usage,
            ),
        )
        .await;

        let response = provider(&server)
            .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
            .await
            .unwrap();
        assert_eq!(
            response.usage,
            Usage {
                input_tokens: input,
                cached_input_tokens: cached,
                output_tokens: 7
            }
        );
    }

    // Sin el objeto `prompt_tokens_details`, y también en `complete`.
    let server = MockServer::start().await;
    mount_tools(&server, tool_text_response()).await;
    let response = provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap();
    assert_eq!(response.usage.cached_input_tokens, 0);
    assert_eq!(response.usage.input_tokens, 5);

    let server = MockServer::start().await;
    mount_tools(
        &server,
        tool_message_response(
            json!({"role": "assistant", "content": "ok", "refusal": null}),
            json!({"prompt_tokens": 10, "completion_tokens": 1,
                   "prompt_tokens_details": {"cached_tokens": 4}}),
        ),
    )
    .await;
    let response = provider(&server)
        .complete(request(vec![user("Hola")]))
        .await
        .unwrap();
    assert_eq!(
        response.usage,
        Usage {
            input_tokens: 6,
            cached_input_tokens: 4,
            output_tokens: 1
        }
    );
}

#[tokio::test]
async fn stream_splits_cached_tokens() {
    let server = MockServer::start().await;
    let body = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"Hola\"}}]}\n\n",
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":2,",
        "\"prompt_tokens_details\":{\"cached_tokens\":4}}}\n\n",
        "data: [DONE]\n\n"
    );
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(body),
        )
        .mount(&server)
        .await;

    let events: Vec<_> = provider(&server)
        .stream(request(vec![user("Hola")]))
        .await
        .unwrap()
        .collect()
        .await;
    let done = events.last().unwrap().as_ref().unwrap();
    assert!(matches!(
        done,
        StreamEvent::Done {
            usage: Usage {
                input_tokens: 6,
                cached_input_tokens: 4,
                output_tokens: 2
            },
            truncated: false
        }
    ));
}

#[tokio::test]
async fn http_400_about_tools_is_tools_unsupported() {
    for (status, message) in [
        (400, "registry.ollama.ai/x does not support tools"),
        (400, "tools is not supported with this model"),
        (404, "Tool use is not supported by this endpoint"),
    ] {
        let server = MockServer::start().await;
        mount_tools(
            &server,
            ResponseTemplate::new(status).set_body_json(json!({"error": {"message": message}})),
        )
        .await;
        let err = provider(&server)
            .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
            .await
            .unwrap_err();
        assert!(
            matches!(err, AiError::ToolsUnsupported),
            "{message}: {err:?}"
        );
    }
}

#[tokio::test]
async fn http_400_other_stays_http() {
    let server = MockServer::start().await;
    mount_tools(
        &server,
        ResponseTemplate::new(400).set_body_json(json!({"error": {"message": "bad request"}})),
    )
    .await;
    let err = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap_err();
    assert!(matches!(err, AiError::Http { status: 400, .. }), "{err:?}");

    let server = MockServer::start().await;
    mount_tools(&server, ResponseTemplate::new(401)).await;
    let err = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap_err();
    assert!(matches!(err, AiError::Auth), "{err:?}");
}

#[tokio::test]
async fn tools_length_finish_reason_is_truncated() {
    for (finish_reason, truncated) in [("length", true), ("tool_calls", false), ("stop", false)] {
        let server = MockServer::start().await;
        mount_tools(
            &server,
            ResponseTemplate::new(200).set_body_json(json!({
                "choices": [{
                    "index": 0,
                    "message": {"role": "assistant", "content": "Lis"},
                    "finish_reason": finish_reason
                }],
                "usage": {"prompt_tokens": 5, "completion_tokens": 2}
            })),
        )
        .await;
        let response = provider(&server)
            .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
            .await
            .unwrap();
        assert_eq!(response.truncated, truncated, "{finish_reason}");
    }
}

#[tokio::test]
async fn arguments_as_json_object_are_accepted() {
    let server = MockServer::start().await;
    mount_tools(
        &server,
        tool_message_response(
            json!({
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {"name": "read_file", "arguments": {"path": "a.rs"}}
                }]
            }),
            json!({"prompt_tokens": 5, "completion_tokens": 2}),
        ),
    )
    .await;

    let response = provider(&server)
        .complete_with_tools(tool_request(vec![AgentMessage::User("Hola".into())]))
        .await
        .unwrap();

    assert_eq!(response.tool_calls, vec![tool_call("call_1", "a.rs")]);
}

#[tokio::test]
async fn complete_flags_a_cut_off_answer() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "{\"a\": ", "refusal": null}, "finish_reason": "length"}],
            "usage": {"prompt_tokens": 5, "completion_tokens": 2, "total_tokens": 7}
        })))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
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
async fn stream_cut_by_length_is_truncated() {
    let events = stream_body(concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"Ho\"},\"finish_reason\":null}]}\n\n",
        "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"length\"}]}\n\n",
        "data: [DONE]\n\n",
    ))
    .await;
    assert_eq!(
        events,
        vec![
            Ok(StreamEvent::TextDelta("Ho".into())),
            Ok(StreamEvent::Done {
                usage: Usage::default(),
                truncated: true
            }),
        ]
    );
}

#[tokio::test]
async fn stream_output_limit_400_is_recognised_for_a_retry() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({"error": {
            "message": "max_tokens is too large: 32000. This model supports at most 16384 completion tokens, whereas you provided 32000.",
            "type": "invalid_request_error",
            "param": "max_tokens",
            "code": "invalid_value"
        }})))
        .mount(&server)
        .await;
    let mut req = request(vec![user("Hola")]);
    req.max_tokens = Some(32_000);
    let err = provider(&server).stream(req).await.err().unwrap();
    assert!(learn_core::ai::is_output_limit_error(&err), "{err:?}");
    assert_eq!(received_body(&server).await["max_completion_tokens"], 32000);
}
