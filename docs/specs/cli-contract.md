# CLI Contract

The CLI is the fastest path to a working local workspace. It must remain stable enough for agents and shell scripts.

## Top-level shape

```text
issue-tracker [OPTIONS] <COMMAND>
```

Global options accepted before the command:

- `--state-dir <STATE_DIR>` / `ISSUE_TRACKER_STATE_DIR`: state directory containing `config.toml`, `secret`, import/export directories, and the default SQLite database.
- `--db <DB>` / `ISSUE_TRACKER_DATABASE_URL`: SQLite database path. Defaults to `<state-dir>/issue-tracker.sqlite`.
- `--json`: print machine-readable JSON output.
- `-h, --help`: print help for the current command.
- `-V, --version`: print the binary version.

`--db` and `--json` are global Clap options and may appear in subcommand help. `--state-dir` is a top-level option and should be passed before the command.

Top-level commands:

- `init`
- `serve`
- `workspace`
- `user`
- `config`
- `actor`
- `token`
- `db`
- `health`
- `import`
- `export`

## Help-output contract

The top-level `--help` output must include:

- the command shape `issue-tracker [OPTIONS] <COMMAND>`;
- descriptions for `init`, `serve`, `workspace`, `user`, `config`, `actor`, `token`, `db`, `health`, `import`, and `export`;
- global options `--state-dir <STATE_DIR>`, `--db <DB>`, `--json`, `--help`, and `--version`;
- an `Examples:` section with `init`, `serve`, `actor create`, and `token create` examples.

Command-specific help is part of the contract for automation authors. In particular:

- `issue-tracker init --help` documents `--name <NAME>` and `--project <PROJECT>`.
- `issue-tracker health --help` documents the JSON-capable health command.
- `issue-tracker actor create --help` documents `--kind <KIND>`, `--handle <HANDLE>`, `--name <DISPLAY_NAME>`, optional `--user <USER>`, and `--workspace <TARGET_WORKSPACE>`.
- `issue-tracker token create --help` documents `--workspace <TARGET_WORKSPACE>`, `--actor <ACTOR>`, optional `--name <NAME>`, repeated `--scope <SCOPES>`, repeated `--project <PROJECTS>`, and optional `--expires-in <EXPIRES_IN>`.

The public flag names are stable. Help metavars such as `<TARGET_WORKSPACE>`, `<DISPLAY_NAME>`, `<SCOPES>`, and `<PROJECTS>` are descriptive and may be more specific than the prose placeholders in guides.

## Quickstart contract

A fresh user should be able to run:

```bash
issue-tracker init --name my-workspace --project CORE
issue-tracker health
issue-tracker serve --addr 127.0.0.1:8787
```

Then provision an actor and token:

```bash
issue-tracker actor create --workspace my-workspace --kind service --handle ci-bot --name "CI Bot"
issue-tracker token create --workspace my-workspace --actor ci-bot --scope issue:read --scope issue:create
```

The deterministic smoke form should use an isolated state directory and JSON mode:

```bash
STATE_DIR="$(mktemp -d)/state"
issue-tracker --state-dir "$STATE_DIR" --json init --name smoke --project CORE
issue-tracker --state-dir "$STATE_DIR" --json health
issue-tracker --state-dir "$STATE_DIR" --json actor create --workspace smoke --kind service --handle smoke-agent --name "Smoke Agent"
issue-tracker --state-dir "$STATE_DIR" --json token create --workspace smoke --actor smoke-agent --name smoke --scope issue:read --scope issue:create
```

## Machine-readable mode

`--json` output is part of the agent-facing contract. Commands that create resources must return stable identifiers and raw secrets only when applicable.

Required smoke assertions:

- `init --json` returns `workspace.name` and `default_project.key` and creates the state directory, config, secret, and SQLite database.
- `health --json` returns `{"ok": true}` when the configured database is reachable.
- `actor create --json` returns the created actor `handle`, `kind`, display name, status, and stable id.
- `token create --json` returns a one-time raw `token` and `token_summary`; the database stores only a hashed token value.

## Testing rule

When CLI behavior changes, update this file and add or update a deterministic smoke check in `scripts/release-check.sh` or a Rust acceptance test. Smoke checks must use temporary state directories and must never mutate a user's real state directory.
