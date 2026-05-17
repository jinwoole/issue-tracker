# Baseline Product Review

## Current product shape

Issue Tracker is already a real Rust product, not a sketch:

- Rust 2021 package: `issue-tracker`.
- Single binary entrypoint via `src/main.rs` and `issue_tracker::run()`.
- CLI powered by `clap`.
- HTTP API powered by `axum`.
- MCP endpoint powered by `rmcp` Streamable HTTP server at `/mcp`.
- SQLite storage via `sqlx` with WAL mode and foreign keys.
- OpenAPI document served at `/openapi.json`.
- Acceptance tests exist under `tests/`.
- User-facing docs exist under `README.md` and `docs/guide/`.

## Existing strengths

- Clear product sentence: local-first single-binary issue system for AI agents and automation.
- Authenticated HTTP and MCP paths share the same server.
- Actor model and token scopes are already represented in docs and code.
- Storage schema includes workspaces, users, actors, memberships, tokens, issues, comments, labels, issue links, events, and config snapshots.
- MCP supports tools, resources, and prompts.
- The repo has Korean docs, which is useful for bilingual product development.

## Primary risks

1. **Contract drift**
   - CLI docs, HTTP routes, OpenAPI, MCP tools, and tests may diverge unless release checks compare them.

2. **Auth/scope gaps**
   - The product promise depends on safe agent autonomy. Missing or inconsistent scope checks would be a product-critical bug.

3. **MCP compatibility ambiguity**
   - Codex guide exists, but smoke tests should verify initialization, tools/list, and representative tool calls using the actual protocol headers.

4. **Install-from-scratch friction**
   - The killer workflow depends on a clean build/init/serve/connect path. This needs a deterministic smoke test.

5. **Product docs not yet executable enough**
   - README now states the wedge more sharply, but the next product proof is a copy-paste setup path that creates an actor, creates a scoped token, starts the server, and completes an MCP tools/list call.

## GStack-style product diagnosis

### User

The first user is not a generic project manager. The first user is a technical founder, agent-framework builder, or automation-heavy engineer orchestrating multiple AI agents locally.

### Pain

Existing trackers are either SaaS-first, UI-first, or not safe for autonomous scoped agent mutation. Task files are local but not permissioned or queryable. Agent memory is convenient but not a shared, auditable system of record.

### Wedge

One binary + local SQLite + MCP endpoint + scoped actor tokens + append-only events.

### Ten-star version

An agent harness can connect in minutes, create or receive scoped actors, coordinate work, and produce a complete audit trail that survives across sessions and machines.

### Non-goals that protect the wedge

- No hosted control plane before the local binary is excellent.
- No web UI before CLI/API/MCP contracts are stable.
- No broad Jira/Linear clone surface before the agent workflow is magical.
- No unscoped agent writes, even if they make demos easier.

## README/positioning edits made in this pass

- Promoted the first user from a broad list to a narrow ICP: technical founders, agent-framework builders, and automation-heavy engineers running local multi-agent workflows.
- Added a README killer workflow that moves from binary build to init, scoped actor token, server, and MCP client connection.
- Made local-first, MCP-native, agent-native, and audit-first claims explicit instead of implied.
- Added v0.1 non-goals to avoid accidental drift into hosted SaaS, web UI, broad PM workflows, or free-form memory.
- Fixed README API snippets to use a consistent workspace name and closed authorization header quotes.

## Next missing docs/contracts

- `docs/specs/cli-contract.md`
- `docs/specs/http-api-contract.md`
- `docs/specs/mcp-contract.md`
- `docs/specs/auth-and-scopes.md`
- `docs/specs/event-log-invariants.md`
- `docs/evals/permission-matrix.md`
- `docs/evals/release-checklist.md`

## Recommended Sprint 001 theme

Make Issue Tracker shippable as the minimal agent-native issue substrate.

Success means:

- A new user can build, init, serve, and connect an MCP client from docs.
- Core CLI/API/MCP contracts are documented.
- Release checks verify formatting, tests, CLI smoke, HTTP health, and MCP handshake.
- Permission/scopes are described and tested.
