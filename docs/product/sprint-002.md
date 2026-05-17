# Sprint 002 — MCP Agent Loop & Activation

## Operator brief

Sprint 002 is a pre-v0.1 sprint. The goal is to make Issue Tracker feel usable and compelling before tagging v0.1, not to broaden into a general project-management product.

CLI, HTTP, and MCP should expose one coherent issue domain. Sprint 002 focuses on making the MCP agent workflow complete enough that an agent can do useful issue work and inspect the result locally.

## Sprint goal

Make the core MCP agent workflow complete, trustworthy, and easy to understand:

> An MCP-capable coding agent can connect to a local Issue Tracker server, discover issue tools, create and update issues through a scoped token, leave comments, and inspect the audit trail locally.

At the same time, make the README compelling enough that the first target user immediately understands why this product should exist.

## Product stance

Issue Tracker is:

- a local issue backend for AI coding agents,
- one binary plus one SQLite file,
- a coherent CLI/HTTP/MCP issue workflow,
- permissioned through actors, scoped tokens, and project allowlists,
- audit-first through append-only events.

Issue Tracker is not:

- a hosted SaaS tracker,
- a prettier Jira or Linear clone,
- a human-first planning UI,
- an agent memory system,
- a general workflow automation suite.

## Sprint 002 decisions

These decisions are fixed for this sprint unless Lee changes them:

1. **Focus on the issue-centric agent loop**
   - The first complete MCP workflow should be issue-centered:
     - discover tools,
     - identify actor,
     - search issues,
     - get issue details,
     - create issue,
     - update issue or status,
     - comment,
     - attach external reference where supported,
     - inspect events/audit trail.
   - This does not mean MCP is narrow forever. It means the first agent-facing loop must be complete before expanding into broad management-plane tools.

2. **No migration discipline yet**
   - The product is not publicly shipped.
   - Sprint 002 should optimize for product shape and speed.
   - Schema changes may be made directly if needed.
   - Fresh init, tests, and docs must stay truthful.

3. **No v0.1 tag yet**
   - Sprint 002 should produce a ship-worthy pre-v0.1 candidate.
   - Do not tag v0.1 until activation, README, MCP loop, and release evidence feel strong enough.

4. **README and market pull matter**
   - The product must feel useful to people already running coding agents against local repos.
   - README must sell the pain, promise, demo moment, and trust story before deep implementation detail.

5. **Agent org model is official**
   - `docs/product/agent-org.md` is part of the repo and should guide role boundaries.
   - `docs/product/hermes-subagent-operating-model.md` is the Sprint 002 execution contract for Hermes `delegate_task` fan-out/fan-in.
   - Operator should delegate bounded Sprint2 work packets to role subagents, then verify results before commit/report.

## Definition of done

Sprint 002 is done when:

- MCP behavior, scopes, docs, and permission matrix are coherent.
- An agent can complete the core issue loop through MCP with a scoped token.
- The audit path for agent mutations is visible and documented.
- README has a stronger first-screen pitch:
  - target user,
  - pain,
  - promise,
  - demo moment,
  - why not GitHub Issues / Linear / Jira / TODO.md / agent memory.
- A five-minute MCP demo or quickstart exists and is copy-pasteable enough for a first user.
- Permission/security gaps that affect the trust story are reduced or explicitly documented.
- `scripts/release-check.sh` passes at sprint end.
- Any externally visible behavior changed in Sprint 002 is reflected in docs/specs.

## Workstreams

### 1. MCP workflow hardening

Owner profile: `architect` with `builder` support.

Objective:
Make the MCP workflow coherent, tested, and useful for agents.

Tasks:
- Audit current MCP tools and names against docs/specs/evals.
- Pick canonical MCP tool names and remove naming drift.
- Ensure every MCP tool documents:
  - required scope,
  - mutation/read behavior,
  - actor attribution behavior,
  - event behavior if it mutates state.
- Ensure `tools/list` metadata reflects required scopes.
- Ensure read-only tokens hide or deny write tools consistently.
- Decide whether Sprint 002 needs an MCP event/audit tool such as `issue.events`.

Acceptance evidence:
- MCP contract doc and permission matrix agree with implementation.
- Focused tests cover MCP discovery, scope filtering, and forbidden writes.
- A reviewer can map each MCP tool to its required scope and expected event behavior.

Out of scope:
- Broad actor/token/project/config management over MCP unless required for the core agent loop.
- Hosted or remote sync semantics.

### 2. Complete MCP issue-agent loop

Owner profile: `builder` with `architect` contract review.

Objective:
Make the first agent-facing workflow complete through MCP.

Target loop:

```text
actor.me
  -> issue.search
  -> issue.get
  -> issue.create
  -> issue.update or issue.change_status
  -> issue.comment
  -> issue.set_external where applicable
  -> event/audit inspection
```

Tasks:
- Verify current MCP tools cover the target loop.
- Add or adjust the smallest missing tool needed for audit inspection if the loop cannot inspect events.
- Add smoke or acceptance coverage for the full loop.
- Keep the same actor/scope/event invariants as HTTP and CLI.

Acceptance evidence:
- A scoped agent token can perform the loop.
- A read-only token cannot mutate.
- Mutations create attributable events.
- The result can be inspected locally.

Out of scope:
- General workflow automation.
- UI.
- Full Jira/Linear-style planning concepts.

### 3. README activation rewrite

Owner profile: `growth` with `pm` review.

Objective:
Make the README compelling in the first 30 seconds.

Tasks:
- Rewrite the top of README around user pain and promise.
- Consider headline:
  - `The local issue tracker for AI agents`
  - or `A local issue backend for AI coding agents`.
- Add a short problem section:
  - prompts are not a backlog,
  - TODO files are not permissioned or attributable,
  - SaaS trackers require broad credentials and are human-first,
  - agent memory is not a shared audit log.
- Add a demo moment:
  - give an agent a scoped token,
  - ask it to create/update/comment on issues,
  - inspect the event log locally.
- Explain MCP through the concrete agent workflow instead of calling it an adapter or separate integration layer.
- Add or sharpen objections:
  - why not GitHub Issues / Linear / Jira,
  - why not TODO.md,
  - why not agent memory,
  - why no web UI yet.
- Clarify pre-v0.1 status without pretending the product is fully shipped.

Acceptance evidence:
- README first screen communicates target user, pain, promise, and demo.
- A new reader can tell who this is for and why it is not just another tracker.
- Broken or confusing header examples are fixed.

Out of scope:
- Landing page buildout.
- Brand design system.

### 4. Five-minute MCP demo script

Owner profile: `growth` with `builder` support.

Objective:
Create a copy-pasteable demo showing the product's magic moment.

Tasks:
- Document a clean path from build/start to MCP `tools/list`.
- Include token creation with minimal useful scopes.
- Include one agent prompt that asks the agent to create or update issues.
- Include local verification commands for issue state and event history.
- Prefer one primary demo client in docs, while making it clear that the product surface is MCP and any MCP-capable client should work.

Acceptance evidence:
- A user can follow the script from a clean checkout.
- The demo reaches MCP tool discovery and at least one issue mutation.
- The demo shows local audit evidence.

Out of scope:
- Supporting every MCP client with equal detail in the first demo.
- Polishing videos or screenshots unless cheap.

### 5. Permission and trust-story closure

Owner profile: `reviewer` with `builder` support.

Objective:
Strengthen the claim that agents can mutate safely with scoped tokens.

Tasks:
- Prioritize security gaps that affect the README trust story.
- Verify read-only tokens cannot mutate through MCP and HTTP.
- Verify revoked/expired tokens and disabled actors fail closed.
- Verify forbidden mutations do not create phantom events.
- Verify export or event listing respects project allowlists where applicable.
- Add focused coverage for management-plane mutations only where necessary for trust claims.

Acceptance evidence:
- Permission matrix gaps are reduced or clearly marked as deferred.
- Trust claims in README are backed by tests or explicit docs.
- Release gate still passes.

Out of scope:
- Perfect coverage of every admin scope.
- Migration/versioning tests.

### 6. Korean README parity

Owner profile: `growth`.

Objective:
Keep Korean docs aligned with the improved product message.

Tasks:
- Update Korean README to match the new positioning structure.
- Fix broken curl/header examples.
- Make MCP workflow language clear in Korean.
- Keep examples consistent with the English quickstart.

Acceptance evidence:
- Korean README does not feel like an older weaker product pitch.
- Commands and headers are syntactically correct.

Out of scope:
- Full translation of every guide unless needed for activation.

### 7. Release fan-in

Owner profile: `release` or `operator`.

Objective:
End Sprint 002 with deterministic evidence that the pre-v0.1 candidate is coherent.

Tasks:
- Run focused checks during workstreams.
- Run final gate serially at fan-in:
  - `cargo fmt --check`
  - `cargo clippy --all-targets --all-features -- -D warnings`
  - `cargo test`
  - `scripts/release-check.sh`
- Update release checklist or docs if Sprint 002 changes expected behavior.

Acceptance evidence:
- Final release gate passes.
- Known gaps are documented as pre-v0.1 gaps, not hidden.

Out of scope:
- Tagging v0.1.
- Publishing binaries unless Lee explicitly approves.

## Suggested Kanban graph

Parallel starts:

- `mcp-workflow-audit`
- `readme-activation-rewrite`
- `permission-trust-gap-review`
- `five-minute-mcp-demo-draft`

Dependent implementation:

- `mcp-issue-agent-loop` depends on `mcp-official-surface-audit`.
- `korean-readme-parity` depends on `readme-activation-rewrite`.
- `demo-script-verification` depends on `five-minute-mcp-demo-draft` and `mcp-issue-agent-loop`.

Fan-in:

- `sprint-002-release-gate` depends on all implementation/doc workstreams.
- `sprint-002-retro` depends on `sprint-002-release-gate`.

## Review gates

Every implementation task must include:

1. Contract evidence.
2. Permission/scope impact.
3. Event/audit impact.
4. Focused command output.
5. Handoff to reviewer or release.

Every docs task must include:

1. Target reader.
2. Product promise.
3. Exact behavior claims.
4. Links to specs or commands that support those claims.
5. Known gaps if behavior is pre-v0.1.

## Risks

- README may overpromise if MCP audit inspection is not complete.
- MCP naming drift may confuse early users and tests.
- Product may look like a generic tracker unless the README leads with the agent pain.
- Trying to support every MCP client equally may dilute the first demo.
- Shipping pressure may create a fake v0.1 moment before activation is strong enough.

## Operator notes

- Keep roles separate: Growth sells and clarifies; Architect defines contract; Builder implements; Reviewer attacks trust claims; Release verifies; Operator fans in.
- Do not spend Sprint 002 on migration/versioning unless a code change absolutely requires it.
- Do not tag v0.1 without Lee's explicit approval.
- Do not claim the sprint is done without `scripts/release-check.sh` output.
