use anyhow::Result;
use swarms_rs::{llm::ModelRouter, structs::agent::Agent};

#[tokio::test]
async fn test_basic_agent_functionality() -> Result<()> {
    // Skip test if environment variables are not set
    if std::env::var("DEEPSEEK_API_KEY").is_err() {
        println!("Skipping test_basic_agent_functionality: Required environment variables not set");
        return Ok(());
    }

    // Load environment variables from .env file
    dotenv::dotenv().ok();

    let client = ModelRouter::new("deepseek/deepseek-chat")?;

    // Create the agent
    let agent = client
        .agent_builder()
        .system_prompt("You are a helpful assistant.")
        .agent_name("TestAgent")
        .user_name("TestUser")
        .enable_autosave()
        .max_loops(1)
        .save_state_dir("./temp/test_agent_state.json")
        .enable_plan("Split the task into subtasks.".to_owned())
        .build();

    // Test the agent with a simple query
    let response = agent.run("What is 2+2?".to_owned()).await?;

    // Basic assertions
    assert!(!response.is_empty(), "Response should not be empty");
    assert!(
        response.len() > 10,
        "Response should be reasonably detailed"
    );
    assert!(
        response.to_lowercase().contains("4"),
        "Response should contain the answer '4'"
    );

    Ok(())
}

// Helper function to create a mock agent for testing
#[cfg(test)]
fn create_mock_agent() -> impl Agent {
    let client = ModelRouter::builder("openai/mock-model")
        .api_key("mock-key")
        .build()
        .unwrap();

    client
        .agent_builder()
        .system_prompt("You are a test assistant.")
        .agent_name("MockAgent")
        .user_name("TestUser")
        .build()
}

#[tokio::test]
async fn test_agent_creation() -> Result<()> {
    let agent = create_mock_agent();
    assert_eq!(agent.name(), "MockAgent");
    Ok(())
}
