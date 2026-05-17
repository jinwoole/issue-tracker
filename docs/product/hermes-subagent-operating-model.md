# Hermes Subagent Operating Model

## Purpose

Sprint 002 work should run as a Hermes subagent-driven product team, not as one central agent doing implementation while collecting opinions.

This document defines how Issue Tracker uses Hermes `delegate_task` subagents for role-separated work, fan-out/fan-in, review, and final verification.

## Core rule

Operator coordinates. Subagents execute bounded role work.

Operator may do small glue edits and final verification, but Sprint-scale implementation should be delegated into explicit role packets whenever the work can be bounded and verified.

## Hermes runtime setup

Sprint 002 expects Hermes itself to be configured, not just repo docs.

Current runtime assumptions:

- Hermes delegation is enabled through the `delegation` toolset.
- `delegation.max_concurrent_children` is `3`.
- `delegation.max_spawn_depth` is `1`, keeping the team flat under Operator.
- `delegation.orchestrator_enabled` is `true`, but nested delegation remains bounded by max spawn depth.
- `delegation.max_iterations` is `80` for non-trivial role packets.
- `delegation.child_timeout_seconds` is `1800` so bounded implementation/review packets have enough time.
- Kanban board `issue-tracker-sprint-002` is the Sprint 002 board.
- Existing Hermes profiles are available for role-shaped work: `pm`, `architect`, `builder`, `reviewer`, `growth`, and `release`.

If these drift, Operator should check with:

```bash
hermes config show
hermes profile list
hermes kanban boards list
hermes kanban assignees
```

## Hermes subagent constraints

Hermes subagents are useful but not equivalent to independent long-lived employees:

- They run synchronously under the parent session.
- They have no memory of this conversation unless Operator passes context explicitly.
- They get isolated tool context and terminal sessions.
- Their final summaries are self-reports; Operator must verify file changes, command evidence, and repo state before claiming success.
- Leaf subagents cannot ask the user for clarification or delegate further.
- Subagents should not perform final side effects such as commit, push, tag, release, or user-facing delivery.
- If the parent session is interrupted, delegated subagent work may be interrupted too.

Therefore, Operator remains accountable for scope, final verification, commit boundaries, and Lee-facing reports.

## Role mapping

Use Hermes `delegate_task` for these role packets:

- **Architect**
  - Defines contracts, invariants, API/MCP shape, and acceptance evidence.
  - May inspect code/specs and propose exact files.
  - Should not perform broad implementation unless explicitly assigned.

- **Builder**
  - Implements one bounded change.
  - Runs focused checks only.
  - Returns changed files, rationale, and command evidence.

- **Reviewer/Security**
  - Independently reviews the diff or target area.
  - Looks for auth, scope, allowlist, audit/event, and spec drift.
  - Should not implement unless reassigned after review.

- **Growth/Docs**
  - Updates activation docs, README flow, demo scripts, and onboarding clarity.
  - Checks claims against actual commands/specs.

- **Release**
  - Performs final release-gate review only when asked by Operator.
  - Full heavyweight gates should still be serialized by Operator or Release, never fanned out across many workers.

## Work packet format

Every delegated task should include this structure:

```text
Role:
Objective:
Repo:
Sprint context:
Inputs to read:
Allowed files:
Out of scope:
Required checks:
Handoff artifact:
Reporting language/style:
```

Default reporting language is Korean when the user is speaking Korean. Lee prefers high-level summaries, so subagent output should be concise and decision-oriented unless detailed evidence is required for verification.

## Fan-out / fan-in pattern

For Sprint 002:

1. **Operator creates work packets** from `docs/product/sprint-002.md`.
2. **Architect and Growth may run in parallel** for contract and activation clarity.
3. **Builder receives one bounded implementation packet** after the contract is clear.
4. **Reviewer/Security reviews the resulting diff independently**.
5. **Growth updates docs/demo after behavior stabilizes**.
6. **Release/Operator runs serialized final gates**.
7. **Operator commits only verified changes** and reports high-level status to Lee.

## Verification requirements

Operator must verify all subagent claims before reporting completion:

- `git status --short`
- relevant `git diff` or file readback
- focused test output for the changed area
- full release gate when a workstream is declared done

A subagent saying “done” is not enough.

## Cargo/Rust coordination

This repo is Rust and uses a shared `target/` directory. Avoid running heavyweight Cargo commands in parallel workers.

Allowed in Builder packets:

- focused `cargo check`
- focused `cargo test <single_test>` when useful
- docs/readback checks

Reserved for Operator/Release fan-in:

- `cargo fmt --check`
- `cargo clippy --all-targets --all-features -- -D warnings`
- full `cargo test`
- `scripts/release-check.sh`

## Commit policy

Subagents should not commit. Operator commits after:

- reviewing the diff,
- running the appropriate checks,
- confirming the change fits Sprint 002 scope.

Use small commits aligned to work packets.

## Lee-facing reporting

Reports should stay high-level:

- goal or workstream completed,
- decision made,
- risk closed or remaining,
- verification result,
- next action.

Avoid long implementation task dumps unless Lee asks for details.
