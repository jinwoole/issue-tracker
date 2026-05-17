# Sprint 002 Retro — MCP Agent Loop & Activation

Date: 2026-05-17
Status: Complete as a pre-v0.1 candidate

## Executive summary

Sprint 002 made Issue Tracker feel like an agent-native product instead of only a local issue engine with interfaces.

The core MCP loop is now explicit, tested, documented, and release-checked:

```text
actor.me
  -> issue.search
  -> issue.get
  -> issue.create
  -> issue.update or issue.change_status
  -> issue.comment
  -> issue.set_external where applicable
  -> issue.get({"include_events": true}) for audit inspection
```

The sprint should be treated as complete for the pre-v0.1 candidate. Do not tag or publish v0.1 until Lee explicitly approves the release decision.

## What shipped

### MCP workflow hardening

- Canonical MCP tool names were aligned across implementation, contract docs, and permission matrix.
- `tools/list` metadata is checked for exact `_meta.requiredScope` values.
- Read-only tokens hide write tools and direct write calls fail closed.
- Audit inspection is intentionally `issue.get({"include_events": true})`, not a separate `issue.events` tool.
- `issue-tracker://issue/{key}/events` resource-template discovery now requires both `issue:read` and `event:read`.

### Trust and permission closure

- Acceptance coverage now checks the full MCP issue-agent loop.
- Trust checks include read-only write denial, `event:read` gating, revoked/expired/disabled credential failure, and append-only event evidence.
- Release smoke now exercises MCP create, update, comment, status change, get-with-events, and event attribution.

### Activation docs

- README now leads with the target user, pain, promise, demo moment, trust story, and v0.1 non-goals.
- `docs/guide/agent-mcp-quickstart.md` gives a five-minute agent client setup path.
- Korean README parity was updated to match the English activation story.
- Release notes now summarize Sprint 002 user-visible changes and known gaps.

### Hermes operating model

- The repo now documents a Hermes subagent operating model for Sprint 002.
- The actual sprint exposed an operating pitfall: repo-mutating sprint execution should not run as a background cron/autopilot job.
- The correct operating mode is a live foreground Operator using bounded `delegate_task` subagents, with Operator-owned verification and commits.

## Verification evidence

Final serialized gate from repo root:

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
scripts/release-check.sh
```

Result:

```text
cargo test: 23 passed; 0 failed
scripts/release-check.sh: release check passed
working tree: clean
```

## Commits in Sprint 002 closure

```text
7258f16 docs: sharpen sprint 002 activation guides
7a474b9 test: close sprint 002 trust gaps
6714098 test: tighten sprint 002 mcp loop contract
a4db092 docs: record sprint 002 hermes runtime setup
10f376e docs: define hermes subagent operating model
8461a0d fix: enforce export project allowlists
```

Net repo delta from the Sprint 002 plan baseline:

```text
14 files changed, 636 insertions(+), 79 deletions(-)
```

## What went well

- The product wedge stayed tight: local-first, single-binary, MCP-native, no web UI, no hosted control plane.
- The MCP surface stayed small. The sprint resisted adding a new `issue.events` tool when `issue.get(include_events=true)` already served the loop.
- Release evidence improved meaningfully: the release script now tests the actual agent-facing MCP workflow, not only representative HTTP mutation paths.
- Docs and tests now reinforce each other. README claims are backed by MCP contract language, permission matrix entries, and acceptance/release checks.

## What did not go well

- The first attempt to run Sprint 002 through a cronjob/autopilot was the wrong operational shape.
- Cronjob metadata and repo mutation state became hard to reason about, even though the final commits landed correctly.
- GStack process guidance was applied too loosely at first. The right adaptation to Hermes is not background automation; it is live Operator orchestration with bounded subagents.

## Operating decision for future sprints

Use this pattern for Sprint-scale Hermes work:

1. Operator declares one bounded packet: objective, allowed files, out of scope, checks, commit boundary.
2. Operator fans out with `delegate_task` to Architect, Builder, Reviewer/Security, Growth, or Release as needed.
3. Subagents do not commit, push, tag, publish, schedule jobs, or report directly to Lee.
4. Operator verifies diff, readback, focused checks, and independent review.
5. Operator commits only verified packets.
6. Full Rust gates are serialized by Operator or Release.
7. Lee-facing reports stay high-level: decisions, scope, risks, verification, next action.

Cronjob is still valid for monitoring, scheduled canaries, reminders, and read-only reporting. It should not be used as the executor for repo-mutating sprint work.

## Memory and skill audit

### Hermes memory

Current durable memories were checked for drift.

Updated:

- The old GStack install memory contained an exact generated-skill count that is now brittle. It was replaced with a stable fact: GStack is installed under `/home/ubuntu/.hermes/vendor/gstack`, generated skills live under `gstack*`, and custom operational skills may live under category directories such as `operations/` and `devops/`.

Still valid:

- `/home/ubuntu/issue-tracker` is the product being built, not a task tracker for Hermes work.
- The repo uses Rust 1.95.0 via `rust-toolchain.toml`.
- Hermes compression threshold is 0.7 for longer sprint/operator sessions.
- Lee prefers foreground Operator workflow with bounded subagents, not cronjob/autonomous background sprint execution.

### Hermes skills

Relevant custom skills were checked.

Created or present:

- `hermes-live-operator`: captures the general Hermes foreground Operator pattern and the cronjob pitfall.
- `issue-tracker-sprint-release-operator`: captures the Issue Tracker-specific sprint/release workflow.

Updated:

- `issue-tracker-sprint-release-operator` previously used ambiguous “Autonomous Sprint/release operator” wording. It now explicitly says live foreground Operator and forbids repo-mutating sprint execution through cronjob.

No stale skill requiring deletion was found.

## Remaining known gaps

These do not block Sprint 002 completion:

- No v0.1 tag or publish yet.
- No release binaries or package-manager install path.
- Claude Code HTTP MCP config syntax varies by version, so docs state the transport/URL/header contract instead of pinning one CLI form.
- No hosted control plane, web UI, multi-node sync, or broad project-management surface.
- Import/export interoperability exists, but migration guides from GitHub Issues, Linear, Jira, or markdown task files are not polished yet.

## Sprint 003 recommendation

Before tagging v0.1, run a short release-decision sprint:

1. Decide whether source-build quickstart is enough for v0.1, or add binary install instructions first.
2. Dogfood the five-minute MCP quickstart from a clean checkout.
3. Keep the product headless; do not add a frontend yet.
4. If v0.1 is approved, tag only after Lee explicitly says to release.
