# Sprint 001 — Agent-native Shippability

## Sprint goal

Make Issue Tracker credible as the minimal local-first issue substrate for AI agents.

## Definition of done

- Product positioning is clear and linked from README or docs.
- CLI/API/MCP contracts have initial spec docs.
- Release check script runs deterministic checks from a clean state directory.
- MCP smoke path verifies initialization/tools listing with auth.
- Permission matrix exists and at least core positive/negative cases are covered by tests or documented gaps.
- Docs explain how Hermes, Codex, or Claude Code should connect.

## Workstreams

### 1. Product + docs

Owner profile: `pm` or orchestrator.

Tasks:
- Sharpen README intro around agent-native/local-first/MCP-native wedge.
- Add link to `docs/product/positioning.md`.
- Add first-user and killer-workflow section.
- Decide what is explicitly not in v0.1.

### 2. CLI contract

Owner profile: `builder` with `reviewer` gate.

Tasks:
- Generate/update `docs/specs/cli-contract.md` from `issue-tracker --help` and subcommand help.
- Add smoke test for `init`, `health`, actor creation, token creation.
- Ensure init is safe/idempotent or document exact behavior.

### 3. HTTP API contract

Owner profile: `architect` + `builder`.

Tasks:
- Document current route map from `src/http.rs`.
- Compare with `/openapi.json` generation.
- Add smoke for `/healthz`, `/readyz`, `/api/v1/auth/me`, and one issue flow.

### 4. MCP contract

Owner profile: `architect` + `builder`.

Tasks:
- Document initialize, tools/list, resources/list, prompts/list behavior.
- Add smoke for authenticated `initialize` and `tools/list`.
- Confirm error shapes for unauthorized/forbidden.

### 5. Auth/scopes/security

Owner profile: `reviewer`/`cso`.

Tasks:
- Write permission matrix for core scopes.
- Verify read token cannot mutate.
- Verify revoked token and disabled actor fail closed.
- Verify every mutation emits an event.

### 6. Release gate

Owner profile: `release` or orchestrator.

Tasks:
- Maintain `scripts/release-check.sh`.
- Include `cargo fmt --check`, clippy, tests, CLI smoke, HTTP smoke, MCP smoke.
- Keep checks deterministic and non-destructive.

## Suggested Kanban graph

Parallel starts:
- product-positioning-readme
- cli-contract-and-smoke
- http-contract-and-smoke
- mcp-contract-and-smoke
- permission-matrix-review

Fan-in:
- release-check-integration depends on CLI/HTTP/MCP/permission work.
- sprint-001-retro depends on all workstreams.

## Review gates

Every implementation task must pass:
1. Spec compliance review.
2. Code quality/security review.
3. Focused command verification.

## Out of scope

- Hosted deployment.
- Web UI.
- Multi-node sync.
- Complex workflow automation beyond issue/comment/label/link/status primitives.
