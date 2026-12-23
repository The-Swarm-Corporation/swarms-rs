# ModelRouter

`ModelRouter` is one client for every supported LLM provider. It picks the provider from a `provider/model` name, so switching models is a one-string change. Tools, images and agents work the same way on all of them.

```rust
use swarms_rs::ModelRouter;
use swarms_rs::structs::agent::Agent;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let agent = ModelRouter::new("anthropic/claude-opus-5-5")?
        .agent_builder()
        .system_prompt("You are a helpful assistant.")
        .build();

    println!("{}", agent.run("Hello!".to_string()).await?);
    Ok(())
}
```

Agents use `ModelRouter` by default, so `SwarmsAgentBuilder::new("anthropic/claude-opus-5-5")?` is a shorter way to start the same agent. To run an agent on your own `Model` type, use `SwarmsAgentBuilder::new_with_model`.

`ModelRouter::new` reads the API key from the environment. A missing key, an unknown model name or a malformed URL is returned as a `ModelRouterError`, never a panic.

## Providers

| Prefix | Provider | API key | Base URL override |
|--------|----------|---------|-------------------|
| `openai/` | OpenAI | `OPENAI_API_KEY` | `OPENAI_API_BASE`, `OPENAI_BASE_URL` |
| `anthropic/` | Anthropic | `ANTHROPIC_API_KEY` | `ANTHROPIC_BASE_URL`, `ANTHROPIC_API_BASE` |
| `openrouter/` | OpenRouter | `OPENROUTER_API_KEY` | `OPENROUTER_API_BASE` |
| `deepseek/` | DeepSeek | `DEEPSEEK_API_KEY` | `DEEPSEEK_API_BASE`, `DEEPSEEK_BASE_URL` |
| `gemini/`, `google_ai_studio/` | Google Gemini | `GEMINI_API_KEY`, `GOOGLE_API_KEY` | `GEMINI_API_BASE` |
| `groq/` | Groq | `GROQ_API_KEY` | `GROQ_API_BASE` |
| `mistral/` | Mistral | `MISTRAL_API_KEY` | `MISTRAL_API_BASE` |
| `xai/` | xAI | `XAI_API_KEY` | `XAI_API_BASE` |
| `together_ai/`, `together/` | Together AI | `TOGETHERAI_API_KEY`, `TOGETHER_API_KEY` | `TOGETHERAI_API_BASE`, `TOGETHER_API_BASE` |
| `fireworks_ai/`, `fireworks/` | Fireworks AI | `FIREWORKS_AI_API_KEY`, `FIREWORKS_API_KEY` | `FIREWORKS_AI_API_BASE`, `FIREWORKS_API_BASE` |
| `perplexity/` | Perplexity | `PERPLEXITYAI_API_KEY`, `PERPLEXITY_API_KEY` | `PERPLEXITY_API_BASE` |
| `cerebras/` | Cerebras | `CEREBRAS_API_KEY` | `CEREBRAS_API_BASE` |
| `deepinfra/` | DeepInfra | `DEEPINFRA_API_KEY` | `DEEPINFRA_API_BASE` |
| `cohere/` | Cohere | `COHERE_API_KEY`, `CO_API_KEY` | `COHERE_API_BASE` |
| `moonshot/`, `kimi/` | Moonshot (Kimi) | `MOONSHOT_API_KEY` | `MOONSHOT_API_BASE` |
| `dashscope/` | Alibaba DashScope (Qwen) | `DASHSCOPE_API_KEY` | `DASHSCOPE_API_BASE` |
| `zai/`, `zhipu/` | Z.ai (GLM) | `ZAI_API_KEY` | `ZAI_API_BASE` |
| `sambanova/` | SambaNova | `SAMBANOVA_API_KEY` | `SAMBANOVA_API_BASE` |
| `nvidia_nim/` | NVIDIA NIM | `NVIDIA_NIM_API_KEY`, `NVIDIA_API_KEY` | `NVIDIA_NIM_API_BASE` |
| `huggingface/`, `hf/` | Hugging Face | `HF_TOKEN`, `HUGGINGFACE_API_KEY` | `HUGGINGFACE_API_BASE` |
| `azure/`, `azure_openai/` | Azure OpenAI | `AZURE_API_KEY`, `AZURE_OPENAI_API_KEY` | `AZURE_API_BASE`, `AZURE_OPENAI_ENDPOINT` (required) |
| `ollama/` | Ollama | optional: `OLLAMA_API_KEY` | `OLLAMA_API_BASE` |
| `lm_studio/`, `lmstudio/` | LM Studio | optional: `LM_STUDIO_API_KEY` | `LM_STUDIO_API_BASE` |
| `vllm/`, `hosted_vllm/` | vLLM | optional: `HOSTED_VLLM_API_KEY`, `VLLM_API_KEY` | `HOSTED_VLLM_API_BASE`, `VLLM_API_BASE` (required) |
| `litellm_proxy/` | LiteLLM proxy | optional: `LITELLM_PROXY_API_KEY` | `LITELLM_PROXY_API_BASE` (required) |
| `openai_compatible/`, `custom_openai/` | Any OpenAI-compatible server | optional: `OPENAI_COMPATIBLE_API_KEY` | `OPENAI_COMPATIBLE_API_BASE` (required) |

- **Where several variables are listed**, the first one set wins.
- **Vendors without a prefix of their own**, such as `google/gemini-3.8-flash` or `meta-llama/llama-4-maverick`, go through OpenRouter.
- **To send a vendor listed above through OpenRouter**, add the prefix: `openrouter/anthropic/claude-opus-5.5`.
- **Bare names** work for the best-known families: `gpt-*`, `o1*`, `o3*`, `o4*`, `claude-*`, `deepseek-*`, `gemini-*`, `grok-*` and `mistral-*`.
- **On Azure**, the model is your deployment name, and the base URL is your resource, such as `https://my-resource.openai.azure.com`.
- **On OpenRouter**, set `OPENROUTER_APP_URL` and `OPENROUTER_APP_NAME` to credit your app on its rankings.

Amazon Bedrock and Google Vertex AI are not supported directly, because they need their own request signing. Reach their models through `openrouter/` or `litellm_proxy/`.

## Settings

Use the builder to set anything in code instead of the environment:

```rust
use std::time::Duration;

use serde_json::json;
use swarms_rs::ModelRouter;

fn build() -> Result<ModelRouter, swarms_rs::llm::ModelRouterError> {
    ModelRouter::builder("openai_compatible/my-model")
        .api_base("http://gpu-server:8000/v1")
        .api_key("secret")
        .reasoning_effort("high")
        .timeout(Duration::from_secs(120))
        .max_retries(4)
        .header("x-team", "research")
        .extra_body("seed", json!(7))
        .build()
}
```

| Method | Default | What it does |
|--------|---------|--------------|
| `api_key` | from the environment | The provider's API key |
| `api_base` | the provider's URL | Where requests are sent |
| `reasoning_effort` | the model's own | How much the model thinks, in the field each provider expects |
| `timeout` | 10 minutes | Limit for one attempt |
| `max_retries` | 2 | Extra attempts after a temporary failure |
| `prompt_caching` | off | Anthropic only: caches the repeated start of each request |
| `header` | none | Adds a header to every request |
| `extra_body` | none | Adds a field to every request body, replacing one of the same name |

## Images, audio and documents

```rust
use swarms_rs::ModelRouter;
use swarms_rs::llm::Model;
use swarms_rs::llm::completion::{Message, UserContent};
use swarms_rs::llm::request::CompletionRequest;

async fn describe(model: &ModelRouter, image: &str) -> anyhow::Result<()> {
    let response = model
        .completion(CompletionRequest {
            prompt: Message::User {
                content: vec![
                    UserContent::text("What is in this picture?"),
                    UserContent::image(image, None, None, None),
                ],
            },
            system_prompt: None,
            chat_history: vec![],
            tools: vec![],
            temperature: None,
            max_tokens: Some(1024),
        })
        .await?;

    println!("{:?}", response.choice);
    Ok(())
}
```

- **Images** can be a URL, a data URL or base64 data. JPEG, PNG, GIF and WebP are recognised from the data, so the media type is optional.
- **PDFs** can be base64 data or a URL. Send text documents with `ContentFormat::String`.
- **Audio** must be base64 WAV or MP3. Anthropic accepts none, so it returns an error.
- **Tool results** can hold text and images.

Whether a model accepts each kind of input depends on the model; the provider rejects what it can't read.

## Your own tool loop

Agents run tools for you. If you call `completion` yourself, put the whole `response.choice` back into the history as the assistant message. It can hold `AssistantContent::Reasoning` items, which Claude and some other reasoning models need back unchanged while a tool call is in progress.

## Errors and retries

Rate limits (429), overloads (529), timeouts, server errors and failed connections are retried with a growing delay, or the delay the provider asks for, up to one minute. Everything else fails at once.

| `CompletionError` | When |
|-------------------|------|
| `Api { provider, status, message }` | The provider answered with an HTTP error |
| `Http` | The request timed out or the connection failed |
| `Provider` | The model declined the request, or the provider reported an error in a successful reply |
| `Response` | The reply can't be used, such as a tool call cut off by `max_tokens` |
| `Request` | The input isn't supported by the provider |

## Moving from the old providers

| Before | Now |
|--------|-----|
| `OpenAI::from_env().set_model("gpt-5.5")` | `ModelRouter::new("openai/gpt-5.5")?` |
| `OpenAI::from_url(url, key).set_model("m")` | `ModelRouter::builder("openai_compatible/m").api_base(url).api_key(key).build()?` |
| `Anthropic::from_env_with_model("claude-opus-5-5")` | `ModelRouter::new("anthropic/claude-opus-5-5")?` |
| `Anthropic::from_env().with_effort("high")` | `ModelRouter::builder("anthropic/claude-opus-5-5").reasoning_effort("high").build()?` |
| `OpenRouter::from_env_with_model("openai/gpt-5.5")` | `ModelRouter::new("openrouter/openai/gpt-5.5")?` |
| `OpenRouter::from_env().with_app_name("My app")` | set `OPENROUTER_APP_NAME`, or call `.header("X-OpenRouter-Title", "My app")` |
| `AnyModel::from_model_name("gpt-5.5")` | `ModelRouter::new("gpt-5.5")?` |

`ModelRouter` has no default model, so always name one. It returns raw responses as `serde_json::Value`.
