//! Tests for `HierarchicalSwarm`, with a scripted director and agents that record their prompts.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use serde_json::json;
use swarms_rs::llm::completion::{AssistantContent, Message};
use swarms_rs::llm::request::{CompletionRequest, CompletionResponse};
use swarms_rs::llm::{CompletionError, Model};
use swarms_rs::structs::agent::{Agent, AgentError};
use swarms_rs::structs::hierarchical_swarm::{
    HierarchicalSwarm, HierarchicalSwarmBuilder, HierarchicalSwarmError,
};

/// Gives scripted replies and records the full message list of every request.
#[derive(Clone, Default)]
struct ScriptedDirector {
    replies: Arc<Mutex<VecDeque<Vec<AssistantContent>>>>,
    requests: Arc<Mutex<Vec<Vec<Message>>>>,
}

impl ScriptedDirector {
    fn new(replies: impl IntoIterator<Item = Vec<AssistantContent>>) -> Self {
        Self {
            replies: Arc::new(Mutex::new(replies.into_iter().collect())),
            requests: Arc::default(),
        }
    }

    fn seen(&self) -> Vec<Vec<Message>> {
        self.requests.lock().unwrap().clone()
    }
}

impl Model for ScriptedDirector {
    type RawCompletionResponse = ();

    fn completion(
        &self,
        request: CompletionRequest,
    ) -> BoxFuture<'_, Result<CompletionResponse<()>, CompletionError>> {
        Box::pin(async move {
            assert_eq!(request.tools.len(), 1);
            let mut messages = request.chat_history;
            messages.push(request.prompt);
            self.requests.lock().unwrap().push(messages);
            let choice = self.replies.lock().unwrap().pop_front();
            Ok(CompletionResponse {
                choice: choice.expect("the script ran out of replies"),
                raw_response: (),
            })
        })
    }
}

type Prompts = Arc<Mutex<Vec<String>>>;

/// Replies `<name> did it`, or always fails.
#[derive(Clone)]
struct StubAgent {
    name: &'static str,
    fails: bool,
    prompts: Prompts,
}

impl StubAgent {
    fn boxed(name: &'static str, fails: bool) -> Box<dyn Agent> {
        Self::recorded(name, fails).0
    }

    fn recorded(name: &'static str, fails: bool) -> (Box<dyn Agent>, Prompts) {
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
            self.prompts.lock().unwrap().push(task);
            if self.fails {
                return Err(AgentError::NoChoiceFound);
            }
            Ok(format!("{} did it", self.name))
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
        format!("{} work", self.name)
    }

    fn clone_box(&self) -> Box<dyn Agent> {
        Box::new(self.clone())
    }
}

fn text(text: &str) -> Vec<AssistantContent> {
    vec![AssistantContent::text(text)]
}

fn orders(id: &str, orders: &[(&str, &str)]) -> Vec<AssistantContent> {
    let orders: Vec<_> = orders
        .iter()
        .map(|(agent_name, task)| json!({ "agent_name": agent_name, "task": task }))
        .collect();
    let arguments = json!({ "plan": "the plan", "orders": orders });
    vec![AssistantContent::tool_call(id, "assign_orders", arguments)]
}

fn swarm(director: &ScriptedDirector) -> HierarchicalSwarmBuilder {
    HierarchicalSwarm::builder(director.clone())
        .add_agent(StubAgent::boxed("Writer", false))
        .add_agent(StubAgent::boxed("Broken", true))
}

fn last_message(messages: &[Message]) -> String {
    format!("{:?}", messages.last().unwrap())
}

#[tokio::test]
async fn the_director_assigns_reviews_and_then_answers() {
    let director = ScriptedDirector::new([
        orders("1", &[("Researcher", "find facts"), ("Writer", "outline")]),
        orders("2", &[("Writer", "write it up")]),
        text("The final answer"),
    ]);
    let (researcher, researcher_prompts) = StubAgent::recorded("Researcher", false);
    let conversation = swarm(&director)
        .add_agent(researcher)
        .build()
        .run("the task")
        .await
        .unwrap();

    let speakers: Vec<String> = conversation
        .history
        .iter()
        .map(|message| message.role.to_string().replace("(Assistant)", ""))
        .collect();
    assert_eq!(
        speakers,
        [
            "User(User)",
            "Director",
            "Researcher",
            "Writer",
            "Director",
            "Writer",
            "Director"
        ]
    );
    let last = conversation.history.last().unwrap().content.to_string();
    assert!(last.ends_with("The final answer"), "{last}");

    let researcher_prompt = &researcher_prompts.lock().unwrap()[0];
    assert!(researcher_prompt.contains("the task"));
    assert!(researcher_prompt.contains("find facts"));

    let requests = director.seen();
    assert_eq!(requests.len(), 3);
    assert!(last_message(&requests[0]).contains("- Writer: Writer work"));
    assert!(last_message(&requests[1]).contains("Researcher did it"));
    assert!(last_message(&requests[1]).contains("2 rounds left"));
    // Claude rejects a conversation whose earlier messages changed.
    assert!(
        requests
            .windows(2)
            .all(|pair| pair[1].starts_with(&pair[0]))
    );
}

#[tokio::test]
async fn unusable_replies_are_sent_back_to_the_director() {
    let director = ScriptedDirector::new([
        text("I can do this alone."),
        orders("1", &[("Nobody", "help")]),
        orders("2", &[("Writer", "write")]),
        orders("3", &[("Writer", "once more")]),
        text("Done"),
    ]);
    let swarm = swarm(&director).max_loops(1).build();
    let conversation = swarm.run("the task").await.unwrap();
    assert_eq!(conversation.history.len(), 4);

    let requests = director.seen();
    assert!(last_message(&requests[1]).contains("Call assign_orders"));
    let correction = last_message(&requests[2]);
    assert!(
        correction.contains("no agent named 'Nobody'"),
        "{correction}"
    );
    assert!(correction.contains("ToolResult"), "{correction}");
    assert!(last_message(&requests[3]).contains("That was the last round"));
    assert!(last_message(&requests[4]).contains("No rounds are left"));

    let director = ScriptedDirector::new([
        orders("1", &[]),
        orders("2", &[("Writer", " ")]),
        vec![AssistantContent::tool_call("3", "assign_orders", json!({}))],
    ]);
    let result = self::swarm(&director).build().run("the task").await;
    assert!(matches!(
        result,
        Err(HierarchicalSwarmError::NoUsableReply(_))
    ));
}

#[tokio::test]
async fn failed_orders_go_back_to_the_director() {
    let director = ScriptedDirector::new([
        orders("1", &[("Broken", "try")]),
        orders("2", &[("Writer", "do it instead")]),
        text("Recovered"),
    ]);
    swarm(&director).build().run("the task").await.unwrap();
    let requests = director.seen();
    assert!(last_message(&requests[1]).contains("This order failed"));

    let director = ScriptedDirector::new([orders("1", &[("Broken", "try")]), text("Made up")]);
    let result = swarm(&director).build().run("the task").await;
    assert!(matches!(result, Err(HierarchicalSwarmError::AgentError(_))));
}

#[tokio::test]
async fn incomplete_setups_are_errors() {
    let director = ScriptedDirector::default();

    let no_agents = HierarchicalSwarm::builder(director.clone()).build();
    let no_agents = no_agents.run("the task").await;
    assert!(matches!(no_agents, Err(HierarchicalSwarmError::NoAgents)));

    let no_task = swarm(&director).build().run("").await;
    assert!(matches!(no_task, Err(HierarchicalSwarmError::NoTask)));

    let no_loops = swarm(&director).max_loops(0).build().run("the task").await;
    assert!(matches!(no_loops, Err(HierarchicalSwarmError::NoLoops)));

    let twins = swarm(&director).add_agent(StubAgent::boxed("Writer", false));
    let twins = twins.build().run("the task").await;
    assert!(
        matches!(twins, Err(HierarchicalSwarmError::DuplicateAgentName(name)) if name == "Writer")
    );
}
