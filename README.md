# Issue Tracker

[![Status](https://img.shields.io/badge/status-pre--v0.1-orange)](#)
[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

**Issue Tracker runs a local issue backend that AI agents can safely use through CLI, HTTP, and MCP.**

Use it when you want coding agents, CI bots, or local automation to create and update issues without giving them broad SaaS credentials. State stays in SQLite, each actor gets scoped tokens, and every mutation is recorded in an append-only event log.

[📖 한국어](docs/ko/README.md) · [Five-minute MCP quickstart](docs/guide/agent-mcp-quickstart.md)

## What you get

- **One local binary** for CLI, REST API, and Streamable HTTP MCP.
- **Portable SQLite state** in a local `.issue-tracker/` directory.
- **Actor-scoped tokens** for humans, services, and agents.
- **MCP tools** for `actor.me`, issue search/get/create/update/status/comment, and external references when scoped.
- **Auditable changes** through `issue.get({"include_events": true})` when the token has `event:read`.

## Quick start: run a local MCP issue server

This path builds from source, starts a local server, verifies MCP discovery, and gives an agent token enough scope to perform the standard audited issue workflow. For detailed client-specific setup, use the [Five-minute MCP quickstart](docs/guide/agent-mcp-quickstart.md) as the canonical guide.

### 1. Build

```bash
git clone https://github.com/jinwoole/issue-tracker.git
cd issue-tracker
cargo build --release
export ISSUE_TRACKER_BIN="$PWD/target/release/issue-tracker"
```

### 2. Initialize local state

```bash
"$ISSUE_TRACKER_BIN" init --name my-workspace --project CORE
```

This creates `.issue-tracker/` in the current directory.

### 3. Create an agent actor and token

```bash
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

The raw token is shown only once. Keep it in an environment variable or local MCP config. Do not commit it.

### 4. Start the server

Run this in a second terminal:

```bash
cd /path/to/issue-tracker
./target/release/issue-tracker serve --addr 127.0.0.1:8787 --require-token
```

The same process serves:

- REST API: `http://127.0.0.1:8787/api/v1/...`
- MCP endpoint: `http://127.0.0.1:8787/mcp`

### 5. Verify MCP discovery

Run this from the terminal where `ISSUE_TRACKER_MCP_TOKEN` is set:

```bash
curl -fsS -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

Expected result: HTTP 200 with a JSON-RPC `result.tools` array containing `actor.me`, `issue.search`, `issue.get`, and the write tools allowed by your token scopes.

### 6. Ask an MCP client to prove the loop

After connecting Hermes, Codex, Claude Code, or another Streamable HTTP MCP client, try:

> Use Issue Tracker MCP to identify yourself, search CORE issues, create one test issue, update it, add a comment, change its status to done, then fetch it with `include_events: true` so I can verify the audit trail.

There is no separate `issue.events` MCP tool. Use `issue.get({"include_events": true})` to inspect issue events.

## Connect an agent client

- **Hermes Agent:** add an HTTP MCP server in `~/.hermes/config.yaml` with `url: "http://127.0.0.1:8787/mcp"` and an `Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN` header, then restart Hermes.
- **Codex:** run `codex mcp add issue-tracker --url http://127.0.0.1:8787/mcp --bearer-token-env-var ISSUE_TRACKER_MCP_TOKEN`.
- **Claude Code or another MCP client:** configure Streamable HTTP/HTTP transport to `http://127.0.0.1:8787/mcp` and send an `Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN` header on each request.

For the full setup, see [Five-minute MCP quickstart for agent clients](docs/guide/agent-mcp-quickstart.md).

## Core concepts

- **Workspace:** a local issue database namespace, backed by SQLite.
- **Project:** a project key such as `CORE` used in issue keys and filtering.
- **Actor:** a human, service, or agent identity that owns mutations.
- **Token scope:** the permission set that controls both tool discovery and tool calls.
- **Event log:** append-only history for issue changes, comments, links, and status updates.

## Current limitations

Issue Tracker is intentionally local and headless today. It does not yet provide a hosted control plane, web UI, multi-node sync, package-manager install path, or broad Jira/Linear replacement workflow.

## Guides

- [Five-minute MCP quickstart](docs/guide/agent-mcp-quickstart.md): connect Hermes, Codex, Claude Code, or another MCP client to the local MCP endpoint.
- [CLI Guide](docs/guide/cli.md): common local workspace and token workflows.
- [CLI Reference](docs/guide/cli-reference.md): every CLI command, option, and example.
- [Codex MCP Guide](docs/guide/codex-mcp.md): Codex-specific setup notes.
- [MCP Contract](docs/specs/mcp-contract.md): endpoint, headers, scopes, tool metadata, and error shapes.
- [Product positioning](docs/product/positioning.md): deeper product thesis, differentiation, and non-goals.
- [Release notes](docs/product/release-notes.md): user-visible changes and known gaps.

## API example

Create an issue over HTTP:

```bash
curl -fsS -X POST http://127.0.0.1:8787/api/v1/workspaces/my-workspace/issues \
  -H "Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"title": "Test issue", "body": "Created through the local HTTP API"}'
```

## License

[MIT](LICENSE)
