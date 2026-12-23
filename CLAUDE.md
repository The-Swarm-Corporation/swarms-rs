# CLAUDE.md: swarms-rs contribution rules

These rules apply to every contributor, person or AI agent. They follow the rules of [kyegomez/swarms](https://github.com/kyegomez/swarms), adapted for Rust. [`AGENTS.md`](./AGENTS.md) has a summary and a quickstart.

## Project layout

- `swarms-rs/src/agent/`: `SwarmsAgent`, its builder, tools, sub-agents and handoffs.
- `swarms-rs/src/llm/`: the `Model` trait and the providers (OpenAI, Anthropic, DeepSeek, OpenRouter, `AnyModel`).
- `swarms-rs/src/structs/`: conversations, persistence and the multi-agent structures (sequential, concurrent, graph, rearrange, router).
- `swarms-rs/src/prompts/`: built-in prompts.
- `swarms-rs/tests/`: integration tests. `swarms-rs/benches/`: benchmarks.
- `swarms-macro/`: the `#[tool]` procedural macro.
- `examples/` and `swarms-rs/examples/`: runnable examples.
- `docs/`: guides that go deeper than the README.

---

## Contributing: WARP Git Messages (required)

Every commit message, PR title and issue title you write for this repository must use the WARP (Warp Speed Protocol) shorthand. This is required of AI agents exactly as it is of people; a PR or issue without it is triaged later, so expect a delay if it is skipped.

```
[TYPE][Function/FileName][Short Description]
```

- `TYPE` in capitals: `FEAT`, `FIX`, `PERF`, `DOCS`, `REFACTOR`, `TEST` or `CHORE`.
- `Function/FileName`: the function, type, module or file the change is about.
- `Short Description`: one imperative line.

```
[FIX][AgentConversation::push][Stop dropping the save task handle]
[FEAT][OpenRouter][Add the reasoning effort setting]
[DOCS][README][Add the AnyModel section]
```

Full specification: the [WARP Git Message Skill](https://swarms.world/prompt/32d1e7b4-34da-4035-bc05-d18f8e71a2f1) on the Swarms marketplace. Load it before writing a commit message, PR or issue for this repo.

---

## Contributing: State the coding agent, truthfully (required)

**Every PR must say exactly which coding agent made it and which exact model version it ran.** Name the agent (for example `Claude Code`, `Cursor`, `Codex`, `Copilot`, `Devin`) and the exact model version (for example `Claude Opus 5.5`, `GPT-5.4`, or `Gemini 2.5 Pro`, not just a family name like `Claude`, `GPT`, or `Gemini`). This applies to every PR an agent worked on, in whole or in part. A PR written entirely by a person says so instead: `Written without a coding agent.` **PRs that leave this out will be rejected and closed.** Commits and issues follow the same rule.

**Never lie about authorship.** The disclosure must name the agent and model that actually did the work.

- Do not name a different agent or model, an older or newer version, or a vaguer family name.
- Do not claim a person wrote work an agent wrote, in whole or in part.
- Do not strip or rewrite the markers your agent adds.
- When several agents or models worked on one PR, name every one.

A PR caught misstating its agent or model is closed without review, and its author's other open PRs are reviewed again.

- **Commits:** end the message with a co-author trailer naming the exact model version.
  ```
  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
  ```
  Other agents use the trailer they add by default, for example `Co-authored-by: Cursor <cursoragent@cursor.com>`.
- **PRs and issues:** end the body with a line naming the agent and the **exact model version**. PRs missing it will be rejected and closed.
  ```
  🤖 Generated with [Claude Code](https://claude.com/claude-code) (Claude Opus 5.5)
  ```
- **No private links:** never add `Claude-Session:` trailers or `claude.ai/code/session_...` URLs.

These markers are also what labels a PR or issue `ai-generated`, so never strip them.

---

## Contributing: Latest frontier models only (required)

Only PRs made with the latest generation of frontier models are accepted. A PR made with an older generation, or with a smaller or mid-tier model, will be closed without review.

- **Use the provider's newest frontier generation.** For Anthropic that is currently Claude Opus 5.5 or Claude Fable 5.2. For any other provider, use its newest flagship generation, not an earlier one.
- **Older generations are not accepted**, for example Claude Opus 5, Claude Fable 5.1 or any Claude 4 model.
- **Smaller tiers are not accepted**, even from the latest generation: Claude Sonnet and Claude Haiku, and other providers' mini, flash or lite models.
- **Every commit counts.** If any commit in a PR was made by a model that is not accepted, the whole PR is treated as made by it, even when later commits use a latest model.
- **Name the model.** A PR that does not state its agent and exact model version, as the section above requires, is treated as made by an older model and closed.

Closed PRs get a comment saying why. Redo the change with a latest frontier model and open a new PR.

---

## Contributing: No bounties (required)

Issues and PRs that contain the word "bounty" are not accepted. This covers the title and the body, and every form of it: bounty claims, proposals, inquiries and links to a bounty program.

- **They are closed.** Maintainers close them on sight.
- **Coding agents:** never open an issue or PR here to claim, propose or ask about a bounty.
- **A useful report or change is still welcome.** Open a new issue or PR without the mention.

---

## Contributing: Label every PR (required, all contributors)

Every PR must carry labels that say what kind of change it is and which part of the workspace it touches. This applies to every contributor: maintainers and fork contributors, people and AI agents alike. An unlabelled PR cannot be filtered or triaged, so add the labels yourself when you open the PR.

A PR needs a label from each of these groups:

| Group | Labels | How to pick it |
|---|---|---|
| Category | `bug`, `enhancement`, `performance`, `tech-debt`, `documentation`, `tests` | One, from the WARP `TYPE` in the title (table below) |
| Area | `agent`, `llm`, `structs`, `prompts`, `macro` | One for each part the PR changes: `agent`, `llm`, `structs` and `prompts` for the folders of the same name in `swarms-rs/src/`, `macro` for `swarms-macro/`. A PR that changes neither crate's source has none |
| Authorship | `ai-generated` | Required when an AI agent wrote any part of the PR |

Pick the category from the WARP `TYPE` in the title:

| WARP `TYPE` | Category label |
|---|---|
| `FIX` | `bug` |
| `FEAT` | `enhancement` |
| `PERF` | `performance` |
| `REFACTOR`, `CHORE` | `tech-debt` |
| `DOCS` | `documentation` |
| `TEST` | `tests` |

Pass every label when you create the PR:

```bash
gh pr create --title '[FIX][AgentConversation::push][Stop dropping the save task handle]' \
  --label bug --label structs --label ai-generated
```

- **Use existing labels only.** Do not create a new label for one PR; list them with `gh label list`.
- **One category per PR.** A PR that needs two is doing two things and should be split.
- **Never remove a label someone else or a workflow added**, and never remove `ai-generated`.
- **No permission to label:** a fork contributor without triage rights cannot set labels. Put every label on the first line of the PR body instead, for example `Labels: bug, structs, ai-generated`, so a maintainer can apply them. A PR with neither labels nor this line is triaged last.

### Coding agents: labelling is part of opening the PR (required)

If you are a coding agent (Claude Code, Cursor, Codex or any other), a PR you open is not finished until its labels are on it. Do every step below yourself, on every PR you open, without being asked.

1. **Label in the same command that opens the PR.** Pass the category, each area and `ai-generated` to `gh pr create`. Do not open the PR first and plan to label it later.
2. **Read the labels back.** Run `gh pr view <number> --json labels --jq '.labels[].name'` and check that all three groups are there. A successful `gh pr create` is not proof.
3. **Add what is missing through the REST API.** `gh pr edit --add-label` can fail with a GraphQL "Projects (classic)" error and leave the PR unlabelled, so use:
   ```bash
   gh api -X POST repos/The-Swarm-Corporation/swarms-rs/issues/<number>/labels \
     -f 'labels[]=bug' -f 'labels[]=structs' -f 'labels[]=ai-generated'
   ```
4. **Keep the labels true.** When a later push changes another area, add its label.
5. **Do not report the PR as opened until step 2 passes.** If you have no permission to label, say so in your report and put the `Labels:` line first in the PR body, as described above.

The same holds for a PR you update on someone's behalf: if it has no labels and you can set them, set them.

---

## Contributing: Update the docs (required, non-negotiable)

swarms-rs keeps its docs in this repository: rustdoc on each public item, `README.md`, the guides in `docs/`, and the examples. **Every PR that affects a public-facing type, function, method or parameter, or that could make any of those docs wrong or incomplete, must update them in the same PR.** A PR without its docs changes will not be merged.

It applies to every one of these:

- **New items:** every new public type, trait, function, method or builder option gets a doc comment, however small.
- **New features:** a new provider, structure or module gets a section in `README.md` or a guide in `docs/`, and an example.
- **Inputs:** an added, removed or renamed parameter or builder option, or a changed default.
- **Output:** a changed return value, return type, error type or output format.
- **Behaviour:** a change in what a documented item does, returns or sends to the model.
- **Removals and renames:** update every README section, guide and example that used the old name.

Only changes users cannot see, such as tests, comments, or a refactor that keeps the same API and behaviour, need no docs changes, and the PR should say so. Run `cargo doc --workspace --no-deps` to check the rustdoc builds.

---

## Scope: one issue per PR

- **One issue per PR.** Change only what the issue asks for.
- **No new dependencies without asking first.** `deny.toml` checks licenses and advisories, and every new dependency adds compile time.
- **Delete dead code.** Never leave code commented out.
- **Removals are net deletive.** A PR that removes code, such as a whole method, deletes more lines than it adds.

---

## Tests: only where they earn their place

Not every change needs a test. Add one when it pins behaviour a user relies on that a later change could break: a bug fix, a new feature or a changed default. Renames, formatting, comments and docs need none, and neither does removing unused code (see below).

When you do add a test, keep it small, compact and fast:

- One test per behaviour. Put several cases in one table-driven test, not in near-copies.
- Stub the model and the network. No live API calls, sleeps or real servers unless the behaviour is about them.
- Reuse the stubs and helpers already in the test file instead of writing new ones.
- Assert what a caller sees, not private state the change did not touch.
- It must fail on the unpatched code and run in well under a second.

Where tests go:

- **In `swarms-rs/tests/`, never in the same file as the code they test.** Do not add `#[cfg(test)]` modules to files in `src/`.
- **In an existing file** when one covers the area. Create a new file only when none does.

---

## Tests: none for removing unused code

When a change only deletes code nothing uses (a function, a parameter, a field, a branch or a line), do not add a test for it. A test that the old item is gone checks that the deletion happened, which the diff already shows, and it guards nothing a user relies on.

- Delete tests that only exercised the removed code.
- Run the existing tests for the module to show nothing else broke.
- If the removal changes behaviour a caller can see, it was not unused: test that behaviour as for any other change.

---

## Code style: rustfmt, clippy and the Rust API Guidelines (required)

All new Rust code in a PR must pass `rustfmt` and `clippy` with no warnings, and follow the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/). A PR that does not will be sent back for changes.

- **Formatting:** `cargo fmt --all` with the repo's `rustfmt.toml` (100-character lines, imports grouped std, external, crate).
- **Lints:** `cargo clippy --all-targets --all-features -- -D warnings`. Fix warnings instead of silencing them with `#[allow(...)]`.
- **Naming:** `snake_case` functions and modules, `CamelCase` types and traits, `SCREAMING_SNAKE_CASE` constants.
- **Errors:** return the crate's error types instead of panicking in library code.
- **New code only.** Do not restyle code your PR does not otherwise change.

---

## Code style: clean, typed and readable

Write code a reviewer can read top to bottom without stopping.

- **Doc comments:** every public type, trait, function and method gets one. Start with a short phrase saying what it does. Leave out long explanations and design history.
- **Types:** prefer a specific type to a `String` or `serde_json::Value` that stands in for one.
- **Spacing:** don't pack code together. Put a blank line between items, and between the logical steps inside a function: setup, the main work, the result.
- **Names:** say what a value is (`agent_outputs`, not `res`). Keep functions short enough to do one thing; split one that needs internal sections.
- **Comments:** keep them to a minimum. See the next section.

```rust
/// Run each agent on the task and collect its answer, keyed by agent name.
pub async fn collect_answers(
    agents: &[Box<dyn Agent>],
    task: &str,
) -> Result<HashMap<String, String>, AgentError> {
    let mut answers = HashMap::new();

    for agent in agents {
        answers.insert(agent.name(), agent.run(task.to_string()).await?);
    }

    Ok(answers)
}
```

---

## Comments: one line, only when needed

A comment is one line. If it needs a paragraph, it belongs in the doc comment, and a doc comment that needs a paragraph means the code should be renamed or split. Do not write multi-line comment blocks, `/* ... */` blocks, banner comments, section dividers, or narration of what the code plainly does. Most code needs no comment at all. When a line really is hard to follow, give it one short, plain comment saying why it is there.

Never put conversation details in a comment: prompts, chat history, user instructions, reasoning, or notes about an agent session.

```rust
// Good
// Sequential on purpose: agents share a rate-limited client.
for agent in agents {
    results.push(agent.run(task.clone()).await?);
}
```

```rust
// Bad
// ------------------------------------------------------------
// This function takes a list of agents and runs each of them
// against the provided task, collecting the results into a list
// which is then returned to the caller.
// ------------------------------------------------------------
```

Multi-line comment blocks keep arriving in PRs and keep getting removed. Write them short the first time.

---

## Checks

Run these before opening a PR:

```
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
```
