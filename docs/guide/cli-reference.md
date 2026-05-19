# Issue Tracker CLI Reference

This reference documents every `issue-tracker` CLI command, argument, option, and common usage pattern.

Use the workflow-oriented [CLI Guide](cli.md) for a shorter path through setup and daily operations.

## Command Shape

```bash
issue-tracker [GLOBAL_OPTIONS] <COMMAND> [COMMAND_OPTIONS]
```

Global options:

- `--state-dir <PATH>`: State directory containing `config.toml`, `secret`, imports, exports, and the default SQLite database. Can also be set with `ISSUE_TRACKER_STATE_DIR`.
- `--db <PATH>`: SQLite database path. Defaults to `<state-dir>/issue-tracker.sqlite`. Can also be set with `ISSUE_TRACKER_DATABASE_URL`.
- `--json`: Print machine-readable JSON output.
- `-h, --help`: Print help for the current command.
- `-V, --version`: Print the binary version.

Most commands auto-discover `.issue-tracker` by walking up from the current directory. Pass `--state-dir` when running outside a workspace checkout.

## Workspace Lifecycle

### `init`

Initializes a local state directory, writes the default config, creates the SQLite schema, creates the first workspace and project, and provisions the local system and user actors.

```bash
issue-tracker init [OPTIONS]
```

Options:

- `--name <NAME>`: Initial workspace name. Default: `default-workspace`.
- `--project <PROJECT>`: Initial project key. Default: `CORE`.

Examples:

```bash
issue-tracker init
issue-tracker init --name personal --project CORE
issue-tracker --state-dir /srv/issues init --name engineering --project APP
```

Notes:

- Project keys must be 2 to 16 characters and use only `A-Z`, `0-9`, and `-`.
- `init` creates `.issue-tracker/issue-tracker.sqlite` unless `--db` is provided.

### `serve`

Runs the HTTP API and Streamable HTTP MCP server on one listener.

```bash
issue-tracker serve [OPTIONS]
```

Options:

- `--addr <ADDR>`: Bind address and port. Default: `127.0.0.1:8787`.
- `--require-token`: Required when binding outside loopback. Protected API and MCP routes require bearer tokens; health and OpenAPI endpoints remain unauthenticated.

Examples:

```bash
issue-tracker serve
issue-tracker serve --addr 127.0.0.1:8787
issue-tracker serve --addr 0.0.0.0:8787 --require-token
```

Notes:

- The REST API is served under `/api/v1/...`.
- MCP is served at `POST /mcp`.
- Binding to an external address requires `--require-token`. Use it for local MCP agent workflows too, so examples match scoped-token usage.

### `health`

Checks database connectivity.

```bash
issue-tracker health
issue-tracker --json health
```

## Workspace Commands

### `workspace create`

Creates an additional workspace and its default project.

```bash
issue-tracker workspace create --name <NAME> [OPTIONS]
```

Options:

- `--name <NAME>`: Workspace name.
- `--project <PROJECT>`: Default project key. Default: `CORE`.

Example:

```bash
issue-tracker workspace create --name engineering --project APP
```

### `workspace list`

Lists workspaces.

```bash
issue-tracker workspace list
issue-tracker --json workspace list
```

### `workspace show`

Shows one workspace by name or id.

```bash
issue-tracker workspace show <WORKSPACE>
```

Example:

```bash
issue-tracker workspace show engineering
```

## User Commands

Users represent human people in a workspace. Actors can optionally be associated with users.

### `user create`

Creates a human user.

```bash
issue-tracker user create --workspace <WORKSPACE> --handle <HANDLE> --name <NAME>
```

Options:

- `--workspace <WORKSPACE>`: Workspace name or id.
- `--handle <HANDLE>`: Stable user handle.
- `--name <NAME>`: Human-readable display name.

Example:

```bash
issue-tracker user create --workspace personal --handle alice --name "Alice Kim"
```

### `user list`

Lists users in a workspace.

```bash
issue-tracker user list --workspace <WORKSPACE>
issue-tracker --json user list --workspace personal
```

### `user show`

Shows one user by handle.

```bash
issue-tracker user show --workspace <WORKSPACE> <HANDLE>
```

Example:

```bash
issue-tracker user show --workspace personal alice
```

### `user disable`

Disables one user by handle.

```bash
issue-tracker user disable --workspace <WORKSPACE> <HANDLE>
```

Example:

```bash
issue-tracker user disable --workspace personal alice
```

## Config Commands

Configuration is stored at `<state-dir>/config.toml`. It defines the workspace name, defaults, projects, statuses, priorities, and labels.

### `config validate`

Validates `config.toml`.

```bash
issue-tracker config validate
issue-tracker --json config validate
```

The command exits with a non-zero status if the config is invalid.

### `config apply`

Applies configuration-defined resources to a workspace.

```bash
issue-tracker config apply --workspace <WORKSPACE> [OPTIONS]
```

Options:

- `--workspace <WORKSPACE>`: Workspace name or id.
- `--dry-run`: Print the planned changes without writing them.

Examples:

```bash
issue-tracker config apply --workspace personal --dry-run
issue-tracker config apply --workspace personal
```

### `config export`

Prints the current workspace config.

```bash
issue-tracker config export
issue-tracker --json config export
```

Without `--json`, output is TOML.

## Actor Commands

Actors perform tracked mutations. Actor kinds are `human`, `agent`, `service`, and `system`.

Valid roles are `owner`, `admin`, `member`, `viewer`, `maintainer`, `contributor`, and `commenter`.

### `actor create`

Creates an actor in a workspace.

```bash
issue-tracker actor create \
  --workspace <WORKSPACE> \
  --kind <KIND> \
  --handle <HANDLE> \
  --name <NAME> \
  [--user <USER>]
```

Options:

- `--workspace <WORKSPACE>`: Workspace name or id.
- `--kind <KIND>`: One of `human`, `agent`, `service`, or `system`.
- `--handle <HANDLE>`: Stable actor handle used in tokens and audit events.
- `--name <NAME>`: Human-readable display name.
- `--user <USER>`: Optional user handle to associate with the actor.

Examples:

```bash
issue-tracker actor create --workspace personal --kind service --handle ci-bot --name "CI Bot"
issue-tracker actor create --workspace personal --kind agent --handle codex --name "Codex"
issue-tracker actor create --workspace personal --kind human --handle alice --name "Alice Kim" --user alice
```

### `actor list`

Lists actors in a workspace.

```bash
issue-tracker actor list --workspace <WORKSPACE>
issue-tracker --json actor list --workspace personal
```

### `actor show`

Shows one actor by handle.

```bash
issue-tracker actor show --workspace <WORKSPACE> <HANDLE>
```

Example:

```bash
issue-tracker actor show --workspace personal ci-bot
```

### `actor disable`

Disables one actor by handle.

```bash
issue-tracker actor disable --workspace <WORKSPACE> <HANDLE>
```

Example:

```bash
issue-tracker actor disable --workspace personal ci-bot
```

Disabled actors cannot use existing tokens.

### `actor set-role`

Assigns a workspace-scoped or project-scoped role to an actor.

```bash
issue-tracker actor set-role \
  --workspace <WORKSPACE> \
  --handle <HANDLE> \
  --role <ROLE> \
  [--project <PROJECT>]
```

Options:

- `--workspace <WORKSPACE>`: Workspace name or id.
- `--handle <HANDLE>`: Actor handle.
- `--role <ROLE>`: Role name.
- `--project <PROJECT>`: Optional project key or id. Omit for a workspace-level role.

Examples:

```bash
issue-tracker actor set-role --workspace personal --handle ci-bot --role member
issue-tracker actor set-role --workspace personal --handle codex --role contributor --project CORE
```

## Token Commands

Tokens are bearer credentials owned by actors. The raw token is displayed only when it is created.

Valid scopes:

- `issue:read`, `issue:create`, `issue:update`, `issue:comment`, `issue:status`, `issue:assign`, `issue:link`, `issue:archive`
- `label:read`, `label:manage`
- `project:read`, `project:manage`
- `config:read`, `config:write`
- `actor:read`, `actor:manage`
- `token:manage`
- `import:run`, `export:run`
- `event:read`
- `alignment:read`, `alignment:write`
- `external:write`
- `admin:all`

### `token create`

Creates a scoped token for an actor.

```bash
issue-tracker token create \
  --workspace <WORKSPACE> \
  --actor <ACTOR> \
  --scope <SCOPE> \
  [--name <NAME>] \
  [--scope <SCOPE> ...] \
  [--project <PROJECT> ...] \
  [--expires-in <DURATION>]
```

Options:

- `--workspace <WORKSPACE>`: Workspace name or id.
- `--actor <ACTOR>`: Actor handle that will own the token.
- `--name <NAME>`: Token display name. Default: `default`.
- `--scope <SCOPE>`: Permission scope. Repeat to add multiple scopes. At least one is required.
- `--project <PROJECT>`: Optional project allowlist. Repeat to allow multiple projects.
- `--expires-in <DURATION>`: Expiration duration using `d`, `h`, or `m`, such as `30d`, `12h`, or `45m`.

Examples:

```bash
issue-tracker --json token create \
  --workspace personal \
  --actor ci-bot \
  --name ci \
  --scope issue:read \
  --scope issue:create \
  --expires-in 30d

issue-tracker --json token create \
  --workspace personal \
  --actor codex \
  --name codex-core \
  --scope issue:read \
  --scope issue:update \
  --scope issue:comment \
  --project CORE
```

Use the returned token with HTTP or MCP:

```bash
export ISSUE_TRACKER_MCP_TOKEN='<token returned by token create>'
curl -H "Authorization: Bearer ${ISSUE_TRACKER_MCP_TOKEN}" \
  http://127.0.0.1:8787/api/v1/workspaces/personal/issues
```

### `token list`

Lists token metadata for a workspace. Raw token values are not shown.

```bash
issue-tracker token list --workspace <WORKSPACE>
issue-tracker --json token list --workspace personal
```

### `token revoke`

Revokes a token by id.

```bash
issue-tracker token revoke --workspace <WORKSPACE> <TOKEN_ID>
```

Example:

```bash
issue-tracker token revoke --workspace personal 01HXAMPLE0000000000000000
```

## Agent Alignment Review Commands

Agent Alignment Review attaches a review record to an issue so agents can submit what they changed, with evidence, and a separate reviewer can approve or request changes. It is the MVP control-plane workflow for answering: what work did the agent take, what authority did it use, and what must an independent reviewer approve?

HTTP/MCP tokens need `alignment:read` for read operations and `alignment:write` for submit/decide operations. The CLI runs as the local system actor but exposes the same review shape. The current decision policy is independent-reviewer, not human-only: the submitter cannot decide their own review, but the deciding actor is not required to be `ActorKind::Human`.

### `alignment get`

Gets an issue's Agent Alignment Review.

```bash
issue-tracker alignment get <ISSUE_KEY> --workspace <WORKSPACE>
issue-tracker --json alignment get CORE-1 --workspace personal
```

### `alignment submit`

Submits or replaces the current Agent Alignment Review for an issue.

```bash
issue-tracker alignment submit <ISSUE_KEY> \
  --workspace <WORKSPACE> \
  --summary <SUMMARY> \
  [--evidence <JSON_OBJECT>] \
  [--notes <JSON_OBJECT>]
```

Options:

- `--workspace <WORKSPACE>`: Workspace name or id.
- `--summary <SUMMARY>`: Required concise review summary.
- `--evidence <JSON_OBJECT>`: Evidence JSON object, such as tests, diffs, logs, or links. Default: `{}`.
- `--notes <JSON_OBJECT>`: Notes JSON object for policy, ADR, docs, or code consistency. Default: `{}`.

Example:

```bash
issue-tracker alignment submit CORE-1 --workspace personal \
  --summary "Agent completed the scoped change" \
  --evidence '{"tests":["cargo test"],"diff":"git diff"}' \
  --notes '{"policy":"no self approval"}'
```

### `alignment decide`

Records an independent reviewer decision. Valid decisions are `approved`, `changes_requested`, `rejected`, and `needs_review`.

```bash
issue-tracker alignment decide <ISSUE_KEY> \
  --workspace <WORKSPACE> \
  --decision <DECISION> \
  [--rationale <RATIONALE>]
```

Example:

```bash
issue-tracker alignment decide CORE-1 --workspace personal \
  --decision approved \
  --rationale "Evidence matches the requested scope"
```

Notes:

- The actor that submitted a review cannot decide the same review through HTTP/MCP; use a separate reviewer actor/token for the real approval loop.
- Review submissions and decisions are recorded as issue events (`alignment_review.submitted`, `alignment_review.updated`, `alignment_review.decided`).

## Database Commands

### `db status`

Prints table counts for core tables.

```bash
issue-tracker db status
issue-tracker --json db status
```

### `db migrate`

Runs pending database migrations.

```bash
issue-tracker db migrate
```

The application also runs migrations automatically when loading state for most commands.

## Import Commands

Imports create issues from `.jsonl` or `.csv` files.

Supported JSONL fields:

- `project`: Optional project key. Defaults to the workspace default project.
- `title`: Required issue title.
- `body`: Optional issue body.
- `priority`: Optional configured priority.
- `labels`: Optional array of label names.
- `assignee`: Optional user handle.
- `metadata`: Optional JSON object.
- `external`: Optional JSON object for external references.

Supported CSV columns:

- `title`: Required.
- `project`, `body`, `priority`, `labels`, `assignee`: Optional.
- `external.run_id`, `external.trace_id`, `external.pr_number`, `external.pr_url`: Optional external fields.

CSV labels can be separated with commas or semicolons.

### `import preview`

Validates and summarizes an import file without writing issues.

```bash
issue-tracker import preview <FILE>
issue-tracker import preview ./issues.jsonl
issue-tracker import preview ./issues.csv
```

### `import run`

Imports issues from a file into a workspace.

```bash
issue-tracker import run --workspace <WORKSPACE> <FILE>
```

Example:

```bash
issue-tracker import run --workspace personal ./issues.jsonl
```

JSONL example:

```jsonl
{"project":"CORE","title":"Fix flaky sync","body":"Observed in CI","labels":["bug"],"priority":"p1"}
{"title":"Add MCP smoke test","labels":["feature"],"external":{"pr_url":"https://github.com/example/repo/pull/1"}}
```

CSV example:

```csv
title,project,body,priority,labels,assignee,external.pr_url
Fix flaky sync,CORE,Observed in CI,p1,bug,alice,https://github.com/example/repo/pull/1
Add MCP smoke test,CORE,,p2,feature,,https://github.com/example/repo/pull/2
```

## Export Commands

### `export issuepack`

Exports a workspace as a directory containing a manifest, config, and table-level JSONL files.

```bash
issue-tracker export issuepack --workspace <WORKSPACE> --output <OUTPUT_DIR>
```

Example:

```bash
issue-tracker export issuepack --workspace personal --output .issue-tracker/exports/personal.issuepack
```

The output directory contains:

- `manifest.json`
- `config.toml`
- `actors.jsonl`
- `projects.jsonl`
- `issues.jsonl`
- `comments.jsonl`
- `labels.jsonl`
- `issue_labels.jsonl`
- `issue_links.jsonl`
- `events.jsonl`

### `export jsonl`

Exports issues as compact JSON Lines.

```bash
issue-tracker export jsonl --workspace <WORKSPACE> --output <OUTPUT_FILE>
```

Example:

```bash
issue-tracker export jsonl --workspace personal --output .issue-tracker/exports/issues.jsonl
```

Each line includes `key`, `title`, `body`, `status`, `priority`, and `external`.

## Common Recipes

Create a workspace and a service token:

```bash
issue-tracker init --name personal --project CORE
issue-tracker actor create --workspace personal --kind service --handle ci-bot --name "CI Bot"
issue-tracker --json token create \
  --workspace personal \
  --actor ci-bot \
  --name ci \
  --scope issue:read \
  --scope issue:create \
  --scope issue:update
```

Run a local server for API and MCP clients:

```bash
issue-tracker serve --addr 127.0.0.1:8787 --require-token
```

Use a separate state directory:

```bash
issue-tracker --state-dir /srv/issues init --name production --project OPS
issue-tracker --state-dir /srv/issues serve --addr 127.0.0.1:8787
```

Use a separate database path:

```bash
issue-tracker --state-dir /srv/issues --db /data/issues.sqlite db status
```
