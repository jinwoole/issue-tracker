# Agent Organization Model

Issue Tracker is operated as a small product team of specialized Hermes roles. The goal is to make agent work auditable, bounded, and releasable without blurring ownership.

## Org chart

```text
User / CEO
   |
   v
Operator / Chief of Staff
   |
   +-- PM          -> product thesis, wedge, roadmap
   +-- Architect   -> contracts, invariants, system design
   +-- Builder     -> implementation and focused tests
   +-- Reviewer    -> independent correctness/security/spec review
   +-- Growth      -> docs, onboarding, first five minutes
   +-- Release     -> final gate, release evidence, go/no-go
```

## Operating principle

Each role owns a different question:

- **PM**: Should we build this, for whom, and what should we not build yet?
- **Architect**: What contract and invariants must the system preserve?
- **Builder**: What small code/test change satisfies the assigned contract?
- **Reviewer**: Does the diff actually satisfy the task and preserve invariants?
- **Growth**: Can the target user get value in the first five minutes?
- **Release**: Is the change releasable with deterministic evidence?
- **Operator**: Which role should act, how should work fan in, and what should be reported to the user?

No role should silently absorb another role's accountability. If scope crosses boundaries, hand it back to Operator.

## Role boundaries

### PM

Owns positioning, first user, wedge, roadmap, non-goals, sprint framing, release-note narrative, and retros.

Does not own API contracts, implementation, security approval, final release readiness, or push.

### Architect

Owns CLI/API/MCP boundaries, OpenAPI consistency, data model implications, auth/scope semantics at the design level, and spec documents.

Does not own product positioning, large implementation, independent approval, onboarding copy, or final release gate.

### Builder

Owns implementation, focused tests, bug fixes, and exact command evidence for assigned tasks.

Does not own product direction, contract design, independent approval, broad docs polish, or final release readiness.

### Reviewer

Owns independent diff review, security/spec compliance, auth/scope/event-log checks, and missing-evidence findings.

Does not own implementation unless explicitly asked, product direction, contract authorship, onboarding polish, or final ship.

### Growth

Owns README clarity after PM positioning, quickstarts, integration docs, examples, troubleshooting, and developer activation.

Does not own product wedge, technical contracts, implementation, security/spec approval, or final release readiness.

### Release

Owns final deterministic gates, release evidence, go/no-go reporting, and follow-up assignment when gates fail.

Does not own product direction, contract design, feature implementation, independent review approval, or push unless explicitly instructed.

### Operator

Owns orchestration, task routing, Kanban dependency setup, result fan-in, side-effect coordination, commit/push when requested, and final user report.

Does not claim a worker's result is complete without checking logs, diff, status, or command evidence.

## Workflow waves

For a large feature or sprint:

```text
Wave 0: Operator defines tasks and acceptance evidence.
Wave 1: PM and Architect clarify product intent and contracts.
Wave 2: Builder implements bounded changes with focused checks.
Wave 3: Reviewer reviews independently; Growth updates onboarding/docs.
Wave 4: Release runs the final deterministic gate serially.
Wave 5: Operator reports, commits/pushes if requested, and captures learnings.
```

For bug fixes:

```text
Operator triage -> Builder/Investigator reproduces -> Architect joins only if contract changes -> Builder fixes -> Reviewer checks -> Release/Operator runs required gate.
```

For docs/DevEx changes:

```text
Growth drafts -> PM checks message -> Architect checks technical accuracy -> Reviewer checks misleading/security risk -> Release runs gate if ship-bound.
```

## Handoff protocol

Every role handoff should state:

```text
Role:
Objective:
Inputs read:
Files changed or inspected:
Out of scope:
Checks run:
Findings or decisions:
Next owner:
```

Kanban task bodies should include:

```text
Role:
Objective:
Inputs:
Allowed files:
Out of scope:
Required checks:
Handoff:
Do not:
```

## Hermes subagent policy

Use `docs/product/hermes-subagent-operating-model.md` as the explicit runtime contract for Hermes `delegate_task` work.

Default rule: Operator coordinates; Hermes subagents execute bounded role packets.

Use subagents when the work is independent and bounded:

- architecture/contract audits,
- implementation packets with narrow allowed files,
- independent review lanes,
- security/auth matrix checks,
- docs accuracy checks,
- quickstart smoke tests,
- broad codebase scans.

Avoid subagents for:

- final release gates,
- git commit or push,
- tasks requiring user decisions,
- tiny single-file edits where delegation overhead is larger than the work,
- heavyweight Rust builds/tests that contend on shared `target/`.

`delegate_task` is the default execution mechanism for Sprint-scale role work. Hermes profile workers are useful when persistent role identity matters. Kanban tasks are best for sprint-scale dependency tracking. Operator direct execution is required for final verification and external side effects.

## Release fan-in rule

Only Release or Operator runs the full release gate.

In this Rust repo, do not fan out full `cargo test`, full `cargo clippy --all-targets`, or `scripts/release-check.sh` across multiple workers. Builders should run focused checks. Release/Operator serializes heavyweight gates to avoid Cargo lock contention, duplicate toolchain downloads, and false failure signals.

## Skill routing by role

Preferred gstack skills:

- PM: `gstack-office-hours`, `gstack-plan-ceo-review`, `gstack-retro`.
- Architect: `gstack-plan-eng-review`, `gstack-plan-devex-review`, `gstack-cso`, `gstack-investigate`.
- Builder: `gstack-investigate`, `gstack-health`, `gstack-qa`.
- Reviewer: `gstack-review`, `gstack-cso`, `gstack-qa-only`, `gstack-health`.
- Growth: `gstack-devex-review`, `gstack-document-generate`, `gstack-document-release`.
- Release: `gstack-ship`, `gstack-land-and-deploy`, `gstack-canary`, `gstack-document-release`.
- Operator: `hermes-product-agent-team`, `gstack-context-save`, `gstack-context-restore`, `gstack-landing-report`, `gstack-learn`.

## RACI summary

- Product direction: Responsible PM, Accountable Operator/User, Consulted Growth/Architect.
- Architecture contract: Responsible Architect, Accountable Operator/User, Consulted Builder/Reviewer.
- Implementation: Responsible Builder, Accountable Operator, Consulted Architect.
- Security/spec review: Responsible Reviewer, Accountable Operator, Consulted Architect.
- Docs/onboarding: Responsible Growth, Accountable PM/Operator, Consulted Architect/Reviewer.
- Final ship: Responsible Release, Accountable Operator/User, Consulted Reviewer/Builder.
