# Issue Tracker

**Issue Tracker는 코딩 에이전트를 위한 local-first, issue-based control plane입니다.**

코딩 에이전트, CI 봇, 로컬 자동화가 이슈를 만들고 갱신해야 하지만 넓은 SaaS 권한을 주고 싶지 않을 때 사용합니다. 핵심 질문은 **agent가 어떤 일을 맡았고, 어떤 권한으로 바꿨고, 사람이 무엇을 승인해야 하는가?**입니다. 상태는 SQLite에 남고, 각 actor는 스코프가 제한된 토큰을 사용하며, 모든 변경은 append-only 이벤트로 기록됩니다.

[📖 English](../../README.md) · [5분 MCP quickstart](../guide/agent-mcp-quickstart.md)

## 무엇을 제공하나

- **단일 로컬 바이너리**: CLI, REST API, Streamable HTTP MCP를 함께 제공합니다.
- **로컬 SQLite 상태**: `.issue-tracker/` 디렉터리에 저장됩니다.
- **Actor-scoped token**: 사람, 서비스, 에이전트별 권한을 분리합니다.
- **MCP 도구**: `actor.me`, 이슈 검색/조회/생성/수정/상태변경/댓글, Agent Alignment Review 도구를 제공합니다.
- **감사 기록**: `event:read` 스코프가 있으면 `issue.get({"include_events": true})`로 이슈 변경 이력을 확인할 수 있습니다.

## 빠른 시작: 로컬 MCP 이슈 서버 실행

### 1. 빌드

```bash
git clone https://github.com/jinwoole/issue-tracker.git
cd issue-tracker
cargo build --release
export ISSUE_TRACKER_BIN="$PWD/target/release/issue-tracker"
```

### 2. 로컬 상태 초기화

```bash
"$ISSUE_TRACKER_BIN" init --name my-workspace --project CORE
```

### 3. 에이전트 actor와 토큰 생성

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

토큰 원문은 한 번만 표시됩니다. 저장소에 커밋하지 말고 환경 변수나 로컬 MCP 설정에만 보관하세요.

### 4. 서버 실행

두 번째 터미널에서 실행하고 계속 켜둡니다.

```bash
cd /path/to/issue-tracker
./target/release/issue-tracker serve --addr 127.0.0.1:8787 --require-token
```

동일한 서버가 다음 endpoint를 제공합니다.

- REST API: `http://127.0.0.1:8787/api/v1/...`
- MCP endpoint: `http://127.0.0.1:8787/mcp`

### 5. MCP 도구 발견 확인

`ISSUE_TRACKER_MCP_TOKEN`을 설정한 터미널에서 실행합니다.

```bash
curl -fsS -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer ${ISSUE_TRACKER_MCP_TOKEN}" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

예상 결과는 HTTP 200과 JSON-RPC `result.tools` 배열입니다. 토큰 스코프에 따라 `actor.me`, `issue.search`, `issue.get`, `issue.create`, `issue.update`, `issue.comment`, `alignment.get`, `alignment.submit`, `alignment.decide` 등이 표시됩니다.

에이전트 클라이언트에는 Agent Alignment Review 흐름을 요청해 보세요.

> Issue Tracker MCP 도구로 본인 actor를 확인하고, CORE 이슈를 검색한 뒤 테스트 이슈를 만들고, 본문을 수정하고, 댓글을 추가하고, evidence/notes와 함께 Agent Alignment Review를 제출하고, 독립 reviewer decision을 요청한 다음, 상태를 done으로 바꾸고 `include_events: true`로 다시 조회해서 로컬 감사 기록을 확인해 주세요.

별도의 `issue.events` MCP 도구는 없습니다. 이슈 이벤트는 `issue.get({"include_events": true})`로 조회합니다.

## Agent Alignment Review MVP

Agent Alignment Review는 이슈에 붙는 검토 기록입니다. 에이전트가 맡은 일, 변경 근거, 정책/문서/코드 일치 여부를 제출하고, 별도 사람 또는 reviewer actor가 승인 여부를 결정합니다.

- **Scopes**: `alignment:read`는 `alignment.get`, `alignment:write`는 `alignment.submit`과 `alignment.decide`에 필요합니다.
- **MCP**: `alignment.submit`에는 `key`, `summary`, 선택적 `evidence`, `notes`를 보냅니다. `alignment.decide`에는 `key`, `decision`, 선택적 `rationale`을 보냅니다.
- **HTTP**: `GET/PUT /api/v1/workspaces/{workspace}/issues/{issue_key}/alignment`, `POST /api/v1/workspaces/{workspace}/issues/{issue_key}/alignment/decision`.
- **CLI**: `issue-tracker alignment get|submit|decide ... --workspace <workspace>`.
- **안전 규칙**: 제출 actor는 자신의 alignment review를 직접 승인할 수 없습니다. 실제 승인 흐름에서는 별도 reviewer actor/token을 사용하세요.

## 에이전트 클라이언트 연결

- **Hermes Agent**: `~/.hermes/config.yaml`에 HTTP MCP server를 추가하고 `Authorization: "Bearer ${ISSUE_TRACKER_MCP_TOKEN}"` 헤더를 설정한 뒤 Hermes를 재시작합니다.
- **Codex**: `codex mcp add issue-tracker --url http://127.0.0.1:8787/mcp --bearer-token-env-var ISSUE_TRACKER_MCP_TOKEN`를 사용합니다.
- **Claude Code 또는 다른 MCP client**: Streamable HTTP/HTTP transport를 `http://127.0.0.1:8787/mcp`로 설정하고 매 요청에 `Authorization: Bearer ${ISSUE_TRACKER_MCP_TOKEN}`를 보냅니다.

## 현재 제한

Issue Tracker는 현재 로컬/헤드리스 도구입니다. Hosted control plane, 웹 UI, 멀티 노드 동기화, package-manager 설치 경로, Jira/Linear를 대체하는 광범위한 조직 관리 기능은 아직 제공하지 않습니다.

## 가이드

- [5분 MCP quickstart](../guide/agent-mcp-quickstart.md): Hermes, Codex, Claude Code 또는 다른 MCP 클라이언트를 로컬 MCP endpoint에 연결합니다.
- [CLI 가이드](../guide/cli.md): 로컬 workspace와 token의 일반적인 사용 흐름입니다.
- [CLI 레퍼런스](../guide/cli-reference.md): 모든 CLI 명령어와 옵션입니다.
- [Codex MCP 가이드](../guide/codex-mcp.md): Codex-specific 설정 안내입니다.
- [MCP Contract](../specs/mcp-contract.md): endpoint, 헤더, 스코프, 도구 메타데이터, 오류 형태를 설명합니다.

## API 예시

```bash
curl -fsS -X POST http://127.0.0.1:8787/api/v1/workspaces/my-workspace/issues \
  -H "Authorization: Bearer ${ISSUE_TRACKER_MCP_TOKEN}" \
  -H "Content-Type: application/json" \
  -d '{"title": "테스트 이슈", "body": "로컬 HTTP API로 생성"}'
```

## 라이선스

[MIT](../../LICENSE)
