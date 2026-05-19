# Release Notes

## Sprint 004

Sprint 004 introduces the Agent Alignment Review MVP as the first killer workflow and updates the public framing to: **A local-first, issue-based control plane for coding agents.**

### User-visible changes

- README, product positioning, MCP quickstart, CLI reference, and Korean README now describe Agent Alignment Review across CLI, HTTP, and MCP.
- New alignment scopes are documented: `alignment:read` for review lookup and `alignment:write` for submitting or deciding reviews.
- Token examples now include alignment scopes where the quickstart demonstrates the review loop.
- Bearer-token examples in the edited docs use complete environment-variable forms such as `Authorization: Bearer ${ISSUE_TRACKER_MCP_TOKEN}`.

### Agent Alignment Review notes

- MCP tools: `alignment.get`, `alignment.submit`, and `alignment.decide`.
- HTTP routes: `GET/PUT /api/v1/workspaces/{workspace}/issues/{issue_key}/alignment` and `POST /api/v1/workspaces/{workspace}/issues/{issue_key}/alignment/decision`.
- CLI commands: `issue-tracker alignment get|submit|decide ... --workspace <workspace>`.
- Guardrail: the actor that submitted an alignment review cannot decide its own review.

### Known gaps

- The MVP is still local/headless; there is no hosted approval UI or notification workflow.

## Sprint 003

Sprint 003 rewrites the main onboarding path for potential users: the README now leads with user value, a single copy-pasteable MCP quickstart, accurate token examples, and links into focused guides instead of internal sprint language.

### User-visible changes

- README now has one primary source-build quickstart for a local MCP issue server.
- Bearer-token curl examples use `$ISSUE_TRACKER_MCP_TOKEN` instead of placeholder fragments.
- Agent and Korean quickstart docs now match the same actor/token/audit workflow.
- CLI help/reference text now matches token expiry units, JSONL/CSV import, and issuepack directory export behavior.
- The README quickstart was smoke-tested from a fresh temporary checkout through MCP `tools/list`.

### Release decision

- v0.1 ships with the source-build quickstart as the supported install path.
- Binary distribution and package-manager install paths are explicitly post-v0.1 work.

### Known gaps

- There is still no v0.1 tag, binary package, hosted control plane, web UI, or package-manager install path.

## Sprint 002

Sprint 002 hardens the core MCP agent loop: an MCP-capable coding agent can connect to local Issue Tracker, discover scoped issue tools, create/update/comment/change status, and inspect the append-only audit trail with `issue.get({"include_events": true})`.

### User-visible changes

- README now leads with the target user, local-first/MCP-native promise, trust story, and pre-v0.1 boundaries.
- The five-minute MCP quickstart includes copy-pasteable build/start/token/discovery steps plus a first agent prompt for the create-update-comment-audit loop.
- Korean README parity now reflects the same activation story and safe token examples.
- MCP `tools/list` metadata is release-checked for exact `_meta.requiredScope` values.
- `issue-tracker://issue/{key}/events` resource-template discovery requires both `issue:read` and `event:read`.
- Release smoke now exercises the MCP issue-agent loop and verifies the resulting append-only events.

### Release checks

Before publishing a release, run:

```bash
scripts/release-check.sh
```

The release check covers formatting, clippy, tests, docs presence, README links, release notes sections, malformed bearer-token examples, fresh-state initialization, HTTP auth, MCP `initialize`, scoped `tools/list`, read-only tool filtering, forbidden write calls, unauthorized MCP failure, MCP create/update/comment/status/get-with-events, and event attribution.

### Known gaps

- Exact Claude Code HTTP MCP command syntax varies by Claude Code version, so the docs state the required transport, URL, and header contract rather than pinning one CLI form.
- There is no hosted control plane, web UI, multi-node sync, or broad project-management surface in the v0.1 wedge.
- Release binaries and package-manager install paths are not documented yet; the current quickstart uses `cargo build --release`.
- Import/export interoperability is present at the CLI level, but there is not yet a polished migration guide from GitHub Issues, Linear, Jira, or markdown task files.

## Sprint 001

Sprint 001 is the v0.1 wedge: a local-first, single-binary issue system that agents can use through CLI, HTTP, and Streamable HTTP MCP without bypassing actor attribution or scoped authorization.

### User-visible changes

- A single `issue-tracker` binary owns the local CLI, HTTP API, and MCP server.
- Local state initializes into `.issue-tracker/` with a portable SQLite database.
- Workspaces, projects, users, actors, scoped tokens, issues, comments, links, imports, exports, and event history are available from the CLI.
- The HTTP API exposes health, readiness, auth identity, issue, comment, status, token, config, import, export, and event routes under `/api/v1/...`.
- Streamable HTTP MCP is exposed at `POST /mcp` on the same server.
- MCP `initialize` and `tools/list` require bearer-token auth and fail closed for missing, revoked, expired, or insufficient tokens.
- MCP `tools/list` is scope-aware: read-only tokens see read tools, while write tools are hidden unless the token can call them.
- Write mutations through HTTP or MCP are attributed to the token actor and recorded in the append-only event log.
- Docs now include a five-minute MCP quickstart for Hermes, Codex, Claude Code, and other agent clients.

### Agent integration notes

- Hermes Agent should use an HTTP MCP server entry in `~/.hermes/config.yaml` with `url: "http://127.0.0.1:8787/mcp"` and `Authorization: "Bearer ${ISSUE_TRACKER_MCP_TOKEN}"`.
- Codex should register Issue Tracker as a URL-based MCP server with `codex mcp add issue-tracker --url http://127.0.0.1:8787/mcp --bearer-token-env-var ISSUE_TRACKER_MCP_TOKEN`.
- Claude Code should be configured for Streamable HTTP/HTTP MCP, not stdio, and should send the same bearer authorization header on every request.

### Release checks

Before publishing a release, run:

```bash
scripts/release-check.sh
```

The release check covers formatting, clippy, tests, docs presence, README links, release notes sections, malformed bearer-token examples, fresh-state initialization, HTTP auth, MCP `initialize`, MCP `tools/list`, read-only tool filtering, forbidden write calls, unauthorized MCP failure, and mutation event attribution.

### Known gaps

- Exact Claude Code HTTP MCP command syntax varies by Claude Code version, so the docs state the required transport, URL, and header contract rather than pinning one CLI form.
- There is no hosted control plane, web UI, multi-node sync, or broad project-management surface in the v0.1 wedge.
- Release binaries and package-manager install paths are not documented yet; the current quickstart uses `cargo build --release`.
- Import/export interoperability is present at the CLI level, but there is not yet a polished migration guide from GitHub Issues, Linear, Jira, or markdown task files.
