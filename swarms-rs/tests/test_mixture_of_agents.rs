//! Tests for `MixtureOfAgents`, using agents that record the prompts they receive.

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use swarms_rs::structs::agent::{Agent, AgentError};
use swarms_rs::structs::mixture_of_agents::{MixtureOfAgents, MixtureOfAgentsError};

type Prompts = Arc<Mutex<Vec<String>>>;

/// Replies `<name> answer <n>`, or always fails.
#[derive(Clone)]
struct StubAgent {
    name: &'static str,
    fails: bool,
    prompts: Prompts,
}

impl StubAgent {
    fn boxed(name: &'static str, fails: bool) -> (Box<dyn Agent>, Prompts) {
        let prompts = Prompts::default();
        let agent = StubAgent {
            name,
            fails,
            prompts: Arc::clone(&prompts),
        };
        (Box::new(agent), prompts)
    }
}

impl Agent for StubAgent {
    fn run(&self, task: String) -> BoxFuture<'_, Result<String, AgentError>> {
        Box::pin(async move {
            let mut prompts = self.prompts.lock().unwrap();
            prompts.push(task);
            if self.fails {
                return Err(AgentError::NoChoiceFound);
            }
            Ok(format!("{} answer {}", self.name, prompts.len()))
        })
    }

    fn run_multiple_tasks(
        &mut self,
        _tasks: Vec<String>,
    ) -> BoxFuture<'_, Result<Vec<String>, AgentError>> {
        Box::pin(async { Ok(vec![]) })
    }

    fn plan(&self, _task: String) -> BoxFuture<'_, Result<(), AgentError>> {
        Box::pin(async { Ok(()) })
    }

    fn query_long_term_memory(&self, _task: String) -> BoxFuture<'_, Result<(), AgentError>> {
        Box::pin(async { Ok(()) })
    }

    fn save_task_state(&self, _task: String) -> BoxFuture<'_, Result<(), AgentError>> {
        Box::pin(async { Ok(()) })
    }

    fn is_response_complete(&self, _response: String) -> bool {
        true
    }

    fn id(&self) -> String {
        self.name.to_string()
    }

    fn name(&self) -> String {
        self.name.to_string()
    }

    fn description(&self) -> String {
        String::new()
    }

    fn clone_box(&self) -> Box<dyn Agent> {
        Box::new(self.clone())
    }
}

#[tokio::test]
async fn each_layer_builds_on_the_last_and_the_aggregator_merges_the_final_one() {
    let (first, first_prompts) = StubAgent::boxed("First", false);
    let (second, _) = StubAgent::boxed("Second", false);
    let (merger, merger_prompts) = StubAgent::boxed("Merger", false);
    let mixture = MixtureOfAgents::builder(merger)
        .add_agent(first)
        .add_agent(second)
        .layers(2)
        .build();

    let conversation = mixture.run("the task").await.unwrap();

    let speakers: Vec<String> = conversation
        .history
        .iter()
        .map(|message| message.role.to_string())
        .collect();
    assert_eq!(
        speakers,
        [
            "User(User)",
            "First (layer 1/2)(Assistant)",
            "Second (layer 1/2)(Assistant)",
            "First (layer 2/2)(Assistant)",
            "Second (layer 2/2)(Assistant)",
            "Merger(Assistant)",
        ]
    );
    let last = conversation.history.last().unwrap().content.to_string();
    assert!(last.ends_with("Merger answer 1"), "{last}");

    let first_prompts = first_prompts.lock().unwrap();
    assert_eq!(first_prompts[0], "the task");
    assert!(first_prompts[1].starts_with("the task\n"));
    assert!(first_prompts[1].contains("### Second\nSecond answer 1"));

    let merger_prompt = &merger_prompts.lock().unwrap()[0];
    assert!(merger_prompt.contains("Task: the task"));
    assert!(merger_prompt.contains("### First\nFirst answer 2"));
    assert!(!merger_prompt.contains("First answer 1"), "{merger_prompt}");
}

#[tokio::test]
async fn a_failed_agent_is_skipped_unless_every_agent_fails() {
    let build = |second_fails: bool| {
        let (merger, merger_prompts) = StubAgent::boxed("Merger", false);
        let mixture = MixtureOfAgents::builder(merger)
            .add_agent(StubAgent::boxed("Broken", true).0)
            .add_agent(StubAgent::boxed("Second", second_fails).0)
            .build();
        (mixture, merger_prompts)
    };

    let (mixture, merger_prompts) = build(false);
    let conversation = mixture.run("the task").await.unwrap();
    assert_eq!(conversation.history.len(), 3);
    assert_eq!(
        conversation.history[1].role.to_string(),
        "Second(Assistant)"
    );
    assert!(!merger_prompts.lock().unwrap()[0].contains("Broken"));

    let (mixture, merger_prompts) = build(true);
    let result = mixture.run("the task").await;
    assert!(matches!(result, Err(MixtureOfAgentsError::AgentError(_))));
    assert!(merger_prompts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn incomplete_setups_are_errors() {
    let builder = || MixtureOfAgents::builder(StubAgent::boxed("Merger", false).0);
    let agent = || StubAgent::boxed("First", false).0;

    let no_agents = builder().build().run("the task").await;
    assert!(matches!(no_agents, Err(MixtureOfAgentsError::NoAgents)));

    let no_task = builder().add_agent(agent()).build().run("").await;
    assert!(matches!(no_task, Err(MixtureOfAgentsError::NoTask)));

    let no_layers = builder().add_agent(agent()).layers(0).build();
    let no_layers = no_layers.run("the task").await;
    assert!(matches!(no_layers, Err(MixtureOfAgentsError::NoLayers)));
}
