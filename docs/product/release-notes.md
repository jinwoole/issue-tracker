# Release Notes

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

- Hermes Agent should use an HTTP MCP server entry in `~/.hermes/config.yaml` with `url: "http://127.0.0.1:8787/mcp"` and an `Authorization: Bearer YOUR_TOKEN` header.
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
