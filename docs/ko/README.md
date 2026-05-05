# Issue Tracker

자동화와 시스템 연동을 위해 설계된 Headless 단일 바이너리 이슈 엔진입니다.

[📖 English](../../README.md)

---

## 특징

- **Headless**: 프론트엔드 없이 HTTP API와 HTTP MCP만 제공합니다.
- **단일 바이너리**: 서버 구동 및 CLI 도구가 하나의 실행 파일로 제공됩니다.
- **SQLite**: 로컬 SQLite 데이터베이스(`.issue-tracker.sqlite`)를 사용합니다.
- **Actor 모델**: 모든 상태 변경은 Actor 기반의 Append-only 이벤트로 안전하게 기록됩니다.

## 설치

```bash
git clone https://github.com/your-org/issue-tracker.git
cd issue-tracker
cargo build --release
```

## 빠른 시작

### 1. 초기화
```bash
$ issue-tracker init --name my-workspace --project CORE
```

### 2. 서버 구동
```bash
$ issue-tracker serve --addr 127.0.0.1:8787
```

동일한 서버가 HTTP API와 `POST /mcp` MCP endpoint를 함께 제공합니다.

## API 연동

### Actor 생성
```bash
$ issue-tracker actor create --kind service --handle ci-bot --name "CI Bot"
```

### 토큰 발급
```bash
$ issue-tracker token create --actor ci-bot --scope issue:create --scope issue:read
```

### 이슈 생성
```bash
curl -X POST http://127.0.0.1:8787/api/v1/workspaces/personal/issues \
  -H "Authorization: Bearer <토큰>" \
  -H "Content-Type: application/json" \
  -d '{"title": "테스트 이슈", "body": "상세 내용"}'
```

### MCP
```bash
curl -X POST http://127.0.0.1:8787/mcp \
  -H "Authorization: Bearer <토큰>" \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'
```

## 라이선스

[MIT](LICENSE)
