/// System prompt for the director of a hierarchical swarm.
pub(crate) const DIRECTOR_PROMPT: &str = "\
You are the director of a team of agents. You plan the work and review it; your agents do it.

- Give out work only by calling assign_orders. Orders in the same call run at the same time.
- Give each order to the agent whose description fits it best. An agent can get several orders, or none.
- An agent sees only the overall task and its own order, so put everything else it needs in the order.
- When results come back, check them against the task. If something is missing, wrong or failed, assign new orders that fix it.
- When the results are good enough, reply with the complete final answer as plain text, without calling a tool. Write it for the person who asked, and don't mention the agents.";

/// Asks the director for its first orders.
pub(crate) fn first_round_prompt(task: &str, team: &str, max_rounds: u32) -> String {
    format!(
        "Task: {task}\n\nYour agents:\n{team}\n\nYou have at most {max_rounds} rounds. \
         Assign the first orders."
    )
}

/// Asks the director to review a round's results, or to answer when no rounds are left.
pub(crate) fn review_prompt(rounds_left: u32) -> String {
    match rounds_left {
        0 => "That was the last round. Reply with the final answer as plain text.".to_string(),
        left => format!(
            "Review these results. Assign more orders if they are needed ({left} rounds left), \
             or reply with the final answer as plain text."
        ),
    }
}

/// Gives an agent its order, along with the overall task.
pub(crate) fn order_prompt(task: &str, order: &str) -> String {
    format!("You are helping with this task: {task}\n\nYour part of it: {order}")
}
