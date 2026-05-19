# MCP Contract

Issue Tracker exposes MCP over Streamable HTTP at `POST /mcp` on the same server as the HTTP API. MCP is an interface over the same local SQLite-backed domain model as CLI and HTTP. It is not a privileged bypass.

## Endpoint

```text
POST http://127.0.0.1:<port>/mcp
```

Required headers:

```text
Authorization: Bearer YOUR_TOKEN
Accept: application/json, text/event-stream
Content-Type: application/json
```

Notes:

- `Authorization` uses the same Issue Tracker bearer token created by `issue-tracker token create`.
- `Accept` must include both `application/json` and `text/event-stream`; many MCP clients send this by default, but curl smoke tests must include it explicitly.
- Browser-like clients that send `Origin` are accepted only from local origins: `http://localhost`, `http://127.0.0.1`, and `http://[::1]`.
- The server runs Streamable HTTP in stateless JSON-response mode. Clients should treat every request as self-contained and should not depend on server-side MCP session state.

## Server capabilities

The server advertises:

- `tools`
- `resources`
- `prompts`

Implementation identity:

```json
{"name":"issue-tracker","version":"<crate version>"}
```

The `initialize` result includes the implementation identity, advertised capabilities, protocol version selected by RMCP, and instructions for issue-tracker tools.

## Authentication and scopes

MCP calls use the same bearer token model as the HTTP API. The server obtains the HTTP request context from RMCP extensions and calls the shared auth path before serving MCP methods.

Auth rules:

- `initialize` requires a valid bearer token. This intentionally catches bad client configuration before tool discovery.
- `tools/list`, `resources/list`, `resources/templates/list`, `prompts/list`, and `prompts/get` require a valid bearer token.
- `tools/list` is scope-aware. It always returns `actor.me` for an authenticated token, then returns only tools that the token can call somewhere in the current workspace/project allowlist.
- `tools/call` enforces the required scope again. Hidden tools are not security; authorization remains fail-closed at call time.
- Write tools use the same mutation functions as HTTP/CLI, so actor attribution and event logging remain identical across interfaces.

Tool metadata:

- Every tool includes `_meta.requiredScope`.
- `actor.me` uses `_meta.requiredScope = "authenticated"`.
- Read tools set annotations `readOnlyHint = true`, `destructiveHint = false`, `openWorldHint = false`.
- Write tools set `readOnlyHint = false`, `destructiveHint = true`, `openWorldHint = false`.

## Required smoke calls

### initialize

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "initialize",
  "params": {
    "protocolVersion": "2025-11-25",
    "capabilities": {},
    "clientInfo": {"name": "smoke", "version": "0"}
  }
}
```

Expected response shape:

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "result": {
    "serverInfo": {"name": "issue-tracker", "version": "..."},
    "capabilities": {
      "tools": {},
      "resources": {},
      "prompts": {}
    }
  }
}
```

The exact `protocolVersion` in the response is controlled by RMCP negotiation. Smoke tests should assert the server identity and capabilities instead of pinning only the protocol string.

### tools/list

```json
{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}
```

Expected response shape for a full issue-maintainer token:

```json
{
  "jsonrpc": "2.0",
  "id": 2,
  "result": {
    "tools": [
      {"name": "actor.me", "_meta": {"requiredScope": "authenticated"}},
      {"name": "issue.search", "_meta": {"requiredScope": "issue:read"}},
      {"name": "issue.get", "_meta": {"requiredScope": "issue:read"}},
      {"name": "issue.create", "_meta": {"requiredScope": "issue:create"}},
      {"name": "issue.update", "_meta": {"requiredScope": "issue:update"}},
      {"name": "issue.change_status", "_meta": {"requiredScope": "issue:status"}},
      {"name": "issue.comment", "_meta": {"requiredScope": "issue:comment"}},
      {"name": "issue.set_external", "_meta": {"requiredScope": "external:write"}},
      {"name": "alignment.get", "_meta": {"requiredScope": "alignment:read"}},
      {"name": "alignment.submit", "_meta": {"requiredScope": "alignment:write"}},
      {"name": "alignment.decide", "_meta": {"requiredScope": "alignment:write"}}
    ]
  }
}
```

A read-only token with only `issue:read` should still see `actor.me`, `issue.search`, and `issue.get`, but must not see or successfully call write tools such as `issue.create`. A token with `alignment:read` can discover/call `alignment.get`; `alignment.submit` and `alignment.decide` require `alignment:write`.

### Agent Alignment Review tools

Agent Alignment Review is exposed over MCP as issue-attached review state. These tools use the same implementation as HTTP/CLI mutations and the same event-log semantics:

- `alignment.get` requires `alignment:read` and returns the current review state for an issue.
- `alignment.submit` requires `alignment:write` and submits or replaces the current review summary/evidence/notes.
- `alignment.decide` requires `alignment:write` and records an independent reviewer decision.

Decision policy: the current public contract is an **independent reviewer decision**. The implementation enforces that the actor deciding a review is not the actor that submitted the review; it does not require the deciding actor to have `ActorKind::Human`. Use a separate reviewer actor/token for real approval loops.

Example `alignment.get` call:

```json
{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"alignment.get","arguments":{"key":"CORE-1"}}}
```

Example `alignment.submit` call:

```json
{
  "jsonrpc": "2.0",
  "id": 11,
  "method": "tools/call",
  "params": {
    "name": "alignment.submit",
    "arguments": {
      "key": "CORE-1",
      "summary": "Agent completed the scoped change",
      "evidence": {"tests": ["cargo test"], "diff": "git diff"},
      "notes": {"policy": "independent reviewer required"}
    }
  }
}
```

Example `alignment.decide` call:

```json
{
  "jsonrpc": "2.0",
  "id": 12,
  "method": "tools/call",
  "params": {
    "name": "alignment.decide",
    "arguments": {
      "key": "CORE-1",
      "decision": "approved",
      "rationale": "Evidence matches the requested scope"
    }
  }
}
```

## Canonical issue-agent loop

Sprint 002's canonical MCP issue workflow is:

```text
actor.me
  -> issue.search
  -> issue.get
  -> issue.create
  -> issue.update or issue.change_status
  -> issue.comment
  -> alignment.submit({"key":"CORE-1", ...}) with evidence and notes
  -> alignment.decide({"key":"CORE-1", ...}) from an independent reviewer actor/token
  -> issue.set_external where applicable
  -> issue.get({"key":"CORE-1","include_events":true}) for audit inspection
```

Audit inspection is intentionally part of `issue.get`, not a separate tool:

- `issue.get` requires `issue:read` for normal issue details.
- `issue.get` with `include_events: true` additionally requires `event:read`; without that scope the call fails with a JSON-RPC `forbidden` error naming `event:read`.
- The response includes `events.items` with the same append-only event views as the HTTP event listing path, filtered by project allowlist.
- Sprint 002 does **not** define or advertise an `issue.events` MCP tool.

The secondary MCP resource path for audit inspection is `resources/read` on `issue-tracker://issue/{key}/events`. It also requires `issue:read` plus `event:read` and uses the same project allowlist checks. Clients should prefer `issue.get(include_events=true)` when they are already reading the issue and use the resource path when operating through MCP resource reads.

## Error shapes

MCP errors are JSON-RPC errors. Clients should key on `error.data.code` first, then `error.code`/`error.message` for display.

| Case | JSON-RPC code | message | data.code | Extra data |
| --- | --- | --- | --- | --- |
| Missing/invalid token | `-32600` | `unauthorized` | `unauthorized` | none |
| Missing scope | `-32603` | `forbidden` | `forbidden` | `required` |
| Inactive actor | `-32603` | `forbidden` | `forbidden` | `required`, `reason`, `actor` |
| Missing resource/entity | `-32002` | `not found` | `not_found` | `entity`, `key` when known |
| Validation/schema error | `-32602` | `invalid request` | `validation` | `field`/`message` when known |
| Unknown JSON-RPC method | `-32601` | transport-specific method message | transport-specific | none |
| Unknown tool name | `-32601` | `not found` | `not_found` | none |

Example forbidden tool call:

```json
{
  "jsonrpc": "2.0",
  "id": 4,
  "error": {
    "code": -32603,
    "message": "forbidden",
    "data": {"code": "forbidden", "required": "issue:create"}
  }
}
```

## Client compatibility notes

### Codex

Codex should register this as a URL-based MCP server, not as a stdio child process. Use an environment variable for the bearer token and configure the server URL as `http://127.0.0.1:<port>/mcp`. See `docs/guide/codex-mcp.md` for the full setup.

### Hermes Agent

Hermes supports HTTP MCP servers in `~/.hermes/config.yaml`:

```yaml
mcp_servers:
  issue_tracker:
    url: "http://127.0.0.1:8787/mcp"
    headers:
      Authorization: "Bearer YOUR_TOKEN"
```

Keep the raw token out of committed files. Put it only in the user's local Hermes config or inject the header through the process manager that starts Hermes. Restart Hermes after changing MCP server config because MCP discovery runs at startup.

### Claude Code

Claude Code MCP configuration varies by version, but the important contract is transport and headers: configure a Streamable HTTP/HTTP MCP server pointed at `http://127.0.0.1:<port>/mcp`, and pass `Authorization: Bearer YOUR_TOKEN` on every request. Do not configure Issue Tracker as a stdio server unless a separate stdio adapter is introduced.

## Release checks

`scripts/release-check.sh` is the deterministic smoke gate for this contract. It must verify:

- `initialize` succeeds with a real token and returns `serverInfo.name = "issue-tracker"` plus `tools` capability.
- `tools/list` succeeds with a full token and includes `actor.me` plus scoped issue tools with `_meta.requiredScope`.
- `tools/list` includes `alignment.get` with `alignment:read` and `alignment.submit`/`alignment.decide` with `alignment:write` when the token has those scopes.
- A read-only token does not list write tools and receives a JSON-RPC `forbidden` error if it calls a write tool directly.
- Missing MCP auth returns JSON-RPC `data.code = "unauthorized"`.
- A representative mutation writes an event attributed to the token actor.

## Product invariant

Every MCP write tool must enforce the same scope and event logging semantics as the corresponding HTTP/CLI mutation. MCP should be easy to connect from Hermes, Codex, Claude Code, and other agents, but compatibility must not weaken authorization.
