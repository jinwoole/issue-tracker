# Issue Tracker

**Issue Tracker is a local-first single-binary issue system for AI agents and automation.**

[📖 한국어](docs/ko/README.md)

---

## Features

- **Headless**: Purely HTTP API and HTTP MCP driven. No frontend.
- **Single Binary**: All server modes and CLI tools compiled into one executable.
- **SQLite**: Backed by a portable SQLite database (`.issue-tracker.sqlite`).
- **Actor Model**: All mutations are securely logged as immutable, append-only events.

## Installation

```bash
git clone https://github.com/your-org/issue-tracker.git
cd issue-tracker
cargo build --release
```

## Quick Start

### 1. Initialize
```bash
$ issue-tracker init --name my-workspace --project CORE
```

### 2. Run Server
```bash
$ issue-tracker serve --addr 127.0.0.1:8787
```

The same server exposes both the HTTP API and MCP at `POST /mcp`.

### Guides

- [CLI Guide](docs/guide/cli.md): Full command reference with options and examples.
- [Codex MCP Guide](docs/guide/codex-mcp.md): Connect the HTTP MCP endpoint to Codex Mac GUI.

## API Usage

### Provision Actor
```bash
$ issue-tracker actor create --workspace my-workspace --kind service --handle ci-bot --name "CI Bot"
```

### Issue Token
```bash
$ issue-tracker token create --workspace my-workspace --actor ci-bot --scope issue:create --scope issue:read
```

### Create Issue
```bash
curl -X POST http://127.0.0.1:8787/api/v1/workspaces/personal/issues \
  -H "Authorization: Bearer <TOKEN>" \
  -H "Content-Type: application/json" \
  -d '{"title": "Test Issue", "body": "Description"}'
```

### MCP
```bash
curl -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer <TOKEN>" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

## License

[MIT](LICENSE)
