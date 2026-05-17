# Issue Tracker

**Issue Tracker는 AI 에이전트와 자동화를 위한 로컬 우선, 단일 바이너리, MCP-native 이슈 시스템입니다.**

[📖 English](../../README.md)

---

## 누구를 위한 도구인가

Issue Tracker는 코딩 에이전트, CI 봇, 로컬 자동화가 안전하게 이슈를 만들고 갱신하며 감사 기록을 남겨야 하는 팀을 위한 도구입니다. v0.1 이전의 목표는 웹 UI가 아니라 **CLI + HTTP API + Streamable HTTP MCP**가 하나의 로컬 바이너리에서 일관되게 동작하는 것입니다.

## 핵심 약속

- **Agent-native**: 사람 중심 티켓 UI보다 CLI/API/MCP 자동화를 우선합니다.
- **MCP-native**: 에이전트가 `POST /mcp`에서 도구를 발견하고 `issue.create`, `issue.update`, `issue.comment`, `issue.get` 등을 직접 호출할 수 있습니다.
- **Local-first**: 상태는 로컬 SQLite 데이터베이스에 저장됩니다.
- **Scoped trust**: 토큰 스코프가 도구 발견과 호출 권한을 제한합니다. 읽기 전용 토큰은 쓰기 도구를 볼 수 없고, 호출해도 실패해야 합니다.
- **Audit-first**: 모든 변경은 actor와 함께 append-only 이벤트로 기록됩니다. 감사 확인의 표준 경로는 `issue.get`에 `include_events: true`를 전달하는 것입니다.

## v0.1 이전 비범위

- Hosted SaaS control plane
- 웹 UI 또는 사람 중심 프로젝트 관리 화면
- GitHub Issues, Linear, Jira를 전면 대체하는 조직용 워크플로
- 멀티 노드 동기화, 엔터프라이즈 리포팅, 범용 에이전트 메모리

## 설치

```bash
git clone https://github.com/your-org/issue-tracker.git
cd issue-tracker
cargo build --release
```

## 빠른 시작

### 1. 초기화

```bash
./target/release/issue-tracker init --name my-workspace --project CORE
```

### 2. 에이전트 actor와 토큰 생성

```bash
./target/release/issue-tracker actor create \
  --workspace my-workspace \
  --kind agent \
  --handle coding-agent \
  --name "Coding Agent"

./target/release/issue-tracker --json token create \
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
  > /tmp/issue-tracker-token.json

export ISSUE_TRACKER_MCP_TOKEN="$(python3 -c 'import json; print(json.load(open("/tmp/issue-tracker-token.json"))["token"])')"
```

토큰 원문은 한 번만 표시됩니다. 저장소에 커밋하지 말고 환경 변수나 로컬 MCP 설정에만 보관하세요.

### 3. 서버 구동

```bash
./target/release/issue-tracker serve --addr 127.0.0.1:8787 --require-token
```

동일한 서버가 HTTP API와 Streamable HTTP MCP endpoint(`POST /mcp`)를 함께 제공합니다.

### 4. MCP 도구 발견 확인

```bash
curl -fsS -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

예상 결과는 HTTP 200과 JSON-RPC `result.tools` 배열입니다. 토큰 스코프에 따라 `actor.me`, `issue.search`, `issue.get`, `issue.create`, `issue.update`, `issue.comment` 등이 표시됩니다.

에이전트 클라이언트에는 다음과 같이 요청해 보세요.

> Issue Tracker MCP 도구로 본인 actor를 확인하고, CORE 이슈를 검색한 뒤 테스트 이슈를 만들고, 본문을 수정하고, 댓글을 추가하고, 상태를 done으로 바꾼 다음 `include_events: true`로 다시 조회해서 로컬 감사 기록을 확인해 주세요.

## 가이드

- [5분 MCP quickstart](../guide/agent-mcp-quickstart.md): Hermes, Codex, Claude Code 또는 다른 MCP 클라이언트를 로컬 MCP endpoint에 연결합니다.
- [CLI 가이드](../guide/cli.md): 설정과 일상 작업 흐름 중심의 CLI 사용 가이드입니다.
- [CLI 레퍼런스](../guide/cli-reference.md): 모든 CLI 명령어, 옵션, 상세 사용 예시를 정리한 문서입니다.
- [Codex MCP 가이드](../guide/codex-mcp.md): HTTP MCP endpoint를 Codex에 연결하는 방법입니다.
- [MCP Contract](../specs/mcp-contract.md): endpoint, 헤더, 스코프, 도구 메타데이터, 오류 형태를 설명합니다.

## API 예시

### 이슈 생성

```bash
curl -X POST http://127.0.0.1:8787/api/v1/workspaces/my-workspace/issues \
  -H "Authorization: Bearer $ISSUE_TRACKER_API_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"title": "테스트 이슈", "body": "상세 내용"}'
```

### MCP tools/list

```bash
curl -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

## 제품 입장

Issue Tracker가 성공하려면 로컬 자율 에이전트가 가장 쉽게 안전한 이슈 기판으로 사용할 수 있어야 합니다. 5분 에이전트 워크플로를 느리게 만들거나, 스코프 기반 권한을 약화하거나, 이벤트 기록을 숨기는 기능은 v0.1 wedge 밖에 있습니다.

## 라이선스

[MIT](../../LICENSE)
