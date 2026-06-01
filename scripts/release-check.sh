#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

BIN="$ROOT/target/debug/issue-tracker"
TMP="$(mktemp -d)"
SERVER_PID=""
cleanup() {
  if [[ -n "${SERVER_PID:-}" ]] && kill -0 "$SERVER_PID" 2>/dev/null; then
    kill "$SERVER_PID" 2>/dev/null || true
    wait "$SERVER_PID" 2>/dev/null || true
  fi
  rm -rf "$TMP"
}
trap cleanup EXIT

log() { printf '\n[release-check] %s\n' "$*"; }
json_get() {
  python3 - <<'PY' "$1" "$2"
import json, sys
value = json.load(open(sys.argv[1]))
for part in sys.argv[2].split('.'):
    value = value[part]
print(value)
PY
}
json_assert() {
  python3 - <<'PY' "$@"
import json, sys
path = sys.argv[1]
expr = sys.argv[2]
with open(path) as f:
    data = json.load(f)
env = {"__builtins__": {}, "data": data, "any": any, "all": all, "isinstance": isinstance, "len": len, "str": str}
if not eval(expr, env, env):
    raise SystemExit(f"assertion failed for {path}: {expr}\n{json.dumps(data, indent=2)[:4000]}")
PY
}

log "format"
cargo fmt --check

log "clippy"
cargo clippy --all-targets --all-features -- -D warnings

log "tests"
cargo test

log "documentation and release artifacts"
python3 - <<'PY'
from pathlib import Path

required = [
    "README.md",
    "CONTRIBUTING.md",
    "docs/product/positioning.md",
    "docs/product/sprint-001.md",
    "docs/product/release-notes.md",
    "docs/guide/cli.md",
    "docs/guide/cli-reference.md",
    "docs/guide/codex-mcp.md",
    "docs/specs/cli-contract.md",
    "docs/specs/http-api-contract.md",
    "docs/specs/mcp-contract.md",
    "docs/specs/auth-and-scopes.md",
    "docs/specs/event-log-invariants.md",
    "docs/evals/permission-matrix.md",
    "docs/evals/release-checklist.md",
]

missing = [path for path in required if not Path(path).is_file() or not Path(path).read_text().strip()]
if missing:
    raise SystemExit("missing or empty release docs: " + ", ".join(missing))

readme = Path("README.md").read_text()
for link in [
    "docs/product/positioning.md",
    "docs/product/release-notes.md",
    "docs/guide/cli.md",
    "docs/guide/cli-reference.md",
    "docs/guide/codex-mcp.md",
]:
    if link not in readme:
        raise SystemExit(f"README does not link required doc: {link}")

release_notes = Path("docs/product/release-notes.md").read_text()
for phrase in ["Sprint 001", "User-visible changes", "Known gaps"]:
    if phrase not in release_notes:
        raise SystemExit(f"release notes missing required section/content: {phrase}")

for path in ["README.md", "docs/guide/agent-mcp-quickstart.md", "docs/guide/codex-mcp.md", "docs/specs/mcp-contract.md"]:
    text = Path(path).read_text()
    if 'Bearer ***' in text or 'Bearer $ISSUE...KEN' in text:
        raise SystemExit(f"malformed bearer-token example in {path}")
PY

log "build debug binary"
cargo build

STATE_DIR="$TMP/state"
log "initialize fresh state: $STATE_DIR"
"$BIN" --state-dir "$STATE_DIR" --json init --name smoke --project CORE >"$TMP/init.json"

log "database health"
"$BIN" --state-dir "$STATE_DIR" --json health >"$TMP/health.json"
json_assert "$TMP/health.json" 'data["ok"] is True'

log "create smoke actors and tokens"
"$BIN" --state-dir "$STATE_DIR" --json actor create \
  --workspace smoke \
  --kind service \
  --handle smoke-agent \
  --name "Smoke Agent" >"$TMP/actor-smoke.json"
"$BIN" --state-dir "$STATE_DIR" --json actor create \
  --workspace smoke \
  --kind service \
  --handle smoke-reader \
  --name "Smoke Reader" >"$TMP/actor-reader.json"

"$BIN" --state-dir "$STATE_DIR" --json token create \
  --workspace smoke \
  --actor smoke-agent \
  --name smoke \
  --scope issue:read \
  --scope issue:create \
  --scope issue:update \
  --scope issue:comment \
  --scope issue:status \
  --scope event:read \
  --scope external:write \
  --scope project:read \
  --scope config:read \
  --scope actor:read \
  --scope alignment:read \
  --scope alignment:write >"$TMP/token-smoke.json"
TOKEN="$(json_get "$TMP/token-smoke.json" token)"
AUTH_HEADER_NAME="Authorization"
AUTH_HEADER_VALUE="Bearer $TOKEN"

"$BIN" --state-dir "$STATE_DIR" --json token create \
  --workspace smoke \
  --actor smoke-reader \
  --name smoke-readonly \
  --scope issue:read \
  --scope event:read \
  --scope project:read >"$TMP/token-reader.json"
READONLY_TOKEN="$(json_get "$TMP/token-reader.json" token)"
READONLY_AUTH_HEADER_NAME="Authorization"
READONLY_AUTH_HEADER_VALUE="Bearer $READONLY_TOKEN"

PORT="$(python3 - <<'PY'
import socket
s=socket.socket(); s.bind(('127.0.0.1',0)); print(s.getsockname()[1]); s.close()
PY
)"
BASE="http://127.0.0.1:$PORT"
log "start server on $BASE"
"$BIN" --state-dir "$STATE_DIR" serve --addr "127.0.0.1:$PORT" --require-token >"$TMP/server.log" 2>&1 &
SERVER_PID=$!

python3 - <<'PY' "$BASE/healthz"
import sys, time, urllib.request
url=sys.argv[1]
last=None
for _ in range(80):
    try:
        with urllib.request.urlopen(url, timeout=1) as r:
            if r.status == 200:
                sys.exit(0)
    except Exception as e:
        last=e
    time.sleep(0.25)
raise SystemExit(f"server did not become ready: {last}")
PY

log "HTTP health endpoints"
curl -fsS "$BASE/healthz" >"$TMP/healthz.json"
json_assert "$TMP/healthz.json" 'data["ok"] is True'
curl -fsS "$BASE/readyz" >"$TMP/readyz.json"
json_assert "$TMP/readyz.json" 'data["ready"] is True and data["workspace"] == "'$STATE_DIR'"'

log "HTTP auth identity"
curl -fsS -H "$AUTH_HEADER_NAME: $AUTH_HEADER_VALUE" "$BASE/api/v1/auth/me" >"$TMP/auth-me.json"
json_assert "$TMP/auth-me.json" 'data["actor"]["handle"] == "smoke-agent" and "token_hash" not in data["token"]'

log "MCP initialize"
curl -fsS \
  -H "$AUTH_HEADER_NAME: $AUTH_HEADER_VALUE" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"release-check","version":"0"}}}' \
  "$BASE/mcp" >"$TMP/mcp-init.json"
json_assert "$TMP/mcp-init.json" 'data["jsonrpc"] == "2.0" and data["id"] == 1 and data["result"]["serverInfo"]["name"] == "issue-tracker" and "tools" in data["result"]["capabilities"]'

log "MCP tools/list"
curl -fsS \
  -H "$AUTH_HEADER_NAME: $AUTH_HEADER_VALUE" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}' \
  "$BASE/mcp" >"$TMP/mcp-tools.json"
json_assert "$TMP/mcp-tools.json" 'any(t["name"] == "actor.me" for t in data["result"]["tools"]) and any(t["name"] == "issue.create" and t.get("_meta", {}).get("requiredScope") == "issue:create" for t in data["result"]["tools"])'
json_assert "$TMP/mcp-tools.json" 'all(any(t["name"] == name and t.get("_meta", {}).get("requiredScope") == scope for t in data["result"]["tools"]) for name, scope in [("actor.me", "authenticated"), ("issue.search", "issue:read"), ("issue.get", "issue:read"), ("issue.create", "issue:create"), ("issue.update", "issue:update"), ("issue.change_status", "issue:status"), ("issue.comment", "issue:comment"), ("issue.set_external", "external:write"), ("alignment.get", "alignment:read"), ("alignment.submit", "alignment:write"), ("alignment.decide", "alignment:write")])'

log "MCP read-only token filters write tools and denies write calls"
curl -fsS \
  -H "$READONLY_AUTH_HEADER_NAME: $READONLY_AUTH_HEADER_VALUE" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":3,"method":"tools/list","params":{}}' \
  "$BASE/mcp" >"$TMP/mcp-tools-readonly.json"
json_assert "$TMP/mcp-tools-readonly.json" 'any(t["name"] == "actor.me" for t in data["result"]["tools"]) and any(t["name"] == "issue.search" for t in data["result"]["tools"]) and not any(t["name"] == "issue.create" for t in data["result"]["tools"])'

curl -fsS \
  -H "$READONLY_AUTH_HEADER_NAME: $READONLY_AUTH_HEADER_VALUE" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"issue.create","arguments":{"project":"CORE","title":"Denied"}}}' \
  "$BASE/mcp" >"$TMP/mcp-readonly-denied.json"
json_assert "$TMP/mcp-readonly-denied.json" 'data["error"]["data"]["code"] == "forbidden"'

log "MCP issue-agent loop emits append-only events"
curl -fsS \
  -H "$AUTH_HEADER_NAME: $AUTH_HEADER_VALUE" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"issue.create","arguments":{"project":"CORE","title":"Release smoke issue","labels":["smoke"]}}}' \
  "$BASE/mcp" >"$TMP/mcp-issue-create.json"
json_assert "$TMP/mcp-issue-create.json" 'data["result"]["structuredContent"]["key"] == "CORE-1" and data["result"]["structuredContent"]["reporter"]["handle"] == "smoke-agent"'

log "HTTP alignment PUT/GET"
curl -fsS -X PUT \
  -H "$AUTH_HEADER_NAME: $AUTH_HEADER_VALUE" \
  -H "Content-Type: application/json" \
  -d '{"summary":"Release-check alignment review","evidence":{"release_check":true},"notes":{"gate":"local"}}' \
  "$BASE/api/v1/workspaces/smoke/issues/CORE-1/alignment" >"$TMP/http-alignment-put.json"
json_assert "$TMP/http-alignment-put.json" 'data["status"] == "submitted" and data["summary"] == "Release-check alignment review" and data["submitted_by"]["handle"] == "smoke-agent"'
curl -fsS \
  -H "$AUTH_HEADER_NAME: $AUTH_HEADER_VALUE" \
  "$BASE/api/v1/workspaces/smoke/issues/CORE-1/alignment" >"$TMP/http-alignment-get.json"
json_assert "$TMP/http-alignment-get.json" 'data["status"] == "submitted" and data["summary"] == "Release-check alignment review" and data["evidence"]["release_check"] is True'

curl -fsS \
  -H "$AUTH_HEADER_NAME: $AUTH_HEADER_VALUE" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"issue.update","arguments":{"key":"CORE-1","body":"Updated through release-check MCP"}}}' \
  "$BASE/mcp" >"$TMP/mcp-issue-update.json"
json_assert "$TMP/mcp-issue-update.json" 'data["result"]["structuredContent"]["body"] == "Updated through release-check MCP"'
curl -fsS \
  -H "$AUTH_HEADER_NAME: $AUTH_HEADER_VALUE" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"issue.comment","arguments":{"key":"CORE-1","body":"Release smoke comment"}}}' \
  "$BASE/mcp" >"$TMP/mcp-issue-comment.json"
json_assert "$TMP/mcp-issue-comment.json" 'data["result"]["structuredContent"]["body"] == "Release smoke comment" and data["result"]["structuredContent"]["author"]["handle"] == "smoke-agent"'
curl -fsS \
  -H "$AUTH_HEADER_NAME: $AUTH_HEADER_VALUE" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"issue.change_status","arguments":{"key":"CORE-1","status":"done","reason":"release check"}}}' \
  "$BASE/mcp" >"$TMP/mcp-issue-status.json"
json_assert "$TMP/mcp-issue-status.json" 'data["result"]["structuredContent"]["status"] == "done" and isinstance(data["result"]["structuredContent"]["closed_at"], str)'
curl -fsS \
  -H "$AUTH_HEADER_NAME: $AUTH_HEADER_VALUE" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"issue.get","arguments":{"key":"CORE-1","include_comments":true,"include_events":true}}}' \
  "$BASE/mcp" >"$TMP/mcp-issue-get-events.json"
json_assert "$TMP/mcp-issue-get-events.json" 'data["result"]["structuredContent"]["comments"]["items"][0]["body"] == "Release smoke comment" and len(data["result"]["structuredContent"]["events"]["items"]) == 5 and all(e["actor"]["handle"] == "smoke-agent" for e in data["result"]["structuredContent"]["events"]["items"]) and any(e["action"] == "issue.created" for e in data["result"]["structuredContent"]["events"]["items"]) and any(e["action"] == "alignment_review.submitted" for e in data["result"]["structuredContent"]["events"]["items"]) and any(e["action"] == "issue.updated" for e in data["result"]["structuredContent"]["events"]["items"]) and any(e["action"] == "comment.created" for e in data["result"]["structuredContent"]["events"]["items"]) and any(e["action"] == "issue.status_changed" for e in data["result"]["structuredContent"]["events"]["items"])'
curl -fsS \
  -H "$AUTH_HEADER_NAME: $AUTH_HEADER_VALUE" \
  "$BASE/api/v1/workspaces/smoke/issues/CORE-1/events" >"$TMP/issue-events.json"
json_assert "$TMP/issue-events.json" 'len(data["items"]) == 5 and all(e["actor"]["handle"] == "smoke-agent" for e in data["items"]) and any(e["action"] == "alignment_review.submitted" for e in data["items"])'

log "unauthorized HTTP and MCP requests fail closed"
if curl -fsS "$BASE/api/v1/auth/me" >"$TMP/unauthorized-http.json" 2>"$TMP/unauthorized-http.err"; then
  echo "Expected unauthenticated /auth/me to fail, but it succeeded" >&2
  exit 1
fi
curl -fsS \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":5,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"release-check","version":"0"}}}' \
  "$BASE/mcp" >"$TMP/mcp-unauthorized.json"
json_assert "$TMP/mcp-unauthorized.json" 'data["error"]["data"]["code"] == "unauthorized"'

if [[ "${RUN_DOCKER_SMOKE:-0}" == "1" ]]; then
  log "Docker Compose smoke (RUN_DOCKER_SMOKE=1)"
  "$ROOT/scripts/docker-compose-smoke.sh"
else
  log "skip Docker Compose smoke (set RUN_DOCKER_SMOKE=1 to enable)"
fi

log "release check passed"
