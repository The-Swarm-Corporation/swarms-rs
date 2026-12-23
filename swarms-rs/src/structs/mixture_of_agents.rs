//! Several agents answer the same task, and an aggregator merges their answers into one.

use futures::future::join_all;
use thiserror::Error;

use crate::structs::{
    agent::{Agent, AgentError},
    conversation::{AgentConversation, Role},
};

/// Builder for [`MixtureOfAgents`].
pub struct MixtureOfAgentsBuilder {
    name: String,
    agents: Vec<Box<dyn Agent>>,
    aggregator: Box<dyn Agent>,
    layers: u32,
}

impl MixtureOfAgentsBuilder {
    /// Set the name recorded on the conversation.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Add one agent that answers the task.
    pub fn add_agent(mut self, agent: Box<dyn Agent>) -> Self {
        self.agents.push(agent);
        self
    }

    /// Add several agents that answer the task.
    pub fn agents(mut self, agents: Vec<Box<dyn Agent>>) -> Self {
        self.agents.extend(agents);
        self
    }

    /// Set how many rounds the agents answer, each one building on the last; 1 by default.
    pub fn layers(mut self, layers: u32) -> Self {
        self.layers = layers;
        self
    }

    /// Build the mixture.
    pub fn build(self) -> MixtureOfAgents {
        MixtureOfAgents {
            name: self.name,
            agents: self.agents,
            aggregator: self.aggregator,
            layers: self.layers,
        }
    }
}

/// Agents that answer a task in parallel, over one or more layers, and an aggregator that merges the answers.
pub struct MixtureOfAgents {
    name: String,
    agents: Vec<Box<dyn Agent>>,
    aggregator: Box<dyn Agent>,
    layers: u32,
}

impl MixtureOfAgents {
    /// Start building a mixture whose answers `aggregator` merges.
    pub fn builder(aggregator: Box<dyn Agent>) -> MixtureOfAgentsBuilder {
        MixtureOfAgentsBuilder {
            name: "MixtureOfAgents".to_string(),
            agents: Vec::new(),
            aggregator,
            layers: 1,
        }
    }

    /// Run every layer, then the aggregator, whose answer is the last message.
    pub async fn run(
        &self,
        task: impl Into<String>,
    ) -> Result<AgentConversation, MixtureOfAgentsError> {
        let task = task.into();
        if self.agents.is_empty() {
            return Err(MixtureOfAgentsError::NoAgents);
        }
        if task.is_empty() {
            return Err(MixtureOfAgentsError::NoTask);
        }
        if self.layers == 0 {
            return Err(MixtureOfAgentsError::NoLayers);
        }

        let mut conversation = AgentConversation::new(self.name.clone());
        conversation.add(Role::User("User".to_string()), task.clone());

        let mut prompt = task.clone();
        let mut answers = String::new();
        for layer in 1..=self.layers {
            let layer_answers = self.run_layer(&prompt).await?;

            for (agent_name, answer) in &layer_answers {
                let speaker = if self.layers == 1 {
                    agent_name.clone()
                } else {
                    format!("{agent_name} (layer {layer}/{})", self.layers)
                };
                conversation.add(Role::Assistant(speaker), answer.clone());
            }

            answers = layer_answers
                .iter()
                .map(|(agent_name, answer)| format!("### {agent_name}\n{answer}"))
                .collect::<Vec<_>>()
                .join("\n\n");
            prompt = format!(
                "{task}\n\nOther agents already answered this task. Use what is right in their \
                 answers, fix what is wrong, and write a better answer of your own.\n\n{answers}"
            );
        }

        let prompt = format!(
            "Merge the answers below into one complete answer to the task. Settle any \
             disagreements, drop what is wrong, and don't mention the separate answers.\n\n\
             Task: {task}\n\nAnswers:\n\n{answers}"
        );
        let merged = self.aggregator.answer(prompt).await?;
        conversation.add(Role::Assistant(self.aggregator.name()), merged);

        Ok(conversation)
    }

    async fn run_layer(&self, prompt: &str) -> Result<Vec<(String, String)>, AgentError> {
        let runs = self.agents.iter().map(|agent| async move {
            let result = agent.answer(prompt.to_string()).await;
            (agent.name(), result)
        });

        let mut answers = Vec::with_capacity(self.agents.len());
        let mut first_error = None;
        for (agent_name, result) in join_all(runs).await {
            match result {
                Ok(answer) => answers.push((agent_name, answer)),
                Err(e) => {
                    tracing::error!("| mixture of agents | Agent: {agent_name} | Error: {e}");
                    first_error.get_or_insert(e);
                },
            }
        }

        // One failed agent doesn't stop the mixture; a layer with no answers does.
        match first_error {
            Some(e) if answers.is_empty() => Err(e),
            _ => Ok(answers),
        }
    }
}

/// Errors from running a [`MixtureOfAgents`].
#[derive(Debug, Error)]
pub enum MixtureOfAgentsError {
    #[error("No agents provided.")]
    NoAgents,
    #[error("No task provided.")]
    NoTask,
    #[error("At least one layer is required.")]
    NoLayers,
    #[error("Agent error: {0}")]
    AgentError(#[from] AgentError),
}
