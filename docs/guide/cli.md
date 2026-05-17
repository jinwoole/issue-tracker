# Issue Tracker CLI Guide

This guide walks through common `issue-tracker` CLI workflows. For every command, option, and argument, see the [CLI Reference](cli-reference.md).

## Install or Build

```bash
git clone https://github.com/jinwoole/issue-tracker.git
cd issue-tracker
cargo build --release
```

Use the release binary directly:

```bash
./target/release/issue-tracker --help
```

If the binary is installed on your `PATH`, use `issue-tracker` in place of `./target/release/issue-tracker`.

## Initialize a Workspace

Create the local state directory, default config, SQLite database, first workspace, and first project:

```bash
issue-tracker init --name personal --project CORE
```

This creates `.issue-tracker/` in the current directory. Most commands discover this directory automatically when run from the repository or a child directory.

Use `--state-dir` when you want the state somewhere else:

```bash
issue-tracker --state-dir /srv/issues init --name engineering --project APP
```

## Inspect the Workspace

```bash
issue-tracker workspace list
issue-tracker workspace show personal
issue-tracker health
issue-tracker db status
```

Add `--json` when another program will consume the output:

```bash
issue-tracker --json workspace list
```

## Configure Catalog Data

The workspace config lives at `.issue-tracker/config.toml`. It defines projects, statuses, priorities, labels, and defaults.

Validate it before applying changes:

```bash
issue-tracker config validate
issue-tracker config apply --workspace personal --dry-run
issue-tracker config apply --workspace personal
```

Export the current config:

```bash
issue-tracker config export
issue-tracker --json config export
```

## Create People and Actors

Users represent human people. Actors represent the identities that perform mutations.

```bash
issue-tracker user create \
  --workspace personal \
  --handle alice \
  --name "Alice Kim"

issue-tracker actor create \
  --workspace personal \
  --kind human \
  --handle alice \
  --name "Alice Kim" \
  --user alice
```

Create a service actor for automation:

```bash
issue-tracker actor create \
  --workspace personal \
  --kind service \
  --handle ci-bot \
  --name "CI Bot"
```

Grant roles at the workspace or project level:

```bash
issue-tracker actor set-role \
  --workspace personal \
  --handle ci-bot \
  --role member

issue-tracker actor set-role \
  --workspace personal \
  --handle alice \
  --role maintainer \
  --project CORE
```

## Issue Tokens

Create scoped bearer tokens for HTTP API and MCP clients. The raw token is shown only once, at creation time.

```bash
issue-tracker --json token create \
  --workspace personal \
  --actor ci-bot \
  --name ci \
  --scope issue:read \
  --scope issue:create \
  --scope issue:update \
  --expires-in 30d
```

Limit a token to one or more projects:

```bash
issue-tracker --json token create \
  --workspace personal \
  --actor ci-bot \
  --name core-only \
  --scope issue:read \
  --scope issue:create \
  --project CORE
```

List and revoke tokens:

```bash
issue-tracker token list --workspace personal
issue-tracker token revoke --workspace personal <TOKEN_ID>
```

## Run the Server

The same server exposes the REST API and MCP:

```bash
issue-tracker serve --addr 127.0.0.1:8787 --require-token
```

Endpoints:

- REST API: `http://127.0.0.1:8787/api/v1/...`
- MCP: `http://127.0.0.1:8787/mcp`

For agent/MCP workflows, run with `--require-token` so examples match scoped-token usage. Protected API and MCP routes require bearer tokens; health and OpenAPI endpoints remain unauthenticated. When binding outside localhost, the server requires `--require-token`:

```bash
issue-tracker serve --addr 0.0.0.0:8787 --require-token
```

## Import Issues

Preview a JSONL or CSV file first:

```bash
issue-tracker import preview ./issues.jsonl
issue-tracker import preview ./issues.csv
```

Then run the import:

```bash
issue-tracker import run --workspace personal ./issues.jsonl
```

JSONL rows use issue creation fields:

```json
{"project":"CORE","title":"Fix flaky sync","body":"Observed in CI","labels":["bug"],"priority":"p1"}
```

CSV files require a `title` column and may include `project`, `body`, `priority`, `labels`, `assignee`, `external.run_id`, `external.trace_id`, `external.pr_number`, and `external.pr_url`.

## Export Data

Export a full issuepack directory:

```bash
issue-tracker export issuepack \
  --workspace personal \
  --output .issue-tracker/exports/personal.issuepack
```

Export compact issue JSONL:

```bash
issue-tracker export jsonl \
  --workspace personal \
  --output .issue-tracker/exports/issues.jsonl
```

## Next Guides

- [Five-minute MCP quickstart](agent-mcp-quickstart.md): Connect Hermes, Codex, Claude Code, or another MCP client.
- [CLI Reference](cli-reference.md): Complete command reference with all options.
- [Codex MCP Guide](codex-mcp.md): Connect Issue Tracker MCP to Codex.
