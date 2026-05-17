# Sprint 003 — User-Facing Docs & Quickstart Trust

## Theme

Sprint 003 turns the pre-v0.1 documentation from internal product notes into user-facing onboarding.

The product should read like a tool a potential user can try now: clear value, one copy-pasteable quickstart, accurate auth/MCP contracts, and no sprint/internal memo language in the main README.

## Problem

Sprint 002 made the MCP agent loop work, but the README and guides still leaked internal planning language:

- `first user`, `killer workflow`, `wedge`, `Product stance`, and sprint references appeared in user-facing docs.
- README contained multiple quickstarts with different token scopes.
- Some curl examples used non-existent token placeholders.
- A few CLI/help descriptions drifted from source behavior.

## Goals

- Rewrite the main README for potential users.
- Keep exactly one primary README quickstart.
- Make all quickstart curl examples copy-pasteable with `$ISSUE_TRACKER_MCP_TOKEN`.
- Keep detailed setup in `docs/guide/agent-mcp-quickstart.md`.
- Align Korean README with the same user-facing structure.
- Fix obvious CLI help/reference drift discovered during docs review.
- Preserve product strategy details in `docs/product/*`, not in the main README.

## Non-goals

- No v0.1 tag or release publication.
- No hosted service, web UI, package-manager installer, or binary distribution work.
- No expansion of the MCP tool surface.
- No broad rewrite of product strategy docs except links and release notes needed for discoverability.

## Acceptance criteria

- README starts with user value and quickstart, not internal product strategy.
- README links the required guide/product/release docs for release-check compatibility.
- `README.md`, `docs/guide/agent-mcp-quickstart.md`, `docs/guide/codex-mcp.md`, and `docs/ko/README.md` contain no malformed bearer-token examples.
- Token scopes in README support the prompt shown in README.
- CLI help examples for token expiry, import, and issuepack export match implemented behavior.
- README quickstart is verified from a fresh temporary checkout through build, init, actor/token creation, server startup, and MCP `tools/list`.
- `scripts/release-check.sh` passes.

## Operating model

Use the live foreground Operator model:

- Growth owns user-facing onboarding clarity.
- Architect owns contract accuracy and CLI/MCP/auth drift.
- Reviewer owns independent user-trust review.
- Operator verifies, runs final gates, commits, and reports.
