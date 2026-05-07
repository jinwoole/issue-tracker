# Connect Issue Tracker MCP to Codex

This guide shows how to connect the local Issue Tracker Streamable HTTP MCP endpoint to Codex.

Issue Tracker exposes MCP over HTTP, not as a `stdio` child process. Register it with Codex by using a URL-based MCP server configuration.

## Prerequisites

- The Issue Tracker repository is checked out locally.
- The Issue Tracker binary is built, or you can run it with `cargo run`.
- Codex CLI and the Codex desktop app run under the same user account.

## 1. Build Issue Tracker

```bash
cd /path/to/issue-tracker
cargo build --release
```

Use `./target/release/issue-tracker` in the examples below. If you installed the binary on your `PATH`, you can use `issue-tracker` instead.

## 2. Initialize a Workspace

If the repository does not already contain a `.issue-tracker` state directory, initialize one first.

```bash
./target/release/issue-tracker init --name my-workspace --project CORE
```

Skip this step if the workspace has already been initialized.

## 3. Run the Server

```bash
./target/release/issue-tracker serve --addr 127.0.0.1:8787
```

The same server exposes both APIs:

- HTTP API: `http://127.0.0.1:8787/api/v1/...`
- MCP endpoint: `http://127.0.0.1:8787/mcp`

Keep this process running while Codex is using Issue Tracker tools.

## 4. Create an Actor for Codex

Create a service actor that will own the MCP token.

```bash
./target/release/issue-tracker actor create \
  --workspace my-workspace \
  --kind service \
  --handle codex \
  --name "Codex"
```

Skip this step if a suitable actor already exists.

## 5. Issue an MCP Token

Codex needs an Issue Tracker token with the scopes required by the tools you want it to use. This token is an application token used by Issue Tracker to identify the actor and authorize tool calls.

```bash
./target/release/issue-tracker --json token create \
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
  --scope actor:read
```

Store the `token` value from the JSON output. The raw token is displayed only once.

For a read-only connection, issue a smaller token:

```bash
./target/release/issue-tracker --json token create \
  --workspace my-workspace \
  --actor codex \
  --name codex-mcp-readonly \
  --scope issue:read \
  --scope event:read \
  --scope project:read
```

## 6. Register the MCP Server with Codex

Export the token in your shell:

```bash
export ISSUE_TRACKER_MCP_TOKEN='<issued-token>'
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

## 7. Pass the Token to the Desktop App

Desktop apps may not inherit environment variables exported in a terminal. On macOS, set a launch environment variable and restart the Codex app:

```bash
launchctl setenv ISSUE_TRACKER_MCP_TOKEN '<issued-token>'
```

Fully quit and reopen Codex after setting the variable.

## Connection Summary

```text
Name: issue-tracker
URL: http://127.0.0.1:8787/mcp
Auth: Bearer token from ISSUE_TRACKER_MCP_TOKEN
```

## Troubleshooting

If tools do not appear, first check that the Issue Tracker server is running and that the token is available in the process environment.

```bash
curl -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

To check the MCP initialization handshake directly, include client information:

```bash
curl -X POST http://127.0.0.1:8787/mcp \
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

Common errors:

- `403 Forbidden`: Streamable HTTP transport rejected the `Origin` or `Host`.
- `406 Not Acceptable`: Add `Accept: application/json, text/event-stream`.
- JSON-RPC `data.code` is `unauthorized`: the token is invalid, expired, revoked, or missing from the environment.
- JSON-RPC `data.code` is `forbidden`: the token is missing a required scope, or the actor is disabled.
- `Connection refused`: the Issue Tracker server is not running, or the port is different.
