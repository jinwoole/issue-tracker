# Five-minute MCP quickstart for agent clients

This guide takes you from a clean checkout to a local Issue Tracker MCP server that an agent can call with a scoped token.

Issue Tracker is **a local-first, issue-based control plane for coding agents**. The MVP workflow is Agent Alignment Review: an agent performs issue-scoped work, submits evidence, and a separate human/reviewer decides what is approved.

Use it when you want Hermes, Codex, Claude Code, or another Streamable HTTP MCP client to create, update, comment on, and audit local issues through `POST /mcp`.

## What you will have

After the steps below, you will have:

- one local Issue Tracker binary,
- one `.issue-tracker/` state directory with a SQLite database,
- one agent actor named `coding-agent`,
- one bearer token scoped to normal issue work and Agent Alignment Review,
- one HTTP server exposing REST and MCP at `http://127.0.0.1:8787/mcp`,
- one verified MCP `tools/list` response.

## 1. Build the binary

```bash
git clone https://github.com/jinwoole/issue-tracker.git
cd issue-tracker
cargo build --release
export ISSUE_TRACKER_BIN="$PWD/target/release/issue-tracker"
```

Verify the binary starts:

```bash
"$ISSUE_TRACKER_BIN" --help
```

## 2. Initialize local state

```bash
"$ISSUE_TRACKER_BIN" init --name my-workspace --project CORE
```

This creates `.issue-tracker/` in the current directory. The SQLite database stays local to the repo unless you pass `--state-dir`.

## 3. Create an agent actor and token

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
  --scope alignment:read \
  --scope alignment:write \
  > /tmp/issue-tracker-token.json

export ISSUE_TRACKER_MCP_TOKEN="$(python3 -c 'import json; print(json.load(open("/tmp/issue-tracker-token.json"))["token"])')"
```

The raw token is shown only once. Keep it in an environment variable or a local agent config file. Do not commit it.

For read-only discovery, issue a smaller token:

```bash
"$ISSUE_TRACKER_BIN" --json token create \
  --workspace my-workspace \
  --actor coding-agent \
  --name agent-mcp-readonly \
  --scope issue:read \
  --scope event:read \
  --scope project:read \
  --scope alignment:read
```

A read-only token should list read tools such as `issue.get` and `alignment.get`, but hide write tools such as `issue.create` or `alignment.submit`.

## 4. Start the server

Run this in a second terminal and keep it open:

```bash
cd /path/to/issue-tracker
./target/release/issue-tracker serve --addr 127.0.0.1:8787 --require-token
```

The same server exposes:

- REST API: `http://127.0.0.1:8787/api/v1/...`
- MCP endpoint: `http://127.0.0.1:8787/mcp`

Use a loopback address (`127.0.0.1` or `localhost`) for MCP clients. Browser-like clients that send `Origin` are accepted only from local origins.

## 5. Verify MCP before configuring an agent

Run this from the terminal where `ISSUE_TRACKER_MCP_TOKEN` is set:

```bash
curl -fsS -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer ${ISSUE_TRACKER_MCP_TOKEN}" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

Expected result: HTTP 200 with a JSON-RPC `result.tools` array. You should see `actor.me`, `issue.search`, `issue.get`, `alignment.get`, and the write tools allowed by your token scopes, such as `issue.create`, `alignment.submit`, and `alignment.decide`.

If this curl fails, fix the server, token, or headers before debugging the MCP client.

After connecting a client, use a first prompt like:

> Use Issue Tracker MCP to identify yourself, search CORE issues, create a test issue, update its body, add a short comment, submit an Agent Alignment Review with evidence and notes, ask for an independent reviewer decision, change its status to done, then fetch it with `include_events: true` so I can verify the audit trail.

The canonical local audit path is `issue.get({"include_events": true})`; it requires `event:read`. Agent Alignment Review uses `alignment.get`, `alignment.submit`, and `alignment.decide`; the submitter cannot decide their own review.

HTTP clients use the same token scopes:

```bash
curl -fsS -X PUT http://127.0.0.1:8787/api/v1/workspaces/my-workspace/issues/CORE-1/alignment \
  -H "Authorization: Bearer ${ISSUE_TRACKER_MCP_TOKEN}" \
  -H "Content-Type: application/json" \
  -d '{"summary":"Agent completed scoped change","evidence":{"tests":["cargo test"]},"notes":{"review":"needs human approval"}}'

curl -fsS -X POST http://127.0.0.1:8787/api/v1/workspaces/my-workspace/issues/CORE-1/alignment/decision \
  -H "Authorization: Bearer ${ISSUE_TRACKER_MCP_TOKEN}" \
  -H "Content-Type: application/json" \
  -d '{"decision":"approved","rationale":"Evidence matches requested scope"}'
```

CLI users can run the same review locally:

```bash
"$ISSUE_TRACKER_BIN" alignment submit CORE-1 --workspace my-workspace \
  --summary "Agent completed scoped change" \
  --evidence '{"tests":["cargo test"]}' \
  --notes '{"review":"needs human approval"}'

"$ISSUE_TRACKER_BIN" alignment decide CORE-1 --workspace my-workspace \
  --decision approved \
  --rationale "Evidence matches requested scope"
```

## 6. Connect Hermes Agent

Add an HTTP MCP server to your local Hermes config, then restart Hermes so tool discovery reruns:

```yaml
mcp_servers:
  issue_tracker:
    url: "http://127.0.0.1:8787/mcp"
    headers:
      Authorization: "Bearer ${ISSUE_TRACKER_MCP_TOKEN}"
```

Expected Hermes tool names use the MCP server prefix and normalized tool name, for example:

- `mcp_issue_tracker_actor_me`
- `mcp_issue_tracker_issue_search`
- `mcp_issue_tracker_issue_create`

Ask Hermes to list issue-tracker MCP tools or create a test issue. If write tools do not appear, confirm the token includes the matching scopes.

## 7. Connect Codex

Export the token in the shell that launches Codex:

```bash
export ISSUE_TRACKER_MCP_TOKEN='<token returned by token create>'
```

Register the HTTP MCP server:

```bash
codex mcp add issue-tracker \
  --url http://127.0.0.1:8787/mcp \
  --bearer-token-env-var ISSUE_TRACKER_MCP_TOKEN
```

Verify:

```bash
codex mcp list
codex mcp get issue-tracker
```

Do not configure Issue Tracker as a stdio MCP server. Issue Tracker already exposes a Streamable HTTP MCP endpoint.

## 8. Connect Claude Code or another HTTP MCP client

Claude Code versions differ in exact HTTP MCP config syntax. The Issue Tracker contract is stable:

```text
Transport: Streamable HTTP / HTTP
URL: http://127.0.0.1:8787/mcp
Header: Authorization: Bearer ${ISSUE_TRACKER_MCP_TOKEN}
```

If your client supports project MCP JSON, use a local, uncommitted config equivalent to:

```json
{
  "mcpServers": {
    "issue-tracker": {
      "type": "http",
      "url": "http://127.0.0.1:8787/mcp",
      "headers": {
        "Authorization": "Bearer ${ISSUE_TRACKER_MCP_TOKEN}"
      }
    }
  }
}
```

Then inspect connected MCP servers in that client. If the CLI expects a different HTTP transport flag, map the same URL and authorization header into that version's syntax.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| `Connection refused` | Server is not running or the port differs. | Start `issue-tracker serve --addr 127.0.0.1:8787 --require-token`. |
| `406 Not Acceptable` | Curl or the client omitted the MCP `Accept` header. | Send `Accept: application/json, text/event-stream`. |
| JSON-RPC `data.code = unauthorized` | Token is missing, invalid, expired, or revoked. | Reissue the token and update the client config. |
| JSON-RPC `data.code = forbidden` | Token lacks the required scope or actor is disabled. | Add the needed scope or use a different actor token. |
| Write tools are missing from `tools/list` | Scope-aware discovery hid tools the token cannot call. | Issue a token with `issue:create`, `issue:update`, `issue:status`, `issue:comment`, or `alignment:write`. |
| Tools work in curl but not in a desktop app | Desktop app did not inherit your shell environment. | Put the token in the app's MCP config or OS launch environment, then restart the app. |

## Related docs

- [Codex MCP Guide](codex-mcp.md): Codex-focused setup with desktop environment notes.
- [MCP Contract](../specs/mcp-contract.md): endpoint, headers, scopes, tool metadata, and error shapes.
- [CLI Guide](cli.md): common local workspace and token workflows.
