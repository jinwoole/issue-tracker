# Issue Tracker CLI Guide

This guide documents every `issue-tracker` CLI command and the most common ways to use it.

## Global Options

Global options are passed before the command unless the option is marked as global in `--help`.

```bash
issue-tracker [OPTIONS] <COMMAND>
```

- `--state-dir <PATH>`: State directory that contains `config.toml`, `secret`, and the SQLite database. Can also be set with `ISSUE_TRACKER_STATE_DIR`.
- `--db <PATH>`: SQLite database path. Defaults to the current workspace database. Can also be set with `ISSUE_TRACKER_DATABASE_URL`.
- `--json`: Print JSON output instead of human-oriented text.
- `-h, --help`: Print help for the current command.
- `-V, --version`: Print the binary version.

## Workspace Setup

### `init`

Initializes a local workspace. This creates `.issue-tracker`, writes the default configuration, initializes the SQLite database, creates the first workspace/project, and provisions the local system actor.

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

### `serve`

Runs the HTTP server. The same listener serves the REST API under `/api/v1/...` and MCP at `POST /mcp`.

```bash
issue-tracker serve [OPTIONS]
```

Options:

- `--addr <ADDR>`: Bind address. Default: `127.0.0.1:8787`.
- `--require-token`: Require bearer-token authentication for all server requests. Required when binding to an external address.

Examples:

```bash
issue-tracker serve
issue-tracker serve --addr 127.0.0.1:8787
issue-tracker serve --addr 0.0.0.0:8787 --require-token
```

### `health`

Checks database connectivity.

```bash
issue-tracker health
issue-tracker --json health
```

## Workspace Commands

### `workspace create`

Creates a workspace and default project.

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

Shows a workspace by name or id.

```bash
issue-tracker workspace show <WORKSPACE>
```

Example:

```bash
issue-tracker workspace show engineering
```

## User Commands

### `user create`

Creates a human user in a workspace.

```bash
issue-tracker user create --workspace <WORKSPACE> --handle <HANDLE> --name <NAME> [OPTIONS]
```

Options:

- `--handle <HANDLE>`: Stable user handle.
- `--name <NAME>`: Human-readable display name.
- `--workspace <WORKSPACE>`: Required workspace name or id.

Example:

```bash
issue-tracker user create --workspace personal --handle alice --name "Alice Kim"
```

### `user list`

Lists users in a workspace.

```bash
issue-tracker user list --workspace <WORKSPACE>
```

### `user show`

Shows one user by handle.

```bash
issue-tracker user show <HANDLE> --workspace <WORKSPACE>
```

### `user disable`

Disables one user by handle.

```bash
issue-tracker user disable <HANDLE> --workspace <WORKSPACE>
```

## Config Commands

### `config validate`

Validates the workspace configuration file.

```bash
issue-tracker config validate
issue-tracker --json config validate
```

### `config apply`

Applies configuration-defined workspace resources.

```bash
issue-tracker config apply --workspace <WORKSPACE> [--dry-run]
```

Options:

- `--workspace <WORKSPACE>`: Required workspace name or id.
- `--dry-run`: Show the planned configuration changes without writing them.

### `config export`

Prints the current workspace configuration as TOML, or JSON with `--json`.

```bash
issue-tracker config export
issue-tracker --json config export
```

## Actor Commands

Actors represent humans, agents, services, and system identities that perform tracked mutations.

### `actor create`

Creates an actor.

```bash
issue-tracker actor create --workspace <WORKSPACE> --kind <KIND> --handle <HANDLE> --name <NAME> [OPTIONS]
```

Options:

- `--kind <KIND>`: Actor kind. One of `human`, `agent`, `service`, `system`.
- `--handle <HANDLE>`: Stable actor handle used in tokens and audit events.
- `--name <NAME>`: Human-readable display name.
- `--user <USER>`: Optional user handle to associate with this actor.
- `--workspace <WORKSPACE>`: Required workspace name or id.

Example:

```bash
issue-tracker actor create --workspace personal --kind service --handle ci-bot --name "CI Bot"
```

### `actor list`

Lists actors in the current workspace.

```bash
issue-tracker actor list --workspace <WORKSPACE>
issue-tracker --json actor list --workspace <WORKSPACE>
```

### `actor show`

Shows one actor by handle.

```bash
issue-tracker actor show <HANDLE> --workspace <WORKSPACE>
```

### `actor disable`

Disables one actor by handle.

```bash
issue-tracker actor disable <HANDLE> --workspace <WORKSPACE>
```

### `actor set-role`

Assigns a role to an actor for a workspace or project.

```bash
issue-tracker actor set-role --workspace <WORKSPACE> --handle <HANDLE> --role <ROLE> [OPTIONS]
```

Options:

- `--handle <HANDLE>`: Actor handle.
- `--role <ROLE>`: Role name to assign.
- `--project <PROJECT>`: Optional project key or id for project-scoped membership.
- `--workspace <WORKSPACE>`: Required workspace name or id.

Example:

```bash
issue-tracker actor set-role --workspace personal --handle ci-bot --role maintainer --project CORE
```

## Token Commands

### `token create`

Creates a scoped token for an actor. The raw token is only printed once at creation time.

```bash
issue-tracker token create --workspace <WORKSPACE> --actor <ACTOR> [OPTIONS]
```

Options:

- `--actor <ACTOR>`: Actor handle that will own the token.
- `--name <NAME>`: Token display name. Default: `default`.
- `--scope <SCOPE>`: Permission scope. Repeat this flag to add multiple scopes.
- `--project <PROJECT>`: Project key or id. Repeat this flag to limit the token to multiple projects.
- `--expires-in <DURATION>`: Expiration duration, such as `30d`, `12h`, or `3600s`.
- `--workspace <WORKSPACE>`: Required workspace name or id.

Example:

```bash
issue-tracker token create \
  --workspace personal \
  --actor ci-bot \
  --name ci \
  --scope issue:read \
  --scope issue:create \
  --project CORE \
  --expires-in 30d
```

### `token list`

Lists token metadata. It does not print raw token secrets.

```bash
issue-tracker token list --workspace <WORKSPACE>
issue-tracker --json token list --workspace <WORKSPACE>
```

### `token revoke`

Revokes a token by id.

```bash
issue-tracker token revoke <TOKEN_ID> --workspace <WORKSPACE>
```

## Database Commands

### `db status`

Prints database table counts.

```bash
issue-tracker db status
issue-tracker --json db status
```

### `db migrate`

Runs pending database migrations.

```bash
issue-tracker db migrate
```

## Import Commands

### `import preview`

Validates and summarizes an import file without importing issues.

```bash
issue-tracker import preview <FILE>
```

The import file is JSON Lines.

### `import run`

Imports issues from a JSON Lines file.

```bash
issue-tracker import run <FILE> --workspace <WORKSPACE>
```

## Export Commands

### `export issuepack`

Exports an issuepack JSON file.

```bash
issue-tracker export issuepack --output <FILE> --workspace <WORKSPACE>
```

Example:

```bash
issue-tracker export issuepack --output issuepack.json --workspace personal
```

### `export jsonl`

Exports issues as JSON Lines.

```bash
issue-tracker export jsonl --output <FILE> --workspace <WORKSPACE>
```

Example:

```bash
issue-tracker export jsonl --output issues.jsonl --workspace personal
```

## Help Tips

Use nested help whenever you need exact options for a command:

```bash
issue-tracker --help
issue-tracker actor --help
issue-tracker actor create --help
issue-tracker token create --help
```
