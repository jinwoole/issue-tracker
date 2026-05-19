#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROJECT_NAME="${COMPOSE_PROJECT_NAME:-issue-tracker-smoke}"
PORT="${ISSUE_TRACKER_PORT:-8787}"
BASE_URL="http://127.0.0.1:${PORT}"
DOCKER_BIN="${DOCKER:-docker}"
# shellcheck disable=SC2206
DOCKER_CMD=($DOCKER_BIN)
TMP="$(mktemp -d)"
ENV_FILE="$TMP/compose.env"

export ISSUE_TRACKER_PORT="$PORT"
export ISSUE_TRACKER_WORKSPACE="${ISSUE_TRACKER_WORKSPACE:-docker-workspace}"
export ISSUE_TRACKER_PROJECT="${ISSUE_TRACKER_PROJECT:-CORE}"

# Docker Compose variable interpolation runs inside the docker/compose process. When
# DOCKER='sudo docker', sudo may scrub exported environment variables, so pass an
# explicit env file to compose instead of requiring DOCKER='sudo -E docker'.
printf 'ISSUE_TRACKER_PORT=%s\nISSUE_TRACKER_WORKSPACE=%s\nISSUE_TRACKER_PROJECT=%s\n' \
  "$ISSUE_TRACKER_PORT" "$ISSUE_TRACKER_WORKSPACE" "$ISSUE_TRACKER_PROJECT" >"$ENV_FILE"

COMPOSE=("${DOCKER_CMD[@]}" compose --env-file "$ENV_FILE" -p "$PROJECT_NAME" -f "$ROOT/docker-compose.yml")

compose_down() {
  "${COMPOSE[@]}" down -v --remove-orphans >/dev/null 2>&1 || true
}
cleanup() {
  compose_down
  rm -rf "$TMP"
}
trap cleanup EXIT

compose_down
"${COMPOSE[@]}" build
"${COMPOSE[@]}" up -d

health_ok=0
for _ in $(seq 1 60); do
  if curl -fsS "$BASE_URL/healthz" >/dev/null 2>"$TMP/healthz.err"; then
    health_ok=1
    break
  fi
  sleep 1
done
if [[ "$health_ok" -ne 1 ]]; then
  echo "[docker-compose-smoke] ERROR: /healthz did not respond at $BASE_URL after 60s" >&2
  if [[ -s "$TMP/healthz.err" ]]; then
    echo "[docker-compose-smoke] last curl error:" >&2
    sed 's/^/[docker-compose-smoke]   /' "$TMP/healthz.err" >&2
  fi
  "${COMPOSE[@]}" ps >&2 || true
  "${COMPOSE[@]}" logs --no-color --tail=100 issue-tracker >&2 || true
  exit 1
fi
curl -fsS "$BASE_URL/readyz" >/dev/null

"${COMPOSE[@]}" exec -T issue-tracker issue-tracker actor create \
  --workspace "$ISSUE_TRACKER_WORKSPACE" \
  --kind agent \
  --handle docker-agent \
  --name "Docker Smoke Agent" >/dev/null

TOKEN_JSON="$(${COMPOSE[@]} exec -T issue-tracker issue-tracker --json token create \
  --workspace "$ISSUE_TRACKER_WORKSPACE" \
  --actor docker-agent \
  --name docker-smoke \
  --scope issue:read \
  --scope issue:create \
  --scope issue:update \
  --scope event:read \
  --scope project:read \
  --scope actor:read \
  --scope alignment:read \
  --scope alignment:write)"
TOKEN="$(TOKEN_JSON="$TOKEN_JSON" python3 - <<'PY'
import json, os
print(json.loads(os.environ["TOKEN_JSON"])["token"])
PY
)"

curl -fsS "$BASE_URL/api/v1/auth/me" \
  -H "Authorization: Bearer $TOKEN" >/dev/null

MCP_TOOLS="$(curl -fsS -X POST "$BASE_URL/mcp" \
  -H "Authorization: Bearer $TOKEN" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}')"
MCP_TOOLS="$MCP_TOOLS" python3 - <<'PY'
import json, os
payload = json.loads(os.environ["MCP_TOOLS"])
tools = {tool["name"]: tool for tool in payload["result"]["tools"]}
for name, scope in {
    "actor.me": "authenticated",
    "issue.create": "issue:create",
    "alignment.get": "alignment:read",
    "alignment.submit": "alignment:write",
    "alignment.decide": "alignment:write",
}.items():
    assert name in tools, f"missing MCP tool {name}"
    assert tools[name].get("_meta", {}).get("requiredScope") == scope, (name, tools[name])
PY

ISSUE_JSON="$(PROJECT="$ISSUE_TRACKER_PROJECT" python3 - <<'PY' | curl -fsS -X POST "$BASE_URL/api/v1/workspaces/${ISSUE_TRACKER_WORKSPACE}/issues" \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d @-
import json, os
print(json.dumps({
    "project": os.environ["PROJECT"],
    "title": "Docker Compose smoke issue",
    "description": "Created by docker compose smoke test",
}))
PY
)"
ISSUE_KEY="$(ISSUE_JSON="$ISSUE_JSON" python3 - <<'PY'
import json, os
print(json.loads(os.environ["ISSUE_JSON"])["key"])
PY
)"

curl -fsS -X PUT "$BASE_URL/api/v1/workspaces/${ISSUE_TRACKER_WORKSPACE}/issues/${ISSUE_KEY}/alignment" \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"summary":"Docker Compose smoke alignment review","evidence":{"compose":true},"notes":{"gate":"docker-compose"}}' >/dev/null

ALIGNMENT_JSON="$(curl -fsS "$BASE_URL/api/v1/workspaces/${ISSUE_TRACKER_WORKSPACE}/issues/${ISSUE_KEY}/alignment" \
  -H "Authorization: Bearer $TOKEN")"
ALIGNMENT_JSON="$ALIGNMENT_JSON" python3 - <<'PY'
import json, os
payload = json.loads(os.environ["ALIGNMENT_JSON"])
assert payload["status"] == "submitted", payload
assert payload["summary"] == "Docker Compose smoke alignment review", payload
PY

"${COMPOSE[@]}" ps
printf '\n[docker-compose-smoke] passed on %s\n' "$BASE_URL"
