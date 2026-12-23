use anyhow::Result;
use swarms_rs::{
    agent::SwarmsAgentBuilder,
    structs::{agent::Agent, tool::Tool},
};

/// A simple calculator tool for demonstration
#[derive(Debug)]
struct CalculatorTool;

#[derive(Debug, serde::Deserialize)]
struct CalculatorArgs {
    expression: String,
}

impl Tool for CalculatorTool {
    type Error = std::io::Error;
    type Args = CalculatorArgs;
    type Output = String;
    const NAME: &'static str = "calculator";

    fn definition(&self) -> swarms_rs::llm::request::ToolDefinition {
        swarms_rs::llm::request::ToolDefinition {
            name: "calculator".to_string(),
            description: "Evaluate mathematical expressions".to_string(),
            parameters: serde_json::json!({
                "type": "object",
                "properties": {
                    "expression": {
                        "type": "string",
                        "description": "The mathematical expression to evaluate"
                    }
                },
                "required": ["expression"]
            }),
        }
    }

    async fn call(&self, args: Self::Args) -> Result<Self::Output, Self::Error> {
        // Simple calculator implementation
        match args.expression.as_str() {
            "2+2" => Ok("4".to_string()),
            "10*5" => Ok("50".to_string()),
            "15/3" => Ok("5".to_string()),
            "7-3" => Ok("4".to_string()),
            _ => Ok(format!("Result of {}: computed", args.expression)),
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize logging
    dotenv::dotenv().ok();
    env_logger::init();

    // Create agent with pretty printing enabled
    let agent = SwarmsAgentBuilder::new("openai/gpt-4o-mini")?
        .agent_name("PrettyPrintAgent")
        .system_prompt(
            "You are a helpful assistant. When asked to calculate something, use the calculator tool. \
             Keep your responses clear and concise."
        )
        .user_name("User")
        .max_loops(2)
        .temperature(0.3)
        .pretty_print_on(true) // Enable pretty printing with colored panels
        .verbose(true)
        .add_tool(CalculatorTool)
        .build();

    let result = agent
        .run("Calculate 2+2, then 10*5, and explain your reasoning".to_string())
        .await?;

    println!("Result: {}", result);

    Ok(())
}
