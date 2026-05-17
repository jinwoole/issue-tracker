# Connect Issue Tracker MCP to Codex

This guide shows how to connect the local Issue Tracker Streamable HTTP MCP endpoint to Codex.

Issue Tracker exposes MCP over HTTP, not as a `stdio` child process. Register it with Codex by using a URL-based MCP server configuration. The same MCP contract also works for Hermes and Claude Code when those clients are configured for Streamable HTTP with an `Authorization: Bearer YOUR_TOKEN` header.

Contract reference: [MCP Contract](../specs/mcp-contract.md). For a client-agnostic setup that covers Hermes, Codex, and Claude Code, see [Five-minute MCP quickstart for agent clients](agent-mcp-quickstart.md).

## Prerequisites

- The Issue Tracker repository is checked out locally.
- The Issue Tracker binary is built, or you can run it with `cargo run`.
- Codex CLI and the Codex desktop app run under the same user account if you want desktop access.

## 1. Build Issue Tracker

```bash
cd /path/to/issue-tracker
cargo build --release
export ISSUE_TRACKER_BIN="$PWD/target/release/issue-tracker"
```

Use `./target/release/issue-tracker` in the examples below. If you installed the binary on your `PATH`, you can use `issue-tracker` instead.

## 2. Initialize a Workspace

If the repository does not already contain a `.issue-tracker` state directory, initialize one first.

```bash
"$ISSUE_TRACKER_BIN" init --name my-workspace --project CORE
```

Skip this step if the workspace has already been initialized.

## 3. Create an Actor for Codex

Create an agent actor that will own the MCP token.

```bash
"$ISSUE_TRACKER_BIN" actor create \
  --workspace my-workspace \
  --kind agent \
  --handle codex \
  --name "Codex"
```

Skip this step if a suitable actor already exists.

## 4. Issue an MCP Token

Codex needs an Issue Tracker token with the scopes required by the tools you want it to use. This token identifies the actor and authorizes tool calls.

```bash
"$ISSUE_TRACKER_BIN" --json token create \
  --workspace my-workspace \
  --actor codex \
  --name codex-mcp \
  --scope issue:read \
  --scope issue:create \
  --scope issue:update \
  --scope issue:status \
  --scope issue:comment \
  --scope external:write \
  --scope event:read \
  --scope project:read \
  --scope config:read \
  --scope actor:read \
  > /tmp/issue-tracker-codex-token.json

export ISSUE_TRACKER_MCP_TOKEN="$(python3 -c 'import json; print(json.load(open("/tmp/issue-tracker-codex-token.json"))["token"])')"
```

The raw token is displayed only once. Keep it in an environment variable, a local secret manager, or a local MCP config file. Do not commit it.

For a read-only connection, issue a smaller token:

```bash
"$ISSUE_TRACKER_BIN" --json token create \
  --workspace my-workspace \
  --actor codex \
  --name codex-mcp-readonly \
  --scope issue:read \
  --scope event:read \
  --scope project:read
```

A read-only token should list `actor.me`, `issue.search`, and `issue.get`, but not write tools such as `issue.create`.

## 5. Run the Server

Run this in a second terminal:

```bash
cd /path/to/issue-tracker
./target/release/issue-tracker serve --addr 127.0.0.1:8787 --require-token
```

The same server exposes both APIs:

- HTTP API: `http://127.0.0.1:8787/api/v1/...`
- MCP endpoint: `http://127.0.0.1:8787/mcp`

Keep this process running while Codex is using Issue Tracker tools.

## 6. Smoke-test MCP with curl

Before debugging Codex, verify the endpoint and token directly:

```bash
curl -fsS -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

Expected result: HTTP 200 with a JSON-RPC `result.tools` array. Every returned tool should include `_meta.requiredScope`.

## 7. Register the MCP Server with Codex

Export the token in the shell that launches Codex:

```bash
export ISSUE_TRACKER_MCP_TOKEN='YOUR_TOKEN'
```

Then register the HTTP MCP server:

```bash
codex mcp add issue-tracker \
  --url http://127.0.0.1:8787/mcp \
  --bearer-token-env-var ISSUE_TRACKER_MCP_TOKEN
```

Confirm that Codex can see the server:

```bash
codex mcp list
codex mcp get issue-tracker
```

Ask Codex to list Issue Tracker tools or create a test issue. If write tools are missing, check token scopes first.

## 8. Pass the Token to the Desktop App

Desktop apps may not inherit environment variables exported in a terminal. On macOS, set a launch environment variable and restart the Codex app:

```bash
launchctl setenv ISSUE_TRACKER_MCP_TOKEN 'YOUR_TOKEN'
```

Fully quit and reopen Codex after setting the variable.

## Connection Summary

```text
Name: issue-tracker
Transport: Streamable HTTP / HTTP
URL: http://127.0.0.1:8787/mcp
Auth: Authorization: Bearer YOUR_TOKEN
Codex token source: ISSUE_TRACKER_MCP_TOKEN
```

## Troubleshooting

If tools do not appear, first check that the Issue Tracker server is running and that the token is available in the process environment.

```bash
curl -fsS -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

To check the MCP initialization handshake directly, include client information:

```bash
curl -fsS -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{
    "jsonrpc": "2.0",
    "id": 1,
    "method": "initialize",
    "params": {
      "protocolVersion": "2025-11-25",
      "capabilities": {},
      "clientInfo": {"name": "curl", "version": "0"}
    }
  }'
```

Expected result: HTTP 200 with JSON-RPC `result.serverInfo.name` set to `issue-tracker` and `result.capabilities.tools` present. If this fails, fix initialization before debugging tool calls; clients usually discover tools only after `initialize` succeeds.

Common errors:

- `403 Forbidden`: Streamable HTTP transport rejected the `Origin` or `Host`. Use a loopback URL such as `http://127.0.0.1:8787/mcp`.
- `406 Not Acceptable`: Add `Accept: application/json, text/event-stream`.
- JSON-RPC `data.code` is `unauthorized`: the token is invalid, expired, revoked, or missing from the environment.
- JSON-RPC `data.code` is `forbidden`: the token is missing a required scope, the actor is disabled, or a read-only token attempted a write tool.
- `issue.create` does not appear in `tools/list`: the token does not have `issue:create` for any allowed project. This is expected for read-only tokens.
- `Connection refused`: the Issue Tracker server is not running, or the port is different.

## Compatibility Notes

- Codex: use `codex mcp add ... --url ... --bearer-token-env-var ...`. Do not configure Issue Tracker as a stdio MCP server.
- Hermes: configure an HTTP MCP server with `url: "http://127.0.0.1:8787/mcp"` and an `Authorization: Bearer YOUR_TOKEN` header in local Hermes config, then restart Hermes so MCP discovery reruns.
- Claude Code: configure a Streamable HTTP/HTTP MCP server pointed at `/mcp` and pass the same authorization header. Exact config syntax depends on Claude Code version; the transport, URL, and header are the contract.

## Maintainer release check

Before publishing a release that changes MCP behavior, maintainers should run `scripts/release-check.sh`. The release check verifies the same smoke path this guide asks users to debug manually: HTTP auth, MCP `initialize`, MCP `tools/list`, read-only tool filtering, forbidden write calls, unauthorized MCP failure, and mutation event attribution.
