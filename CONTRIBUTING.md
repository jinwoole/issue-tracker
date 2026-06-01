# Contributing to Issue Tracker

Issue Tracker is a local-first, single-binary issue system for coding agents and automation. Contributions should strengthen the core promise: agents can do useful issue work locally while every accepted mutation is attributable, scoped, and auditable.

## Contributor personas

This repository is maintained with explicit agent-team roles. You do not need to adopt the role names, but use the same ownership boundaries when contributing:

- **PM/product contributors:** clarify user value, roadmap tradeoffs, and non-goals in `docs/product/`.
- **Architect contributors:** keep CLI, HTTP, MCP, auth, storage, and event contracts coherent in `docs/specs/` and implementation.
- **Builder contributors:** make small implementation changes with focused tests and exact command evidence.
- **Reviewer contributors:** independently check diffs for spec compliance, security, and invariant regressions.
- **Growth/docs contributors:** improve README, quickstarts, guides, examples, and first-five-minutes setup.
- **Release contributors:** run deterministic gates, gather evidence, and decide whether a tree is releasable.

Do not use this repository itself as a team queue unless a maintainer explicitly asks. Use issues, external coordination, or the local Issue Tracker binary as directed by the task owner.

## Product invariants

Preserve these invariants in every code, docs, and test change:

- **Actor-attributed mutations:** every accepted user- or agent-visible mutation must be tied to an actor.
- **Scoped tokens fail closed:** missing, invalid, expired, revoked, inactive, or underscoped credentials must not mutate state.
- **Append-only events:** state changes are represented by new events; historical events are not rewritten to change product state.
- **MCP is not a privileged bypass:** MCP and HTTP share authorization semantics, required scopes, and failure behavior.
- **Local-first SQLite:** default state stays local and portable in `.issue-tracker/` unless the user chooses another state directory.
- **Token-safe examples:** examples must not contain real tokens, token hashes, or fake secrets that look usable.

## Setup and toolchain

The Rust toolchain is pinned in `rust-toolchain.toml` to Rust **1.95.0** with `rustfmt` and `clippy` components.

```bash
git clone https://github.com/jinwoole/issue-tracker.git
cd issue-tracker
rustup show
cargo build
```

Useful local commands:

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test --test acceptance
cargo run -- --help
state_dir="$(mktemp -d)"
cargo run -- --state-dir "$state_dir" init --name smoke --project CORE
cargo run -- --state-dir "$state_dir" --json health
rm -rf "$state_dir"
```

Use temporary state directories for smoke tests and examples. Avoid mutating a user's real `.issue-tracker/` directory unless the task explicitly asks for that state.

## Focused checks versus the release gate

Most contributors should run focused checks for the code or docs they changed, for example:

- formatting: `cargo fmt --check`
- a targeted test file or test name when implementation changed
- `cargo run -- --help` or subcommand `--help` when CLI behavior or docs changed
- small scripts that validate docs links, required files, or token-safe examples

Do **not** fan out heavyweight gates across several workers. The full release gate is serialized by the Operator or Release owner:

```bash
scripts/release-check.sh
```

That gate runs formatting, clippy, tests, docs checks, build, CLI smoke, HTTP health, MCP handshake, permission checks, and audit-event checks. Do not run it for ordinary docs-only edits unless the task owner asks.

## Documentation map by task type

Load the relevant docs before changing the matching area:

- Product positioning or roadmap: `docs/product/positioning.md`, `docs/product/sprint-001.md`, and current sprint notes.
- CLI behavior: `README.md`, `docs/guide/cli.md`, `docs/guide/cli-reference.md`, `docs/specs/cli-contract.md`.
- HTTP API: `src/http.rs`, `src/openapi.rs`, `docs/specs/http-api-contract.md`.
- MCP behavior: `src/mcp.rs`, `docs/guide/agent-mcp-quickstart.md`, `docs/guide/codex-mcp.md`, `docs/specs/mcp-contract.md`.
- Auth, scopes, and tokens: `src/lib.rs`, `src/http.rs`, `src/mcp.rs`, `docs/specs/auth-and-scopes.md`, `docs/evals/permission-matrix.md`.
- Storage and event model: `src/storage.rs`, `docs/specs/event-log-invariants.md`.
- Release readiness: `docs/evals/release-checklist.md`, `scripts/release-check.sh`.

If a contract changes, update implementation, tests, and docs together. If you discover documentation drift while working nearby, either fix it in the same small diff or call it out clearly.

## Security and token rules

Treat tokens and actor authority as product-critical security surface:

- Raw token values are shown only once at creation time. Never log them, commit them, or include them in docs.
- Use environment variables in examples, especially `${ISSUE_TRACKER_MCP_TOKEN}`.
- HTTP and MCP examples should pass `Authorization: Bearer ${ISSUE_TRACKER_MCP_TOKEN}` when a bearer token is needed.
- Do not include `token_hash` in user-visible identity views or docs examples.
- New write paths must require an actor, enforce the narrowest relevant scope, and emit an event in the same transaction as the state change.
- Read-only scopes must not imply mutation authority.
- Project allowlists must be applied before pagination or event listing so disallowed project existence does not leak.
- Agent Alignment Review decisions must not let the submitter approve, reject, or request changes on their own review.

## Testing expectations

Prefer tests that prove the invariant you touched:

- Auth/scope changes need positive and negative tests, including fail-closed behavior.
- MCP changes need tool metadata and JSON-RPC error-shape coverage where relevant.
- HTTP route changes need route, status-code, and OpenAPI/spec updates.
- Event-producing mutations need event assertions and negative checks for failed mutations when practical.
- CLI changes need help/reference updates and command smoke evidence.
- Docs-only changes need cheap validation such as required-file checks, link presence checks, and token-placeholder scans.

Keep test state isolated with temporary directories. Do not rely on a developer's existing local database.

## Pull request and review expectations

A good contribution includes:

- A small, focused diff with the task scope clearly stated.
- The docs/specs updated for externally visible behavior.
- Exact checks run and their results.
- Known gaps or deliberately deferred work.
- No unrelated formatting churn.
- No commits, pushes, release tags, or publication steps unless the maintainer explicitly asks.

Reviewers should check the product invariants first, then correctness, maintainability, docs accuracy, and command evidence.

## Non-goals

Do not optimize contributions toward these directions unless a maintainer changes the product direction:

- Hosted SaaS control plane before the local binary is excellent.
- Web UI before CLI, HTTP, and MCP contracts are stable.
- Human-heavy Jira or Linear replacement workflows at the expense of agent-native automation.
- Authorization or event-log bypasses for convenience.
- Real-token examples, shared secrets in docs, or stateful examples that mutate user data by default.
