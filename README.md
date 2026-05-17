# Issue Tracker

[![Status](https://img.shields.io/badge/status-pre--v0.1-orange)](#)
[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

**Issue Tracker is a local-first, single-binary, MCP-native issue system for AI agents and automation.**

It is not trying to be a prettier Jira. It is the small, auditable task substrate an agent harness can run beside a repo: one binary, one SQLite file, one HTTP/MCP server, scoped actor tokens, and an append-only event log for every mutation.

[📖 한국어](docs/ko/README.md) · [Product positioning](docs/product/positioning.md)

---

## Who this is for first

The first user is a technical founder, agent-framework builder, or automation-heavy engineer coordinating multiple AI agents locally.

They already have GitHub Issues, Linear, Jira, markdown task files, or ad-hoc agent memory. The missing piece is a local issue system that autonomous actors can safely mutate without losing attribution, permissions, or history.

## Killer workflow

From a clean machine or repo, the target workflow is:

1. Build or download one binary.
2. Initialize a portable SQLite-backed workspace.
3. Create scoped actors for humans, services, and agents.
4. Start the HTTP server.
5. Point Hermes, Codex, Claude Code, or another MCP client at `POST /mcp`.
6. Let agents create, read, update, comment on, attach external references where scoped, and inspect audit events with every mutation recorded as an event.

The goal is a five-minute path from zero to an MCP-connected, permissioned, auditable issue backend.

## Five-minute agent quickstart

This is the shortest path to a working MCP server an agent harness can call.

```bash
git clone https://github.com/your-org/issue-tracker.git
cd issue-tracker
cargo build --release
export ISSUE_TRACKER_BIN="$PWD/target/release/issue-tracker"

"$ISSUE_TRACKER_BIN" init --name my-workspace --project CORE
"$ISSUE_TRACKER_BIN" actor create \
  --workspace my-workspace \
  --kind agent \
  --handle coding-agent \
  --name "Coding Agent"
"$ISSUE_TRACKER_BIN" --json token create \
  --workspace my-workspace \
  --actor coding-agent \
  --name agent-mcp \
  --scope issue:read \
  --scope issue:create \
  --scope issue:update \
  --scope issue:status \
  --scope issue:comment \
  --scope event:read \
  --scope project:read \
  --scope actor:read \
  > /tmp/issue-tracker-token.json
export ISSUE_TRACKER_MCP_TOKEN="$(python3 -c 'import json; print(json.load(open("/tmp/issue-tracker-token.json"))["token"])')"
```

Start the server in a second terminal:

```bash
cd /path/to/issue-tracker
./target/release/issue-tracker serve --addr 127.0.0.1:8787 --require-token
```

Verify MCP discovery before connecting an agent:

```bash
curl -fsS -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

Expected result: HTTP 200 with a JSON-RPC `result.tools` array containing `actor.me`, `issue.search`, `issue.get`, and write tools allowed by your token scopes.

Then ask your MCP client:

> Use the Issue Tracker tools to identify yourself, search CORE issues, create one test issue, update it, add a comment, then fetch it with `include_events: true` so I can verify the local audit trail.

The canonical audit path is `issue.get({"include_events": true})`; it requires `event:read`. Sprint 002 does not define a separate `issue.events` MCP tool.

Next, connect your agent client:

- Hermes Agent: add an HTTP MCP server in `~/.hermes/config.yaml` with `url: "http://127.0.0.1:8787/mcp"` and an `Authorization: Bearer YOUR_TOKEN` header, then restart Hermes.
- Codex: run `codex mcp add issue-tracker --url http://127.0.0.1:8787/mcp --bearer-token-env-var ISSUE_TRACKER_MCP_TOKEN`.
- Claude Code: configure a Streamable HTTP/HTTP MCP server pointed at `http://127.0.0.1:8787/mcp` and pass `Authorization: Bearer YOUR_TOKEN` on every request.

For the full agent setup, see [Five-minute MCP quickstart for agent clients](docs/guide/agent-mcp-quickstart.md).

## Why agent-native, MCP-native, and local-first

- **Agent-native**: The primary interface is CLI/API/MCP automation, not a human-first web UI. Actors, scopes, and event history are product primitives because agents need safe autonomy.
- **MCP-native**: Agents should not need custom glue code to coordinate work. The server exposes Streamable HTTP MCP at `POST /mcp` so agent harnesses can discover and call issue tools directly.
- **Local-first**: State lives in a portable SQLite database. You can run it beside a repo, copy it, back it up, inspect it, and keep working without a hosted SaaS dependency.
- **Audit-first**: Every mutation is attributed to an actor and appended to an event log. If an agent changed state, the product should be able to tell you who, when, and why.

## Features

- **Single binary**: CLI, HTTP API, and MCP server in one executable.
- **Headless by design**: Optimized for CLI, HTTP, and MCP workflows. No frontend in the v0.1 wedge.
- **Portable SQLite**: Backed by a local `.issue-tracker.sqlite` database.
- **Actor and token model**: Humans, services, and agents mutate through scoped identities.
- **Append-only events**: Issue changes, comments, links, and other mutations are attributable and auditable.
- **OpenAPI + MCP**: HTTP routes are documented through `/openapi.json`; MCP is available at `POST /mcp`.

## Non-goals for v0.1

- Hosted SaaS control plane.
- Web UI or human-heavy project-management surface area.
- Replacing GitHub Issues, Linear, or Jira for broad organization planning.
- Multi-node sync, workflow automation suites, or enterprise reporting.
- Agent memory or free-form knowledge storage. This is a structured issue/task substrate.

## Installation

```bash
git clone https://github.com/your-org/issue-tracker.git
cd issue-tracker
cargo build --release
```

## Quick start

### 1. Initialize

```bash
issue-tracker init --name my-workspace --project CORE
```

### 2. Create an agent token

```bash
issue-tracker actor create --workspace my-workspace --kind agent --handle coding-agent --name "Coding Agent"
issue-tracker --json token create \
  --workspace my-workspace \
  --actor coding-agent \
  --scope issue:read \
  --scope issue:create \
  --scope issue:update
```

### 3. Run server

```bash
issue-tracker serve --addr 127.0.0.1:8787 --require-token
```

The same server exposes the HTTP API and Streamable HTTP MCP at `POST /mcp`.

## Guides

- [Five-minute MCP quickstart](docs/guide/agent-mcp-quickstart.md): Connect Hermes, Codex, Claude Code, or another MCP client to the local MCP endpoint.
- [Product positioning](docs/product/positioning.md): First user, wedge, differentiation, principles, and open questions.
- [Release notes](docs/product/release-notes.md): User-visible changes, known gaps, and release readiness notes.
- [CLI Guide](docs/guide/cli.md): Workflow-oriented setup and daily operation guide.
- [CLI Reference](docs/guide/cli-reference.md): Complete command reference with every CLI command, option, and example usage.
- [Codex MCP Guide](docs/guide/codex-mcp.md): Codex-specific setup notes for the same HTTP MCP endpoint.
- [MCP Contract](docs/specs/mcp-contract.md): Endpoint, headers, tool metadata, scope rules, and error shapes.

## API usage

### Provision actor

```bash
issue-tracker actor create --workspace my-workspace --kind service --handle ci-bot --name "CI Bot"
```

### Issue token

```bash
issue-tracker token create --workspace my-workspace --actor ci-bot --scope issue:create --scope issue:read
```

### Create issue

```bash
curl -X POST http://127.0.0.1:8787/api/v1/workspaces/my-workspace/issues \
  -H "Authorization: Bearer $ISSUE_TRACKER_API_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"title": "Test Issue", "body": "Description"}'
```

### MCP tools list

```bash
curl -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

## Product stance

Issue Tracker wins only if it is the easiest safe issue substrate for autonomous local agents. When a feature makes the five-minute agent workflow slower, weakens scoped authorization, or hides the event trail, it is probably outside the wedge.

## License

[MIT](LICENSE)
