//! Tests for `ModelRouter` against a local mock HTTP server, so no API key is needed.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use swarms_rs::agent::{SwarmsAgent, SwarmsAgentBuilder};
use swarms_rs::llm::completion::{
    AssistantContent, Audio, AudioMediaType, ContentFormat, Document, DocumentMediaType, Message,
    ToolResultContent, UserContent,
};
use swarms_rs::llm::request::{CompletionRequest, ToolDefinition};
use swarms_rs::llm::{CompletionError, Model, ModelRouter, ModelRouterError, Route};
use swarms_rs::structs::agent::Agent;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const JPEG: &str = "/9j/4AAQSkZJRg==";

struct Captured {
    request_line: String,
    headers: Vec<(String, String)>,
    body: Value,
}

impl Captured {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// A canned reply: status (0 hangs up instead), extra header line (may be empty) and body.
type Reply = (u16, &'static str, String);

/// Serve `replies` in order, returning the base URL and every request received.
async fn mock_server(replies: Vec<Reply>) -> (String, Arc<Mutex<Vec<Captured>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&requests);
    tokio::spawn(async move {
        for (status, header, body) in replies {
            let (mut socket, _) = listener.accept().await.unwrap();
            let captured = read_request(&mut socket).await;
            seen.lock().unwrap().push(captured);
            if status == 0 {
                continue;
            }

            let extra = if header.is_empty() {
                String::new()
            } else {
                format!("{header}\r\n")
            };
            let response = format!(
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        }
    });
    (format!("http://{addr}"), requests)
}

async fn read_request(socket: &mut TcpStream) -> Captured {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let body_start = loop {
        let n = socket.read(&mut chunk).await.unwrap();
        buf.extend_from_slice(&chunk[..n]);
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break end + 4;
        }
    };

    let head = String::from_utf8_lossy(&buf[..body_start]).to_string();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap().to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(": "))
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    let mut captured = Captured {
        request_line,
        headers,
        body: Value::Null,
    };

    let length: usize = captured.header("content-length").unwrap().parse().unwrap();
    while buf.len() < body_start + length {
        let n = socket.read(&mut chunk).await.unwrap();
        buf.extend_from_slice(&chunk[..n]);
    }
    captured.body = serde_json::from_slice(&buf[body_start..body_start + length]).unwrap();
    captured
}

fn chat_reply(message: Value, finish_reason: &str) -> Reply {
    let choice = json!({ "index": 0, "message": message, "finish_reason": finish_reason });
    (200, "", json!({ "choices": [choice] }).to_string())
}

fn claude_reply(content: Value, stop_reason: &str) -> Reply {
    let body = json!({
        "type": "message", "role": "assistant", "content": content, "stop_reason": stop_reason,
        "stop_details": (stop_reason == "refusal").then(|| json!({ "category": "cyber" })),
    });
    (200, "", body.to_string())
}

fn model(name: &str, api_base: &str) -> ModelRouter {
    ModelRouter::builder(name)
        .api_key("test-key")
        .api_base(api_base)
        .build()
        .unwrap()
}

fn request(chat_history: Vec<Message>, prompt: Message) -> CompletionRequest {
    CompletionRequest {
        prompt,
        system_prompt: Some("Be brief.".to_string()),
        chat_history,
        tools: vec![ToolDefinition {
            name: "look".to_string(),
            description: "Look around".to_string(),
            parameters: json!({ "$schema": "http://json-schema.org/draft-07/schema#", "type": "object" }),
        }],
        temperature: None,
        max_tokens: Some(256),
    }
}

fn hello() -> CompletionRequest {
    request(vec![], Message::user("Hi"))
}

/// A user turn holding text, a base64 image, an image URL and a PDF.
fn multimodal_prompt() -> Message {
    let image = |data: &str| UserContent::image(data, None, None, None);
    Message::User {
        content: vec![
            UserContent::text("What are these?"),
            image(JPEG),
            image("https://example.com/cat.png"),
            UserContent::Document(Document {
                data: "JVBERi0=".to_string(),
                format: Some(ContentFormat::Base64),
                media_type: Some(DocumentMediaType::PDF),
            }),
        ],
    }
}

/// A tool result holding both text and an image.
fn tool_result(id: &str) -> Message {
    Message::User {
        content: vec![UserContent::tool_result(
            id,
            vec![
                ToolResultContent::text("a photo"),
                ToolResultContent::image(JPEG, None, None, None),
            ],
        )],
    }
}

#[test]
fn routes_model_names_to_providers() {
    for (name, provider, model) in [
        ("openai/gpt-5.5", "openai", "gpt-5.5"),
        ("gpt-4o", "openai", "gpt-4o"),
        ("o3-mini", "openai", "o3-mini"),
        ("claude-opus-5-5", "anthropic", "claude-opus-5-5"),
        ("Anthropic/claude-opus-5-5", "anthropic", "claude-opus-5-5"),
        ("deepseek/deepseek-chat", "deepseek", "deepseek-chat"),
        ("gemini-3.8-flash", "gemini", "gemini-3.8-flash"),
        (
            "together/meta-llama/Llama-4",
            "together_ai",
            "meta-llama/Llama-4",
        ),
        ("ollama/llama3.2:latest", "ollama", "llama3.2:latest"),
        ("openrouter/auto", "openrouter", "openrouter/auto"),
        ("openrouter/x-ai/grok-5", "openrouter", "x-ai/grok-5"),
        (
            "google/gemini-3.8-flash",
            "openrouter",
            "google/gemini-3.8-flash",
        ),
    ] {
        let expected = Route {
            provider,
            model: model.to_string(),
        };
        assert_eq!(Route::parse(name).unwrap(), expected, "{name}");
    }
    for name in ["mystery-model", "openai/", "/gpt-4o", ""] {
        assert!(Route::parse(name).is_err(), "{name}");
    }
}

#[test]
fn every_provider_is_reachable_by_name() {
    assert!(ModelRouter::providers().count() > 20);
    for provider in ModelRouter::providers().filter(|name| *name != "openrouter") {
        let route = Route::parse(&format!("{provider}/vendor/model")).unwrap();
        assert_eq!(
            (route.provider, route.model.as_str()),
            (provider, "vendor/model")
        );
    }
}

#[test]
fn bad_settings_are_errors_not_panics() {
    let build = |key: &str, base: &str, header: &str| {
        ModelRouter::builder("anthropic/claude-opus-5-5")
            .api_key(key)
            .api_base(base)
            .header("x-app", header)
            .build()
    };
    assert!(build("key\n", "http://localhost", "ok").is_ok());
    assert!(matches!(
        build("bad\nkey", "http://localhost", "ok"),
        Err(ModelRouterError::InvalidHeader { .. })
    ));
    assert!(matches!(
        build("key", "http://localhost", "bad\nvalue"),
        Err(ModelRouterError::InvalidHeader { .. })
    ));
    assert!(matches!(
        build("key", "not a url", "ok"),
        Err(ModelRouterError::InvalidApiBase { .. })
    ));
}

#[tokio::test]
async fn reads_credentials_from_the_environment() {
    let (base, requests) = mock_server(vec![chat_reply(json!({ "content": "Hi" }), "stop")]).await;
    unsafe {
        std::env::remove_var("OPENROUTER_API_KEY");
        std::env::set_var("OPENROUTER_API_BASE", &base);
        std::env::set_var("OPENROUTER_APP_NAME", "swarms-rs tests");
    }
    assert!(matches!(
        ModelRouter::new("meta-llama/llama-4-maverick"),
        Err(ModelRouterError::MissingApiKey {
            var: "OPENROUTER_API_KEY",
            ..
        })
    ));

    unsafe { std::env::set_var("OPENROUTER_API_KEY", "router-key") };
    let model = ModelRouter::new("meta-llama/llama-4-maverick").unwrap();
    model.completion(hello()).await.unwrap();

    let requests = requests.lock().unwrap();
    assert_eq!(
        requests[0].header("authorization"),
        Some("Bearer router-key")
    );
    assert_eq!(
        requests[0].header("x-openrouter-title"),
        Some("swarms-rs tests")
    );
    assert_eq!(requests[0].body["model"], "meta-llama/llama-4-maverick");
}

#[tokio::test]
async fn chat_completions_round_trips_tools_images_and_reasoning() {
    let calls = json!([
        { "id": "call_1", "type": "function", "function": { "name": "look", "arguments": "" } },
        { "id": "call_2", "type": "function", "function": { "name": "look", "arguments": "{\"at\":\"sky\"}" } },
    ]);
    let first = json!({ "content": "Looking.", "reasoning_content": "hmm", "tool_calls": calls });
    let (base, requests) = mock_server(vec![
        chat_reply(first, "tool_calls"),
        chat_reply(json!({ "content": "A cat.", "tool_calls": [] }), "stop"),
    ])
    .await;
    let model = model("groq/some-model", &base);

    let response = model
        .completion(request(vec![], multimodal_prompt()))
        .await
        .unwrap();
    assert!(matches!(&response.choice[0], AssistantContent::Reasoning(r) if r.summary == "hmm"));
    assert_eq!(
        response.choice[1..],
        [
            AssistantContent::text("Looking."),
            AssistantContent::tool_call("call_1", "look", json!({})),
            AssistantContent::tool_call("call_2", "look", json!({ "at": "sky" })),
        ]
    );

    let history = vec![
        multimodal_prompt(),
        Message::Assistant {
            content: response.choice,
        },
    ];
    let response = model
        .completion(request(history, tool_result("call_1")))
        .await
        .unwrap();
    assert_eq!(response.choice, [AssistantContent::text("A cat.")]);

    let requests = requests.lock().unwrap();
    assert_eq!(requests[0].request_line, "POST /chat/completions HTTP/1.1");
    assert_eq!(requests[0].header("authorization"), Some("Bearer test-key"));
    let jpeg = json!({ "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{JPEG}") } });
    assert_eq!(
        requests[0].body,
        json!({
            "model": "some-model",
            "max_tokens": 256,
            "tools": [{ "type": "function", "function": {
                "name": "look", "description": "Look around", "parameters": { "type": "object" },
            }}],
            "messages": [
                { "role": "system", "content": "Be brief." },
                { "role": "user", "content": [
                    { "type": "text", "text": "What are these?" },
                    jpeg,
                    { "type": "image_url", "image_url": { "url": "https://example.com/cat.png" } },
                    { "type": "file", "file": {
                        "filename": "document.pdf",
                        "file_data": "data:application/pdf;base64,JVBERi0=",
                    }},
                ]},
            ],
        })
    );
    let messages = &requests[1].body["messages"];
    assert_eq!(messages[2]["reasoning_content"], "hmm");
    assert_eq!(
        messages[2]["tool_calls"][1]["function"]["arguments"],
        "{\"at\":\"sky\"}"
    );
    assert_eq!(
        messages[3],
        json!({ "role": "tool", "tool_call_id": "call_1", "content": "a photo" })
    );
    assert_eq!(messages[4], json!({ "role": "user", "content": [jpeg] }));
}

#[tokio::test]
async fn anthropic_round_trips_tools_images_and_thinking() {
    let thinking = json!({ "type": "thinking", "thinking": "", "signature": "sig" });
    let tool_use =
        json!({ "type": "tool_use", "id": "t1", "name": "look", "input": { "at": "sky" } });
    let (base, requests) = mock_server(vec![
        claude_reply(json!([thinking, tool_use]), "tool_use"),
        claude_reply(
            json!([{ "type": "text", "text": "A 55\" TV." }]),
            "end_turn",
        ),
    ])
    .await;
    let model = model("anthropic/claude-opus-5-5", &base);

    let response = model
        .completion(request(vec![], multimodal_prompt()))
        .await
        .unwrap();
    assert_eq!(
        response.choice[1..],
        [AssistantContent::tool_call(
            "t1",
            "look",
            json!({ "at": "sky" })
        )]
    );

    let history = vec![
        multimodal_prompt(),
        Message::Assistant {
            content: response.choice,
        },
    ];
    let response = model
        .completion(request(history, tool_result("t1")))
        .await
        .unwrap();
    assert_eq!(response.choice, [AssistantContent::text("A 55\" TV.")]);

    let requests = requests.lock().unwrap();
    assert_eq!(requests[0].request_line, "POST /v1/messages HTTP/1.1");
    assert_eq!(requests[0].header("x-api-key"), Some("test-key"));
    assert_eq!(requests[0].header("anthropic-version"), Some("2023-06-01"));
    let jpeg = json!({ "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": JPEG } });
    assert_eq!(
        requests[0].body,
        json!({
            "model": "claude-opus-5-5",
            "max_tokens": 256,
            "system": "Be brief.",
            "tools": [{ "name": "look", "description": "Look around", "input_schema": { "type": "object" } }],
            "messages": [{ "role": "user", "content": [
                { "type": "text", "text": "What are these?" },
                jpeg,
                { "type": "image", "source": { "type": "url", "url": "https://example.com/cat.png" } },
                { "type": "document", "source": {
                    "type": "base64", "media_type": "application/pdf", "data": "JVBERi0=",
                }},
            ]}],
        })
    );
    let messages = &requests[1].body["messages"];
    assert_eq!(
        messages[1],
        json!({ "role": "assistant", "content": [thinking, tool_use] })
    );
    assert_eq!(
        messages[2]["content"],
        json!([{ "type": "tool_result", "tool_use_id": "t1", "content": [
            { "type": "text", "text": "a photo" }, jpeg,
        ]}])
    );
}

#[tokio::test]
async fn provider_specific_settings_reach_the_request() {
    for (name, path, key_header, setting) in [
        (
            "openai/m",
            "/chat/completions",
            "authorization",
            "/reasoning_effort",
        ),
        (
            "openrouter/a/m",
            "/chat/completions",
            "authorization",
            "/reasoning/effort",
        ),
        (
            "anthropic/m",
            "/v1/messages",
            "x-api-key",
            "/output_config/effort",
        ),
        (
            "azure/m",
            "/openai/v1/chat/completions",
            "api-key",
            "/reasoning_effort",
        ),
        (
            "ollama/m",
            "/v1/chat/completions",
            "authorization",
            "/reasoning_effort",
        ),
    ] {
        let reply = if name == "anthropic/m" {
            claude_reply(json!([]), "end_turn")
        } else {
            chat_reply(json!({ "content": "ok" }), "stop")
        };
        let (base, requests) = mock_server(vec![reply]).await;
        let model = ModelRouter::builder(name)
            .api_key("test-key")
            .api_base(base)
            .reasoning_effort("high")
            .prompt_caching(true)
            .extra_body("seed", json!(7))
            .header("x-team", "research")
            .build()
            .unwrap();
        model.completion(hello()).await.unwrap();

        let requests = requests.lock().unwrap();
        let sent = &requests[0];
        assert_eq!(sent.request_line, format!("POST {path} HTTP/1.1"), "{name}");
        assert!(
            sent.header(key_header).unwrap().ends_with("test-key"),
            "{name}"
        );
        assert_eq!(sent.header("x-team"), Some("research"), "{name}");
        assert_eq!(sent.body.pointer(setting).unwrap(), "high", "{name}");
        assert_eq!(sent.body["seed"], 7, "{name}");
        assert_eq!(
            sent.body.get("cache_control").is_some(),
            name == "anthropic/m"
        );
        let limit = if name == "azure/m" {
            "max_completion_tokens"
        } else {
            "max_tokens"
        };
        assert_eq!(sent.body[limit], 256, "{name}");
    }
}

#[tokio::test]
async fn unusable_replies_are_errors() {
    let call = |arguments: &str| json!({ "tool_calls": [{ "id": "c", "function": { "name": "look", "arguments": arguments } }] });
    let tool_use = json!([{ "type": "tool_use", "id": "t", "name": "look", "input": {} }]);
    for (name, reply, expected) in [
        (
            "groq/m",
            chat_reply(json!({ "refusal": "I can't." }), "stop"),
            "I can't.",
        ),
        (
            "groq/m",
            chat_reply(call("{\"at\": \"tru"), "stop"),
            "Invalid JSON arguments for tool 'look'",
        ),
        (
            "groq/m",
            chat_reply(call("{}"), "length"),
            "increase max_tokens",
        ),
        (
            "groq/m",
            chat_reply(json!({ "content": null }), "content_filter"),
            "content filter",
        ),
        (
            "groq/m",
            (
                200,
                "",
                "{\"error\":{\"message\":\"upstream down\"}}".to_string(),
            ),
            "upstream down",
        ),
        ("groq/m", (200, "", "<html>".to_string()), "not JSON"),
        ("anthropic/m", claude_reply(json!([]), "refusal"), "cyber"),
        (
            "anthropic/m",
            claude_reply(tool_use, "max_tokens"),
            "increase max_tokens",
        ),
    ] {
        let (base, _) = mock_server(vec![reply]).await;
        let error = model(name, &base).completion(hello()).await.unwrap_err();
        assert!(error.to_string().contains(expected), "{expected}: {error}");
    }
}

#[tokio::test]
async fn unsupported_audio_is_an_error() {
    let audio = Message::from(Audio {
        data: "AAAA".to_string(),
        format: Some(ContentFormat::Base64),
        media_type: Some(AudioMediaType::OGG),
    });
    for name in ["openai/m", "anthropic/m"] {
        let error = model(name, "http://localhost:9")
            .completion(request(vec![], audio.clone()))
            .await
            .unwrap_err();
        assert!(
            matches!(error, CompletionError::Request(_)),
            "{name}: {error}"
        );
    }
}

#[tokio::test]
async fn retries_temporary_failures() {
    let failures = [
        (0, "", String::new()),
        (429, "retry-after-ms: 1", String::new()),
        (529, "retry-after: inf", String::new()),
    ];
    let checks = failures.map(|failure| async move {
        let success = chat_reply(json!({ "content": "ok" }), "stop");
        let (base, requests) = mock_server(vec![failure, success]).await;
        let response = model("groq/m", &base).completion(hello()).await.unwrap();
        assert_eq!(response.choice, [AssistantContent::text("ok")]);
        assert_eq!(requests.lock().unwrap().len(), 2);
    });
    futures::future::join_all(checks).await;
}

#[tokio::test]
async fn permanent_failures_are_reported_without_a_retry() {
    for (status, header, body, expected) in [
        (400, "", "<html>Bad proxy</html>", "Bad proxy"),
        (401, "", "{\"error\":{\"message\":\"bad key\"}}", "bad key"),
        (
            400,
            "",
            "[{\"error\":{\"message\":\"gemini says no\"}}]",
            "HTTP 400: gemini says no",
        ),
        (307, "Location: http://localhost:9/", "moved", "moved"),
    ] {
        let reply = (status, header, body.to_string());
        let (base, requests) = mock_server(vec![reply.clone(), reply]).await;
        let error = model("groq/m", &base)
            .completion(hello())
            .await
            .unwrap_err();
        assert!(matches!(error, CompletionError::Api { status: s, .. } if s == status));
        assert!(error.to_string().contains(expected), "{error}");
        assert_eq!(requests.lock().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn agents_run_on_the_model_router_by_default() {
    let (base, _) = mock_server(vec![chat_reply(
        json!({ "content": "Hello there" }),
        "stop",
    )])
    .await;
    unsafe { std::env::set_var("OLLAMA_API_BASE", &base) };
    let agent: SwarmsAgent = SwarmsAgentBuilder::new("ollama/llama3.2").unwrap().build();
    let reply = agent.run("Hi".to_string()).await.unwrap();
    assert!(reply.contains("Hello there"), "{reply}");
}
