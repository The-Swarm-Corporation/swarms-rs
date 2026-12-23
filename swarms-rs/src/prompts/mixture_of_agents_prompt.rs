/// Asks an agent to improve on the previous layer's answers.
pub(crate) fn next_layer_prompt(task: &str, answers: &str) -> String {
    format!(
        "{task}\n\nOther agents already answered this task. Use what is right in their \
         answers, fix what is wrong, and write a better answer of your own.\n\n{answers}"
    )
}

/// Asks the aggregator to merge the last layer's answers into one.
pub(crate) fn aggregator_prompt(task: &str, answers: &str) -> String {
    format!(
        "Merge the answers below into one complete answer to the task. Settle any \
         disagreements, drop what is wrong, and don't mention the separate answers.\n\n\
         Task: {task}\n\nAnswers:\n\n{answers}"
    )
}
