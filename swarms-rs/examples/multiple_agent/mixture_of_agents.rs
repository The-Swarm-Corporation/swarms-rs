//! Three models answer the same question over two layers, and a fourth merges their answers.

use anyhow::Result;
use swarms_rs::agent::SwarmsAgentBuilder;
use swarms_rs::structs::agent::Agent;
use swarms_rs::structs::mixture_of_agents::MixtureOfAgents;

fn agent(model: &str, name: &str, prompt: &str) -> Result<Box<dyn Agent>> {
    let agent = SwarmsAgentBuilder::new(format!("openrouter/{model}"))?
        .agent_name(name)
        .system_prompt(prompt)
        .build();
    Ok(Box::new(agent))
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenv::dotenv().ok();
    swarms_rs::logging::init_logger();

    let expert = "You are a security engineer. Give specific, practical advice.";
    let editor = "You are a careful editor who writes clear, complete answers.";
    let mixture = MixtureOfAgents::builder(agent("anthropic/claude-opus-5.5", "Editor", editor)?)
        .name("SecurityPanel")
        .add_agent(agent("openai/gpt-5.5", "GPT", expert)?)
        .add_agent(agent("google/gemini-3.8-flash", "Gemini", expert)?)
        .add_agent(agent("deepseek/deepseek-v4-pro", "DeepSeek", expert)?)
        .layers(2)
        .build();

    let conversation = mixture
        .run("What are the five most important steps to secure a Kubernetes cluster?")
        .await?;

    // The last message is the merged answer.
    if let Some(answer) = conversation.history.last() {
        println!("{}", answer.content);
    }
    Ok(())
}
