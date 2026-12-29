//! One client for every supported LLM provider, picked by a `provider/model` name.

use std::{
    env, fmt,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use futures::future::BoxFuture;
use reqwest::{
    StatusCode, Url,
    header::{HeaderMap, HeaderName, HeaderValue},
};
use serde_json::{Map, Value, json};
use thiserror::Error;

use crate::{
    agent::SwarmsAgentBuilder,
    llm::{
        CompletionError, Model,
        completion::{
            AssistantContent, Audio, AudioMediaType, ContentFormat, Document, DocumentMediaType,
            Image, ImageDetail, Message, MimeType, Reasoning, ToolCall, ToolResult,
            ToolResultContent, UserContent,
        },
        request::{CompletionRequest, CompletionResponse, ToolDefinition},
    },
};

const ANTHROPIC_VERSION: &str = "2023-06-01";
const ANTHROPIC_DEFAULT_MAX_TOKENS: u64 = 16_000;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(600);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_MAX_RETRIES: u32 = 2;
const MAX_RETRY_DELAY: Duration = Duration::from_secs(60);
const OPENROUTER_APP_URL_HEADER: &str = "http-referer";
const OPENROUTER_APP_NAME_HEADER: &str = "x-openrouter-title";
const OPENAI_REASONING_FIELDS: [&str; 2] = ["reasoning_content", "reasoning_details"];
const ERROR_PREVIEW_CHARS: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Protocol {
    ChatCompletions,
    AnthropicMessages,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Auth {
    Bearer,
    XApiKey,
    ApiKey,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EffortField {
    ReasoningEffort,
    OpenRouterReasoning,
    OutputConfig,
}

#[derive(Debug)]
struct ProviderSpec {
    name: &'static str,
    aliases: &'static [&'static str],
    protocol: Protocol,
    auth: Auth,
    effort: EffortField,
    default_base: Option<&'static str>,
    base_vars: &'static [&'static str],
    key_vars: &'static [&'static str],
    key_required: bool,
}

const fn hosted(
    name: &'static str,
    aliases: &'static [&'static str],
    default_base: &'static str,
    base_vars: &'static [&'static str],
    key_vars: &'static [&'static str],
) -> ProviderSpec {
    ProviderSpec {
        name,
        aliases,
        protocol: Protocol::ChatCompletions,
        auth: Auth::Bearer,
        effort: EffortField::ReasoningEffort,
        default_base: Some(default_base),
        base_vars,
        key_vars,
        key_required: true,
    }
}

const fn self_hosted(
    name: &'static str,
    aliases: &'static [&'static str],
    default_base: Option<&'static str>,
    base_vars: &'static [&'static str],
    key_vars: &'static [&'static str],
) -> ProviderSpec {
    ProviderSpec {
        default_base,
        key_required: false,
        ..hosted(name, aliases, "", base_vars, key_vars)
    }
}

const PROVIDERS: &[ProviderSpec] = &[
    hosted(
        "openai",
        &[],
        "https://api.openai.com/v1",
        &["OPENAI_API_BASE", "OPENAI_BASE_URL"],
        &["OPENAI_API_KEY"],
    ),
    ProviderSpec {
        protocol: Protocol::AnthropicMessages,
        auth: Auth::XApiKey,
        effort: EffortField::OutputConfig,
        ..hosted(
            "anthropic",
            &[],
            "https://api.anthropic.com",
            &["ANTHROPIC_BASE_URL", "ANTHROPIC_API_BASE"],
            &["ANTHROPIC_API_KEY"],
        )
    },
    ProviderSpec {
        effort: EffortField::OpenRouterReasoning,
        ..hosted(
            "openrouter",
            &[],
            "https://openrouter.ai/api/v1",
            &["OPENROUTER_API_BASE"],
            &["OPENROUTER_API_KEY"],
        )
    },
    hosted(
        "deepseek",
        &[],
        "https://api.deepseek.com/v1",
        &["DEEPSEEK_API_BASE", "DEEPSEEK_BASE_URL"],
        &["DEEPSEEK_API_KEY"],
    ),
    hosted(
        "gemini",
        &["google_ai_studio"],
        "https://generativelanguage.googleapis.com/v1beta/openai",
        &["GEMINI_API_BASE"],
        &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
    ),
    hosted(
        "groq",
        &[],
        "https://api.groq.com/openai/v1",
        &["GROQ_API_BASE"],
        &["GROQ_API_KEY"],
    ),
    hosted(
        "mistral",
        &[],
        "https://api.mistral.ai/v1",
        &["MISTRAL_API_BASE"],
        &["MISTRAL_API_KEY"],
    ),
    hosted(
        "xai",
        &[],
        "https://api.x.ai/v1",
        &["XAI_API_BASE"],
        &["XAI_API_KEY"],
    ),
    hosted(
        "together_ai",
        &["together"],
        "https://api.together.xyz/v1",
        &["TOGETHERAI_API_BASE", "TOGETHER_API_BASE"],
        &["TOGETHERAI_API_KEY", "TOGETHER_API_KEY"],
    ),
    hosted(
        "fireworks_ai",
        &["fireworks"],
        "https://api.fireworks.ai/inference/v1",
        &["FIREWORKS_AI_API_BASE", "FIREWORKS_API_BASE"],
        &["FIREWORKS_AI_API_KEY", "FIREWORKS_API_KEY"],
    ),
    hosted(
        "perplexity",
        &[],
        "https://api.perplexity.ai",
        &["PERPLEXITY_API_BASE"],
        &["PERPLEXITYAI_API_KEY", "PERPLEXITY_API_KEY"],
    ),
    hosted(
        "cerebras",
        &[],
        "https://api.cerebras.ai/v1",
        &["CEREBRAS_API_BASE"],
        &["CEREBRAS_API_KEY"],
    ),
    hosted(
        "deepinfra",
        &[],
        "https://api.deepinfra.com/v1/openai",
        &["DEEPINFRA_API_BASE"],
        &["DEEPINFRA_API_KEY"],
    ),
    hosted(
        "cohere",
        &[],
        "https://api.cohere.ai/compatibility/v1",
        &["COHERE_API_BASE"],
        &["COHERE_API_KEY", "CO_API_KEY"],
    ),
    hosted(
        "moonshot",
        &["kimi"],
        "https://api.moonshot.ai/v1",
        &["MOONSHOT_API_BASE"],
        &["MOONSHOT_API_KEY"],
    ),
    hosted(
        "dashscope",
        &[],
        "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
        &["DASHSCOPE_API_BASE"],
        &["DASHSCOPE_API_KEY"],
    ),
    hosted(
        "zai",
        &["zhipu"],
        "https://api.z.ai/api/paas/v4",
        &["ZAI_API_BASE"],
        &["ZAI_API_KEY"],
    ),
    hosted(
        "sambanova",
        &[],
        "https://api.sambanova.ai/v1",
        &["SAMBANOVA_API_BASE"],
        &["SAMBANOVA_API_KEY"],
    ),
    hosted(
        "nvidia_nim",
        &[],
        "https://integrate.api.nvidia.com/v1",
        &["NVIDIA_NIM_API_BASE"],
        &["NVIDIA_NIM_API_KEY", "NVIDIA_API_KEY"],
    ),
    hosted(
        "huggingface",
        &["hf"],
        "https://router.huggingface.co/v1",
        &["HUGGINGFACE_API_BASE"],
        &["HF_TOKEN", "HUGGINGFACE_API_KEY"],
    ),
    ProviderSpec {
        auth: Auth::ApiKey,
        default_base: None,
        ..hosted(
            "azure",
            &["azure_openai"],
            "",
            &["AZURE_API_BASE", "AZURE_OPENAI_ENDPOINT"],
            &["AZURE_API_KEY", "AZURE_OPENAI_API_KEY"],
        )
    },
    self_hosted(
        "ollama",
        &[],
        Some("http://localhost:11434/v1"),
        &["OLLAMA_API_BASE"],
        &["OLLAMA_API_KEY"],
    ),
    self_hosted(
        "lm_studio",
        &["lmstudio"],
        Some("http://localhost:1234/v1"),
        &["LM_STUDIO_API_BASE"],
        &["LM_STUDIO_API_KEY"],
    ),
    self_hosted(
        "vllm",
        &["hosted_vllm"],
        None,
        &["HOSTED_VLLM_API_BASE", "VLLM_API_BASE"],
        &["HOSTED_VLLM_API_KEY", "VLLM_API_KEY"],
    ),
    self_hosted(
        "litellm_proxy",
        &[],
        None,
        &["LITELLM_PROXY_API_BASE"],
        &["LITELLM_PROXY_API_KEY"],
    ),
    self_hosted(
        "openai_compatible",
        &["custom_openai"],
        None,
        &["OPENAI_COMPATIBLE_API_BASE"],
        &["OPENAI_COMPATIBLE_API_KEY"],
    ),
];

const BARE_MODEL_PREFIXES: &[(&str, &str)] = &[
    ("gpt-", "openai"),
    ("chatgpt-", "openai"),
    ("o1", "openai"),
    ("o3", "openai"),
    ("o4", "openai"),
    ("claude-", "anthropic"),
    ("deepseek-", "deepseek"),
    ("gemini-", "gemini"),
    ("grok-", "xai"),
    ("mistral-", "mistral"),
    ("codestral-", "mistral"),
    ("devstral-", "mistral"),
    ("magistral-", "mistral"),
    ("ministral-", "mistral"),
    ("pixtral-", "mistral"),
];

fn find_provider(name: &str) -> Option<&'static ProviderSpec> {
    let name = name.to_ascii_lowercase();
    PROVIDERS
        .iter()
        .find(|spec| spec.name == name || spec.aliases.contains(&name.as_str()))
}

/// Errors from building a [`ModelRouter`] client.
#[derive(Debug, Error)]
pub enum ModelRouterError {
    #[error("Unknown model name '{0}'. Use a 'provider/model' name such as 'openai/gpt-5.5'")]
    UnknownModel(String),
    #[error("Model '{model}' needs an API key: set {var} or call api_key()")]
    MissingApiKey { model: String, var: &'static str },
    #[error("Model '{model}' needs an API base URL: set {var} or call api_base()")]
    MissingApiBase { model: String, var: &'static str },
    #[error("Invalid API base URL '{url}': {reason}")]
    InvalidApiBase { url: String, reason: String },
    #[error("Invalid value for header '{name}': {reason}")]
    InvalidHeader { name: String, reason: String },
    #[error("Failed to build the HTTP client: {0}")]
    Client(#[from] reqwest::Error),
}

/// The provider a model name resolves to, and the model ID sent to that provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub provider: &'static str,
    pub model: String,
}

impl Route {
    /// Resolve a model name such as `anthropic/claude-opus-5-5` without reading the environment.
    pub fn parse(name: &str) -> Result<Route, ModelRouterError> {
        let name = name.trim();
        let unknown = || ModelRouterError::UnknownModel(name.to_string());
        let route = |provider: &'static str, model: &str| Route {
            provider,
            model: model.to_string(),
        };

        if let Some((prefix, model)) = name.split_once('/') {
            if prefix.is_empty() || model.is_empty() {
                return Err(unknown());
            }
            if prefix.eq_ignore_ascii_case("openrouter") {
                // `openrouter/auto` is itself an OpenRouter model ID.
                let model = if model.contains('/') { model } else { name };
                return Ok(route("openrouter", model));
            }
            return Ok(match find_provider(prefix) {
                Some(spec) => route(spec.name, model),
                None => route("openrouter", name),
            });
        }

        let lower = name.to_ascii_lowercase();
        BARE_MODEL_PREFIXES
            .iter()
            .find(|(prefix, _)| lower.starts_with(prefix))
            .map(|(_, provider)| route(provider, name))
            .ok_or_else(unknown)
    }
}

/// Builder for a [`ModelRouter`] client; settings left unset come from the environment.
#[derive(Clone)]
pub struct ModelRouterBuilder {
    model_name: String,
    api_key: Option<String>,
    api_base: Option<String>,
    headers: Vec<(String, String)>,
    extra_body: Map<String, Value>,
    reasoning_effort: Option<String>,
    max_retries: u32,
    timeout: Duration,
    prompt_caching: bool,
}

impl ModelRouterBuilder {
    /// Use this API key instead of the provider's environment variable.
    pub fn api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }

    /// Send requests to this base URL instead of the provider's default.
    pub fn api_base(mut self, api_base: impl Into<String>) -> Self {
        self.api_base = Some(api_base.into());
        self
    }

    /// Add a header to every request.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Add a field to every request body, for provider parameters this client doesn't model.
    pub fn extra_body(mut self, name: impl Into<String>, value: Value) -> Self {
        self.extra_body.insert(name.into(), value);
        self
    }

    /// Set the reasoning effort, such as `low`, `medium`, `high`, `xhigh` or `max`.
    pub fn reasoning_effort(mut self, effort: impl Into<String>) -> Self {
        self.reasoning_effort = Some(effort.into());
        self
    }

    /// Retry rate limits, overloads, server errors and dropped connections this many times.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = max_retries;
        self
    }

    /// Give up on a request after this long, retries not included.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Ask Anthropic to cache the request prefix; other providers cache automatically.
    pub fn prompt_caching(mut self, enabled: bool) -> Self {
        self.prompt_caching = enabled;
        self
    }

    /// Resolve the provider, credentials and endpoint, and build the client.
    pub fn build(self) -> Result<ModelRouter, ModelRouterError> {
        let route = Route::parse(&self.model_name)?;
        let spec = find_provider(route.provider)
            .ok_or_else(|| ModelRouterError::UnknownModel(self.model_name.clone()))?;

        let api_key = self
            .api_key
            .map(|key| key.trim().to_string())
            .filter(|key| !key.is_empty())
            .or_else(|| first_env(spec.key_vars));
        if spec.key_required && api_key.is_none() {
            return Err(ModelRouterError::MissingApiKey {
                model: self.model_name,
                var: spec.key_vars[0],
            });
        }

        let api_base = self
            .api_base
            .filter(|base| !base.trim().is_empty())
            .or_else(|| first_env(spec.base_vars))
            .or_else(|| spec.default_base.map(str::to_string))
            .ok_or_else(|| ModelRouterError::MissingApiBase {
                model: self.model_name.clone(),
                var: spec.base_vars[0],
            })?;
        let endpoint = endpoint(spec, &api_base)?;

        let mut headers = HeaderMap::new();
        if let Some(key) = &api_key {
            let (name, value) = match spec.auth {
                Auth::Bearer => ("authorization", format!("Bearer {key}")),
                Auth::XApiKey => ("x-api-key", key.clone()),
                Auth::ApiKey => ("api-key", key.clone()),
            };
            let mut value = header_value(name, &value)?;
            value.set_sensitive(true);
            headers.insert(HeaderName::from_static(name), value);
        }
        if spec.protocol == Protocol::AnthropicMessages {
            headers.insert(
                HeaderName::from_static("anthropic-version"),
                HeaderValue::from_static(ANTHROPIC_VERSION),
            );
        }
        if spec.name == "openrouter" {
            for (var, name) in [
                ("OPENROUTER_APP_URL", OPENROUTER_APP_URL_HEADER),
                ("OPENROUTER_APP_NAME", OPENROUTER_APP_NAME_HEADER),
            ] {
                if let Some(value) = first_env(&[var]) {
                    headers.insert(HeaderName::from_static(name), header_value(name, &value)?);
                }
            }
        }
        if endpoint
            .host_str()
            .is_some_and(|host| host.eq_ignore_ascii_case("api.perplexity.ai"))
        {
            headers.insert(
                HeaderName::from_static("x-pplx-integration"),
                HeaderValue::from_static("swarms-rs"),
            );
        }
        for (name, value) in &self.headers {
            let header_name = HeaderName::from_bytes(name.as_bytes()).map_err(|e| {
                ModelRouterError::InvalidHeader {
                    name: name.clone(),
                    reason: e.to_string(),
                }
            })?;
            headers.insert(header_name, header_value(name, value)?);
        }

        let client = reqwest::Client::builder()
            .user_agent(concat!("swarms-rs/", env!("CARGO_PKG_VERSION")))
            .default_headers(headers)
            .timeout(self.timeout)
            .connect_timeout(CONNECT_TIMEOUT)
            // A redirect to another host would carry the API key header with it.
            .redirect(reqwest::redirect::Policy::none())
            .build()?;

        let uses_max_completion_tokens = spec.name == "azure"
            || (spec.name == "openai" && endpoint.host_str() == Some("api.openai.com"));

        Ok(ModelRouter {
            spec,
            model: route.model,
            endpoint,
            client,
            max_tokens_field: if uses_max_completion_tokens {
                "max_completion_tokens"
            } else {
                "max_tokens"
            },
            reasoning_effort: self.reasoning_effort,
            extra_body: self.extra_body,
            max_retries: self.max_retries,
            prompt_caching: self.prompt_caching,
        })
    }
}

fn first_env(vars: &[&str]) -> Option<String> {
    vars.iter()
        .filter_map(|var| env::var(var).ok())
        .map(|value| value.trim().to_string())
        .find(|value| !value.is_empty())
}

fn header_value(name: &str, value: &str) -> Result<HeaderValue, ModelRouterError> {
    HeaderValue::from_str(value).map_err(|e| ModelRouterError::InvalidHeader {
        name: name.to_string(),
        reason: e.to_string(),
    })
}

fn endpoint(spec: &ProviderSpec, api_base: &str) -> Result<Url, ModelRouterError> {
    let base = api_base.trim().trim_end_matches('/');
    // These base URLs are usually written without the version path.
    let version = match spec.name {
        "anthropic" | "ollama" => "/v1",
        "azure" => "/openai/v1",
        _ => "",
    };
    let base = base.strip_suffix(version).unwrap_or(base);
    let path = match spec.protocol {
        Protocol::AnthropicMessages => "messages",
        Protocol::ChatCompletions => "chat/completions",
    };
    let invalid = |reason: String| ModelRouterError::InvalidApiBase {
        url: api_base.to_string(),
        reason,
    };
    let url = Url::parse(&format!("{base}{version}/{path}")).map_err(|e| invalid(e.to_string()))?;
    match url.scheme() {
        "http" | "https" => Ok(url),
        scheme => Err(invalid(format!("unsupported scheme '{scheme}'"))),
    }
}

/// A model from any supported provider, chosen by a `provider/model` name.
#[derive(Clone)]
pub struct ModelRouter {
    spec: &'static ProviderSpec,
    model: String,
    endpoint: Url,
    client: reqwest::Client,
    max_tokens_field: &'static str,
    reasoning_effort: Option<String>,
    extra_body: Map<String, Value>,
    max_retries: u32,
    prompt_caching: bool,
}

impl fmt::Debug for ModelRouter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ModelRouter")
            .field("provider", &self.spec.name)
            .field("model", &self.model)
            .field("endpoint", &self.endpoint.as_str())
            .finish_non_exhaustive()
    }
}

impl ModelRouter {
    /// Build a client from a name like `anthropic/claude-opus-5-5` and environment credentials.
    pub fn new(model_name: impl Into<String>) -> Result<Self, ModelRouterError> {
        Self::builder(model_name).build()
    }

    /// Start configuring a client for a name like `openai/gpt-5.5`.
    pub fn builder(model_name: impl Into<String>) -> ModelRouterBuilder {
        ModelRouterBuilder {
            model_name: model_name.into(),
            api_key: None,
            api_base: None,
            headers: Vec::new(),
            extra_body: Map::new(),
            reasoning_effort: None,
            max_retries: DEFAULT_MAX_RETRIES,
            timeout: DEFAULT_TIMEOUT,
            prompt_caching: false,
        }
    }

    /// The name of every supported provider, used as the prefix of a model name.
    pub fn providers() -> impl Iterator<Item = &'static str> {
        PROVIDERS.iter().map(|spec| spec.name)
    }

    /// The provider this client talks to, such as `anthropic`.
    pub fn provider(&self) -> &'static str {
        self.spec.name
    }

    /// The model ID sent to the provider.
    pub fn model(&self) -> &str {
        &self.model
    }

    /// The URL requests are sent to.
    pub fn endpoint(&self) -> &str {
        self.endpoint.as_str()
    }

    /// Start building an agent that runs on this model.
    pub fn agent_builder(&self) -> SwarmsAgentBuilder<Self> {
        SwarmsAgentBuilder::new_with_model(self.clone())
    }

    async fn send(&self, body: &Value) -> Result<Value, CompletionError> {
        let mut attempt = 0;
        loop {
            let (error, retryable, delay) = match self
                .client
                .post(self.endpoint.clone())
                .json(body)
                .send()
                .await
            {
                Ok(response) => {
                    let status = response.status();
                    let delay = retry_after(response.headers());
                    match response.text().await {
                        Ok(text) if status.is_success() => return self.parse_body(&text),
                        Ok(text) => {
                            let error = CompletionError::Api {
                                provider: self.spec.name.to_string(),
                                status: status.as_u16(),
                                message: error_message(&text),
                            };
                            (error, is_retryable_status(status), delay)
                        },
                        Err(e) => (CompletionError::Http(e), true, delay),
                    }
                },
                Err(e) => {
                    let retryable = e.is_timeout() || e.is_connect() || e.is_request();
                    (CompletionError::Http(e), retryable, None)
                },
            };

            if !retryable || attempt >= self.max_retries {
                return Err(error);
            }
            let delay = delay.unwrap_or_else(|| backoff(attempt));
            tracing::warn!(
                "{} request failed ({error}); retry {} of {} in {:?}",
                self.spec.name,
                attempt + 1,
                self.max_retries,
                delay
            );
            tokio::time::sleep(delay).await;
            attempt += 1;
        }
    }

    fn parse_body(&self, text: &str) -> Result<Value, CompletionError> {
        let body: Value = serde_json::from_str(text).map_err(|e| {
            CompletionError::Response(format!(
                "{} returned a body that is not JSON ({e}): {}",
                self.spec.name,
                preview(text)
            ))
        })?;
        if let Some(error) = body.get("error").filter(|error| !error.is_null()) {
            return Err(CompletionError::Provider(format!(
                "{} returned an error: {}",
                self.spec.name,
                error_message(&error.to_string())
            )));
        }
        Ok(body)
    }

    fn request_body(&self, request: CompletionRequest) -> Result<Value, CompletionError> {
        let mut body = match self.spec.protocol {
            Protocol::ChatCompletions => self.chat_completions_body(request)?,
            Protocol::AnthropicMessages => self.anthropic_body(request)?,
        };
        if let Some(effort) = &self.reasoning_effort {
            let (name, value) = match self.spec.effort {
                EffortField::ReasoningEffort => ("reasoning_effort", json!(effort)),
                EffortField::OpenRouterReasoning => ("reasoning", json!({ "effort": effort })),
                EffortField::OutputConfig => ("output_config", json!({ "effort": effort })),
            };
            body.insert(name.to_string(), value);
        }
        body.extend(self.extra_body.clone());
        Ok(Value::Object(body))
    }

    fn chat_completions_body(
        &self,
        request: CompletionRequest,
    ) -> Result<Map<String, Value>, CompletionError> {
        let mut messages = Vec::new();
        if let Some(system) = request.system_prompt.filter(|s| !s.is_empty()) {
            messages.push(json!({ "role": "system", "content": system }));
        }
        for message in request.chat_history.into_iter().chain([request.prompt]) {
            push_chat_message(message, &mut messages)?;
        }

        let mut body = Map::new();
        body.insert("model".into(), json!(self.model));
        body.insert("messages".into(), Value::Array(messages));
        if !request.tools.is_empty() {
            let tools = request.tools.into_iter().map(|tool| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool_schema(tool.parameters),
                    }
                })
            });
            body.insert("tools".into(), Value::Array(tools.collect()));
        }
        if let Some(max_tokens) = request.max_tokens {
            body.insert(self.max_tokens_field.into(), json!(max_tokens));
        }
        if let Some(temperature) = request.temperature {
            body.insert("temperature".into(), json!(temperature));
        }
        Ok(body)
    }

    fn anthropic_body(
        &self,
        request: CompletionRequest,
    ) -> Result<Map<String, Value>, CompletionError> {
        let mut messages = Vec::new();
        for message in request.chat_history.into_iter().chain([request.prompt]) {
            if let Some(message) = anthropic_message(message)? {
                messages.push(message);
            }
        }

        let mut body = Map::new();
        body.insert("model".into(), json!(self.model));
        body.insert(
            "max_tokens".into(),
            json!(request.max_tokens.unwrap_or(ANTHROPIC_DEFAULT_MAX_TOKENS)),
        );
        if let Some(system) = request.system_prompt.filter(|s| !s.is_empty()) {
            body.insert("system".into(), json!(system));
        }
        body.insert("messages".into(), Value::Array(messages));
        if !request.tools.is_empty() {
            let tools = request.tools.into_iter().map(anthropic_tool);
            body.insert("tools".into(), Value::Array(tools.collect()));
        }
        if let Some(temperature) = request.temperature {
            body.insert("temperature".into(), json!(temperature));
        }
        if self.prompt_caching {
            body.insert("cache_control".into(), json!({ "type": "ephemeral" }));
        }
        Ok(body)
    }

    fn parse_choice(&self, raw: &Value) -> Result<Vec<AssistantContent>, CompletionError> {
        match self.spec.protocol {
            Protocol::ChatCompletions => self.chat_completions_choice(raw),
            Protocol::AnthropicMessages => self.anthropic_choice(raw),
        }
    }

    fn chat_completions_choice(
        &self,
        raw: &Value,
    ) -> Result<Vec<AssistantContent>, CompletionError> {
        let choice = raw.pointer("/choices/0").ok_or_else(|| {
            CompletionError::Response(format!("{} returned no choices", self.spec.name))
        })?;
        let message = choice.get("message").ok_or_else(|| {
            CompletionError::Response(format!(
                "{} returned a choice without a message",
                self.spec.name
            ))
        })?;
        if let Some(refusal) = message.get("refusal").and_then(Value::as_str)
            && !refusal.is_empty()
        {
            return Err(CompletionError::Response(format!(
                "Model refused the request: {refusal}"
            )));
        }

        let mut choices = Vec::new();
        let mut block = Map::new();
        for field in OPENAI_REASONING_FIELDS {
            if let Some(value) = message.get(field).filter(|value| has_content(value)) {
                block.insert(field.to_string(), value.clone());
            }
        }
        let summary = ["reasoning_content", "reasoning"]
            .iter()
            .find_map(|field| message.get(*field).and_then(Value::as_str))
            .unwrap_or_default();
        if !block.is_empty() || !summary.is_empty() {
            choices.push(AssistantContent::Reasoning(Reasoning {
                summary: summary.to_string(),
                block: Value::Object(block),
            }));
        }

        let text = match message.get("content") {
            Some(Value::String(text)) => text.clone(),
            Some(Value::Array(parts)) => parts
                .iter()
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join(""),
            _ => String::new(),
        };
        let has_text = !text.is_empty();
        if has_text {
            choices.push(AssistantContent::text(text));
        }

        let mut has_tool_call = false;
        for call in message
            .get("tool_calls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let name = call
                .pointer("/function/name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let arguments = tool_arguments(name, call.pointer("/function/arguments"))?;
            let id = call.get("id").and_then(Value::as_str).unwrap_or_default();
            choices.push(AssistantContent::tool_call(id, name, arguments));
            has_tool_call = true;
        }

        match choice.get("finish_reason").and_then(Value::as_str) {
            Some("length") if has_tool_call => Err(truncated_tool_call()),
            Some("length") => {
                tracing::warn!("{} response was truncated at max_tokens", self.spec.name);
                Ok(choices)
            },
            Some("content_filter") if !has_text && !has_tool_call => {
                Err(CompletionError::Response(
                    "The provider's content filter blocked the response".into(),
                ))
            },
            _ => Ok(choices),
        }
    }

    fn anthropic_choice(&self, raw: &Value) -> Result<Vec<AssistantContent>, CompletionError> {
        let mut choices = Vec::new();
        let mut has_tool_call = false;
        for block in raw
            .get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            match block.get("type").and_then(Value::as_str) {
                Some("text") => {
                    let text = block
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if !text.is_empty() {
                        choices.push(AssistantContent::text(text));
                    }
                },
                Some("tool_use") => {
                    let id = block.get("id").and_then(Value::as_str).unwrap_or_default();
                    let name = block
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let input = block.get("input").cloned().unwrap_or_else(|| json!({}));
                    choices.push(AssistantContent::tool_call(id, name, input));
                    has_tool_call = true;
                },
                Some("thinking") | Some("redacted_thinking") => {
                    let summary = block
                        .get("thinking")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    choices.push(AssistantContent::Reasoning(Reasoning {
                        summary: summary.to_string(),
                        block: block.clone(),
                    }));
                },
                _ => {},
            }
        }

        match raw.get("stop_reason").and_then(Value::as_str) {
            Some("refusal") => {
                let details = raw
                    .get("stop_details")
                    .filter(|details| !details.is_null())
                    .map(|details| format!(": {details}"))
                    .unwrap_or_default();
                Err(CompletionError::Provider(format!(
                    "Claude declined the request (stop_reason: refusal){details}"
                )))
            },
            Some("schema_enforcement_failed") => Err(CompletionError::Response(
                "The response did not match the schema (stop_reason: schema_enforcement_failed)"
                    .into(),
            )),
            Some("max_tokens") if has_tool_call => Err(truncated_tool_call()),
            Some("max_tokens") => {
                tracing::warn!("anthropic response was truncated at max_tokens");
                Ok(choices)
            },
            _ => Ok(choices),
        }
    }
}

impl Model for ModelRouter {
    /// The provider's response body as JSON.
    type RawCompletionResponse = Value;

    fn completion(
        &self,
        request: CompletionRequest,
    ) -> BoxFuture<'_, Result<CompletionResponse<Self::RawCompletionResponse>, CompletionError>>
    {
        Box::pin(async move {
            let body = self.request_body(request)?;
            tracing::debug!(
                "{} request to {} for model {}",
                self.spec.name,
                self.endpoint,
                self.model
            );
            let raw_response = self.send(&body).await?;
            let choice = self.parse_choice(&raw_response)?;
            Ok(CompletionResponse {
                choice,
                raw_response,
            })
        })
    }
}

fn is_retryable_status(status: StatusCode) -> bool {
    matches!(
        status.as_u16(),
        408 | 409 | 429 | 500 | 502 | 503 | 504 | 529
    )
}

fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let number = |name: &str| headers.get(name)?.to_str().ok()?.trim().parse::<f64>().ok();
    let seconds = number("retry-after-ms")
        .map(|ms| ms / 1000.0)
        .or_else(|| number("retry-after"))?;
    // Out-of-range values such as `inf` are ignored, so they fall back to the usual backoff.
    let delay = Duration::try_from_secs_f64(seconds).ok()?;
    Some(delay.min(MAX_RETRY_DELAY))
}

fn backoff(attempt: u32) -> Duration {
    let base_ms = 500u64.saturating_mul(1 << attempt.min(4));
    let jitter = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|now| u64::from(now.subsec_nanos() % 250))
        .unwrap_or(0);
    Duration::from_millis(base_ms * (750 + jitter) / 1000)
}

fn error_message(text: &str) -> String {
    if let Ok(body) = serde_json::from_str::<Value>(text) {
        // Gemini wraps its error in an array.
        let body = body.get(0).unwrap_or(&body);
        for pointer in ["/error/message", "/message", "/detail", "/error"] {
            match body.pointer(pointer) {
                Some(Value::String(message)) => return message.clone(),
                Some(value @ (Value::Object(_) | Value::Array(_))) if pointer == "/detail" => {
                    return value.to_string();
                },
                _ => {},
            }
        }
    }
    preview(text)
}

fn preview(text: &str) -> String {
    let mut preview: String = text.chars().take(ERROR_PREVIEW_CHARS).collect();
    if text.chars().count() > ERROR_PREVIEW_CHARS {
        preview.push_str("...");
    }
    preview
}

fn has_content(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        _ => true,
    }
}

fn truncated_tool_call() -> CompletionError {
    CompletionError::Response(
        "Response hit max_tokens during a tool call; increase max_tokens".into(),
    )
}

fn tool_arguments(name: &str, arguments: Option<&Value>) -> Result<Value, CompletionError> {
    match arguments {
        None | Some(Value::Null) => Ok(json!({})),
        Some(Value::String(raw)) if raw.trim().is_empty() => Ok(json!({})),
        Some(Value::String(raw)) => serde_json::from_str(raw.trim()).map_err(|e| {
            CompletionError::Response(format!(
                "Invalid JSON arguments for tool '{name}': {e}. Arguments: {raw}"
            ))
        }),
        Some(value) => Ok(value.clone()),
    }
}

fn tool_schema(mut parameters: Value) -> Value {
    // Some providers reject the `$schema` keyword that schemars adds.
    if let Value::Object(schema) = &mut parameters {
        schema.remove("$schema");
    }
    parameters
}

fn anthropic_tool(tool: ToolDefinition) -> Value {
    json!({
        "name": tool.name,
        "description": tool.description,
        "input_schema": tool_schema(tool.parameters),
    })
}

enum Source<'a> {
    Url(&'a str),
    Base64 {
        media_type: Option<&'a str>,
        data: &'a str,
    },
}

fn source<'a>(data: &'a str, format: Option<&ContentFormat>) -> Source<'a> {
    if let Some((meta, payload)) = data
        .strip_prefix("data:")
        .and_then(|rest| rest.split_once(','))
    {
        let media_type = meta.trim_end_matches(";base64");
        return Source::Base64 {
            media_type: (!media_type.is_empty()).then_some(media_type),
            data: payload,
        };
    }
    let is_url = data.starts_with("http://") || data.starts_with("https://");
    match format {
        Some(ContentFormat::String) => Source::Url(data),
        None if is_url => Source::Url(data),
        _ => Source::Base64 {
            media_type: None,
            data,
        },
    }
}

fn sniff_image_type(data: &str) -> Option<&'static str> {
    [
        ("iVBORw0KGgo", "image/png"),
        ("/9j/", "image/jpeg"),
        ("R0lGOD", "image/gif"),
        ("UklGR", "image/webp"),
    ]
    .into_iter()
    .find(|(prefix, _)| data.starts_with(prefix))
    .map(|(_, media_type)| media_type)
}

fn image_media_type<'a>(image: &Image, from_data_url: Option<&'a str>, data: &str) -> &'a str {
    from_data_url
        .or_else(|| image.media_type.as_ref().map(MimeType::to_mime_type))
        .or_else(|| sniff_image_type(data))
        .unwrap_or("image/png")
}

fn chat_image(image: &Image) -> Value {
    let url = match source(&image.data, image.format.as_ref()) {
        Source::Url(url) => url.to_string(),
        Source::Base64 { media_type, data } => {
            format!(
                "data:{};base64,{data}",
                image_media_type(image, media_type, data)
            )
        },
    };
    let mut image_url = json!({ "url": url });
    if let Some(detail) = &image.detail {
        let detail = match detail {
            ImageDetail::Low => "low",
            ImageDetail::High => "high",
            ImageDetail::Auto => "auto",
        };
        image_url["detail"] = json!(detail);
    }
    json!({ "type": "image_url", "image_url": image_url })
}

fn anthropic_image(image: &Image) -> Value {
    let source = match source(&image.data, image.format.as_ref()) {
        Source::Url(url) => json!({ "type": "url", "url": url }),
        Source::Base64 { media_type, data } => json!({
            "type": "base64",
            "media_type": image_media_type(image, media_type, data),
            "data": data,
        }),
    };
    json!({ "type": "image", "source": source })
}

fn chat_audio(audio: &Audio) -> Result<Value, CompletionError> {
    let Source::Base64 { media_type, data } = source(&audio.data, audio.format.as_ref()) else {
        return Err(CompletionError::Request(
            "Audio must be base64 encoded, not a URL".into(),
        ));
    };
    let format = match (&audio.media_type, media_type) {
        (Some(AudioMediaType::WAV), _) | (None, Some("audio/wav")) => "wav",
        (Some(AudioMediaType::MP3), _) | (None, Some("audio/mp3" | "audio/mpeg")) => "mp3",
        _ => {
            return Err(CompletionError::Request(
                "Only WAV and MP3 audio are supported".into(),
            ));
        },
    };
    Ok(json!({ "type": "input_audio", "input_audio": { "data": data, "format": format } }))
}

enum DocumentSource<'a> {
    PdfUrl(&'a str),
    PdfBase64(&'a str),
    Text(&'a str),
}

fn document_source(document: &Document) -> Result<DocumentSource<'_>, CompletionError> {
    let declared_pdf = document.media_type == Some(DocumentMediaType::PDF);
    if document.format == Some(ContentFormat::String) {
        let is_url = document.data.starts_with("http://") || document.data.starts_with("https://");
        return Ok(if declared_pdf && is_url {
            DocumentSource::PdfUrl(&document.data)
        } else {
            DocumentSource::Text(&document.data)
        });
    }
    match source(&document.data, document.format.as_ref()) {
        Source::Url(url) => Ok(DocumentSource::PdfUrl(url)),
        Source::Base64 { media_type, data } => {
            let is_pdf = match media_type {
                Some(media_type) => media_type == "application/pdf",
                None => declared_pdf || document.media_type.is_none(),
            };
            if is_pdf {
                Ok(DocumentSource::PdfBase64(data))
            } else {
                Err(CompletionError::Request(
                    "Only PDFs can be sent as base64 documents; send text documents with ContentFormat::String"
                        .into(),
                ))
            }
        },
    }
}

fn chat_document(document: &Document) -> Result<Value, CompletionError> {
    let file_data = match document_source(document)? {
        DocumentSource::Text(text) => return Ok(json!({ "type": "text", "text": text })),
        DocumentSource::PdfUrl(url) => url.to_string(),
        DocumentSource::PdfBase64(data) => format!("data:application/pdf;base64,{data}"),
    };
    Ok(json!({
        "type": "file",
        "file": { "filename": "document.pdf", "file_data": file_data },
    }))
}

fn anthropic_document(document: &Document) -> Result<Value, CompletionError> {
    let source = match document_source(document)? {
        DocumentSource::PdfUrl(url) => json!({ "type": "url", "url": url }),
        DocumentSource::PdfBase64(data) => {
            json!({ "type": "base64", "media_type": "application/pdf", "data": data })
        },
        DocumentSource::Text(text) => {
            json!({ "type": "text", "media_type": "text/plain", "data": text })
        },
    };
    Ok(json!({ "type": "document", "source": source }))
}

fn push_chat_message(message: Message, messages: &mut Vec<Value>) -> Result<(), CompletionError> {
    match message {
        Message::User { content } => {
            let mut parts = Vec::new();
            for item in content {
                match item {
                    UserContent::ToolResult(result) => {
                        let (text, images) = split_tool_result(result.content);
                        messages.push(json!({
                            "role": "tool",
                            "tool_call_id": result.id,
                            "content": text,
                        }));
                        parts.extend(images.iter().map(chat_image));
                    },
                    UserContent::Text(text) if text.text.is_empty() => {},
                    UserContent::Text(text) => {
                        parts.push(json!({ "type": "text", "text": text.text }))
                    },
                    UserContent::Image(image) => parts.push(chat_image(&image)),
                    UserContent::Audio(audio) => parts.push(chat_audio(&audio)?),
                    UserContent::Document(document) => parts.push(chat_document(&document)?),
                }
            }
            let content = match parts.as_slice() {
                [] => return Ok(()),
                [part] if part["type"] == "text" => part["text"].clone(),
                _ => Value::Array(parts),
            };
            messages.push(json!({ "role": "user", "content": content }));
        },
        Message::Assistant { content } => {
            let mut texts = Vec::new();
            let mut tool_calls = Vec::new();
            let mut reasoning = Map::new();
            for item in content {
                match item {
                    AssistantContent::Text(text) if !text.text.is_empty() => texts.push(text.text),
                    AssistantContent::Text(_) => {},
                    AssistantContent::ToolCall(call) => tool_calls.push(chat_tool_call(call)),
                    AssistantContent::Reasoning(item) => {
                        if let Value::Object(block) = item.block {
                            for field in OPENAI_REASONING_FIELDS {
                                if let Some(value) = block.get(field) {
                                    reasoning.insert(field.to_string(), value.clone());
                                }
                            }
                        }
                    },
                }
            }
            if texts.is_empty() && tool_calls.is_empty() {
                return Ok(());
            }

            let mut message = Map::new();
            message.insert("role".into(), json!("assistant"));
            message.insert(
                "content".into(),
                if texts.is_empty() {
                    Value::Null
                } else {
                    json!(texts.join("\n"))
                },
            );
            if !tool_calls.is_empty() {
                message.insert("tool_calls".into(), Value::Array(tool_calls));
                // Reasoning models such as DeepSeek and Kimi need it back during tool calls.
                message.extend(reasoning);
            }
            messages.push(Value::Object(message));
        },
    }
    Ok(())
}

fn chat_tool_call(call: ToolCall) -> Value {
    let arguments = match call.function.arguments {
        Value::String(arguments) => arguments,
        arguments => arguments.to_string(),
    };
    json!({
        "id": call.id,
        "type": "function",
        "function": { "name": call.function.name, "arguments": arguments },
    })
}

fn split_tool_result(content: Vec<ToolResultContent>) -> (String, Vec<Image>) {
    let mut texts = Vec::new();
    let mut images = Vec::new();
    for item in content {
        match item {
            ToolResultContent::Text(text) => texts.push(text.text),
            ToolResultContent::Image(image) => images.push(image),
        }
    }
    (texts.join("\n"), images)
}

fn anthropic_message(message: Message) -> Result<Option<Value>, CompletionError> {
    let (role, blocks) = match message {
        Message::User { content } => {
            let mut tool_results = Vec::new();
            let mut others = Vec::new();
            for item in content {
                match item {
                    UserContent::ToolResult(result) => {
                        tool_results.push(anthropic_tool_result(result))
                    },
                    UserContent::Text(text) if text.text.is_empty() => {},
                    UserContent::Text(text) => {
                        others.push(json!({ "type": "text", "text": text.text }))
                    },
                    UserContent::Image(image) => others.push(anthropic_image(&image)),
                    UserContent::Document(document) => others.push(anthropic_document(&document)?),
                    UserContent::Audio(_) => {
                        return Err(CompletionError::Request(
                            "Anthropic does not accept audio input".into(),
                        ));
                    },
                }
            }
            // Tool results must come before any other content in a user message.
            tool_results.extend(others);
            ("user", tool_results)
        },
        Message::Assistant { content } => {
            let mut blocks = Vec::new();
            for item in content {
                match item {
                    AssistantContent::Reasoning(reasoning) => {
                        let block_type = reasoning.block.get("type").and_then(Value::as_str);
                        if matches!(block_type, Some("thinking" | "redacted_thinking")) {
                            blocks.push(reasoning.block);
                        }
                    },
                    AssistantContent::Text(text) if text.text.is_empty() => {},
                    AssistantContent::Text(text) => {
                        blocks.push(json!({ "type": "text", "text": text.text }))
                    },
                    AssistantContent::ToolCall(call) => blocks.push(json!({
                        "type": "tool_use",
                        "id": call.id,
                        "name": call.function.name,
                        "input": tool_input(call.function.arguments)?,
                    })),
                }
            }
            ("assistant", blocks)
        },
    };
    Ok((!blocks.is_empty()).then(|| json!({ "role": role, "content": blocks })))
}

fn tool_input(arguments: Value) -> Result<Value, CompletionError> {
    match arguments {
        Value::Object(_) => Ok(arguments),
        Value::Null => Ok(json!({})),
        Value::String(raw) if raw.trim().is_empty() => Ok(json!({})),
        Value::String(raw) => serde_json::from_str::<Value>(&raw)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| {
                CompletionError::Request(
                    format!("Tool arguments must be a JSON object: {raw}").into(),
                )
            }),
        other => Err(CompletionError::Request(
            format!("Tool arguments must be a JSON object: {other}").into(),
        )),
    }
}

fn anthropic_tool_result(result: ToolResult) -> Value {
    let content: Vec<Value> = result
        .content
        .into_iter()
        .map(|item| match item {
            ToolResultContent::Text(text) => json!({ "type": "text", "text": text.text }),
            ToolResultContent::Image(image) => anthropic_image(&image),
        })
        .filter(|block| block["type"] != "text" || block["text"] != "")
        .collect();
    let mut block = json!({ "type": "tool_result", "tool_use_id": result.id });
    if !content.is_empty() {
        block["content"] = Value::Array(content);
    }
    block
}
