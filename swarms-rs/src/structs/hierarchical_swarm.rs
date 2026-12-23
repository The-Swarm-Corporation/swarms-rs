//! A director splits a task into orders for its agents, reviews the results, and writes the answer.

use std::collections::HashSet;

use futures::future::{BoxFuture, join_all};
use serde::Deserialize;
use serde_json::json;
use thiserror::Error;

use crate::{
    llm::{
        CompletionError, Model,
        completion::{AssistantContent, Message, ToolResultContent, UserContent},
        request::{CompletionRequest, ToolDefinition},
    },
    structs::{
        agent::{Agent, AgentError},
        conversation::{AgentConversation, Role},
    },
};

const DIRECTOR_NAME: &str = "Director";
const ASSIGN_ORDERS: &str = "assign_orders";
const MAX_REPLY_ATTEMPTS: u32 = 3;
const DIRECTOR_PROMPT: &str = "\
You are the director of a team of agents. You plan the work and review it; your agents do it.

- Give out work only by calling assign_orders. Orders in the same call run at the same time.
- Give each order to the agent whose description fits it best. An agent can get several orders, or none.
- An agent sees only the overall task and its own order, so put everything else it needs in the order.
- When results come back, check them against the task. If something is missing, wrong or failed, assign new orders that fix it.
- When the results are good enough, reply with the complete final answer as plain text, without calling a tool. Write it for the person who asked, and don't mention the agents.";

trait Director: Send + Sync {
    fn reply(
        &self,
        request: CompletionRequest,
    ) -> BoxFuture<'_, Result<Vec<AssistantContent>, CompletionError>>;
}

impl<M> Director for M
where
    M: Model + Send + Sync,
    M::RawCompletionResponse: Send,
{
    fn reply(
        &self,
        request: CompletionRequest,
    ) -> BoxFuture<'_, Result<Vec<AssistantContent>, CompletionError>> {
        Box::pin(async move { Ok(self.completion(request).await?.choice) })
    }
}

#[derive(Deserialize)]
struct OrderBatch {
    #[serde(default)]
    plan: String,
    orders: Vec<Order>,
}

#[derive(Deserialize)]
struct Order {
    agent_name: String,
    task: String,
}

struct OrderCall {
    id: String,
    batch: OrderBatch,
}

enum DirectorTurn {
    Orders(Vec<OrderCall>),
    Answer(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Expected {
    Orders,
    OrdersOrAnswer,
    Answer,
}

/// Builder for [`HierarchicalSwarm`].
pub struct HierarchicalSwarmBuilder {
    name: String,
    director: Box<dyn Director>,
    instructions: String,
    agents: Vec<Box<dyn Agent>>,
    max_loops: u32,
}

impl HierarchicalSwarmBuilder {
    /// Set the name recorded on the conversation.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Give the director extra instructions, on top of how it runs the team.
    pub fn instructions(mut self, instructions: impl Into<String>) -> Self {
        self.instructions = instructions.into();
        self
    }

    /// Add one agent to the team; the director picks agents by name and description.
    pub fn add_agent(mut self, agent: Box<dyn Agent>) -> Self {
        self.agents.push(agent);
        self
    }

    /// Add several agents to the team.
    pub fn agents(mut self, agents: Vec<Box<dyn Agent>>) -> Self {
        self.agents.extend(agents);
        self
    }

    /// Set the most rounds of orders the director can give; 3 by default.
    pub fn max_loops(mut self, max_loops: u32) -> Self {
        self.max_loops = max_loops;
        self
    }

    /// Build the swarm.
    pub fn build(self) -> HierarchicalSwarm {
        HierarchicalSwarm {
            name: self.name,
            director: self.director,
            instructions: self.instructions,
            agents: self.agents,
            max_loops: self.max_loops,
        }
    }
}

/// A director that assigns orders to a team of agents, reviews their results, and answers the task.
pub struct HierarchicalSwarm {
    name: String,
    director: Box<dyn Director>,
    instructions: String,
    agents: Vec<Box<dyn Agent>>,
    max_loops: u32,
}

impl HierarchicalSwarm {
    /// Start building a swarm whose director runs on `director`, a model that supports tool calls.
    pub fn builder<M>(director: M) -> HierarchicalSwarmBuilder
    where
        M: Model + Send + Sync + 'static,
        M::RawCompletionResponse: Send,
    {
        HierarchicalSwarmBuilder {
            name: "HierarchicalSwarm".to_string(),
            director: Box::new(director),
            instructions: String::new(),
            agents: Vec::new(),
            max_loops: 3,
        }
    }

    /// Run rounds of orders until the director answers; the answer is the last message.
    pub async fn run(
        &self,
        task: impl Into<String>,
    ) -> Result<AgentConversation, HierarchicalSwarmError> {
        let task = task.into();
        self.validate(&task)?;

        let mut conversation = AgentConversation::new(self.name.clone());
        conversation.add(Role::User("User".to_string()), task.clone());

        let mut history = Vec::new();
        let mut prompt = Message::user(self.first_prompt(&task));
        let mut any_succeeded = false;
        let mut first_error = None;

        for round in 1..=self.max_loops {
            let expected = if round == 1 {
                Expected::Orders
            } else {
                Expected::OrdersOrAnswer
            };
            let calls = match self.ask(&mut history, prompt, expected).await? {
                DirectorTurn::Orders(calls) => calls,
                DirectorTurn::Answer(answer) => {
                    return finish(conversation, answer, any_succeeded, first_error);
                },
            };
            for call in &calls {
                conversation.add(director_role(), describe_orders(&call.batch));
            }

            let mut content = Vec::with_capacity(calls.len() + 1);
            for (call, results) in calls.iter().zip(self.run_orders(&task, &calls).await) {
                let mut report = Vec::with_capacity(results.len());
                for (order, result) in call.batch.orders.iter().zip(results) {
                    let text = match result {
                        Ok(answer) => {
                            any_succeeded = true;
                            answer
                        },
                        Err(e) => {
                            tracing::error!(
                                "| hierarchical swarm | Agent: {} | Error: {e}",
                                order.agent_name
                            );
                            let text = format!("This order failed: {e}");
                            first_error.get_or_insert(e);
                            text
                        },
                    };
                    report.push(format!("### {}\n{text}", order.agent_name));
                    conversation.add(Role::Assistant(order.agent_name.clone()), text);
                }
                let report = vec![ToolResultContent::text(report.join("\n\n"))];
                content.push(UserContent::tool_result(call.id.clone(), report));
            }
            content.push(UserContent::text(match self.max_loops - round {
                0 => "That was the last round. Reply with the final answer as plain text.".into(),
                left => format!(
                    "Review these results. Assign more orders if they are needed ({left} rounds \
                     left), or reply with the final answer as plain text."
                ),
            }));
            prompt = Message::User { content };
        }

        match self.ask(&mut history, prompt, Expected::Answer).await? {
            DirectorTurn::Answer(answer) => {
                finish(conversation, answer, any_succeeded, first_error)
            },
            DirectorTurn::Orders(_) => Err(HierarchicalSwarmError::NoUsableReply(
                "it assigned orders after the last round".to_string(),
            )),
        }
    }

    fn validate(&self, task: &str) -> Result<(), HierarchicalSwarmError> {
        if self.agents.is_empty() {
            return Err(HierarchicalSwarmError::NoAgents);
        }
        if task.is_empty() {
            return Err(HierarchicalSwarmError::NoTask);
        }
        if self.max_loops == 0 {
            return Err(HierarchicalSwarmError::NoLoops);
        }

        let mut names = HashSet::new();
        match self.agent_names().find(|name| !names.insert(name.clone())) {
            Some(name) => Err(HierarchicalSwarmError::DuplicateAgentName(name)),
            None => Ok(()),
        }
    }

    fn agent_names(&self) -> impl Iterator<Item = String> {
        self.agents.iter().map(|agent| agent.name())
    }

    fn first_prompt(&self, task: &str) -> String {
        let team: Vec<String> = self
            .agents
            .iter()
            .map(|agent| match agent.description() {
                description if description.is_empty() => format!("- {}", agent.name()),
                description => format!("- {}: {description}", agent.name()),
            })
            .collect();
        format!(
            "Task: {task}\n\nYour agents:\n{}\n\nYou have at most {} rounds. Assign the first orders.",
            team.join("\n"),
            self.max_loops
        )
    }

    async fn ask(
        &self,
        history: &mut Vec<Message>,
        mut prompt: Message,
        expected: Expected,
    ) -> Result<DirectorTurn, HierarchicalSwarmError> {
        let system_prompt = match self.instructions.trim() {
            "" => DIRECTOR_PROMPT.to_string(),
            instructions => format!("{DIRECTOR_PROMPT}\n\n{instructions}"),
        };

        let mut problem = String::new();
        for _ in 0..MAX_REPLY_ATTEMPTS {
            let reply = self
                .director
                .reply(CompletionRequest {
                    prompt: prompt.clone(),
                    system_prompt: Some(system_prompt.clone()),
                    chat_history: history.clone(),
                    tools: vec![self.assign_orders_tool()],
                    temperature: None,
                    max_tokens: None,
                })
                .await?;

            match self.read_reply(&reply, expected) {
                Ok(turn) => {
                    history.push(prompt);
                    history.push(Message::Assistant { content: reply });
                    return Ok(turn);
                },
                Err(reason) => {
                    tracing::warn!("| hierarchical swarm | Unusable director reply: {reason}");
                    history.push(prompt);
                    prompt = correction(&reply, &reason);
                    history.push(Message::Assistant { content: reply });
                    problem = reason;
                },
            }
        }
        Err(HierarchicalSwarmError::NoUsableReply(problem))
    }

    fn read_reply(
        &self,
        reply: &[AssistantContent],
        expected: Expected,
    ) -> Result<DirectorTurn, String> {
        let mut texts = Vec::new();
        let mut calls = Vec::new();
        for content in reply {
            match content {
                AssistantContent::Text(text) => texts.push(text.text.as_str()),
                AssistantContent::ToolCall(call) => calls.push(call),
                AssistantContent::Reasoning(_) => {},
            }
        }

        if calls.is_empty() {
            let text = texts.join("\n").trim().to_string();
            return match expected {
                Expected::Orders => {
                    Err(format!("Call {ASSIGN_ORDERS} to assign the first orders."))
                },
                _ if text.is_empty() => Err("Your reply was empty.".to_string()),
                _ => Ok(DirectorTurn::Answer(text)),
            };
        }
        if expected == Expected::Answer {
            return Err("No rounds are left. Reply with the final answer as plain text.".into());
        }

        let mut orders = Vec::with_capacity(calls.len());
        for call in calls {
            if call.function.name != ASSIGN_ORDERS {
                return Err(format!("There is no tool named '{}'.", call.function.name));
            }
            let batch: OrderBatch = serde_json::from_value(call.function.arguments.clone())
                .map_err(|e| format!("Nothing was run, because the orders are invalid: {e}."))?;
            self.check_orders(&batch.orders)?;
            orders.push(OrderCall {
                id: call.id.clone(),
                batch,
            });
        }
        Ok(DirectorTurn::Orders(orders))
    }

    fn check_orders(&self, orders: &[Order]) -> Result<(), String> {
        if orders.is_empty() {
            return Err("Nothing was run, because the call had no orders.".to_string());
        }
        for order in orders {
            if !self.agent_names().any(|name| name == order.agent_name) {
                return Err(format!(
                    "Nothing was run, because there is no agent named '{}'. Your agents are: {}.",
                    order.agent_name,
                    self.agent_names().collect::<Vec<_>>().join(", ")
                ));
            }
            if order.task.trim().is_empty() {
                return Err(format!(
                    "Nothing was run, because the order for '{}' has no task.",
                    order.agent_name
                ));
            }
        }
        Ok(())
    }

    async fn run_orders(
        &self,
        task: &str,
        calls: &[OrderCall],
    ) -> Vec<Vec<Result<String, AgentError>>> {
        let calls = calls.iter().map(|call| {
            join_all(call.batch.orders.iter().map(|order| async move {
                let agent = self
                    .agents
                    .iter()
                    .find(|agent| agent.name() == order.agent_name)
                    .ok_or(AgentError::NoChoiceFound)?;
                let prompt = format!(
                    "You are helping with this task: {task}\n\nYour part of it: {}",
                    order.task
                );
                agent.answer(prompt).await
            }))
        });
        join_all(calls).await
    }

    fn assign_orders_tool(&self) -> ToolDefinition {
        ToolDefinition {
            name: ASSIGN_ORDERS.to_string(),
            description: "Give orders to your agents and get their results back.".to_string(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "plan": {
                        "type": "string",
                        "description": "What this round should achieve, in a sentence or two"
                    },
                    "orders": {
                        "type": "array",
                        "description": "The orders to run at the same time",
                        "items": {
                            "type": "object",
                            "properties": {
                                "agent_name": {
                                    "type": "string",
                                    "enum": self.agent_names().collect::<Vec<_>>()
                                },
                                "task": {
                                    "type": "string",
                                    "description": "What the agent should do, with everything it needs to know"
                                }
                            },
                            "required": ["agent_name", "task"]
                        }
                    }
                },
                "required": ["orders"]
            }),
        }
    }
}

fn director_role() -> Role {
    Role::Assistant(DIRECTOR_NAME.to_string())
}

fn describe_orders(batch: &OrderBatch) -> String {
    let orders = batch
        .orders
        .iter()
        .map(|order| format!("- {}: {}", order.agent_name, order.task));
    let plan = Some(batch.plan.clone()).filter(|plan| !plan.is_empty());
    plan.into_iter()
        .chain(orders)
        .collect::<Vec<_>>()
        .join("\n")
}

fn correction(reply: &[AssistantContent], reason: &str) -> Message {
    let mut content: Vec<UserContent> = reply
        .iter()
        .filter_map(|content| match content {
            AssistantContent::ToolCall(call) => Some(UserContent::tool_result(
                call.id.clone(),
                vec![ToolResultContent::text(reason)],
            )),
            _ => None,
        })
        .collect();
    if content.is_empty() {
        content.push(UserContent::text(reason));
    }
    Message::User { content }
}

fn finish(
    mut conversation: AgentConversation,
    answer: String,
    any_succeeded: bool,
    first_error: Option<AgentError>,
) -> Result<AgentConversation, HierarchicalSwarmError> {
    // An answer written after every order failed isn't based on any work.
    if let Some(e) = first_error.filter(|_| !any_succeeded) {
        return Err(e.into());
    }
    conversation.add(director_role(), answer);
    Ok(conversation)
}

/// Errors from running a [`HierarchicalSwarm`].
#[derive(Debug, Error)]
pub enum HierarchicalSwarmError {
    #[error("No agents provided.")]
    NoAgents,
    #[error("No task provided.")]
    NoTask,
    #[error("At least one loop is required.")]
    NoLoops,
    #[error("Two agents are named '{0}'; the director needs unique names.")]
    DuplicateAgentName(String),
    #[error("The director gave no usable reply: {0}")]
    NoUsableReply(String),
    #[error("Director error: {0}")]
    DirectorError(#[from] CompletionError),
    #[error("Every order failed; the first error was: {0}")]
    AgentError(#[from] AgentError),
}
