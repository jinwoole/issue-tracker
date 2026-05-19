# Release Checklist

This checklist is the product release gate. Keep it deterministic. Prefer adding commands to `scripts/release-check.sh` over relying on manual judgment.

## Required checks

- [ ] `cargo fmt --check`
- [ ] `cargo clippy --all-targets --all-features -- -D warnings`
- [ ] `cargo test`
- [ ] Build binary from clean checkout or current tree.
- [ ] Verify Docker Compose deployment when requested with `RUN_DOCKER_SMOKE=1 scripts/release-check.sh` or directly with `scripts/docker-compose-smoke.sh`; default `scripts/release-check.sh` must not require Docker.
- [ ] Initialize a fresh temporary state directory.
- [ ] Verify `issue-tracker health` succeeds.
- [ ] Start server on a random local port.
- [ ] Verify `/healthz`.
- [ ] Verify `/readyz`.
- [ ] Create a service actor and scoped token.
- [ ] Verify `/api/v1/auth/me` with token.
- [ ] Verify MCP `initialize` with token returns `serverInfo.name = issue-tracker` and advertises `tools` capability.
- [ ] Verify MCP `tools/list` with full token includes `actor.me`, expected write/read tools, alignment tools, and `_meta.requiredScope`.
- [ ] Verify local HTTP alignment `PUT`/`GET` succeeds with `alignment:write`/`alignment:read` scopes.
- [ ] Verify MCP `tools/list` with read-only token hides write tools such as `issue.create`.
- [ ] Verify missing/invalid HTTP and MCP tokens fail closed with stable error codes.
- [ ] Verify read-only token cannot perform a write operation and returns MCP JSON-RPC `data.code = forbidden`.
- [ ] Verify a representative mutation emits an event attributed to the token actor.
- [ ] Verify README quickstart commands match actual CLI.
- [ ] Verify `docs/guide/codex-mcp.md` and `docs/specs/mcp-contract.md` still match current MCP requirements.
- [ ] Verify required Sprint 001 docs and release notes exist and are linked from README.

## Release artifacts

- [ ] Changelog or release notes updated for user-visible changes.
- [ ] Any new scopes/routes/tools documented.
- [ ] Any breaking change called out explicitly.
- [ ] Known gaps listed in release notes.

## Go/no-go

Do not ship if:
- Any auth/scope failure is ambiguous.
- MCP handshake is broken.
- CLI quickstart is inaccurate.
- `cargo test` fails without an explicitly accepted reason.
