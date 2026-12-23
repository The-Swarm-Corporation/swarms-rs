//! A director plans a competitive analysis, assigns the parts, reviews them, and writes the report.

use anyhow::Result;
use swarms_rs::ModelRouter;
use swarms_rs::structs::hierarchical_swarm::HierarchicalSwarm;

#[tokio::main]
async fn main() -> Result<()> {
    dotenv::dotenv().ok();
    swarms_rs::logging::init_logger();

    let director = ModelRouter::new("openrouter/anthropic/claude-opus-5.5")?;
    let worker = ModelRouter::new("openrouter/openai/gpt-5.5")?;

    let researcher = worker
        .agent_builder()
        .agent_name("Researcher")
        .description("Gathers facts about companies, products and markets")
        .build();
    let analyst = worker
        .agent_builder()
        .agent_name("Analyst")
        .description("Compares options and explains strengths, weaknesses and risks")
        .build();
    let critic = worker
        .agent_builder()
        .agent_name("Critic")
        .description("Finds gaps, weak claims and missing evidence in a draft")
        .build();

    let swarm = HierarchicalSwarm::builder(director)
        .name("MarketAnalysis")
        .add_agent(Box::new(researcher))
        .add_agent(Box::new(analyst))
        .add_agent(Box::new(critic))
        .max_loops(3)
        .build();

    let conversation = swarm
        .run("Compare the main approaches to AI inference chips, in one page.")
        .await?;

    // Every order and result, then the director's final answer.
    for message in &conversation.history {
        println!("── {} ──\n{}\n", message.role, message.content);
    }
    Ok(())
}
