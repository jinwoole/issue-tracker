# Codex Mac GUI에서 Issue Tracker MCP 연결하기

이 문서는 로컬에서 실행 중인 Issue Tracker의 Streamable HTTP MCP endpoint를 Codex Mac GUI 앱에 연결하는 예시입니다.

Issue Tracker는 MCP를 `stdio` 프로세스가 아니라 HTTP endpoint로 제공합니다. Codex에는 `--url` 방식으로 등록합니다.

## 전제 조건

- Issue Tracker 저장소가 로컬에 checkout되어 있어야 합니다.
- Codex CLI와 Codex Mac GUI가 같은 사용자 계정에서 실행되어야 합니다.

## 1. Issue Tracker 빌드

```bash
cd /Users/ethan/issue-tracker
cargo build --release
```

## 2. 워크스페이스 초기화

아직 `.issue-tracker` 워크스페이스가 없다면 먼저 초기 세팅을 수행합니다.

```bash
./target/release/issue-tracker init --name my-workspace --project CORE
```

이미 초기화된 저장소라면 이 단계는 건너뜁니다.

## 3. 서버 실행

```bash
./target/release/issue-tracker serve --addr 127.0.0.1:8787
```

동일한 서버가 HTTP API와 MCP를 함께 제공합니다.

- HTTP API: `http://127.0.0.1:8787/api/v1/...`
- MCP endpoint: `http://127.0.0.1:8787/mcp`

서버 프로세스는 Codex에서 MCP 도구를 사용하는 동안 계속 실행되어 있어야 합니다.

## 4. Codex용 Actor 생성 (이름 변경 가능)

```bash
./target/release/issue-tracker actor create \
  --kind service \
  --handle codex \
  --name "Codex"
```

이미 `codex` actor가 있다면 이 단계는 건너뜁니다.

## 5. Issue Tracker 토큰 발급

Codex가 Issue Tracker 도구를 읽고 쓸 수 있도록 필요한 scope를 가진 Issue Tracker 토큰을 발급합니다. 이 토큰은 MCP 자체 인증 서버 토큰이 아니라, 도구 호출 시 actor와 scope를 판정하기 위한 애플리케이션 토큰입니다. 외부 보안 미들웨어나 OAuth/OIDC 프록시를 앞단에 둘 수 있지만, Issue Tracker 도구 권한 판정에는 이 actor/scope 정보가 필요합니다.

```bash
./target/release/issue-tracker --json token create \
  --actor codex \
  --name codex-mcp \
  --scope issue:read \
  --scope issue:create \
  --scope issue:update \
  --scope issue:status \
  --scope issue:comment \
  --scope external:write \
  --scope event:read \
  --scope project:read \
  --scope config:read \
  --scope actor:read
```

출력 JSON의 `token` 값을 보관합니다. 원문 토큰은 생성 시점에만 표시됩니다.

읽기 전용으로 연결하려면 최소 scope만 줄 수 있습니다.

```bash
./target/release/issue-tracker --json token create \
  --actor codex \
  --name codex-mcp-readonly \
  --scope issue:read \
  --scope event:read \
  --scope project:read
```

## 6. Codex에 MCP 서버 등록

터미널에서 Codex CLI에 HTTP MCP 서버를 등록합니다.

```bash
export ISSUE_TRACKER_MCP_TOKEN='<발급받은 토큰>'

codex mcp add issue-tracker \
  --url http://127.0.0.1:8787/mcp \
  --bearer-token-env-var ISSUE_TRACKER_MCP_TOKEN
```

등록 상태를 확인합니다.

```bash
codex mcp list
codex mcp get issue-tracker
```

## 7. Codex Mac GUI에서 환경변수 전달

Codex Mac GUI 앱은 터미널의 `export` 값을 자동으로 상속하지 않을 수 있습니다. GUI에서도 토큰을 읽게 하려면 macOS launch 환경변수로 등록합니다.

```bash
launchctl setenv ISSUE_TRACKER_MCP_TOKEN '<발급받은 토큰>'
```

그 다음 Codex Mac GUI 앱을 완전히 종료한 뒤 다시 실행합니다.

## 연결 정보 요약

```text
Name: issue-tracker
URL: http://127.0.0.1:8787/mcp
Auth: Bearer token from ISSUE_TRACKER_MCP_TOKEN
```

## 문제 해결

MCP 도구가 보이지 않으면 먼저 서버가 실행 중인지 확인합니다.

```bash
curl -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

초기화 handshake를 직접 확인하려면 `initialize`에는 MCP 클라이언트 정보를 포함해야 합니다.

```bash
curl -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer $ISSUE_TRACKER_MCP_TOKEN" \
  -H "Accept: application/json, text/event-stream" \
  -H "Content-Type: application/json" \
  -d '{
    "jsonrpc": "2.0",
    "id": 1,
    "method": "initialize",
    "params": {
      "protocolVersion": "2025-11-25",
      "capabilities": {},
      "clientInfo": {"name": "curl", "version": "0"}
    }
  }'
```

HTTP `403 Forbidden`이 나오면 Streamable HTTP transport의 `Origin` 또는 `Host` 검증에서 거절된 상태입니다.

HTTP `406 Not Acceptable`이 나오면 `Accept: application/json, text/event-stream` 헤더가 빠졌는지 확인합니다.

JSON-RPC error의 `data.code`가 `unauthorized`이면 토큰이 잘못되었거나, 만료/폐기되었거나, GUI 환경변수에 전달되지 않은 상태입니다.

JSON-RPC error의 `data.code`가 `forbidden`이면 토큰에 필요한 scope가 없거나 actor가 비활성화된 상태입니다.

`Connection refused`가 나오면 Issue Tracker 서버가 실행 중이 아니거나 포트가 다릅니다.
