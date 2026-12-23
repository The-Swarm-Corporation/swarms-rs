# AGENTS.md

Guidance for AI coding agents (Codex, Cursor, Copilot, Jules, Claude Code and others) working with **swarms-rs**, the Rust implementation of the Swarms multi-agent orchestration framework.

## Quickstart

```bash
cargo add swarms-rs
cargo add tokio --features full
cargo add anyhow
export OPENROUTER_API_KEY="..."   # or OPENAI_API_KEY, ANTHROPIC_API_KEY, DEEPSEEK_API_KEY
```

```rust
use swarms_rs::llm::provider::openrouter::OpenRouter;
use swarms_rs::structs::agent::Agent;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let agent = OpenRouter::from_env_with_model("anthropic/claude-opus-5.5")
        .agent_builder()
        .agent_name("Researcher")
        .system_prompt("You are a concise research assistant.")
        .build();

    println!("{}", agent.run("What is a vector database?".to_string()).await?);
    Ok(())
}
```

## Where to look

- **[`CLAUDE.md`](./CLAUDE.md)**: the full contribution rules. Read it before opening a PR.
- **[`README.md`](./README.md)**: providers, tools, MCP and every multi-agent structure, with examples.
- **[`docs/`](./docs)**: deeper guides for conversations, persistence, batching and routing.
- **[`swarms-rs/examples/`](./swarms-rs/examples)** and **[`examples/`](./examples)**: runnable examples. One is probably close to what you need.
- **Workspace**: `swarms-rs` (the library), `swarms-macro` (the `#[tool]` macro) and `examples/*`.

## Contributing to this repository

- Commit, PR and issue titles use WARP: `[TYPE][Function/FileName][Short description]`.
- Every PR must state exactly which coding agent made it (Claude Code, Cursor, Codex, Copilot and so on) and the **exact model version** it ran (not just the provider or model family), in a "Generated with" line at the end of the body. Commits carry a matching co-author trailer. A PR written without a coding agent says so on that line. PRs that leave it out will be rejected and closed.
- Never lie about authorship. Do not name a different agent or model than the one that did the work, claim a person wrote what an agent wrote, or strip the markers. A PR caught misstating its agent or model is closed, and its author's other PRs are reviewed again.
- Only PRs made with the latest generation of frontier models are accepted: for Anthropic, Claude Opus 5.5 or Claude Fable 5.2; for other providers, their newest flagship generation. PRs made with an older generation (such as Claude Opus 5 or Fable 5.1) or a smaller tier (such as Claude Sonnet or Haiku, or a mini or flash model), including any single commit made by one, will be closed.
- Issues and PRs with the word "bounty" in the title or body are not accepted and will be closed. Never open one to claim, propose or ask about a bounty.
- Label every PR when you open it: one category from the WARP `TYPE`, an area for each part of the workspace the PR changes, and `ai-generated` when an agent wrote any part of it. Read the labels back with `gh pr view <number> --json labels --jq '.labels[].name'` and add any that are missing with `gh api -X POST repos/The-Swarm-Corporation/swarms-rs/issues/<number>/labels -f 'labels[]=structs'`. Do not report the PR as opened until they are all there.
- One issue per PR. Change only what the issue asks for, and do not add dependencies without asking first.
- Run `cargo fmt --all`, `cargo clippy --all-targets --all-features -- -D warnings` and `cargo test --workspace --all-features` before opening a PR.
- Every public item gets a short doc comment. Do not restyle code the PR does not otherwise change.
- Comments are one line. Never write a multi-line comment, and never put conversation details in one.
- Delete dead code instead of commenting it out. PRs that remove code must be net deletive, and removing unused code needs no new test.
- Not every change needs a test. When you add one, keep it small and fast, stub the model and network, and put it in an existing file in `swarms-rs/tests/`, never in a `src/` file.
- Every PR that changes a public type, function, method or parameter updates its rustdoc, the `README.md` and `docs/` pages that mention it, and any example that uses it, in the same PR.

`CLAUDE.md` has the full contribution rules.
